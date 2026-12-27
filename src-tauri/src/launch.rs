//! Starts the engine from its own copy outside the app, as a job of macOS itself.
//!
//! As the app's child, everything its agents open would count as opened by the app. Quitting or
//! updating the app would then cost running agents the access to folders you had allowed.

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command as Process, Stdio};

use anyhow::{Context, Result, ensure};

/// macOS shows this name when it asks whether agents may open a folder.
const NAME: &str = "Agent Space";

/// Only call this while no engine runs, because it replaces the copy.
pub fn start(program: &Path, folder: &Path, label: &str) -> Result<()> {
    let copy = install(program, folder)?;
    // A job stays known after its engine has left, and then only has to start again. This never
    // ends an engine that is running after all.
    if launchctl(&["kickstart", &target(label)])? {
        return Ok(());
    }
    let job = folder.join("engine.plist");
    fs::write(&job, describe(label, &[&copy, folder]))?;
    let started = launchctl(&["bootstrap", &domain(), &job.to_string_lossy()])?;
    ensure!(started, "macOS did not start the engine");
    Ok(())
}

/// Makes macOS forget the job. Ends the engine if it still runs.
pub fn forget(label: &str) {
    let _ = launchctl(&["bootout", &target(label)]);
}

#[cfg(test)]
pub fn is_known(label: &str) -> bool {
    launchctl(&["print", &target(label)]).unwrap()
}

fn install(program: &Path, folder: &Path) -> Result<PathBuf> {
    fs::create_dir_all(folder)?;
    let copy = folder.join(NAME);
    let content = fs::read(program).with_context(|| format!("the engine is missing at {}", program.display()))?;
    // An unchanged copy stays, so macOS doesn't ask for folders again.
    if fs::read(&copy).is_ok_and(|current| current == content) {
        return Ok(copy);
    }
    let draft = folder.join("engine.new");
    fs::write(&draft, content)?;
    fs::set_permissions(&draft, fs::Permissions::from_mode(0o700))?;
    fs::rename(&draft, &copy)?;
    Ok(copy)
}

fn describe(label: &str, command: &[&Path]) -> String {
    let text = |text: &str| text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
    let words: String =
        command.iter().map(|word| format!("<string>{}</string>", text(&word.to_string_lossy()))).collect();
    // Without "Interactive", macOS slows the agents down like background work. The interval is how
    // long it waits before a second start, usually 10 seconds, so the app can be reopened at once.
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>Label</key><string>{}</string>
<key>ProgramArguments</key><array>{words}</array>
<key>RunAtLoad</key><true/>
<key>ProcessType</key><string>Interactive</string>
<key>ThrottleInterval</key><integer>1</integer>
</dict></plist>
"#,
        text(label)
    )
}

fn domain() -> String {
    // SAFETY: getuid can't fail.
    format!("gui/{}", unsafe { libc::getuid() })
}

fn target(label: &str) -> String {
    format!("{}/{label}", domain())
}

fn launchctl(arguments: &[&str]) -> Result<bool> {
    let mut process = Process::new("/bin/launchctl");
    let quiet = process.args(arguments).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    Ok(quiet.status().context("could not reach launchd")?.success())
}
