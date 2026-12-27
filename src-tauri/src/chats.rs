//! Past chats of Claude Code and Codex, for the library.

use std::fs::{self, File};
use std::io::{BufRead, BufReader, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command as Process, Stdio};
use std::sync::mpsc::{Receiver, channel};
use std::thread;
use std::time::{Duration, Instant, UNIX_EPOCH};

use agent_engine::login_shell;
use agent_engine::protocol::Agent;
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

/// Chats can be very large. The folder is near the start, and the latest name near the end.
const HEAD: u64 = 64 * 1024;
const TAIL: u64 = 128 * 1024;
const CODEX_TIMEOUT: Duration = Duration::from_secs(20);
const CODEX_PAGE: usize = 100;
const CODEX_PAGES: usize = 3;
const NAME_LENGTH: usize = 120;

#[derive(Debug, Serialize, PartialEq)]
pub struct Chat {
    pub agent: Agent,
    pub id: String,
    pub cwd: String,
    pub name: String,
    /// The latest request, if it says more than the name.
    pub prompt: Option<String>,
    /// Milliseconds since 1970.
    pub updated: u64,
}

/// The newest first. Chats whose folder is gone are left out, because they can't be continued.
pub fn list(agent: Agent) -> Result<Vec<Chat>> {
    let mut chats = match agent {
        Agent::Claude => claude(&claude_folder().context("no home folder")?.join("projects")),
        Agent::Codex => codex()?,
    };
    chats.retain(|chat| Path::new(&chat.cwd).is_dir());
    chats.sort_by_key(|chat| std::cmp::Reverse(chat.updated));
    Ok(chats)
}

pub fn claude_folder() -> Option<PathBuf> {
    let chosen = std::env::var_os("CLAUDE_CONFIG_DIR").map(PathBuf::from);
    chosen.or_else(|| Some(std::env::home_dir()?.join(".claude")))
}

fn claude(projects: &Path) -> Vec<Chat> {
    let folders = fs::read_dir(projects).into_iter().flatten().flatten();
    let files = folders.flat_map(|folder| fs::read_dir(folder.path()).into_iter().flatten().flatten());
    files.filter_map(|file| claude_chat(&file.path())).collect()
}

/// One line of a Claude chat, as far as it matters here.
#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Line {
    cwd: Option<String>,
    custom_title: Option<String>,
    ai_title: Option<String>,
    last_prompt: Option<String>,
}

fn claude_chat(path: &Path) -> Option<Chat> {
    if path.extension()? != "jsonl" {
        return None;
    }
    let mut file = File::open(path).ok()?;
    let about = file.metadata().ok()?;
    let mut lines = lines(&mut file, 0, HEAD);
    if about.len() > HEAD {
        lines.extend(self::lines(&mut file, about.len().saturating_sub(TAIL), TAIL));
    }
    let latest = |field: fn(&Line) -> &Option<String>| lines.iter().rev().find_map(|line| field(line).clone());
    let prompt = latest(|line| &line.last_prompt).map(|text| short(&text)).filter(|text| !text.is_empty());
    let title = latest(|line| &line.custom_title).or_else(|| latest(|line| &line.ai_title));
    Some(Chat {
        agent: Agent::Claude,
        id: path.file_stem()?.to_str()?.to_owned(),
        cwd: lines.iter().find_map(|line| line.cwd.clone())?,
        // Without either, nothing was ever said in it.
        name: title.map(|title| short(&title)).or_else(|| prompt.clone())?,
        prompt,
        updated: about.modified().ok()?.duration_since(UNIX_EPOCH).ok()?.as_millis() as u64,
    })
}

/// The latest request in a Claude chat.
pub fn latest_prompt(cwd: &str, chat: &str) -> Option<String> {
    let folder: String = cwd.chars().map(|letter| if letter.is_ascii_alphanumeric() { letter } else { '-' }).collect();
    claude_chat(&claude_folder()?.join("projects").join(folder).join(format!("{chat}.jsonl")))?.prompt
}

