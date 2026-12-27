//! Claude sessions that run somewhere else, such as in Terminal.
//!
//! Claude keeps a small file for each running session. We only read those files, and never the
//! keys next to them.

use std::collections::HashMap;
use std::fs;
use std::path::Path;
use std::process::Command as Process;
use std::thread;
use std::time::{Duration, Instant};

use agent_engine::protocol::{Activity, Request, RequestKind, Status};
use anyhow::{Context, Result, bail, ensure};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager};

use crate::chats;

const EVERY: Duration = Duration::from_secs(2);
/// Claude needs about a second to save its chat and leave.
const CLOSE_TIMEOUT: Duration = Duration::from_secs(8);

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Terminal {
    pub pid: i32,
    pub chat: String,
    pub cwd: String,
    pub status: Status,
}

#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Running {
    pid: i32,
    session_id: String,
    cwd: String,
    /// When the program started, as `ps` tells it in UTC. A reused process ID has another one.
    #[serde(default)]
    proc_start: String,
    #[serde(default)]
    kind: String,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    status: String,
    #[serde(default)]
    waiting_for: Option<String>,
    #[serde(default)]
    status_updated_at: u64,
    #[serde(default)]
    prompted_at: Option<u64>,
}

/// Tells the window whenever one of them starts, ends or changes.
pub fn watch(app: AppHandle) {
    thread::spawn(move || {
        let mut prompts = Prompts::default();
        let mut before = None;
        loop {
            // A closed window shows nothing, and gets the news once it is open again.
            let is_open = app.get_webview_window("main").is_some_and(|window| window.is_visible().unwrap_or(true));
            if is_open {
                let now = list_with(&mut prompts);
                if before.as_ref() != Some(&now) {
                    let _ = app.emit("terminals", &now);
                    before = Some(now);
                }
            }
            thread::sleep(EVERY);
        }
    });
}

pub fn list() -> Vec<Terminal> {
    list_with(&mut Prompts::default())
}

/// The latest request of each chat, and the time of the status it was read for.
type Prompts = HashMap<String, (u64, Option<String>)>;

fn list_with(prompts: &mut Prompts) -> Vec<Terminal> {
    let running = running();
    prompts.retain(|chat, _| running.iter().any(|session| session.session_id == *chat));
    running
        .into_iter()
        .map(|session| {
            let known = prompts.entry(session.session_id.clone()).or_default();
            if known.0 != session.status_updated_at {
                *known = (session.status_updated_at, chats::latest_prompt(&session.cwd, &session.session_id));
            }
            let prompt = known.1.clone();
            session.into_terminal(prompt)
        })
        .collect()
}

fn running() -> Vec<Running> {
    let Some(folder) = chats::claude_folder() else { return Vec::new() };
    let files = fs::read_dir(folder.join("sessions")).into_iter().flatten().flatten();
    let mut running: Vec<_> = files.filter_map(|file| read(&file.path())).filter(|it| is_alive(it.pid)).collect();
    running.sort_by_key(|session| session.pid);
    running
}

fn read(path: &Path) -> Option<Running> {
    if path.extension()? != "json" {
        return None;
    }
    let session: Running = serde_json::from_slice(&fs::read(path).ok()?).ok()?;
    (session.kind == "interactive" && session.pid > 1).then_some(session)
}

impl Running {
    fn into_terminal(self, prompt: Option<String>) -> Terminal {
        let waits = self.status == "waiting";
        let request = Request {
            id: self.status_updated_at,
            kind: RequestKind::Permission,
            summary: "Waiting for your answer in Terminal".into(),
            detail: self.waiting_for.unwrap_or_default(),
            helper: None,
            answerable: false,
            only_here: false,
        };
        let status = Status {
            activity: match self.status.as_str() {
                "busy" | "waiting" => Activity::Working,
                _ if self.prompted_at.is_some() => Activity::Finished,
                _ => Activity::Idle,
            },
            since: self.status_updated_at,
            name: self.name,
            prompt,
            requests: if waits { vec![request] } else { Vec::new() },
            ..Status::default()
        };
        Terminal { pid: self.pid, chat: self.session_id, cwd: self.cwd, status }
    }
}

/// Whether a chat is open outside the office.
pub fn has(chat: &str, ours: &[u32]) -> bool {
    running().iter().any(|session| session.session_id == chat && !ours.contains(&(session.pid as u32)))
}

/// Closes a session in its own terminal, so that its chat can go on here. Never by force, because
/// two programs writing one chat would damage it.
pub fn close(pid: i32, chat: &str) -> Result<()> {
    let session = running().into_iter().find(|session| session.pid == pid && session.session_id == chat);
    let session = session.context("This session is no longer open in Terminal.")?;
    ensure!(session.status == "idle", "This session is still busy. Move it once it has finished.");
    ensure!(
        started(pid)? == session.proc_start,
        "This session could not be recognised for certain, so it was left alone."
    );

    unsafe { libc::kill(pid, libc::SIGTERM) };
    let deadline = Instant::now() + CLOSE_TIMEOUT;
    while is_alive(pid) {
        if Instant::now() > deadline {
            bail!("The session did not close in Terminal. Close it there, then open it from the library.");
        }
        thread::sleep(Duration::from_millis(50));
    }
    Ok(())
}

fn started(pid: i32) -> Result<String> {
    let output = Process::new("/bin/ps")
        .args(["-o", "lstart=", "-p", &pid.to_string()])
        .env("TZ", "UTC")
        .env("LC_ALL", "C")
        .output()?;
    Ok(String::from_utf8_lossy(&output.stdout).trim().to_owned())
}

fn is_alive(pid: i32) -> bool {
    unsafe { libc::kill(pid, 0) == 0 }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn terminal(status: &str, prompted: bool) -> Terminal {
        let mut file = json!({ "pid": 7, "sessionId": "c", "cwd": "/tmp", "status": status, "statusUpdatedAt": 9 });
        if prompted {
            file["promptedAt"] = json!(8);
        }
        serde_json::from_value::<Running>(file).unwrap().into_terminal(None)
    }

    #[test]
    fn claudes_words_for_a_status_are_understood() {
        assert_eq!(terminal("busy", true).status.activity, Activity::Working);
        assert_eq!(terminal("idle", true).status.activity, Activity::Finished);
        assert_eq!(terminal("idle", false).status.activity, Activity::Idle);
        assert!(terminal("busy", true).status.requests.is_empty());
        let waiting = terminal("waiting", true).status;
        assert_eq!(waiting.requests.len(), 1);
        assert!(!waiting.requests[0].answerable, "only its own terminal can answer it");
    }

    #[test]
    fn a_session_nobody_knows_is_never_closed() {
        assert!(close(std::process::id() as i32, "no such chat").is_err());
    }
}
