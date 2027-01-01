//! The resume state a mine starts from, exercised through the public API.
//!
//! The two `load` cases are the point. An absent file and a damaged one
//! must not give the same answer: a damaged one read as "nothing to resume" would
//! resume from empty folds while the watermarks said the corpus had been read,
//! and the artefact would lose everything the carried state held — silently.

use memview::mine::Carried;

#[test]
fn a_missing_file_is_a_first_run() {
    let dir = tempfile::tempdir().expect("tempdir");
    let got = Carried::load(&dir.path().join("absent.json")).expect("not an error");
    assert_eq!(got, None);
}

/// A damaged resume file must NOT abort the run. Every byte here is
/// reproduced by one full mine, and `plan()` treats absent state as "read
/// everything whole" — so the cost of losing it is a slow run, not a wrong one.
///
/// Being fatal instead would take down the nightly, which runs the mine under
/// `set -euo pipefail`: a recoverable four minutes becomes an outage. The damage
/// is named on stderr rather than swallowed.
#[test]
fn a_file_that_will_not_parse_is_recovered_from_rather_than_fatal() {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("mine-resume.json");
    std::fs::write(&path, "{ this is not json").expect("write");
    let got = Carried::load(&path).expect("a damaged file must not abort the run");
    assert_eq!(
        got, None,
        "a damaged file must read as nothing to resume from"
    );
}

#[test]
fn what_is_saved_is_what_is_loaded() {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("mine-resume.json");

    let mut carried = Carried {
        generated: "2026-08-30T09:00:00Z".to_string(),
        ..Carried::default()
    };
    carried
        .resolved
        .insert("s-1".to_string(), "builder".to_string());
    carried.days.entry("builder".to_string()).or_default();

    carried.save(&path).expect("saves");
    let back = Carried::load(&path).expect("loads").expect("present");
    assert_eq!(back, carried);
}

/// The reason `resolved` is carried at all. A session is named in the HEAD of
/// its transcript; a resumed run reads only the tail, so without this surviving
/// the round trip every long-lived agent comes back as a bare uuid.
#[test]
fn a_session_name_survives_the_round_trip() {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("mine-resume.json");

    let mut carried = Carried::default();
    carried
        .resolved
        .insert("9f2c-uuid".to_string(), "recall".to_string());
    carried.save(&path).expect("saves");

    let back = Carried::load(&path).expect("loads").expect("present");
    assert_eq!(
        back.resolved.get("9f2c-uuid").map(String::as_str),
        Some("recall")
    );
}

// --- the property that makes a resumed mine usable at all --------------------

use crate::whole::scan;
use memview::agents::{Roots, scan_resumed};

/// A corpus with one session, written in two stretches.
fn corpus_with(
    dir: &std::path::Path,
    project: &str,
    session: &str,
    lines: &[&str],
) -> std::path::PathBuf {
    let proj = dir.join(project);
    std::fs::create_dir_all(&proj).expect("mkdir");
    let path = proj.join(format!("{session}.jsonl"));
    std::fs::write(&path, lines.join("\n") + "\n").expect("write");
    path
}

fn append(path: &std::path::Path, lines: &[&str]) {
    use std::io::Write;
    let mut f = std::fs::OpenOptions::new()
        .append(true)
        .open(path)
        .expect("open");
    f.write_all((lines.join("\n") + "\n").as_bytes())
        .expect("append");
}

/// A `Read` of `path` at `stamp`, in the shape the miner parses.
fn read_call(path: &str, stamp: &str) -> String {
    let id = stamp.replace([':', '-'], "");
    format!(
        "{{\"type\":\"assistant\",\"timestamp\":\"{stamp}\",\"message\":{{\"content\":[{{\"type\":\"tool_use\",\"id\":\"tu_{id}\",\"name\":\"Read\",\"input\":{{\"file_path\":\"{path}\"}}}}]}}}}"
    )
}

