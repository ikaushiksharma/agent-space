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
    let mut argv = vec!["claude".into(), "--session-id".into(), session.clone()];
    if !task.trim().is_empty() {
        // After `--`, a task that starts with a dash is still a task.
        argv.extend(["--".into(), task.trim().into()]);
    }
    ask(
        &engine,
        Command::Start(StartOptions { session: session.clone(), cwd, argv, agent: Some(Agent::Claude), cols, rows }),
    )
    .await?;
    Ok(session)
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
