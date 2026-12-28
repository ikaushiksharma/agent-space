//! One terminal in the window. It gets new output only after it has drawn the last, because
//! whatever is sent sooner piles up in the window's memory without any limit.

use tauri::ipc::{Channel, InvokeResponseBody, IpcResponse};

/// About what the engine remembers. With more than this waiting, starting over is quicker.
const MAX_WAITING: usize = 1024 * 1024;

/// Terminal bytes for the window: one byte that says whether this is a replay, then the bytes.
pub struct TerminalData(Vec<u8>);

impl TerminalData {
    fn new(replay: bool, data: &[u8]) -> Self {
        Self([&[u8::from(replay)], data].concat())
    }
}

impl IpcResponse for TerminalData {
    fn body(self) -> tauri::Result<InvokeResponseBody> {
        Ok(InvokeResponseBody::Raw(self.0))
    }
}

pub struct Screen {
    window: Channel<TerminalData>,
    /// The window has not drawn the last piece yet.
    is_drawing: bool,
    replay: Option<Vec<u8>>,
    /// What came after the replay. Kept apart, because only this may be answered by the terminal.
    output: Vec<u8>,
    /// Output was skipped, so nothing makes sense until the next replay.
    is_behind: bool,
}

impl Screen {
    pub fn new(window: Channel<TerminalData>) -> Self {
        Self { window, is_drawing: false, replay: None, output: Vec::new(), is_behind: false }
    }

    pub fn id(&self) -> u32 {
        self.window.id()
    }

    pub fn replay(&mut self, data: Vec<u8>) {
        self.replay = Some(data);
        self.output = Vec::new();
        self.is_behind = false;
        self.send();
    }

    pub fn output(&mut self, data: &[u8]) {
        if self.is_behind {
            return;
        }
        self.output.extend_from_slice(data);
        if self.is_drawing && self.output.len() > MAX_WAITING {
            self.output = Vec::new();
            self.is_behind = true;
        }
        self.send();
    }

    /// The window has drawn the last piece. True if it now needs a replay to catch up.
    pub fn drawn(&mut self) -> bool {
        self.is_drawing = false;
        self.send();
        self.is_behind && !self.is_drawing
    }

    fn send(&mut self) {
        if self.is_drawing {
            return;
        }
        let data = match self.replay.take() {
            Some(replay) => TerminalData::new(true, &replay),
            None if self.output.is_empty() => return,
            None => TerminalData::new(false, &std::mem::take(&mut self.output)),
        };
        self.is_drawing = self.window.send(data).is_ok();
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use super::*;

    fn screen() -> (Screen, impl Fn() -> Vec<Vec<u8>>) {
        let sent = Arc::new(Mutex::new(Vec::new()));
        let seen = sent.clone();
        let window = Channel::new(move |body| {
            if let InvokeResponseBody::Raw(data) = body {
                seen.lock().unwrap().push(data);
            }
            Ok(())
        });
        (Screen::new(window), move || std::mem::take(&mut *sent.lock().unwrap()))
    }

    #[test]
    fn output_waits_until_the_last_piece_is_drawn() {
        let (mut screen, sent) = screen();
        screen.replay(Vec::new());
        assert_eq!(sent(), [b"\x01"], "a new terminal is told even when there is nothing yet");
        screen.output(b"a");
        screen.output(b"b");
        assert!(sent().is_empty());
        assert!(!screen.drawn());
        assert_eq!(sent(), [b"\x00ab"]);
        assert!(!screen.drawn());
        screen.output(b"c");
        assert_eq!(sent(), [b"\x00c"], "a window that keeps up gets everything at once");
    }

    #[test]
    fn live_output_is_never_mixed_into_a_replay() {
        let (mut screen, sent) = screen();
        screen.output(b"a");
        screen.replay(b"old".to_vec());
        screen.output(b"new");
        screen.drawn();
        screen.drawn();
        assert_eq!(sent(), [&b"\x00a"[..], b"\x01old", b"\x00new"]);
    }

    #[test]
    fn a_window_far_behind_starts_over() {
        let (mut screen, sent) = screen();
        screen.output(b"a");
        for _ in 0..100 {
            screen.output(&[b'x'; 64 * 1024]);
            assert!(screen.output.len() <= MAX_WAITING);
        }
        assert_eq!(sent(), [b"\x00a"]);
        assert!(screen.drawn(), "it has to ask for a replay");
        screen.output(b"cut off");
        assert!(sent().is_empty());
        screen.replay(b"latest".to_vec());
        assert_eq!(sent(), [b"\x01latest"]);
        assert!(!screen.drawn());
    }
}
