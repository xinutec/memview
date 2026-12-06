//! What is written and not sent: the box is the open conversation's draft, as
//! the runner and the phone hold it, and what is typed here merges with what
//! is typed there.

use base64::Engine as _;
use console::api::Overview;
use console::drafts::DraftDoc;
use console_tui::draft::{Draft, difference};
use console_tui::model::Model;
use console_tui::msg::{Cmd, Msg, Step, Streamed};
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use serde_json::json;

const NOW: u64 = 1_796_385_600_000;
const A: &str = "aaaaaaaa-0000-0000";
const B: &str = "bbbbbbbb-0000-0000";

fn update(model: &mut Model, msg: Msg) -> Step {
    let step = console_tui::update::update(model, msg);
    model.arrange();
    step
}

fn key(model: &mut Model, code: KeyCode) -> Step {
    update(model, Msg::Key(KeyEvent::new(code, KeyModifiers::NONE)))
}

fn control(model: &mut Model, c: char) -> Step {
    update(
        model,
        Msg::Key(KeyEvent::new(KeyCode::Char(c), KeyModifiers::CONTROL)),
    )
}

fn typed(model: &mut Model, text: &str) {
    for c in text.chars() {
        key(model, KeyCode::Char(c));
    }
}

/// Two sessions listed, the first open with the keys on it.
fn opened() -> Model {
    let session = |id: &str, name: &str, touched: u64| {
        json!({
            "id": id, "taken": 1, "dir": format!("/Users/me/Code/{name}"),
            "started": 1_796_000_000, "touched": touched, "alive": true,
            "working": false, "interactions": 3, "cost_usd": 0.5, "name": name,
            "waiting": 0, "unread": 0,
        })
    };
    let overview: Overview = serde_json::from_value(json!({
        "dirs": [], "repos": [], "gists": {}, "drafts": {}, "unreached": [],
        "tasks": {"sessions": {}, "elsewhere": []},
        "sessions": [session(A, "first", NOW), session(B, "second", NOW - 60_000)],
    }))
    .expect("reads as the runner's own type");
    let mut model = Model::default();
    update(&mut model, Msg::Resized(90, 16));
    update(&mut model, Msg::Tick(NOW));
    update(&mut model, Msg::Listed(Ok(Box::new(overview))));
    key(&mut model, KeyCode::Enter);
    assert_eq!(model.open.as_deref(), Some(A));
    model
}

/// What the runner sends for a draft: its whole document.
fn sent(id: &str, draft: &Draft) -> DraftDoc {
    DraftDoc {
        ulid: id.to_string(),
        update: base64::engine::general_purpose::STANDARD.encode(draft.state()),
        text: draft.text(),
        at: NOW,
        rev: 1,
    }
}

fn holding(text: &str) -> Draft {
    let mut draft = Draft::default();
    draft.write(text);
    draft
}

/// What a tick pushes, each session's document read back as text.
fn pushed(model: &mut Model) -> Vec<(String, String)> {
    let step = update(model, Msg::Tick(NOW + 2000));
    let Some(Cmd::SyncDrafts { push, .. }) = step
        .cmds
        .iter()
        .find(|cmd| matches!(cmd, Cmd::SyncDrafts { .. }))
    else {
        panic!("a tick did not sync drafts: {:?}", step.cmds);
    };
    push.iter()
        .map(|(id, state)| {
            let mut draft = Draft::default();
            assert!(draft.merge(state), "{id}: not a document");
            (id.clone(), draft.text())
        })
        .collect()
}

#[test]
fn the_box_is_the_open_conversations_draft_and_each_keeps_its_own() {
    let mut model = opened();
    update(
        &mut model,
        Msg::Drafted {
            documents: vec![sent(A, &holding("started on the phone"))],
            checkpoint: 7,
        },
    );
    assert_eq!(model.input.text, "started on the phone");
    assert_eq!(model.drafts_since, 7);
    control(&mut model, 'n');
    assert_eq!(model.open.as_deref(), Some(B));
    assert_eq!(model.input.text, "");
    typed(&mut model, "for the second");
    control(&mut model, 'p');
    assert_eq!(model.input.text, "started on the phone");
    control(&mut model, 'n');
    assert_eq!(model.input.text, "for the second");
}

#[test]
fn what_is_typed_goes_on_the_next_tick_and_once() {
    let mut model = opened();
    typed(&mut model, "hi");
    assert_eq!(pushed(&mut model), [(A.to_string(), "hi".to_string())]);
    assert_eq!(pushed(&mut model), []);
}

#[test]
fn typing_here_and_on_the_phone_at_once_keeps_both() {
    let mut model = opened();
    let base = holding("ab");
    update(
        &mut model,
        Msg::Drafted {
            documents: vec![sent(A, &base)],
            checkpoint: 1,
        },
    );
    // The phone adds at the end while this box adds in the middle.
    let mut phone = Draft::default();
    phone.merge(&base.state());
    phone.write("abY");
    key(&mut model, KeyCode::Left);
    key(&mut model, KeyCode::Char('X'));
    update(
        &mut model,
        Msg::Drafted {
            documents: vec![sent(A, &phone)],
            checkpoint: 2,
        },
    );
    assert_eq!(model.input.text, "aXbY");
    // The cursor stays after what was typed here.
    assert_eq!(model.input.at, 2);
    assert_eq!(pushed(&mut model), [(A.to_string(), "aXbY".to_string())]);
}

