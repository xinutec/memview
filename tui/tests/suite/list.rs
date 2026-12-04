//! The list of sessions: ranked as the phone ranks them, drawn, and walked
//! with the keys. What the runner says is read from JSON as it writes it.

use console::api::Overview;
use console_tui::model::Model;
use console_tui::msg::{Cmd, Msg, Step};
use console_tui::update::update;
use console_tui::view::draw;
use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use serde_json::{Value, json};

/// The moment every test is drawn at, in epoch milliseconds.
const NOW: u64 = 1_796_000_000_000;

/// A session as the runner writes one, `touched` that many seconds ago.
fn session(name: &str, seconds_ago: u64, more: Value) -> Value {
    let mut session = json!({
        "id": format!("{name}-0000-0000"),
        "taken": 1,
        "dir": format!("/Users/me/Code/{name}"),
        "started": 1_795_000_000,
        "touched": NOW - seconds_ago * 1000,
        "alive": true,
        "working": false,
        "interactions": 3,
        "cost_usd": 0.5,
        "name": name,
        "waiting": 0,
        "unread": 0,
    });
    for (key, value) in more.as_object().expect("an object") {
        session[key] = value.clone();
    }
    session
}

fn overview(sessions: Vec<Value>) -> Box<Overview> {
    Box::new(
        serde_json::from_value(json!({
            "dirs": [], "repos": [], "sessions": sessions, "gists": {},
            "tasks": {"sessions": {}, "elsewhere": []}, "drafts": {}, "unreached": [],
        }))
        .expect("reads as the runner's own type"),
    )
}

/// Five sessions, one of each standing, given in an order that is not the list's.
fn five() -> Box<Overview> {
    overview(vec![
        session("scanner", 200_000, json!({"alive": false})),
        session("travel", 4000, json!({})),
        session("health", 180, json!({"waiting": 1})),
        session(
            "memview",
            12,
            json!({
                "busy": "Bash", "working": true, "model": "claude-fable-5-2",
                "context": 340_000, "window": 1_000_000, "unread": 2,
                "asked": "Let's hide the empty five hours",
            }),
        ),
        session("recall", 600, json!({"background": 2})),
    ])
}

fn listed() -> Model {
    let mut model = Model::default();
    update(&mut model, Msg::Tick(NOW));
    update(&mut model, Msg::Listed(Ok(five())));
    model
}

fn key(model: &mut Model, code: KeyCode) -> Step {
    update(model, Msg::Key(KeyEvent::new(code, KeyModifiers::NONE)))
}

/// The screen as text, a line a row, trailing spaces dropped.
fn drawn(model: &Model, width: u16, height: u16) -> String {
    let mut terminal = Terminal::new(TestBackend::new(width, height)).expect("a terminal");
    terminal.draw(|frame| draw(frame, model)).expect("draws");
    let buffer = terminal.backend().buffer();
    (0..height)
        .map(|y| {
            let line: String = (0..width).map(|x| buffer[(x, y)].symbol()).collect();
            line.trim_end().to_string()
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn names(model: &Model) -> Vec<String> {
    model.rows.iter().map(|row| row.title()).collect()
}

#[test]
fn the_list_is_ranked_as_the_phone_ranks_it() {
    assert_eq!(
        names(&listed()),
        ["memview", "health", "recall", "travel", "scanner"]
    );
}

#[test]
fn the_list_and_the_session_under_the_cursor_are_drawn() {
    let expected = "\
┌ sessions ──────────────────┐┌ memview ─────────────────────────────┐
│● memview                12s││/Users/me/Code/memview                │
│? health                  3m││working: Bash                         │
│◐ recall                 10m││claude-fable-5-2 · context 340k of    │
│○ travel                  1h││1000k (34%)                           │
│· scanner                 2d││2 unread                              │
│                            ││                                      │
│                            ││Let's hide the empty five hours       │
└────────────────────────────┘└──────────────────────────────────────┘
 5 sessions · 1 working · 1 asking · Enter open · ? keys · q quit";
    assert_eq!(drawn(&listed(), 70, 10), expected);
}

#[test]
fn the_cursor_stays_on_its_session_when_the_list_is_ranked_again() {
    let mut model = listed();
    assert!(key(&mut model, KeyCode::Char('j')).redraw);
    assert!(key(&mut model, KeyCode::Down).redraw);
    assert_eq!(model.selected.as_deref(), Some("recall-0000-0000"));
    // `recall` starts working and goes to the top; the cursor goes with it.
    let mut again = five();
    for session in &mut again.sessions {
        if session.name.as_deref() == Some("recall") {
            session.busy = Some("Edit".to_string());
        }
    }
    update(&mut model, Msg::Listed(Ok(again)));
    assert_eq!(names(&model)[0], "memview");
    assert_eq!(model.cursor(), Some(1));
    assert_eq!(model.selected.as_deref(), Some("recall-0000-0000"));
}

#[test]
fn the_cursor_stops_at_either_end_and_asks_for_no_redraw_there() {
    let mut model = listed();
    assert_eq!(key(&mut model, KeyCode::Up), Step::default());
    assert!(key(&mut model, KeyCode::End).redraw);
    assert_eq!(model.cursor(), Some(4));
    assert_eq!(key(&mut model, KeyCode::Down), Step::default());
}

#[test]
fn a_tick_asks_the_runner_and_q_quits() {
    let mut model = Model::default();
    assert_eq!(
        update(&mut model, Msg::Tick(NOW)).cmds,
        [Cmd::List],
        "a tick asks"
    );
    assert_eq!(key(&mut model, KeyCode::Char('q')).cmds, [Cmd::Quit]);
    let ctrl_c = KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL);
    assert_eq!(update(&mut model, Msg::Key(ctrl_c)).cmds, [Cmd::Quit]);
}

#[test]
fn what_stands_in_the_way_is_said_on_the_last_line() {
    let mut model = Model::default();
    assert!(drawn(&model, 70, 4).ends_with(" asking the console…"));
    let step = update(
        &mut model,
        Msg::Listed(Err("connection refused".to_string())),
    );
    assert!(step.redraw);
    assert!(drawn(&model, 70, 4).ends_with(" connection refused"));
    // Said again, it changes nothing on screen.
    let step = update(
        &mut model,
        Msg::Listed(Err("connection refused".to_string())),
    );
    assert!(!step.redraw);
    // An answer clears it.
    update(&mut model, Msg::Listed(Ok(five())));
    assert!(drawn(&model, 70, 4).ends_with("q quit"));
}

#[test]
fn a_long_name_is_cut_and_a_long_list_scrolls_to_the_cursor() {
    let sessions = (0..9)
        .map(|n| {
            session(
                &format!("a-session-with-a-very-long-name-{n}"),
                n * 60,
                json!({}),
            )
        })
        .collect();
    let mut model = Model::default();
    update(&mut model, Msg::Tick(NOW));
    update(&mut model, Msg::Listed(Ok(overview(sessions))));
    key(&mut model, KeyCode::End);
    let screen = drawn(&model, 70, 6);
    // Three lines of list under a six-line screen: the last three sessions.
    let list: Vec<String> = screen
        .lines()
        .skip(1)
        .take(3)
        .map(|line| line.chars().take(30).collect())
        .collect();
    assert_eq!(
        list,
        [
            "│○ a-session-with-a-very-… 6m│",
            "│○ a-session-with-a-very-… 7m│",
            "│○ a-session-with-a-very-… 8m│",
        ]
    );
}
