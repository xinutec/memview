//! What was done for a message, folded from a transcript, the console's record of
//! edits, and git.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use console::did::{Dids, Done, Of, Part, Row, Told};
use serde_json::{Value, json};

const SESSION: &str = "11111111-2222-3333-4444-555555555555";

/// One session's files, in a directory of their own.
struct Session {
    dir: PathBuf,
    /// Seconds since the first line, which each line moves on by one.
    clock: u64,
    /// The repositories the console knows of.
    repos: Vec<String>,
}

impl Session {
    fn new(name: &str) -> Self {
        // Not the temporary directory: what is written there counts as nothing kept.
        let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("did-{name}"));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("edits")).expect("a directory");
        // A repository's top, as far as naming a file by its repository goes.
        std::fs::create_dir_all(dir.join(".git")).expect("a directory");
        Self {
            dir,
            clock: 0,
            repos: Vec::new(),
        }
    }

    fn path(&self, name: &str) -> String {
        self.dir.join(name).to_str().expect("utf-8").to_string()
    }

    fn append(&self, name: &str, row: &Value) {
        use std::io::Write as _;
        let file = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(self.dir.join(name));
        writeln!(file.expect("opens"), "{row}").expect("writes");
    }

    /// One transcript line, and the byte it begins at.
    fn line(&mut self, mut row: Value) -> u64 {
        let at = self.end();
        self.clock += 1;
        // Now, so a commit made during the test was made by the call before it.
        let when = time::OffsetDateTime::now_utc() - time::Duration::hours(1)
            + time::Duration::seconds(self.clock as i64);
        let stamp = when.format(&time::format_description::well_known::Rfc3339);
        row["timestamp"] = json!(stamp.expect("formats"));
        row["cwd"] = json!(self.path(""));
        self.append("t.jsonl", &row);
        at
    }

    fn says(&mut self, id: &str, text: &str) -> u64 {
        self.line(json!({"type": "user", "uuid": id, "message": {"content": text}}))
    }

    fn calls(&mut self, id: &str, tool: &str, input: Value) {
        let block = json!({"type": "tool_use", "id": id, "name": tool, "input": input});
        self.line(json!({"type": "assistant", "message": {"content": [block]}}));
    }

    fn runs(&mut self, id: &str, command: &str) {
        self.calls(
            id,
            "Bash",
            json!({"command": command, "description": "a sentence"}),
        );
    }

    fn returns(&mut self, id: &str, ok: bool, text: &str, answer: Value) {
        let block =
            json!({"type": "tool_result", "tool_use_id": id, "is_error": !ok, "content": text});
        self.line(json!({
            "type": "user", "uuid": format!("r-{id}"),
            "message": {"content": [block]}, "toolUseResult": answer
        }));
    }

    /// What the console predicted a call to change in one file, and what became of it.
    fn predicts(&self, call: &str, name: &str, before: &str, after: &str, outcome: &str) {
        let path = self.path(name);
        let hunk = json!({"path": path, "before": before, "after": after});
        self.append(
            &format!("edits/{SESSION}.jsonl"),
            &json!({"call": call, "hunks": [hunk]}),
        );
        self.append(
            "edits/outcomes.jsonl",
            &json!({"at": "", "session": SESSION, "call": call, "path": path, "outcome": outcome}),
        );
    }

    /// The byte the next line begins at.
    fn end(&self) -> u64 {
        std::fs::metadata(self.dir.join("t.jsonl")).map_or(0, |meta| meta.len())
    }

    /// A compaction: its summary, as the person's words, and the lines from byte
    /// `from` on again below it, as they were.
    fn compacts(&mut self, from: u64) {
        let path = self.dir.join("t.jsonl");
        let written = std::fs::read_to_string(&path).expect("reads");
        self.line(json!({"type": "user", "uuid": "summary", "isCompactSummary": true, "message": {"content": "This session is being continued"}}));
        let so_far = std::fs::read_to_string(&path).expect("reads");
        std::fs::write(&path, so_far + &written[from as usize..]).expect("writes");
    }

    fn since(&self, dids: &Dids, from: u64, to: Option<u64>) -> Vec<Done> {
        let (transcript, edits) = (self.dir.join("t.jsonl"), self.dir.join("edits"));
        dids.since(&self.of(&transcript, &edits), from, to)
    }

    /// The message at byte `at`, and one row of it whole.
    fn told(&self, dids: &Dids, at: u64, row: Option<(Part, &str)>) -> Option<Told> {
        let (transcript, edits) = (self.dir.join("t.jsonl"), self.dir.join("edits"));
        let row = row.map(|(part, key)| Row {
            part,
            key: key.to_string(),
        });
        dids.one(&self.of(&transcript, &edits), at, row.as_ref())
    }

    fn of<'a>(&'a self, transcript: &'a Path, edits: &'a Path) -> Of<'a> {
        Of {
            session: SESSION,
            transcript,
            edits,
            repos: &self.repos,
        }
    }

    /// A repository of its own in `name`, with one commit, made long ago.
    fn repo(&mut self, name: &str) {
        self.repos.push(self.path(name));
        self.git(name, &["init", "-q", "-b", "main"]);
        self.git(name, &["commit", "-q", "--allow-empty", "-m", "first"]);
    }

    fn git(&self, name: &str, args: &[&str]) -> String {
        std::fs::create_dir_all(self.dir.join(name)).expect("a directory");
        let old = args.last() == Some(&"first");
        let out = std::process::Command::new("git")
            .args(["-c", "user.name=a", "-c", "user.email=a@example.org"])
            .args(["-c", "core.hooksPath=/dev/null", "-C", &self.path(name)])
            .args(args)
            // A gate runs these inside a commit, which exports its own repository.
            .env_remove("GIT_DIR")
            .env_remove("GIT_INDEX_FILE")
            .env_remove("GIT_WORK_TREE")
            .envs(old.then_some(("GIT_COMMITTER_DATE", "2026-01-01T00:00:00Z")))
            .output()
            .expect("git runs");
        assert!(out.status.success(), "{args:?}: {out:?}");
        String::from_utf8_lossy(&out.stdout).trim().to_string()
    }
}

