//! The list of sessions: ranked as the phone ranks them, drawn, and walked
//! with the keys. What the runner says is read from JSON as it writes it.

use console::api::Overview;
use console_tui::model::Model;
use console_tui::msg::{Cmd, Msg, Step};
use console_tui::view::draw;
use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use serde_json::{Value, json};

/// One message, and the conversation laid out as it is before a drawing.
fn update(model: &mut Model, msg: Msg) -> Step {
    let step = console_tui::update::update(model, msg);
    model.arrange();
    step
}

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
fn the_list_is_drawn_beside_the_conversation_of_the_session_under_the_cursor() {
    let mut model = Model::default();
    update(&mut model, Msg::Resized(70, 8));
    update(&mut model, Msg::Tick(NOW));
    // Listed, the first session's conversation is the one on screen.
    let step = update(&mut model, Msg::Listed(Ok(five())));
    assert!(matches!(
        step.cmds.first(),
        Some(Cmd::Open { session, after: None }) if session == "memview-0000-0000"
    ));
    let screen = drawn(&model, 70, 8);
    for line in [
        "┌ sessions ─────────────────────┐┌ memview · Fable 5.2 · 34% · workin┐",
        "│● memview           🦊   34% 12s││",
        "│? health                     3m││",
        "│◐ recall                    10m││",
        "│○ travel                     1h││",
        "│· scanner                    2d││>",
        " reading… │",
        " 5 sessions · 1 working · 1 asking · ↑↓ choose · type to search",
    ] {
        assert!(screen.contains(line), "{line}\n{screen}");
    }
    // The cursor moved twice: the list shows it at once, the pane waits for
    // the cursor to rest, and only the last move's rest changes it.
    assert_eq!(
        key(&mut model, KeyCode::Down).cmds,
        [Cmd::Rest { moved: 1 }]
    );
    assert_eq!(
        key(&mut model, KeyCode::Down).cmds,
        [Cmd::Rest { moved: 2 }]
    );
    assert!(drawn(&model, 70, 8).contains("┌ memview · Fable 5.2 "));
    assert_eq!(update(&mut model, Msg::Rested(1)), Step::default());
    let step = update(&mut model, Msg::Rested(2));
    assert!(matches!(
        step.cmds.first(),
        Some(Cmd::Open { session, .. }) if session == "recall-0000-0000"
    ));
    assert!(drawn(&model, 70, 8).contains("┌ recall · idle, 2 running in the b"));
    // Enter does not wait for the rest.
    key(&mut model, KeyCode::Down);
    let step = key(&mut model, KeyCode::Enter);
    assert!(matches!(
        step.cmds.first(),
        Some(Cmd::Open { session, .. }) if session == "travel-0000-0000"
    ));
}