/// Reads whole lines from a part of the file. Cut ones are not valid JSON, so they drop out.
fn lines(file: &mut File, from: u64, length: u64) -> Vec<Line> {
    let mut data = Vec::new();
    if file.seek(SeekFrom::Start(from)).is_err() || file.take(length).read_to_end(&mut data).is_err() {
        return Vec::new();
    }
    data.split(|byte| *byte == b'\n').filter_map(|line| serde_json::from_slice(line).ok()).collect()
}

/// The first line that says something, in one row of the list.
fn short(text: &str) -> String {
    let line = text.lines().map(str::trim).find(|line| !line.is_empty()).unwrap_or_default();
    line.chars().filter(|letter| !letter.is_control()).take(NAME_LENGTH).collect()
}

/// Codex tells its chats itself, so this doesn't depend on how it stores them.
fn codex() -> Result<Vec<Chat>> {
    let mut server = CodexServer::start()?;
    server
        .ask("initialize", json!({ "clientInfo": { "name": "agent-space", "version": env!("CARGO_PKG_VERSION") } }))?;
    server.send(&json!({ "method": "initialized" }))?;
    let mut chats = Vec::new();
    let mut cursor = Value::Null;
    for _ in 0..CODEX_PAGES {
        let page = server.ask("thread/list", json!({ "limit": CODEX_PAGE, "cursor": cursor }))?;
        chats.extend(page["data"].as_array().into_iter().flatten().filter_map(codex_chat));
        cursor = page["nextCursor"].clone();
        if cursor.is_null() {
            break;
        }
    }
    Ok(chats)
}

fn codex_chat(thread: &Value) -> Option<Chat> {
    if thread["ephemeral"] == true || thread["parentThreadId"].is_string() {
        return None;
    }
    let text = |field: &str| thread[field].as_str().map(short).filter(|text| !text.is_empty());
    Some(Chat {
        agent: Agent::Codex,
        id: thread["id"].as_str()?.to_owned(),
        cwd: thread["cwd"].as_str()?.to_owned(),
        name: text("name").or_else(|| text("preview"))?,
        prompt: text("name").and_then(|_| text("preview")),
        updated: thread["updatedAt"].as_u64()? * 1000,
    })
}

/// Whether our own engine may open a chat. Codex locks each chat for the server that writes it.
pub fn codex_is_free(chat: &str, engine: u32) -> bool {
    let chosen = std::env::var_os("CODEX_HOME").map(PathBuf::from);
    let Some(home) = chosen.or_else(|| Some(std::env::home_dir()?.join(".codex"))) else { return true };
    let lock = home.join("thread-writer-locks").join(format!("{chat}.lock"));
    let Ok(output) = Process::new("/usr/sbin/lsof").arg("-t").arg(lock).output() else { return true };
    // If this ever misses a holder, Codex itself still refuses to open the chat twice.
    String::from_utf8_lossy(&output.stdout).lines().all(|pid| descends_from(pid, engine))
}

fn descends_from(pid: &str, ancestor: u32) -> bool {
    let mut pid = pid.trim().to_owned();
    while !matches!(pid.as_str(), "" | "0" | "1") {
        if pid == ancestor.to_string() {
            return true;
        }
        let Ok(output) = Process::new("/bin/ps").args(["-o", "ppid=", "-p", &pid]).output() else { break };
        pid = String::from_utf8_lossy(&output.stdout).trim().to_owned();
    }
    false
}

/// A Codex server that only answers our questions. It ends with this value.
struct CodexServer {
    process: Child,
    answers: Receiver<Value>,
    next: u64,
    deadline: Instant,
}