/// A file's changed regions, before and after.
fn regions(file: &console::did::Changed) -> Vec<(&str, &str)> {
    let hunks = file.hunks.iter();
    hunks
        .map(|hunk| (hunk.before.as_str(), hunk.after.as_str()))
        .collect()
}

/// Each message, and how many calls were made for it.
fn calls(all: &[Done]) -> Vec<(&str, usize)> {
    all.iter()
        .map(|did| (did.said.as_str(), did.calls))
        .collect()
}

/// The page in words, as one text.
fn drawn(did: &Done) -> String {
    let mut out = format!("{}: {} calls, {} failed\n", did.said, did.calls, did.failed);
    for one in &did.changed {
        let name = one.path.rsplit('/').next().unwrap_or_default();
        let repo = one.repo.as_deref().unwrap_or("-");
        let _ = writeln!(
            out,
            "{repo} {name} +{} -{} {:?}",
            one.added, one.removed, one.calls
        );
    }
    for one in &did.checked {
        let runs: Vec<String> = one
            .runs
            .iter()
            .map(|ran| match ran.ok {
                None => "?".to_string(),
                Some(true) => format!("✓ {}", ran.says),
                Some(false) => format!("✗ {}", ran.says),
            })
            .collect();
        let _ = writeln!(out, "{}: {}", one.name, runs.join(", "));
    }
    for one in &did.commits {
        let _ = writeln!(
            out,
            "{}: {} ({} files) by {}",
            one.repo, one.subject, one.files, one.call
        );
    }
    for one in &did.outside {
        let at = if one.at.is_empty() { "" } else { " " };
        let _ = writeln!(
            out,
            "{}{at}{} {:?} by {:?}, {} failed",
            one.did, one.at, one.on, one.calls, one.failed
        );
    }
    out
}

#[test]
fn a_message_holds_what_was_done_until_the_next() {
    let mut s = Session::new("whole");
    // The end of an earlier instruction, before any message read here.
    s.runs("c0", "git push");
    s.returns("c0", true, "", json!({}));
    s.says("m1", "Fix the list\nand the rest");
    s.runs(
        "c1",
        "python3 fix.py && cargo test -p console 2>&1 | tail -3",
    );
    s.predicts("c1", "src/a.rs", "one\ntwo\n", "one\n2\n", "agreed");
    s.returns(
        "c1",
        false,
        "test result: FAILED. 3 passed; 1 failed; 0 ignored",
        json!({}),
    );
    s.runs("c2", "cargo test -p console 2>&1 | tail -3 && git push");
    s.returns(
        "c2",
        true,
        "test result: ok. 4 passed; 0 failed; 0 ignored",
        json!({}),
    );
    s.says("m2", "Thanks");
    s.says("m3", "And the other?");
    s.runs("c3", "git status");
    let all = s.since(&Dids::default(), 0, None);
    // A message nothing was done for says nothing.
    assert_eq!(all.len(), 2);
    assert_eq!(
        drawn(&all[0]),
        "Fix the list and the rest: 2 calls, 1 failed\n\
         did-whole a.rs +1 -1 [\"c1\"]\n\
         tests of console: ✗ 1 failed, 3 passed, ✓ 4 passed\n\
         Pushed [\"did-whole\"] by [\"c2\"], 0 failed\n"
    );
    assert_eq!((all[1].calls, all[1].running), (1, 1));
}

