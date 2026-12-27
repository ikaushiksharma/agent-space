//! One agent in one terminal.

use std::collections::VecDeque;
use std::io::{Read, Write};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{SyncSender, TrySendError};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use anyhow::{Context, Result, ensure};
use portable_pty::{CommandBuilder, MasterPty, PtySize, native_pty_system};

use crate::protocol::{Frame, Message, StartOptions};
use crate::title::TitleReader;

/// Enough to rebuild the screen and recent history without holding much memory per agent.
const HISTORY: usize = 1024 * 1024;
/// How long an agent gets to save its chat after being asked to stop.
const STOP_GRACE: Duration = Duration::from_secs(5);
/// Exit codes after a hangup, a kill and a polite request to end.
const SIGNALLED: [u32; 3] = [129, 137, 143];

pub type ViewerId = u64;

pub struct Session {
    pub options: StartOptions,
    pub pid: Option<u32>,
    master: Mutex<Box<dyn MasterPty + Send>>,
    writer: Mutex<Box<dyn Write + Send>>,
    output: Arc<Mutex<Output>>,
    stopped: Arc<AtomicBool>,
}

pub enum Event {
    Title(String),
    /// Sent once, after the last output was delivered.
    Exited(Exit),
}

#[derive(Clone, Copy)]
pub struct Exit {
    pub code: u32,
    /// Something else ended the program, such as the Mac shutting down.
    pub was_cut_off: bool,
}

#[derive(Default)]
struct Output {
    history: VecDeque<u8>,
    viewers: Vec<(ViewerId, SyncSender<Frame>)>,
    ended: bool,
}

impl Session {
    /// Starts the program. `extra` goes after its options and `env` is added to its environment.
    pub fn start(
        options: StartOptions,
        extra: &[String],
        env: &[(&str, &str)],
        on_event: impl Fn(Event) + Send + 'static,
    ) -> Result<Self> {
        ensure!(!options.argv.is_empty(), "no program to start");
        ensure!(std::path::Path::new(&options.cwd).is_dir(), "folder not found: {}", options.cwd);

        let pair = native_pty_system().openpty(size(options.cols, options.rows))?;
        let mut command = command(&options, extra);
        for (key, value) in env {
            command.env(key, value);
        }
        let mut child = pair.slave.spawn_command(command).context("could not start the program")?;
        drop(pair.slave);

        let mut reader = pair.master.try_clone_reader()?;
        let writer = pair.master.take_writer()?;
        let output = Arc::new(Mutex::new(Output::default()));
        let pid = child.process_id();
        let stopped = Arc::new(AtomicBool::new(false));

        let (shared, id, by_us) = (output.clone(), options.session.clone(), stopped.clone());
        thread::Builder::new().name(format!("read {id}")).spawn(move || {
            let mut titles = TitleReader::default();
            let mut buffer = [0; 16 * 1024];
            while let Ok(count @ 1..) = reader.read(&mut buffer) {
                shared.lock().unwrap().push(&id, &buffer[..count]);
                titles.read(&buffer[..count], |title| on_event(Event::Title(title)));
            }
            let status = child.wait().unwrap_or_else(|_| portable_pty::ExitStatus::with_exit_code(1));
            let code = status.exit_code();
            // Programs that save their work first then exit with 128 and the signal's number.
            let was_signalled = status.signal().is_some() || SIGNALLED.contains(&code);
            let exit = Exit { code, was_cut_off: was_signalled && !by_us.load(Ordering::SeqCst) };
            shared.lock().unwrap().ended = true;
            on_event(Event::Exited(exit));
        })?;

        Ok(Self { options, pid, master: Mutex::new(pair.master), writer: Mutex::new(writer), output, stopped })
    }

    /// Sends the history and then live output. Both happen under one lock, so nothing is lost or repeated.
    pub fn attach(&self, viewer: ViewerId, sender: SyncSender<Frame>) {
        let mut output = self.output.lock().unwrap();
        output.viewers.retain(|(id, _)| *id != viewer);
        let history = output.history.iter().copied().collect();
        if sender.try_send(Frame::Replay(self.options.session.clone(), history)).is_ok() {
            output.viewers.push((viewer, sender));
        }
    }

    pub fn has_ended(&self) -> bool {
        self.output.lock().unwrap().ended
    }

    pub fn detach(&self, viewer: ViewerId) {
        self.output.lock().unwrap().viewers.retain(|(id, _)| *id != viewer);
    }

    pub fn input(&self, data: &[u8]) -> Result<()> {
        let mut writer = self.writer.lock().unwrap();
        writer.write_all(data)?;
        Ok(writer.flush()?)
    }

