//! What a `Bash` call is predicted to change, and whether it did.

use std::path::{Path, PathBuf};

use console::edits::{Came, Edits, Hunk, beside, hunks, throwaway};
use console::protocol::{Ended, Event, Timed};

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("console-edits-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    // A checkout: what is done to a file elsewhere in a temporary folder is not told.
    std::fs::create_dir_all(dir.join(".git")).expect("scratch dir");
    // By its real path: the temporary directory is behind a symlink on macOS,
    // and a prediction names a file by where it really is.
    dir.canonicalize().expect("scratch dir is there")
}

fn at(dir: &Path) -> &str {
    dir.to_str().expect("utf-8")
}

/// What a page of the past tells of these calls, in words, given a store of `edits`.
fn told(store: &Path, session: &str, calls: &[&str]) -> Vec<String> {
    let made = |call: &&str| {
        let line = serde_json::json!({
            "type": "assistant", "timestamp": "2026-12-24T12:00:00Z",
            "message": {"content": [{"type": "tool_use", "id": call, "name": "Bash", "input": {"command": "x"}}]}
        });
        let events = console::protocol::read_recorded(&line.to_string());
        events.into_iter().map(|event| Timed { at: Some(1), event })
    };
    beside(store, session, calls.iter().flat_map(made).collect())
        .into_iter()
        .map(|timed| match timed.event {
            Event::Tool { id, .. } => id,
            Event::Edited { call, hunks } => format!("{call} writes {:?}", hunks[0].after),
            Event::Diverged { call, paths } => format!("{call} did not: {}", paths.len()),
            other => panic!("{other:?}"),
        })
        .collect()
}

fn numbered(lines: usize) -> String {
    (1..=lines).map(|n| format!("line {n}\n")).collect()
}

#[test]
fn a_change_keeps_three_lines_either_side() {
    let was = numbered(20);
    let now = was.replace("line 10\n", "line ten\n");
    assert_eq!(
        hunks("/f", &was, &now),
        vec![Hunk {
            path: "/f".to_string(),
            before: "line 7\nline 8\nline 9\nline 10\nline 11\nline 12\nline 13\n".to_string(),
            after: "line 7\nline 8\nline 9\nline ten\nline 11\nline 12\nline 13\n".to_string(),
            assumed: None,
            alternative: None,
        }]
    );
}

#[test]
fn changes_far_apart_are_separate_hunks() {
    let was = numbered(40);
    let now = was
        .replace("line 5\n", "five\n")
        .replace("line 35\n", "thirty-five\n");
    assert_eq!(hunks("/f", &was, &now).len(), 2);
}

/// The call waits for this. A program that takes long to follow is refused, a
/// change that takes long to compare is drawn all the same, and the rest is told.
#[test]
fn a_call_does_not_wait_long_for_its_prediction() {
    let dir = scratch("patience");
    let (was, now) = (
        numbered(6_000),
        numbered(6_000).replace("line", "another line"),
    );
    std::fs::write(dir.join("was.txt"), &was).expect("seed");
    std::fs::write(dir.join("now.txt"), &now).expect("seed");
    let slow = "rows = [[a, b] for a in range(99) for b in range(100)]\n\
        seen = 0\n\
        for a in range(70):\n    for b in range(70):\n        seen = seen + len(rows)\n\
        open('slow.txt', 'w').write(str(seen))";
    let began = std::time::Instant::now();
    let edited = Edits::new(dir.join("store"))
        .before(
            "s1",
            "c1",
            &format!("python3 - <<'PY'\n{slow}\nPY\ncp now.txt was.txt"),
            at(&dir),
        )
        .expect("the copy is predicted");
    let took = began.elapsed();
    let side = |of: fn(&Hunk) -> &str| edited.hunks.iter().map(of).collect::<String>();
    assert!(edited.hunks.iter().all(|h| h.path.ends_with("/was.txt")));
    assert_eq!(side(|h| &h.before), was);
    assert_eq!(side(|h| &h.after), now);
    assert!(took.as_secs() < 5, "{took:?}");
}

