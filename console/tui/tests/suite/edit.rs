//! The parts with rules of their own: the line being typed, what a command's
//! hint offers, and the cases of the fold a conversation rarely shows.

use chrono::FixedOffset;
use console::protocol::Timed;
use console_tui::completion::choices_in;
use console_tui::input::Input;
use console_tui::lines::diff;
use console_tui::transcript::{Entry, Zone, fold, pending};
use serde_json::{Value, json};

fn typed(text: &str) -> Input {
    let mut input = Input::default();
    input.insert_str(text);
    input
}

#[test]
fn the_line_is_edited_at_the_cursor_a_character_at_a_time() {
    let mut input = typed("héllo wörld");
    // Left over a character of two bytes, and one taken out each side.
    for _ in 0..4 {
        input.left();
    }
    input.backspace();
    input.delete();
    assert_eq!(input.text, "héllo rld");
    input.insert('W');
    assert_eq!(input.text, "héllo Wrld");
    // Neither end is gone past.
    for _ in 0..40 {
        input.left();
    }
    input.backspace();
    for _ in 0..40 {
        input.right();
    }
    input.delete();
    assert_eq!(input.text, "héllo Wrld");
}

#[test]
fn a_word_and_a_line_are_deleted_back_from_the_cursor() {
    let mut input = typed("one two  ");
    input.delete_word();
    assert_eq!(input.text, "one ");
    input.delete_word();
    assert_eq!(input.text, "");
    // Only the line the cursor is on, and only what is before it.
    let mut input = typed("first\nsecond line");
    input.left();
    input.delete_line();
    assert_eq!(input.text, "first\ne");
    // Home and End keep to that line too.
    let mut input = typed("first\nsecond");
    input.home();
    input.insert('>');
    input.end();
    input.insert('<');
    assert_eq!(input.text, "first\n>second<");
    assert_eq!(input.take(), "first\n>second<");
    assert!(input.is_empty());
}

#[test]
fn a_hint_offers_the_choices_it_lists_and_no_placeholder() {
    let offered = |hint: &str| choices_in(hint);
    assert_eq!(offered("<low|medium|high>"), ["low", "medium", "high"]);
    assert_eq!(offered("[on|off]"), ["on", "off"]);
    // A nested argument keeps its keyword; a placeholder is no choice.
    assert_eq!(
        offered("[enable|disable [<server>|all]]"),
        ["enable", "disable"]
    );
    assert_eq!(offered("[<name>|list]"), ["list"]);
    for none in ["<tokens>", "[name]", "key=value", "", "<a|b"] {
        assert!(offered(none).is_empty(), "{none}");
    }
}

fn folded(events: &[Value]) -> Vec<Entry> {
    let zone = Zone::Fixed(FixedOffset::east_opt(0).expect("an offset"));
    let mut entries = Vec::new();
    for event in events {
        let timed: Timed = serde_json::from_value(event.clone()).expect("reads");
        fold(&mut entries, timed, zone);
    }
    entries
}

fn tools(entries: &[Entry]) -> Vec<&console_tui::transcript::Tool> {
    entries
        .iter()
        .filter_map(|entry| match entry {
            Entry::Tool(tool) => Some(tool.as_ref()),
            _ => None,
        })
        .collect()
}

#[test]
fn an_ask_joins_the_call_it_is_about_and_one_about_none_stands_alone() {
    let bash = json!({"kind": "bash", "command": "ls"});
    let entries = folded(&[
        json!({"kind": "tool", "id": "t1", "name": "Bash", "does": bash}),
        json!({"kind": "ask", "id": "a1", "call": "t1", "tool": "Bash", "does": bash}),
        json!({"kind": "ask", "id": "a2", "tool": "Bash", "does": bash}),
    ]);
    let calls = tools(&entries);
    assert_eq!(calls.len(), 2, "one call with its ask, one ask alone");
    assert_eq!(calls[0].call.as_deref(), Some("t1"));
    assert_eq!(calls[1].call, None);
    // The oldest unanswered is the one to answer; answered, the next is.
    assert_eq!(
        pending(&entries)
            .and_then(|tool| tool.ask.as_ref())
            .map(|ask| ask.id.as_str()),
        Some("a1")
    );
    let entries = folded(&[
        json!({"kind": "ask", "id": "a1", "tool": "Bash", "does": bash}),
        json!({"kind": "answered", "id": "a1", "allowed": false}),
    ]);
    assert!(pending(&entries).is_none());
    assert_eq!(
        tools(&entries)[0].ask.as_ref().and_then(|ask| ask.allowed),
        Some(false)
    );
}

#[test]
fn a_call_cut_off_by_a_restart_is_marked_and_a_late_result_unmarks_it() {
    let bash = json!({"kind": "bash", "command": "make"});
    let mut events = vec![
        json!({"kind": "tool", "id": "t1", "name": "Bash", "does": bash}),
        json!({"kind": "joined", "earlier": 1, "from": 0, "restarted": true}),
    ];
    assert!(tools(&folded(&events))[0].unrecorded);
    events
        .push(json!({"kind": "tool_result", "id": "t1", "ok": true, "detail": "", "image": false}));
    let entries = folded(&events);
    assert!(!tools(&entries)[0].unrecorded);
    assert_eq!(tools(&entries)[0].ok, Some(true));
}

#[test]
fn a_call_sent_twice_is_one_call_and_what_it_changes_is_counted() {
    let edit =
        json!({"kind": "edit", "path": "/r/a", "before": "x", "after": "y", "everywhere": false});
    let hunk = json!({"path": "/r/a", "before": "x\n", "after": "y\n"});
    let entries = folded(&[
        json!({"kind": "tool", "id": "t1", "name": "Edit", "does": edit}),
        json!({"kind": "tool", "id": "t1", "name": "Edit", "does": edit}),
        json!({"kind": "edited", "call": "t1", "hunks": [hunk, hunk]}),
        json!({"kind": "diverged", "call": "t1", "paths": ["/r/a"]}),
    ]);
    let calls = tools(&entries);
    assert_eq!(calls.len(), 1);
    assert_eq!((calls[0].hunks, calls[0].diverged), (2, true));
}

#[test]
fn a_long_diff_is_cut_and_says_how_much_more_there_is() {
    let before: String = (0..10).map(|n| format!("old {n}\n")).collect();
    let after: String = (0..10).map(|n| format!("new {n}\n")).collect();
    let lines: Vec<String> = diff(&before, &after, 40, 6)
        .iter()
        .map(|line| line.to_string())
        .collect();
    assert_eq!(lines.len(), 7);
    assert_eq!(lines[0], "  - old 0");
    assert_eq!(lines[6], "  … 14 more lines");
    // The same text changes nothing.
    assert!(diff("same\n", "same\n", 40, 6).is_empty());
}
