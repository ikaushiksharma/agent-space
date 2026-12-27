//! Claude Code adapter: which events we ask it for, and what they mean.
//!
//! `probes/claude_signals.py` shows these events from a real session.

use std::fmt::Write;
use std::hash::{DefaultHasher, Hash, Hasher};

use serde::Deserialize;
use serde_json::{Value, json};

use crate::protocol::{Answer, RequestKind};
use crate::status::{Ask, Event};

/// Carries the session's secret, so it never appears in the list of running programs.
pub const TOKEN: &str = "AGENT_SPACE_TOKEN";

const QUICK_EVENTS: [&str; 11] = [
    "UserPromptSubmit",
    "PreToolUse",
    "PostToolUse",
    "PostToolUseFailure",
    "Notification",
    "SubagentStart",
    "SubagentStop",
    "Stop",
    "StopFailure",
    "Interrupt",
    "SessionEnd",
];
const QUICK_TIMEOUT: u32 = 5;
/// A request waits for the user, who may be away for a long time.
const ASK_TIMEOUT: u32 = 24 * 60 * 60;

/// Extra arguments that make this one session report to us. The user's own settings stay as they are.
pub fn arguments(port: u16) -> Vec<String> {
    let hook = |timeout| {
        json!([{ "hooks": [{
            "type": "http",
            "url": format!("http://127.0.0.1:{port}/"),
            "headers": { "Authorization": format!("Bearer ${TOKEN}") },
            "allowedEnvVars": [TOKEN],
            "timeout": timeout,
        }] }])
    };
    let mut hooks: serde_json::Map<String, Value> =
        QUICK_EVENTS.iter().map(|event| (event.to_string(), hook(QUICK_TIMEOUT))).collect();
    hooks.insert("PermissionRequest".into(), hook(ASK_TIMEOUT));
    vec!["--settings".into(), json!({ "hooks": hooks }).to_string()]
}

/// The body that answers a held request. An empty one lets the terminal ask.
pub fn decision(answer: Answer) -> String {
    let decision = match answer {
        Answer::Allow => json!({ "behavior": "allow" }),
        Answer::Deny => json!({ "behavior": "deny", "message": "The user said no to this." }),
        Answer::Terminal => return String::new(),
    };
    json!({ "hookSpecificOutput": { "hookEventName": "PermissionRequest", "decision": decision } }).to_string()
}

/// Claude starts its title with ✳ when it waits for the user, and with a spinner when it works.
pub fn title(title: &str) -> Option<Event> {
    let (mark, name) = title.split_once(' ')?;
    let mut mark = mark.chars();
    let (Some(symbol), None) = (mark.next(), mark.next()) else { return None };
    if symbol.is_alphanumeric() || symbol.is_ascii() {
        return None;
    }
    let name = (name != "Claude Code").then(|| visible(name));
    Some(Event::Title { working: symbol != '✳', name })
}

#[derive(Deserialize)]
struct Hook {
    hook_event_name: String,
    #[serde(default)]
    agent_id: Option<String>,
    #[serde(default)]
    agent_type: Option<String>,
    #[serde(default)]
    prompt: String,
    #[serde(default)]
    tool_name: String,
    #[serde(default)]
    tool_input: Value,
    #[serde(default)]
    last_assistant_message: Option<String>,
    #[serde(default)]
    background_tasks: Vec<BackgroundTask>,
    #[serde(default)]
    error: Option<Value>,
    #[serde(default)]
    message: String,
    #[serde(default)]
    notification_type: String,
}

#[derive(Deserialize)]
struct BackgroundTask {
    #[serde(default, rename = "type")]
    kind: String,
}

