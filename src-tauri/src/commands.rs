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
    cwd: String,
    task: String,
    cols: u16,
    rows: u16,
) -> Reply<String> {
    let session = Uuid::new_v4().to_string();
    let mut arguments = vec!["--session-id".into(), session.clone()];
    if !task.trim().is_empty() {
        // After `--`, a task that starts with a dash is still a task.
        arguments.extend(["--".into(), task.trim().into()]);
    }
    ask(&engine, claude(session.clone(), cwd, arguments, cols, rows)).await?;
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
    for SessionInfo { session, cwd, .. } in sessions {
        let arguments = vec!["--resume".into(), session.clone()];
        ask(&engine, claude(session, cwd, arguments, cols, rows)).await?;
    }
    Ok(())
}

fn claude(session: String, cwd: String, arguments: Vec<String>, cols: u16, rows: u16) -> Command {
    let argv = [vec!["claude".into()], arguments].concat();
    Command::Start(StartOptions { session, cwd, argv, agent: Some(Agent::Claude), cols, rows })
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
