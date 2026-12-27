//! Codex adapter: what the messages between Codex's terminal and its server mean.
//!
//! `probes/codex_relay.py` shows these messages from a real session.

use std::collections::{HashMap, HashSet};

use serde::Deserialize;
use serde_json::value::RawValue;
use serde_json::{Value, json};

use crate::protocol::{Answer, RequestKind};
use crate::status::{Ask, Event};
use crate::text::{call, first_line, visible};

/// Arguments for the server that all Codex sessions share.
pub fn server(socket: &str) -> Vec<String> {
    ["codex", "app-server", "--listen", &format!("unix://{socket}")].map(Into::into).into()
}

/// Extra arguments that connect one terminal through our relay.
pub fn arguments(relay: &str) -> Vec<String> {
    vec!["--remote".into(), format!("unix://{relay}")]
}

/// The message that answers a request, or nothing if the terminal should.
pub fn decision(request: &Value, answer: Answer) -> Option<Vec<u8>> {
    let decision = match answer {
        Answer::Allow => "accept",
        Answer::Deny => "decline",
        Answer::Terminal => return None,
    };
    Some(json!({ "id": request, "result": { "decision": decision } }).to_string().into_bytes())
}

#[derive(Debug, PartialEq)]
pub enum Signal {
    Event(Event),
    /// The chat this terminal shows. Codex can continue it by this ID.
    Chat(String),
    Ask(Value, Ask),
    /// Someone answered, here or in the terminal.
    Answered(Value),
}

/// Follows one terminal's connection.
#[derive(Default)]
pub struct Conversation {
    /// The chat on screen. Helpers have chats of their own.
    main: Option<String>,
    helpers: HashSet<String>,
    /// This terminal's requests to open a chat. The answer says which chat it shows. The server's
    /// "started" messages can't tell, because every terminal gets them for every chat.
    opening: HashSet<String>,
    /// The files of changes that may need approval, by item.
    changes: HashMap<String, String>,
    last_message: Option<String>,
}

#[derive(Deserialize)]
struct Envelope<'a> {
    #[serde(borrow)]
    id: Option<&'a RawValue>,
    method: Option<&'a str>,
    #[serde(borrow)]
    params: Option<&'a RawValue>,
    #[serde(borrow)]
    result: Option<&'a RawValue>,
}

impl Conversation {
    pub fn terminal_said(&mut self, message: &[u8]) {
        if let Ok(Envelope { id: Some(id), method: Some(method), .. }) = serde_json::from_slice(message)
            && matches!(method, "thread/start" | "thread/resume" | "thread/fork")
        {
            self.opening.insert(id.get().to_owned());
        }
    }

    pub fn server_said(&mut self, message: &[u8]) -> Vec<Signal> {
        let Ok(envelope) = serde_json::from_slice::<Envelope>(message) else { return Vec::new() };
        let Some(method) = envelope.method else {
            let opened = envelope.id.is_some_and(|id| self.opening.remove(id.get()));
            let result = envelope.result.filter(|_| opened).and_then(parse);
            return result.map_or_else(Vec::new, |result: Value| self.opened(&result["thread"]));
        };
        // Most messages are pieces of text as they are written. They are skipped before parsing.
        let known = matches!(
            method,
            "thread/started"
                | "thread/name/updated"
                | "turn/started"
                | "turn/completed"
                | "item/started"
                | "item/completed"
                | "serverRequest/resolved"
        );
        if !known && envelope.id.is_none() {
            return Vec::new();
        }
        let Some(params) = envelope.params.and_then(parse) else { return Vec::new() };
        match envelope.id.and_then(parse) {
            Some(id) => self.ask(id, method, &params),
            None if method == "thread/started" => self.helper_started(&params["thread"]),
            None => self.notice(method, &params),
        }
    }

    /// The terminal shows another chat now.
    fn opened(&mut self, thread: &Value) -> Vec<Signal> {
        let Some(id) = thread["id"].as_str() else { return Vec::new() };
        // Titles are written in a hidden chat, and a helper's chat can be looked at without leaving this one.
        let is_side_chat = thread["ephemeral"] == true || thread["parentThreadId"].is_string();
        if is_side_chat || self.main.as_deref() == Some(id) {
            return Vec::new();
        }
        *self = Self { main: Some(id.to_owned()), opening: std::mem::take(&mut self.opening), ..Self::default() };
        let name = thread["name"].as_str().map(visible);
        vec![Signal::Chat(id.to_owned()), Signal::Event(Event::NewChat { name })]
    }

