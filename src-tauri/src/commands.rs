//! Everything the window is allowed to ask for.

use agent_engine::protocol::{Agent, Answer, Command, Desk, Message, SessionInfo, StartOptions};
use anyhow::ensure;
use tauri::ipc::Channel;
use tauri::{State, async_runtime};
use uuid::Uuid;

use crate::chats::{self, Chat};
use crate::engine::Engine;
use crate::screen::TerminalData;
use crate::terminals::{self, Terminal};

type Reply<T> = Result<T, String>;

/// Work that waits for something runs away from the window's own thread.
async fn away<T: Send + 'static>(work: impl FnOnce() -> anyhow::Result<T> + Send + 'static) -> Reply<T> {
    let done = async_runtime::spawn_blocking(work).await.map_err(|error| error.to_string())?;
    done.map_err(|error| format!("{error:#}"))
}

async fn ask(engine: &Engine, command: Command) -> Reply<Message> {
    let engine = engine.clone();
    away(move || engine.ask(command)).await
}

#[tauri::command]
pub async fn list_sessions(engine: State<'_, Engine>) -> Reply<Vec<SessionInfo>> {
    let engine = engine.inner().clone();
    away(move || engine.list()).await
}

#[tauri::command]
pub async fn start_session(
    engine: State<'_, Engine>,
    agent: Agent,
    cwd: String,
    task: String,
    cols: u16,
    rows: u16,
) -> Reply<String> {
    let session = Uuid::new_v4().to_string();
    let mut argv = match agent {
        // Claude takes the ID we choose. Codex chooses its own, and the engine finds it out.
        Agent::Claude => words(&["claude", "--session-id", &session]),
        // Without -C, Codex would work in the folder of the server that all its sessions share.
        Agent::Codex => words(&["codex", "-C", &cwd]),
    };
    if !task.trim().is_empty() {
        // After `--`, a task that starts with a dash is still a task.
        argv.extend(words(&["--", task.trim()]));
    }
    let options = StartOptions { session: session.clone(), cwd, argv, agent: Some(agent), chat: None, cols, rows };
    ask(&engine, Command::Start(options)).await?;
    Ok(session)
}

/// Moves agents from an earlier version's engine to a new one, with the same chats.
#[tauri::command]
pub async fn continue_sessions(engine: State<'_, Engine>, cols: u16, rows: u16) -> Reply<()> {
    let old = engine.inner().clone();
    for SessionInfo { session, cwd, agent, chat, .. } in away(move || old.retire()).await? {
        // Versions 1 and 2 had only Claude, and named each session after its chat.
        let agent = agent.unwrap_or(Agent::Claude);
        let chat = match agent {
            Agent::Claude => chat.unwrap_or_else(|| session.clone()),
            // It had not opened a chat yet, so there is nothing to continue.
            Agent::Codex => match chat {
                Some(chat) => chat,
                None => continue,
            },
        };
        ask(&engine, Command::Start(resume(session, agent, chat, cwd, cols, rows))).await?;
    }
    Ok(())
}

fn resume(session: String, agent: Agent, chat: String, cwd: String, cols: u16, rows: u16) -> StartOptions {
    let argv = match agent {
        Agent::Claude => words(&["claude", "--resume", &chat]),
        Agent::Codex => words(&["codex", "resume", &chat, "-C", &cwd]),
    };
    StartOptions { session, cwd, argv, agent: Some(agent), chat: Some(chat), cols, rows }
}

#[tauri::command]
pub async fn list_chats(agent: Agent) -> Reply<Vec<Chat>> {
    away(move || chats::list(agent)).await
}

/// Continues a past chat at a desk. Returns its session, which may already be there.
#[tauri::command]
pub async fn open_chat(
    engine: State<'_, Engine>,
    agent: Agent,
    chat: String,
    cwd: String,
    cols: u16,
    rows: u16,
) -> Reply<String> {
    let engine = engine.inner().clone();
    away(move || open(&engine, agent, chat, cwd, cols, rows)).await
}

fn open(engine: &Engine, agent: Agent, chat: String, cwd: String, cols: u16, rows: u16) -> anyhow::Result<String> {
    let sessions = engine.list()?;
    if let Some(open) = sessions.iter().find(|session| session.chat.as_deref() == Some(&chat)) {
        return Ok(open.session.clone());
    }
    // Two programs must never write one chat.
    match agent {
        Agent::Claude => {
            let ours: Vec<u32> = sessions.iter().filter_map(|session| session.pid).collect();
            ensure!(!terminals::has(&chat, &ours), "This chat is open in Terminal. Move it here from the office.");
        }
        Agent::Codex => ensure!(
            chats::codex_is_free(&chat, engine.pid()?),
            "Codex still has this chat open. Close it there first. Codex can hold on to a closed chat for a while."
        ),
    }
    let session = Uuid::new_v4().to_string();
    engine.ask(Command::Start(resume(session.clone(), agent, chat, cwd, cols, rows)))?;
    Ok(session)
}

