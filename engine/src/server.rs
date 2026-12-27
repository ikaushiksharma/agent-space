//! Accepts windows on the socket, routes their requests to sessions, and tells them what agents do.

use std::collections::HashMap;
use std::fs::{self, File, OpenOptions};
use std::io::{BufReader, Read};
use std::os::fd::AsRawFd;
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{SyncSender, sync_channel};
use std::sync::{Arc, Mutex, Weak};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result, anyhow, bail};

use crate::desks::Desks;
use crate::protocol::{
    Agent, Answer, Call, Command, Desk, Frame, Message, SessionId, SessionInfo, StartOptions, Status, VERSION,
};
use crate::session::{Event as SessionEvent, Exit, Session, ViewerId};
use crate::status::{Event, Tracker};
use crate::{claude, codex, hooks, relay};

/// Frames a window may fall behind before it has to attach again.
const VIEWER_QUEUE: usize = 1024;
const CODEX_SOCKET: &str = "codex-";
const CODEX_START: Duration = Duration::from_secs(15);

#[derive(Default)]
struct Engine {
    sessions: Mutex<HashMap<SessionId, Arc<Session>>>,
    viewers: Mutex<HashMap<ViewerId, SyncSender<Frame>>>,
    next_viewer: AtomicU64,
    /// Agents whose state is followed. When both are needed, `sessions` is locked first.
    agents: Mutex<HashMap<SessionId, Followed>>,
    next_request: AtomicU64,
    hook_port: u16,
    folder: PathBuf,
    /// Locked last.
    desks: Desks,
    /// The one server behind all Codex sessions. Runs only while there are any.
    codex_server: Mutex<Option<(PathBuf, Session)>>,
    /// Codex servers that have not ended yet. One that is busy takes a while to stop.
    codex_running: AtomicU64,
    next_socket: AtomicU64,
}

struct Followed {
    agent: Agent,
    cwd: String,
    /// Proves that an event comes from this session.
    token: String,
    /// The agent's own ID for its chat.
    chat: Option<String>,
    started: u64,
    tracker: Tracker,
    /// The socket of this session's relay, for Codex.
    relay: Option<PathBuf>,
}

/// One Codex terminal's connection to the shared server.
struct CodexLink {
    engine: Weak<Engine>,
    session: SessionId,
    conversation: codex::Conversation,
    injector: relay::Injector,
    /// Codex's IDs for open requests, and ours.
    asked: Vec<(serde_json::Value, u64)>,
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
    clear_codex(folder);
    let listener = UnixListener::bind(&socket).context("could not open the socket")?;
    let engine = Arc::new_cyclic(|engine: &Weak<Engine>| {
        let engine = engine.clone();
        let port = hooks::listen(move |post| {
            if let Some(engine) = engine.upgrade() {
                engine.report(post);
            }
        });
        Engine {
            hook_port: port.unwrap_or_default(),
            folder: folder.to_owned(),
            desks: Desks::open(folder),
            ..Engine::default()
        }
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

/// Ends Codex servers that an earlier engine left behind when it crashed.
fn clear_codex(folder: &Path) {
    for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
        let name = entry.file_name();
        let name = name.to_string_lossy();
        let number = name.strip_prefix(CODEX_SOCKET).and_then(|rest| rest.strip_suffix(".sock"));
        if number.is_none_or(|number| number.parse::<u64>().is_err()) {
            continue;
        }
        if let Some(pid) = UnixStream::connect(entry.path()).ok().and_then(|server| listener_pid(&server)) {
            unsafe { libc::kill(pid, libc::SIGKILL) };
        }
        let _ = fs::remove_file(entry.path());
    }
}

/// The program that listens at the other end.
fn listener_pid(stream: &UnixStream) -> Option<libc::pid_t> {
    let mut pid: libc::pid_t = 0;
    let mut size = size_of_val(&pid) as libc::socklen_t;
    let (level, name) = (libc::SOL_LOCAL, libc::LOCAL_PEERPID);
    let result = unsafe { libc::getsockopt(stream.as_raw_fd(), level, name, (&raw mut pid).cast(), &raw mut size) };
    (result == 0 && pid > 0).then_some(pid)
}

/// Whether an engine owns this folder, also while it is too busy to answer.
pub fn is_running(folder: &Path) -> bool {
    folder.exists() && lock(&folder.join("engine.lock")).is_ok_and(|lock| lock.is_none())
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
            Command::Lost => {
                let sessions = self.sessions.lock().unwrap();
                return Ok(Message::Lost { id, desks: self.desks.lost(|session| sessions.contains_key(session)) });
            }
            Command::Forget { sessions } => self.desks.forget(&sessions),
        }
        Ok(Message::Ok { id })
    }

