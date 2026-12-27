//! Accepts windows on the socket, routes their requests to sessions, and tells them what agents do.

use std::collections::HashMap;
use std::fs::{self, File, OpenOptions};
use std::io::{BufReader, Read};
use std::os::fd::AsRawFd;
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{SyncSender, sync_channel};
use std::sync::{Arc, Mutex, Weak};
use std::thread;

use anyhow::{Context, Result, anyhow, bail};

use crate::protocol::{
    Agent, Answer, Call, Command, Frame, Message, SessionId, SessionInfo, StartOptions, Status, VERSION,
};
use crate::session::{Event as SessionEvent, Session, ViewerId};
use crate::status::{Event, Tracker};
use crate::{claude, hooks};

/// Frames a window may fall behind before it has to attach again.
const VIEWER_QUEUE: usize = 1024;

#[derive(Default)]
struct Engine {
    sessions: Mutex<HashMap<SessionId, Arc<Session>>>,
    viewers: Mutex<HashMap<ViewerId, SyncSender<Frame>>>,
    next_viewer: AtomicU64,
    /// Agents whose state is followed. When both are needed, `sessions` is locked first.
    agents: Mutex<HashMap<SessionId, Followed>>,
    next_request: AtomicU64,
    hook_port: u16,
}

struct Followed {
    token: String,
    tracker: Tracker,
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
    let engine = Arc::new_cyclic(|engine: &Weak<Engine>| {
        let engine = engine.clone();
        let port = hooks::listen(move |post| {
            if let Some(engine) = engine.upgrade() {
                engine.report(post);
            }
        });
        Engine { hook_port: port.unwrap_or_default(), ..Engine::default() }
    });
    if engine.hook_port == 0 {
        bail!("could not listen for agent events");
    }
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

fn secret() -> Result<String> {
    let mut bytes = [0; 32];
    File::open("/dev/urandom")?.read_exact(&mut bytes)?;
    Ok(bytes.iter().map(|byte| format!("{byte:02x}")).collect())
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
                    let Ok(Call { id, command }) = serde_json::from_slice(&data) else { break };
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
                return Ok(Message::Sessions { id, sessions: self.list() });
            }
            Command::Start(options) => self.start(options)?,
            Command::Attach { session } => self.session(&session)?.attach(viewer, sender.clone()),
            Command::Detach { session } => self.session(&session)?.detach(viewer),
            Command::Resize { session, cols, rows } => self.session(&session)?.resize(cols, rows)?,
            Command::Stop { session } => self.session(&session)?.stop(),
            Command::Answer { session, request, answer } => self.answer(&session, request, answer)?,
        }
        Ok(Message::Ok { id })
    }

    fn start(self: &Arc<Self>, options: StartOptions) -> Result<()> {
        // Held until the session is listed, so a program that ends at once is still removed after.
        let mut sessions = self.sessions.lock().unwrap();
        if sessions.contains_key(&options.session) {
            bail!("this session is already running");
        }
        let id = options.session.clone();
        let mut token = String::new();
        let mut extra = Vec::new();
        if let Some(agent) = options.agent {
            token = secret()?;
            extra = match agent {
                Agent::Claude => claude::arguments(self.hook_port),
            };
            // Listed first, because its events can arrive before `start` returns.
            let followed = Followed { token: token.clone(), tracker: Tracker::default() };
            self.agents.lock().unwrap().insert(id.clone(), followed);
        }
        let env = [(claude::TOKEN, token.as_str())];
        let env = if token.is_empty() { &[][..] } else { &env[..] };
        let (engine, session) = (self.clone(), id.clone());
        let started = Session::start(options, &extra, env, move |event| match event {
            SessionEvent::Title(title) => engine.titled(&session, &title),
            SessionEvent::Exited(code) => engine.ended(&session, code),
        });
        match started {
            Ok(session) => sessions.insert(id, Arc::new(session)),
            Err(error) => {
                self.agents.lock().unwrap().remove(&id);
                return Err(error);
            }
        };
        Ok(())
    }

    fn list(&self) -> Vec<SessionInfo> {
        let sessions = self.sessions.lock().unwrap();
        let agents = self.agents.lock().unwrap();
        let mut list: Vec<_> = sessions
            .values()
            .map(|session| SessionInfo {
                session: session.options.session.clone(),
                cwd: session.options.cwd.clone(),
                agent: session.options.agent,
                pid: session.pid,
                status: agents
                    .get(&session.options.session)
                    .map(|followed| followed.tracker.status().clone())
                    .unwrap_or_default(),
            })
            .collect();
        list.sort_by(|a, b| a.session.cmp(&b.session));
        list
    }

    /// Handles one event from an agent. A request stays here until it is answered.
    fn report(&self, mut post: hooks::Post) {
        let session = {
            let agents = self.agents.lock().unwrap();
            agents.iter().find(|(_, followed)| followed.token == post.token).map(|(session, _)| session.clone())
        };
        let Some(session) = session else { return post.reply("401 Unauthorized", "") };
        let ask = match claude::event(&post.body) {
            Some(Event::Ask(ask)) => ask,
            event => {
                if let Some(event) = event {
                    self.follow(&session, |tracker| tracker.apply(event));
                }
                return post.reply("200 OK", "");
            }
        };
        let Ok(reply) = post.later() else { return };
        let id = self.next_request.fetch_add(1, Ordering::Relaxed) + 1;
        self.follow(&session, |tracker| {
            tracker.ask(id, ask, Box::new(move |answer| reply(claude::decision(answer))));
            true
        });
        post.until_dropped();
        self.follow(&session, |tracker| tracker.withdrawn(id));
    }

    fn titled(&self, session: &str, title: &str) {
        if let Some(event) = claude::title(title) {
            self.follow(session, |tracker| tracker.apply(event));
        }
    }

    fn answer(&self, session: &str, request: u64, answer: Answer) -> Result<()> {
        let mut result = Err(anyhow!("this session is not running"));
        self.follow(session, |tracker| {
            result = tracker.answer(request, answer);
            result.is_ok()
        });
        result
    }

    /// Changes what is known about an agent and tells every window if it matters.
    fn follow(&self, session: &str, change: impl FnOnce(&mut Tracker) -> bool) {
        let mut agents = self.agents.lock().unwrap();
        let Some(followed) = agents.get_mut(session) else { return };
        if change(&mut followed.tracker) {
            // Sent under the lock, so windows see changes in the order they happened.
            let status: Status = followed.tracker.status().clone();
            self.tell(&Message::Status { session: session.to_owned(), status });
        }
    }

    fn ended(&self, session: &str, code: u32) {
        self.sessions.lock().unwrap().remove(session);
        self.agents.lock().unwrap().remove(session);
        self.tell(&Message::Exited { session: session.to_owned(), code });
        self.leave_if_unused();
    }

    fn tell(&self, message: &Message) {
        let frame = Frame::json(message);
        for viewer in self.viewers.lock().unwrap().values() {
            let _ = viewer.try_send(frame.clone());
        }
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
