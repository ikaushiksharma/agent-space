//! Takes the app off this Mac: its sessions, its engine and every file it made. The chats belong to
//! Claude Code and Codex, so they stay.

use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command as Process, Stdio};
use std::thread;

use anyhow::{Context, Result};
use tauri::menu::{Menu, MenuItem};
use tauri::{App, AppHandle, Manager};
use tauri_plugin_dialog::{DialogExt, MessageDialogButtons, MessageDialogKind};

use crate::engine::Engine;

const ITEM: &str = "remove";

/// Adds it to the app's menu, just above Quit.
pub fn add_to_menu(app: &App) -> tauri::Result<()> {
    let menu = Menu::default(app.handle())?;
    if let Some(first) = menu.items()?.first().and_then(|item| item.as_submenu()) {
        let item = MenuItem::with_id(app, ITEM, "Remove Agent Space…", true, None::<&str>)?;
        first.insert(&item, first.items()?.len().saturating_sub(1))?;
    }
    app.set_menu(menu)?;
    app.on_menu_event(|app, event| {
        if event.id() == ITEM {
            let app = app.clone();
            // The question waits for an answer, which the window's own thread must not do.
            thread::spawn(move || ask(&app));
        }
    });
    Ok(())
}

fn ask(app: &AppHandle) {
    let question = "Every session in the office stops, and the app's own files are deleted. The app moves to the \
                    Trash.\n\nYour Claude Code and Codex chats stay, and you can continue them in Terminal.";
    let buttons = MessageDialogButtons::OkCancelCustom("Remove".into(), "Cancel".into());
    let dialog = app.dialog().message(question).title("Remove Agent Space?").kind(MessageDialogKind::Warning);
    if !dialog.buttons(buttons).blocking_show() {
        return;
    }
    match remove(app) {
        Ok(()) => app.exit(0),
        Err(error) => {
            let dialog = app.dialog().message(format!("Nothing was deleted: {error:#}."));
            dialog.title("Could not remove Agent Space").kind(MessageDialogKind::Error).blocking_show();
        }
    }
}

fn remove(app: &AppHandle) -> Result<()> {
    let engine = app.state::<Engine>();
    let library = app.path().home_dir()?.join("Library");
    let identifier = &app.config().identifier;
    // A test copy shares the rest with the real app.
    let is_real = engine.shut_down()?;
    let files = if is_real { files(&library, identifier) } else { Vec::new() };
    sweep(std::process::id(), is_real.then_some(identifier), files.into_iter().chain([engine.folder().to_owned()]))?;
    if let Some(bundle) = std::env::current_exe()?.ancestors().nth(3).filter(|path| is_real && is_bundle(path)) {
        // Anything the Trash refuses is shown, so you can remove it yourself.
        if !trash(bundle) {
            let _ = Process::new("/usr/bin/open").arg("-R").arg(bundle).status();
        }
    }
    Ok(())
}

fn is_bundle(path: &Path) -> bool {
    path.extension().is_some_and(|extension| extension == "app")
}

/// What macOS keeps for the app.
fn files(library: &Path, identifier: &str) -> Vec<PathBuf> {
    vec![
        library.join("Caches").join(identifier),
        library.join("HTTPStorages").join(identifier),
        library.join("WebKit").join(identifier),
        library.join("Preferences").join(format!("{identifier}.plist")),
        library.join("Saved Application State").join(format!("{identifier}.savedState")),
    ]
}

/// Deletes the files once the app is gone, because it saves some of them while it quits.
fn sweep(app: u32, settings: Option<&String>, files: impl Iterator<Item = PathBuf>) -> Result<()> {
    let script = r#"
        while kill -0 "$1" 2>/dev/null; do sleep 0.2; done
        [ -z "$2" ] || defaults delete "$2"
        shift 2
        rm -rf -- "$@"
    "#;
    let mut process = Process::new("/bin/sh");
    process.args(["-c", script, "sh", &app.to_string(), settings.map_or("", String::as_str)]).args(files);
    process.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    process.process_group(0).spawn().context("could not delete the files")?;
    Ok(())
}

#[cfg(target_os = "macos")]
fn trash(path: &Path) -> bool {
    use objc2_foundation::{NSFileManager, NSString, NSURL};

    let url = NSURL::fileURLWithPath(&NSString::from_str(&path.to_string_lossy()));
    NSFileManager::defaultManager().trashItemAtURL_resultingItemURL_error(&url, None).is_ok()
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::time::{Duration, Instant};

    use super::*;

    #[test]
    fn only_the_apps_own_files_go_and_only_after_it_quit() {
        let library = std::env::temp_dir().join(format!("as remove {}", std::process::id()));
        let ours = files(&library, "dev.example.app");
        let others = files(&library, "dev.example.app.other");
        for file in ours.iter().chain(&others) {
            fs::create_dir_all(file).unwrap();
            fs::write(file.join("data"), "x").unwrap();
        }
        let mut app = Process::new("/bin/sleep").arg("60").spawn().unwrap();
        sweep(app.id(), None, ours.clone().into_iter()).unwrap();
        thread::sleep(Duration::from_millis(500));
        assert!(ours.iter().all(|file| file.exists()), "the app still runs");

        app.kill().unwrap();
        app.wait().unwrap();
        let deadline = Instant::now() + Duration::from_secs(5);
        while ours.iter().any(|file| file.exists()) {
            assert!(Instant::now() < deadline);
            thread::sleep(Duration::from_millis(50));
        }
        assert!(others.iter().all(|file| file.join("data").exists()));
        fs::remove_dir_all(library).unwrap();
    }
}
