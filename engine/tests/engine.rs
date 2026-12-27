//! Runs the real engine process and talks to it the way the window does.

use std::io::{Read, Write};
use std::net::{Shutdown, TcpStream};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::{Child, Command as Process, Stdio};
use std::time::{Duration, Instant};

use agent_engine::protocol::{
    Activity, Agent, Answer, Call, Command, Frame, Message, SessionInfo, StartOptions, Status,
};

struct Engine {
    process: Child,
    folder: PathBuf,
}

impl Engine {
    fn start(name: &str) -> Self {
        let folder = std::env::temp_dir().join(format!("ae-{name}-{}", std::process::id()));
        let process = spawn(&folder);
        Self { process, folder }
    }

    fn connect(&self) -> Window {
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            if let Ok(stream) = UnixStream::connect(self.folder.join("engine.sock")) {
                stream.set_read_timeout(Some(Duration::from_secs(8))).unwrap();
                return Window { stream, next: 0 };
            }
            assert!(Instant::now() < deadline, "the engine did not open its socket");
            std::thread::sleep(Duration::from_millis(20));
        }
    }
}

impl Drop for Engine {
    fn drop(&mut self) {
        let _ = self.process.kill();
        let _ = self.process.wait();
        let _ = std::fs::remove_dir_all(&self.folder);
    }
}

fn spawn(folder: &Path) -> Child {
    Process::new(env!("CARGO_BIN_EXE_agent-engine")).arg(folder).stderr(Stdio::null()).spawn().unwrap()
}

struct Window {
    stream: UnixStream,
    next: u64,
}

impl Window {
    fn send(&mut self, command: Command) {
        self.next += 1;
        Frame::json(&Call { id: self.next, command }).write(&mut self.stream).unwrap();
    }

    fn message(&mut self) -> Message {
        loop {
            if let Frame::Json(data) = Frame::read(&mut self.stream).unwrap() {
                return serde_json::from_slice(&data).unwrap();
            }
        }
    }

    fn ask(&mut self, command: Command) -> Message {
        self.send(command);
        loop {
            let message = self.message();
            if !matches!(message, Message::Status { .. }) {
                return message;
            }
        }
    }

    fn ok(&mut self, command: Command) {
        let reply = self.ask(command);
        assert!(matches!(reply, Message::Ok { .. }), "{reply:?}");
    }

    fn list(&mut self) -> Vec<SessionInfo> {
        match self.ask(Command::List) {
            Message::Sessions { sessions, .. } => sessions,
            other => panic!("{other:?}"),
        }
    }

    fn lost(&mut self) -> Vec<String> {
        match self.ask(Command::Lost) {
            Message::Lost { desks, .. } => {
                desks.into_iter().map(|desk| format!("{} {}", desk.session, desk.chat)).collect()
            }
            other => panic!("{other:?}"),
        }
    }

    /// Continues a chat with a stand-in for the agent.
    fn resume(&mut self, session: &str, script: &str) {
        let chat = Some(format!("chat-{session}"));
        self.ok(Command::Start(StartOptions { agent: Some(Agent::Claude), chat, ..options(session, script) }));
    }

    fn start(&mut self, session: &str, script: &str) {
        self.ok(Command::Start(options(session, script)));
    }

    fn input(&mut self, session: &str, text: &str) {
        Frame::Input(session.into(), text.into()).write(&mut self.stream).unwrap();
    }

    /// Reads terminal bytes until `text` shows up. Returns everything seen.
    fn until(&mut self, text: &str) -> String {
        let mut seen = String::new();
        while !seen.contains(text) {
            if let Frame::Replay(_, data) | Frame::Output(_, data) = Frame::read(&mut self.stream).unwrap() {
                seen.push_str(&String::from_utf8_lossy(&data));
            }
        }
        seen
    }

    fn status(&mut self, wanted: impl Fn(&Status) -> bool) -> Status {
        loop {
            if let Message::Status { status, .. } = self.message()
                && wanted(&status)
            {
                return status;
            }
        }
    }

    fn exit_code(&mut self) -> u32 {
        loop {
            if let Message::Exited { code, .. } = self.message() {
                return code;
            }
        }
    }
}

fn options(session: &str, script: &str) -> StartOptions {
    StartOptions {
        session: session.into(),
        cwd: "/".into(),
        argv: vec!["/bin/sh".into(), "-c".into(), script.into()],
        agent: None,
        chat: None,
        cols: 80,
        rows: 24,
    }
}

const ECHO: &str = "echo ready; while read line; do echo \"got $line\"; done";

