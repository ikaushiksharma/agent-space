//! The window's connection to the background engine. Starts the engine when none is running.

use std::collections::HashMap;
use std::io::BufReader;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::{Command as Process, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::thread;
use std::time::{Duration, Instant};

use agent_engine::protocol::{Call, Command, Desk, Frame, Message, SessionId, SessionInfo, Status, VERSION};
use agent_engine::server;
use anyhow::{Context, Result, bail, ensure};
use serde::Serialize;
use tauri::ipc::Channel;

use crate::launch;
use crate::notify::Alerts;
use crate::screen::{Screen, TerminalData};

type Emit = Box<dyn Fn(&str, serde_json::Value) + Send + Sync>;
/// Gets all sessions, and whether text is hidden.
type OnChange = Box<dyn Fn(&[SessionInfo], bool) + Send + Sync>;

/// The error for an engine that another version of the app left running. The window looks for it.
pub const OUTDATED: &str = "outdated-engine";

const REPLY_TIMEOUT: Duration = Duration::from_secs(10);
const START_TIMEOUT: Duration = Duration::from_secs(5);
/// Longer than the engine waits before it forces an agent to end.
const STOP_TIMEOUT: Duration = Duration::from_secs(12);
/// Leaves the window time for clicks and keys while an agent writes faster than it can draw.
const CATCH_UP: Duration = Duration::from_millis(250);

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
    /// Sends news to the window.
    emit: Emit,
    /// The engine to start when none is running.
    program: PathBuf,
    /// The name under which macOS runs it. Without one it is started directly, as tests do.
    job: Option<String>,
    folder: PathBuf,
    connection: Mutex<Option<Connection>>,
    /// The terminals on screen.
    shown: Mutex<HashMap<SessionId, Screen>>,
    alerts: Alerts,
    /// All sessions as last heard, for the menu bar. The window may be asleep.
    sessions: Mutex<Vec<SessionInfo>>,
    on_change: OnceLock<OnChange>,
    /// The app is being removed.
    closed: AtomicBool,
}

struct Connection {
    stream: UnixStream,
    next: u64,
    waiting: Arc<Mutex<HashMap<u64, Sender<Message>>>>,
}

impl Engine {
    pub fn new(program: PathBuf, job: Option<String>, folder: PathBuf, emit: Emit) -> Self {
        Self(Arc::new(Inner {
            emit,
            program,
            job,
            folder,
            connection: Mutex::default(),
            shown: Mutex::default(),
            alerts: Alerts::default(),
            sessions: Mutex::default(),
            on_change: OnceLock::new(),
            closed: AtomicBool::default(),
        }))
    }

    pub fn on_change(&self, use_sessions: impl Fn(&[SessionInfo], bool) + Send + Sync + 'static) {
        let _ = self.0.on_change.set(Box::new(use_sessions));
    }

    fn change(&self, change: impl FnOnce(&mut Vec<SessionInfo>)) {
        let mut sessions = self.0.sessions.lock().unwrap();
        change(&mut sessions);
        if let Some(use_sessions) = self.0.on_change.get() {
            use_sessions(&sessions, self.0.alerts.hides_text());
        }
    }

    pub fn show(&self, session: SessionId, output: Channel<TerminalData>) {
        self.0.shown.lock().unwrap().insert(session, Screen::new(output));
    }

    /// The window has drawn what it got. `output` tells which terminal, in case another took its place.
    pub fn drawn(&self, session: SessionId, output: u32) {
        let mut shown = self.0.shown.lock().unwrap();
        let Some(screen) = shown.get_mut(&session).filter(|screen| screen.id() == output) else { return };
        if screen.drawn() {
            let engine = self.clone();
            thread::spawn(move || {
                thread::sleep(CATCH_UP);
                if engine.0.shown.lock().unwrap().contains_key(&session) {
                    let _ = engine.ask(Command::Attach { session });
                }
            });
        }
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

    pub fn lost(&self) -> Result<Vec<Desk>> {
        match self.ask(Command::Lost)? {
            Message::Lost { desks, .. } => Ok(desks),
            _ => bail!("the engine sent an unexpected answer"),
        }
    }

    pub fn pid(&self) -> Result<u32> {
        match self.ask(Command::Hello)? {
            Message::Hello { pid, .. } => Ok(pid),
            _ => bail!("the engine sent an unexpected answer"),
        }
    }

    pub fn input(&self, session: SessionId, data: Vec<u8>) -> Result<()> {
        let mut connection = self.connected()?;
        let stream = &mut connection.as_mut().context("not connected")?.stream;
        Ok(Frame::Input(session, data).write(stream)?)
    }

    fn connected(&self) -> Result<MutexGuard<'_, Option<Connection>>> {
        let mut connection = self.0.connection.lock().unwrap();
        ensure!(!self.0.closed.load(Ordering::Relaxed), "the app is being removed");
        if connection.is_none() {
            *connection = Some(self.connect()?);
        }
        Ok(connection)
    }

