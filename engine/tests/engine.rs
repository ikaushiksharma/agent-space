//! Runs the real engine process and talks to it the way the window does.

use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::{Child, Command as Process, Stdio};
use std::time::{Duration, Instant};

use agent_engine::protocol::{Command, Frame, Message, Request, SessionInfo, StartOptions};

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
        Frame::json(&Request { id: self.next, command }).write(&mut self.stream).unwrap();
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
        self.message()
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
fn a_second_engine_leaves_the_first_alone() {
    let engine = Engine::start("single");
    let mut window = engine.connect();
    window.start("a", ECHO);
    assert!(spawn(&engine.folder).wait().unwrap().success());
    assert_eq!(engine.connect().list().len(), 1);
}