/// The console draws a change before a command runs, and the command can hang or
/// be stopped: only a file seen to end as predicted was changed.
#[test]
fn a_prediction_nothing_confirmed_is_not_a_change() {
    let mut s = Session::new("unseen");
    s.says("m1", "Go");
    for (call, outcome) in [("c1", "unchecked"), ("c2", "diverged"), ("c3", "agreed")] {
        s.runs(call, "./edit.sh");
        s.predicts(call, &format!("{call}.rs"), "", "a\n", outcome);
        s.returns(call, true, "", json!({}));
    }
    let all = s.since(&Dids::default(), 0, None);
    assert_eq!(
        drawn(&all[0]),
        "Go: 3 calls, 0 failed\ndid-unseen c3.rs +1 -0 [\"c3\"]\n"
    );
}

/// What was seen in the files once a call had run stands for what was predicted.
#[test]
fn a_change_seen_after_its_call_is_one_whatever_was_predicted() {
    let mut s = Session::new("seen");
    s.says("m1", "Go");
    s.runs("c1", "./edit.sh");
    s.predicts("c1", "a.rs", "", "a\n", "diverged");
    let hunk = json!({"path": s.path("a.rs"), "before": "", "after": "a\nb\n"});
    let seen = json!({"call": "c1", "hunks": [hunk], "seen": true});
    s.append(&format!("edits/{SESSION}.jsonl"), &seen);
    s.returns("c1", true, "", json!({}));
    let all = s.since(&Dids::default(), 0, None);
    assert_eq!(
        drawn(&all[0]),
        "Go: 1 calls, 0 failed\ndid-seen a.rs +2 -0 [\"c1\"]\n"
    );
}

#[test]
fn a_file_is_its_change_over_every_call() {
    let mut s = Session::new("net");
    s.says("m1", "Go");
    let steps = [
        ("c1", "a\nb\nc\n", "a\nB\nc\n"),
        // Into the region the first one wrote; then a wider one around it.
        ("c2", "B\nc\n", "B2\nc\n"),
        ("c3", "0\na\nB2\nc\n", "0\na\nB3\nc\n"),
        // Elsewhere, and then taken back whole.
        ("c4", "x\n", "y\n"),
        ("c5", "y\n", "x\n"),
    ];
    for (call, before, after) in steps {
        s.runs(call, "./edit.sh");
        s.predicts(call, "a.rs", before, after, "agreed");
        s.returns(call, true, "", json!({}));
    }
    let dids = Dids::default();
    let told = s
        .told(&dids, 0, Some((Part::Changed, &*s.path("a.rs"))))
        .expect("told");
    let [changed] = &told.did.changed[..] else {
        panic!("{:?}", told.did.changed);
    };
    assert_eq!(regions(changed), [("0\na\nb\nc\n", "0\na\nB3\nc\n")]);
    assert_eq!((changed.added, changed.removed), (1, 1));
    // Every call it names comes with it: made, returned, and what it changed.
    assert_eq!(told.events.len(), 15);
    // And neither its change nor its calls where only the rows are asked for.
    let told = s.told(&dids, 0, None).expect("told");
    assert_eq!((told.did.changed[0].added, told.events.len()), (1, 0));
    assert!(told.did.changed[0].hunks.is_empty());
}

/// What is done in one place is one act there, whatever it was done to.
#[test]
fn an_act_says_where_it_was_done() {
    let mut s = Session::new("where");
    s.says("m1", "Go");
    for (call, command) in [
        ("c1", "ssh isis 'systemctl restart a'"),
        ("c2", "ssh isis 'systemctl restart b'; systemctl restart c"),
        ("c3", "./deploy.sh home && ./deploy.sh life"),
        ("c4", "adb -s 10.0.0.9:5555 shell input tap 1 2"),
    ] {
        s.runs(call, command);
        s.returns(call, call != "c4", "", json!({}));
    }
    let all = s.since(&Dids::default(), 0, None);
    assert_eq!(
        drawn(&all[0]),
        "Go: 4 calls, 1 failed\n\
         Restarted on isis [\"a\", \"b\"] by [\"c1\", \"c2\"], 0 failed\n\
         Restarted [\"c\"] by [\"c2\"], 0 failed\n\
         Ran deploy.sh in did-where [\"home\", \"life\"] by [\"c3\", \"c3\"], 0 failed\n\
         Tapped the screen on 10.0.0.9 [] by [\"c4\"], 1 failed\n"
    );
    let told = s.told(
        &Dids::default(),
        0,
        Some((Part::Outside, "Restarted on isis")),
    );
    assert_eq!(told.expect("told").events.len(), 4);
}

