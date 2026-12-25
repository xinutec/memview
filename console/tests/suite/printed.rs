//! What a `Bash` call printed, command by command, from its transcript.

use std::path::{Path, PathBuf};

use console::printed::printed;
use serde_json::{Value, json};

/// A directory of this test's own, by its real path.
fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("console-printed-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("scratch dir");
    dir.canonicalize().expect("scratch dir is there")
}

/// Whether files written now are older than the call.
#[derive(Clone, Copy)]
enum Made {
    After,
    Before,
}

/// A transcript with one call of `command` and `result`, among rows of other calls.
fn transcript(dir: &Path, command: &str, made: Made, result: Option<Value>) -> PathBuf {
    let at = match made {
        Made::After => "2099-01-01T00:00:00Z",
        Made::Before => "2001-01-01T00:00:00Z",
    };
    let call = |id: &str, command: &str| {
        json!({"type": "assistant", "timestamp": at, "cwd": dir, "message": {"content": [
            {"type": "tool_use", "id": id, "name": "Bash", "input": {"command": command}}
        ]}})
    };
    let mut rows = vec![call("c0", "echo c1"), call("c1", command)];
    rows.extend(result);
    rows.push(json!({"type": "user", "message": {"content": "what did c1 do?"}}));
    let rows: Vec<String> = rows.iter().map(Value::to_string).collect();
    let path = dir.join("session.jsonl");
    std::fs::write(&path, rows.join("\n") + "\n").expect("transcript");
    path
}

/// The result of `c1`: what it says, whether it is an error, and what the tool adds.
fn result(told: &str, error: bool, also: Value) -> Option<Value> {
    Some(
        json!({"type": "user", "toolUseResult": also, "message": {"content": [
            {"type": "tool_result", "tool_use_id": "c1", "content": told, "is_error": error}
        ]}}),
    )
}

/// Each command and the lines under it, a likely one's with `≈`.
fn drawn(path: &Path) -> Option<Vec<String>> {
    let mut out = Vec::new();
    for part in printed(path, "c1", "/home/me")? {
        out.extend(part.by.iter().map(|by| format!("$ {}", by.command)));
        let mark = if part.sure { "" } else { "≈ " };
        out.extend(part.lines.iter().map(|line| format!("{mark}{line}")));
        out.extend((part.more > 0).then(|| format!("{} more", part.more)));
    }
    Some(out)
}

/// What the tool says around the output is nobody's: how the call failed, and where
/// the shell went after it.
#[test]
fn a_calls_output_is_told_without_what_the_tool_adds() {
    let dir = scratch("adds");
    let reset = "Shell cwd was reset to /home/me";
    let hint = "[This command modified 1 file you've previously read: a.rs]";
    let both = "echo a; head -2 f";
    for (told, error, also) in [
        (
            format!("a\none\ntwo\n{reset}"),
            false,
            json!({"stdout": ""}),
        ),
        (
            format!("a\none\ntwo\n{hint}\n{reset}"),
            false,
            json!({"stdout": ""}),
        ),
        (
            "a\none\ntwo".to_string(),
            false,
            json!({"stdout": "a\none\ntwo\n", "stderr": reset}),
        ),
    ] {
        let path = transcript(&dir, both, Made::Before, result(&told, error, also));
        assert_eq!(
            drawn(&path).expect("told"),
            ["$ echo a", "a", "$ head -2 f", "one", "two"],
            "{told}"
        );
    }
    for told in [
        "(Bash completed with no output)".to_string(),
        format!("(Bash completed with no output)\n{reset}"),
    ] {
        let path = transcript(
            &dir,
            both,
            Made::Before,
            result(&told, false, json!({"stdout": ""})),
        );
        let told = drawn(&path).expect("told");
        assert_eq!(told, ["$ echo a", "$ head -2 f"]);
    }
    let failed = result("Exit code 1\na", true, json!("Error: Exit code 1\na"));
    let path = transcript(&dir, both, Made::Before, failed);
    assert_eq!(
        drawn(&path).expect("told")[..2],
        ["$ echo a", "≈ a"],
        "it may have stopped anywhere"
    );
}