    pub fn resize(&self, cols: u16, rows: u16) -> Result<()> {
        self.master.lock().unwrap().resize(size(cols, rows))
    }

    /// Columns and rows.
    pub fn size(&self) -> (u16, u16) {
        let size = self.master.lock().unwrap().get_size().unwrap_or_default();
        (size.cols, size.rows)
    }

    /// Asks the program to end, then forces it if it has not ended in time.
    pub fn stop(&self) {
        let Some(pid) = self.pid.and_then(|pid| i32::try_from(pid).ok()) else { return };
        self.stopped.store(true, Ordering::SeqCst);
        signal_group(pid, libc::SIGTERM);
        let output = self.output.clone();
        thread::spawn(move || {
            thread::sleep(STOP_GRACE);
            // The lock keeps `ended` true to what we act on: a finished program's pid may be reused.
            let output = output.lock().unwrap();
            if !output.ended {
                signal_group(pid, libc::SIGKILL);
            }
        });
    }
}

impl Output {
    fn push(&mut self, session: &str, data: &[u8]) {
        self.history.extend(data);
        if self.history.len() > HISTORY {
            // Cut at the start of a line, so a replay never begins inside an escape sequence.
            let extra = self.history.len() - HISTORY;
            let line = self.history.iter().skip(extra).position(|byte| *byte == b'\n');
            self.history.drain(..extra + line.map_or(0, |at| at + 1));
        }
        self.viewers.retain(|(_, sender)| match sender.try_send(Frame::Output(session.to_owned(), data.to_vec())) {
            Ok(()) => true,
            Err(TrySendError::Disconnected(_)) => false,
            Err(TrySendError::Full(_)) => {
                // A slow window must not slow the agent. Tell it once there is room again.
                let (sender, session) = (sender.clone(), session.to_owned());
                thread::spawn(move || sender.send(Frame::json(&Message::Lagged { session })));
                false
            }
        });
    }
}

/// The user's login shell, ready to run a program given as further arguments. Apps opened from
/// Finder don't get the user's PATH, but a login shell does.
pub fn login_shell() -> (String, [&'static str; 5]) {
    let shell = std::env::var("SHELL").unwrap_or_else(|_| "/bin/zsh".into());
    (shell, ["-l", "-i", "-c", r#"exec "$@""#, "agent-space"])
}

fn command(options: &StartOptions, extra: &[String]) -> CommandBuilder {
    let (shell, arguments) = login_shell();
    let mut command = CommandBuilder::new(shell);
    command.args(arguments);
    // Options end at `--`. What follows is the task.
    let end = options.argv.iter().position(|argument| argument == "--").unwrap_or(options.argv.len());
    command.args(&options.argv[..end]);
    command.args(extra);
    command.args(&options.argv[end..]);
    command.cwd(&options.cwd);
    // An agent must not believe it runs inside the agent or terminal that started the engine.
    for (key, _) in std::env::vars() {
        let is_setting = matches!(key.as_str(), "CODEX_HOME" | "CLAUDE_CONFIG_DIR");
        let is_marker = |prefix: &&str| key.starts_with(*prefix);
        if !is_setting && ["CLAUDE", "CODEX", "TERM_PROGRAM", "TERM_SESSION"].iter().any(is_marker) {
            command.env_remove(key);
        }
    }
    command.env("TERM", "xterm-256color");
    command.env("COLORTERM", "truecolor");
    command
}

fn signal_group(pid: i32, signal: i32) {
    // The program leads its own group, because portable-pty starts it in a new session.
    unsafe { libc::killpg(pid, signal) };
}

fn size(cols: u16, rows: u16) -> PtySize {
    PtySize { cols: cols.max(2), rows: rows.max(2), pixel_width: 0, pixel_height: 0 }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn history_is_limited_and_starts_on_a_line() {
        let mut output = Output::default();
        for number in 0..200_000 {
            output.push("s", format!("line {number}\n").as_bytes());
        }
        assert!(output.history.len() <= HISTORY);
        let text: Vec<u8> = output.history.iter().copied().collect();
        assert!(text.starts_with(b"line "));
        assert!(text.ends_with(b"line 199999\n"));
    }

    #[test]
    fn a_slow_window_is_told_to_attach_again() {
        let (sender, frames) = std::sync::mpsc::sync_channel(1);
        let mut output = Output { viewers: vec![(1, sender)], ..Output::default() };
        output.push("s", b"fits");
        output.push("s", b"too much");
        assert!(output.viewers.is_empty());
        assert_eq!(frames.recv().unwrap(), Frame::Output("s".into(), b"fits".to_vec()));
        assert_eq!(frames.recv().unwrap(), Frame::json(&Message::Lagged { session: "s".into() }));
    }
}