    fn helper_started(&mut self, thread: &Value) -> Vec<Signal> {
        let (Some(id), Some(parent)) = (thread["id"].as_str(), thread["parentThreadId"].as_str()) else {
            return Vec::new();
        };
        let is_ours = self.main.as_deref() == Some(parent) || self.helpers.contains(parent);
        if thread["ephemeral"] == true || !is_ours || !self.helpers.insert(id.to_owned()) {
            return Vec::new();
        }
        let name = ["agentNickname", "agentRole"].iter().find_map(|field| thread[field].as_str());
        let name = name.map_or_else(|| "Helper".into(), visible);
        vec![Signal::Event(Event::HelperStarted { id: id.to_owned(), name })]
    }

    fn notice(&mut self, method: &str, params: &Value) -> Vec<Signal> {
        if method == "serverRequest/resolved" {
            return vec![Signal::Answered(params["requestId"].clone())];
        }
        let Some(chat) = params["threadId"].as_str() else { return Vec::new() };
        let helper = self.helpers.contains(chat).then(|| chat.to_owned());
        if helper.is_none() && self.main.as_deref() != Some(chat) {
            return Vec::new();
        }
        let event = match method {
            "thread/name/updated" if helper.is_none() => {
                params["threadName"].as_str().map(|name| Event::Named(visible(name)))
            }
            "turn/started" if helper.is_none() => {
                self.last_message = None;
                Some(Event::Prompt(None))
            }
            "turn/completed" => Some(match helper {
                Some(id) => {
                    self.helpers.remove(&id);
                    Event::HelperEnded(id)
                }
                None => self.finished(&params["turn"]),
            }),
            "item/started" => self.item_started(helper, &params["item"]),
            "item/completed" => self.item_completed(helper, &params["item"]),
            _ => None,
        };
        event.map(Signal::Event).into_iter().collect()
    }

    fn finished(&mut self, turn: &Value) -> Event {
        self.changes.clear();
        match turn["status"].as_str() {
            Some("interrupted") => Event::Interrupted,
            Some("failed") => {
                let reason = turn["error"]["message"].as_str().and_then(first_line);
                Event::Failed(reason.unwrap_or_else(|| "unknown error".into()))
            }
            _ => Event::Finished { text: self.last_message.take(), more: !self.helpers.is_empty() },
        }
    }

    fn item_started(&mut self, helper: Option<String>, item: &Value) -> Option<Event> {
        let field = |name: &str| item[name].as_str().and_then(first_line);
        let text = match item["type"].as_str()? {
            "userMessage" if helper.is_none() => {
                let parts = item["content"].as_array()?.iter().filter_map(|part| part["text"].as_str());
                let text = parts.collect::<Vec<_>>().join("\n");
                return (!text.is_empty()).then(|| Event::Prompt(Some(visible(&text))));
            }
            "commandExecution" => shown_command(item).and_then(|command| first_line(&command))?,
            "fileChange" => {
                let files = changed_files(item);
                self.changes.insert(item["id"].as_str()?.to_owned(), files.clone());
                let name = files.lines().next()?.rsplit('/').next()?.to_owned();
                format!("Editing {name}")
            }
            "mcpToolCall" => format!("Using {} from {}", field("tool")?, field("server")?),
            "webSearch" => match field("query") {
                Some(query) => format!("Searching the web for {query}"),
                None => "Searching the web".into(),
            },
            "contextCompaction" => "Making room in its memory".into(),
            _ => return None,
        };
        Some(Event::Step { helper, text })
    }

    fn item_completed(&mut self, helper: Option<String>, item: &Value) -> Option<Event> {
        match item["type"].as_str()? {
            "agentMessage" if helper.is_none() => {
                self.last_message = item["text"].as_str().and_then(first_line);
                None
            }
            "commandExecution" | "fileChange" | "mcpToolCall" => {
                Some(Event::ToolDone { helper, call: call("item", &item["id"]) })
            }
            _ => None,
        }
    }

