//! What the console can read out of a real turn.
//!
//! The fixture is a genuine capture from CLI 2.1.220 (one prompt, one reply,
//! home paths scrubbed), not a hand-written approximation of one — the whole
//! risk in this module is believing the protocol has a shape it does not.

use console::protocol::{Event, read};

const TURN: &str = include_str!("../fixtures/turn.jsonl");

fn events() -> Vec<Event> {
    TURN.lines().flat_map(read).collect()
}

#[test]
fn a_real_turn_reads_end_to_end() {
    let seen = events();

    // The session announced itself…
    assert!(
        matches!(seen.first(), Some(Event::Started { cwd, tools, .. }) if cwd == "/tmp/probe" && *tools > 0),
        "first event should be the session starting, got {:?}",
        seen.first()
    );
    // …the prompt came back…
    assert!(
        seen.iter()
            .any(|e| matches!(e, Event::Prompt { text, .. } if text.contains("hello"))),
        "the replayed prompt should be surfaced"
    );
    // …and the turn ended with what it cost.
    assert!(
        matches!(seen.last(), Some(Event::Turn { turns, cost_usd, .. }) if *turns == 1 && *cost_usd > 0.0),
        "last event should be the finished turn, got {:?}",
        seen.last()
    );
}

#[test]
fn the_reply_is_assembled_from_the_deltas_and_not_doubled() {
    // The same text arrives twice on the wire — streamed as deltas and repeated
    // in the completed message. Taking both would show the answer twice.
    let text: String = events()
        .iter()
        .filter_map(|e| match e {
            Event::Text { text } => Some(text.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(text.trim(), "hello", "assembled reply, from deltas only");
}

#[test]
fn the_rate_limit_window_is_a_status_and_not_a_percentage() {
    // Worth pinning: the design assumed the percentages had to come from the
    // statusLine hook, and this event is what the stream actually offers.
    let limits: Vec<_> = events()
        .into_iter()
        .filter_map(|e| match e {
            Event::Limit { window, status, .. } => Some((window, status)),
            _ => None,
        })
        .collect();
    assert_eq!(
        limits,
        vec![(
            "five_hour".to_string(),
            console::protocol::Allowance::Allowed
        )]
    );
}

#[test]
fn lines_it_does_not_know_are_survivable() {
    // The CLI grows message types between releases, and meeting one must not be
    // fatal — this is the property that keeps the console working across an
    // upgrade nobody told us about.
    assert!(read("{\"type\":\"something_new_in_2.2\",\"payload\":{}}").is_empty());
    assert!(read("not json at all").is_empty());
    assert!(read("").is_empty());
}

/// A recorded transcript is the same vocabulary read the other way round.
mod recorded {
    use console::protocol::{Event, read_recorded};

    #[test]
    fn assistant_text_survives_because_a_file_has_no_deltas() {
        // The trap: the live reader drops text from the completed message, since
        // the deltas already carried it. A transcript has only completed
        // messages, so the same rule there yields tool calls and silence.
        let line = r#"{"type":"assistant","message":{"role":"assistant","content":[{"type":"text","text":"the answer"}]}}"#;
        assert!(matches!(
            read_recorded(line).as_slice(),
            [Event::Text { text }] if text == "the answer"
        ));
    }

    #[test]
    fn a_user_line_whose_content_is_a_bare_string_is_not_lost() {
        // Both shapes are in every transcript on this machine. Declared as a list
        // alone, this one becomes an empty list rather than an error — a turn
        // that silently vanishes.
        let line = r#"{"type":"user","message":{"role":"user","content":"do the thing"}}"#;
        assert!(matches!(
            read_recorded(line).as_slice(),
            [Event::Prompt { text, .. }] if text == "do the thing"
        ));
    }

    #[test]
    fn a_tool_call_and_its_result_both_come_back() {
        let call = r#"{"type":"assistant","message":{"role":"assistant","content":[{"type":"tool_use","id":"t1","name":"Bash","input":{"command":"ls"}}]}}"#;
        let result = r#"{"type":"user","message":{"role":"user","content":[{"type":"tool_result","tool_use_id":"t1","is_error":false}]}}"#;
        assert!(matches!(
            read_recorded(call).as_slice(),
            [Event::Tool { .. }]
        ));
        assert!(matches!(
            read_recorded(result).as_slice(),
            [Event::ToolResult { ok: true, .. }]
        ));
    }

    #[test]
    fn a_slash_command_comes_back_as_the_command_that_was_typed() {
        // The CLI expands a slash command locally, so what reaches the transcript
        // is a wrapper and not the words. Reading it back as the typed command is
        // what tells the console the session has READ the message — without it
        // nothing ever answers the write, and the marker saying so stays up for
        // ever.
        //
        // The args are part of it: `/loop check eval output` and `/loop` are two
        // different messages, and only the whole of it matches what was sent.
        for (wrapper, typed) in [
            (
                "<command-name>/compact</command-name>\n            <command-message>compact</command-message>\n            <command-args></command-args>",
                "/compact",
            ),
            (
                "<command-name>/loop</command-name>\n<command-message>loop</command-message>\n<command-args>check eval output</command-args>",
                "/loop check eval output",
            ),
            // Measured: 95 of them in this machine's transcripts open with the
            // message rather than the name, and carry no args element at all.
            (
                "<command-message>statusline</command-message>\n<command-name>/statusline</command-name>",
                "/statusline",
            ),
        ] {
            let line = format!(
                r#"{{"type":"user","message":{{"role":"user","content":{}}}}}"#,
                serde_json::to_string(wrapper).expect("a string encodes")
            );
            assert!(
                matches!(read_recorded(&line).as_slice(), [Event::Command { text }] if text == typed),
                "{wrapper} should read as {typed}, got {:?}",
                read_recorded(&line)
            );
        }
    }

    #[test]
    fn what_counts_as_a_command_on_the_way_in() {
        use console::protocol::is_command;
        for text in [
            "/compact",
            "  /compact  ",
            "/loop check eval output",
            "/model:opus",
        ] {
            assert!(is_command(text), "{text}");
        }
        for text in [
            "/home/example/Code/memview is where it lives",
            "/ ",
            "what does /compact do?",
            "",
        ] {
            // A pasted path opens with a slash too, and losing a read receipt on
            // an ordinary message is the failure this rule is shaped to prefer.
            assert!(!is_command(text), "{text}");
        }
    }

    #[test]
    fn a_command_is_not_a_prompt() {
        // Its own variant, so that everything counting what a person said keeps
        // counting what a person said: `past::material` opens a summary with the
        // first prompt, and `/exit` is not what the conversation was about.
        let line = r#"{"type":"user","message":{"role":"user","content":"<command-name>/exit</command-name>"}}"#;
        assert!(!matches!(
            read_recorded(line).as_slice(),
            [Event::Prompt { .. }]
        ));
    }

    #[test]
    fn the_cli_talking_to_itself_is_not_your_message() {
        // A transcript files these as user turns, and replayed as prompts they
        // outnumber the real ones: `Goodbye!` and a system reminder both reading
        // as things the person said.
        for text in [
            "<local-command-stdout>Goodbye!</local-command-stdout>",
            "<local-command-caveat>Caveat: …</local-command-caveat>",
            "<system-reminder>a nudge</system-reminder>",
        ] {
            let line = format!(
                r#"{{"type":"user","message":{{"role":"user","content":"{}"}}}}"#,
                text.replace('"', "'")
            );
            assert!(read_recorded(&line).is_empty(), "{text}");
        }
    }

    #[test]
    fn the_note_beside_a_picture_is_not_your_message() {
        // The harness adds it after every picture it hands the model: in the
        // transcript as `isMeta`, on the stream as `isSynthetic`.
        let note = "[Image: original 824x2300, displayed at 717x2000. Multiply coordinates by 1.15 to map to original image.]";
        let recorded = format!(
            r#"{{"type":"user","isMeta":true,"message":{{"role":"user","content":"{note}"}}}}"#
        );
        let streamed = format!(
            r#"{{"type":"user","isSynthetic":true,"message":{{"role":"user","content":[{{"type":"text","text":"{note}"}}]}}}}"#
        );
        assert!(read_recorded(&recorded).is_empty());
        assert!(console::protocol::read(&streamed).is_empty());
    }

    /// An id says that somebody sent it, which is where the work for them begins.
    #[test]
    fn what_the_cli_writes_in_your_place_has_no_id() {
        let id_under = |mark: &str| {
            let line = format!(
                r#"{{"type":"user","uuid":"u1",{mark}"message":{{"role":"user","content":"This session is being continued"}}}}"#
            );
            let recorded = read_recorded(&line);
            let console::protocol::Output::Events(streamed) = console::protocol::output(&line)
            else {
                panic!("not events");
            };
            assert_eq!(recorded, streamed);
            let [Event::Prompt { id, .. }] = &recorded[..] else {
                panic!("{recorded:?}");
            };
            id.clone()
        };
        assert_eq!(id_under("").as_deref(), Some("u1"));
        for mark in ["isMeta", "isSynthetic", "isCompactSummary"] {
            assert_eq!(id_under(&format!(r#""{mark}":true,"#)), None, "{mark}");
        }
        // Nor what another session said while this one was at work.
        let queued = r#"{"type":"attachment","attachment":{"type":"queued_command","source_uuid":"u1","isMeta":true,"prompt":"<cross-session-message>done"}}"#;
        assert!(matches!(
            &read_recorded(queued)[..],
            [Event::Prompt { id: None, .. }]
        ));
    }

    #[test]
    fn a_message_that_merely_mentions_a_tag_is_still_yours() {
        // Recognised by how they open, not by containing a tag anywhere — asking
        // about `<system-reminder>` is a thing a person does.
        let line = r#"{"type":"user","message":{"role":"user","content":"what is a <system-reminder> for?"}}"#;
        assert!(matches!(
            read_recorded(line).as_slice(),
            [Event::Prompt { .. }]
        ));
    }

    #[test]
    fn the_lines_that_belong_to_the_cli_are_left_alone() {
        // A transcript carries bridge lines, file snapshots and summaries. They
        // are the CLI's bookkeeping, not the conversation.
        for line in [
            r#"{"type":"bridge-session","sessionId":"x","bridgeSessionId":"cse_y"}"#,
            r#"{"type":"file-history-snapshot"}"#,
            r#"{"type":"summary","summary":"a compaction"}"#,
            "not json at all",
        ] {
            assert!(read_recorded(line).is_empty(), "{line}");
        }
    }
}

/// What a tool returned, and when a line says it happened.
///
/// Both were missing from the wire, and both are the sort of absence that reads
/// as a finished feature: a tool call showed a tick and no answer, and a
/// conversation from June looked like it had happened this morning.
mod detail {
    use console::protocol::{Event, read, read_recorded, recorded_at};

    /// A recorded tool result whose content is a bare string — 98.4% of them.
    fn result(content: &str, error: bool) -> String {
        format!(
            r#"{{"type":"user","message":{{"role":"user","content":[{{"type":"tool_result","tool_use_id":"t1","is_error":{error},"content":{}}}]}}}}"#,
            serde_json::to_string(content).expect("json")
        )
    }

    #[test]
    fn a_tool_result_carries_what_it_said() {
        let line = result("3 matches in src/main.rs", false);
        assert!(matches!(
            read_recorded(&line).as_slice(),
            [Event::ToolResult { id, ok, detail, cut, image: false, .. }]
                if id == "t1" && *ok && detail == "3 matches in src/main.rs" && cut.is_none()
        ));
    }

    #[test]
    fn a_failure_carries_its_reason_and_not_just_its_verdict() {
        // The case this matters most for: `ok: false` and nothing else is a
        // session that stopped for a reason nobody can read.
        let line = result("Permission denied", true);
        assert!(matches!(
            read_recorded(&line).as_slice(),
            [Event::ToolResult { ok, detail, .. }] if !*ok && detail == "Permission denied"
        ));
    }

    #[test]
    fn the_live_reader_carries_it_too() {
        // Two readers, one vocabulary. A result that is legible replayed and
        // opaque live would be worse than either alone.
        let line = result("done", false);
        assert!(matches!(
            read(&line).as_slice(),
            [Event::ToolResult { detail, .. }] if detail == "done"
        ));
    }

    #[test]
    fn a_long_result_is_cut_and_admits_it() {
        let whole = "x".repeat(9000);
        let line = result(&whole, false);
        let seen = read_recorded(&line);
        let [Event::ToolResult { detail, cut, .. }] = seen.as_slice() else {
            panic!("expected one tool result");
        };
        assert_eq!(detail.chars().count(), 2000);
        assert_eq!(*cut, Some(9000), "a snippet has to say what it is part of");
    }

    #[test]
    fn a_cut_never_lands_inside_a_character() {
        // Every transcript here has some. Cut by bytes, the tail of the snippet
        // is not text at all, and it is the *client* that then fails to render.
        let whole = "é".repeat(3000);
        let line = result(&whole, false);
        let seen = read_recorded(&line);
        let [Event::ToolResult { detail, cut, .. }] = seen.as_slice() else {
            panic!("expected one tool result");
        };
        assert_eq!(detail.chars().count(), 2000);
        assert_eq!(*cut, Some(3000));
        assert!(detail.ends_with('é'));
    }

    #[test]
    fn a_result_that_is_a_list_of_blocks_reads_as_well_as_one_that_is_a_string() {
        // 1.6% of them, and they hold the images.
        let line = r#"{"type":"user","message":{"role":"user","content":[{"type":"tool_result","tool_use_id":"t1","content":[{"type":"text","text":"a page"},{"type":"image","source":{}}]}]}}"#;
        assert!(matches!(
            read_recorded(line).as_slice(),
            [Event::ToolResult { detail, .. }] if detail == "a page\n[an image]"
        ));
    }

    #[test]
    fn a_picture_says_so_rather_than_showing_nothing() {
        // Rendered as an empty result it is indistinguishable from a tool that
        // did nothing, and there is no way to tell those apart on screen.
        let line = r#"{"type":"user","message":{"role":"user","content":[{"type":"tool_result","tool_use_id":"t1","content":[{"type":"image","source":{}}]}]}}"#;
        assert!(matches!(
            read_recorded(line).as_slice(),
            [Event::ToolResult { detail, image: true, .. }] if detail == "[an image]"
        ));
    }

    #[test]
    fn a_result_in_words_is_not_a_picture() {
        let line = r#"{"type":"user","message":{"role":"user","content":[{"type":"tool_result","tool_use_id":"t1","content":"a page"}]}}"#;
        assert!(matches!(
            read_recorded(line).as_slice(),
            [Event::ToolResult { image: false, .. }]
        ));
    }

    #[test]
    fn a_result_with_nothing_in_it_stays_empty() {
        // Not every tool answers in words. An empty string serialises away, so
        // the client is told nothing rather than told "".
        let line = r#"{"type":"user","message":{"role":"user","content":[{"type":"tool_result","tool_use_id":"t1"}]}}"#;
        assert!(matches!(
            read_recorded(line).as_slice(),
            [Event::ToolResult { detail, cut, .. }] if detail.is_empty() && cut.is_none()
        ));
    }

    #[test]
    fn a_line_says_when_it_happened() {
        let line = r#"{"type":"user","timestamp":"2026-08-03T10:04:00.000Z","message":{"role":"user","content":"hello"}}"#;
        assert_eq!(recorded_at(line), Some(1_785_751_440_000));
    }

    #[test]
    fn a_line_that_does_not_say_is_not_guessed_at() {
        // Stamping it with the clock would date a conversation from June today,
        // which is worse than showing no time at all.
        for line in [
            r#"{"type":"user","message":{"role":"user","content":"hello"}}"#,
            r#"{"type":"user","timestamp":"the other day","message":{"role":"user","content":"x"}}"#,
            "not json at all",
        ] {
            assert_eq!(recorded_at(line), None, "{line}");
        }
    }
}

#[test]
fn a_task_notification_is_not_something_the_person_said() {
    // The harness files these as user messages, in the same place a typed
    // instruction lands — so unfiltered they render as though the user had said
    // them, which is how the console got a wall of XML in the transcript.
    let line = r#"{"type":"user","message":{"role":"user","content":[{"type":"text","text":"[SYSTEM NOTIFICATION]\n<task-notification>\n<task-id>b74zci1hw</task-id>\n<tool-use-id>toolu_011Cnk</tool-use-id>\n<status>completed</status>\n</task-notification>"}]}}"#;
    assert!(matches!(
        read(line).as_slice(),
        [Event::Background { tool: Some(tool), task: None, status }]
            if tool == "toolu_011Cnk" && *status == Some(console::protocol::Ended::Completed)
    ));
}

#[test]
fn a_notification_that_names_neither_the_call_nor_an_ending_names_nothing() {
    // A task id alone is not enough. It identifies work, but says nothing about
    // whether that work is over — and the shape below is overwhelmingly a
    // monitor still reporting. Not usable, and it must not become a prompt
    // either.
    let line = r#"{"type":"user","message":{"role":"user","content":[{"type":"text","text":"<task-notification>\n<task-id>b1</task-id>\n</task-notification>"}]}}"#;
    assert!(read(line).is_empty(), "neither an event nor a prompt");
}

#[test]
fn a_monitors_timeout_is_an_ending_that_can_only_name_its_task() {
    // Verbatim. A monitor's three ordinary endings — `stream ended`, `script
    // failed`, `stopped` — all carry a `<tool-use-id>` and close through the
    // branch above. A timeout carries none, and must still end the count.
    let line = r#"{"type":"user","message":{"role":"user","content":[{"type":"text","text":"<task-notification>\n<task-id>b9drzo2f6</task-id>\n<summary>Monitor event: \"fleet bump progress, per repo\"</summary>\n<event>[Monitor timed out — re-arm if needed.]</event>\n</task-notification>"}]}}"#;
    assert!(
        matches!(
            read(line).as_slice(),
            [Event::Background { tool: None, task: Some(task), .. }] if task == "b9drzo2f6"
        ),
        "got {:?}",
        read(line)
    );
}

#[test]
fn a_monitor_that_expired_is_an_ending_in_its_newer_words() {
    // Verbatim, from utterance (2026-09-27): the CLI now says "expired", and the
    // console kept the monitor on the strip for an hour after it had gone.
    let line = r#"{"type":"user","message":{"role":"user","content":[{"type":"text","text":"<task-notification>\n<task-id>b1sq24h3h</task-id>\n<summary>Monitor event: \"Wait for the commit job PID to exit\"</summary>\n<event>[Monitor expired after 5m with no events delivered. Re-arm it if you still need the watch — and widen the filter if silence was unexpected.]</event>\n</task-notification>"}]}}"#;
    assert!(
        matches!(
            read(line).as_slice(),
            [Event::Background { tool: None, task: Some(task), .. }] if task == "b1sq24h3h"
        ),
        "got {:?}",
        read(line)
    );
}

#[test]
fn a_monitor_that_expired_after_reporting_is_an_ending() {
    // Verbatim. A monitor that delivered events says so in shorter words,
    // without the advice to widen the filter.
    for (task, event) in [
        (
            "b2ib6ix9q",
            "[Monitor expired after 30m with 5 events delivered. Re-arm it if you still need the watch.]",
        ),
        (
            "br0kou18u",
            "[Monitor expired after 1m with 1 event delivered. Re-arm it if you still need the watch.]",
        ),
    ] {
        let line = format!(
            r#"{{"type":"user","message":{{"role":"user","content":[{{"type":"text","text":"<task-notification>\n<task-id>{task}</task-id>\n<summary>Monitor event: \"weight search progress and exit\"</summary>\n<event>{event}</event>\n</task-notification>"}}]}}}}"#
        );
        assert!(
            matches!(
                read(&line).as_slice(),
                [Event::Background { tool: None, task: Some(ended), .. }] if ended == task
            ),
            "{event}: got {:?}",
            read(&line)
        );
    }
}

#[test]
fn a_monitor_reporting_is_not_a_monitor_ending() {
    // The reason the ending is matched on its words and not on the absence
    // of a call. Every line a monitor emits arrives as a notification of the
    // same shape — 3,114 of them on this machine against 68 timeouts — so
    // "names no call, therefore finished" would have closed the fleet-bump
    // monitor at 13:18:12 on its first line of output rather than at 14:06:32,
    // which is a worse lie than the one it replaced and in the same direction
    // as showing nothing running.
    for (what, event) in [
        (
            "its ordinary output",
            "=== coach: frontend/package.json ===",
        ),
        // A payload is arbitrary text, and the phrase is only the harness's by
        // convention. This session's own grep for the timeout line printed it,
        // and a monitor watching that output would have ended itself — the
        // defect `detached` learned the hard way, where reading about the thing
        // counted as doing it.
        (
            "output that quotes the timeout line",
            "  68 [Monitor timed out — re-arm if needed.]",
        ),
        (
            "output that quotes the expiry line",
            "2 [Monitor expired after N with no events delivered. Re-arm it if you still need the watch — and widen the filter if silence was unexpected.]",
        ),
        (
            "an expiry line with something that is not a duration in it",
            "[Monitor expired after a while with no events delivered. Re-arm it if you still need the watch — and widen the filter if silence was unexpected.]",
        ),
        (
            "an expiry line with something that is not a count in it",
            "[Monitor expired after 30m with some events delivered. Re-arm it if you still need the watch.]",
        ),
        (
            "an expiry line whose advice does not fit what was delivered",
            "[Monitor expired after 30m with 5 events delivered. Re-arm it if you still need the watch — and widen the filter if silence was unexpected.]",
        ),
    ] {
        let line = format!(
            r#"{{"type":"user","message":{{"role":"user","content":[{{"type":"text","text":"<task-notification>\n<task-id>b9drzo2f6</task-id>\n<summary>Monitor event: \"fleet bump progress\"</summary>\n<event>{event}</event>\n</task-notification>"}}]}}}}"#
        );
        assert!(read(&line).is_empty(), "{what}");
    }
}

#[test]
fn a_greeting_about_inherited_work_is_not_an_ending() {
    // Four on this machine, and they arrive when a session is resumed. It says
    // work exists, which is the opposite of saying it is over.
    let line = r#"{"type":"user","message":{"role":"user","content":[{"type":"text","text":"<task-notification>\n<task-id>bq1</task-id>\n<summary>2 background shell command task(s) from the previous session</summary>\n</task-notification>"}]}}"#;
    assert!(read(line).is_empty(), "an inheritance, not an ending");
}

#[test]
fn a_message_that_merely_mentions_a_notification_is_still_a_prompt() {
    // Verbatim from this project's own compact summary, which described the
    // shape of a notification and was swallowed whole for it — so the one
    // message that says what a conversation had been doing never appeared.
    //
    // Also the compact summary's own shape: a plain string where every other
    // user turn carries blocks.
    let line = r#"{"type":"user","message":{"role":"user","content":"the harness's own word for a detached command, a subagent and a monitor is \"background task\" — each gets a task id and reports via `<task-notification>` carrying `<tool-use-id>`."}}"#;
    assert!(matches!(
        read(line).as_slice(),
        [Event::Prompt { text, .. }] if text.contains("background task")
    ));
}

#[test]
fn the_same_words_in_two_blocks_were_delivered_twice_and_are_shown_once() {
    // Verbatim from a real `health` transcript: the same words reached the CLI
    // twice inside a millisecond and were recorded as one
    // message of two identical blocks. Read per block it showed a question asked
    // twice that was asked once.
    let line = r#"{"type":"user","message":{"role":"user","content":[{"text":"What's next?","type":"text"},{"text":"What's next?","type":"text"}]}}"#;
    assert!(matches!(
        read(line).as_slice(),
        [Event::Prompt { text, .. }] if text == "What's next?"
    ));
}

#[test]
fn two_messages_the_cli_handed_over_together_stay_two_messages() {
    // Verbatim from a `recall` transcript. Both were typed on the phone while
    // the session was working, minutes apart, and the CLI delivered everything
    // queued as one message with a block each.
    //
    // Joining them is not merely a mangled bubble. A prompt is the read
    // receipt that clears a waiting message, matched on the words — so a joined
    // echo answers neither, and both sit marked "waiting to be read" while the
    // session replies to them.
    let line = r#"{"type":"user","message":{"role":"user","content":[{"text":"Sorry, turned back on at 8:50","type":"text"},{"text":"7:50 UTC","type":"text"}]}}"#;
    assert!(
        matches!(
            read(line).as_slice(),
            [Event::Prompt { text: first, .. }, Event::Prompt { text: second, .. }]
                if first == "Sorry, turned back on at 8:50" && second == "7:50 UTC"
        ),
        "{:?}",
        read(line)
    );
}

#[test]
fn a_repeat_is_only_folded_into_the_message_right_before_it() {
    // Three blocks, the outer two the same: that is one message said, another
    // said, and the first said again — not a delivery duplicate of anything
    // adjacent. Folding on the last entry rather than on anything seen keeps the
    // third.
    let line = r#"{"type":"user","message":{"role":"user","content":[{"text":"ping","type":"text"},{"text":"still there?","type":"text"},{"text":"ping","type":"text"}]}}"#;
    assert_eq!(
        read(line)
            .iter()
            .filter(|e| matches!(e, Event::Prompt { .. }))
            .count(),
        3
    );
}

#[test]
fn an_ordinary_message_is_still_a_prompt() {
    let line = r#"{"type":"user","message":{"role":"user","content":[{"type":"text","text":"do the thing"}]}}"#;
    assert!(
        matches!(read(line).as_slice(), [Event::Prompt { text, .. }] if text == "do the thing")
    );
}

#[test]
fn context_is_read_per_message_rather_than_per_turn() {
    // The result line's `usage` is the SUM over every request a turn made, so
    // a long turn reports more tokens than the window holds — 1.6M against 1M,
    // seen on the phone. The per-message usage is the context as it stood.
    let line = r#"{"type":"assistant","message":{"role":"assistant","usage":{"input_tokens":2,"cache_creation_input_tokens":1272,"cache_read_input_tokens":546967,"output_tokens":244},"content":[{"type":"text","text":"hello"}]}}"#;
    assert!(
        read(line)
            .iter()
            .any(|e| matches!(e, Event::Context { tokens } if *tokens == 548_241)),
        "the prompt is input + cache creation + cache read: {:?}",
        read(line)
    );
}

#[test]
fn a_message_that_says_nothing_about_tokens_reports_no_context() {
    let line = r#"{"type":"assistant","message":{"role":"assistant","content":[{"type":"text","text":"hi"}]}}"#;
    assert!(
        !read(line)
            .iter()
            .any(|e| matches!(e, Event::Context { .. }))
    );
}

#[test]
fn the_window_is_declared_on_the_result_line_and_nowhere_else() {
    // Only the result line says how big the window is; how full it is comes per
    // message. Both halves are needed and they arrive from different lines.
    let line = r#"{"type":"result","subtype":"success","total_cost_usd":1.0,"num_turns":1,"duration_ms":5,"modelUsage":{"claude-opus-5":{"contextWindow":1000000}}}"#;
    assert!(matches!(
        read(line).as_slice(),
        [Event::Turn {
            window: Some(1_000_000),
            ..
        }]
    ));
}

#[test]
fn a_replayed_transcript_carries_the_context_too() {
    // A session that has just been resumed or carried across an upgrade should
    // know how full it is straight away, from the counts in the transcript.
    let line = r#"{"type":"assistant","message":{"role":"assistant","usage":{"input_tokens":2,"cache_creation_input_tokens":1272,"cache_read_input_tokens":546967,"output_tokens":244},"content":[{"type":"text","text":"hello"}]}}"#;
    let events = console::protocol::read_recorded(line);
    assert!(
        events
            .iter()
            .any(|e| matches!(e, Event::Context { tokens } if *tokens == 548_241)),
        "{events:?}"
    );
    assert!(
        events.iter().any(|e| matches!(e, Event::Text { .. })),
        "and the words too"
    );
}

/// A `get_usage` control response, in the shape 2.1.221's own schema declares.
const USAGE_REPLY: &str = r#"{"type":"control_response","response":{"request_id":"usage-x","subtype":"success","response":{"rate_limits":{"five_hour":{"utilization":31.5,"resets_at":"2026-08-04T23:00:00Z"},"seven_day":{"utilization":66,"resets_at":"2026-08-07T02:00:00Z"},"seven_day_opus":null}}}}"#;

#[test]
fn the_usage_reply_gives_up_both_windows() {
    let mut found = console::protocol::usage_reply(USAGE_REPLY)
        .expect("rate limits")
        .windows;
    found.sort_by(|a, b| a.0.cmp(&b.0));
    // A percentage on the wire, a fraction here — one place multiplies, so
    // nothing downstream has to know which it was given.
    assert_eq!(
        found[0],
        ("five_hour".to_string(), Some(0.315), Some(1785884400))
    );
    assert_eq!(
        found[1],
        ("seven_day".to_string(), Some(0.66), Some(1786068000))
    );
    // A window the plan does not have is not a window at zero.
    assert_eq!(found.len(), 2);
}

/// The same reply as CLI 2.1.226 gives it, trimmed to the rate limits.
///
/// Copied from a live answer, not composed here. Every fixed
/// model key is `null` and the one live scope is in the `model_scoped` array —
/// which is the whole reason this shape had to be read rather than assumed.
const SCOPED_REPLY: &str = r#"{"type":"control_response","response":{"request_id":"usage-x","subtype":"success","response":{"rate_limits":{"five_hour":{"utilization":62,"resets_at":"2026-08-12T18:19:59.060276+00:00"},"seven_day":{"utilization":87,"resets_at":"2026-08-14T01:59:59.060301+00:00"},"seven_day_opus":null,"seven_day_sonnet":null,"model_scoped":[{"display_name":"Fable","utilization":6,"resets_at":"2026-08-14T01:59:59.060589+00:00"}]}}}}"#;

#[test]
fn a_models_own_allowance_is_read_out_of_the_array_it_lives_in() {
    // `model_scoped` is an ARRAY beside an object of windows, so the loop that
    // reads a `utilization` off each value steps over it in silence — which is
    // how the Fable window went unnoticed while sitting in every reply.
    let mut found = console::protocol::usage_reply(SCOPED_REPLY)
        .expect("rate limits")
        .windows;
    found.sort_by(|a, b| a.0.cmp(&b.0));
    assert_eq!(found.len(), 3, "{found:?}");
    // Named by the model, prefixed so it cannot collide with a CLI window name.
    assert_eq!(found[0].0, "five_hour");
    // 1786672799 is 2026-08-14T01:59:59Z — the week's own reset, which is what a
    // weekly-scoped window turns over with.
    assert_eq!(
        found[1],
        ("model:Fable".to_string(), Some(0.06), Some(1786672799))
    );
    assert_eq!(found[2].0, "seven_day");
}

#[test]
fn a_model_scope_with_no_name_is_dropped_rather_than_guessed_at() {
    // The name is the whole of what tells these windows apart, so a bar labelled
    // after a guess is worse than one that is not drawn. The plan's own windows
    // in the same reply are unaffected.
    let nameless = r#"{"type":"control_response","response":{"response":{"rate_limits":{"five_hour":{"utilization":62,"resets_at":"2026-08-12T18:19:59Z"},"model_scoped":[{"utilization":6},{"display_name":"Fable","utilization":6}]}}}}"#;
    let mut found = console::protocol::usage_reply(nameless)
        .expect("rate limits")
        .windows;
    found.sort_by(|a, b| a.0.cmp(&b.0));
    assert_eq!(found.len(), 2, "{found:?}");
    assert_eq!(found[0].0, "five_hour");
    assert_eq!(found[1].0, "model:Fable");
    // And a scope list that is not a list at all yields no windows rather than a
    // misread one — the CLI calls this shape experimental.
    let moved = r#"{"type":"control_response","response":{"response":{"rate_limits":{"model_scoped":{"Fable":{"utilization":6}}}}}}"#;
    assert!(console::protocol::usage_reply(moved).is_none());
}

#[test]
fn an_ordinary_line_is_not_a_usage_reply() {
    // Every line of a conversation passes this on its way to being read, so it
    // has to say no to nearly all of them.
    assert!(console::protocol::usage_reply(r#"{"type":"assistant","message":{}}"#).is_none());
    assert!(console::protocol::usage_reply("not json at all").is_none());
}

#[test]
fn a_response_whose_shape_has_moved_yields_nothing() {
    // The CLI calls `get_usage` experimental and says the shape may change.
    // When it does, the console must fall back to the dashboard rather than
    // report a window it has misread.
    let moved = r#"{"type":"control_response","response":{"response":{"rateLimits":{"five_hour":{"utilization":31.5}}}}}"#;
    assert!(console::protocol::usage_reply(moved).is_none());
    // And a window with no figure in it is not a window at zero.
    let empty = r#"{"type":"control_response","response":{"response":{"rate_limits":{"five_hour":{"resets_at":"2026-08-04T23:00:00Z"}}}}}"#;
    assert!(console::protocol::usage_reply(empty).is_none());
}

/// A fetched reply for an account with no five-hour window, as CLI 2.1.237 gave
/// it, trimmed to the windows.
const NO_FIVE_HOUR: &str = r#"{"type":"control_response","response":{"request_id":"usage-x","subtype":"success","response":{"rate_limits":{"five_hour":null,"seven_day":{"utilization":47,"resets_at":"2026-11-13T02:00:00.426716+00:00"},"seven_day_opus":null,"tangelo":null,"limits":[]}}}}"#;

#[test]
fn a_plan_window_given_as_null_is_heard_as_absent() {
    let reply = console::protocol::usage_reply(NO_FIVE_HOUR).expect("rate limits");
    let mut found = reply.windows;
    found.sort_by(|a, b| a.0.cmp(&b.0));
    // Heard, so it displaces the figure the account had before; the other nulls
    // are no window the console shows.
    assert_eq!(
        found,
        [
            ("five_hour".to_string(), None, None),
            ("seven_day".to_string(), Some(0.47), Some(1794535200)),
        ]
    );
}

#[test]
fn a_reply_says_whether_it_lists_the_models() {
    // Only a listing can say a model's window is gone; a reply without one says
    // nothing about the models.
    let listed = console::protocol::usage_reply(SCOPED_REPLY).expect("rate limits");
    assert!(listed.models_listed);
    let unlisted = console::protocol::usage_reply(NO_FIVE_HOUR).expect("rate limits");
    assert!(!unlisted.models_listed);
}

/// What `running` makes of `tool`'s answer saying `said`, its structured copy
/// `output`, as a line on the stream carries both.
fn left(tool: &str, said: &str, output: &str) -> console::protocol::Running {
    let line = format!(
        r#"{{"type":"user","message":{{"role":"user","content":[{{"tool_use_id":"toolu_bg","type":"tool_result","content":{}}}]}},"tool_use_result":{output}}}"#,
        serde_json::to_string(said).expect("json")
    );
    let events = read(&line);
    let [event @ Event::ToolResult { .. }] = events.as_slice() else {
        panic!("not one result: {events:?}");
    };
    console::protocol::running(event, Some(tool))
}

#[test]
fn every_way_a_tool_says_it_left_something_running() {
    // Read off the structured answer beside the words. Checked against the
    // sentences read before, over every transcript on this machine: the same
    // task id on every launch those found — commands asked to detach or moved
    // there at their timeout, monitors, agents, workflows — and more they
    // missed, commands moved at their timeout after printing, whose answers
    // open with the printing.
    // The task id is the name a kill speaks, and the only one it speaks.
    use console::protocol::Running;
    for (what, tool, task, said, output) in [
        (
            "a shell command asked to detach",
            "Bash",
            "bh0ynhbpb",
            "Command running in background with ID: bh0ynhbpb. Output is being written to /tmp/x",
            r#"{"stdout":"","stderr":"","interrupted":false,"isImage":false,"noOutputExpected":false,"backgroundTaskId":"bh0ynhbpb"}"#,
        ),
        (
            // Its input says `run_in_background: false`, because that is what was
            // asked for; and it had printed before it was moved.
            "a shell command moved there for outliving its timeout",
            "Bash",
            "bc0edib5w",
            "feas=100\nCommand did not complete within its 600s timeout and was moved to the background (ID: bc0edib5w).",
            r#"{"interrupted":false,"isImage":false,"noOutputExpected":false,"backgroundTaskId":"bc0edib5w","timedOutAfterMs":600000}"#,
        ),
        (
            "a subagent, which detaches unless told not to",
            "Agent",
            "a57ea009199806c73",
            "Async agent launched successfully.",
            r#"{"isAsync":true,"status":"async_launched","agentId":"a57ea009199806c73","description":"probe"}"#,
        ),
        (
            "a workflow, which always runs in the background",
            "Workflow",
            "wpzk9pgqb",
            "Workflow launched in background. Task ID: wpzk9pgqb",
            r#"{"taskId":"wpzk9pgqb"}"#,
        ),
    ] {
        assert_eq!(
            left(tool, said, output),
            Running::Began {
                tool: "toolu_bg".to_string(),
                task: Some(task.to_string()),
                expires_in: None,
            },
            "{what}"
        );
    }
}

#[test]
fn a_shape_another_tool_shares_is_not_a_launch() {
    // The to-do tool answers with a `taskId`, as a monitor does. Read by shape
    // alone, every to-do tick would have been work left running, and a count
    // that never came down.
    use console::protocol::Running;
    for (what, tool, said, output) in [
        (
            "a to-do item updated",
            "TaskUpdate",
            "Updated task #1 status",
            r#"{"success":true,"taskId":"1","updatedFields":["status"],"statusChange":{"from":"pending","to":"in_progress"}}"#,
        ),
        (
            "a file read back that quotes a launch",
            "Read",
            "   537\t        \"Command running in background with ID:\",",
            r#"{"type":"text","file":{"filePath":"/a","content":"x"}}"#,
        ),
        (
            "an agent that ran to the end in the foreground",
            "Agent",
            "ok",
            r#"{"status":"completed","agentId":"a1","content":[]}"#,
        ),
        (
            "an ordinary command",
            "Bash",
            "done",
            r#"{"stdout":"done","stderr":"","interrupted":false}"#,
        ),
    ] {
        assert_eq!(left(tool, said, output), Running::Quiet, "{what}");
    }
}

#[test]
fn a_kill_is_the_ending_that_announces_nothing() {
    // The only ending with no notification behind it in a transcript. Stopping
    // a task answers on the *stopping* call, and the call that started the work
    // — the one the count is keyed by — is never heard from again. Named by task
    // for the same reason: the kill has only that name to give.
    assert_eq!(
        left(
            "TaskStop",
            r#"{"message":"Successfully stopped task: bavgljfuo (sleep 120)","task_id":"bavgljfuo"}"#,
            r#"{"message":"Successfully stopped task: bavgljfuo (sleep 120)","task_id":"bavgljfuo","task_type":"local_bash","command":"sleep 120"}"#,
        ),
        console::protocol::Running::Killed("bavgljfuo".to_string())
    );
}

#[test]
fn the_harness_notification_is_what_closes_one() {
    // Named by the call that started it, which is why the two are matched by id
    // rather than by order — background work finishes out of order by nature.
    assert_eq!(
        console::protocol::running(
            &Event::Background {
                tool: Some("toolu_bg".to_string()),
                task: None,
                status: Some(console::protocol::Ended::Completed),
            },
            None,
        ),
        console::protocol::Running::Ended(console::protocol::Named::Call("toolu_bg".to_string()))
    );
}

#[test]
fn an_ending_that_knows_only_the_task_says_so_rather_than_guessing() {
    // The two id spaces are not interchangeable and the type says which.
    // `state.background` is keyed by the call, so an ending naming one is a
    // removal and an ending naming a task is a search. Written as a fallback —
    // try it as a call, then as a task — this would pass today on the shapes of
    // `toolu_…` and `b…`, and break in silence the day either changes.
    assert_eq!(
        console::protocol::running(
            &Event::Background {
                tool: None,
                task: Some("b9drzo2f6".to_string()),
                status: None,
            },
            None,
        ),
        console::protocol::Running::Ended(console::protocol::Named::Task("b9drzo2f6".to_string()))
    );
}

#[test]
fn a_new_turn_does_not_forget_what_is_still_running() {
    // An init line is not a new process — it opens every turn. Measured on
    // this console's own stream, where the order reads
    // `turn → started → busy → prompt`: the CLI announces itself again each time
    // it is spoken to, and the session, its cost and its context all carry on.
    //
    // Read as a restart it emptied the count on the next message, which is
    // precisely when somebody wants it — a commit was in the gate for eight
    // minutes and the card said nothing was running. The restart case this used
    // to guard is already covered by `Joined`, which is pushed after the replay
    // and clears whatever the transcript's own history put there.
    assert_eq!(
        console::protocol::running(
            &Event::Started {
                model: "claude-opus-5".to_string(),
                cwd: "/home/example/Code".to_string(),
                tools: 1,
            },
            None,
        ),
        console::protocol::Running::Quiet
    );
}

#[test]
fn the_seed_boundary_forgets_what_the_transcript_replayed() {
    // Measured on `health`: five tasks reported running, every one from that
    // afternoon, the newest gone nine hours, the session with no children at
    // all. A replayed transcript is full of calls that were backgrounded once —
    // history, not now. `Joined` is pushed after the replay for exactly this.
    assert_eq!(
        console::protocol::running(
            &Event::Joined {
                earlier: 400,
                from: 12_345,
                // A pickup, which is the only thing that pushes a `Joined` into the
                // log — a reader's copy is synthesised on the wire and never reaches
                // this. See `Event::Joined::restarted`.
                restarted: true,
            },
            None,
        ),
        console::protocol::Running::Gone
    );
}

/// What a slash command's answer does on the live wire.
///
/// Every slash command's output was silently dropped, not only `/tasks`.
/// A command runs locally and answers as one complete `assistant` message with
/// no deltas before it, and the live reader keeps only tool calls from a
/// completed message — a rule that is right for generated text and wrong for the
/// one case that has none.
mod synthetic {
    use console::protocol::{Event, read};

    /// Taken from a real `/context` against CLI 2.1.221.
    // `r###`, because the answer is markdown: `"## Context Usage` contains
    // both `"#` and `"##`, which end an `r#` and an `r##` string respectively,
    // in the middle of the fixture.
    const ANSWER: &str = r###"{"type":"assistant","message":{"model":"<synthetic>","role":"assistant","content":[{"type":"text","text":"## Context Usage\n\n**Tokens:** 20.2k / 1m (2%)"}]},"session_id":"s"}"###;

    #[test]
    fn a_command_answer_reaches_the_screen() {
        assert!(
            matches!(read(ANSWER).as_slice(), [Event::Text { text }] if text.contains("Context Usage")),
            "got {:?}",
            read(ANSWER)
        );
    }

    #[test]
    fn an_ordinary_reply_is_still_taken_from_the_deltas_alone() {
        // The rule this preserves: the same text arrives twice on the wire, and
        // taking both shows the answer twice. Only the model field separates the
        // two cases.
        let generated = r#"{"type":"assistant","message":{"model":"claude-opus-5","role":"assistant","content":[{"type":"text","text":"hello"}]},"session_id":"s"}"#;
        assert!(
            !read(generated)
                .iter()
                .any(|e| matches!(e, Event::Text { .. })),
            "got {:?}",
            read(generated)
        );
    }

    #[test]
    fn a_message_with_no_model_at_all_keeps_the_old_behaviour() {
        // Older transcripts and stub lines carry no `model`. Absent is not
        // synthetic — treating it as such would double every reply on the wire.
        let bare = r#"{"type":"assistant","message":{"role":"assistant","content":[{"type":"text","text":"hello"}]},"session_id":"s"}"#;
        assert!(read(bare).is_empty(), "got {:?}", read(bare));
    }
}

#[test]
fn renaming_goes_over_the_control_channel() {
    // The whole reason this exists. `/rename` is INPUT: written to stdin,
    // parked by the CLI when it arrives mid-turn, and released as a prompt
    // (`commandMode: "prompt"`) — so the model reads the words and the name never
    // changes. Measured on a working session, which replied "Noted the rename
    // (CLI-side, nothing for me to do)".
    //
    // A control request is answered whatever the turn is doing: `success` at once
    // two seconds into a running turn, and the
    // transcript gained a `custom-title` line — the first field in the console's
    // own naming chain.
    let line = console::protocol::rename("rename-abc", "tasks");
    let sent: serde_json::Value = serde_json::from_str(&line).expect("valid json");
    assert_eq!(sent["type"], "control_request");
    assert_eq!(sent["request"]["subtype"], "rename_session");
    // `title`, and a string — the CLI's own validation says so in as many words.
    assert_eq!(sent["request"]["title"], "tasks");
    assert!(sent["request"]["title"].is_string());
}

#[test]
fn a_permission_request_says_which_call_it_is_about() {
    // Without this one action draws two widgets. The CLI
    // announces the call and then asks about it, so a client that cannot tell the
    // two events apart from two actions shows a tool row AND a permission card
    // for one Write — and the card, sitting between two calls, breaks the run
    // they would otherwise fold into.
    //
    // Measured on a live session, in this order:
    //   tool  toolu_01E9WgUY8w6dso4ZA43ybzng  Write  {content, file_path}
    //   ask   c8471a53-2b00-4a5e-a8d3-610f6d8c6b07  Write  {the same input}
    let line = r#"{"type":"control_request","request_id":"c8471a53","request":{"subtype":"can_use_tool","tool_name":"Write","tool_use_id":"toolu_01E9WgUY","input":{"file_path":"/tmp/x"},"description":"/tmp/x"}}"#;
    assert!(
        matches!(
            console::protocol::read(line).as_slice(),
            [console::protocol::Event::Ask { id, call, tool, .. }]
                if id == "c8471a53" && call.as_deref() == Some("toolu_01E9WgUY") && tool == "Write"
        ),
        "got {:?}",
        console::protocol::read(line)
    );
}

#[test]
fn a_permission_request_without_a_call_is_still_a_question() {
    // The CLI has three call sites that build this request and one of them omits
    // `tool_use_id` — read out of 2.1.226 rather than assumed. An ask that cannot
    // be attached to a row must still be answerable, or a session blocks for ever
    // on a question nothing draws.
    let line = r#"{"type":"control_request","request_id":"r1","request":{"subtype":"can_use_tool","tool_name":"WebFetch","input":{"host":"example.com"}}}"#;
    assert!(
        matches!(
            console::protocol::read(line).as_slice(),
            [console::protocol::Event::Ask { call, tool, .. }] if call.is_none() && tool == "WebFetch"
        ),
        "got {:?}",
        console::protocol::read(line)
    );
}

/// A background call is named by what the caller wrote about it, not by its id.
///
/// A count alone, *1 background task running*, cannot say which.
#[test]
fn a_call_is_named_by_its_description() {
    let called = strip(
        "Bash",
        &serde_json::json!({ "command": "sleep 600", "description": "Wait for the build" }),
    );
    assert_eq!(called.tool, "Bash");
    // The description, not the command: it is the sentence written for a human.
    assert_eq!(called.label.as_deref(), Some("Wait for the build"));
}

#[test]
fn a_call_without_a_description_falls_back_to_the_work() {
    let called = strip("Bash", &serde_json::json!({ "command": "cargo build" }));
    assert_eq!(called.label.as_deref(), Some("cargo build"));

    let agent = strip("Agent", &serde_json::json!({ "prompt": "find bugs" }));
    assert_eq!(agent.label.as_deref(), Some("find bugs"));
}

/// Nothing is invented. A call whose input carries no readable field gets the
/// tool name alone — better unlabelled than a rendering of its JSON.
#[test]
fn a_call_with_nothing_readable_is_left_unlabelled() {
    let called = strip("Monitor", &serde_json::json!({ "timeout_ms": 1000 }));
    assert_eq!(called.tool, "Monitor");
    assert_eq!(called.label, None);

    // Whitespace is not a label either.
    let blank = strip("Bash", &serde_json::json!({ "description": "   " }));
    assert_eq!(blank.label, None);
}

/// The label is cut, because a real one was several hundred characters of
/// shell. The strip has one line on a 412px phone.
#[test]
fn a_long_label_is_cut_and_flattened() {
    let long = "x".repeat(500);
    let called = strip("Bash", &serde_json::json!({ "command": long }));
    let label = called.label.expect("a label");
    assert!(
        label.chars().count() <= 61,
        "cut to 60 plus the ellipsis: {}",
        label.chars().count()
    );
    assert!(label.ends_with('…'), "the cut is visible: {label}");

    // A heredoc would otherwise take the strip down the page.
    let multi = strip(
        "Bash",
        &serde_json::json!({ "command": "one\n  two\n\tthree" }),
    );
    assert_eq!(multi.label.as_deref(), Some("one two three"));
}

/// The three answers CLI 2.1.226 gives, copied from the probe.
///
/// Not composed here. The success carries the mode it settled on, which is
/// the whole reason the console can confirm rather than assume; and the refusals
/// are the CLI's own words, which name a remedy the console would not have
/// known to give. A throwaway session was sent three `set_permission_mode`
/// requests and these came back.
const MODE_SET: &str = r#"{"type":"control_response","response":{"subtype":"success","request_id":"set-mode-6f7c2f11","response":{"mode":"acceptEdits"}}}"#;
const MODE_REFUSED: &str = r#"{"type":"control_response","response":{"subtype":"error","request_id":"set-mode-6f7c2f11","error":"Cannot set permission mode to bypassPermissions because the session was not launched with --dangerously-skip-permissions"}}"#;
const MODE_UNKNOWN: &str = r#"{"type":"control_response","response":{"subtype":"error","request_id":"set-mode-6f7c2f11","error":"Cannot set permission mode: must be one of acceptEdits, auto, bypassPermissions, default, dontAsk, plan"}}"#;

#[test]
fn a_settled_mode_is_the_one_the_reply_names() {
    // Read out of the answer, not carried over from the request. Taking
    // `subtype == success` as agreement about which mode would read a reply that
    // succeeded at something as the mode asked for.
    assert_eq!(
        console::protocol::mode_reply(MODE_SET),
        Some(console::protocol::ModeReply::Now(
            console::modes::Mode::AcceptEdits
        ))
    );
}

#[test]
fn a_refusal_keeps_the_words_the_cli_used() {
    // They name the cause AND the remedy — the launch flag — which is more than
    // this console knows to say.
    let Some(console::protocol::ModeReply::Refused(why)) =
        console::protocol::mode_reply(MODE_REFUSED)
    else {
        panic!("a refused mode change did not read as a refusal");
    };
    assert!(
        why.contains("--dangerously-skip-permissions"),
        "the remedy was dropped from: {why}"
    );
}

#[test]
fn an_unknown_mode_is_refused_like_any_other() {
    let Some(console::protocol::ModeReply::Refused(why)) =
        console::protocol::mode_reply(MODE_UNKNOWN)
    else {
        panic!("an unknown mode did not read as a refusal");
    };
    assert!(why.contains("must be one of"), "unexpected words: {why}");
}

#[test]
fn another_sessions_answer_is_not_this_ones() {
    // Matched on the request id, unlike the usage reply — this console now asks
    // for more than one thing on this channel, and a `get_usage` answer must not
    // read as a mode nobody asked for.
    let usage = console::protocol::mode_reply(USAGE_REPLY);
    assert_eq!(usage, None, "a usage answer was taken for a mode change");
    let approval = r#"{"type":"control_response","response":{"subtype":"success","request_id":"toolu_1","response":{"behavior":"allow"}}}"#;
    assert_eq!(console::protocol::mode_reply(approval), None);
}

#[test]
fn what_is_not_a_control_response_is_not_a_mode() {
    assert_eq!(console::protocol::mode_reply("{}"), None);
    assert_eq!(console::protocol::mode_reply("not json at all"), None);
    // A control REQUEST going the other way carries the same id and must not be
    // read as its own answer.
    let asked = console::protocol::set_mode("set-mode-6f7c2f11", &console::modes::Mode::Plan);
    assert_eq!(console::protocol::mode_reply(&asked), None);
}

/// A message sent to a BUSY session exists only as a `queued_command`
/// attachment — the CLI writes no `user` line for it. Reported from the
/// phone: messages showed as waiting and then vanished, because a re-seed reads
/// the transcript and the transcript's only record of them produced no event.
#[test]
fn a_message_delivered_to_a_busy_session_is_a_prompt() {
    const LINE: &str = r#"{"type":"attachment","attachment":{"type":"queued_command","commandMode":"prompt","prompt":[{"type":"text","text":"When formatting that is"}]}}"#;
    let spoken: Vec<String> = console::protocol::read(LINE)
        .into_iter()
        .filter_map(|event| match event {
            Event::Prompt { text, .. } => Some(text),
            _ => None,
        })
        .collect();
    assert_eq!(spoken, ["When formatting that is"]);
    // The replay path is the one a re-seed uses, and it is where this was blind.
    let replayed: Vec<String> = console::protocol::read_recorded(LINE)
        .into_iter()
        .filter_map(|event| match event {
            Event::Prompt { text, .. } => Some(text),
            _ => None,
        })
        .collect();
    assert_eq!(replayed, ["When formatting that is"]);
}

/// Only `queued_command`. 54,566 `task_reminder` attachments in the corpus
/// against 21,349 queued messages — reading every attachment as speech would
/// bury the conversation in machinery.
#[test]
fn other_attachments_are_not_things_a_person_said() {
    for kind in ["task_reminder", "hook_success", "edited_text_file", "file"] {
        let line = format!(
            r#"{{"type":"attachment","attachment":{{"type":"{kind}","prompt":[{{"type":"text","text":"noise"}}]}}}}"#
        );
        assert!(
            console::protocol::read(&line).is_empty(),
            "{kind} produced events"
        );
        assert!(
            console::protocol::read_recorded(&line).is_empty(),
            "{kind} produced events on replay"
        );
    }
}

#[test]
fn a_workflow_is_labelled_by_the_name_its_script_declares() {
    let inline = strip(
        "Workflow",
        &serde_json::json!({ "script": "export const meta = {\n  name: 'comment-pass-1721',\n  description: 'Rewrite comments',\n}\nawait agent('x')" }),
    );
    assert_eq!(inline.label.as_deref(), Some("comment-pass-1721"));
    let saved = strip("Workflow", &serde_json::json!({ "name": "deep-research" }));
    assert_eq!(saved.label.as_deref(), Some("deep-research"));
    let resumed = strip(
        "Workflow",
        &serde_json::json!({ "scriptPath": "/p/workflows/scripts/comment-pass-1721-wf_0480c7f6-60f.js" }),
    );
    assert_eq!(resumed.label.as_deref(), Some("comment-pass-1721"));
}

/// The strip's name for a call, read from its raw arguments the way a transcript
/// line arrives.
fn strip(tool: &str, input: &serde_json::Value) -> console::protocol::Called {
    console::protocol::called(tool, &console::call::Call::read(tool, input))
}

#[test]
fn a_mode_the_console_does_not_know_is_kept_by_name() {
    use console::modes::Mode;
    assert_eq!(Mode::named("acceptEdits"), Mode::AcceptEdits);
    assert_eq!(Mode::named("bypassPermissions").name(), "bypassPermissions");
    let new = Mode::named("askTwice");
    assert_eq!(new, Mode::Unknown("askTwice".to_string()));
    assert_eq!(
        serde_json::to_string(&new).expect("json"),
        r#"{"unknown":"askTwice"}"#
    );
    assert_eq!(
        serde_json::to_string(&Mode::DontAsk).expect("json"),
        r#""dontAsk""#
    );
}

/// The reply as the CLI gave it on 2026-09-27, trimmed: the `limits` list and the
/// account's spend beside the windows, which only the usage service knows.
const FETCHED_REPLY: &str = r#"{"type":"control_response","response":{"request_id":"usage-x","subtype":"success","response":{"rate_limits":{"five_hour":{"utilization":3,"resets_at":"2026-09-27T20:09:59.742550+00:00"},"seven_day":{"utilization":0,"resets_at":"2026-10-02T01:59:59.742570+00:00"},"limits":[{"kind":"weekly_all","group":"weekly","percent":0,"resets_at":"2026-10-02T01:59:59.742570+00:00"}],"spend":{"percent":100},"model_scoped":[{"display_name":"Fable","utilization":0,"resets_at":"2026-10-02T02:00:00+00:00"}]}}}}"#;

/// A reply in the fetched shape is a measurement, and one in the header shape is
/// not: the first is what let a reset reach the screen, where every echo that
/// fell had been refused as a stale cache.
#[test]
fn a_reply_the_cli_fetched_is_told_apart_from_an_echo() {
    let fetched = console::protocol::usage_reply(FETCHED_REPLY).expect("rate limits");
    assert!(fetched.fetched);
    assert_eq!(fetched.windows.len(), 3, "{:?}", fetched.windows);
    assert!(
        !console::protocol::usage_reply(SCOPED_REPLY)
            .expect("rate limits")
            .fetched
    );
    assert!(
        !console::protocol::usage_reply(USAGE_REPLY)
            .expect("rate limits")
            .fetched
    );
}

/// Asked every minute of whichever session is idle: without `skip_behaviors`
/// the CLI reads every transcript of the last seven days to answer, gigabytes
/// of them, and the session asked read nothing sent to it meanwhile.
#[test]
fn the_usage_question_asks_for_the_limits_alone() {
    let asked: serde_json::Value =
        serde_json::from_str(&console::protocol::get_usage("usage-x")).expect("json");
    assert_eq!(asked["request"]["subtype"], "get_usage");
    assert_eq!(asked["request"]["skip_behaviors"], true);
}

/// Prompts a session set for later are read off the tools' structured answers,
/// as the stream carries them (2.1.326, 2.1.289) and a transcript keeps them.
#[test]
fn prompts_set_for_later_are_kept_until_they_fire_or_are_dropped() {
    use console::protocol::{Called, Event, GRACE_MS, Schedule, WAKEUP, read, read_recorded};
    const DAY: i64 = 86_400_000;
    let at = local(2026, 12, 9, 22, 12);
    // A user line answering call `call` with `said`, carrying `output`.
    let line = |call: &str, said: &str, output: &str, key: &str| {
        format!(
            r#"{{"type":"user","message":{{"role":"user","content":[{{"tool_use_id":"{call}","type":"tool_result","content":{}}}]}},"{key}":{output}}}"#,
            serde_json::to_string(said).expect("json")
        )
    };
    let answer =
        |held: &mut Schedule, tool: &str, label: Option<&str>, events: Vec<Event>, at: i64| {
            let [
                Event::ToolResult {
                    ok, detail, effect, ..
                },
            ] = events.as_slice()
            else {
                panic!("not one tool result: {events:?}");
            };
            let call = Called {
                tool: tool.to_string(),
                label: label.map(str::to_string),
                task: None,
            };
            held.answered(&call, *ok, effect.as_ref(), detail, at);
        };
    let ids = |held: &Schedule, now: i64| -> Vec<String> {
        held.pending(now).into_iter().map(|job| job.id).collect()
    };
    let mut held = Schedule::default();

    // 2.1.326 says when it fires, its own offset included.
    let live = line(
        "t1",
        "Scheduled one-shot task 133cb986 (0 3 1 1 *). Next run: Jan 1 3:00am. Session-only (not written to disk, dies when Claude exits). It will fire once then auto-delete.",
        r#"{"id":"133cb986","humanSchedule":"0 3 1 1 *","recurring":false,"durable":false,"nextFireAt":1798772393236.92}"#,
        "tool_use_result",
    );
    answer(&mut held, "CronCreate", Some("probe only"), read(&live), at);
    // 2.1.289 does not, and the line is read for it; this is the toktok job, as
    // its transcript keeps it.
    let kept = line(
        "t2",
        "Scheduled one-shot task 2a620ad8 (0 4 10 12 *). Session-only (not written to disk, dies when Claude exits). It will fire once then auto-delete.",
        r#"{"id":"2a620ad8","humanSchedule":"0 4 10 12 *","recurring":false,"durable":false}"#,
        "toolUseResult",
    );
    answer(
        &mut held,
        "CronCreate",
        Some("refresh the TokTok image"),
        read_recorded(&kept),
        at,
    );
    let recurring = line(
        "t3",
        "Scheduled recurring job 1e90a79a (*/5 * * * *). Session-only (not written to disk, dies when Claude exits). Auto-expires after 7 days. Use CronDelete to cancel sooner.",
        r#"{"id":"1e90a79a","humanSchedule":"*/5 * * * *","recurring":true,"durable":false}"#,
        "tool_use_result",
    );
    answer(
        &mut held,
        "CronCreate",
        Some("check the deploy"),
        read(&recurring),
        at,
    );
    let wakeup = line(
        "t4",
        "Next wakeup scheduled for 22:37:33 (in 1533s). Nothing more to do this turn.",
        &format!(
            r#"{{"scheduledFor":{},"clampedDelaySeconds":1500,"wasClamped":false}}"#,
            at + 1_533_000
        ),
        "tool_use_result",
    );
    answer(
        &mut held,
        "ScheduleWakeup",
        Some("Check the sweep."),
        read(&wakeup),
        at,
    );

    let jobs = held.pending(at);
    assert_eq!(ids(&held, at), ["133cb986", "1e90a79a", "2a620ad8", WAKEUP]);
    assert_eq!(jobs[0].at, Some(1_798_772_393_237));
    assert_eq!(jobs[0].label.as_deref(), Some("probe only"));
    assert_eq!(jobs[1].at, None, "a recurring job's next time moves on");
    assert_eq!(jobs[1].expires, Some(at + 7 * DAY));
    assert_eq!(jobs[2].at, Some(local(2026, 12, 10, 4, 0)));
    assert_eq!(jobs[3].at, Some(at + 1_533_000));

    // Another tool's structured answer, and a refusal, set nothing.
    let bash = line(
        "t5",
        "ok",
        r#"{"stdout":"ok","stderr":"","interrupted":false}"#,
        "tool_use_result",
    );
    answer(&mut held, "Bash", None, read(&bash), at);
    let refused = r#"{"type":"user","message":{"role":"user","content":[{"tool_use_id":"t6","type":"tool_result","is_error":true,"content":"no"}]}}"#;
    answer(&mut held, "CronCreate", None, read(refused), at);
    // A shape this does not read sets nothing either, and says so in the log.
    let moved = line(
        "t7",
        "Scheduled.",
        r#"{"job":{"id":"ffffffff"}}"#,
        "tool_use_result",
    );
    answer(&mut held, "CronCreate", None, read(&moved), at);
    assert_eq!(ids(&held, at).len(), 4);

    // Whatever fires once is past once its time is, give or take: its firing
    // is not on the stream.
    let woken = at + 1_533_000 + GRACE_MS;
    assert_eq!(ids(&held, woken - 1).len(), 4);
    assert_eq!(ids(&held, woken).len(), 3);
    let four = local(2026, 12, 10, 4, 0) + GRACE_MS;
    assert_eq!(ids(&held, four), ["133cb986", "1e90a79a"]);

    // Cancelling takes a job off; one that ended a loop takes its wakeup too.
    answer(&mut held, "ScheduleWakeup", None, read(&wakeup), at);
    let cancelled = line(
        "t8",
        "Cancelled job 1e90a79a.",
        r#"{"id":"1e90a79a","endedLoopWakeup":true}"#,
        "tool_use_result",
    );
    answer(&mut held, "CronDelete", None, read(&cancelled), at);
    assert_eq!(ids(&held, at), ["133cb986", "2a620ad8"]);
    // A loop asked to stop leaves no wakeup, whatever it answers.
    answer(&mut held, "ScheduleWakeup", None, read(&wakeup), at);
    answer(&mut held, "ScheduleWakeup", None, read(&bash), at);
    assert_eq!(ids(&held, at), ["133cb986", "2a620ad8"]);
}

/// A cron line read in local time: the first minute after the moment given.
#[test]
fn a_cron_line_matches_its_next_minute_in_local_time() {
    use console::protocol::next_match;
    let at = local(2026, 12, 9, 22, 12);
    // Pinned: next year, if this year's has gone.
    assert_eq!(
        next_match("0 4 10 12 *", at),
        Some(local(2026, 12, 10, 4, 0))
    );
    assert_eq!(next_match("0 4 9 12 *", at), Some(local(2027, 12, 9, 4, 0)));
    // Never the minute it was set in.
    assert_eq!(
        next_match("12 22 9 12 *", at),
        Some(local(2027, 12, 9, 22, 12))
    );
    // Steps, ranges and lists.
    assert_eq!(
        next_match("*/15 * * * *", at),
        Some(local(2026, 12, 9, 22, 15))
    );
    assert_eq!(
        next_match("5,50 9-17 * * *", at),
        Some(local(2026, 12, 10, 9, 5))
    );
    // Days of the week, 7 Sunday as well as 0: 9 December 2026 is a Wednesday.
    assert_eq!(next_match("0 9 * * 7", at), Some(local(2026, 12, 13, 9, 0)));
    assert_eq!(
        next_match("0 9 * * 1-5", at),
        Some(local(2026, 12, 10, 9, 0))
    );
    // Day of month and of week both given: either will do.
    assert_eq!(
        next_match("0 9 25 * 0", at),
        Some(local(2026, 12, 13, 9, 0))
    );
    // What is not a five-field line of numbers is not guessed at.
    for unread in [
        "every 5 minutes",
        "0 4 10 12",
        "61 * * * *",
        "0 4 * JAN *",
        "*/0 * * * *",
    ] {
        assert_eq!(next_match(unread, at), None, "{unread}");
    }
    // A date that never comes matches nothing.
    assert_eq!(next_match("0 0 31 2 *", at), None);
}

/// A local wall-clock minute, as epoch milliseconds.
fn local(year: i32, month: u32, day: u32, hour: u32, minute: u32) -> i64 {
    use chrono::TimeZone;
    chrono::Local
        .with_ymd_and_hms(year, month, day, hour, minute, 0)
        .earliest()
        .expect("a minute that exists")
        .timestamp_millis()
}

/// Which calls were asked to leave their work running, from what they were
/// given: the runner says so in its log when such a call's answer is not read
/// as having done it.
#[test]
fn a_call_asked_to_run_in_the_background_is_marked_so() {
    use console::protocol::{Event, read};
    let asked = |name: &str, input: &str| -> bool {
        let line = format!(
            r#"{{"type":"assistant","message":{{"role":"assistant","content":[{{"type":"tool_use","id":"t1","name":"{name}","input":{input}}}]}}}}"#
        );
        let events = read(&line);
        let Some(Event::Tool { detaches, .. }) =
            events.iter().find(|e| matches!(e, Event::Tool { .. }))
        else {
            panic!("no call in {events:?}");
        };
        *detaches
    };
    assert!(asked(
        "Bash",
        r#"{"command":"sleep 3","run_in_background":true}"#
    ));
    assert!(asked(
        "Agent",
        r#"{"prompt":"look","run_in_background":true}"#
    ));
    // An agent is in the background unless told otherwise.
    assert!(asked("Agent", r#"{"prompt":"look"}"#));
    assert!(!asked(
        "Agent",
        r#"{"prompt":"look","run_in_background":false}"#
    ));
    // No foreground form.
    assert!(asked("Monitor", r#"{"command":"tail -f log"}"#));
    assert!(asked("Workflow", r#"{"script":"x"}"#));
    // In the foreground, or only quoting the flag.
    assert!(!asked("Bash", r#"{"command":"sleep 3"}"#));
    assert!(!asked(
        "Bash",
        r#"{"command":"sleep 3","run_in_background":false}"#
    ));
    assert!(!asked(
        "Read",
        r#"{"file_path":"/a","run_in_background":"true"}"#
    ));
}

/// A monitor says when it will end at the latest, and that deadline is kept: it
/// is what ends the work when the closing notice never comes.
#[test]
fn a_monitor_declares_its_deadline_unless_it_is_persistent() {
    for (output, ms) in [
        (
            r#"{"taskId":"b3wdnyznc","timeoutMs":30000,"persistent":false}"#,
            Some(30_000),
        ),
        (
            r#"{"taskId":"b2ib6ix9q","timeoutMs":1800000}"#,
            Some(1_800_000),
        ),
        (
            r#"{"taskId":"bq1","timeoutMs":3600000,"persistent":true}"#,
            None,
        ),
    ] {
        assert!(
            matches!(
                left("Monitor", "Monitor started (task …).", output),
                console::protocol::Running::Began { expires_in, .. } if expires_in == ms
            ),
            "{output}"
        );
    }
}

/// A lapsed sign-in, as the CLI says it: a synthetic assistant message whose
/// `error` names it. Read off the field, not the words, which differ by cause —
/// a bad token reads "Failed to authenticate", an expired login "Login expired".
mod signed_out {
    use console::protocol::{Event, read, read_recorded};

    /// Live, from `claude -p --output-format stream-json` with an invalid token.
    const LIVE: &str = r#"{"type":"assistant","message":{"model":"<synthetic>","role":"assistant","content":[{"type":"text","text":"Failed to authenticate. API Error: 401 OAuth access token is invalid."}],"usage":{"input_tokens":0,"cache_creation_input_tokens":0,"cache_read_input_tokens":0,"output_tokens":0}},"error":"authentication_failed","is_api_error_message":true}"#;

    /// Recorded, from a transcript the day a login expired.
    const RECORDED: &str = r#"{"type":"assistant","error":"authentication_failed","isApiErrorMessage":true,"message":{"model":"<synthetic>","role":"assistant","content":[{"type":"text","text":"Login expired · Please run /login"}],"usage":{"input_tokens":0,"cache_creation_input_tokens":0,"cache_read_input_tokens":0,"output_tokens":0}}}"#;

    #[test]
    fn the_live_stream_says_so_after_the_words() {
        let events = read(LIVE);
        assert!(
            matches!(events.last(), Some(Event::SignedOut)),
            "{events:?}"
        );
        assert!(
            events.iter().any(
                |e| matches!(e, Event::Text { text } if text.starts_with("Failed to authenticate"))
            ),
            "the words still reach the transcript: {events:?}"
        );
    }

    #[test]
    fn a_transcript_says_so_too() {
        let events = read_recorded(RECORDED);
        assert!(
            matches!(events.last(), Some(Event::SignedOut)),
            "{events:?}"
        );
    }

    #[test]
    fn another_api_error_is_not_a_lapsed_sign_in() {
        let limited = LIVE.replace("authentication_failed", "rate_limit");
        assert!(!read(&limited).iter().any(|e| matches!(e, Event::SignedOut)));
        let answered = r#"{"type":"assistant","message":{"role":"assistant","content":[{"type":"text","text":"fine"}]}}"#;
        assert!(
            !read_recorded(answered)
                .iter()
                .any(|e| matches!(e, Event::SignedOut))
        );
    }
}

/// A real `initialize` answer, trimmed to a few commands and the account removed.
const INITIALIZE: &str = include_str!("../fixtures/initialize.json");

#[test]
fn the_initialize_answer_gives_the_commands_with_their_hints_and_aliases() {
    let found = console::protocol::commands_reply(INITIALIZE).expect("commands");
    let effort = found
        .commands
        .iter()
        .find(|c| c.name == "effort")
        .expect("effort");
    assert_eq!(effort.argument_hint, "<low|medium|high|xhigh|max|auto>");
    assert!(!effort.description.is_empty());
    let usage = found
        .commands
        .iter()
        .find(|c| c.name == "usage")
        .expect("usage");
    assert_eq!(usage.aliases, ["cost", "stats"]);
}

#[test]
fn the_initialize_answer_gives_the_values_model_and_output_style_take() {
    let found = console::protocol::commands_reply(INITIALIZE).expect("commands");
    let opus = found
        .models
        .iter()
        .find(|m| m.value == "opus")
        .expect("opus");
    assert_eq!(opus.display_name, "Opus 5.5");
    assert!(opus.effort_levels.iter().any(|level| level == "max"));
    assert!(found.output_styles.iter().any(|style| style == "Concise"));
}

#[test]
fn only_an_answer_to_our_own_ask_is_read_as_the_commands() {
    // Another request's answer, or a usage reply, is not this.
    let other = INITIALIZE.replace("commands-6f7c2f11", "usage-6f7c2f11");
    assert!(console::protocol::commands_reply(&other).is_none());
    assert!(console::protocol::commands_reply(r#"{"type":"assistant","message":{}}"#).is_none());
    assert!(console::protocol::usage_reply(INITIALIZE).is_none());
}

#[test]
fn each_line_is_parsed_once_into_an_answer_or_its_events() {
    use console::protocol::{Output, output};
    assert!(matches!(output(INITIALIZE), Output::Commands(_)));
    assert!(matches!(output(USAGE_REPLY), Output::Usage(_)));
    let mode = r#"{"type":"control_response","response":{"subtype":"success","request_id":"set-mode-x","response":{"mode":"plan"}}}"#;
    assert!(matches!(output(mode), Output::Mode(_)));
    // What the session says is what `read` makes of it, line for line.
    for line in include_str!("../fixtures/turn.jsonl").lines() {
        match output(line) {
            Output::Events(events) => assert_eq!(events, read(line), "{line}"),
            other => panic!("a turn line read as an answer: {other:?}"),
        }
    }
}

/// A message's own id: minted by the phone, carried to the CLI as `uuid`, and given
/// back on the echo and in the transcript. The CLI records one message per id and
/// ignores a second (measured on 2.1.289, live and after `--resume`), which is
/// what makes a retried send safe.
mod identified {
    use console::protocol::{Event, prompt, read, read_recorded};

    const ID: &str = "113278ac-cc76-4e4e-ad0b-17d85afa59ca";

    #[test]
    fn a_message_sent_with_an_id_carries_it_to_the_cli() {
        let line: serde_json::Value =
            serde_json::from_str(&prompt("hello", Some(ID))).expect("json");
        assert_eq!(line["uuid"], ID);
        let line: serde_json::Value = serde_json::from_str(&prompt("hello", None)).expect("json");
        assert!(line.get("uuid").is_none(), "no id is no field, as before");
    }

    #[test]
    fn the_echo_and_the_transcript_give_the_id_back() {
        // The live echo, as `--replay-user-messages` prints it, and the transcript
        // line: both carry the message's uuid at the top level.
        let echo = format!(
            r#"{{"type":"user","uuid":"{ID}","isReplay":true,"session_id":"s","parent_tool_use_id":null,"message":{{"role":"user","content":"hello"}}}}"#
        );
        let said = Event::Prompt {
            text: "hello".to_string(),
            id: Some(ID.to_string()),
        };
        assert_eq!(read(&echo), vec![said.clone()]);
        assert_eq!(read_recorded(&echo), vec![said]);
    }

    #[test]
    fn a_message_read_mid_turn_carries_its_id_from_source_uuid() {
        // A message sent to a busy session is delivered into the running turn as a
        // `queued_command` attachment, with the client's id as `source_uuid` and an
        // id of the attachment's own as `uuid`. As the CLI wrote it on 2.1.289.
        let delivered = format!(
            r#"{{"parentUuid":"e0aa92fb-9b56-46dc-a92f-b663107d4f0b","isSidechain":false,"attachment":{{"type":"queued_command","prompt":[{{"text":"That's weird","type":"text"}}],"source_uuid":"{ID}","delivery_id":"60717d4e-dc3f-488a-acb8-38d46f3b2bed","commandMode":"prompt","timestamp":"2026-10-26T17:07:44.995Z"}},"type":"attachment","uuid":"394f7f32-4151-4c65-8f0f-6030a9a63d9c","timestamp":"2026-10-26T17:07:44.995Z"}}"#
        );
        let said = Event::Prompt {
            text: "That's weird".to_string(),
            id: Some(ID.to_string()),
        };
        assert_eq!(read(&delivered), vec![said.clone()]);
        assert_eq!(read_recorded(&delivered), vec![said]);
    }

    #[test]
    fn a_message_with_pictures_carries_its_id_both_ways() {
        let kept = std::path::Path::new("/tmp/kept.png");
        let pictures = [console::protocol::Picture {
            media_type: "image/png",
            base64: "iVBORw0KGgo=",
            kept,
        }];
        let line = console::protocol::prompt_with_images("look", &pictures, Some(ID));
        let parsed: serde_json::Value = serde_json::from_str(&line).expect("json");
        assert_eq!(parsed["uuid"], ID);
        assert!(matches!(
            read_recorded(&line).as_slice(),
            [Event::Shown { id: Some(id), .. }] if id == ID
        ));
    }
}

/// What the CLI writes live when a background task ends, captured from 2.1.289
/// (`sleep 5` run in the background). The `<task-notification>` user message the
/// console read for this is in the transcript only: never on the live output.
const TASK_ENDED: &str = r#"{"type":"system","subtype":"task_notification","task_id":"b2vkralxb","tool_use_id":"toolu_016Dv8NrUqMnm3MUjevhpfMZ","status":"completed","output_file":"/private/tmp/claude-501/-Volumes-Backup-scratch-notice-probe/60b3ed83-a30d-43ca-93d1-6a07da17fb91/tasks/b2vkralxb.output","summary":"Background command \"sleep 5\" completed (exit code 0)","uuid":"2946a4c9-962b-4884-bb29-7eba61b896f9","session_id":"60b3ed83-a30d-43ca-93d1-6a07da17fb91"}"#;

#[test]
fn a_background_task_ending_live_ends_it() {
    // Unread, a finished task stayed "running" until a transcript was next read
    // — an upgrade or a restart.
    let events = read(TASK_ENDED);
    assert!(
        matches!(
            events.as_slice(),
            [Event::Background { tool: Some(tool), status: Some(console::protocol::Ended::Completed), .. }]
                if tool == "toolu_016Dv8NrUqMnm3MUjevhpfMZ"
        ),
        "{events:?}"
    );
    assert!(matches!(
        console::protocol::running(&events[0], None),
        console::protocol::Running::Ended(_)
    ));
}

#[test]
fn a_task_notification_without_a_status_ends_nothing() {
    // A monitor reports while it runs; only a status says something is over.
    let line = TASK_ENDED.replace(r#""status":"completed","#, "");
    assert!(read(&line).is_empty(), "{:?}", read(&line));
}

/// Every kind of event, so that one added to the enum fails to compile here
/// until [`one_of_each`] holds a sample of it.
fn kind(event: &Event) -> &'static str {
    match event {
        Event::Joined { .. } => "joined",
        Event::Started { .. } => "started",
        Event::Prompt { .. } => "prompt",
        Event::Command { .. } => "command",
        Event::Shown { .. } => "shown",
        Event::Text { .. } => "text",
        Event::Context { .. } => "context",
        Event::Tool { .. } => "tool",
        Event::Background { .. } => "background",
        Event::ToolResult { .. } => "tool_result",
        Event::Edited { .. } => "edited",
        Event::Diverged { .. } => "diverged",
        Event::Turn { .. } => "turn",
        Event::Limit { .. } => "limit",
        Event::Busy { .. } => "busy",
        Event::Ask { .. } => "ask",
        Event::Answered { .. } => "answered",
        Event::SignedOut => "signed_out",
        Event::Compacted => "compacted",
        Event::Deaf { .. } => "deaf",
        Event::Messages { .. } => "messages",
        Event::Exited { .. } => "exited",
        Event::Trouble { .. } => "trouble",
    }
}

const KINDS: &[&str] = &[
    "joined",
    "started",
    "prompt",
    "command",
    "shown",
    "text",
    "context",
    "tool",
    "background",
    "tool_result",
    "edited",
    "diverged",
    "turn",
    "limit",
    "busy",
    "ask",
    "answered",
    "signed_out",
    "compacted",
    "deaf",
    "messages",
    "exited",
    "trouble",
];

/// One event of each kind, its optional fields both present and absent.
fn one_of_each() -> Vec<Event> {
    use console::call::{Call, Choice, Question};
    use console::edits::{Alternative, Assumed, Hunk};
    use console::protocol::{Allowance, Ended, Reply};
    use console::session::{Stamp, Stands, Waiting};
    let bash = Call::Bash {
        command: "ls".to_string(),
        description: Some("List".to_string()),
    };
    let hunk = |assumed, alternative| Hunk {
        path: "/repo/a".to_string(),
        before: "old\n".to_string(),
        after: "new\n".to_string(),
        assumed,
        alternative,
    };
    vec![
        Event::Joined {
            earlier: 3,
            from: 120,
            restarted: true,
        },
        Event::Started {
            model: "claude".to_string(),
            cwd: "/repo".to_string(),
            tools: 4,
        },
        Event::Prompt {
            text: "hello".to_string(),
            id: None,
        },
        Event::Prompt {
            text: "hello".to_string(),
            id: Some("m1".to_string()),
        },
        Event::Command {
            text: "/compact".to_string(),
        },
        Event::Shown {
            names: vec!["1.png".to_string()],
            text: String::new(),
            id: Some("m2".to_string()),
        },
        Event::Text {
            text: "hi".to_string(),
        },
        Event::Context { tokens: 1200 },
        Event::Tool {
            detaches: false,
            id: "t1".to_string(),
            name: "Bash".to_string(),
            does: bash.clone(),
        },
        Event::Tool {
            detaches: false,
            id: "t2".to_string(),
            name: "Edit".to_string(),
            does: Call::Edit {
                path: "/repo/a".to_string(),
                before: "x".to_string(),
                after: "y".to_string(),
                everywhere: false,
            },
        },
        Event::Tool {
            detaches: false,
            id: "t3".to_string(),
            name: "AskUserQuestion".to_string(),
            does: Call::Question {
                questions: vec![Question {
                    question: "Which?".to_string(),
                    header: "Pick".to_string(),
                    multi_select: false,
                    options: vec![Choice {
                        label: "A".to_string(),
                        description: "the first".to_string(),
                    }],
                }],
            },
        },
        Event::Tool {
            detaches: false,
            id: "t4".to_string(),
            name: "Workflow".to_string(),
            does: Call::Workflow { name: None },
        },
        Event::Tool {
            detaches: false,
            id: "t5".to_string(),
            name: "Read".to_string(),
            does: Call::Other {
                shown: "/repo/a".to_string(),
                described: None,
            },
        },
        Event::Background {
            tool: Some("t1".to_string()),
            task: None,
            status: Some(Ended::Killed),
        },
        Event::Background {
            tool: None,
            task: Some("b1".to_string()),
            status: Some(Ended::Unknown("paused".to_string())),
        },
        Event::ToolResult {
            id: "t1".to_string(),
            ok: true,
            detail: "a\n".to_string(),
            cut: Some(9000),
            image: false,
            effect: None,
        },
        Event::Edited {
            call: "t1".to_string(),
            hunks: vec![
                hunk(None, None),
                hunk(
                    Some(Assumed {
                        before: vec!["dev".to_string()],
                        after: Vec::new(),
                    }),
                    Some(Alternative { at: 1, of: 2 }),
                ),
            ],
        },
        Event::Diverged {
            call: "t1".to_string(),
            paths: vec!["/repo/a".to_string()],
        },
        Event::Turn {
            cost_usd: 0.25,
            window: Some(200_000),
            turns: 2,
            duration_ms: 1500,
            stop: None,
        },
        Event::Limit {
            window: "seven_day".to_string(),
            status: Allowance::AllowedWarning,
            resets_at: Some(1_796_000_000),
            utilization: None,
        },
        Event::Limit {
            window: "five_hour".to_string(),
            status: Allowance::Unknown("paused".to_string()),
            resets_at: None,
            utilization: Some(0.5),
        },
        Event::Busy {
            status: "compacting".to_string(),
        },
        Event::Ask {
            id: "a1".to_string(),
            call: Some("t1".to_string()),
            tool: "Bash".to_string(),
            title: None,
            detail: Some("ls".to_string()),
            does: bash,
            // Never written: a call's raw arguments stay on the Mac.
            input: serde_json::Value::Null,
        },
        Event::Answered {
            id: "a1".to_string(),
            allowed: true,
            reply: Some(Reply {
                answers: Default::default(),
                response: Some("go on".to_string()),
                annotations: Default::default(),
            }),
        },
        Event::SignedOut,
        Event::Compacted,
        Event::Deaf {
            unread: 2,
            seconds: 90,
        },
        Event::Messages {
            taken: Stamp(7),
            messages: vec![Waiting {
                id: "m1".to_string(),
                text: "hello".to_string(),
                pictures: Vec::new(),
                at: 1_796_000_000_000,
                stands: Stands::Held,
            }],
        },
        Event::Exited { code: Some(1) },
        Event::Trouble {
            detail: "no such session".to_string(),
        },
    ]
}

/// A client written in Rust reads the runner's own types: what an event is
/// written as reads back as the same event, for every kind there is.
#[test]
fn every_kind_of_event_reads_back_as_it_was_written() {
    let samples = one_of_each();
    let sampled: std::collections::BTreeSet<&str> = samples.iter().map(kind).collect();
    let listed: std::collections::BTreeSet<&str> = KINDS.iter().copied().collect();
    assert_eq!(sampled, listed, "a kind with no sample");
    for event in samples.iter().chain(events().iter()) {
        let written = serde_json::to_value(event).expect("writes");
        assert_eq!(written["kind"], kind(event));
        let read: Event = serde_json::from_value(written.clone()).expect("reads");
        assert_eq!(&read, event, "{written}");
    }
}
