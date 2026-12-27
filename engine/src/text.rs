//! Text from agents, made safe and short enough to show.

use std::fmt::Write;
use std::hash::{DefaultHasher, Hash, Hasher};

use serde_json::Value;

/// One line and the choices, for one or more questions with options.
pub fn questions(questions: &Value) -> (String, String) {
    let questions = questions.as_array().map(Vec::as_slice).unwrap_or_default();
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

/// Recognises the same tool call when it is done.
pub fn call(tool: &str, input: &Value) -> u64 {
    let mut hasher = DefaultHasher::new();
    (tool, input.to_string()).hash(&mut hasher);
    hasher.finish()
}

pub fn first_line(text: &str) -> Option<String> {
    text.lines().map(str::trim).find(|line| !line.is_empty()).map(visible)
}

/// Shows characters that could hide or reorder part of a command the user is about to allow.
pub fn visible(text: &str) -> String {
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

    #[test]
    fn hidden_characters_are_made_visible() {
        assert_eq!(visible("ls \u{202e}fr- mr\r"), "ls \\u{202e}fr- mr\\u{d}");
    }
}
