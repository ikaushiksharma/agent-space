mod chats;
mod commands;
mod engine;
mod launch;
mod menubar;
mod notify;
mod remove;
mod screen;
mod terminals;
mod window;

use tauri::{Emitter, Manager, RunEvent, WindowEvent};

fn main() {
    let app = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            // Another folder means another engine, so a test copy can run beside the real app.
            let (folder, job) = match std::env::var_os("AGENT_SPACE_FOLDER") {
                Some(folder) => (folder.into(), None),
                None => (app.path().app_data_dir()?, Some(format!("{}.engine", app.config().identifier))),
            };
            let program = std::env::current_exe()?.with_file_name("agent-engine");
            let window = app.handle().clone();
            let emit = move |event: &str, payload| {
                let _ = window.emit(event, payload);
            };
            app.manage(engine::Engine::new(program, job, folder, Box::new(emit)));
            notify::start(app.handle());
            menubar::start(app.handle())?;
            terminals::watch(app.handle().clone());
            remove::add_to_menu(app)?;
            window::show_where_it_was(app)?;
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
            commands::output_drawn,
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
            commands::hide_text,
            window::keep_on_top,
        ])
        .build(tauri::generate_context!())
        .expect("the app could not start");
    app.run(|app, event| match event {
        RunEvent::Reopen { .. } => notify::show_window(app),
        RunEvent::Exit => notify::clear(),
        _ => {}
    });
}