    fn ask(&mut self, id: Value, method: &str, params: &Value) -> Vec<Signal> {
        let chat = params["threadId"].as_str().unwrap_or_default();
        let helper = self.helpers.contains(chat).then(|| chat.to_owned());
        if helper.is_none() && self.main.as_deref() != Some(chat) {
            return Vec::new();
        }
        let field = |name: &str| params[name].as_str().map(visible);
        let reason = || field("reason").unwrap_or_default();
        let network = &params["networkApprovalContext"];
        let (kind, summary, detail, answerable) = match method {
            "item/commandExecution/requestApproval" => {
                if let Some(host) = network["host"].as_str() {
                    (RequestKind::Permission, "Connect to the internet".into(), visible(host), true)
                } else if let Some(command) = field("command") {
                    (RequestKind::Permission, "Run a command".into(), command, true)
                } else {
                    // Never offer Allow without showing what it allows.
                    (RequestKind::Permission, "Needs permission".into(), reason(), false)
                }
            }
            "item/fileChange/requestApproval" => {
                let files = params["itemId"].as_str().and_then(|item| self.changes.get(item)).cloned();
                let files = files.filter(|files| !files.is_empty());
                // A grant covers a whole folder for the session, which one click should not give away.
                let answerable = files.is_some() && !params["grantRoot"].is_string();
                (RequestKind::Permission, "Edit files".into(), files.unwrap_or_else(reason), answerable)
            }
            "item/permissions/requestApproval" => {
                (RequestKind::Permission, "Needs more access".into(), reason(), false)
            }
            "item/tool/requestUserInput" => {
                let (summary, detail) = crate::text::questions(&params["questions"]);
                (RequestKind::Question, summary, detail, false)
            }
            "mcpServer/elicitation/request" => {
                let server = field("serverName").unwrap_or_default();
                (RequestKind::Question, format!("{server} asks"), field("message").unwrap_or_default(), false)
            }
            // The rest are for the terminal program, not for the user.
            _ => return Vec::new(),
        };
        let call = call("item", &params["itemId"]);
        vec![Signal::Ask(id, Ask { helper, call, kind, summary, detail, answerable, hidden: false })]
    }
}

fn parse(raw: &RawValue) -> Option<Value> {
    serde_json::from_str(raw.get()).ok()
}

/// The command without the shell around it, for "what is it doing right now".
fn shown_command(item: &Value) -> Option<String> {
    let inner = match item["commandActions"].as_array().map(Vec::as_slice) {
        Some([only]) => only["command"].as_str(),
        _ => None,
    };
    inner.or(item["command"].as_str()).map(visible)
}