/// One row of a page is opened at a time, and the others may be hundreds.
#[test]
fn a_row_comes_with_its_own_calls_and_no_others() {
    let mut s = Session::new("row");
    s.says("m1", "Go");
    for (call, command) in [("c1", "./edit.sh"), ("c2", "./edit.sh"), ("c3", "git push")] {
        s.runs(call, command);
        s.predicts(call, &format!("{call}.rs"), "", "a\n", "agreed");
        s.returns(call, true, "", json!({}));
    }
    s.runs("c4", "cargo test && kubectl rollout restart deploy/x");
    s.returns("c4", true, "", json!({}));
    let dids = Dids::default();
    let calls = |part, key: &str| {
        let told = s.told(&dids, 0, Some((part, key))).expect("told");
        let whole = told.did.changed.iter().filter(|one| !one.hunks.is_empty());
        let mut calls: Vec<String> = Vec::new();
        for timed in told.events {
            if let console::protocol::Event::Tool { id, .. } = timed.event {
                calls.push(id);
            }
        }
        (whole.count(), calls.join(" "))
    };
    let c2 = s.path("c2.rs");
    assert_eq!(calls(Part::Changed, &c2), (1, "c2".to_string()));
    assert_eq!(calls(Part::Checked, "did-row:tests"), (0, "c4".to_string()));
    assert_eq!(calls(Part::Outside, "Pushed"), (0, "c3".to_string()));
    assert_eq!(calls(Part::Outside, "no such act"), (0, String::new()));
}

#[test]
fn an_edit_tool_says_what_it_changed_itself() {
    let mut s = Session::new("tools");
    s.says("m1", "Go");
    let (new, old) = (s.path("new.md"), s.path("old.md"));
    s.calls(
        "c1",
        "Write",
        json!({"file_path": new, "content": "a\nb\n"}),
    );
    s.returns(
        "c1",
        true,
        "",
        json!({"type": "create", "filePath": new, "content": "a\nb\n", "structuredPatch": []}),
    );
    s.calls(
        "c2",
        "Edit",
        json!({"file_path": old, "old_string": "x", "new_string": "y"}),
    );
    let patch = json!([{"oldStart": 1, "oldLines": 2, "newStart": 1, "newLines": 2, "lines": [" k", "-x", "+y"]}]);
    s.returns(
        "c2",
        true,
        "",
        json!({"filePath": old, "oldString": "x", "newString": "y", "structuredPatch": patch}),
    );
    s.calls(
        "c3",
        "Edit",
        json!({"file_path": old, "old_string": "q", "new_string": "r"}),
    );
    s.returns(
        "c3",
        false,
        "String to replace not found",
        json!("Error: not found"),
    );
    s.calls(
        "c4",
        "mcp__claude_ai_Gmail__create_draft",
        json!({"to": "a"}),
    );
    s.returns("c4", true, "", json!([]));
    let all = s.since(&Dids::default(), 0, None);
    assert_eq!(
        drawn(&all[0]),
        "Go: 4 calls, 1 failed\n\
         did-tools new.md +2 -0 [\"c1\"]\n\
         did-tools old.md +1 -1 [\"c2\"]\n\
         Created draft in Gmail [] by [\"c4\"], 0 failed\n"
    );
}

