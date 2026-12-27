//! Passes a WebSocket connection through and reads along.
//!
//! Codex's terminal talks to its server through one of these. Everything is passed on unchanged.
//! `Injector` can add a message of ours to the terminal's side of the conversation.

use std::io::{self, Read, Write};
use std::net::Shutdown;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::thread;

const MAX_HEAD: usize = 64 * 1024;

pub trait Reader: Send + 'static {
    fn terminal_said(&mut self, message: &[u8]);
    fn server_said(&mut self, message: &[u8]);
}

#[derive(Clone)]
pub struct Injector(Arc<Mutex<ToServer>>);

struct ToServer {
    stream: UnixStream,
    /// The terminal is in the middle of a message, so ours has to wait.
    busy: bool,
    waiting: Vec<Vec<u8>>,
}

/// Serves `socket` for as long as `reader` returns something for a new connection.
pub fn listen<R: Reader>(
    socket: &Path,
    server: PathBuf,
    reader: impl Fn(Injector) -> Option<R> + Send + 'static,
) -> io::Result<()> {
    let listener = UnixListener::bind(socket)?;
    thread::spawn(move || {
        for terminal in listener.incoming().flatten() {
            // Without the server there is nothing to relay. The terminal reports the lost connection.
            let relayed = UnixStream::connect(&server).and_then(|server| relay(terminal, server, &reader));
            if let Ok(false) = relayed {
                break;
            }
        }
    });
    Ok(())
}

fn relay<R: Reader>(
    terminal: UnixStream,
    server: UnixStream,
    reader: &impl Fn(Injector) -> Option<R>,
) -> io::Result<bool> {
    let to_server = Injector(Arc::new(Mutex::new(ToServer {
        stream: server.try_clone()?,
        busy: true, // Until the opening handshake is through.
        waiting: Vec::new(),
    })));
    let Some(reader) = reader(to_server.clone()) else { return Ok(false) };
    let reader = Arc::new(Mutex::new(reader));
    let (mut from_terminal, mut from_server) = (terminal.try_clone()?, server.try_clone()?);
    let mut to_terminal = terminal.try_clone()?;

    let reads = reader.clone();
    thread::spawn(move || {
        let _ = pump(
            &mut from_terminal,
            |data, busy| to_server.pass(data, busy),
            |text| {
                reads.lock().unwrap().terminal_said(text);
            },
        );
        let _ = server.shutdown(Shutdown::Both);
    });
    thread::spawn(move || {
        let _ = pump(
            &mut from_server,
            |data, _| to_terminal.write_all(data),
            |text| {
                reader.lock().unwrap().server_said(text);
            },
        );
        let _ = terminal.shutdown(Shutdown::Both);
    });
    Ok(true)
}

impl Injector {
    pub fn send(&self, message: &[u8]) {
        let frame = frame(message);
        let mut to_server = self.0.lock().unwrap();
        if to_server.busy {
            to_server.waiting.push(frame);
        } else {
            let _ = to_server.stream.write_all(&frame);
        }
    }

    fn pass(&self, data: &[u8], busy: bool) -> io::Result<()> {
        let mut to_server = self.0.lock().unwrap();
        to_server.stream.write_all(data)?;
        to_server.busy = busy;
        if !busy {
            for frame in std::mem::take(&mut to_server.waiting) {
                to_server.stream.write_all(&frame)?;
            }
        }
        Ok(())
    }
}

/// Copies one direction frame by frame. `pass` also learns whether a message is still incomplete.
fn pump(
    source: &mut impl Read,
    mut pass: impl FnMut(&[u8], bool) -> io::Result<()>,
    mut read: impl FnMut(&[u8]),
) -> io::Result<()> {
    let mut data = Vec::new();
    let mut buffer = vec![0; 32 * 1024];
    let mut message = Vec::new();
    let mut opened = false;
    let mut readable = true;
    loop {
        let count = source.read(&mut buffer)?;
        if count == 0 {
            return Ok(());
        }
        data.extend_from_slice(&buffer[..count]);
        let mut done = 0;
        if !opened {
            let Some(end) = data.windows(4).position(|window| window == b"\r\n\r\n") else {
                if data.len() > MAX_HEAD {
                    return Err(io::ErrorKind::InvalidData.into());
                }
                continue;
            };
            done = end + 4;
            pass(&data[..done], false)?;
            opened = true;
        }
        while let Some(frame) = Frame::parse(&data[done..]) {
            let whole = &data[done..done + frame.end];
            // Compressed messages can't be read. The terminal still works, only its state stays unknown.
            readable &= !frame.compressed;
            if frame.is_text && readable {
                frame.unmask(&whole[frame.start..], &mut message);
            }
            let incomplete = frame.is_data && !frame.last;
            pass(whole, incomplete)?;
            if frame.is_text && frame.last && readable {
                read(&message);
                message.clear();
            }
            done += frame.end;
        }
        data.drain(..done);
        // One very long message should not keep its memory for the rest of the session.
        if data.is_empty() && data.capacity() > 1 << 20 {
            data = Vec::new();
            message = Vec::new();
        }
    }
}