#[test]
fn a_call_is_predicted_before_it_runs_against_what_the_file_holds() {
    let dir = scratch("predicted");
    std::fs::write(dir.join("a.txt"), "old\n").expect("seed");
    let edits = Edits::new(dir.join("store"));

    let edited = edits
        .before("s1", "c1", "cat > a.txt <<'EOF'\nnew\nEOF", at(&dir))
        .expect("predicted");

    assert_eq!(edited.hunks.len(), 1);
    assert_eq!(edited.hunks[0].before, "old\n");
    assert_eq!(edited.hunks[0].after, "new\n");
}

/// A transcript does not say what a call was predicted to change, or that it did
/// otherwise. A page of one does, where the live stream says it: behind the call.
#[test]
fn a_page_of_the_past_has_each_prediction_behind_its_call() {
    let dir = scratch("beside");
    let store = dir.join("store");
    let edits = Edits::new(store.clone());
    for (session, call, text) in [("s1", "c1", "a"), ("s1", "c2", "b"), ("s2", "c1", "other")] {
        edits
            .before(
                session,
                call,
                &format!("echo {text} > {call}.txt"),
                at(&dir),
            )
            .expect("predicted");
    }
    std::fs::write(dir.join("c2.txt"), "not b\n").expect("write");
    let left_running = serde_json::json!({"backgroundTaskId": "b1"});
    assert!(edits.finished("c2", &left_running).is_none());
    edits.ended("c2", Some(&Ended::Completed)).expect("checked");
    assert_eq!(
        told(&store, "s1", &["c0", "c1", "c2"]),
        [
            "c0",
            "c1",
            "c1 writes \"a\\n\"",
            "c2",
            "c2 writes \"b\\n\"",
            "c2 did not: 1"
        ]
    );
    // Only of the calls on the page, and nothing for a session never predicted.
    assert_eq!(told(&store, "s1", &["c1"]).len(), 2);
    assert_eq!(told(&store, "s3", &["c1"]), ["c1"]);
}

/// A script that a call writes to make an edit with is how the edit was made.
#[test]
fn a_file_only_there_for_the_work_is_not_told() {
    let dir = std::env::temp_dir().join(format!("console-work-{}", std::process::id()));
    let dir = dir.join("scratch");
    let (work, tree) = (dir.join("job"), dir.join("job/tree"));
    std::fs::create_dir_all(tree.join(".git")).expect("a checkout");
    std::fs::create_dir_all(tree.join("src")).expect("a folder in it");
    let is = |path: &Path| throwaway(at(path));
    assert!(is(&work.join("edit.py")));
    assert!(!is(&tree.join("src/a.rs")));
    assert!(is(Path::new("/tmp/edit.py")));
    // Scratch that is gone may have been a checkout.
    assert!(!throwaway("/gone/scratch/tree/src/a.rs"));
    assert!(!throwaway("/etc/hosts"));

    let edits = Edits::new(dir.join("edits"));
    let write = "echo x > edit.py; echo y > tree/src/a.rs";
    let edited = edits.before("s", "c1", write, at(&work.canonicalize().expect("there")));
    let edited = edited.expect("predicted");
    assert_eq!(edited.hunks.len(), 2, "both are kept");
    let Some(Event::Edited { hunks, .. }) = edited.told() else {
        panic!("one is told");
    };
    assert_eq!(hunks.len(), 1);
    assert!(hunks[0].path.ends_with("tree/src/a.rs"));
    let only = edits.before("s", "c2", "echo x > edit.py", at(&work));
    assert_eq!(only.expect("predicted").told(), None);
}

#[test]
fn an_append_is_predicted_from_the_file_it_extends() {
    let dir = scratch("append");
    std::fs::write(dir.join("a.txt"), "one\n").expect("seed");
    let edits = Edits::new(dir.join("store"));
    let edited = edits
        .before("s1", "c1", "echo two >> a.txt", at(&dir))
        .expect("predicted");
    assert_eq!(edited.hunks[0].after, "one\ntwo\n");
}

#[test]
fn a_call_that_did_what_was_predicted_agrees() {
    let dir = scratch("agrees");
    let edits = Edits::new(dir.join("store"));
    edits
        .before("s1", "c1", "echo x > a.txt", at(&dir))
        .expect("predicted");
    // What the command does; nothing here runs it.
    std::fs::write(dir.join("a.txt"), "x\n").expect("write");
    let Came {
        session, diverged, ..
    } = edits
        .finished("c1", &serde_json::json!({}))
        .expect("checked");
    assert_eq!(session, "s1");
    assert!(diverged.paths.is_empty());
    assert_eq!(told(&dir.join("store"), "s1", &["c1"]).len(), 2);
}

