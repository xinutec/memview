//! One conversation: what the stream says folded and drawn, a message typed
//! and sent, a question answered, and reading back.

use chrono::FixedOffset;
use console::api::Overview;
use console::protocol::{Answer, Timed};
use console_tui::client::frames;
use console_tui::markdown::wrap;
use console_tui::model::{Focus, Model};
use console_tui::msg::{Cmd, Msg, Page, Step, Streamed};
use console_tui::transcript::{Entry, Zone, fold};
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

// dev-lint: allow-comment-history the date is the value: tests draw this moment
/// 2026-12-04 12:00:00 UTC, in epoch milliseconds.
const NOON: i64 = 1_796_385_600_000;
const ID: &str = "memview-0000-0000";

fn utc() -> Zone {
    Zone::Fixed(FixedOffset::east_opt(0).expect("an offset"))
}

fn timed(event: Value) -> Timed {
    serde_json::from_value(event).expect("reads as the runner's own type")
}

fn said(seq: u64, event: Value) -> Msg {
    Msg::Stream(
        ID.to_string(),
        Streamed::Event {
            seq: Some(seq),
            timed: Box::new(timed(event)),
        },
    )
}

/// A model with one session listed and its conversation open, on a 90x16
/// screen.
fn opened() -> Model {
    let overview: Overview = serde_json::from_value(json!({
        "dirs": [], "repos": [], "gists": {}, "drafts": {}, "unreached": [],
        "tasks": {"sessions": {}, "elsewhere": []},
        "sessions": [{
            "id": ID, "taken": 1, "dir": "/Users/me/Code/memview", "started": 1_796_000_000,
            "touched": NOON, "alive": true, "working": false, "interactions": 3,
            "cost_usd": 0.5, "name": "memview", "waiting": 0, "unread": 0,
        }],
    }))
    .expect("reads");
    let mut model = Model::new(utc());
    update(&mut model, Msg::Resized(90, 16));
    update(&mut model, Msg::Tick(NOON as u64));
    // Listed, the first session's conversation is on screen: its stream is
    // followed, and what it can be told is asked for.
    let step = update(&mut model, Msg::Listed(Ok(Box::new(overview))));
    assert_eq!(
        step.cmds,
        [
            Cmd::Open {
                session: ID.to_string(),
                after: None
            },
            Cmd::Commands {
                session: ID.to_string()
            }
        ]
    );
    // Enter moves the keys to it and asks for nothing more.
    assert_eq!(key(&mut model, KeyCode::Enter).cmds, []);
    assert_eq!(model.focus, Focus::Talk);
    update(&mut model, Msg::Stream(ID.to_string(), Streamed::Reset));
    model
}

/// A short exchange: a prompt, an answer in two deltas, two calls, a turn.
fn exchange(model: &mut Model) {
    let events = [
        json!({"at": NOON, "kind": "prompt", "text": "Is the build **green**?"}),
        json!({"at": NOON + 1000, "kind": "text", "text": "Looking at `gate.log` "}),
        json!({"at": NOON + 1000, "kind": "text", "text": "now."}),
        json!({"at": NOON + 2000, "kind": "tool", "id": "t1", "name": "Bash",
               "does": {"kind": "bash", "command": "tail gate.log", "description": "Read the gate's log"}}),
        json!({"at": NOON + 3000, "kind": "tool_result", "id": "t1", "ok": true, "detail": "ok\n", "image": false}),
        json!({"at": NOON + 4000, "kind": "tool", "id": "t2", "name": "Bash",
               "does": {"kind": "bash", "command": "false"}}),
        json!({"at": NOON + 5000, "kind": "tool_result", "id": "t2", "ok": false, "detail": "exit 1\n", "image": false}),
        json!({"at": NOON + 6000, "kind": "text", "text": "It is green."}),
        json!({"at": NOON + 7000, "kind": "turn", "cost_usd": 0.1, "turns": 3, "duration_ms": 7000}),
    ];
    for (seq, event) in events.into_iter().enumerate() {
        update(model, said(seq as u64 + 1, event));
    }
    update(model, Msg::Stream(ID.to_string(), Streamed::CaughtUp));
}

fn key(model: &mut Model, code: KeyCode) -> Step {
    update(model, Msg::Key(KeyEvent::new(code, KeyModifiers::NONE)))
}

fn typed(model: &mut Model, text: &str) {
    for c in text.chars() {
        key(model, KeyCode::Char(c));
    }
}