    fn connect(&self) -> Result<Connection> {
        let (connection, version) = self.link()?;
        if version != VERSION {
            connection.close();
            bail!(OUTDATED);
        }
        Ok(connection)
    }

    /// Connects to whichever engine is running and tells its version.
    fn link(&self) -> Result<(Connection, u32)> {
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
                engine.change(Vec::clear);
                engine.emit("engine-lost", ());
            }
        });
        let Message::Hello { version, .. } = connection.wait(Command::Hello)? else {
            bail!("the engine sent an unexpected answer")
        };
        Ok((connection, version))
    }

    /// Ends an engine that another version of the app left running. Returns the sessions it had,
    /// so their chats can go on in a new one.
    pub fn retire(&self) -> Result<Vec<SessionInfo>> {
        // Held throughout, so nothing else connects in between.
        let current = self.0.connection.lock().unwrap();
        ensure!(current.is_none(), "the engine is already up to date");
        let (old, version) = self.link()?;
        if version == VERSION {
            old.close();
            return Ok(Vec::new());
        }
        self.end(old)
    }

    /// Stops all sessions and the engine, for good. Tells whether it was the real app's engine.
    pub fn shut_down(&self) -> Result<bool> {
        let mut current = self.0.connection.lock().unwrap();
        // An idle engine leaves as soon as its last window does, so the open connection is used.
        let engine = match current.take() {
            Some(engine) => Some(engine),
            None if server::is_running(&self.0.folder) => Some(self.link()?.0),
            None => None,
        };
        if let Some(engine) = engine {
            self.end(engine)?;
        }
        // The window may still ask for something, and that must not start a new engine.
        self.0.closed.store(true, Ordering::Relaxed);
        if let Some(job) = &self.0.job {
            launch::forget(job);
        }
        Ok(self.0.job.is_some())
    }

    pub fn folder(&self) -> &Path {
        &self.0.folder
    }

    /// Notifications don't tell what they are about while text is hidden.
    pub fn hide_text(&self, hidden: bool) {
        self.0.alerts.hide_text(hidden);
        self.change(|_| {});
    }

    /// Stops an engine's sessions and waits until it has left.
    fn end(&self, mut old: Connection) -> Result<Vec<SessionInfo>> {
        let sessions = old.sessions()?;
        for session in &sessions {
            old.wait(Command::Stop { session: session.session.clone() })?;
        }
        let deadline = Instant::now() + STOP_TIMEOUT;
        while !old.sessions()?.is_empty() {
            ensure!(Instant::now() < deadline, "an agent did not stop");
            thread::sleep(Duration::from_millis(100));
        }
        old.close();
        // An engine leaves once it has no sessions and no window.
        let deadline = Instant::now() + START_TIMEOUT;
        while !self.has_left() {
            ensure!(Instant::now() < deadline, "the engine did not stop");
            thread::sleep(Duration::from_millis(50));
        }
        Ok(sessions)
    }

    /// While an engine ends, its socket can still take a connection for a moment.
    fn has_left(&self) -> bool {
        !server::is_running(&self.0.folder) && UnixStream::connect(self.0.folder.join("engine.sock")).is_err()
    }

    fn emit(&self, event: &str, payload: impl Serialize) {
        (self.0.emit)(event, serde_json::to_value(payload).unwrap_or_default());
    }

    fn open(&self) -> Result<UnixStream> {
        let socket = self.0.folder.join("engine.sock");
        if let Ok(stream) = UnixStream::connect(&socket) {
            return Ok(stream);
        }
        // One that runs but doesn't answer yet is waited for, never replaced.
        if !server::is_running(&self.0.folder) {
            self.start()?;
        }

        let deadline = Instant::now() + START_TIMEOUT;
        loop {
            match UnixStream::connect(&socket) {
                Ok(stream) => return Ok(stream),
                Err(error) if Instant::now() > deadline => return Err(error).context("the engine did not start"),
                Err(_) => thread::sleep(Duration::from_millis(20)),
            }
        }
    }

    fn start(&self) -> Result<()> {
        let Inner { program, job, folder, .. } = &*self.0;
        if let Some(job) = job {
            return launch::start(program, folder, job);
        }
        let mut process = Process::new(program);
        process.arg(folder).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
        let mut process = process.spawn().with_context(|| format!("could not start {}", program.display()))?;
        thread::spawn(move || process.wait());
        Ok(())
    }

    fn receive(&self, frame: Frame, waiting: &Mutex<HashMap<u64, Sender<Message>>>) {
        match frame {
            Frame::Replay(session, data) => self.draw(&session, |screen| screen.replay(data)),
            Frame::Output(session, data) => self.draw(&session, |screen| screen.output(&data)),
            Frame::Input(..) => {}
            Frame::Json(data) => match serde_json::from_slice(&data) {
                Ok(Message::Exited { session, code }) => {
                    self.hide(&session);
                    self.0.alerts.ended(&session);
                    self.change(|known| known.retain(|info| info.session != session));
                    self.emit("session-exited", Exited { session, code });
                }
                Ok(Message::Status { session, status }) => {
                    self.0.alerts.update(&session, &status, false);
                    self.change(|known| {
                        if let Some(info) = known.iter_mut().find(|info| info.session == session) {
                            info.status.clone_from(&status);
                        }
                    });
                    self.emit("session-status", Changed { session, status });
                }
                Ok(Message::Lagged { session }) => {
                    // Asking waits for a reply that this thread has to read, so ask from another one.
                    let engine = self.clone();
                    thread::spawn(move || {
                        let _ = engine.ask(Command::Attach { session });
                        // News may have been dropped as well, so the window lists everything again.
                        engine.emit("engine-lagged", ());
                    });
                }
                Ok(
                    message @ (Message::Ok { id }
                    | Message::Hello { id, .. }
                    | Message::Sessions { id, .. }
                    | Message::Lost { id, .. }
                    | Message::Error { id, .. }),
                ) => {
                    if let Message::Sessions { sessions, .. } = &message {
                        self.change(|known| known.clone_from(sessions));
                    }
                    if let Some(reply) = waiting.lock().unwrap().remove(&id) {
                        let _ = reply.send(message);
                    }
                }
                Err(_) => {}
            },
        }
    }

    fn draw(&self, session: &str, draw: impl FnOnce(&mut Screen)) {
        if let Some(screen) = self.0.shown.lock().unwrap().get_mut(session) {
            draw(screen);
        }
    }
}