#[test]
fn sending_empties_the_draft_and_a_failed_round_sends_again() {
    let mut model = opened();
    typed(&mut model, "ship it");
    key(&mut model, KeyCode::Enter);
    let unsent = pushed(&mut model);
    assert_eq!(unsent, [(A.to_string(), String::new())]);
    // The runner could not be reached: the draft goes on the next round.
    update(
        &mut model,
        Msg::DraftsFailed {
            unsent: vec![A.to_string()],
            why: "connection refused".to_string(),
        },
    );
    assert_eq!(
        model.said.as_deref(),
        Some("draft not saved: connection refused")
    );
    assert_eq!(pushed(&mut model), [(A.to_string(), String::new())]);
}

#[test]
fn a_note_on_a_question_is_not_the_draft() {
    let mut model = opened();
    typed(&mut model, "half a message");
    let ask = json!({"at": NOW, "kind": "ask", "id": "a4", "tool": "AskUserQuestion",
        "does": {"kind": "question", "questions": [
            {"question": "Which fix?", "header": "Fix", "multiSelect": false,
             "options": [{"label": "Small", "description": ""}]}]}});
    let stream = |event: serde_json::Value| {
        Msg::Stream(
            A.to_string(),
            Streamed::Event {
                seq: Some(1),
                timed: Box::new(serde_json::from_value(event).expect("reads")),
            },
        )
    };
    update(&mut model, stream(ask));
    key(&mut model, KeyCode::Tab);
    typed(&mut model, "neither");
    assert_eq!(model.drafts[A].text(), "half a message");
    // Kept as the answer's note, the box is the draft again.
    key(&mut model, KeyCode::Enter);
    assert_eq!(model.input.text, "half a message");

    // Settled elsewhere while a note is being written: the same.
    let mut model = opened();
    typed(&mut model, "half a message");
    let ask = json!({"at": NOW, "kind": "ask", "id": "a5", "tool": "AskUserQuestion",
        "does": {"kind": "question", "questions": [
            {"question": "Which fix?", "header": "Fix", "multiSelect": false,
             "options": [{"label": "Small", "description": ""}]}]}});
    update(&mut model, stream(ask));
    key(&mut model, KeyCode::Tab);
    typed(&mut model, "neither");
    update(
        &mut model,
        stream(json!({"at": NOW, "kind": "answered", "id": "a5", "allowed": true})),
    );
    assert_eq!(model.input.text, "half a message");
    assert_eq!(model.drafts[A].text(), "half a message");
}

#[test]
fn a_change_is_the_one_span_between_two_texts_on_character_boundaries() {
    assert_eq!(difference("hello", "help"), (3, 2, "p"));
    assert_eq!(difference("abc", "abc"), (3, 0, ""));
    assert_eq!(difference("", "new"), (0, 0, "new"));
    assert_eq!(difference("aXa", "aa"), (1, 1, ""));
    // A character is never cut in two.
    assert_eq!(difference("café", "cafe"), (3, 2, "e"));
    assert_eq!(difference("a🙂b", "a🙃b"), (1, 4, "🙃"));
}

/// Against a runner: what is pushed here and what the phone pushed meanwhile
/// come back as one text.
#[tokio::test]
async fn a_round_against_the_runner_merges_with_the_phone() {
    use console::config::Config;
    use console::roster::Roster;
    use console::session::Spawn;
    use std::sync::Arc;
    let dir = std::env::temp_dir().join(format!("tui-drafts-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).expect("dir");
    let roster = Arc::new(Roster::new(Config {
        bind: "127.0.0.1:0".to_string(),
        desk: "127.0.0.1:0".to_string(),
        tls: None,
        dirs: vec![dir.clone()],
        spawn: Spawn {
            binary: "false".to_string(),
            model: None,
            name: None,
            permission_mode: None,
        },
        static_dir: None,
        usage_url: None,
        gists: dir.join("gists.json"),
        modes: dir.join("modes.json"),
        drafts: dir.join("drafts.json"),
        reach: dir.join("unreached.json"),
        tunnel: None,
    }));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind");
    let desk = listener.local_addr().expect("addr").to_string();
    tokio::spawn(async move {
        let _ = axum::serve(listener, console::api::router(roster)).await;
    });
    let http = console_tui::client::http();

    // Both start from what the runner holds; the phone pushes its edit first.
    let base = holding("ab");
    let (_, first) =
        console_tui::client::sync_drafts(&http, &desk, 0, &[(A.to_string(), base.state())], NOW)
            .await
            .expect("a round");
    let mut phone = Draft::default();
    phone.merge(&base.state());
    phone.write("abY");
    console_tui::client::sync_drafts(&http, &desk, 0, &[(A.to_string(), phone.state())], NOW)
        .await
        .expect("the phone's round");
    let mut here = Draft::default();
    here.merge(&base.state());
    here.write("aXb");
    let (documents, checkpoint) = console_tui::client::sync_drafts(
        &http,
        &desk,
        first,
        &[(A.to_string(), here.state())],
        NOW,
    )
    .await
    .expect("this round");
    assert!(checkpoint > first);
    let texts: Vec<&str> = documents.iter().map(|one| one.text.as_str()).collect();
    assert!(texts.iter().all(|text| *text == "aXbY"), "{texts:?}");
}