fn changed_files(item: &Value) -> String {
    let changes = item["changes"].as_array().map(Vec::as_slice).unwrap_or_default();
    changes.iter().filter_map(|change| change["path"].as_str()).map(visible).collect::<Vec<_>>().join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(conversation: &mut Conversation, message: Value) -> Vec<Signal> {
        conversation.server_said(message.to_string().as_bytes())
    }

    fn notice(conversation: &mut Conversation, method: &str, params: Value) -> Vec<Signal> {
        read(conversation, json!({ "method": method, "params": params }))
    }

    fn open(conversation: &mut Conversation, method: &str, thread: Value) -> Vec<Signal> {
        conversation.terminal_said(json!({ "id": "1", "method": method, "params": {} }).to_string().as_bytes());
        read(conversation, json!({ "id": "1", "result": { "thread": thread } }))
    }

    fn started() -> Conversation {
        let mut conversation = Conversation::default();
        let signals = open(&mut conversation, "thread/start", json!({ "id": "main" }));
        assert_eq!(signals, [Signal::Chat("main".into()), Signal::Event(Event::NewChat { name: None })]);
        conversation
    }

    #[test]
    fn a_command_is_asked_about_and_answered_by_its_own_id() {
        let mut conversation = started();
        let params = json!({ "threadId": "main", "itemId": "i", "command": "/bin/zsh -lc 'rm -rf build'" });
        let message = json!({ "id": 7, "method": "item/commandExecution/requestApproval", "params": params });
        let signals = read(&mut conversation, message);
        let [Signal::Ask(id, ask)] = &signals[..] else { panic!("{signals:?}") };
        assert_eq!((ask.detail.as_str(), ask.answerable), ("/bin/zsh -lc 'rm -rf build'", true));
        let answer: Value = serde_json::from_slice(&decision(id, Answer::Allow).unwrap()).unwrap();
        assert_eq!(answer, json!({ "id": 7, "result": { "decision": "accept" } }));
        assert_eq!(decision(id, Answer::Terminal), None);
        let signals =
            notice(&mut conversation, "serverRequest/resolved", json!({ "threadId": "main", "requestId": 7 }));
        assert_eq!(signals, [Signal::Answered(json!(7))]);
    }

    #[test]
    fn allow_is_only_offered_when_it_is_clear_what_it_allows() {
        let mut conversation = started();
        let mut ask = |method: &str, extra: Value| {
            let mut params = json!({ "threadId": "main", "itemId": "i" });
            params.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
            let signals = read(&mut conversation, json!({ "id": 1, "method": method, "params": params }));
            let Some(Signal::Ask(_, ask)) = signals.into_iter().next() else { panic!() };
            (ask.answerable, ask.detail)
        };
        assert!(!ask("item/commandExecution/requestApproval", json!({ "reason": "trust me" })).0);
        assert!(!ask("item/fileChange/requestApproval", json!({})).0);
        assert!(!ask("item/permissions/requestApproval", json!({})).0);
        let network = json!({ "networkApprovalContext": { "host": "example.com" } });
        assert_eq!(ask("item/commandExecution/requestApproval", network), (true, "example.com".into()));

        let item =
            json!({ "type": "fileChange", "id": "i", "changes": [{ "path": "/a/one.ts" }, { "path": "/a/two.ts" }] });
        notice(&mut conversation, "item/started", json!({ "threadId": "main", "item": item }));
        let mut ask = |extra: Value| {
            let mut params = json!({ "threadId": "main", "itemId": "i" });
            params.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
            let message = json!({ "id": 1, "method": "item/fileChange/requestApproval", "params": params });
            let Some(Signal::Ask(_, ask)) = read(&mut conversation, message).into_iter().next() else { panic!() };
            (ask.answerable, ask.detail)
        };
        assert_eq!(ask(json!({})), (true, "/a/one.ts\n/a/two.ts".into()));
        assert!(!ask(json!({ "grantRoot": "/" })).0);
    }

    #[test]
    fn a_turn_tells_the_request_the_step_and_the_end() {
        let mut conversation = started();
        let mut event = |method: &str, params: Value| {
            let mut params = params;
            params["threadId"] = "main".into();
            match notice(&mut conversation, method, params).pop() {
                Some(Signal::Event(event)) => Some(event),
                None => None,
                other => panic!("{other:?}"),
            }
        };
        assert_eq!(event("turn/started", json!({})), Some(Event::Prompt(None)));
        let message = json!({ "item": { "type": "userMessage", "content": [{ "type": "text", "text": "Fix it" }] } });
        assert_eq!(event("item/started", message), Some(Event::Prompt(Some("Fix it".into()))));
        let command = json!({ "item": { "type": "commandExecution", "id": "i", "command": "/bin/zsh -lc 'npm test'",
            "commandActions": [{ "command": "npm test" }] } });
        assert_eq!(event("item/started", command), Some(Event::Step { helper: None, text: "npm test".into() }));
        let reply = json!({ "item": { "type": "agentMessage", "text": "\nAll good.\nMore" } });
        assert_eq!(event("item/completed", reply), None);
        let end = json!({ "turn": { "status": "completed" } });
        assert_eq!(event("turn/completed", end), Some(Event::Finished { text: Some("All good.".into()), more: false }));
        let end = json!({ "turn": { "status": "interrupted" } });
        assert_eq!(event("turn/completed", end), Some(Event::Interrupted));
        let end = json!({ "turn": { "status": "failed", "error": { "message": "Usage limit" } } });
        assert_eq!(event("turn/completed", end), Some(Event::Failed("Usage limit".into())));
    }

    #[test]
    fn other_terminals_and_the_hidden_title_chat_are_ignored() {
        let mut conversation = started();
        assert!(open(&mut conversation, "thread/start", json!({ "id": "title", "ephemeral": true })).is_empty());
        for thread in [json!({ "id": "other" }), json!({ "id": "h", "parentThreadId": "other" })] {
            assert!(notice(&mut conversation, "thread/started", json!({ "thread": thread })).is_empty());
        }
        for chat in ["title", "other", "h"] {
            let end = json!({ "threadId": chat, "turn": { "status": "completed" } });
            assert!(notice(&mut conversation, "turn/completed", end).is_empty());
            let params = json!({ "threadId": chat, "command": "ls" });
            let ask = json!({ "id": 1, "method": "item/commandExecution/requestApproval", "params": params });
            assert!(read(&mut conversation, ask).is_empty());
        }
    }

    #[test]
    fn switching_chats_in_the_terminal_is_followed() {
        let mut conversation = started();
        open(&mut conversation, "thread/start", json!({ "id": "second" }));
        assert!(notice(&mut conversation, "turn/started", json!({ "threadId": "main" })).is_empty());
        let signals = open(&mut conversation, "thread/resume", json!({ "id": "main", "name": "Old chat" }));
        let name = Some("Old chat".into());
        assert_eq!(signals, [Signal::Chat("main".into()), Signal::Event(Event::NewChat { name })]);
    }

    #[test]
    fn helpers_have_chats_of_their_own() {
        let mut conversation = started();
        let helper = json!({ "thread": { "id": "h", "parentThreadId": "main", "agentNickname": "Ada" } });
        let expected = Event::HelperStarted { id: "h".into(), name: "Ada".into() };
        assert_eq!(notice(&mut conversation, "thread/started", helper), [Signal::Event(expected)]);
        let end = json!({ "threadId": "main", "turn": { "status": "completed" } });
        let expected = Event::Finished { text: None, more: true };
        assert_eq!(notice(&mut conversation, "turn/completed", end), [Signal::Event(expected)]);
        let end = json!({ "threadId": "h", "turn": { "status": "completed" } });
        assert_eq!(notice(&mut conversation, "turn/completed", end), [Signal::Event(Event::HelperEnded("h".into()))]);
    }
}