impl Connection {
    fn wait(&mut self, command: Command) -> Result<Message> {
        match self.send(command)?.recv_timeout(REPLY_TIMEOUT).context("the engine did not answer")? {
            Message::Error { message, .. } => bail!(message),
            message => Ok(message),
        }
    }

    fn sessions(&mut self) -> Result<Vec<SessionInfo>> {
        match self.wait(Command::List)? {
            Message::Sessions { sessions, .. } => Ok(sessions),
            _ => bail!("the engine sent an unexpected answer"),
        }
    }

    fn close(&self) {
        let _ = self.stream.shutdown(std::net::Shutdown::Both);
    }

    fn send(&mut self, command: Command) -> Result<std::sync::mpsc::Receiver<Message>> {
        self.next += 1;
        let (sender, reply) = channel();
        self.waiting.lock().unwrap().insert(self.next, sender);
        Frame::json(&Call { id: self.next, command }).write(&mut self.stream)?;
        Ok(reply)
    }
}

#[cfg(test)]
mod tests {
    use agent_engine::protocol::StartOptions;

    use super::*;

    /// Needs the engine of an earlier version, so it only runs when asked:
    /// `OLD_ENGINE=<program> NEW_ENGINE=<program> cargo test -p agent-space -- --ignored`
    #[test]
    #[ignore]
    fn an_earlier_engine_is_replaced() {
        let program = |name| PathBuf::from(std::env::var_os(name).expect(name));
        let folder = std::env::temp_dir().join(format!("as-retire-{}", std::process::id()));
        let mut old = Process::new(program("OLD_ENGINE")).arg(&folder).spawn().unwrap();
        let engine = Engine::new(program("NEW_ENGINE"), None, folder.clone(), Box::new(|_, _| {}));
        let deadline = Instant::now() + START_TIMEOUT;
        while !folder.join("engine.sock").exists() {
            assert!(Instant::now() < deadline);
            thread::sleep(Duration::from_millis(20));
        }
        thread::sleep(Duration::from_millis(100));

        let options = StartOptions {
            session: "mine".into(),
            cwd: "/".into(),
            argv: vec!["/bin/cat".into()],
            agent: None,
            chat: None,
            cols: 80,
            rows: 24,
        };
        let (mut window, version) = engine.link().unwrap();
        assert!(version < VERSION);
        window.wait(Command::Start(options.clone())).unwrap();
        window.close();

        assert_eq!(engine.list().unwrap_err().to_string(), OUTDATED);
        let sessions = engine.retire().unwrap();
        assert_eq!((sessions.len(), sessions[0].session.as_str(), sessions[0].cwd.as_str()), (1, "mine", "/"));
        assert!(old.wait().unwrap().success(), "the earlier engine should have left by itself");
        assert!(engine.list().unwrap().is_empty());
        engine.ask(Command::Start(options)).unwrap();
        assert_eq!(engine.list().unwrap().len(), 1);
        assert!(engine.retire().is_err(), "an engine of this version must never be stopped");
        assert!(!engine.shut_down().unwrap(), "it has no job");
        assert!(!server::is_running(&folder));
        assert!(engine.list().is_err(), "nothing may start again");
        let _ = std::fs::remove_dir_all(folder);
    }

