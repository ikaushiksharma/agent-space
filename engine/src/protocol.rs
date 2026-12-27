//! Messages between the window and the engine.
//!
//! Every frame is `[length: u32 LE][kind: u8][payload]`. JSON frames carry requests, replies and
//! events. Terminal bytes use their own kinds, so output is never re-encoded as JSON.

use std::io::{self, Read, Write};

use serde::{Deserialize, Serialize};

pub const VERSION: u32 = 5;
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
pub struct Call {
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
    /// Answers one exact request. Refused if that request is no longer open.
    Answer {
        session: SessionId,
        request: u64,
        answer: Answer,
    },
    /// Lists desks whose sessions were cut off, such as by a restart of the Mac.
    Lost,
    /// Stops offering these to be brought back.
    Forget {
        sessions: Vec<SessionId>,
    },
}

/// What it takes to continue a session later.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Desk {
    pub session: SessionId,
    pub agent: Agent,
    pub chat: String,
    pub cwd: String,
    pub name: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StartOptions {
    pub session: SessionId,
    pub cwd: String,
    /// Program and arguments. Found through the user's login shell, so it works from Finder too.
    pub argv: Vec<String>,
    /// Set for programs whose state the engine can follow.
    pub agent: Option<Agent>,
    /// The chat this continues.
    #[serde(default)]
    pub chat: Option<String>,
    pub cols: u16,
    pub rows: u16,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SessionInfo {
    pub session: SessionId,
    pub cwd: String,
    pub agent: Option<Agent>,
    pub pid: Option<u32>,
    /// The chat's own ID, for continuing it later. Unknown until the agent has told it.
    #[serde(default)]
    pub chat: Option<String>,
    /// Sessions are listed in the order they started.
    #[serde(default)]
    pub started: u64,
    /// The terminal's size, for reading its output without opening it.
    #[serde(default)]
    pub cols: u16,
    #[serde(default)]
    pub rows: u16,
    /// Missing from version 1, whose sessions a newer app still has to list.
    #[serde(default)]
    pub status: Status,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum Agent {
    Claude,
    Codex,
}

/// What an agent is doing, in the same words for every kind of agent.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct Status {
    pub activity: Activity,
    /// When the activity last changed, or a hand went up or down. Milliseconds since 1970.
    pub since: u64,
    pub name: Option<String>,
    /// Your latest request.
    pub prompt: Option<String>,
    /// The current step while working, the last line when finished, the reason when failed.
    pub detail: Option<String>,
    pub helpers: Vec<Helper>,
    /// The hand is up while this is not empty.
    pub requests: Vec<Request>,
}

/// Another agent that a session's agent started for a part of the work.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(from = "AnyHelper")]
pub struct Helper {
    /// Its task, or what kind of helper it is.
    pub name: String,
    /// What it is doing right now.
    pub step: Option<String>,
}

/// Up to version 3 a helper was only a name, and a newer app still has to list those sessions.
#[derive(Deserialize)]
#[serde(untagged)]
enum AnyHelper {
    Name(String),
    Full { name: String, step: Option<String> },
}

impl From<AnyHelper> for Helper {
    fn from(helper: AnyHelper) -> Self {
        match helper {
            AnyHelper::Name(name) => Self { name, step: None },
            AnyHelper::Full { name, step } => Self { name, step },
        }
    }
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum Activity {
    #[default]
    Starting,
    Idle,
    Working,
    Finished,
    Failed,
}

/// Something only the user can decide.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Request {
    pub id: u64,
    pub kind: RequestKind,
    pub summary: String,
    /// The exact command, file or choices.
    pub detail: String,
    /// The helper that asked, if it was not the main agent.
    pub helper: Option<String>,
    /// Whether Allow and Deny work. Otherwise it is answered in the terminal.
    pub answerable: bool,
    /// The terminal shows nothing about this until it is handed over with `Answer::Terminal`.
    pub only_here: bool,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum RequestKind {
    Permission,
    Question,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum Answer {
    Allow,
    Deny,
    /// Let the terminal ask instead.
    Terminal,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Message {
    Status {
        session: SessionId,
        status: Status,
    },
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
    Lost {
        id: u64,
        desks: Vec<Desk>,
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
    fn helpers_of_earlier_versions_are_understood() {
        let step = Some("Reading a.md".to_owned());
        let expected = [Helper { name: "fork".into(), step: None }, Helper { name: "Fix the docs".into(), step }];
        let sent = r#"["fork", { "name": "Fix the docs", "step": "Reading a.md" }]"#;
        assert_eq!(serde_json::from_str::<Vec<Helper>>(sent).unwrap(), expected);
        let again = serde_json::to_string(&expected).unwrap();
        assert_eq!(serde_json::from_str::<Vec<Helper>>(&again).unwrap(), expected);
    }

    #[test]
    fn frames_survive_a_round_trip() {
        let frames = [
            Frame::json(&Call { id: 7, command: Command::List }),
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
