mod commands;
mod engine;
mod notify;

use tauri::{Manager, RunEvent, WindowEvent};

fn main() {
    let app = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            // Another folder means another engine, so a test copy can run beside the real app.
            let folder = match std::env::var_os("AGENT_SPACE_FOLDER") {
                Some(folder) => folder.into(),
                None => app.path().app_data_dir()?,
            };
            app.manage(engine::Engine::new(app.handle().clone(), folder));
            notify::start(app.handle());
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
            commands::attach_session,
            commands::detach_session,
            commands::send_input,
            commands::resize_session,
            commands::stop_session,
            commands::answer_request,
        ])
        .build(tauri::generate_context!())
        .expect("the app could not start");
    app.run(|app, event| match event {
        RunEvent::Reopen { .. } => notify::show_window(app),
        RunEvent::Exit => notify::clear(),
        _ => {}
    });
}