impl CodexServer {
    fn start() -> Result<Self> {
        let (shell, arguments) = login_shell();
        let mut process = Process::new(shell)
            .args(arguments)
            .args(["codex", "app-server"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .context("could not start Codex")?;
        let output = BufReader::new(process.stdout.take().context("no output")?);
        let (sender, answers) = channel();
        thread::spawn(move || {
            // The user's shell may print something of its own first.
            for answer in output.lines().map_while(Result::ok).filter_map(|line| serde_json::from_str(&line).ok()) {
                if sender.send(answer).is_err() {
                    break;
                }
            }
        });
        Ok(Self { process, answers, next: 0, deadline: Instant::now() + CODEX_TIMEOUT })
    }

    fn send(&mut self, message: &Value) -> Result<()> {
        let input = self.process.stdin.as_mut().context("no input")?;
        Ok(writeln!(input, "{message}")?)
    }

    fn ask(&mut self, method: &str, params: Value) -> Result<Value> {
        self.next += 1;
        self.send(&json!({ "id": self.next, "method": method, "params": params }))?;
        loop {
            let left = self.deadline.saturating_duration_since(Instant::now());
            let mut answer = self.answers.recv_timeout(left).context("Codex did not answer")?;
            if answer["id"] == self.next && answer["method"].is_null() {
                ensure!(answer["error"].is_null(), "Codex could not list its chats: {}", answer["error"]["message"]);
                return Ok(answer["result"].take());
            }
        }
    }
}

impl Drop for CodexServer {
    fn drop(&mut self) {
        // It leaves by itself once nobody can ask it anything.
        drop(self.process.stdin.take());
        let mut waited = Duration::ZERO;
        while matches!(self.process.try_wait(), Ok(None)) {
            if waited > Duration::from_secs(2) {
                let _ = self.process.kill();
                let _ = self.process.wait();
                break;
            }
            thread::sleep(Duration::from_millis(20));
            waited += Duration::from_millis(20);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_large_claude_chat_is_read_from_both_ends() {
        let folder = std::env::temp_dir().join(format!("as-chats-{}", std::process::id()));
        fs::create_dir_all(folder.join("-tmp")).unwrap();
        let filler = format!("{}\n", json!({ "type": "user", "cwd": "/later", "text": "x".repeat(1000) })).repeat(500);
        let start = json!({ "type": "user", "cwd": "/tmp" });
        let end = [
            json!({ "type": "ai-title", "aiTitle": "Old name" }),
            json!({ "type": "ai-title", "aiTitle": "Fix the checkout" }),
            json!({ "type": "last-prompt", "lastPrompt": "\n Now run the tests\nand more" }),
        ]
        .map(|line| line.to_string())
        .join("\n");
        fs::write(folder.join("-tmp/abc.jsonl"), format!("{start}\n{filler}{end}\n")).unwrap();
        fs::write(folder.join("-tmp/empty.jsonl"), format!("{start}\n")).unwrap();
        fs::write(folder.join("-tmp/notes.txt"), "not a chat").unwrap();

        let chats = claude(&folder);
        fs::remove_dir_all(&folder).unwrap();
        assert_eq!(chats.len(), 1, "a chat without a word in it is not worth showing");
        assert_eq!((chats[0].id.as_str(), chats[0].cwd.as_str()), ("abc", "/tmp"));
        assert_eq!(chats[0].name, "Fix the checkout");
        assert_eq!(chats[0].prompt.as_deref(), Some("Now run the tests"));
    }

    #[test]
    fn our_own_programs_are_recognised() {
        let child = Process::new("/bin/sleep").arg("5").spawn().unwrap();
        let pid = child.id().to_string();
        assert!(descends_from(&pid, std::process::id()));
        assert!(!descends_from(&pid, 999_999));
        let _ = { child }.kill();
    }

    /// Reads this Mac's real chats, so it only runs when asked. Prints numbers, never contents.
    #[test]
    #[ignore]
    fn real_chats_can_be_listed() {
        for agent in [Agent::Claude, Agent::Codex] {
            let began = Instant::now();
            let chats = list(agent).unwrap();
            println!("{agent:?}: {} chats in {:?}", chats.len(), began.elapsed());
        }
        println!("open in terminals: {}", crate::terminals::list().len());
    }

    #[test]
    fn codex_chats_fall_back_to_their_first_words() {
        let chat = |more: Value| {
            let mut thread = json!({ "id": "t", "cwd": "/tmp", "preview": "Fix it\nplease", "updatedAt": 5 });
            thread.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
            codex_chat(&thread)
        };
        let unnamed = chat(json!({ "name": null })).unwrap();
        assert_eq!((unnamed.name.as_str(), unnamed.prompt, unnamed.updated), ("Fix it", None, 5000));
        let named = chat(json!({ "name": "Repair" })).unwrap();
        assert_eq!((named.name.as_str(), named.prompt.as_deref()), ("Repair", Some("Fix it")));
        assert_eq!(chat(json!({ "parentThreadId": "main" })), None, "helpers' chats are not listed");
    }
}
