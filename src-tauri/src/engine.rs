//! The window's connection to the background engine. Starts the engine when none is running.

use std::collections::HashMap;
use std::io::BufReader;
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::process::{Command as Process, Stdio};
use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread;
use std::time::{Duration, Instant};

use agent_engine::protocol::{Call, Command, Frame, Message, SessionId, SessionInfo, Status, VERSION};
use anyhow::{Context, Result, bail, ensure};
use serde::Serialize;
use tauri::ipc::{Channel, InvokeResponseBody, IpcResponse};
use tauri::{AppHandle, Emitter};

use crate::notify::Alerts;

const REPLY_TIMEOUT: Duration = Duration::from_secs(10);
const START_TIMEOUT: Duration = Duration::from_secs(5);

/// Terminal bytes for the window: one byte that says whether this is a replay, then the bytes.
pub struct TerminalData(Vec<u8>);

impl TerminalData {
    fn new(replay: bool, data: &[u8]) -> Self {
        Self([&[u8::from(replay)], data].concat())
    }
}

impl IpcResponse for TerminalData {
    fn body(self) -> tauri::Result<InvokeResponseBody> {
        Ok(InvokeResponseBody::Raw(self.0))
    }
}

#[derive(Clone, Serialize)]
struct Exited {
    session: SessionId,
    code: u32,
}

#[derive(Clone, Serialize)]
struct Changed {
    session: SessionId,
    status: Status,
}

#[derive(Clone)]
pub struct Engine(Arc<Inner>);

struct Inner {
    app: AppHandle,
    folder: PathBuf,
    connection: Mutex<Option<Connection>>,
    /// The terminals on screen.
    shown: Mutex<HashMap<SessionId, Channel<TerminalData>>>,
    alerts: Alerts,
}

struct Connection {
    stream: UnixStream,
    next: u64,
    waiting: Arc<Mutex<HashMap<u64, Sender<Message>>>>,
}

impl Engine {
    pub fn new(app: AppHandle, folder: PathBuf) -> Self {
        Self(Arc::new(Inner {
            app,
            folder,
            connection: Mutex::default(),
            shown: Mutex::default(),
            alerts: Alerts::default(),
        }))
    }

    pub fn show(&self, session: SessionId, output: Channel<TerminalData>) {
        self.0.shown.lock().unwrap().insert(session, output);
    }

    pub fn hide(&self, session: &str) {
        self.0.shown.lock().unwrap().remove(session);
    }

    pub fn ask(&self, command: Command) -> Result<Message> {
        let reply = self.connected()?.as_mut().context("not connected")?.send(command)?;
        match reply.recv_timeout(REPLY_TIMEOUT).context("the engine did not answer")? {
            Message::Error { message, .. } => bail!(message),
            message => Ok(message),
        }
    }

    pub fn list(&self) -> Result<Vec<SessionInfo>> {
        let Message::Sessions { sessions, .. } = self.ask(Command::List)? else {
            bail!("the engine sent an unexpected answer")
        };
        for session in &sessions {
            self.0.alerts.update(&session.session, &session.status, true);
        }
        Ok(sessions)
    }

    pub fn input(&self, session: SessionId, data: Vec<u8>) -> Result<()> {
        let mut connection = self.connected()?;
        let stream = &mut connection.as_mut().context("not connected")?.stream;
        Ok(Frame::Input(session, data).write(stream)?)
    }