/// The screen as text, a line a row, trailing spaces dropped.
fn drawn(model: &Model) -> String {
    let (width, height) = model.size;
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

#[test]
fn deltas_run_together_and_a_result_finds_its_call() {
    let mut model = opened();
    exchange(&mut model);
    let talk = model.talk().expect("open");
    let texts: Vec<&str> = talk
        .entries
        .iter()
        .filter_map(|entry| match entry {
            Entry::Said { text, .. } => Some(text.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(texts, ["Looking at `gate.log` now.", "It is green."]);
    let calls: Vec<(String, Option<bool>)> = talk
        .entries
        .iter()
        .filter_map(|entry| match entry {
            Entry::Tool(tool) => Some((tool.text.clone(), tool.ok)),
            _ => None,
        })
        .collect();
    // The first by what it is for, the second by its command, having none.
    assert_eq!(
        calls,
        [
            ("Read the gate's log".to_string(), Some(true)),
            ("false".to_string(), Some(false))
        ]
    );
    assert_eq!(talk.seen, Some(9));
    assert!(talk.live);
}

#[test]
fn a_conversation_is_drawn_with_its_calls_folded() {
    let mut model = opened();
    exchange(&mut model);
    let expected = "\
┌ sessions ──────────────────┐┌ memview · idle ──────────────────────────────────────────┐
│○ memview                 0s││─────────────────────── Fri 4 Dec ─────────────────────── │
│                            ││                                                          │
│                            ││▌ Is the build **green**?                                 │
│                            ││  12:00                                                   │
│                            ││                                                          │
│                            ││Looking at gate.log now.                                  │
│                            ││                                                          │
│                            ││▸ 2 calls · 1 failed · Bash false                         │
│                            ││                                                          │
│                            ││It is green.                                              │
│                            ││                                                          │
│                            ││12:00 · 3 requests · 7.0s                                 │
│                            ││──────────────────────────────────────────────────────────│
│                            ││>                                                         │
└────────────────────────────┘└──────────────────────────────────────────────────────────┘
 1 session · Enter send · PgUp/PgDn scroll · Esc list · F1 keys";
    // One line more than fits, so the screen is a line taller here.
    update(&mut model, Msg::Resized(90, 17));
    assert_eq!(drawn(&model), expected);
    // Call by call, on Ctrl-T.
    update(
        &mut model,
        Msg::Key(KeyEvent::new(KeyCode::Char('t'), KeyModifiers::CONTROL)),
    );
    let screen = drawn(&model);
    assert!(screen.contains("✓ Bash Read the gate's log"), "{screen}");
    assert!(screen.contains("✗ Bash false"), "{screen}");
    assert!(screen.contains("  exit 1"), "{screen}");
}

#[test]
fn what_is_typed_is_sent_and_comes_back_when_it_fails() {
    let mut model = opened();
    exchange(&mut model);
    typed(&mut model, "ship it");
    assert!(drawn(&model).contains("│> ship it"));
    let step = key(&mut model, KeyCode::Enter);
    assert_eq!(
        step.cmds,
        [Cmd::Send {
            session: ID.to_string(),
            text: "ship it".to_string()
        }]
    );
    assert!(model.input.is_empty());
    // Nothing typed sends nothing.
    assert_eq!(key(&mut model, KeyCode::Enter).cmds, []);
    typed(&mut model, "again");
    key(&mut model, KeyCode::Enter);
    // Refused, the words go back in the box and the last line says why.
    update(
        &mut model,
        Msg::Sent {
            text: "again".to_string(),
            outcome: Err("409 Conflict: not running".to_string()),
        },
    );
    assert_eq!(model.input.text, "again");
    assert!(drawn(&model).ends_with(" not sent: 409 Conflict: not running"));
}

#[test]
fn a_permission_is_allowed_with_y_and_refused_with_n() {
    for (pressed, allow) in [('y', true), ('n', false)] {
        let mut model = opened();
        exchange(&mut model);
        update(
            &mut model,
            said(
                10,
                json!({"at": NOON + 8000, "kind": "tool", "id": "t3", "name": "Bash",
                       "does": {"kind": "bash", "command": "rm -rf target", "description": "Clear the build"}}),
            ),
        );
        update(
            &mut model,
            said(
                11,
                json!({"at": NOON + 8000, "kind": "ask", "id": "a1", "call": "t3", "tool": "Bash",
                       "does": {"kind": "bash", "command": "rm -rf target", "description": "Clear the build"}}),
            ),
        );
        let screen = drawn(&model);
        assert!(screen.contains("? Bash wants to run"), "{screen}");
        // The command itself, not what the session says it is for.
        assert!(screen.contains("  rm -rf target"), "{screen}");
        // A letter answers; it is not typed.
        let step = key(&mut model, KeyCode::Char(pressed));
        assert!(model.input.is_empty());
        let [
            Cmd::Decide {
                ask,
                allow: allowed,
                reply,
                ..
            },
        ] = step.cmds.as_slice()
        else {
            panic!("expected a decision, got {:?}", step.cmds);
        };
        assert_eq!((ask.as_str(), *allowed), ("a1", allow));
        assert!(reply.answers.is_empty());
        // Answered, the box is for typing again.
        update(
            &mut model,
            said(
                12,
                json!({"kind": "answered", "id": "a1", "allowed": allow}),
            ),
        );
        assert!(!model.answering());
    }
}

#[test]
fn a_message_can_be_typed_while_a_question_waits() {
    let mut model = opened();
    update(
        &mut model,
        said(
            1,
            json!({"at": NOON, "kind": "ask", "id": "a1", "tool": "Bash",
                   "does": {"kind": "bash", "command": "ls"}}),
        ),
    );
    assert!(model.answering());
    key(&mut model, KeyCode::Tab);
    typed(&mut model, "yes but");
    assert_eq!(model.input.text, "yes but");
    // Esc goes back to the question, and again to the list.
    key(&mut model, KeyCode::Esc);
    assert!(model.answering());
    key(&mut model, KeyCode::Esc);
    assert_eq!(model.focus, Focus::List);
}

#[test]
fn the_title_of_a_conversation_names_its_model_as_it_is_said() {
    use console_tui::model::model_name;
    assert_eq!(model_name("claude-opus-5-5[1m]"), "Opus 5.5");
    assert_eq!(model_name("claude-fable-5-2"), "Fable 5.2");
    assert_eq!(model_name("opus"), "Opus");
    // A build date is dropped; an id not recognised is shown as it is.
    assert_eq!(model_name("claude-haiku-5-5-20261001"), "Haiku 5.5");
    assert_eq!(model_name("gpt-9"), "gpt-9");
    assert_eq!(model_name(""), "");

    let mut model = opened();
    assert!(
        !first_line(&model).contains("Fable"),
        "{}",
        first_line(&model)
    );
    let overview: Overview = serde_json::from_value(json!({
        "dirs": [], "repos": [], "gists": {}, "drafts": {}, "unreached": [],
        "tasks": {"sessions": {}, "elsewhere": []},
        "sessions": [{
            "id": ID, "taken": 1, "dir": "/Users/me/Code/memview", "started": 1_796_000_000,
            "touched": NOON, "alive": true, "working": false, "interactions": 3,
            "cost_usd": 0.5, "name": "memview", "waiting": 0, "unread": 0,
            "model": "claude-fable-5-2",
        }],
    }))
    .expect("reads");
    update(&mut model, Msg::Listed(Ok(Box::new(overview))));
    assert!(
        first_line(&model).contains("memview · Fable 5.2 · idle"),
        "{}",
        first_line(&model)
    );
}

/// The top line of the screen, where the panes' titles are.
fn first_line(model: &Model) -> String {
    drawn(model).lines().next().unwrap_or_default().to_string()
}

#[test]
fn tab_goes_out_of_the_conversation_as_it_came_in() {
    let mut model = opened();
    assert_eq!(model.focus, Focus::Talk);
    typed(&mut model, "half a thought");
    key(&mut model, KeyCode::Tab);
    assert_eq!(model.focus, Focus::List);
    // What was typed stays for coming back to.
    key(&mut model, KeyCode::Tab);
    assert_eq!(model.focus, Focus::Talk);
    assert_eq!(model.input.text, "half a thought");
    // A command being offered takes Tab first: it completes, and stays.
    model.input.take();
    typed(&mut model, "/");
    if !model.suggestions().is_empty() {
        key(&mut model, KeyCode::Tab);
        assert_eq!(model.focus, Focus::Talk);
    }
}

#[test]
fn choices_are_picked_by_number_and_sent_with_enter() {
    let mut model = opened();
    update(
        &mut model,
        said(
            1,
            json!({"at": NOON, "kind": "ask", "id": "a2", "tool": "AskUserQuestion",
            "does": {"kind": "question", "questions": [
                {"question": "Which fix?", "header": "Fix", "multiSelect": false,
                 "options": [{"label": "Small", "description": "one line"},
                             {"label": "Whole", "description": "the rewrite"}]},
                {"question": "Which hosts?", "header": "Hosts", "multiSelect": true,
                 "options": [{"label": "isis", "description": ""},
                             {"label": "amun", "description": ""},
                             {"label": "odin", "description": ""}]},
            ]}}),
        ),
    );
    let screen = drawn(&model);
    assert!(screen.contains("? Which fix? (1 of 2)"), "{screen}");
    assert!(screen.contains("○ 2 Whole — the rewrite"), "{screen}");
    key(&mut model, KeyCode::Char('2'));
    // The first answered, the second is asked.
    assert!(drawn(&model).contains("? Which hosts? (2 of 2)"));
    key(&mut model, KeyCode::Char('1'));
    key(&mut model, KeyCode::Char('3'));
    let step = key(&mut model, KeyCode::Enter);
    let [
        Cmd::Decide {
            ask, allow, reply, ..
        },
    ] = step.cmds.as_slice()
    else {
        panic!("expected a decision, got {:?}", step.cmds);
    };
    assert_eq!((ask.as_str(), *allow), ("a2", true));
    assert_eq!(
        reply.answers.get("Which fix?"),
        Some(&Answer::One("Whole".to_string()))
    );
    assert_eq!(
        reply.answers.get("Which hosts?"),
        Some(&Answer::Many(vec!["isis".to_string(), "odin".to_string()]))
    );
}

#[test]
fn scrolling_to_the_top_reads_the_page_before_and_puts_it_above() {
    let mut model = opened();
    update(
        &mut model,
        said(1, json!({"kind": "joined", "earlier": 40, "from": 5000})),
    );
    for n in 0..30 {
        update(
            &mut model,
            said(
                n + 2,
                json!({"at": NOON, "kind": "prompt", "text": format!("message {n}")}),
            ),
        );
    }
    update(&mut model, Msg::Stream(ID.to_string(), Streamed::CaughtUp));
    // Page up until the top: then, and once, the page before is asked for.
    let mut asked = Vec::new();
    for _ in 0..40 {
        asked.extend(key(&mut model, KeyCode::PageUp).cmds);
    }
    assert_eq!(
        asked,
        [Cmd::Earlier {
            session: ID.to_string(),
            before: 5000
        }]
    );
    let held = model.talk().expect("open").entries.len();
    let page = Page {
        events: vec![timed(
            json!({"at": NOON - 60_000, "kind": "prompt", "text": "an older message"}),
        )],
        from: 0,
    };
    update(&mut model, Msg::Earlier(ID.to_string(), Ok(page)));
    let talk = model.talk().expect("open");
    // The same day: one divider, the older message under it, then what was held.
    assert_eq!(talk.entries.len(), held + 1);
    assert!(matches!(&talk.entries[1], Entry::Asked { text, .. } if text == "an older message"));
    assert_eq!(talk.from, 0);
    // At the start of the conversation there is nothing before to ask for.
    for _ in 0..40 {
        assert_eq!(key(&mut model, KeyCode::PageUp).cmds, []);
    }
}

#[test]
fn a_stream_that_ended_is_followed_again_from_where_it_had_got_to() {
    let mut model = opened();
    exchange(&mut model);
    update(
        &mut model,
        Msg::Stream(
            ID.to_string(),
            Streamed::Closed("the console closed it".to_string()),
        ),
    );
    assert!(drawn(&model).ends_with(" the stream ended: the console closed it"));
    let step = update(&mut model, Msg::Tick(NOON as u64 + 2000));
    assert_eq!(
        step.cmds,
        [
            Cmd::List,
            Cmd::SyncDrafts {
                since: 0,
                push: Vec::new()
            },
            Cmd::Open {
                session: ID.to_string(),
                after: Some(9)
            }
        ]
    );
    // And not asked for twice.
    let again = update(&mut model, Msg::Tick(NOON as u64 + 4000)).cmds;
    assert!(
        !again.iter().any(|cmd| matches!(cmd, Cmd::Open { .. })),
        "{again:?}"
    );
}

#[test]
fn a_new_day_gets_a_divider_in_the_readers_zone() {
    let mut entries = Vec::new();
    // 23:30 and 00:30 UTC: one day in UTC-1, two in UTC.
    let late = NOON + 11 * 3_600_000 + 1_800_000;
    for at in [late, late + 3_600_000] {
        let event = timed(json!({"at": at, "kind": "prompt", "text": "hello"}));
        fold(&mut entries, event, utc());
    }
    let days = |entries: &[Entry]| {
        entries
            .iter()
            .filter(|entry| matches!(entry, Entry::Note { text, .. } if text.contains("Dec")))
            .count()
    };
    assert_eq!(days(&entries), 2);
    let mut west = Vec::new();
    let zone = Zone::Fixed(FixedOffset::west_opt(3600).expect("an offset"));
    for at in [late, late + 3_600_000] {
        fold(
            &mut west,
            timed(json!({"at": at, "kind": "prompt", "text": "hello"})),
            zone,
        );
    }
    assert_eq!(days(&west), 1);
}

#[test]
fn a_stream_is_read_event_by_event_however_it_is_cut() {
    let whole = "event: reset\ndata: this stream starts again\n\n\
                 id: 7\ndata: {\"at\":1,\"kind\":\"text\",\"text\":\"hé\"}\n\n\
                 : keep-alive\n\n\
                 event: caught-up\ndata: now\n\n";
    // Cut at every byte, a character's middle included.
    for cut in 0..whole.len() {
        let mut buffer = whole.as_bytes()[..cut].to_vec();
        let mut read = frames(&mut buffer);
        buffer.extend_from_slice(&whole.as_bytes()[cut..]);
        read.extend(frames(&mut buffer));
        assert!(buffer.is_empty(), "cut at {cut}");
        assert!(
            matches!(
                read.as_slice(),
                [
                    Streamed::Reset,
                    Streamed::Event { seq: Some(7), .. },
                    Streamed::CaughtUp
                ]
            ),
            "cut at {cut}: {read:?}"
        );
    }
}

#[test]
fn text_wraps_at_spaces_and_cuts_a_word_longer_than_the_line() {
    assert_eq!(wrap("one two three", 7), ["one two", "three"]);
    assert_eq!(wrap("abcdefghij kl", 4), ["abcd", "efgh", "ij", "kl"]);
    assert_eq!(wrap("a\n\nb", 9), ["a", "", "b"]);
}

#[test]
fn an_answer_settles_the_question_it_names_and_no_other() {
    let mut model = opened();
    for (seq, ask) in [(1, "a1"), (2, "a2")] {
        update(
            &mut model,
            said(
                seq,
                json!({"at": NOON, "kind": "ask", "id": ask, "tool": "Bash",
                       "does": {"kind": "bash", "command": format!("run {ask}")}}),
            ),
        );
    }
    update(
        &mut model,
        said(3, json!({"kind": "answered", "id": "a2", "allowed": true})),
    );
    // The first is still the one to answer.
    let waiting = model.talk().and_then(|talk| talk.ask()).expect("one waits");
    assert_eq!(waiting.ask.as_ref().map(|ask| ask.id.as_str()), Some("a1"));
}

#[test]
fn a_question_may_be_left_without_an_answer_and_gone_back_to() {
    let mut model = opened();
    update(
        &mut model,
        said(
            1,
            json!({"at": NOON, "kind": "ask", "id": "a3", "tool": "AskUserQuestion",
            "does": {"kind": "question", "questions": [
                {"question": "Which fix?", "header": "Fix", "multiSelect": false,
                 "options": [{"label": "Small", "description": ""},
                             {"label": "Whole", "description": ""}]},
                {"question": "Which hosts?", "header": "Hosts", "multiSelect": true,
                 "options": [{"label": "isis", "description": ""}]},
            ]}}),
        ),
    );
    key(&mut model, KeyCode::Char('1'));
    // On the second, a pick taken back and the first gone back to and changed.
    key(&mut model, KeyCode::Char('1'));
    key(&mut model, KeyCode::Char('1'));
    key(&mut model, KeyCode::Left);
    assert!(drawn(&model).contains("? Which fix? (1 of 2)"));
    key(&mut model, KeyCode::Char('2'));
    let step = key(&mut model, KeyCode::Enter);
    let [Cmd::Decide { allow, reply, .. }] = step.cmds.as_slice() else {
        panic!("expected a decision, got {:?}", step.cmds);
    };
    assert!(*allow);
    // The second question has no answer, and is not in the reply.
    assert_eq!(reply.answers.len(), 1);
    assert_eq!(
        reply.answers.get("Which fix?"),
        Some(&Answer::One("Whole".to_string()))
    );
}

/// Found by use: words typed on the second of two questions went to the
/// session as a message, the question stayed unanswered, and its card stayed
/// hidden. Words on a choice are its answer, a note the session reads with it.
#[test]
fn words_typed_on_a_choice_are_its_answer_and_not_a_message() {
    let mut model = opened();
    update(
        &mut model,
        said(
            1,
            json!({"at": NOON, "kind": "ask", "id": "a4", "tool": "AskUserQuestion",
            "does": {"kind": "question", "questions": [
                {"question": "Which fix?", "header": "Fix", "multiSelect": false,
                 "options": [{"label": "Small", "description": ""},
                             {"label": "Whole", "description": ""}]},
                {"question": "Which hosts?", "header": "Hosts", "multiSelect": true,
                 "options": [{"label": "isis", "description": ""}]},
            ]}}),
        ),
    );
    key(&mut model, KeyCode::Char('1'));
    key(&mut model, KeyCode::Tab);
    typed(&mut model, "none of these");
    assert!(drawn(&model).contains("your answer in words"));
    // Enter keeps the words; nothing is sent to the session yet.
    assert_eq!(key(&mut model, KeyCode::Enter).cmds, []);
    assert!(model.input.is_empty());
    let screen = drawn(&model);
    assert!(screen.contains("? Which hosts? (2 of 2)"), "{screen}");
    assert!(screen.contains("✎ none of these"), "{screen}");
    let step = key(&mut model, KeyCode::Enter);
    let [Cmd::Decide { allow, reply, .. }] = step.cmds.as_slice() else {
        panic!("expected a decision, got {:?}", step.cmds);
    };
    assert!(*allow);
    assert_eq!(
        reply.answers.get("Which fix?"),
        Some(&Answer::One("Small".to_string()))
    );
    assert!(!reply.answers.contains_key("Which hosts?"));
    assert_eq!(
        reply
            .annotations
            .get("Which hosts?")
            .and_then(|noted| noted.notes.as_deref()),
        Some("none of these")
    );
}

#[test]
fn a_message_sent_while_a_permission_waits_leaves_the_question_showing() {
    let mut model = opened();
    update(
        &mut model,
        said(
            1,
            json!({"at": NOON, "kind": "ask", "id": "a1", "tool": "Bash",
                   "does": {"kind": "bash", "command": "ls"}}),
        ),
    );
    key(&mut model, KeyCode::Tab);
    assert!(drawn(&model).contains("a message, not an answer"));
    typed(&mut model, "wait");
    let step = key(&mut model, KeyCode::Enter);
    assert!(matches!(step.cmds.as_slice(), [Cmd::Send { .. }]));
    assert!(model.answering());
    assert!(drawn(&model).contains("? Bash wants to run"));
}

#[test]
fn a_table_is_drawn_in_columns_and_narrowed_to_fit() {
    let mut model = opened();
    let text = "Results:\n\n| | Before | After |\n|---|---|---|\n| Certain findings still diverging | 5 | 3 |\n| Refused calls now **predicted** whole | 25 | 74 |\n\nDone.";
    update(
        &mut model,
        said(1, json!({"at": NOON, "kind": "text", "text": text})),
    );
    update(&mut model, Msg::Stream(ID.to_string(), Streamed::CaughtUp));
    let screen = drawn(&model);
    for line in [
        "│                                  │ Before │ After",
        "│──────────────────────────────────┼────────┼──────",
        "│Certain findings still diverging  │ 5      │ 3",
        "│Refused calls now predicted whole │ 25     │ 74",
    ] {
        assert!(screen.contains(line), "{line}\n{screen}");
    }
    // Narrower than the table, the widest column gives way and its cells wrap.
    update(&mut model, Msg::Resized(62, 16));
    let screen = drawn(&model);
    assert!(
        screen.contains("│Certain       │ 5      │ 3    │"),
        "{screen}"
    );
    assert!(
        screen.contains("│findings      │        │      │"),
        "{screen}"
    );
}

#[test]
fn a_run_keeps_its_count_and_shows_only_the_call_running_now() {
    let mut model = opened();
    let call = |id: &str, what: &str| {
        json!({"at": NOON, "kind": "tool", "id": id, "name": "Bash",
               "does": {"kind": "bash", "command": "make", "description": what}})
    };
    let returned = |id: &str| json!({"at": NOON, "kind": "tool_result", "id": id, "ok": true, "detail": "ok\n", "image": false});
    let events = [
        call("t1", "Build"),
        returned("t1"),
        call("t2", "Test"),
        returned("t2"),
        call("t3", "Deploy"),
    ];
    for (seq, event) in events.into_iter().enumerate() {
        update(&mut model, said(seq as u64 + 1, event));
    }
    // One line for the run, counting all three, and under it the one running.
    let screen = drawn(&model);
    assert!(screen.contains("│▸ 3 calls · 1 running  "), "{screen}");
    assert!(screen.contains("│… Bash Deploy"), "{screen}");
    assert!(!screen.contains("Bash Build"), "{screen}");
    assert!(!screen.contains("Bash Test"), "{screen}");
    // Returned, it folds into the line with the rest.
    update(&mut model, said(6, returned("t3")));
    let screen = drawn(&model);
    assert!(screen.contains("│▸ 3 calls · Bash Deploy"), "{screen}");
    assert!(!screen.contains("│✓ Bash Deploy"), "{screen}");
    // A call alone is drawn as itself, with what it returned.
    let mut alone = opened();
    update(&mut alone, said(1, call("t1", "Build")));
    update(&mut alone, said(2, returned("t1")));
    let screen = drawn(&alone);
    assert!(screen.contains("│✓ Bash Build"), "{screen}");
    assert!(screen.contains("│  ok"), "{screen}");
}

#[test]
fn a_list_item_hangs_under_its_first_word() {
    let mut model = opened();
    update(&mut model, Msg::Resized(62, 16));
    let text = "- the first item is long enough to wrap\n  - a nested one\n12. the twelfth, which also wraps round";
    update(
        &mut model,
        said(1, json!({"at": NOON, "kind": "text", "text": text})),
    );
    update(&mut model, Msg::Stream(ID.to_string(), Streamed::CaughtUp));
    let screen = drawn(&model);
    for line in [
        "│• the first item is long",
        "│  enough to wrap",
        "│  • a nested one",
        "│12. the twelfth, which also",
        "│    wraps round",
    ] {
        assert!(screen.contains(line), "{line}\n{screen}");
    }
}

#[test]
fn an_edit_shows_the_lines_it_takes_out_and_puts_in() {
    let mut model = opened();
    let edit = json!({"kind": "edit", "path": "/repo/src/a.rs", "everywhere": false,
        "before": "fn a() {\n    old();\n    kept();\n}\n",
        "after": "fn a() {\n    new();\n    newer();\n    kept();\n}\n"});
    update(
        &mut model,
        said(
            1,
            json!({"at": NOON, "kind": "tool", "id": "t1", "name": "Edit", "does": edit}),
        ),
    );
    let screen = drawn(&model);
    // Only what differs: the lines shared at either end are left out.
    assert!(screen.contains("… Edit /repo/src/a.rs"), "{screen}");
    assert!(screen.contains("  -     old();"), "{screen}");
    assert!(screen.contains("  +     new();"), "{screen}");
    assert!(screen.contains("  +     newer();"), "{screen}");
    assert!(!screen.contains("kept();"), "{screen}");
    // And in the card that asks leave to make it.
    update(
        &mut model,
        said(
            2,
            json!({"at": NOON, "kind": "ask", "id": "a1", "call": "t1", "tool": "Edit", "does": edit}),
        ),
    );
    let screen = drawn(&model);
    assert!(screen.contains("? Edit wants to run"), "{screen}");
    assert!(screen.contains("  /repo/src/a.rs"), "{screen}");
}

/// What a session said it can be told, as the runner writes it.
fn commands() -> Msg {
    let commands = serde_json::from_value(json!({
        "commands": [
            {"name": "clear", "description": "Start over", "aliases": ["reset"]},
            {"name": "compact", "description": "Summarise the conversation so far",
             "argument_hint": "[instructions]"},
            {"name": "config", "description": "Open the settings"},
            {"name": "effort", "description": "How hard to think", "argument_hint": "<low|medium|high>"},
        ],
        "models": [], "output_styles": [],
    }))
    .expect("reads as the runner's own type");
    Msg::Commands(ID.to_string(), Some(Box::new(commands)))
}

#[test]
fn a_slash_offers_the_sessions_commands_and_tab_takes_one() {
    let mut model = opened();
    update(&mut model, commands());
    typed(&mut model, "/co");
    let screen = drawn(&model);
    // The two the prefix names, the first under the cursor; what each takes
    // beside its name and what it is at the right.
    assert!(
        screen.contains("│> /compact  [instructions]  Summarise the conversation …│"),
        "{screen}"
    );
    assert!(
        screen.contains("│  /config                              Open the settings│"),
        "{screen}"
    );
    assert!(!screen.contains("/clear"), "{screen}");
    // Down moves to the second, and Tab takes it whole: it takes nothing more.
    key(&mut model, KeyCode::Down);
    key(&mut model, KeyCode::Tab);
    assert_eq!(model.input.text, "/config");
    assert!(model.suggestions().is_empty());
    // Typed on, a command's values are offered, and Tab takes one of them.
    model.input.take();
    typed(&mut model, "/effort m");
    assert!(drawn(&model).contains("│> medium"));
    key(&mut model, KeyCode::Tab);
    assert_eq!(model.input.text, "/effort medium");
    // What is not a command is offered nothing, and Tab types nothing.
    model.input.take();
    typed(&mut model, "hello");
    assert!(model.suggestions().is_empty());
    // An alias finds its command.
    model.input.take();
    typed(&mut model, "/res");
    assert!(drawn(&model).contains("> /clear"));
}

#[test]
fn the_cursor_of_a_full_line_stays_inside_the_box() {
    let mut model = opened();
    // The pane is 58 columns: a two-column prompt, and the cursor's own.
    let width = model.talk_width();
    for typed_so_far in 0..(2 * width) {
        let (lines, (column, line)) = model.input.shown(width);
        assert!(
            2 + column < width,
            "after {typed_so_far} characters the cursor is at column {} of {width}",
            2 + column
        );
        assert!(lines.iter().all(|shown| 2 + shown.chars().count() < width));
        assert!(line < lines.len());
        key(&mut model, KeyCode::Char('x'));
    }
    // And the box grew to hold what was typed.
    assert!(model.bottom_height() >= 2);
}

#[test]
fn what_is_typed_breaks_before_the_word_that_does_not_fit() {
    use console_tui::input::Input;
    let mut input = Input::default();
    // Thirteen columns: a two-column prompt, the cursor's, and ten of text.
    input.insert_str("one two three four");
    let (lines, cursor) = input.shown(13);
    assert_eq!(lines, ["one two", "three four"]);
    assert_eq!(cursor, (10, 1));
    // The cursor inside a word that moved down goes with it.
    for _ in 0..7 {
        input.left();
    }
    assert_eq!(input.shown(13).1, (3, 1));
    // A word longer than a line is cut where the line ends, and a line the
    // person broke stays broken.
    let mut long = Input::default();
    long.insert_str("abcdefghijklmno\nx");
    assert_eq!(long.shown(13).0, ["abcdefghij", "klmno", "x"]);
}

/// Found by use: a space typed at the end of a full line began the next line,
/// which then started one column in. It hangs at the end of its line, and the
/// cursor waits at the start of the next.
#[test]
fn a_space_at_the_end_of_a_line_hangs_and_the_next_word_starts_the_next_line() {
    use console_tui::input::Input;
    let mut input = Input::default();
    // Ten columns of text, as above: the line is full when the space comes.
    input.insert_str("abcd efghi ");
    assert_eq!(
        input.shown(13),
        (vec!["abcd efghi".to_string(), String::new()], (0, 1))
    );
    input.insert_str("j");
    assert_eq!(
        input.shown(13),
        (vec!["abcd efghi".to_string(), "j".to_string()], (1, 1))
    );
    // Before the hanging space, the cursor stands in the line's free column.
    input.left();
    input.left();
    assert_eq!(input.shown(13).1, (10, 0));
    // More spaces hang with it, and nothing starts the next line one column in.
    let mut spaces = Input::default();
    spaces.insert_str("abcd efghi   klm");
    assert_eq!(spaces.shown(13).0, ["abcd efghi", "klm"]);
}

/// Found in review: with the pane scrolled back, each thing the session said
/// slid the text under the reader.
#[test]
fn somebody_reading_back_keeps_their_place_while_more_is_said() {
    let mut model = opened();
    for n in 0..30 {
        update(
            &mut model,
            said(
                n + 1,
                json!({"at": NOON, "kind": "prompt", "text": format!("message {n}")}),
            ),
        );
    }
    update(&mut model, Msg::Stream(ID.to_string(), Streamed::CaughtUp));
    key(&mut model, KeyCode::PageUp);
    let before = drawn(&model);
    let top = |screen: &str| screen.lines().nth(1).map(str::to_string);
    update(
        &mut model,
        said(
            40,
            json!({"at": NOON, "kind": "text", "text": "one\n\ntwo\n\nthree"}),
        ),
    );
    let after = drawn(&model);
    assert_eq!(top(&before), top(&after));
    // Said so on the rule, with how much there now is below.
    assert!(after.contains("more "), "{after}");
    // At the end, the pane follows what is said.
    for _ in 0..20 {
        key(&mut model, KeyCode::PageDown);
    }
    update(
        &mut model,
        said(41, json!({"at": NOON, "kind": "text", "text": " and four"})),
    );
    assert!(drawn(&model).contains("three and four"));
}

/// The messages written and not yet in the conversation, as the runner says them.
fn waiting(seq: u64, messages: Value) -> Msg {
    said(
        seq,
        json!({"at": NOON, "kind": "messages", "taken": 1, "messages": messages}),
    )
}

#[test]
fn up_takes_back_a_message_not_yet_read_and_puts_it_before_what_is_typed() {
    let mut model = opened();
    exchange(&mut model);
    update(
        &mut model,
        waiting(
            20,
            json!([
                {"id": "m1", "text": "rename the branch", "at": NOON, "stands": "unread"},
                {"id": "m2", "text": "/compact", "at": NOON, "stands": "held"},
                {"id": "m3", "text": "on its way", "at": NOON, "stands": "read"},
            ]),
        ),
    );
    assert!(drawn(&model).contains("held for the turn's end · ↑ takes it back"));
    typed(&mut model, "and then");
    // The newest that can be taken back; pressed again, the one before, not
    // the first a second time.
    assert_eq!(
        key(&mut model, KeyCode::Up).cmds,
        [Cmd::TakeBack {
            session: ID.to_string(),
            id: "m2".to_string(),
            text: "/compact".to_string(),
        }]
    );
    assert!(matches!(
        &key(&mut model, KeyCode::Up).cmds[..],
        [Cmd::TakeBack { id, .. }] if id == "m1"
    ));
    update(
        &mut model,
        Msg::TakenBack {
            session: ID.to_string(),
            id: "m2".to_string(),
            text: "/compact".to_string(),
            outcome: Ok(()),
        },
    );
    assert_eq!(model.input.text, "/compact\n\nand then");
    assert_eq!(model.input.at, "/compact".len());
    assert!(!drawn(&model).contains("held for the turn's end"));
    // Read before the runner could take it back: the box is as it was.
    update(
        &mut model,
        Msg::TakenBack {
            session: ID.to_string(),
            id: "m1".to_string(),
            text: "rename the branch".to_string(),
            outcome: Err("the session has read it".to_string()),
        },
    );
    assert_eq!(model.input.text, "/compact\n\nand then");
    assert!(drawn(&model).ends_with(" not taken back: the session has read it"));
    assert!(model.talk().expect("open").taking.is_none());
}

#[test]
fn up_and_down_go_through_what_was_said_reading_earlier_pages_for_more() {
    let mut model = opened();
    update(
        &mut model,
        said(1, json!({"kind": "joined", "earlier": 40, "from": 5000})),
    );
    for (n, text) in ["one", "two", "three"].into_iter().enumerate() {
        update(
            &mut model,
            said(
                n as u64 + 2,
                json!({"at": NOON, "kind": "prompt", "text": text}),
            ),
        );
    }
    update(&mut model, Msg::Stream(ID.to_string(), Streamed::CaughtUp));
    typed(&mut model, "half a thought");
    let up = |model: &mut Model| {
        let step = key(model, KeyCode::Up);
        (model.input.text.clone(), step.cmds)
    };
    assert_eq!(up(&mut model), ("three".to_string(), vec![]));
    assert_eq!(up(&mut model), ("two".to_string(), vec![]));
    assert_eq!(up(&mut model), ("one".to_string(), vec![]));
    // What is held has run out: the page before is asked for, once.
    let earlier = Cmd::Earlier {
        session: ID.to_string(),
        before: 5000,
    };
    assert_eq!(up(&mut model), ("one".to_string(), vec![earlier]));
    assert_eq!(up(&mut model), ("one".to_string(), vec![]));
    let page = Page {
        events: vec![timed(
            json!({"at": NOON - 60_000, "kind": "prompt", "text": "zero"}),
        )],
        from: 0,
    };
    update(&mut model, Msg::Earlier(ID.to_string(), Ok(page)));
    assert_eq!(up(&mut model), ("zero".to_string(), vec![]));
    // At the start of the conversation there is nothing further.
    assert_eq!(up(&mut model), ("zero".to_string(), vec![]));
    // Down comes forward, and past the newest gives back what was typed.
    for expected in ["one", "two", "three", "half a thought", "half a thought"] {
        assert!(key(&mut model, KeyCode::Down).cmds.is_empty());
        assert_eq!(model.input.text, expected);
    }
    // Sent, the next Up starts again from the newest.
    key(&mut model, KeyCode::Enter);
    assert_eq!(up(&mut model).0, "three");
}

/// Found by use: after a paste the cursor stood a column past the text. A
/// terminal pastes a line break as a carriage return, which the box counted
/// as a column and the terminal drew as nothing.
#[test]
fn a_paste_breaks_lines_where_the_terminal_sent_returns() {
    let mut model = opened();
    update(
        &mut model,
        Msg::Paste("first\r\nsecond\rthird\tend\u{7}".to_string()),
    );
    assert_eq!(model.input.text, "first\nsecond\nthird    end");
    let (lines, cursor) = model.input.shown(60);
    assert_eq!(lines, ["first", "second", "third    end"]);
    assert_eq!(cursor, ("third    end".len(), 2));
    // Where the cursor stands is right after the last character drawn.
    update(&mut model, Msg::Paste("hello\r".to_string()));
    let (lines, cursor) = model.input.shown(60);
    assert_eq!(lines.last().map(String::as_str), Some(""));
    assert_eq!(cursor, (0, 3));
}