struct Frame {
    start: usize,
    end: usize,
    last: bool,
    /// Part of a message, not a ping or a close.
    is_data: bool,
    is_text: bool,
    compressed: bool,
    key: Option<[u8; 4]>,
}

impl Frame {
    /// Reads the frame at the start of `data`, or nothing until all of it is there.
    fn parse(data: &[u8]) -> Option<Self> {
        let (&first, &second) = (data.first()?, data.get(1)?);
        let (length, mut start) = match second & 0x7f {
            126 => (u16::from_be_bytes(data.get(2..4)?.try_into().ok()?) as u64, 4),
            127 => (u64::from_be_bytes(data.get(2..10)?.try_into().ok()?), 10),
            length => (length as u64, 2),
        };
        let mut key = None;
        if second & 0x80 != 0 {
            key = Some(data.get(start..start + 4)?.try_into().ok()?);
            start += 4;
        }
        let end = start.checked_add(usize::try_from(length).ok()?)?;
        let kind = first & 0x0f;
        (data.len() >= end).then_some(Self {
            start,
            end,
            last: first & 0x80 != 0,
            is_data: kind <= 2,
            is_text: kind <= 1,
            compressed: first & 0x70 != 0,
            key,
        })
    }

    fn unmask(&self, payload: &[u8], message: &mut Vec<u8>) {
        match self.key {
            None => message.extend_from_slice(payload),
            Some(key) => message.extend(payload.iter().zip(key.iter().cycle()).map(|(byte, key)| byte ^ key)),
        }
    }
}

/// A text frame as a client sends it. The key may be anything, and zeros leave the text as it is.
fn frame(message: &[u8]) -> Vec<u8> {
    let mut frame = vec![0x81];
    match message.len() {
        length @ 0..126 => frame.push(0x80 | length as u8),
        length @ 126..65536 => {
            frame.push(0x80 | 126);
            frame.extend((length as u16).to_be_bytes());
        }
        length => {
            frame.push(0x80 | 127);
            frame.extend((length as u64).to_be_bytes());
        }
    }
    frame.extend([0; 4]);
    frame.extend_from_slice(message);
    frame
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Hands out its data a few bytes at a time.
    struct Slow<'a>(&'a [u8], usize);

    impl Read for Slow<'_> {
        fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
            let count = self.1.min(self.0.len());
            buffer[..count].copy_from_slice(&self.0[..count]);
            self.0 = &self.0[count..];
            Ok(count)
        }
    }

    #[test]
    fn everything_is_passed_on_unchanged_and_read() {
        let long = "x".repeat(70_000);
        let mut sent = b"GET / HTTP/1.1\r\n\r\n".to_vec();
        sent.extend(frame(b"one"));
        sent.extend([0x89, 0]); // A ping.
        sent.extend([0x01, 0x83, 1, 2, 3, 4, b't' ^ 1, b'w' ^ 2, b'o' ^ 3]); // "two", then more of it.
        sent.extend([0x80, 0x01, b'!']);
        sent.extend(frame("y".repeat(300).as_bytes()));
        sent.extend(frame(long.as_bytes()));
        for size in [1, 7, 32 * 1024] {
            let (mut passed, mut texts, mut busy) = (Vec::new(), Vec::new(), Vec::new());
            let pass = |data: &[u8], incomplete| {
                passed.extend_from_slice(data);
                busy.push(incomplete);
                Ok(())
            };
            pump(&mut Slow(&sent, size), pass, |text| texts.push(String::from_utf8(text.to_vec()).unwrap())).unwrap();
            assert!(passed == sent, "in parts of {size}");
            assert_eq!(texts, ["one", "two!", &"y".repeat(300), &long]);
            assert_eq!(busy, [false, false, false, true, false, false, false]);
        }
    }

    #[test]
    fn our_message_waits_for_the_end_of_the_terminals() {
        let (ours, mut server) = UnixStream::pair().unwrap();
        let injector = Injector(Arc::new(Mutex::new(ToServer { stream: ours, busy: false, waiting: Vec::new() })));
        injector.pass(b"half", true).unwrap();
        injector.send(b"ok");
        injector.pass(b"rest", false).unwrap();
        let mut seen = [0; 16];
        server.read_exact(&mut seen).unwrap();
        assert_eq!(&seen, b"halfrest\x81\x82\0\0\0\0ok");
    }
}