#[test]
fn an_agent_keeps_running_when_the_window_closes() {
    let engine = Engine::start("survive");
    let mut window = engine.connect();
    window.start("a", ECHO);
    window.ok(Command::Attach { session: "a".into() });
    window.until("ready");
    window.input("a", "first\n");
    window.until("got first");
    let before = window.list();
    drop(window);

    let mut window = engine.connect();
    assert_eq!(window.list(), before);
    window.send(Command::Attach { session: "a".into() });
    window.until("got first");
    window.input("a", "second\n");
    window.until("got second");
}

#[test]
fn only_attached_sessions_send_output() {
    let engine = Engine::start("quiet");
    let mut window = engine.connect();
    window.start("shown", ECHO);
    window.start("hidden", "while true; do echo noise; sleep 0.02; done");
    window.send(Command::Attach { session: "shown".into() });
    window.input("shown", "hello\n");
    assert!(!window.until("got hello").contains("noise"));
}

#[test]
fn resizing_reaches_the_program() {
    let engine = Engine::start("resize");
    let mut window = engine.connect();
    window.start("a", "echo ready; read line; stty size");
    window.ok(Command::Resize { session: "a".into(), cols: 132, rows: 40 });
    window.send(Command::Attach { session: "a".into() });
    window.input("a", "\n");
    window.until("40 132");
}

#[test]
fn stopping_and_exiting_free_the_session() {
    let engine = Engine::start("stop");
    let mut window = engine.connect();
    window.start("a", ECHO);
    window.ok(Command::Stop { session: "a".into() });
    window.exit_code();
    assert!(window.list().is_empty());

    window.start("a", "exit 3");
    assert_eq!(window.exit_code(), 3);
}

#[test]
fn a_program_that_ignores_stop_is_forced() {
    let engine = Engine::start("force");
    let mut window = engine.connect();
    window.start("a", "trap '' TERM HUP; echo ready; while true; do sleep 1; done");
    window.send(Command::Attach { session: "a".into() });
    window.until("ready");
    window.send(Command::Stop { session: "a".into() });
    window.exit_code();
}

#[test]
fn the_engine_leaves_when_nothing_needs_it() {
    let mut engine = Engine::start("leave");
    let mut window = engine.connect();
    window.start("a", "read line");
    drop(window);
    std::thread::sleep(Duration::from_millis(200));
    assert!(engine.process.try_wait().unwrap().is_none(), "it left a running agent behind");

    let mut window = engine.connect();
    window.input("a", "\n");
    window.exit_code();
    drop(window);
    assert!(engine.process.wait().unwrap().success());
}

/// A stand-in for Claude Code. It prints what it was given and then behaves like `cat`.
struct FakeClaude {
    address: String,
    token: String,
}

impl FakeClaude {
    fn start(engine: &Engine, window: &mut Window) -> Self {
        let program = engine.folder.join("claude");
        std::fs::write(&program, "#!/bin/sh\necho \"$2\"\necho \"token=$AGENT_SPACE_TOKEN.\"\ncat\n").unwrap();
        std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o700)).unwrap();
        let mut options = options("a", "");
        options.argv = vec![program.to_str().unwrap().into()];
        options.agent = Some(Agent::Claude);
        window.ok(Command::Start(options));
        window.send(Command::Attach { session: "a".into() });
        let seen = window.until(".\r\n");
        let between = |from: &str, to: &str| seen.split(from).nth(1).unwrap().split(to).next().unwrap().to_owned();
        Self { address: between("http://", "/"), token: between("token=", ".") }
    }

    fn post(&self, token: &str, body: &str) -> TcpStream {
        let mut stream = TcpStream::connect(&self.address).unwrap();
        stream.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        let length = body.len();
        write!(stream, "POST / HTTP/1.1\r\nauthorization: Bearer {token}\r\ncontent-length: {length}\r\n\r\n{body}")
            .unwrap();
        stream
    }

    fn ask(&self, command: &str) -> TcpStream {
        let body = format!(
            r#"{{"hook_event_name":"PermissionRequest","tool_name":"Bash","tool_input":{{"command":"{command}"}}}}"#
        );
        self.post(&self.token, &body)
    }
}

fn reply(mut stream: TcpStream) -> String {
    let mut text = String::new();
    stream.read_to_string(&mut text).unwrap();
    text
}