/// Git says what a commit holds; a file in it no call explains is listed, as
/// changed by a step nobody could follow.
#[test]
fn a_commit_is_gits_word_and_so_are_the_files_nobody_followed() {
    let mut s = Session::new("commit");
    s.repo("r");
    let before = s.git("r", &["rev-parse", "--short", "HEAD"]);
    s.says("m1", "Go");
    std::fs::write(s.dir.join("r/a.rs"), "a\n").expect("writes");
    std::fs::write(s.dir.join("r/b.rs"), "b\nb\n").expect("writes");
    let root = s.git("r", &["rev-parse", "--show-toplevel"]);
    s.git("r", &["add", "-A"]);
    s.runs(
        "c1",
        "cd r && ./both.sh && git add -A && git commit -q -m 'fix: both' && git log --oneline -2",
    );
    s.git("r", &["commit", "-q", "-m", "fix: both"]);
    let sha = s.git("r", &["rev-parse", "--short", "HEAD"]);
    // As the console names it: with every symlink on the way followed.
    s.append(
        &format!("edits/{SESSION}.jsonl"),
        &json!({"call": "c1", "hunks": [{"path": format!("{root}/a.rs"), "before": "", "after": "a\n"}]}),
    );
    s.append(
        "edits/outcomes.jsonl",
        &json!({"session": SESSION, "call": "c1", "path": format!("{root}/a.rs"), "outcome": "agreed"}),
    );
    s.returns(
        "c1",
        true,
        &format!("{sha} fix: both\n{before} first"),
        json!({}),
    );
    // A look at the log makes no commit; and one that failed made none, though the
    // look after it prints the last there was.
    s.runs("c2", "cd r && git log --oneline -1");
    s.returns("c2", true, &format!("{sha} fix: both"), json!({}));
    s.runs(
        "c3",
        "cd r && git commit -q -F words.txt; git log --oneline -1",
    );
    s.returns("c3", true, &format!("{before} first"), json!({}));
    let all = s.since(&Dids::default(), 0, None);
    assert_eq!(
        drawn(&all[0]),
        "Go: 3 calls, 0 failed\n\
         r a.rs +1 -0 [\"c1\"]\n\
         r b.rs +2 -0 []\n\
         r: fix: both (2 files) by c1\n"
    );
}

/// A step nobody could follow may have changed a file beside the ones followed: a
/// commit that holds it says what became of it, whole.
#[test]
fn a_committed_file_changed_as_git_says_and_since_as_the_calls_do() {
    let mut s = Session::new("held");
    s.repo("r");
    let root = s.git("r", &["rev-parse", "--show-toplevel"]);
    let write = |s: &Session, text: &str| std::fs::write(s.dir.join("r/a.rs"), text);
    write(&s, "one\ntwo\n").expect("writes");
    s.git("r", &["add", "-A"]);
    s.git("r", &["commit", "-q", "-m", "first"]);
    let edits = |s: &Session, call: &str, before: &str, after: &str| {
        let path = format!("{root}/a.rs");
        s.append(
            &format!("edits/{SESSION}.jsonl"),
            &json!({"call": call, "hunks": [{"path": path, "before": before, "after": after}]}),
        );
        s.append(
            "edits/outcomes.jsonl",
            &json!({"session": SESSION, "call": call, "path": path, "outcome": "agreed"}),
        );
    };
    let commits = |s: &mut Session, call: &str, how: &[&str]| {
        s.runs(
            call,
            "cd r && git add -A && git commit -q -m 'both' && git log --oneline -1",
        );
        s.git("r", &["add", "-A"]);
        s.git("r", how);
        let sha = s.git("r", &["rev-parse", "--short", "HEAD"]);
        s.returns(call, true, &format!("{sha} both"), json!({}));
    };
    s.says("m1", "Go");
    // One line followed, then three that were not, and a file of its own.
    s.runs("c1", "cd r && ./edit.sh && ./generate.sh");
    edits(&s, "c1", "one\ntwo\n", "one\n2\n");
    s.returns("c1", true, "", json!({}));
    write(&s, "one\n2\nx\n").expect("writes");
    std::fs::write(s.dir.join("r/b.rs"), "b\n").expect("writes");
    commits(&mut s, "c2", &["commit", "-q", "-m", "both"]);
    let dids = Dids::default();
    let row = |s: &Session, name: &str| {
        let path = format!("{root}/{name}");
        let told = s
            .told(&dids, 0, Some((Part::Changed, &path)))
            .expect("told");
        let mut files = told.did.changed.into_iter();
        files.find(|file| file.path == path).expect("listed")
    };
    let a = row(&s, "a.rs");
    assert_eq!(
        (a.added, a.removed, a.calls.join(" ")),
        (2, 1, "c1".to_string())
    );
    assert_eq!(regions(&a), [("one\ntwo\n", "one\n2\nx\n")]);
    // Known from the commit alone, and drawn from it.
    let b = row(&s, "b.rs");
    assert_eq!((b.added, b.calls.len()), (1, 0));
    assert_eq!(regions(&b), [("", "b\n")]);
    // Made again, it is counted once.
    write(&s, "one\n2\nx\ny\n").expect("writes");
    commits(&mut s, "c3", &["commit", "-q", "--amend", "-m", "both"]);
    assert_eq!(row(&s, "a.rs").added, 3);
    // What came after it is beside it.
    s.runs("c4", "cd r && ./edit.sh");
    edits(&s, "c4", "one\n", "eins\n");
    s.returns("c4", true, "", json!({}));
    let a = row(&s, "a.rs");
    assert_eq!(
        (a.added, a.removed, a.calls.join(" ")),
        (4, 2, "c1 c4".to_string())
    );
    assert_eq!(regions(&a).last(), Some(&("one\n", "eins\n")));
}