pub fn event(body: &[u8]) -> Option<Event> {
    let hook: Hook = serde_json::from_slice(body).ok()?;
    let helper = hook.agent_id;
    Some(match hook.hook_event_name.as_str() {
        // Claude also sends itself prompts, such as "a helper finished".
        "UserPromptSubmit" => Event::Prompt((!hook.prompt.starts_with('<')).then(|| visible(&hook.prompt))),
        "PreToolUse" => Event::Step { helper, text: step(&hook.tool_name, &hook.tool_input) },
        "PostToolUse" | "PostToolUseFailure" => {
            Event::ToolDone { helper, call: call(&hook.tool_name, &hook.tool_input) }
        }
        "PermissionRequest" => Event::Ask(ask(helper, &hook.tool_name, &hook.tool_input)),
        "Notification" => match hook.notification_type.as_str() {
            "permission_prompt" | "elicitation_dialog" | "elicitation_url_dialog" => {
                Event::AskedInTerminal(visible(&hook.message))
            }
            _ => return None,
        },
        "Stop" => Event::Finished {
            text: hook.last_assistant_message.as_deref().and_then(first_line),
            more: hook.background_tasks.iter().any(|task| matches!(task.kind.as_str(), "subagent" | "workflow")),
        },
        "StopFailure" => {
            let error = hook.error.as_ref().and_then(Value::as_str).unwrap_or("unknown error");
            let reason = hook.last_assistant_message.as_deref().and_then(first_line);
            Event::Failed(reason.unwrap_or_else(|| visible(error)))
        }
        "Interrupt" => Event::Interrupted,
        // Claude's own background helpers have no type. They are not the user's concern.
        "SubagentStart" => {
            let name = hook.agent_type.filter(|name| !name.is_empty())?;
            Event::HelperStarted { id: helper?, name: visible(&name) }
        }
        "SubagentStop" => Event::HelperEnded(helper?),
        _ => return None,
    })
}

fn ask(helper: Option<String>, tool: &str, input: &Value) -> Ask {
    let (kind, answerable) = match tool {
        "AskUserQuestion" => (RequestKind::Question, false),
        "ExitPlanMode" => (RequestKind::Permission, false),
        _ => (RequestKind::Permission, true),
    };
    let field = |name: &str| input[name].as_str().map(visible);
    let (summary, detail) = match tool {
        "AskUserQuestion" => question(input),
        "ExitPlanMode" => ("Approve the plan".into(), field("plan").unwrap_or_default()),
        _ => {
            let known = match tool {
                "Bash" => field("command").map(|command| ("Run a command", command)),
                "Write" => field("file_path").map(|path| ("Write a file", path)),
                "Edit" => field("file_path").map(|path| ("Edit a file", path)),
                "NotebookEdit" => field("notebook_path").map(|path| ("Edit a notebook", path)),
                "Read" => field("file_path").map(|path| ("Read a file", path)),
                "WebFetch" => field("url").map(|url| ("Open a web page", url)),
                "WebSearch" => field("query").map(|query| ("Search the web", query)),
                _ => None,
            };
            let whole = || visible(&serde_json::to_string_pretty(input).unwrap_or_default());
            known.map_or_else(|| (format!("Use {}", visible(tool)), whole()), |(what, exact)| (what.into(), exact))
        }
    };
    Ask { helper, call: call(tool, input), kind, summary, detail, answerable }
}

fn question(input: &Value) -> (String, String) {
    let questions = input["questions"].as_array().map(Vec::as_slice).unwrap_or_default();
    let text = |question: &Value| question["question"].as_str().map(visible).unwrap_or_default();
    let mut detail = String::new();
    for question in questions {
        if questions.len() > 1 {
            let _ = writeln!(detail, "{}", text(question));
        }
        for option in question["options"].as_array().into_iter().flatten() {
            let _ = writeln!(detail, "• {}", visible(option["label"].as_str().unwrap_or_default()));
        }
    }
    let summary = match questions {
        [only] => text(only),
        _ => format!("{} questions", questions.len()),
    };
    (summary, detail.trim_end().into())
}

/// A few words for "what is it doing right now".
fn step(tool: &str, input: &Value) -> String {
    let field = |name: &str| input[name].as_str().and_then(first_line);
    let file = |name: &str| field(name).map(|path| path.rsplit('/').next().unwrap_or(&path).to_owned());
    let text = match tool {
        "Bash" => field("description").or_else(|| field("command")),
        "Edit" | "Write" => file("file_path").map(|name| format!("Editing {name}")),
        "Read" => file("file_path").map(|name| format!("Reading {name}")),
        "Grep" | "Glob" => field("pattern").map(|pattern| format!("Searching for {pattern}")),
        "WebFetch" => field("url").map(|url| format!("Opening {url}")),
        "WebSearch" => field("query").map(|query| format!("Searching the web for {query}")),
        "Agent" => field("description").map(|task| format!("Starting a helper: {task}")),
        "AskUserQuestion" => Some("Asking you a question".into()),
        _ => None,
    };
    text.unwrap_or_else(|| format!("Using {}", visible(tool)))
}