#[test]
fn a_call_that_left_something_else_is_a_finding() {
    let dir = scratch("diverges");
    let edits = Edits::new(dir.join("store"));
    edits
        .before("s1", "c1", "echo x > a.txt", at(&dir))
        .expect("predicted");
    std::fs::write(dir.join("a.txt"), "not x\n").expect("write");
    let Came { diverged, .. } = edits
        .finished("c1", &serde_json::json!({}))
        .expect("checked");
    assert_eq!(
        diverged.paths,
        vec![dir.join("a.txt").display().to_string()]
    );
    let findings = std::fs::read_to_string(dir.join("store/findings.jsonl")).expect("kept");
    assert!(
        findings.contains("echo x > a.txt"),
        "the command travels with the finding"
    );
}

#[test]
fn a_finding_keeps_what_the_evaluator_was_given() {
    let dir = scratch("finding-inputs");
    std::fs::write(dir.join("a.txt"), "one\n").expect("seed");
    let edits = Edits::new(dir.join("store"));
    edits
        .before("s1", "c1", "echo two >> a.txt", at(&dir))
        .expect("predicted");
    std::fs::write(dir.join("a.txt"), "one\nthree\n").expect("write");
    edits
        .finished("c1", &serde_json::json!({}))
        .expect("checked");
    let findings = std::fs::read_to_string(dir.join("store/findings.jsonl")).expect("kept");
    let finding: serde_json::Value =
        serde_json::from_str(findings.lines().next().expect("one finding")).expect("json");
    assert_eq!(finding["cwd"], at(&dir));
    assert_eq!(
        finding["files"][dir.join("a.txt").display().to_string()],
        "one\n",
        "the file as it was before the call, so the prediction can be made again"
    );
}

/// Found live: `python3 - <<EOF … EOF; grep …` — the script raised before its
/// write and the shell's exit code was grep's, so the call counted as done.
/// The interpreter says so itself, and a call that did not do what its text
/// says is not held against the prediction.
#[test]
fn a_call_whose_interpreter_raised_is_not_judged() {
    let dir = scratch("raised");
    let edits = Edits::new(dir.join("store"));
    edits
        .before("s1", "c1", "echo x > a.txt; true", at(&dir))
        .expect("predicted");
    let response = serde_json::json!({
        "stdout": "",
        "stderr": "Traceback (most recent call last):\n  File \"<stdin>\", line 3, in <module>\nValueError: substring not found\n",
    });
    let came = edits.finished("c1", &response).expect("looked at");
    assert!(came.diverged.paths.is_empty());
    assert!(!dir.join("store/findings.jsonl").exists());
    // And what it did not write is not drawn any longer.
    let seen = came.edited.expect("not as predicted");
    assert_eq!(seen.hunks, vec![]);
    assert!(matches!(seen.told(), Some(Event::Edited { hunks, .. }) if hunks.is_empty()));
}

/// What else a call runs may change what it wrote, or nobody can say what that will be.
/// Once it has run, its files say.
#[test]
fn what_a_call_changed_is_told_once_it_has_run() {
    let dir = scratch("seen");
    let store = dir.join("store");
    let edits = Edits::new(store.clone());
    let done = serde_json::json!({});
    for (call, command, told_before) in [
        ("c1", "sed -i '' s/one/two/ a.txt; ./format.sh", true),
        ("c2", "make > a.txt", false),
    ] {
        std::fs::write(dir.join("a.txt"), "one\n").expect("seed");
        let before = edits.before("s1", call, command, at(&dir));
        assert_eq!(before.is_some(), told_before, "{command}");
        std::fs::write(dir.join("a.txt"), "two, in style\n").expect("the call ran");
        let came = edits.finished(call, &done).expect("looked at");
        let seen = came.edited.expect("not as predicted");
        assert_eq!(seen.hunks.len(), 1, "{command}");
        let hunk = &seen.hunks[0];
        assert_eq!(
            (hunk.before.as_str(), hunk.after.as_str()),
            ("one\n", "two, in style\n")
        );
        assert_eq!(hunk.assumed, None);
        // A page of the past has that instead of what was predicted, and nothing of the two
        // having differed.
        let past = told(&store, "s1", &[call]);
        assert_eq!(
            past,
            [call, &format!("{call} writes {:?}", "two, in style\n")]
        );
    }

    // One that takes long is told as a task that ended, before its hook is.
    for (call, how, now) in [
        ("l1", Ended::Completed, "two\n"),
        ("l2", Ended::Failed, "2\n"),
    ] {
        std::fs::write(dir.join("a.txt"), "one\n").expect("seed");
        assert!(edits.before("s1", call, "make > a.txt", at(&dir)).is_none());
        std::fs::write(dir.join("a.txt"), now).expect("the call ran");
        let came = edits.ended(call, Some(&how)).expect("looked at");
        let Some(Event::Edited { hunks, .. }) = came.told() else {
            panic!("{call} changed a file");
        };
        assert_eq!(hunks[0].after, now);
        assert!(edits.finished(call, &done).is_none(), "nothing left to do");
    }

    edits
        .before("s1", "c3", "echo x > b.txt", at(&dir))
        .expect("predicted");
    std::fs::write(dir.join("b.txt"), "x\n").expect("the call ran");
    let came = edits.finished("c3", &done).expect("looked at");
    assert!(came.edited.is_none(), "it is as predicted");
}