/// A check that failed, and that the work's commit gate then passed, does not stand
/// failed; one in another repository does.
#[test]
fn a_gate_that_passed_since_answers_for_an_earlier_failure() {
    let mut s = Session::new("gated");
    for repo in ["r", "q"] {
        std::fs::create_dir_all(s.dir.join(repo).join(".git")).expect("a repository");
    }
    let says = |s: &mut Session, call: &str, command: &str, ok, printed: &str| {
        s.runs(call, command);
        s.returns(call, ok, printed, json!({}));
    };
    let gate = "✓ r gate passed (12 checks, 1m 2s wall, 2m of rows)\n[main 1234567] fix";
    s.says("m1", "Go");
    says(
        &mut s,
        "c1",
        "cd r && cargo test",
        false,
        "test result: FAILED. 3 passed; 1 failed; 0 ignored",
    );
    says(
        &mut s,
        "c2",
        "cd q && cargo test",
        false,
        "test result: FAILED. 1 passed; 2 failed; 0 ignored",
    );
    says(&mut s, "c3", "cd r && git commit -m fix", true, gate);
    says(
        &mut s,
        "c4",
        "cd r && cargo clippy",
        false,
        "error: could not compile `r` (lib) due to 1 previous error",
    );
    let all = s.since(&Dids::default(), 0, None);
    let stands: Vec<_> = all[0]
        .checked
        .iter()
        .map(|one| {
            let repo = one.repo.as_deref().unwrap_or("-");
            (one.name.as_str(), repo, one.runs.len(), one.gated)
        })
        .collect();
    assert_eq!(
        stands,
        [
            // The same words in two repositories are two checks.
            ("tests", "r", 1, true),
            ("tests", "q", 1, false),
            ("commit gate", "r", 1, false),
            // And one that failed after it still stands.
            ("clippy", "r", 1, false),
        ]
    );
}

/// A worktree is a checkout of its repository, whatever its directory is called.
#[test]
fn a_file_changed_in_two_checkouts_is_one() {
    let mut s = Session::new("worktree");
    s.repo("r");
    s.git("r", &["worktree", "add", "-q", "--detach", "../w"]);
    s.says("m1", "Go");
    for (call, name) in [
        ("c1", "w/src/a.rs"),
        ("c2", "r/src/a.rs"),
        ("c3", "w/src/a.rs"),
    ] {
        s.runs(call, "cd w && ./edit.sh");
        s.predicts(call, name, "", &format!("{call}\n"), "agreed");
        s.returns(call, true, "", json!({}));
    }
    s.runs("c4", "cd w && cargo test");
    s.returns(
        "c4",
        true,
        "test result: ok. 1 passed; 0 failed; 0 ignored",
        json!({}),
    );
    let all = s.since(&Dids::default(), 0, None);
    assert_eq!(
        drawn(&all[0]),
        "Go: 4 calls, 0 failed\n\
         r a.rs +3 -0 [\"c1\", \"c2\", \"c3\"]\n\
         tests: ✓ 1 passed\n"
    );
    let file = &all[0].changed[0];
    assert_eq!(file.within.as_deref(), Some("src/a.rs"));
    assert_eq!(all[0].checked[0].repo.as_deref(), Some("r"));
}

/// A worktree goes when its work is done. What was committed there is in the repository
/// it was of, and its files are of that repository still.
#[test]
fn a_commit_made_in_a_worktree_since_removed_is_found() {
    let mut s = Session::new("removed");
    s.repo("other");
    s.repo("r");
    s.git("r", &["worktree", "add", "-q", "--detach", "../w"]);
    s.says("m1", "Go");
    for (call, name) in [("c1", "w/src/a.rs"), ("c2", "w/b.rs")] {
        s.runs(call, "cd w && ./edit.sh");
        s.predicts(call, name, "", "one\n", "agreed");
        s.returns(call, true, "", json!({}));
    }
    std::fs::create_dir_all(s.dir.join("w/src")).expect("a directory");
    std::fs::write(s.dir.join("w/src/a.rs"), "one\n").expect("writes");
    s.runs("c3", "cd w && git add src/a.rs && git commit -m 'a file'");
    s.git("w", &["add", "src/a.rs"]);
    let said = s.git("w", &["commit", "-m", "a file"]);
    s.returns("c3", true, &said, json!({}));
    let page = "Go: 3 calls, 0 failed\n\
         r a.rs +1 -0 [\"c1\"]\n\
         r b.rs +1 -0 [\"c2\"]\n\
         r: a file (1 files) by c3\n";
    assert_eq!(drawn(&s.since(&Dids::default(), 0, None)[0]), page);

    s.git("r", &["worktree", "remove", "--force", "../w"]);
    let all = s.since(&Dids::default(), 0, None);
    assert_eq!(drawn(&all[0]), page, "the same once it is gone");
    assert_eq!(all[0].changed[0].within.as_deref(), Some("src/a.rs"));
}