fn call(tool: &str, input: &Value) -> u64 {
    let mut hasher = DefaultHasher::new();
    (tool, input.to_string()).hash(&mut hasher);
    hasher.finish()
}

fn first_line(text: &str) -> Option<String> {
    text.lines().map(str::trim).find(|line| !line.is_empty()).map(visible)
}

/// Shows characters that could hide or reorder part of a command the user is about to allow.
fn visible(text: &str) -> String {
    let mut shown = String::with_capacity(text.len());
    for char in text.chars() {
        let hidden =
            matches!(char, '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{2069}' | '\u{feff}');
        if hidden || (char.is_control() && !matches!(char, '\n' | '\t')) {
            let _ = write!(shown, "{}", char.escape_unicode());
        } else {
            shown.push(char);
        }
    }
    shown
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(value: Value) -> Option<Event> {
        event(value.to_string().as_bytes())
    }

    #[test]
    fn a_command_is_shown_exactly_and_matched_when_done() {
        let input = json!({ "command": "rm -rf build\n&& ls", "description": "Clean" });
        let asked = read(json!({ "hook_event_name": "PermissionRequest", "tool_name": "Bash", "tool_input": input }));
        let Some(Event::Ask(ask)) = asked else { panic!("{asked:?}") };
        assert_eq!((ask.summary.as_str(), ask.detail.as_str()), ("Run a command", "rm -rf build\n&& ls"));
        assert!(ask.answerable);
        let done = read(json!({ "hook_event_name": "PostToolUse", "tool_name": "Bash", "tool_input": input }));
        assert_eq!(done, Some(Event::ToolDone { helper: None, call: ask.call }));
    }

    #[test]
    fn hidden_characters_are_made_visible() {
        assert_eq!(visible("ls \u{202e}fr- mr\r"), "ls \\u{202e}fr- mr\\u{d}");
    }

    #[test]
    fn unknown_tools_show_everything_they_were_given() {
        let ask = ask(None, "mcp__mail__send", &json!({ "to": "someone" }));
        assert!(ask.detail.contains("someone") && ask.answerable);
    }

    #[test]
    fn questions_are_answered_in_the_terminal() {
        let input =
            json!({ "questions": [{ "question": "Tea?", "options": [{ "label": "Yes" }, { "label": "No" }] }] });
        let ask = ask(None, "AskUserQuestion", &input);
        assert_eq!((ask.kind, ask.answerable), (RequestKind::Question, false));
        assert_eq!((ask.summary.as_str(), ask.detail.as_str()), ("Tea?", "• Yes\n• No"));
    }

    #[test]
    fn titles_tell_working_from_waiting() {
        let named = |working, name: Option<&str>| Some(Event::Title { working, name: name.map(Into::into) });
        assert_eq!(title("✳ Fix the test"), named(false, Some("Fix the test")));
        assert_eq!(title("◐ Fix the test"), named(true, Some("Fix the test")));
        assert_eq!(title("✳ Claude Code"), named(false, None));
        assert_eq!(title("Claude Code"), None);
        assert_eq!(title("~ zsh"), None);
    }

    #[test]
    fn helpers_and_background_work() {
        let stop = json!({ "hook_event_name": "Stop", "last_assistant_message": "\nStarted.\nMore",
            "background_tasks": [{ "type": "subagent" }] });
        assert_eq!(read(stop), Some(Event::Finished { text: Some("Started.".into()), more: true }));
        let own = json!({ "hook_event_name": "SubagentStart", "agent_id": "x", "agent_type": "" });
        assert_eq!(read(own), None);
        let note = json!({ "hook_event_name": "UserPromptSubmit", "prompt": "<task-notification>…" });
        assert_eq!(read(note), Some(Event::Prompt(None)));
    }
}