    fn start(self: &Arc<Self>, options: StartOptions) -> Result<()> {
        let id = options.session.clone();
        if self.sessions.lock().unwrap().contains_key(&id) {
            bail!("this session is already running");
        }
        let token = secret()?;
        if let Some(agent) = options.agent {
            // Listed first, because its events can arrive before it is seen to run, and because the
            // Codex server stops when no Codex session is listed.
            let started = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_millis() as u64;
            let tracker = Tracker::default();
            let (cwd, chat) = (options.cwd.clone(), options.chat.clone());
            let followed = Followed { agent, cwd, token: token.clone(), chat, started, tracker, relay: None };
            self.agents.lock().unwrap().insert(id.clone(), followed);
        }
        let result = self.launch(options, &token);
        if result.is_err() {
            self.forget(&id);
        }
        result
    }

    fn launch(self: &Arc<Self>, options: StartOptions, token: &str) -> Result<()> {
        let id = options.session.clone();
        let mut env = Vec::new();
        let extra = match options.agent {
            Some(Agent::Claude) => {
                env.push((claude::TOKEN, token));
                claude::arguments(self.hook_port)
            }
            Some(Agent::Codex) => codex::arguments(&self.codex_relay(&id)?),
            None => Vec::new(),
        };
        // Held until the session is listed, so a program that ends at once is still removed after.
        let mut sessions = self.sessions.lock().unwrap();
        let (engine, session) = (self.clone(), id.clone());
        let started = Session::start(options, &extra, &env, move |event| match event {
            SessionEvent::Title(title) => engine.titled(&session, &title),
            SessionEvent::Exited(exit) => engine.ended(&session, exit),
        })?;
        self.remember(&id);
        sessions.insert(id, Arc::new(started));
        Ok(())
    }

    /// Stops following a session, and stops the Codex server after its last one.
    fn forget(&self, session: &str) {
        let mut agents = self.agents.lock().unwrap();
        let Some(followed) = agents.remove(session) else { return };
        let last = !agents.values().any(|other| other.agent == followed.agent);
        drop(agents);
        if let Some(relay) = followed.relay {
            // The relay waits for a connection. This last one lets it notice that it is over.
            let _ = UnixStream::connect(&relay);
            let _ = fs::remove_file(&relay);
        }
        if followed.agent == Agent::Codex
            && last
            && let Some((socket, server)) = self.codex_server.lock().unwrap().take()
        {
            server.stop();
            let _ = fs::remove_file(socket);
        }
    }

    /// Opens a private way to the Codex server for one terminal, and returns its socket.
    fn codex_relay(self: &Arc<Self>, session: &str) -> Result<String> {
        let server = self.codex_server()?;
        let socket = self.codex_socket();
        if let Some(followed) = self.agents.lock().unwrap().get_mut(session) {
            followed.relay = Some(socket.clone());
        }
        let (engine, session) = (Arc::downgrade(self), session.to_owned());
        relay::listen(&socket, server, move |injector| {
            engine.upgrade()?.agents.lock().unwrap().contains_key(&session).then(|| CodexLink {
                engine: engine.clone(),
                session: session.clone(),
                conversation: codex::Conversation::default(),
                injector,
                asked: Vec::new(),
            })
        })
        .context("could not open a socket for Codex")?;
        Ok(socket.to_string_lossy().into_owned())
    }