/// A commit a script made is known by git's own words, where it printed them.
#[test]
fn a_scripts_commit_is_found_by_what_git_printed() {
    let mut s = Session::new("script");
    s.repo("r");
    s.says("m1", "Go");
    s.runs("c1", "cd r && ./ship.sh");
    s.git("r", &["commit", "-q", "--allow-empty", "-m", "ship it"]);
    let sha = s.git("r", &["rev-parse", "--short", "HEAD"]);
    s.returns(
        "c1",
        true,
        &format!("[main {sha}] ship it\n 1 file changed"),
        json!({}),
    );
    let all = s.since(&Dids::default(), 0, None);
    assert_eq!(
        drawn(&all[0]),
        "Go: 1 calls, 0 failed\nr: ship it (0 files) by c1\n"
    );
}

#[test]
fn a_background_call_is_heard_from_its_file_or_from_whoever_read_it() {
    let mut s = Session::new("background");
    let (kept, swept) = (s.path("tasks-kept.output"), s.path("tasks-swept.output"));
    std::fs::write(&kept, "test result: ok. 9 passed; 0 failed; 0 ignored\n").expect("writes");
    s.says("m1", "Go");
    let running = |path: &str| {
        format!(
            "Command running in background with ID: x. Output is being written to: {path}. You will be notified."
        )
    };
    for (call, path) in [("c1", &kept), ("c2", &swept)] {
        s.runs(call, "cargo test -p console");
        s.returns(
            call,
            true,
            &running(path),
            json!({"backgroundTaskId": call}),
        );
    }
    let dids = Dids::default();
    let all = s.since(&dids, 0, None);
    assert_eq!((all[0].running, drawn(&all[0]).contains("?, ?")), (2, true));
    // Its end is told under a later message, and is still its own.
    s.says("m2", "Meanwhile?");
    for call in ["c1", "c2"] {
        s.line(json!({"type": "user", "uuid": format!("n-{call}"), "message": {"content": format!(
            "<task-notification>\n<task-id>{call}</task-id>\n<tool-use-id>{call}</tool-use-id>\n<status>completed</status>\n</task-notification>"
        )}}));
    }
    s.runs("c3", &format!("tail -3 {swept}"));
    s.returns(
        "c3",
        true,
        "test result: ok. 8 passed; 0 failed; 0 ignored",
        json!({}),
    );
    let words = "Go: 2 calls, 0 failed\ntests of console: ✓ 9 passed, ✓ ";
    assert!(drawn(&s.since(&dids, 0, None)[0]).starts_with(words));
    // By itself too: its fold reads on past the next message for its calls' ends.
    let by_itself = s.since(&Dids::default(), 0, Some(1));
    assert_eq!(by_itself.len(), 1);
    assert!(
        drawn(&by_itself[0]).starts_with(words),
        "{}",
        drawn(&by_itself[0])
    );
}

/// A compaction writes its summary as the person's words, and the last stretch of
/// the conversation again below it: neither begins anything.
#[test]
fn a_compaction_does_not_split_what_was_done() {
    let mut s = Session::new("compacted");
    s.says("m1", "First");
    s.runs("c1", "git status");
    s.returns("c1", true, "", json!({}));
    let middle = s.end();
    s.runs("c2", "git status");
    s.returns("c2", true, "", json!({}));
    s.says("m2", "Second");
    let second = s.end();
    s.runs("c3", "git status");
    s.returns("c3", true, "", json!({}));
    s.compacts(middle);
    s.runs("c4", "git status");
    s.returns("c4", true, "", json!({}));
    let all = s.since(&Dids::default(), 0, None);
    assert_eq!(calls(&all), [("First", 2), ("Second", 2)]);
    // Nor where the reading begins with the second, so that the first's call is
    // copied in without having been read.
    let all = s.since(&Dids::default(), second, None);
    assert_eq!(calls(&all), [("Second", 2)]);
}