#[test]
fn a_request_waits_for_a_window_and_gets_its_own_answer() {
    let engine = Engine::start("ask");
    let mut window = engine.connect();
    let claude = FakeClaude::start(&engine, &mut window);
    drop(window);
    let first = claude.ask("one");

    // Asked while no window was open, so the engine has to remember it.
    let mut window = engine.connect();
    let deadline = Instant::now() + Duration::from_secs(5);
    let request = loop {
        if let Some(request) = window.list()[0].status.requests.first() {
            break request.clone();
        }
        assert!(Instant::now() < deadline, "the request was lost");
    };
    assert_eq!((request.summary.as_str(), request.detail.as_str()), ("Run a command", "one"));

    let answer = |request, answer| Command::Answer { session: "a".into(), request, answer };
    window.ok(answer(request.id, Answer::Allow));
    assert!(reply(first).contains(r#""behavior":"allow""#));

    let second = claude.ask("two");
    let status = window.status(|status| !status.requests.is_empty());
    assert!(matches!(window.ask(answer(request.id, Answer::Allow)), Message::Error { .. }), "an old OK was accepted");
    window.ok(answer(status.requests[0].id, Answer::Deny));
    assert!(reply(second).contains(r#""behavior":"deny""#));
}

#[test]
fn answering_in_the_terminal_lowers_the_hand() {
    let engine = Engine::start("lower");
    let mut window = engine.connect();
    let claude = FakeClaude::start(&engine, &mut window);

    // "No" makes Claude hang up.
    let no = claude.ask("one");
    window.status(|status| !status.requests.is_empty());
    no.shutdown(Shutdown::Both).unwrap();
    window.status(|status| status.requests.is_empty());

    // "Yes" only shows in the terminal's title.
    let yes = claude.ask("two");
    window.status(|status| !status.requests.is_empty());
    window.input("a", "\x1b]0;✳ My task\x07\n");
    window.status(|status| status.name.as_deref() == Some("My task") && !status.requests.is_empty());
    window.input("a", "\x1b]0;◐ My task\x07\n");
    window.status(|status| status.requests.is_empty());
    assert!(reply(yes).ends_with("\r\n\r\n"), "the reply must be empty, never an approval");
}

#[test]
fn events_need_the_sessions_secret() {
    let engine = Engine::start("secret");
    let mut window = engine.connect();
    let claude = FakeClaude::start(&engine, &mut window);
    let prompt = r#"{"hook_event_name":"UserPromptSubmit","prompt":"hello"}"#;
    for wrong in ["", "guess"] {
        assert!(reply(claude.post(wrong, prompt)).starts_with("HTTP/1.1 401"));
    }
    assert_eq!(window.list()[0].status.prompt, None);
    assert!(reply(claude.post(&claude.token, prompt)).starts_with("HTTP/1.1 200"));
    let status = &window.list()[0].status;
    assert_eq!((status.activity, status.prompt.as_deref()), (Activity::Working, Some("hello")));
}

#[test]
fn mistakes_are_reported() {
    let engine = Engine::start("errors");
    let mut window = engine.connect();
    window.start("a", ECHO);
    assert!(matches!(window.ask(Command::Start(options("a", ECHO))), Message::Error { .. }));
    assert!(matches!(window.ask(Command::Stop { session: "missing".into() }), Message::Error { .. }));
    let mut lost = options("b", ECHO);
    lost.cwd = "/does/not/exist".into();
    assert!(matches!(window.ask(Command::Start(lost)), Message::Error { .. }));
}

#[test]
fn sessions_that_were_cut_off_can_be_brought_back() {
    let mut engine = Engine::start("lost");
    let mut window = engine.connect();
    for session in ["stopped", "left", "shutdown", "crash"] {
        window.resume(session, ECHO);
    }
    let pid = |window: &mut Window, session: &str| {
        window.list().into_iter().find(|it| it.session == session).unwrap().pid.unwrap().to_string()
    };
    assert_eq!(window.lost(), [""; 0], "running sessions are not lost");
    window.ok(Command::Stop { session: "stopped".into() });
    window.exit_code();
    window.ok(Command::Attach { session: "left".into() });
    window.input("left", "\x04");
    assert_eq!(window.exit_code(), 0);
    let shutdown = pid(&mut window, "shutdown");
    Process::new("kill").args(["-TERM", &shutdown]).status().unwrap();
    window.exit_code();
    assert_eq!(window.lost(), ["shutdown chat-shutdown"]);

    engine.process.kill().unwrap();
    engine.process.wait().unwrap();
    engine.process = spawn(&engine.folder);
    let mut window = engine.connect();
    assert_eq!(window.lost(), ["shutdown chat-shutdown", "crash chat-crash"]);
    window.resume("crash", ECHO);
    assert_eq!(window.lost(), ["shutdown chat-shutdown"]);
    window.ok(Command::Forget { sessions: vec!["shutdown".into()] });
    assert_eq!(window.lost(), [""; 0]);
}

#[test]
fn a_second_engine_leaves_the_first_alone() {
    let engine = Engine::start("single");
    let mut window = engine.connect();
    window.start("a", ECHO);
    assert!(spawn(&engine.folder).wait().unwrap().success());
    assert_eq!(engine.connect().list().len(), 1);
}