    /// Starts the Codex server unless it is running, and returns its socket.
    fn codex_server(self: &Arc<Self>) -> Result<PathBuf> {
        let mut server = self.codex_server.lock().unwrap();
        if let Some((socket, _)) = server.as_ref().filter(|(_, server)| !server.has_ended()) {
            return Ok(socket.clone());
        }
        // A new name each time, because an earlier server may still be stopping.
        let socket = self.codex_socket();
        let options = StartOptions {
            session: "codex-server".into(),
            cwd: std::env::var("HOME").unwrap_or_else(|_| "/".into()),
            argv: codex::server(&socket.to_string_lossy()),
            agent: None,
            chat: None,
            cols: 80,
            rows: 24,
        };
        let engine = self.clone();
        self.codex_running.fetch_add(1, Ordering::SeqCst);
        let started = Session::start(options, &[], &[], move |event| {
            if let SessionEvent::Exited(_) = event {
                engine.codex_running.fetch_sub(1, Ordering::SeqCst);
                engine.leave_if_unused();
            }
        })
        .inspect_err(|_| {
            self.codex_running.fetch_sub(1, Ordering::SeqCst);
        })?;
        let deadline = Instant::now() + CODEX_START;
        while UnixStream::connect(&socket).is_err() {
            if Instant::now() > deadline || started.has_ended() {
                started.stop();
                bail!("Codex could not be started. Check that `codex` works in Terminal.");
            }
            thread::sleep(Duration::from_millis(30));
        }
        *server = Some((socket.clone(), started));
        Ok(socket)
    }

    /// Socket paths have to be short, so these are numbered.
    fn codex_socket(&self) -> PathBuf {
        let number = self.next_socket.fetch_add(1, Ordering::Relaxed);
        self.folder.join(format!("{CODEX_SOCKET}{number}.sock"))
    }

    fn list(&self) -> Vec<SessionInfo> {
        let sessions = self.sessions.lock().unwrap();
        let agents = self.agents.lock().unwrap();
        let mut list: Vec<_> = sessions
            .values()
            .map(|session| {
                let followed = agents.get(&session.options.session);
                let (cols, rows) = session.size();
                SessionInfo {
                    session: session.options.session.clone(),
                    cwd: session.options.cwd.clone(),
                    agent: session.options.agent,
                    pid: session.pid,
                    cols,
                    rows,
                    chat: followed.and_then(|followed| followed.chat.clone()),
                    started: followed.map_or(0, |followed| followed.started),
                    status: followed.map(|followed| followed.tracker.status().clone()).unwrap_or_default(),
                }
            })
            .collect();
        list.sort_by(|a, b| (a.started, &a.session).cmp(&(b.started, &b.session)));
        list
    }

    /// Handles one event from an agent. A request stays here until it is answered.
    fn report(&self, mut post: hooks::Post) {
        let session = {
            let agents = self.agents.lock().unwrap();
            agents.iter().find(|(_, followed)| followed.token == post.token).map(|(session, _)| session.clone())
        };
        let Some(session) = session else { return post.reply("401 Unauthorized", "") };
        let Some((chat, event)) = claude::event(&post.body) else { return post.reply("200 OK", "") };
        self.chat(&session, chat);
        let ask = match event {
            Some(Event::Ask(ask)) => ask,
            event => {
                if let Some(event) = event {
                    self.follow(&session, |tracker| tracker.apply(event));
                }
                return post.reply("200 OK", "");
            }
        };
        let Ok(reply) = post.later() else { return };
        let id = self.request_id();
        self.follow(&session, |tracker| {
            tracker.ask(id, ask, Box::new(move |answer| reply(claude::decision(answer))));
            true
        });
        post.until_dropped();
        self.follow(&session, |tracker| tracker.withdrawn(id));
    }