#[test]
fn old_and_undated_refusal_rows_are_pruned_when_one_is_kept() {
    let dir = scratch("prune");
    std::fs::create_dir_all(dir.join("store")).expect("store");
    std::fs::write(
        dir.join("store/refused.jsonl"),
        "{\"call\":\"old\",\"at\":\"2020-01-01T00:00:00Z\",\"refused\":[\"program x\"]}\n\
         {\"call\":\"undated\",\"refused\":[\"program x\"]}\n",
    )
    .expect("seed");
    let edits = Edits::new(dir.join("store"));
    assert!(edits.before("s1", "c1", "make > a.txt", at(&dir)).is_none());
    let rows = std::fs::read_to_string(dir.join("store/refused.jsonl")).expect("kept");
    assert_eq!(rows.lines().count(), 1, "{rows}");
    assert!(rows.contains("\"call\":\"c1\""));
}

#[test]
fn a_prune_whose_first_row_is_recent_reads_no_further() {
    // Rows are appended in time order, so a recent first row means nothing is old
    // enough to go — and the file, hundreds of megabytes, is not read past it.
    let dir = scratch("prune-recent");
    std::fs::create_dir_all(dir.join("store")).expect("store");
    let now = time::OffsetDateTime::now_utc()
        .format(&time::format_description::well_known::Rfc3339)
        .expect("a date");
    std::fs::write(
        dir.join("store/refused.jsonl"),
        format!(
            "{{\"call\":\"recent\",\"at\":\"{now}\",\"refused\":[\"program x\"]}}\nnot a row\n"
        ),
    )
    .expect("seed");
    let edits = Edits::new(dir.join("store"));
    assert!(edits.before("s1", "c1", "make > a.txt", at(&dir)).is_none());
    let rows = std::fs::read_to_string(dir.join("store/refused.jsonl")).expect("kept");
    assert_eq!(rows.lines().count(), 3, "{rows}");
    assert!(
        rows.contains("not a row"),
        "read past a recent first row: {rows}"
    );
}

#[test]
fn a_command_the_reader_cannot_follow_predicts_nothing() {
    let dir = scratch("unfollowed");
    let edits = Edits::new(dir.join("store"));
    assert!(edits.before("s1", "c1", "make > a.txt", at(&dir)).is_none());
    let came = edits
        .finished("c1", &serde_json::json!({}))
        .expect("looked at");
    assert!(came.edited.is_none(), "it wrote nothing");
}

