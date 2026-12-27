//! The item in the Mac's menu bar: who works, who needs you, and short answers without the window.

use std::sync::Mutex;

use agent_engine::protocol::{Activity, Agent, Answer, Command, SessionInfo, Status};
use tauri::image::Image;
use tauri::menu::{IsMenuItem, Menu, MenuItem, PredefinedMenuItem, Submenu};
use tauri::tray::{TrayIcon, TrayIconBuilder};
use tauri::{AppHandle, Manager, Wry};

use crate::engine::Engine;
use crate::notify;

const ID: &str = "sessions";

/// One session in the menu. The menu is only built again when one of these changes.
#[derive(Clone, Debug, PartialEq)]
struct Line {
    session: String,
    title: String,
    need: Option<Need>,
}

#[derive(Clone, Debug, PartialEq)]
struct Need {
    request: u64,
    /// What it asks, line by line. Nothing while text is hidden.
    text: Vec<String>,
    /// Allow and Deny are only offered next to the whole request.
    can_answer: bool,
}

pub fn start(app: &AppHandle) -> tauri::Result<()> {
    let tray = TrayIconBuilder::with_id(ID).tooltip("Agent Space").menu(&menu(app, &[])?).build(app)?;
    show_waiting(&tray, 0)?;
    app.on_menu_event(|app, event| clicked(app, event.id().as_ref()));

    let shown = Mutex::new(Vec::new());
    let window = app.clone();
    app.state::<Engine>().on_change(move |sessions, hides_text| {
        let lines = lines(sessions, hides_text);
        let mut shown = shown.lock().unwrap();
        if *shown != lines {
            shown.clone_from(&lines);
            let app = window.clone();
            let _ = window.run_on_main_thread(move || {
                let _ = show(&app, &lines);
            });
        }
    });
    Ok(())
}

fn show(app: &AppHandle, lines: &[Line]) -> tauri::Result<()> {
    let Some(tray) = app.tray_by_id(ID) else { return Ok(()) };
    tray.set_menu(Some(menu(app, lines)?))?;
    show_waiting(&tray, lines.iter().filter(|line| line.need.is_some()).count())
}

fn show_waiting(tray: &TrayIcon, waiting: usize) -> tauri::Result<()> {
    // macOS colours the calm one to fit the menu bar. Red stays red.
    if waiting > 0 {
        tray.set_icon(Some(person(true)))?;
    } else {
        tray.set_icon_templated(Some(person(false)))?;
    }
    tray.set_title((waiting > 0).then(|| waiting.to_string()))
}

fn lines(sessions: &[SessionInfo], hides_text: bool) -> Vec<Line> {
    let mut lines: Vec<_> = sessions.iter().enumerate().map(|(index, info)| line(index, info, hides_text)).collect();
    // Whoever needs you comes first. The others keep the order of the bar in the window.
    lines.sort_by_key(|line| line.need.is_none());
    lines
}

fn line(index: usize, SessionInfo { session, cwd, agent, status, .. }: &SessionInfo, hides_text: bool) -> Line {
    let folder = || cwd.rsplit('/').find(|part| !part.is_empty()).unwrap_or(cwd).to_owned();
    let name = match (hides_text, agent) {
        (false, _) => shorten(&status.name.clone().unwrap_or_else(folder)),
        (true, Some(Agent::Claude)) => format!("Claude {}", index + 1),
        (true, Some(Agent::Codex)) => format!("Codex {}", index + 1),
        (true, None) => format!("Session {}", index + 1),
    };
    let need = status.requests.first().map(|request| {
        let is_short = request.detail.chars().count() <= 160 && request.detail.lines().count() <= 4;
        let mut text = Vec::new();
        if !hides_text {
            text.push(request.summary.clone());
            if is_short {
                text.extend(request.detail.lines().map(|line| format!("    {line}")));
            }
        }
        Need { request: request.id, text, can_answer: request.answerable && is_short && !hides_text }
    });
    Line { session: session.clone(), title: format!("{name}: {}", describe(status)), need }
}

/// The same words as in the window.
fn describe(status: &Status) -> &'static str {
    match status.activity {
        _ if !status.requests.is_empty() => "needs you",
        Activity::Starting => "starting",
        Activity::Idle => "free",
        Activity::Working => "working",
        Activity::Finished => "ready to review",
        Activity::Failed => "failed",
    }
}

fn shorten(name: &str) -> String {
    if name.chars().count() <= 40 { name.into() } else { name.chars().take(39).chain(['…']).collect() }
}

