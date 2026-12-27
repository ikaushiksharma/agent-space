//! Remembers which chats are open, on disk, so they can be brought back after the Mac restarts.

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use crate::protocol::{Desk, SessionId};

#[derive(Default)]
pub struct Desks {
    file: PathBuf,
    desks: Mutex<Vec<Desk>>,
}

impl Desks {
    /// Starts with the desks that were open when the last engine stopped.
    pub fn open(folder: &Path) -> Self {
        let file = folder.join("desks.json");
        let desks = fs::read(&file).ok().and_then(|data| serde_json::from_slice(&data).ok()).unwrap_or_default();
        Self { file, desks: Mutex::new(desks) }
    }

    pub fn keep(&self, desk: Desk) {
        self.change(|desks| match desks.iter_mut().find(|known| known.session == desk.session) {
            Some(known) => *known = desk,
            None => desks.push(desk),
        });
    }

    pub fn forget(&self, sessions: &[SessionId]) {
        self.change(|desks| desks.retain(|desk| !sessions.contains(&desk.session)));
    }

    /// Desks whose sessions ended without anyone ending them.
    pub fn lost(&self, is_running: impl Fn(&str) -> bool) -> Vec<Desk> {
        self.desks.lock().unwrap().iter().filter(|desk| !is_running(&desk.session)).cloned().collect()
    }

    fn change(&self, change: impl FnOnce(&mut Vec<Desk>)) {
        let mut desks = self.desks.lock().unwrap();
        let before = desks.clone();
        change(&mut desks);
        if *desks != before
            && let Err(error) = self.save(&desks)
        {
            eprintln!("could not remember the open sessions: {error}");
        }
    }

    /// Replaces the file in one step, so a crash never leaves half of it.
    fn save(&self, desks: &[Desk]) -> std::io::Result<()> {
        let draft = self.file.with_extension("new");
        let mut file = OpenOptions::new().create(true).truncate(true).write(true).mode(0o600).open(&draft)?;
        file.write_all(&serde_json::to_vec_pretty(desks)?)?;
        fs::rename(draft, &self.file)
    }
}
