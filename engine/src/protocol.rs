//! Messages between the window and the engine.
//!
//! Every frame is `[length: u32 LE][kind: u8][payload]`. JSON frames carry requests, replies and
//! events. Terminal bytes use their own kinds, so output is never re-encoded as JSON.

use std::io::{self, Read, Write};

use serde::{Deserialize, Serialize};

pub const VERSION: u32 = 1;
const MAX_FRAME: usize = 8 * 1024 * 1024;

const JSON: u8 = 0;
const REPLAY: u8 = 1;
const OUTPUT: u8 = 2;
const INPUT: u8 = 3;

pub type SessionId = String;

#[derive(Debug, Clone, PartialEq)]
pub enum Frame {
    Json(Vec<u8>),
    /// Everything remembered so far. The viewer must not answer terminal queries found in it.
    Replay(SessionId, Vec<u8>),
    Output(SessionId, Vec<u8>),
    Input(SessionId, Vec<u8>),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Request {
    pub id: u64,
    #[serde(flatten)]
    pub command: Command,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "command", rename_all = "snake_case")]
pub enum Command {
    Hello,
    List,
    Start(StartOptions),
    /// Sends a replay, then live output, for this session.
    Attach {
        session: SessionId,
    },
    Detach {
        session: SessionId,
    },
    Resize {
        session: SessionId,
        cols: u16,
        rows: u16,
    },
    Stop {
        session: SessionId,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StartOptions {
    pub session: SessionId,
    pub cwd: String,
    /// Program and arguments. Found through the user's login shell, so it works from Finder too.
    pub argv: Vec<String>,
    pub cols: u16,
    pub rows: u16,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SessionInfo {
    pub session: SessionId,
    pub cwd: String,
    pub argv: Vec<String>,
    pub pid: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Message {
    Ok {
        id: u64,
    },
    Hello {
        id: u64,
        version: u32,
        pid: u32,
    },
    Sessions {
        id: u64,
        sessions: Vec<SessionInfo>,
    },
    Error {
        id: u64,
        message: String,
    },
    Exited {
        session: SessionId,
        code: u32,
    },
    /// The window fell too far behind and was detached. It should attach again.
    Lagged {
        session: SessionId,
    },
}

impl Frame {
    pub fn json(value: &impl Serialize) -> Self {
        Frame::Json(serde_json::to_vec(value).expect("protocol types always serialize"))
    }

    pub fn write(&self, out: &mut impl Write) -> io::Result<()> {
        let (kind, session, data) = match self {
            Frame::Json(data) => (JSON, None, data),
            Frame::Replay(session, data) => (REPLAY, Some(session), data),
            Frame::Output(session, data) => (OUTPUT, Some(session), data),
            Frame::Input(session, data) => (INPUT, Some(session), data),
        };
        let mut head = Vec::with_capacity(48);
        head.extend([0; 4]);
        head.push(kind);
        if let Some(session) = session {
            let length = u8::try_from(session.len()).map_err(|_| invalid("session id too long"))?;
            head.push(length);
            head.extend(session.as_bytes());
        }
        let length = head.len() - 4 + data.len();
        if length > MAX_FRAME {
            return Err(invalid("frame too large"));
        }
        head[..4].copy_from_slice(&(length as u32).to_le_bytes());
        out.write_all(&head)?;
        out.write_all(data)?;
        out.flush()
    }

    pub fn read(input: &mut impl Read) -> io::Result<Self> {
        let mut length = [0; 4];
        input.read_exact(&mut length)?;
        let length = u32::from_le_bytes(length) as usize;
        if length == 0 || length > MAX_FRAME {
            return Err(invalid("bad frame length"));
        }
        let mut body = vec![0; length];
        input.read_exact(&mut body)?;
        let kind = body[0];
        if kind == JSON {
            return Ok(Frame::Json(body.split_off(1)));
        }
        let end = 2 + *body.get(1).ok_or_else(|| invalid("missing session id"))? as usize;
        let session = body.get(2..end).ok_or_else(|| invalid("short session id"))?;
        let session = String::from_utf8(session.to_vec()).map_err(|_| invalid("bad session id"))?;
        let data = body.split_off(end);
        match kind {
            REPLAY => Ok(Frame::Replay(session, data)),
            OUTPUT => Ok(Frame::Output(session, data)),
            INPUT => Ok(Frame::Input(session, data)),
            _ => Err(invalid("unknown frame kind")),
        }
    }
}

fn invalid(message: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frames_survive_a_round_trip() {
        let frames = [
            Frame::json(&Request { id: 7, command: Command::List }),
            Frame::Replay("a".into(), vec![]),
            Frame::Output("session-1".into(), vec![0, 27, 255]),
            Frame::Input("s".into(), b"hi\r".to_vec()),
        ];
        let mut bytes = Vec::new();
        for frame in &frames {
            frame.write(&mut bytes).unwrap();
        }
        let mut input = bytes.as_slice();
        for frame in &frames {
            assert_eq!(&Frame::read(&mut input).unwrap(), frame);
        }
    }

    #[test]
    fn bad_frames_are_refused() {
        for bytes in [&[0, 0, 0, 0][..], &[255, 255, 255, 255, 0], &[2, 0, 0, 0, OUTPUT, 9]] {
            assert!(Frame::read(&mut &*bytes).is_err());
        }
    }
}