/// A call sent to the background has only started when its hook says it is done:
/// checking then compares the prediction with the files before it ran. The
/// check waits for the task to end, and a task that failed is not held to it.
#[test]
fn a_backgrounded_call_is_checked_when_its_task_ends() {
    let dir = scratch("background");
    std::fs::write(dir.join("a.txt"), "old\n").expect("seed");
    let edits = Edits::new(dir.join("store"));
    let command = "cat > a.txt <<'EOF'\nnew\nEOF";
    let backgrounded = serde_json::json!({ "stdout": "", "backgroundTaskId": "b1" });

    edits
        .before("s1", "c1", command, at(&dir))
        .expect("predicted");
    assert!(
        edits.finished("c1", &backgrounded).is_none(),
        "not checked yet"
    );
    std::fs::write(dir.join("a.txt"), "new\n").expect("the task ran");
    let Came { diverged, .. } = edits
        .ended("c1", Some(&Ended::Completed))
        .expect("checked when it ended");
    assert!(diverged.paths.is_empty(), "{diverged:?}");

    // The control: the same call checked at once sees the file before it ran.
    std::fs::write(dir.join("a.txt"), "old\n").expect("reset");
    edits
        .before("s1", "c2", command, at(&dir))
        .expect("predicted");
    let Came { diverged, .. } = edits
        .finished("c2", &serde_json::json!({ "stdout": "" }))
        .expect("checked at once");
    assert_eq!(diverged.paths.len(), 1);

    // A task that failed did not do what its text says, so nothing is checked.
    edits
        .before("s1", "c3", command, at(&dir))
        .expect("predicted");
    assert!(edits.finished("c3", &backgrounded).is_none());
    let failed = edits.ended("c3", Some(&Ended::Failed)).expect("known");
    assert_eq!(failed.told(), None);
    assert!(
        edits.ended("c3", Some(&Ended::Completed)).is_none(),
        "dropped"
    );
}

/// A backgrounded call's files can be changed by something else before its task
/// ends — the session's next edit, which never passes through here. Found live: a
/// doc edit sent to the background with its commit, then edited again while the
/// commit's gate ran. So the files are looked at twice, when the call is
/// backgrounded and when its task ends, and either look holding the prediction
/// agrees. Neither holding it still diverges.
#[test]
fn a_backgrounded_call_agrees_if_either_look_holds_the_prediction() {
    let dir = scratch("overtaken");
    std::fs::write(dir.join("a.txt"), "old\n").expect("seed");
    let edits = Edits::new(dir.join("store"));
    let command = "cat > a.txt <<'EOF'\nnew\nEOF";
    let backgrounded = serde_json::json!({ "stdout": "", "backgroundTaskId": "b1" });

    edits
        .before("s1", "c1", command, at(&dir))
        .expect("predicted");
    std::fs::write(dir.join("a.txt"), "new\n").expect("the call wrote it at once");
    assert!(edits.finished("c1", &backgrounded).is_none());
    std::fs::write(dir.join("a.txt"), "edited again\n").expect("a later edit");
    let Came { diverged, .. } = edits.ended("c1", Some(&Ended::Completed)).expect("checked");
    assert!(diverged.paths.is_empty(), "{diverged:?}");

    // The control: neither look holds it.
    std::fs::write(dir.join("a.txt"), "old\n").expect("reset");
    edits
        .before("s1", "c2", command, at(&dir))
        .expect("predicted");
    assert!(edits.finished("c2", &backgrounded).is_none());
    std::fs::write(dir.join("a.txt"), "something else\n").expect("wrong");
    let Came { diverged, .. } = edits.ended("c2", Some(&Ended::Completed)).expect("checked");
    assert_eq!(diverged.paths.len(), 1);
}

/// The first look can come before the command has run at all, and the session's
/// next call can rewrite the file before the task ends: a doc edit backgrounded
/// with its commit, edited again while the commit's gate runs. When a later call
/// of the session predicts a write to the file, the task's end look is not this
/// call's to judge, and the file is left unchecked.
#[test]
fn a_backgrounded_call_overtaken_by_the_next_one_is_not_judged() {
    let dir = scratch("overtaken-next");
    std::fs::write(dir.join("a.txt"), "old\n").expect("seed");
    let edits = Edits::new(dir.join("store"));
    let backgrounded = serde_json::json!({ "stdout": "", "backgroundTaskId": "b1" });
    edits
        .before("s1", "c1", "cat > a.txt <<'EOF'\nnew\nEOF", at(&dir))
        .expect("predicted");
    // Backgrounded before it ran: the first look sees the old text.
    assert!(edits.finished("c1", &backgrounded).is_none());
    edits
        .before("s1", "c2", "cat > a.txt <<'EOF'\nlater\nEOF", at(&dir))
        .expect("predicted");
    std::fs::write(dir.join("a.txt"), "later\n").expect("the next call wrote it");
    let Came { diverged, .. } = edits.ended("c1", Some(&Ended::Completed)).expect("checked");
    assert!(diverged.paths.is_empty(), "{diverged:?}");
    let first = outcomes(&dir);
    assert_eq!(first.len(), 1, "{first:?}");
    assert_eq!(first[0]["outcome"], "unchecked");
    assert_eq!(first[0]["why"], "overtaken");

    // Another session's call is not this one's next edit.
    std::fs::write(dir.join("a.txt"), "old\n").expect("reset");
    edits
        .before("s1", "c3", "cat > a.txt <<'EOF'\nnew\nEOF", at(&dir))
        .expect("predicted");
    assert!(edits.finished("c3", &backgrounded).is_none());
    edits
        .before("s2", "c4", "cat > a.txt <<'EOF'\nlater\nEOF", at(&dir))
        .expect("predicted");
    std::fs::write(dir.join("a.txt"), "later\n").expect("written");
    let Came { diverged, .. } = edits.ended("c3", Some(&Ended::Completed)).expect("checked");
    assert_eq!(diverged.paths.len(), 1);
}

