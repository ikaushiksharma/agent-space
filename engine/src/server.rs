//! Accepts windows on the socket and routes their requests to sessions.

use std::collections::HashMap;
use std::fs::{self, File, OpenOptions};
use std::io::BufReader;
use std::os::fd::AsRawFd;
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{SyncSender, sync_channel};
use std::sync::{Arc, Mutex};
use std::thread;

use anyhow::{Context, Result, bail};

use crate::protocol::{Command, Frame, Message, Request, SessionId, StartOptions, VERSION};
use crate::session::{Session, ViewerId};

/// Frames a window may fall behind before it has to attach again.
const VIEWER_QUEUE: usize = 1024;

#[derive(Default)]
struct Engine {
    sessions: Mutex<HashMap<SessionId, Arc<Session>>>,
    viewers: Mutex<HashMap<ViewerId, SyncSender<Frame>>>,
    next_viewer: AtomicU64,
}

/// Serves until the process ends. Returns `Ok(false)` if another engine already owns this folder.
pub fn run(folder: &Path) -> Result<bool> {
    fs::DirBuilder::new().recursive(true).mode(0o700).create(folder)?;
    fs::set_permissions(folder, fs::Permissions::from_mode(0o700))?;
    let Some(_lock) = lock(&folder.join("engine.lock"))? else { return Ok(false) };

    // Only the lock's holder touches the socket file, so a leftover one is certainly unused.
    let socket = folder.join("engine.sock");
    if socket.exists() {
        fs::remove_file(&socket)?;
    }
    let listener = UnixListener::bind(&socket).context("could not open the socket")?;
    let engine = Arc::new(Engine::default());
    for stream in listener.incoming() {
        let (stream, engine) = (stream?, engine.clone());
        thread::spawn(move || engine.serve(stream));
    }
    Ok(true)
}

fn lock(path: &Path) -> Result<Option<File>> {
    let file = OpenOptions::new().create(true).truncate(false).write(true).mode(0o600).open(path)?;
    if unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } == 0 {
        return Ok(Some(file));
    }
    let error = std::io::Error::last_os_error();
    if error.kind() == std::io::ErrorKind::WouldBlock { Ok(None) } else { Err(error.into()) }
}

impl Engine {
    fn serve(self: &Arc<Self>, stream: UnixStream) {
        let Ok(mut output) = stream.try_clone() else { return };
        let viewer = self.next_viewer.fetch_add(1, Ordering::Relaxed);
        let (sender, frames) = sync_channel::<Frame>(VIEWER_QUEUE);
        self.viewers.lock().unwrap().insert(viewer, sender.clone());
        thread::spawn(move || {
            for frame in frames {
                if frame.write(&mut output).is_err() {
                    break;
                }
            }
            let _ = output.shutdown(std::net::Shutdown::Both);
        });

        let mut input = BufReader::new(stream);
        while let Ok(frame) = Frame::read(&mut input) {
            match frame {
                Frame::Input(session, data) => {
                    if let Ok(session) = self.session(&session) {
                        let _ = session.input(&data);
                    }
                }
                Frame::Json(data) => {
                    let Ok(Request { id, command }) = serde_json::from_slice(&data) else { break };
                    let reply = self
                        .handle(viewer, &sender, id, command)
                        .unwrap_or_else(|error| Message::Error { id, message: format!("{error:#}") });
                    if sender.send(Frame::json(&reply)).is_err() {
                        break;
                    }
                }
                Frame::Replay(..) | Frame::Output(..) => break,
            }
        }

        for session in self.sessions.lock().unwrap().values() {
            session.detach(viewer);
        }
        self.viewers.lock().unwrap().remove(&viewer);
        self.leave_if_unused();
    }

    fn handle(
        self: &Arc<Self>,
        viewer: ViewerId,
        sender: &SyncSender<Frame>,
        id: u64,
        command: Command,
    ) -> Result<Message> {
        match command {
            Command::Hello => return Ok(Message::Hello { id, version: VERSION, pid: std::process::id() }),
            Command::List => {
                let mut sessions: Vec<_> =
                    self.sessions.lock().unwrap().values().map(|session| session.info.clone()).collect();
                sessions.sort_by(|a, b| a.session.cmp(&b.session));
                return Ok(Message::Sessions { id, sessions });
            }
            Command::Start(options) => self.start(options)?,
            Command::Attach { session } => self.session(&session)?.attach(viewer, sender.clone()),
            Command::Detach { session } => self.session(&session)?.detach(viewer),
            Command::Resize { session, cols, rows } => self.session(&session)?.resize(cols, rows)?,
            Command::Stop { session } => self.session(&session)?.stop(),
        }
        Ok(Message::Ok { id })
    }

    fn start(self: &Arc<Self>, options: StartOptions) -> Result<()> {
        // Held until the session is listed, so a program that ends at once is still removed after.
        let mut sessions = self.sessions.lock().unwrap();
        if sessions.contains_key(&options.session) {
            bail!("this session is already running");
        }
        let (engine, id) = (self.clone(), options.session.clone());
        let session = Session::start(options, move |code| engine.ended(id, code))?;
        sessions.insert(session.info.session.clone(), Arc::new(session));
        Ok(())
    }

    fn ended(&self, session: SessionId, code: u32) {
        self.sessions.lock().unwrap().remove(&session);
        let frame = Frame::json(&Message::Exited { session, code });
        for viewer in self.viewers.lock().unwrap().values() {
            let _ = viewer.try_send(frame.clone());
        }
        self.leave_if_unused();
    }

    /// Ends the engine once no window is open and no agent is running.
    fn leave_if_unused(&self) {
        let sessions = self.sessions.lock().unwrap();
        if sessions.is_empty() && self.viewers.lock().unwrap().is_empty() {
            std::process::exit(0);
        }
    }

    fn session(&self, id: &str) -> Result<Arc<Session>> {
        self.sessions.lock().unwrap().get(id).cloned().context("this session is not running")
    }
}