    /// Adds a job to macOS for a moment, so it only runs when asked. `RUN` is a command whose output
    /// is shown: `NEW_ENGINE=<program> RUN=<command> cargo test -p agent-space -- --ignored job --nocapture`
    #[test]
    #[ignore]
    fn macos_runs_the_engine_as_a_job() {
        let program = PathBuf::from(std::env::var_os("NEW_ENGINE").expect("NEW_ENGINE"));
        let run = std::env::var("RUN").unwrap_or_else(|_| "true".into());
        let folder = std::env::temp_dir().join(format!("as job & {}", std::process::id()));
        let job = format!("dev.kaushik.agentspace.test-{}", std::process::id());
        let start = || Engine::new(program.clone(), Some(job.clone()), folder.clone(), Box::new(|_, _| {}));
        let output = folder.join("output");

        let engine = start();
        let first = engine.pid().unwrap();
        let second = start();
        assert_eq!(second.pid().unwrap(), first, "a second window uses the same engine");
        let parent = Process::new("/bin/ps").args(["-o", "ppid=", "-p", &first.to_string()]).output().unwrap();
        assert_eq!(String::from_utf8_lossy(&parent.stdout).trim(), "1");
        let argv = vec!["/bin/sh".into(), "-c".into(), format!("{run} > '{}' 2>&1", output.display())];
        let options =
            StartOptions { session: "job".into(), cwd: "/".into(), argv, agent: None, chat: None, cols: 80, rows: 24 };
        engine.ask(Command::Start(options)).unwrap();
        let deadline = Instant::now() + REPLY_TIMEOUT;
        while !engine.list().unwrap().is_empty() {
            assert!(Instant::now() < deadline);
            thread::sleep(Duration::from_millis(50));
        }
        println!("{}", std::fs::read_to_string(&output).unwrap());

        // It leaves with its last window, and the job can start again.
        for window in [engine, second] {
            window.0.connection.lock().unwrap().take().unwrap().close();
        }
        let deadline = Instant::now() + START_TIMEOUT;
        let engine = start();
        while !engine.has_left() {
            assert!(Instant::now() < deadline);
            thread::sleep(Duration::from_millis(50));
        }
        let again = Instant::now();
        assert_ne!(engine.pid().unwrap(), first);
        assert!(again.elapsed() < Duration::from_secs(3), "{:?}", again.elapsed());
        assert!(engine.shut_down().unwrap());
        assert!(!launch::is_known(&job));
        let _ = std::fs::remove_dir_all(folder);
    }
}