/// Claude sessions that run outside the office.
#[tauri::command]
pub async fn list_terminals() -> Reply<Vec<Terminal>> {
    away(|| Ok(terminals::list())).await
}

/// Closes a Claude session in its terminal and continues its chat at a desk.
#[tauri::command]
pub async fn move_terminal(
    engine: State<'_, Engine>,
    pid: i32,
    chat: String,
    cwd: String,
    cols: u16,
    rows: u16,
) -> Reply<String> {
    let closing = chat.clone();
    away(move || terminals::close(pid, &closing)).await?;
    open_chat(engine, Agent::Claude, chat, cwd, cols, rows).await
}

/// Sessions that were open when the Mac or the engine stopped.
#[tauri::command]
pub async fn lost_sessions(engine: State<'_, Engine>) -> Reply<Vec<Desk>> {
    let engine = engine.inner().clone();
    away(move || engine.lost()).await
}

/// Brings them back to their desks.
#[tauri::command]
pub async fn restore_sessions(engine: State<'_, Engine>, cols: u16, rows: u16) -> Reply<()> {
    let engine = engine.inner().clone();
    away(move || restore(&engine, cols, rows)).await
}

/// Those that can't be brought back are named in the error and forgotten, because their chats are
/// still in the library.
fn restore(engine: &Engine, cols: u16, rows: u16) -> anyhow::Result<()> {
    let mut failed = Vec::new();
    for Desk { session, agent, chat, cwd, name } in engine.lost()? {
        let is_elsewhere = agent == Agent::Claude && terminals::has(&chat, &[]);
        let options = resume(session.clone(), agent, chat, cwd, cols, rows);
        if is_elsewhere || engine.ask(Command::Start(options)).is_err() {
            engine.ask(Command::Forget { sessions: vec![session] })?;
            failed.push(name.unwrap_or_else(|| "one without a name".into()));
        }
    }
    ensure!(failed.is_empty(), "Could not bring back: {}. Look for it in the library.", failed.join(", "));
    Ok(())
}

#[tauri::command]
pub async fn forget_lost_sessions(engine: State<'_, Engine>) -> Reply<()> {
    let engine = engine.inner().clone();
    away(move || {
        let sessions = engine.lost()?.into_iter().map(|desk| desk.session).collect();
        engine.ask(Command::Forget { sessions }).map(drop)
    })
    .await
}

fn words(words: &[&str]) -> Vec<String> {
    words.iter().map(|word| word.to_string()).collect()
}

#[tauri::command]
pub async fn attach_session(engine: State<'_, Engine>, session: String, output: Channel<TerminalData>) -> Reply<()> {
    engine.show(session.clone(), output);
    ask(&engine, Command::Attach { session }).await.map(drop)
}

#[tauri::command]
pub async fn detach_session(engine: State<'_, Engine>, session: String) -> Reply<()> {
    engine.hide(&session);
    ask(&engine, Command::Detach { session }).await.map(drop)
}

/// The window has drawn the last output of this terminal and can take more.
#[tauri::command]
pub fn output_drawn(engine: State<'_, Engine>, session: String, output: u32) {
    engine.drawn(session, output);
}

/// Not async, so keys stay in the order they were typed.
#[tauri::command]
pub fn send_input(engine: State<'_, Engine>, session: String, data: String) -> Reply<()> {
    engine.input(session, data.into_bytes()).map_err(|error| format!("{error:#}"))
}

#[tauri::command]
pub async fn resize_session(engine: State<'_, Engine>, session: String, cols: u16, rows: u16) -> Reply<()> {
    ask(&engine, Command::Resize { session, cols, rows }).await.map(drop)
}

#[tauri::command]
pub async fn stop_session(engine: State<'_, Engine>, session: String) -> Reply<()> {
    ask(&engine, Command::Stop { session }).await.map(drop)
}

#[tauri::command]
pub async fn answer_request(engine: State<'_, Engine>, session: String, request: u64, answer: Answer) -> Reply<()> {
    ask(&engine, Command::Answer { session, request, answer }).await.map(drop)
}