/// The screen opens on the end of a conversation, which one long piece of work can
/// fill many times over: what is done there is still its message's.
#[test]
fn a_stretch_begins_with_the_message_it_is_in_the_middle_of() {
    let mut s = Session::new("middle");
    s.says("m1", "First");
    s.runs("c1", "git status");
    let first = s.end();
    s.returns("c1", true, "", json!({}));
    let second = s.says("m2", "Second");
    s.runs("c2", "git status");
    s.returns("c2", true, "", json!({}));
    let later = s.end();
    s.runs("c3", "git status");
    s.returns("c3", true, "", json!({}));
    s.says("m3", "Third");
    s.runs("c4", "git status");
    let dids = Dids::default();
    let all = s.since(&dids, later, None);
    assert_eq!(calls(&all), [("Second", 2), ("Third", 1)]);
    // The page before it, and one that begins with a message.
    let page = s.since(&dids, first, Some(later));
    assert_eq!(calls(&page), [("First", 1), ("Second", 2)]);
    let page = s.since(&dids, second, Some(later));
    assert_eq!(calls(&page), [("Second", 2)]);
    // Asked for from past the end, as after a file was replaced: the last one.
    let all = s.since(&Dids::default(), u64::MAX, None);
    assert_eq!(calls(&all), [("Third", 1)]);
    // What is held now reaches further back than this asks.
    assert_eq!(s.since(&dids, first, None).len(), 3);
    let all = s.since(&dids, later, None);
    assert_eq!(calls(&all), [("Second", 2), ("Third", 1)]);
}

/// A page opened by itself asks again while the work goes on: what was read for it
/// is not read again.
#[test]
fn the_latest_message_asked_for_alone_is_read_on() {
    let mut s = Session::new("alone");
    s.says("m1", "Go");
    s.runs("c1", "git status");
    let dids = Dids::default();
    let transcript = s.dir.join("t.jsonl");
    let one = |s: &Session| {
        let told = s.told(&dids, 0, None).expect("told");
        (told.did.calls, told.did.running)
    };
    assert_eq!(one(&s), (1, 1));
    std::fs::write(&transcript, "\n".repeat(s.end() as usize)).expect("writes");
    s.returns("c1", true, "", json!({}));
    s.runs("c2", "git status");
    assert_eq!(one(&s), (2, 1));
    // And on past its end, for the conversation it was opened from.
    s.returns("c2", true, "", json!({}));
    s.says("m2", "Next");
    s.runs("c3", "git status");
    let all = s.since(&dids, 0, None);
    assert_eq!(calls(&all), [("Go", 2), ("Next", 1)]);
}

#[test]
fn a_fold_is_read_on_and_begun_again_for_an_older_message() {
    let mut s = Session::new("again");
    s.says("m1", "First");
    s.runs("c1", "git status");
    s.returns("c1", true, "", json!({}));
    let second = s.says("m2", "Second");
    s.runs("c2", "git status");
    let dids = Dids::default();
    let said = |all: Vec<Done>| {
        all.iter()
            .map(|d| (d.said.clone(), d.at, d.running))
            .collect::<Vec<_>>()
    };
    assert_eq!(
        said(s.since(&dids, second, None)),
        [("Second".to_string(), second, 1)]
    );
    s.returns("c2", true, "", json!({}));
    assert_eq!(
        said(s.since(&dids, second, None)),
        [("Second".to_string(), second, 0)]
    );
    assert_eq!(s.since(&dids, 0, None).len(), 2);
    // And one that starts later is answered from the same.
    assert_eq!(
        said(s.since(&dids, second, None)),
        [("Second".to_string(), second, 0)]
    );
    // Up to the second, for a page read further back.
    assert_eq!(
        said(s.since(&dids, 0, Some(second))),
        [("First".to_string(), 0, 0)]
    );
}

/// A call the person stopped never has a result, and its stretch still ends.
#[test]
fn a_stretch_ends_where_it_was_asked_to() {
    let mut s = Session::new("stretch");
    s.says("m1", "First");
    s.runs("c1", "sleep 9999");
    let second = s.says("m2", "Second");
    s.runs("c2", "git status");
    s.returns("c2", true, "", json!({}));
    let all = s.since(&Dids::default(), 0, Some(second));
    assert_eq!(all.len(), 1);
    assert_eq!((all[0].said.as_str(), all[0].running), ("First", 1));
    assert!(!all[0].latest);
}