/// The whole point of the exercise, and the only thing that makes a resumed
/// mine safe to run nightly: reading only the tail must give the answer reading
/// everything gives. A resume that is wrong reads no error — it mines from an
/// offset that means something else and the artefact simply becomes untrue.
///
/// The head and the tail each carry a REAL tool call, and that matters. An
/// earlier version of this test used transcripts with no calls in them, so
/// `reads` was an empty map on both sides and the comparison passed by being
/// vacuous — `feedback_a_degenerate_example_cannot_show_a_convention`. With a
/// call on each side, a resume that failed to carry the roster would report one
/// read where the whole scan reports two.
#[test]
fn resuming_over_an_appended_corpus_equals_reading_it_whole() {
    let root = tempfile::tempdir().expect("tempdir");
    let sessions = tempfile::tempdir().expect("tempdir");
    let memory = tempfile::tempdir().expect("tempdir");
    let stamp = "2026-08-30T00:00:00Z";

    let path = corpus_with(
        root.path(),
        "-code",
        "s1",
        &[&read_call("/code/alpha/a.rs", "2026-08-01T10:00:00Z")],
    );

    let run = |from: Option<Carried>| {
        scan_resumed(
            Roots {
                projects: root.path(),
                sessions: sessions.path(),
                code_root: "/code",
                memory_root: &memory.path().to_string_lossy(),
                home: "/home/example",
            },
            stamp,
            from,
            Default::default(),
        )
        .expect("scan")
    };

    // The roster now rides inside `carried`, so the artefact itself is unused here.
    let (_first, carried) = run(None);
    assert_eq!(carried.marks.len(), 1, "the transcript should be marked");

    append(
        &path,
        &[&read_call("/code/alpha/b.rs", "2026-08-02T10:00:00Z")],
    );

    let (resumed, _) = run(Some(carried));

    let whole = scan(
        root.path(),
        sessions.path(),
        "/code",
        &memory.path().to_string_lossy(),
        "/home/example",
        stamp,
    )
    .expect("whole");

    // Guard against a VACUOUS comparison: two empty rosters are equal, and a
    // parity test that passes because neither pass saw anything proves nothing.
    assert!(!whole.agents.is_empty(), "fixture produced no agents");
    assert_eq!(
        whole.agents[0].reads.get("alpha"),
        Some(&2),
        "the whole scan should see both reads"
    );
    assert_eq!(
        resumed.agents.len(),
        whole.agents.len(),
        "resumed saw {} agents, whole saw {}",
        resumed.agents.len(),
        whole.agents.len()
    );
    for (a, b) in resumed.agents.iter().zip(whole.agents.iter()) {
        assert_eq!(a.name, b.name, "agent names diverged");
        assert_eq!(a.reads, b.reads, "{}: reads diverged", a.name);
        assert_eq!(a.writes, b.writes, "{}: writes diverged", a.name);
        // Counted per TRANSCRIPT, not per read. Without the guard in
        // `scan_resumed`, resuming into a grown file reports one session as two
        // — the defect the full-corpus parity run found.
        assert_eq!(
            a.transcripts, b.transcripts,
            "{}: transcript count diverged",
            a.name
        );
        assert_eq!(
            a.delegated, b.delegated,
            "{}: delegated count diverged",
            a.name
        );
        assert_eq!(a.sessions, b.sessions, "{}: sessions diverged", a.name);
    }
}

/// A transcript nothing touched must be carried, not forgotten. Dropping
/// its watermark would make the NEXT run believe the file was new and read it
/// whole — the saving quietly undoing itself, one file at a time, with no
/// symptom but a slow mine.
#[test]
fn an_untouched_transcript_keeps_its_watermark() {
    let root = tempfile::tempdir().expect("tempdir");
    let sessions = tempfile::tempdir().expect("tempdir");
    let code = tempfile::tempdir().expect("tempdir");
    let memory = tempfile::tempdir().expect("tempdir");

    corpus_with(
        root.path(),
        "-tmp-proj",
        "s1",
        &[
            r#"{"type":"user","sessionId":"s1","timestamp":"2026-08-01T10:00:00Z","message":{"role":"user","content":"only"}}"#,
        ],
    );
    let stamp = "2026-08-30T00:00:00Z";

    let (_, first) = scan_resumed(
        Roots {
            projects: root.path(),
            sessions: sessions.path(),
            code_root: &code.path().to_string_lossy(),
            memory_root: &memory.path().to_string_lossy(),
            home: "/home/example",
        },
        stamp,
        None,
        Default::default(),
    )
    .expect("first");
    assert_eq!(first.marks.len(), 1);

    // Nothing changed on disk between the two runs.
    let (_, second) = scan_resumed(
        Roots {
            projects: root.path(),
            sessions: sessions.path(),
            code_root: &code.path().to_string_lossy(),
            memory_root: &memory.path().to_string_lossy(),
            home: "/home/example",
        },
        stamp,
        Some(first.clone()),
        Default::default(),
    )
    .expect("second");

    assert_eq!(
        second.marks, first.marks,
        "an untouched transcript lost its watermark"
    );
}