/// Not async, so it is in place before the window asks for anything else.
#[tauri::command]
pub fn hide_text(engine: State<'_, Engine>, hidden: bool) {
    engine.hide_text(hidden);
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::sync::{Arc, Mutex};
    use std::thread::sleep;
    use std::time::{Duration, Instant};

    use super::*;

    fn wait<T>(what: &str, mut found: impl FnMut() -> Option<T>) -> T {
        let deadline = Instant::now() + Duration::from_secs(20);
        loop {
            if let Some(found) = found() {
                return found;
            }
            assert!(Instant::now() < deadline, "waited too long for: {what}");
            sleep(Duration::from_millis(100));
        }
    }

    fn given(name: &str) -> String {
        std::env::var(name).expect(name)
    }

    fn start(name: &str) -> (Engine, PathBuf) {
        let folder = std::env::temp_dir().join(format!("as-{name}-{}", std::process::id()));
        let job = std::env::var("JOB").ok().map(|job| format!("{job}-{name}"));
        (Engine::new(PathBuf::from(given("ENGINE")), job, folder.clone(), Box::new(|_, _| {})), folder)
    }

    /// Waits until a word from the chat is on the session's screen.
    fn wait_for_history(engine: &Engine, session: &str) {
        let word = given("WORD");
        let screen = Arc::new(Mutex::new(Vec::new()));
        let seen = screen.clone();
        let output = Channel::new(move |body| {
            if let tauri::ipc::InvokeResponseBody::Raw(data) = body {
                seen.lock().unwrap().extend(data);
            }
            Ok(())
        });
        engine.show(session.into(), output);
        engine.ask(Command::Attach { session: session.into() }).unwrap();
        wait("the history", || String::from_utf8_lossy(&screen.lock().unwrap()).contains(&word).then_some(()));
    }

    fn stop(engine: &Engine, session: String) {
        engine.ask(Command::Stop { session }).unwrap();
        wait("the end", || engine.list().unwrap().is_empty().then_some(()));
        assert!(engine.lost().unwrap().is_empty(), "a stopped session is not a lost one");
    }

    /// Moves a real Claude chat between two engines, one of which stands in for Terminal. Asks the
    /// model nothing. Needs a chat in a folder that Claude already trusts, so it only runs when asked:
    /// `ENGINE=<program> CHAT=<id> FOLDER=<its folder> WORD=<said in it> cargo test -p agent-space -- --ignored chat_moves`
    #[test]
    #[ignore]
    fn a_real_chat_moves_with_its_history() {
        let (chat, cwd) = (given("CHAT"), given("FOLDER"));
        let ((terminal, one), (office, two)) = (start("t"), start("o"));
        let open = |engine| open(engine, Agent::Claude, chat.clone(), cwd.clone(), 100, 30);

        open(&terminal).unwrap();
        let find = || terminals::list().into_iter().find(|session| session.chat == chat);
        let session = wait("the session to show up", || find().filter(|it| it.status.requests.is_empty()));
        assert!(open(&office).is_err(), "it is open elsewhere");
        wait("it to close", || terminals::close(session.pid, &chat).ok());
        assert!(find().is_none());

        let moved = open(&office).unwrap();
        wait_for_history(&office, &moved);
        assert_eq!(open(&office).unwrap(), moved, "a chat has one desk");
        stop(&office, moved);
        for folder in [one, two] {
            let _ = std::fs::remove_dir_all(folder);
        }
    }

    /// Kills the engine under a real chat, as a crash would. Runs like the test above, and with
    /// `AGENT=codex` for a Codex chat in `CODEX_HOME`.
    #[test]
    #[ignore]
    fn a_real_chat_comes_back_after_a_crash() {
        let (chat, cwd) = (given("CHAT"), given("FOLDER"));
        let agent = if given("AGENT") == "codex" { Agent::Codex } else { Agent::Claude };
        let (engine, folder) = start("c");
        let open = || open(&engine, agent, chat.clone(), cwd.clone(), 100, 30);

        if agent == Agent::Codex {
            let locks = PathBuf::from(given("CODEX_HOME")).join("thread-writer-locks");
            std::fs::create_dir_all(&locks).unwrap();
            let _held =
                std::fs::OpenOptions::new().create(true).append(true).open(locks.join(format!("{chat}.lock"))).unwrap();
            assert!(open().unwrap_err().to_string().contains("still has this chat open"));
        }
        let session = open().unwrap();
        wait_for_history(&engine, &session);

        // SAFETY: this engine was started by this test.
        unsafe { libc::kill(engine.pid().unwrap() as i32, libc::SIGKILL) };
        let lost = wait("a new engine", || engine.lost().ok().filter(|lost| !lost.is_empty()));
        assert_eq!((lost.len(), &lost[0].session, &lost[0].chat), (1, &session, &chat));
        sleep(Duration::from_secs(2)); // The agent notices that its terminal is gone.
        restore(&engine, 100, 30).unwrap();
        wait_for_history(&engine, &session);
        stop(&engine, session);
        let _ = std::fs::remove_dir_all(folder);
    }
}