/// What a live call's prediction refused is kept, by the census's names: live
/// calls have their files read, so these refusals — not history's `not read` —
/// are what to teach the evaluator next. A call that refused nothing adds nothing.
#[test]
fn a_live_calls_refusals_are_kept_by_name() {
    let dir = scratch("refused");
    let edits = Edits::new(dir.join("store"));
    assert!(edits.before("s1", "c1", "make > a.txt", at(&dir)).is_none());
    edits
        .before("s1", "c2", "echo x > b.txt", at(&dir))
        .expect("predicted");
    let kept = std::fs::read_to_string(dir.join("store").join("refused.jsonl")).expect("kept");
    let rows: Vec<serde_json::Value> = kept
        .lines()
        .map(|line| serde_json::from_str(line).expect("json"))
        .collect();
    assert_eq!(rows.len(), 1, "{kept}");
    assert_eq!(rows[0]["call"], "c1");
    assert_eq!(rows[0]["refused"], serde_json::json!(["program make"]));
}

/// A file the command removes is predicted gone, and the check holds it to that:
/// gone agrees, still there diverges.
#[test]
fn a_removed_file_is_checked_for_being_gone() {
    let dir = scratch("removed");
    let edits = Edits::new(dir.join("store"));
    std::fs::write(dir.join("a.txt"), "old\n").expect("seed");
    edits
        .before("s1", "c1", "rm a.txt", at(&dir))
        .expect("predicted");
    std::fs::remove_file(dir.join("a.txt")).expect("the call ran");
    let Came { diverged, .. } = edits
        .finished("c1", &serde_json::json!({}))
        .expect("checked");
    assert!(diverged.paths.is_empty(), "{diverged:?}");

    std::fs::write(dir.join("a.txt"), "old\n").expect("seed");
    edits
        .before("s1", "c2", "rm a.txt", at(&dir))
        .expect("predicted");
    let Came { diverged, .. } = edits
        .finished("c2", &serde_json::json!({}))
        .expect("checked");
    assert_eq!(diverged.paths.len(), 1, "a file still there is not removed");
}

/// The rows `outcomes.jsonl` holds, parsed.
fn outcomes(dir: &Path) -> Vec<serde_json::Value> {
    std::fs::read_to_string(dir.join("store/outcomes.jsonl"))
        .unwrap_or_default()
        .lines()
        .map(|line| serde_json::from_str(line).expect("json"))
        .collect()
}

#[test]
fn every_checked_file_leaves_an_outcome() {
    let dir = scratch("outcomes");
    let edits = Edits::new(dir.join("store"));
    edits
        .before("s1", "c1", "echo x > a.txt; echo y > b.txt", at(&dir))
        .expect("predicted");
    std::fs::write(dir.join("a.txt"), "x\n").expect("write");
    std::fs::write(dir.join("b.txt"), "not y\n").expect("write");
    edits
        .finished("c1", &serde_json::json!({}))
        .expect("checked");
    let rows = outcomes(&dir);
    let said: Vec<(&str, &str)> = rows
        .iter()
        .map(|row| {
            (
                row["path"].as_str().expect("path"),
                row["outcome"].as_str().expect("outcome"),
            )
        })
        .collect();
    let (a, b) = (
        dir.join("a.txt").display().to_string(),
        dir.join("b.txt").display().to_string(),
    );
    assert_eq!(said, vec![(a.as_str(), "agreed"), (b.as_str(), "diverged")]);
    assert!(rows.iter().all(|row| row.get("assumed").is_none()));
}

