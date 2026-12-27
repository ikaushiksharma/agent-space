//! Follows one agent: what it is doing, and whether its hand should be up.
//!
//! This knows nothing about any particular agent. Adapters such as `claude` turn their agent's
//! signals into `Event`s.

use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result, ensure};

use crate::protocol::{Activity, Answer, Request, RequestKind, Status};

/// Sends the answer to the agent that is waiting for it.
pub type Reply = Box<dyn FnOnce(Answer) + Send>;

#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    /// Work began. The text is missing when it was not the user who asked.
    Prompt(Option<String>),
    Step {
        helper: Option<String>,
        text: String,
    },
    Ask(Ask),
    ToolDone {
        helper: Option<String>,
        call: u64,
    },
    /// The terminal is asking something that came without a request of its own.
    AskedInTerminal(String),
    /// `more` means helpers are still working, so the agent will continue by itself.
    Finished {
        text: Option<String>,
        more: bool,
    },
    Failed(String),
    Interrupted,
    HelperStarted {
        id: String,
        name: String,
    },
    HelperEnded(String),
    Named(String),
    /// The terminal shows another chat now, or its first.
    NewChat {
        name: Option<String>,
    },
    /// The terminal shows the agent at work, or waiting for the user.
    Title {
        working: bool,
        name: Option<String>,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub struct Ask {
    pub helper: Option<String>,
    /// Identifies the tool call, to recognise it when it is done.
    pub call: u64,
    pub kind: RequestKind,
    pub summary: String,
    pub detail: String,
    pub answerable: bool,
    /// The terminal shows nothing about this while we hold it.
    pub hidden: bool,
}

#[derive(Default)]
pub struct Tracker {
    status: Status,
    open: Vec<Open>,
    helpers: Vec<(String, String)>,
    title_waits: bool,
}

struct Open {
    request: Request,
    helper: Option<String>,
    call: Option<u64>,
    /// Missing once the request was handed to the terminal.
    reply: Option<Reply>,
    /// The terminal has been waiting since this was asked, so new work means it was answered.
    shown: bool,
}

impl Tracker {
    pub fn status(&self) -> &Status {
        &self.status
    }

    /// Follows an event. True if the status changed.
    pub fn apply(&mut self, event: Event) -> bool {
        self.change(|tracker| tracker.follow(event))
    }

    /// Raises the hand. `reply` is kept until the request is answered here or in the terminal.
    pub fn ask(&mut self, id: u64, ask: Ask, reply: Reply) {
        // If it can't be answered here either, the agent would be stuck, so the terminal has to ask.
        let hidden = ask.hidden;
        let hold = ask.answerable || !hidden;
        let mut reply = Some(reply);
        if !hold && let Some(reply) = reply.take() {
            reply(Answer::Terminal);
        }
        self.change(|tracker| {
            let request = Request {
                id,
                kind: ask.kind,
                summary: ask.summary,
                detail: ask.detail,
                helper: ask.helper.as_deref().map(|id| tracker.helper_name(id)),
                answerable: ask.answerable,
                only_here: hidden && hold,
            };
            let shown = tracker.title_waits && !hidden;
            tracker.open.push(Open { request, helper: ask.helper, call: Some(ask.call), reply, shown });
        });
    }

    pub fn answer(&mut self, id: u64, answer: Answer) -> Result<()> {
        let at = self.open.iter().position(|open| open.request.id == id).context("this was already answered")?;
        let open = &mut self.open[at];
        ensure!(open.reply.is_some(), "this is waiting in the terminal");
        ensure!(open.request.answerable || answer == Answer::Terminal, "this has to be answered in the terminal");
        let reply = open.reply.take();
        self.change(|tracker| match answer {
            Answer::Terminal => {
                let request = &mut tracker.open[at].request;
                (request.answerable, request.only_here) = (false, false);
            }
            Answer::Allow | Answer::Deny => {
                tracker.open.remove(at);
                tracker.status.activity = Activity::Working;
            }
        });
        if let Some(reply) = reply {
            reply(answer);
        }
        Ok(())
    }

    /// The agent stopped waiting for our reply, so the user said no in the terminal.
    pub fn withdrawn(&mut self, id: u64) -> bool {
        self.change(|tracker| tracker.close(|open| open.request.id == id && open.reply.is_some()))
    }

    fn follow(&mut self, event: Event) {
        match event {
            Event::Prompt(text) => {
                self.close(|open| open.helper.is_none());
                self.set(Activity::Working, None);
                if text.is_some() {
                    self.status.prompt = text;
                }
            }
            Event::Step { helper, text } => {
                self.close(|open| open.call.is_none());
                let text = match helper {
                    Some(id) => format!("{}: {text}", self.helper_name(&id)),
                    None => text,
                };
                self.set(Activity::Working, Some(text));
            }
            Event::Ask(_) => {}
            Event::ToolDone { helper, call } => {
                let done = self.open.iter().position(|open| open.call == Some(call) && open.helper == helper);
                if let Some(at) = done {
                    let id = self.open[at].request.id;
                    self.close(|open| open.request.id == id);
                }
                self.close(|open| open.call.is_none());
            }
            Event::AskedInTerminal(detail) => {
                if self.open.is_empty() {
                    let request = Request {
                        id: 0,
                        kind: RequestKind::Question,
                        summary: "Needs an answer in the terminal".into(),
                        detail,
                        helper: None,
                        answerable: false,
                        only_here: false,
                    };
                    self.open.push(Open { request, helper: None, call: None, reply: None, shown: self.title_waits });
                }
            }
            Event::Finished { text, more } => {
                self.close(|open| open.helper.is_none());
                if more {
                    self.set(Activity::Working, Some("Waiting for helpers".into()));
                } else {
                    self.set(Activity::Finished, text);
                }
            }
            Event::Failed(reason) => {
                self.close(|open| open.helper.is_none());
                self.set(Activity::Failed, Some(reason));
            }
            Event::Interrupted => {
                self.close(|open| open.helper.is_none());
                self.set(Activity::Idle, None);
            }
            Event::HelperStarted { id, name } => self.helpers.push((id, name)),
            Event::HelperEnded(ended) => {
                self.close(|open| open.helper.as_ref() == Some(&ended));
                self.helpers.retain(|(id, _)| *id != ended);
            }
            Event::Named(name) => self.status.name = Some(name),
            Event::NewChat { name } => {
                self.close(|_| true);
                self.helpers.clear();
                self.status = Status { activity: Activity::Idle, name, since: self.status.since, ..Status::default() };
            }
            Event::Title { working, name } => {
                if name.is_some() {
                    self.status.name = name;
                }
                self.title_waits = !working;
                if working {
                    self.close(|open| open.shown);
                } else {
                    for open in self.open.iter_mut().filter(|open| !open.request.only_here) {
                        open.shown = true;
                    }
                    if self.status.activity == Activity::Starting {
                        self.status.activity = Activity::Idle;
                    }
                }
            }
        }
    }

    fn set(&mut self, activity: Activity, detail: Option<String>) {
        self.status.activity = activity;
        self.status.detail = detail;
    }

    /// Forgets requests that need no answer from us any more, and lets the agent go on.
    fn close(&mut self, done: impl Fn(&Open) -> bool) {
        for open in self.open.extract_if(.., |open| done(open)) {
            if let Some(reply) = open.reply {
                reply(Answer::Terminal);
            }
        }
    }

    fn helper_name(&self, id: &str) -> String {
        self.helpers.iter().find(|(known, _)| known == id).map_or("Helper", |(_, name)| name).to_owned()
    }

    fn change(&mut self, change: impl FnOnce(&mut Self)) -> bool {
        let before = self.status.clone();
        change(self);
        self.status.requests = self.open.iter().map(|open| open.request.clone()).collect();
        self.status.helpers = self.helpers.iter().map(|(_, name)| name.clone()).collect();
        let hand = |status: &Status| !status.requests.is_empty();
        if self.status.activity != before.activity || hand(&self.status) != hand(&before) || before.since == 0 {
            let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
            self.status.since = now.as_millis() as u64;
        }
        self.status != before
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use super::*;

    type Answers = Arc<Mutex<Vec<(u64, Answer)>>>;

    fn working() -> (Tracker, Answers) {
        let mut tracker = Tracker::default();
        tracker.apply(Event::Prompt(Some("Fix the test".into())));
        tracker.apply(title(true));
        (tracker, Answers::default())
    }

    fn title(working: bool) -> Event {
        Event::Title { working, name: None }
    }

    fn ask(tracker: &mut Tracker, answers: &Answers, id: u64, helper: Option<&str>, answerable: bool) {
        let ask = Ask {
            helper: helper.map(Into::into),
            call: id,
            kind: RequestKind::Permission,
            summary: "Run a command".into(),
            detail: "npm test".into(),
            answerable,
            hidden: helper.is_some(),
        };
        let answers = answers.clone();
        tracker.ask(id, ask, Box::new(move |answer| answers.lock().unwrap().push((id, answer))));
    }

    fn hand_up(tracker: &Tracker) -> bool {
        !tracker.status().requests.is_empty()
    }

    #[test]
    fn answering_here_replies_to_that_request_only() {
        let (mut tracker, answers) = working();
        ask(&mut tracker, &answers, 1, None, true);
        ask(&mut tracker, &answers, 2, None, true);
        tracker.answer(1, Answer::Allow).unwrap();
        assert!(tracker.answer(1, Answer::Allow).is_err(), "an old button must not approve the next request");
        assert_eq!(*answers.lock().unwrap(), [(1, Answer::Allow)]);
        assert_eq!(tracker.status().requests[0].id, 2);
        tracker.answer(2, Answer::Deny).unwrap();
        assert!(!hand_up(&tracker));
    }

    #[test]
    fn yes_in_the_terminal_lowers_the_hand_before_the_command_ends() {
        let (mut tracker, answers) = working();
        ask(&mut tracker, &answers, 1, None, true);
        tracker.apply(title(true));
        assert!(hand_up(&tracker), "a last spinner from before the question is not an answer");
        tracker.apply(title(false));
        assert!(hand_up(&tracker));
        tracker.apply(title(true));
        assert!(!hand_up(&tracker));
        assert_eq!(*answers.lock().unwrap(), [(1, Answer::Terminal)], "it must never approve by itself");
    }

    #[test]
    fn no_in_the_terminal_lowers_the_hand() {
        let (mut tracker, answers) = working();
        ask(&mut tracker, &answers, 1, None, true);
        assert!(tracker.withdrawn(1));
        tracker.apply(Event::Interrupted);
        assert!(!hand_up(&tracker));
        assert_eq!(tracker.status().activity, Activity::Idle);
    }

    #[test]
    fn a_finished_tool_lowers_only_its_own_hand() {
        let (mut tracker, answers) = working();
        ask(&mut tracker, &answers, 1, None, true);
        ask(&mut tracker, &answers, 2, None, true);
        tracker.apply(Event::ToolDone { helper: None, call: 1 });
        assert_eq!(tracker.status().requests.iter().map(|request| request.id).collect::<Vec<_>>(), [2]);
    }

    #[test]
    fn a_helper_keeps_its_hand_up_while_the_main_agent_goes_on() {
        let (mut tracker, answers) = working();
        tracker.apply(Event::HelperStarted { id: "h".into(), name: "Explore".into() });
        ask(&mut tracker, &answers, 1, Some("h"), true);
        assert!(tracker.status().requests[0].only_here);
        assert_eq!(tracker.status().requests[0].helper.as_deref(), Some("Explore"));
        for event in [title(false), title(true), Event::Finished { text: None, more: true }, Event::Prompt(None)] {
            tracker.apply(event);
            assert!(hand_up(&tracker));
        }

        tracker.answer(1, Answer::Terminal).unwrap();
        assert!(hand_up(&tracker) && !tracker.status().requests[0].answerable);
        assert!(!tracker.withdrawn(1), "the reply ended the wait, not the user");
        assert!(tracker.answer(1, Answer::Allow).is_err());
        tracker.apply(title(false));
        tracker.apply(title(true));
        assert!(!hand_up(&tracker));
    }

    #[test]
    fn a_helper_is_never_stuck_on_something_only_the_terminal_can_answer() {
        let (mut tracker, answers) = working();
        ask(&mut tracker, &answers, 1, Some("h"), false);
        assert_eq!(*answers.lock().unwrap(), [(1, Answer::Terminal)]);
        assert!(hand_up(&tracker) && !tracker.status().requests[0].only_here);
        tracker.apply(Event::HelperEnded("h".into()));
        assert!(!hand_up(&tracker));
    }

    #[test]
    fn terminal_only_questions_raise_the_hand_until_work_goes_on() {
        let (mut tracker, _) = working();
        tracker.apply(title(false));
        tracker.apply(Event::AskedInTerminal("Allow network access?".into()));
        assert!(hand_up(&tracker));
        tracker.apply(title(true));
        assert!(!hand_up(&tracker));
    }

    #[test]
    fn the_latest_request_and_state_are_kept() {
        let (mut tracker, _) = working();
        tracker.apply(Event::Step { helper: None, text: "Editing a.ts".into() });
        assert_eq!(tracker.status().detail.as_deref(), Some("Editing a.ts"));
        tracker.apply(Event::Finished { text: Some("Done.".into()), more: false });
        assert_eq!(tracker.status().activity, Activity::Finished);
        assert!(!tracker.apply(title(false)), "a title that changes nothing is not news");
        tracker.apply(Event::Prompt(None));
        assert_eq!(tracker.status().prompt.as_deref(), Some("Fix the test"));
    }
}