    fn request_id(&self) -> u64 {
        self.next_request.fetch_add(1, Ordering::Relaxed) + 1
    }

    fn chat(&self, session: &str, chat: String) {
        if !chat.is_empty()
            && let Some(followed) = self.agents.lock().unwrap().get_mut(session)
        {
            followed.chat = Some(chat);
        } else {
            return;
        }
        self.remember(session);
    }

    /// Notes what it takes to bring this session back. Without a chat there is nothing to bring back.
    fn remember(&self, session: &str) {
        let agents = self.agents.lock().unwrap();
        let Some(followed) = agents.get(session) else { return };
        if let Some(chat) = followed.chat.clone() {
            let name = followed.tracker.status().name.clone();
            let (agent, cwd) = (followed.agent, followed.cwd.clone());
            self.desks.keep(Desk { session: session.to_owned(), agent, chat, cwd, name });
        }
    }

    fn titled(&self, session: &str, title: &str) {
        let is_claude = self.agents.lock().unwrap().get(session).is_some_and(|it| it.agent == Agent::Claude);
        if is_claude && let Some(event) = claude::title(title) {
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
            drop(agents);
            self.remember(session);
        }
    }

    fn ended(&self, session: &str, exit: Exit) {
        self.sessions.lock().unwrap().remove(session);
        self.forget(session);
        // After it is no longer followed, so that a late event can't add it again.
        if !exit.was_cut_off {
            self.desks.forget(&[session.to_owned()]);
        }
        self.tell(&Message::Exited { session: session.to_owned(), code: exit.code });
        self.leave_if_unused();
    }

    fn tell(&self, message: &Message) {
        let frame = Frame::json(message);
        for viewer in self.viewers.lock().unwrap().values() {
            let _ = viewer.try_send(frame.clone());
        }
    }

    /// Ends the engine once no window is open and nothing it started is running.
    fn leave_if_unused(&self) {
        let sessions = self.sessions.lock().unwrap();
        let codex_ended = self.codex_running.load(Ordering::SeqCst) == 0;
        if sessions.is_empty() && codex_ended && self.viewers.lock().unwrap().is_empty() {
            std::process::exit(0);
        }
    }

    fn session(&self, id: &str) -> Result<Arc<Session>> {
        self.sessions.lock().unwrap().get(id).cloned().context("this session is not running")
    }
}

impl relay::Reader for CodexLink {
    fn terminal_said(&mut self, message: &[u8]) {
        self.conversation.terminal_said(message);
    }

    fn server_said(&mut self, message: &[u8]) {
        let signals = self.conversation.server_said(message);
        let Some(engine) = self.engine.upgrade().filter(|_| !signals.is_empty()) else { return };
        for signal in signals {
            match signal {
                codex::Signal::Event(event) => engine.follow(&self.session, |tracker| tracker.apply(event)),
                codex::Signal::Chat(chat) => engine.chat(&self.session, chat),
                codex::Signal::Ask(request, ask) => {
                    let id = engine.request_id();
                    self.asked.push((request.clone(), id));
                    let injector = self.injector.clone();
                    let reply = move |answer| {
                        if let Some(message) = codex::decision(&request, answer) {
                            injector.send(&message);
                        }
                    };
                    engine.follow(&self.session, |tracker| {
                        tracker.ask(id, ask, Box::new(reply));
                        true
                    });
                }
                codex::Signal::Answered(request) => {
                    if let Some(at) = self.asked.iter().position(|(asked, _)| *asked == request) {
                        let (_, id) = self.asked.remove(at);
                        engine.follow(&self.session, |tracker| tracker.withdrawn(id));
                    }
                }
            }
        }
    }
}