#[test]
fn a_call_that_raised_leaves_its_files_unchecked() {
    let dir = scratch("unchecked");
    let edits = Edits::new(dir.join("store"));
    edits
        .before("s1", "c1", "echo x > a.txt", at(&dir))
        .expect("predicted");
    let response = serde_json::json!({"stderr": "Traceback (most recent call last):\n"});
    edits.finished("c1", &response).expect("looked at");
    let rows = outcomes(&dir);
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0]["outcome"], "unchecked");
    assert_eq!(rows[0]["why"], "raised");
}

/// Found live: a Python edit, then `scripts/dev bash -c 'cd lean && lake build'`.
/// The edit is drawn with the program it assumes, and checked like any other.
#[test]
fn a_file_an_unknown_program_may_have_touched_is_drawn_with_its_assumption() {
    let dir = scratch("conditional");
    let edits = Edits::new(dir.join("store"));
    let edited = edits
        .before("s1", "c1", "echo x > a.txt; ./build.sh", at(&dir))
        .expect("predicted");
    assert_eq!(edited.hunks.len(), 1);
    assert_eq!(edited.hunks[0].after, "x\n");
    let assumed = edited.hunks[0].assumed.as_ref().expect("conditional");
    assert_eq!(assumed.after, vec!["build.sh".to_string()]);
    assert!(assumed.before.is_empty());

    std::fs::write(dir.join("a.txt"), "x\n").expect("write");
    edits
        .finished("c1", &serde_json::json!({}))
        .expect("checked");
    let rows = outcomes(&dir);
    assert_eq!(rows[0]["outcome"], "agreed");
    assert_eq!(rows[0]["assumed"]["after"][0], "build.sh");
}

/// Either the evaluator or the program assumed harmless made the difference, so
/// the divergence is kept with its assumption and is not a finding.
#[test]
fn a_conditional_prediction_that_diverged_is_kept_apart_from_findings() {
    let dir = scratch("doubted");
    let edits = Edits::new(dir.join("store"));
    edits
        .before("s1", "c1", "echo x > a.txt; ./build.sh", at(&dir))
        .expect("predicted");
    std::fs::write(dir.join("a.txt"), "built\n").expect("write");
    let Came { diverged, .. } = edits
        .finished("c1", &serde_json::json!({}))
        .expect("checked");
    assert_eq!(diverged.paths.len(), 1, "the drawn change did not happen");
    assert!(!dir.join("store/findings.jsonl").exists());
    let kept = std::fs::read_to_string(dir.join("store/conditional.jsonl")).expect("kept");
    let row: serde_json::Value = serde_json::from_str(kept.trim()).expect("json");
    assert_eq!(row["actual"], "built\n");
    assert_eq!(row["assumed"]["after"][0], "build.sh");
    assert_eq!(row["command"], "echo x > a.txt; ./build.sh");
}

/// A directory the evaluator lists is read from disk, used, and kept with the
/// row, so the prediction can be made again.
#[test]
fn a_listed_directory_is_used_and_kept_with_the_row() {
    let dir = scratch("listed");
    std::fs::write(dir.join("b.txt"), "B").expect("seed");
    std::fs::write(dir.join("a.txt"), "A").expect("seed");
    let edits = Edits::new(dir.join("store"));
    let edited = edits
        .before(
            "s1",
            "c1",
            "python3 - <<'PY'\nimport glob\nopen('o', 'w').write(','.join(sorted(glob.glob('*.txt'))))\nfor p in glob.glob('*.txt'):\n    open('log', 'a').write(p)\nPY",
            at(&dir),
        )
        .expect("predicted");
    assert_eq!(edited.hunks[0].after, "a.txt,b.txt");
    let kept =
        std::fs::read_to_string(dir.join("store/refused.jsonl")).expect("the loop is refused");
    let row: serde_json::Value = serde_json::from_str(kept.trim()).expect("json");
    let mut names: Vec<String> =
        serde_json::from_value(row["dirs"][at(&dir)].clone()).expect("the listing kept");
    names.sort();
    assert!(
        names.contains(&"a.txt".to_string()) && names.contains(&"b.txt".to_string()),
        "{names:?}"
    );
}