fn menu(app: &AppHandle, lines: &[Line]) -> tauri::Result<Menu<Wry>> {
    // A menu takes "&" as a mark for a shortcut, which would change the command you are asked about.
    let item =
        |id: &str, text: &str, enabled| MenuItem::with_id(app, id, text.replace('&', "&&"), enabled, None::<&str>);
    let menu = Menu::new(app)?;
    for Line { session, title, need } in lines {
        let Some(Need { request, text, can_answer }) = need else {
            menu.append(&item(&format!("open/{session}"), title, true)?)?;
            continue;
        };
        let inside = Submenu::new(app, title.replace('&', "&&"), true)?;
        for line in text {
            inside.append(&item("", line, false)?)?;
        }
        if !text.is_empty() {
            inside.append(&PredefinedMenuItem::separator(app)?)?;
        }
        if *can_answer {
            inside.append(&item(&format!("allow/{session}/{request}"), "Allow", true)?)?;
            inside.append(&item(&format!("deny/{session}/{request}"), "Deny", true)?)?;
        }
        inside.append(&item(&format!("open/{session}"), "Open", true)?)?;
        menu.append(&inside)?;
    }
    if lines.is_empty() {
        menu.append(&item("", "Nobody is here", false)?)?;
    }
    let rest: [&dyn IsMenuItem<Wry>; 3] =
        [&PredefinedMenuItem::separator(app)?, &item("office", "Show Office", true)?, &item("quit", "Quit", true)?];
    menu.append_items(&rest)?;
    Ok(menu)
}

fn clicked(app: &AppHandle, id: &str) {
    let mut parts = id.split('/');
    match (parts.next(), parts.next(), parts.next().and_then(|request| request.parse().ok())) {
        (Some("open"), Some(session), _) => notify::open(app, session),
        (Some("allow"), Some(session), Some(request)) => answer(app, session, request, Answer::Allow),
        (Some("deny"), Some(session), Some(request)) => answer(app, session, request, Answer::Deny),
        (Some("office"), ..) => notify::show_window(app),
        (Some("quit"), ..) => app.exit(0),
        _ => {}
    }
}

/// The request's own ID goes along, so an answer can't reach a newer one.
fn answer(app: &AppHandle, session: &str, request: u64, answer: Answer) {
    let (app, session) = (app.clone(), session.to_owned());
    std::thread::spawn(move || {
        let command = Command::Answer { session: session.clone(), request, answer };
        if app.state::<Engine>().ask(command).is_err() {
            // It was answered elsewhere, or something is wrong. The session shows which.
            notify::open(&app, &session);
        }
    });
}

const CALM: [&str; 12] = [
    "....####....",
    "....####....",
    "....####....",
    ".....##.....",
    "..########..",
    "..########..",
    "..#.####.#..",
    "..#.####.#..",
    "....####....",
    "....#..#....",
    "....#..#....",
    "....#..#....",
];
const WAVING: [&str; 12] = [
    ".#..####....",
    ".#..####....",
    ".#..####....",
    ".##..##.....",
    "..########..",
    "...#######..",
    "....####.#..",
    "....####.#..",
    "....####....",
    "....#..#....",
    "....#..#....",
    "....#..#....",
];
/// Screen pixels for each pixel of the drawing.
const ZOOM: usize = 3;

fn person(waves: bool) -> Image<'static> {
    let (rows, color) = if waves { (WAVING, [226, 72, 50, 255]) } else { (CALM, [0, 0, 0, 255]) };
    let size = rows.len() * ZOOM;
    let pixels = (0..size * size).flat_map(|at| {
        let is_drawn = rows[at / size / ZOOM].as_bytes()[at % size / ZOOM] == b'#';
        if is_drawn { color } else { [0; 4] }
    });
    Image::new_owned(pixels.collect(), size as u32, size as u32)
}

#[cfg(test)]
mod tests {
    use agent_engine::protocol::{Request, RequestKind};

    use super::*;

    fn session(id: &str, status: Status) -> SessionInfo {
        SessionInfo {
            session: id.into(),
            cwd: "/Users/x/storefront".into(),
            agent: Some(Agent::Claude),
            pid: None,
            chat: None,
            started: 0,
            cols: 80,
            rows: 24,
            status,
        }
    }

    fn waiting(detail: &str) -> Status {
        let request = Request {
            id: 7,
            kind: RequestKind::Permission,
            summary: "Run a command".into(),
            detail: detail.into(),
            helper: None,
            answerable: true,
            only_here: true,
        };
        Status { name: Some("Checkout".into()), requests: vec![request], ..Status::default() }
    }

    #[test]
    fn whoever_needs_you_comes_first_with_the_whole_request() {
        let working = Status { activity: Activity::Working, ..Status::default() };
        let lines = lines(&[session("a", working), session("b", waiting("npm test && git status"))], false);
        assert_eq!(lines[0].title, "Checkout: needs you");
        let need = lines[0].need.clone().unwrap();
        assert_eq!((need.request, need.can_answer), (7, true));
        assert_eq!(need.text, ["Run a command", "    npm test && git status"]);
        assert_eq!((lines[1].title.as_str(), &lines[1].need), ("storefront: working", &None));
    }

    #[test]
    fn what_can_not_be_read_can_not_be_allowed() {
        for detail in ["x".repeat(161), "a\nb\nc\nd\ne".into()] {
            let need = lines(&[session("a", waiting(&detail))], false)[0].need.clone().unwrap();
            assert!(!need.can_answer);
            assert_eq!(need.text, ["Run a command"]);
        }
        let hidden = lines(&[session("a", waiting("npm test"))], true);
        assert_eq!(hidden[0].title, "Claude 1: needs you");
        assert_eq!(hidden[0].need, Some(Need { request: 7, text: vec![], can_answer: false }));
    }
}