    fn connected(&self) -> Result<MutexGuard<'_, Option<Connection>>> {
        let mut connection = self.0.connection.lock().unwrap();
        if connection.is_none() {
            *connection = Some(self.connect()?);
        }
        Ok(connection)
    }

    fn connect(&self) -> Result<Connection> {
        let stream = self.open()?;
        let waiting = Arc::new(Mutex::new(HashMap::new()));
        let mut connection = Connection { stream: stream.try_clone()?, next: 0, waiting: waiting.clone() };
        let engine = self.clone();
        thread::spawn(move || {
            let mut input = BufReader::new(stream);
            while let Ok(frame) = Frame::read(&mut input) {
                engine.receive(frame, &waiting);
            }
            // Dropping the senders ends every wait at once. The next request connects again.
            waiting.lock().unwrap().clear();
            let ours = |connection: &mut Connection| Arc::ptr_eq(&connection.waiting, &waiting);
            if engine.0.connection.lock().unwrap().take_if(ours).is_some() {
                let _ = engine.0.app.emit("engine-lost", ());
            }
        });
        match connection.send(Command::Hello)?.recv_timeout(REPLY_TIMEOUT)? {
            Message::Hello { version: VERSION, .. } => Ok(connection),
            _ => {
                let _ = connection.stream.shutdown(std::net::Shutdown::Both);
                bail!(
                    "Agents started by another version of the app are still running. Stop them there, then open this one again."
                )
            }
        }
    }

    fn open(&self) -> Result<UnixStream> {
        let socket = self.0.folder.join("engine.sock");
        if let Ok(stream) = UnixStream::connect(&socket) {
            return Ok(stream);
        }
        let program = std::env::current_exe()?.with_file_name("agent-engine");
        ensure!(program.exists(), "the engine is missing at {}", program.display());
        let mut process = Process::new(program)
            .arg(&self.0.folder)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .context("could not start the engine")?;
        thread::spawn(move || process.wait());

        let deadline = Instant::now() + START_TIMEOUT;
        loop {
            match UnixStream::connect(&socket) {
                Ok(stream) => return Ok(stream),
                Err(error) if Instant::now() > deadline => return Err(error).context("the engine did not start"),
                Err(_) => thread::sleep(Duration::from_millis(20)),
            }
        }
    }

    fn receive(&self, frame: Frame, waiting: &Mutex<HashMap<u64, Sender<Message>>>) {
        match frame {
            Frame::Replay(session, data) => self.draw(&session, true, &data),
            Frame::Output(session, data) => self.draw(&session, false, &data),
            Frame::Input(..) => {}
            Frame::Json(data) => match serde_json::from_slice(&data) {
                Ok(Message::Exited { session, code }) => {
                    self.hide(&session);
                    self.0.alerts.ended(&session);
                    let _ = self.0.app.emit("session-exited", Exited { session, code });
                }
                Ok(Message::Status { session, status }) => {
                    self.0.alerts.update(&session, &status, false);
                    let _ = self.0.app.emit("session-status", Changed { session, status });
                }
                Ok(Message::Lagged { session }) => {
                    // Asking waits for a reply that this thread has to read, so ask from another one.
                    let engine = self.clone();
                    thread::spawn(move || {
                        let _ = engine.ask(Command::Attach { session });
                        // News may have been dropped as well, so the window lists everything again.
                        let _ = engine.0.app.emit("engine-lagged", ());
                    });
                }
                Ok(
                    message @ (Message::Ok { id }
                    | Message::Hello { id, .. }
                    | Message::Sessions { id, .. }
                    | Message::Error { id, .. }),
                ) => {
                    if let Some(reply) = waiting.lock().unwrap().remove(&id) {
                        let _ = reply.send(message);
                    }
                }
                Err(_) => {}
            },
        }
    }

    fn draw(&self, session: &str, replay: bool, data: &[u8]) {
        if let Some(output) = self.0.shown.lock().unwrap().get(session) {
            let _ = output.send(TerminalData::new(replay, data));
        }
    }
}

impl Connection {
    fn send(&mut self, command: Command) -> Result<std::sync::mpsc::Receiver<Message>> {
        self.next += 1;
        let (sender, reply) = channel();
        self.waiting.lock().unwrap().insert(self.next, sender);
        Frame::json(&Call { id: self.next, command }).write(&mut self.stream)?;
        Ok(reply)
    }
}