/// The CLI keeps copies of what it sent, some written after the result.
#[test]
fn a_copy_of_the_call_after_its_result_is_not_a_new_call() {
    let dir = scratch("copy");
    let path = transcript(&dir, "echo a", Made::Before, result("a", false, json!({})));
    let rows = std::fs::read_to_string(&path).expect("transcript");
    let call = rows.lines().nth(1).expect("the call");
    let copy = call.replacen("\"assistant\"", "\"api-request-blob\"", 1);
    assert_ne!(copy, call);
    std::fs::write(&path, format!("{rows}{copy}\n")).expect("transcript");
    assert_eq!(drawn(&path).expect("told"), ["$ echo a", "a"]);
}

/// What stands by for a failure is told where it printed something.
#[test]
fn a_command_to_fall_back_on_is_told_where_it_printed() {
    let dir = scratch("fallback");
    let told = |command, printed| {
        let result = result(printed, false, json!({}));
        drawn(&transcript(&dir, command, Made::Before, result)).expect("told")
    };
    assert_eq!(
        told("cd /repo || exit 1; date", "Friday"),
        ["$ cd /repo", "$ date", "Friday"]
    );
    let either = "pgrep x > a || { echo off; exit 1; }; date";
    assert_eq!(
        told(either, "Friday"),
        ["$ pgrep x > a", "$ date", "Friday"]
    );
    assert_eq!(
        told("pgrep x > a || echo off; date", "off\nFriday"),
        ["$ pgrep x > a", "$ echo off", "≈ off", "$ date", "Friday"]
    );
}

/// The files of now decide, where they are what the call read.
#[test]
fn a_file_changed_since_the_call_is_not_gone_by() {
    let dir = scratch("since");
    std::fs::write(dir.join("a"), "one\ntwo\n").expect("seed");
    std::fs::write(dir.join("b"), "three\n").expect("seed");
    let told = |made| {
        let result = result("one\ntwo\nthree", false, json!({}));
        drawn(&transcript(&dir, "cat a; cat b", made, result)).expect("told")
    };
    assert_eq!(
        told(Made::After),
        ["$ cat a", "one", "two", "$ cat b", "three"]
    );
    assert_eq!(
        told(Made::Before),
        ["$ cat a", "$ cat b", "one", "two", "three"]
    );
}

/// An output too long for the conversation is in a file of its own, and so is that of a
/// call left running, with how it ended.
#[test]
fn an_output_kept_in_a_file_is_read_there() {
    let dir = scratch("file");
    let kept = dir.join("kept.txt");
    let numbers: String = (1..=500).map(|n| format!("{n}\n")).collect();
    std::fs::write(&kept, format!("a\n{numbers}")).expect("seed");
    let long = result(
        "<persisted-output>",
        false,
        json!({"persistedOutputPath": kept}),
    );
    let path = transcript(&dir, "echo a; cat f", Made::Before, long);
    let told = drawn(&path).expect("told");
    assert_eq!((told[0].as_str(), told[1].as_str()), ("$ echo a", "a"));
    assert_eq!(told.last().map(String::as_str), Some("100 more"));

    let says = format!(
        "Command running in background with ID: b1. Output is being written to: {}. You will be notified.",
        kept.display()
    );
    let running = result(&says, false, json!({"backgroundTaskId": "b1"}));
    let path = transcript(&dir, "echo a; head -1 f", Made::Before, running);
    std::fs::write(&kept, "a\n").expect("write");
    assert_eq!(
        drawn(&path).expect("told"),
        ["$ echo a", "≈ a", "$ head -1 f"]
    );
    std::fs::write(&kept, "a\nb\n\n[exited with code 0]\n").expect("write");
    assert_eq!(
        drawn(&path).expect("told"),
        ["$ echo a", "a", "$ head -1 f", "b"]
    );
    for stopped in ["killed", "exited with code 143"] {
        std::fs::write(&kept, format!("a\n\n[{stopped}]\n")).expect("write");
        assert_eq!(
            drawn(&path).expect("told"),
            ["$ echo a", "≈ a", "$ head -1 f"],
            "{stopped}"
        );
    }
}

#[test]
fn a_call_that_did_not_run_or_has_not_ended_printed_nothing() {
    let dir = scratch("refused");
    let refused = result("The user said no.", true, json!("Error: The user said no."));
    let path = transcript(&dir, "echo a", Made::Before, refused);
    assert_eq!(drawn(&path).expect("told"), ["The user said no."]);
    let path = transcript(&dir, "echo a", Made::Before, None);
    assert_eq!(drawn(&path), None);
    assert_eq!(printed(&path, "c9", "/home/me"), None);
}