/// A file an undecided `if` leaves one of several texts is drawn once per text,
/// and agrees when it holds any of them.
#[test]
fn a_file_one_of_several_texts_is_drawn_per_text_and_agrees_on_any() {
    let dir = scratch("alternatives");
    std::fs::write(dir.join("f"), "x\n").expect("seed");
    std::fs::write(dir.join("o"), "old\n").expect("seed");
    let edits = Edits::new(dir.join("store"));
    // A permission sight does not decide.
    let command = "if [ -r f ]; then echo a > o; else echo b > o; fi";
    let edited = edits
        .before("s1", "c1", command, at(&dir))
        .expect("predicted");
    let drawn: Vec<(usize, usize, &str)> = edited
        .hunks
        .iter()
        .map(|hunk| {
            let alternative = hunk.alternative.expect("one of several");
            (alternative.at, alternative.of, hunk.after.as_str())
        })
        .collect();
    assert_eq!(drawn.len(), 2, "{drawn:?}");
    assert!(drawn.iter().all(|(_, of, _)| *of == 2));

    std::fs::write(dir.join("o"), "b\n").expect("write");
    let Came { diverged, .. } = edits
        .finished("c1", &serde_json::json!({}))
        .expect("checked");
    assert!(diverged.paths.is_empty());
    let rows = outcomes(&dir);
    assert_eq!(rows[0]["outcome"], "agreed");
    assert_eq!(rows[0]["of"], 2);

    edits
        .before("s1", "c2", command, at(&dir))
        .expect("predicted");
    std::fs::write(dir.join("o"), "c\n").expect("write");
    let Came { diverged, .. } = edits
        .finished("c2", &serde_json::json!({}))
        .expect("checked");
    assert_eq!(diverged.paths.len(), 1);
    let findings = std::fs::read_to_string(dir.join("store/findings.jsonl")).expect("kept");
    let finding: serde_json::Value = serde_json::from_str(findings.trim()).expect("json");
    assert_eq!(finding["actual"], "c\n");
    assert_eq!(finding["alternatives"].as_array().map(Vec::len), Some(2));
}

/// A file the command names that the evaluator did not ask for is kept with
/// the row too, as it was before the call: a later evaluator replays on it.
#[test]
fn a_file_the_command_names_is_kept_with_the_row() {
    let dir = scratch("named");
    std::fs::write(dir.join("in.txt"), "before\n").expect("seed");
    let edits = Edits::new(dir.join("store"));
    // `./tool` withdraws what came before, so the row is a refusal; the
    // evaluator never reads `in.txt`, and the reconstruction names it.
    edits.before("s1", "c1", "echo x > out; ./tool; cat in.txt", at(&dir));
    let kept = std::fs::read_to_string(dir.join("store/refused.jsonl")).expect("kept");
    let row: serde_json::Value = serde_json::from_str(kept.trim()).expect("json");
    assert_eq!(
        row["files"][dir.join("in.txt").display().to_string()],
        "before\n",
        "{row}"
    );
}

#[test]
fn a_file_named_through_a_symlink_is_predicted_under_its_real_path() {
    let dir = scratch("linked");
    std::fs::create_dir_all(dir.join("real/src")).expect("tree");
    std::os::unix::fs::symlink(dir.join("real"), dir.join("link")).expect("link");
    std::fs::write(dir.join("real/src/a.txt"), "one\n").expect("seed");
    let real = dir.canonicalize().expect("there").join("real/src/a.txt");
    let edits = Edits::new(dir.join("store"));

    // Appended to by both spellings: one file, drawn once, under its real path.
    let command = format!(
        "echo two >> {}/real/src/a.txt; cd link && echo three >> src/a.txt",
        at(&dir)
    );
    let edited = edits
        .before("s1", "c1", &command, at(&dir))
        .expect("predicted");
    assert_eq!(edited.hunks.len(), 1, "{:?}", edited.hunks);
    assert_eq!(edited.hunks[0].path, real.to_str().expect("utf-8"));
    assert_eq!(edited.hunks[0].after, "one\ntwo\nthree\n");

    // And checked there: what the command leaves agrees.
    std::fs::write(&real, "one\ntwo\nthree\n").expect("write");
    let Came { diverged, .. } = edits
        .finished("c1", &serde_json::json!({}))
        .expect("checked");
    assert!(diverged.paths.is_empty(), "{:?}", diverged.paths);
}
