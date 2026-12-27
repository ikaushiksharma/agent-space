mod chats;
mod commands;
mod engine;
mod notify;
mod terminals;

use tauri::{Emitter, Manager, RunEvent, WindowEvent};

fn main() {
    let app = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            // Another folder means another engine, so a test copy can run beside the real app.
            let folder = match std::env::var_os("AGENT_SPACE_FOLDER") {
                Some(folder) => folder.into(),
                None => app.path().app_data_dir()?,
            };
            let program = std::env::current_exe()?.with_file_name("agent-engine");
            let window = app.handle().clone();
            let emit = move |event: &str, payload| {
                let _ = window.emit(event, payload);
            };
            app.manage(engine::Engine::new(program, folder, Box::new(emit)));
            notify::start(app.handle());
            terminals::watch(app.handle().clone());
            Ok(())
        })
        .on_window_event(|window, event| {
            // Closing only hides the window, so raised hands can still reach you. Cmd+Q quits.
            if let WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                let _ = window.hide();
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::list_sessions,
            commands::start_session,
            commands::continue_sessions,
            commands::attach_session,
            commands::detach_session,
            commands::send_input,
            commands::resize_session,
            commands::stop_session,
            commands::answer_request,
            commands::list_chats,
            commands::open_chat,
            commands::list_terminals,
            commands::move_terminal,
            commands::lost_sessions,
            commands::restore_sessions,
            commands::forget_lost_sessions,
        ])
        .build(tauri::generate_context!())
        .expect("the app could not start");
    app.run(|app, event| match event {
        RunEvent::Reopen { .. } => notify::show_window(app),
        RunEvent::Exit => notify::clear(),
        _ => {}
    });
}
