//! The window's place on the screen.

use objc2::msg_send;
use objc2::runtime::AnyObject;
use objc2_foundation::NSString;
use tauri::{App, Manager, WebviewWindow};

/// The Mac remembers the window's size and place. It appears only once it is there.
pub fn show_where_it_was(app: &App) -> tauri::Result<()> {
    let Some(window) = app.get_webview_window("main") else { return Ok(()) };
    // SAFETY: the window exists, and setup runs on the main thread, where windows may be changed.
    unsafe {
        let frame = window.ns_window()?.cast::<AnyObject>();
        let _: bool = msg_send![frame, setFrameAutosaveName: &*NSString::from_str("main")];
    }
    window.show()
}

/// Above other windows, on every desktop. Not over full screen apps: macOS only allows that to apps
/// without a Dock icon, and the menu bar item is there for it.
#[tauri::command]
pub fn keep_on_top(window: WebviewWindow, on: bool) -> Result<(), String> {
    let change = window.set_always_on_top(on).and_then(|()| window.set_visible_on_all_workspaces(on));
    change.map_err(|error| error.to_string())
}
