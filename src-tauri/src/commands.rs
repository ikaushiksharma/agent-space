//! Everything the window is allowed to ask for.

use agent_engine::protocol::{Agent, Answer, Command, Message, SessionInfo, StartOptions};
use tauri::ipc::Channel;
use tauri::{State, async_runtime};
use uuid::Uuid;

use crate::engine::{Engine, TerminalData};

type Reply<T> = Result<T, String>;

/// Engine calls wait for an answer, so they run away from the window's own thread.
async fn ask(engine: &Engine, command: Command) -> Reply<Message> {
    let engine = engine.clone();
    async_runtime::spawn_blocking(move || engine.ask(command))
        .await
        .map_err(|error| error.to_string())?
        .map_err(|error| format!("{error:#}"))
}

#[tauri::command]
pub async fn list_sessions(engine: State<'_, Engine>) -> Reply<Vec<SessionInfo>> {
    let engine = engine.inner().clone();
    async_runtime::spawn_blocking(move || engine.list())
        .await
        .map_err(|error| error.to_string())?
        .map_err(|error| format!("{error:#}"))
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
    let options = StartOptions { session: session.clone(), cwd, argv, agent: Some(agent), cols, rows };
    ask(&engine, Command::Start(options)).await?;
    Ok(session)
}

/// Moves agents from an earlier version's engine to a new one, with the same chats.
#[tauri::command]
pub async fn continue_sessions(engine: State<'_, Engine>, cols: u16, rows: u16) -> Reply<()> {
    let old = engine.inner().clone();
    let sessions = async_runtime::spawn_blocking(move || old.retire())
        .await
        .map_err(|error| error.to_string())?
        .map_err(|error| format!("{error:#}"))?;
    for SessionInfo { session, cwd, agent, chat, .. } in sessions {
        // Versions 1 and 2 had only Claude, and named each session after its chat.
        let agent = agent.unwrap_or(Agent::Claude);
        let argv = match (agent, chat) {
            (Agent::Claude, chat) => words(&["claude", "--resume", chat.as_deref().unwrap_or(&session)]),
            (Agent::Codex, Some(chat)) => words(&["codex", "resume", &chat, "-C", &cwd]),
            // It had not opened a chat yet, so there is nothing to continue.
            (Agent::Codex, None) => continue,
        };
        ask(&engine, Command::Start(StartOptions { session, cwd, argv, agent: Some(agent), cols, rows })).await?;
    }
    Ok(())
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