#[test]
fn the_cursor_stays_on_its_session_when_the_list_is_ranked_again() {
    let mut model = listed();
    assert!(key(&mut model, KeyCode::Down).redraw);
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
fn a_tick_asks_the_runner_and_ctrl_c_quits() {
    let mut model = Model::default();
    assert_eq!(
        update(&mut model, Msg::Tick(NOW)).cmds,
        [
            Cmd::List,
            Cmd::SyncDrafts {
                since: 0,
                push: Vec::new()
            }
        ],
        "a tick asks for the list and the drafts"
    );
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
    assert!(drawn(&model, 70, 4).contains(" 5 sessions · "));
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
    update(&mut model, Msg::Resized(70, 6));
    update(&mut model, Msg::Tick(NOW));
    update(&mut model, Msg::Listed(Ok(overview(sessions))));
    key(&mut model, KeyCode::End);
    let screen = drawn(&model, 70, 6);
    // Three lines of list under a six-line screen: the last three sessions.
    let list: Vec<String> = screen
        .lines()
        .skip(1)
        .take(3)
        .map(|line| line.chars().take(33).collect())
        .collect();
    assert_eq!(
        list,
        [
            "│○ a-session-with-a…          6m│",
            "│○ a-session-with-a…          7m│",
            "│○ a-session-with-a…          8m│",
        ]
    );
}

/// The colour and weight a session's age is drawn in, `minutes` since it moved.
fn age_style(minutes: u64, more: Value, rich: bool) -> (ratatui::style::Color, bool) {
    let mut model = Model {
        rich,
        ..Model::default()
    };
    update(&mut model, Msg::Resized(70, 6));
    update(&mut model, Msg::Tick(NOW));
    update(
        &mut model,
        Msg::Listed(Ok(overview(vec![session("one", minutes * 60, more)]))),
    );
    // Not under the cursor, whose line is reversed whatever its age.
    model.selected = None;
    let mut terminal = Terminal::new(TestBackend::new(70, 6)).expect("a terminal");
    terminal.draw(|frame| draw(frame, &model)).expect("draws");
    // The age ends in the list's last column but one, before its border.
    let cell = &terminal.backend().buffer()[(31, 1)];
    assert_eq!(cell.symbol(), "m");
    (
        cell.fg,
        cell.modifier.contains(ratatui::style::Modifier::BOLD),
    )
}

#[test]
fn an_age_is_coloured_by_how_much_of_its_prompt_cache_is_left() {
    use ratatui::style::Color;
    let cached = || json!({"context": 100_000, "window": 1_000_000});
    // Plain at first, yellow at twenty minutes, then towards red; bold for the
    // last ten.
    assert_eq!(
        age_style(20, cached(), true),
        (Color::Rgb(239, 217, 86), false)
    );
    let (Color::Rgb(r, g, _), bold) = age_style(49, cached(), true) else {
        panic!("a colour of its own");
    };
    assert!(
        r > 230 && g < 120 && !bold,
        "49 minutes is nearly red: {r} {g}"
    );
    assert!(
        age_style(55, cached(), true).1,
        "bold for the last ten minutes"
    );
    // Nothing to lose: no prompt was ever sent, or the hour is over.
    assert_eq!(age_style(49, json!({}), true), (Color::Reset, false));
    // Where the terminal has sixteen colours, the nearest of them.
    assert_eq!(age_style(25, cached(), false), (Color::Yellow, false));
    assert_eq!(age_style(49, cached(), false), (Color::LightRed, false));
    assert_eq!(age_style(55, cached(), false), (Color::Red, true));
}

#[test]
fn how_full_a_context_is_has_a_column_of_its_own_and_colours_when_it_matters() {
    use console_tui::heat::context_heat;
    use ratatui::style::{Color, Modifier};
    // Quiet below 80; then the warning, then the peak, bold once past 95.
    assert_eq!(context_heat(79, true), None);
    assert_eq!(
        context_heat(85, false).and_then(|style| style.fg),
        Some(Color::Yellow)
    );
    assert_eq!(
        context_heat(92, false).and_then(|style| style.fg),
        Some(Color::Red)
    );
    assert!(
        context_heat(96, true).is_some_and(|style| style.add_modifier.contains(Modifier::BOLD))
    );
    assert_eq!(
        context_heat(90, true).and_then(|style| style.fg),
        Some(Color::Rgb(239, 217, 86))
    );
}

#[test]
fn the_help_says_what_each_mark_on_the_list_means() {
    let mut model = listed();
    update(&mut model, Msg::Resized(100, 30));
    key(&mut model, KeyCode::F(1));
    let screen = drawn(&model, 100, 30);
    for line in [
        "●                  working on a turn",
        "?                  waiting for your answer",
        "◐                  idle, a command of its own still running",
        "○                  idle",
        "·                  not running",
    ] {
        assert!(screen.contains(line), "{line}\n{screen}");
    }
    // Any key puts it away.
    key(&mut model, KeyCode::Char('x'));
    assert!(!drawn(&model, 100, 30).contains("waiting for your answer"));
}

#[test]
fn each_session_shows_its_models_family_before_the_share_of_its_context() {
    use console_tui::model::Family;
    assert_eq!(Family::of("claude-haiku-5-5"), Some(Family::Haiku));
    assert_eq!(
        Family::of("claude-sonnet-5-5-20261001"),
        Some(Family::Sonnet)
    );
    assert_eq!(Family::of("claude-opus-5-5[1m]"), Some(Family::Opus));
    assert_eq!(Family::of("fable"), Some(Family::Fable));
    assert_eq!(Family::of("gpt-9"), None);
    assert_eq!(Family::of(""), None);

    let mut model = Model::default();
    update(&mut model, Msg::Resized(70, 9));
    update(&mut model, Msg::Tick(NOW));
    let with = |model: &str| json!({"model": model, "context": 340_000, "window": 1_000_000});
    update(
        &mut model,
        Msg::Listed(Ok(overview(vec![
            session("ha", 60, with("claude-haiku-5-5")),
            session("so", 120, with("claude-sonnet-5-5")),
            session("op", 180, with("claude-opus-5-5[1m]")),
            session("fa", 240, with("claude-fable-5-2")),
            session("un", 300, with("gpt-9")),
            session("no", 360, json!({})),
        ]))),
    );
    model.selected = None;
    let screen = drawn(&model, 70, 9);
    // An icon fills two cells, and the second reads as a space in this text:
    // each row below is as wide on screen as the others.
    for line in [
        "│○ ha                🌸   34%  1m││",
        "│○ so                📜   34%  2m││",
        "│○ op                🎻   34%  3m││",
        "│○ fa                🦊   34%  4m││",
        // A model not recognised, and none known: the column is left empty, so
        // the share still lines up.
        "│○ un                    34%  5m││",
        "│○ no                         6m││",
    ] {
        assert!(screen.contains(line), "{line}\n{screen}");
    }
}

#[test]
fn the_help_says_which_icon_is_which_model() {
    let mut model = listed();
    update(&mut model, Msg::Resized(100, 30));
    key(&mut model, KeyCode::F(1));
    let screen = drawn(&model, 100, 30);
    assert!(
        // Each icon's second cell reads as a space in this text.
        screen.contains("🌸  haiku   📜  sonnet   🎻  opus   🦊  fable"),
        "{screen}"
    );
}

#[test]
fn no_line_of_the_help_is_cut_at_its_border() {
    let mut model = listed();
    update(&mut model, Msg::Resized(100, 30));
    key(&mut model, KeyCode::F(1));
    let screen = drawn(&model, 100, 30);
    let rows: Vec<Vec<char>> = screen.lines().map(|line| line.chars().collect()).collect();
    let top = rows
        .iter()
        .position(|row| row.iter().collect::<String>().contains("keys and marks"))
        .expect("the help is drawn");
    let right = rows[top]
        .iter()
        .position(|c| *c == '┐')
        .expect("its corner");
    let inside: Vec<&Vec<char>> = rows[top + 1..]
        .iter()
        .take_while(|row| row.get(right) == Some(&'│'))
        .collect();
    assert!(inside.len() > 20, "{screen}");
    for row in inside {
        let line: String = row.iter().collect();
        assert_eq!(row[right - 1], ' ', "cut at the border:\n{line}\n{screen}");
    }
}

#[test]
fn the_usage_bars_sit_over_the_list_with_the_clock_marked_on_them() {
    use chrono::FixedOffset;
    use console_tui::transcript::Zone;
    use console_tui::usage::{Pace, bars};
    let day = 86_400_000i64;
    let mut listed = overview(vec![session("one", 60, json!({}))]);
    listed.usage = Some(
        serde_json::from_value(json!({
            "host": "mac", "age_ms": 60_000,
            // Nothing of the five hours spent: an account without that limit.
            "five_hour": {"pct": 0.0, "resets_in_ms": 3_600_000},
            "seven_day": {"pct": 10.0, "resets_in_ms": 3 * day},
            "models": [
                {"model": "Fable", "pct": 96.0, "resets_in_ms": 3 * day},
                {"model": "Sonnet", "pct": 40.0},
            ],
        }))
        .expect("reads as the runner's own type"),
    );
    let zone = Zone::Fixed(FixedOffset::east_opt(0).expect("an offset"));
    let read = bars(listed.usage.as_ref().expect("set"), NOW as i64, zone);
    let said: Vec<(&str, u32, Option<&str>, Pace)> = read
        .iter()
        .map(|bar| (bar.label.as_str(), bar.pct, bar.left.as_deref(), bar.pace))
        .collect();
    // More than half the week gone: a tenth spent leaves room, and nearly
    // all of it spent runs dry long before the week ends.
    assert_eq!(
        said,
        [
            ("Week", 10, Some("3d"), Pace::Spare),
            ("Fable", 96, Some("3d"), Pace::Short),
            ("Sonnet", 40, None, Pace::Even),
        ]
    );
    let through = read[0].elapsed.expect("a week under way");
    assert!(
        (0.5..0.65).contains(&through),
        "four days of seven: {through}"
    );

    let mut model = Model::new(zone);
    update(&mut model, Msg::Resized(70, 12));
    update(&mut model, Msg::Tick(NOW));
    update(&mut model, Msg::Listed(Ok(listed)));
    let screen = drawn(&model, 70, 12);
    for line in [
        "│Week    10% ██░░░░░░│░░░░░░  3d│",
        "│Fable   96% ████████│█████░  3d│",
        "│Sonnet  reset since",
        "│───────────────────────────────│",
        "│○ one",
    ] {
        assert!(screen.contains(line), "{line}\n{screen}");
    }
    assert!(!screen.contains("5 hours"), "{screen}");
}

/// What is typed on the list searches it by name; Enter goes to the session
/// found and puts the whole list back.
#[test]
fn typing_on_the_list_searches_it_and_enter_goes_to_what_was_found() {
    use console_tui::model::Focus;
    let mut model = listed();
    update(&mut model, Msg::Resized(70, 10));
    // No letter is a command: `q` does not quit, it searches.
    let step = key(&mut model, KeyCode::Char('R'));
    assert!(
        matches!(step.cmds.as_slice(), [Cmd::Rest { .. }]),
        "{:?}",
        step.cmds
    );
    key(&mut model, KeyCode::Char('e'));
    // Whatever the case: `recall` and `travel` hold "re"? Only `recall` does.
    let names: Vec<String> = model.listed().iter().map(|row| row.title()).collect();
    assert_eq!(names, ["recall"]);
    let screen = drawn(&model, 70, 10);
    assert!(screen.contains("│/ Re"), "{screen}");
    assert!(screen.contains("│◐ recall"), "{screen}");
    assert!(!screen.contains("health"), "{screen}");
    // The cursor went to it, its conversation follows once the cursor rests,
    // and Enter goes there with the whole list back.
    assert_eq!(model.selected.as_deref(), Some("recall-0000-0000"));
    let step = key(&mut model, KeyCode::Enter);
    assert!(
        matches!(step.cmds.first(), Some(Cmd::Open { session, .. }) if session == "recall-0000-0000"),
        "{:?}",
        step.cmds
    );
    assert_eq!(model.focus, Focus::Talk);
    assert!(model.filter.is_empty());
    assert_eq!(model.listed().len(), 5);
    assert_eq!(model.cursor(), Some(2));
}

#[test]
fn a_search_is_narrowed_widened_and_put_away() {
    let mut model = listed();
    for c in "e".chars() {
        key(&mut model, KeyCode::Char(c));
    }
    // Four of the five names hold an `e`; the cursor stays on its own.
    let names =
        |model: &Model| -> Vec<String> { model.listed().iter().map(|row| row.title()).collect() };
    assert_eq!(
        names(&model),
        ["memview", "health", "recall", "travel", "scanner"]
    );
    key(&mut model, KeyCode::Char('a'));
    assert_eq!(names(&model), ["health"]);
    assert_eq!(model.selected.as_deref(), Some("health-0000-0000"));
    // Nothing has the name: an empty list, and Enter goes nowhere.
    key(&mut model, KeyCode::Char('z'));
    assert!(names(&model).is_empty());
    assert_eq!(key(&mut model, KeyCode::Enter), Step::default());
    // Backspace widens it again, and Esc puts it away.
    key(&mut model, KeyCode::Backspace);
    assert_eq!(names(&model), ["health"]);
    key(&mut model, KeyCode::Esc);
    assert_eq!(names(&model).len(), 5);
    assert_eq!(model.selected.as_deref(), Some("health-0000-0000"));
    // The arrows move among what the search leaves.
    for c in "re".chars() {
        key(&mut model, KeyCode::Char(c));
    }
    assert_eq!(names(&model), ["recall"]);
    assert_eq!(key(&mut model, KeyCode::Down), Step::default());
}

#[test]
fn ctrl_q_quits_from_anywhere() {
    let ctrl_q = || Msg::Key(KeyEvent::new(KeyCode::Char('q'), KeyModifiers::CONTROL));
    let mut model = listed();
    assert_eq!(update(&mut model, ctrl_q()).cmds, [Cmd::Quit]);
    // With something typed to a session, too.
    key(&mut model, KeyCode::Enter);
    key(&mut model, KeyCode::Char('x'));
    assert_eq!(update(&mut model, ctrl_q()).cmds, [Cmd::Quit]);
}

#[test]
fn ctrl_n_goes_into_the_next_conversation_and_puts_a_search_away() {
    use console_tui::model::Focus;
    let ctrl = |c| Msg::Key(KeyEvent::new(KeyCode::Char(c), KeyModifiers::CONTROL));
    let mut model = listed();
    key(&mut model, KeyCode::Char('e'));
    let step = update(&mut model, ctrl('n'));
    assert!(matches!(
        step.cmds.first(),
        Some(Cmd::Open { session, .. }) if session == "health-0000-0000"
    ));
    assert_eq!(model.focus, Focus::Talk);
    assert!(model.filter.is_empty());
    update(&mut model, ctrl('p'));
    assert_eq!(model.open.as_deref(), Some("memview-0000-0000"));
}

/// The names the list shows, top to bottom, the cursor's marked with `>`.
fn on_screen(model: &Model) -> Vec<String> {
    let (width, height) = model.size;
    drawn(model, width, height)
        .lines()
        .skip(1)
        .take(model.list_height())
        .map(|line| {
            let name: String = line.chars().skip(3).take(4).collect();
            let at = model.cursor().map(|at| model.rows[at].title());
            if at.as_deref() == Some(name.as_str()) {
                format!(">{name}")
            } else {
                name
            }
        })
        .collect()
}

#[test]
fn page_up_and_down_move_the_cursor_a_page_and_the_list_keeps_its_place() {
    let sessions = (0..12)
        .map(|n| session(&format!("s-{n:02}"), n * 60, json!({})))
        .collect();
    let mut model = Model::default();
    update(&mut model, Msg::Resized(70, 8));
    update(&mut model, Msg::Tick(NOW));
    update(&mut model, Msg::Listed(Ok(overview(sessions))));
    // Five rows of list: a page down goes to the last line on screen...
    assert_eq!(model.list_height(), 5);
    assert_eq!(
        key(&mut model, KeyCode::PageDown).cmds,
        [Cmd::Rest { moved: 1 }]
    );
    assert_eq!(on_screen(&model), ["s-00", "s-01", "s-02", "s-03", ">s-04"]);
    // ...and the next shows a page on, the line it left on top.
    key(&mut model, KeyCode::PageDown);
    assert_eq!(on_screen(&model), ["s-04", "s-05", "s-06", "s-07", ">s-08"]);
    // Up by a line, the list stays where it is.
    key(&mut model, KeyCode::Up);
    assert_eq!(on_screen(&model), ["s-04", "s-05", "s-06", ">s-07", "s-08"]);
    // A page up goes to the top of the screen, and the next a page further.
    key(&mut model, KeyCode::PageUp);
    assert_eq!(on_screen(&model), [">s-03", "s-04", "s-05", "s-06", "s-07"]);
    key(&mut model, KeyCode::PageUp);
    assert_eq!(on_screen(&model), [">s-00", "s-01", "s-02", "s-03", "s-04"]);
    // At either end a page stops there, and once there asks for nothing.
    assert_eq!(key(&mut model, KeyCode::PageUp), Step::default());
    key(&mut model, KeyCode::PageDown);
    key(&mut model, KeyCode::PageDown);
    key(&mut model, KeyCode::PageDown);
    assert_eq!(on_screen(&model), ["s-07", "s-08", "s-09", "s-10", ">s-11"]);
    assert_eq!(key(&mut model, KeyCode::PageDown), Step::default());
}

#[test]
fn a_list_shorter_than_a_page_pages_to_its_ends() {
    let mut model = listed();
    key(&mut model, KeyCode::PageDown);
    assert_eq!(model.cursor(), Some(4));
    key(&mut model, KeyCode::PageUp);
    assert_eq!(model.cursor(), Some(0));
}
