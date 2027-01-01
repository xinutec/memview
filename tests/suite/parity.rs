//! **A resumed mine must give the answer a whole mine gives.** For any corpus,
//! cut at any point.
//!
//! This exists because six bugs of one family were found BY HAND, each needing a
//! stronger fixture than the one before it: a fold written to run over everything,
//! made to run over what changed. Here it is the invariant, checked at every cut.
//!
//! The corpus is TRUNCATED and RESTORED, never synthesised in two halves: lines
//! written for the tail did not exercise the pipeline, and read as a pass. Cutting
//! real generated content on a line boundary does.
//!
//! By ablation it catches a transcript counted once per READ, renames applied to a
//! roster that already had them, and a tail's writes forgotten.
//!
//! Every assertion is guarded against being VACUOUS. Two empty artefacts compare equal.

use std::collections::BTreeMap;

use memview::agents::{Agents, Roots, scan_resumed};
use memview::last_writer::LastWriter;
use memview::mine::Carried;

/// One transcript's worth of plausible history.
///
/// Deliberately varied across agents, projects, minutes and tool kinds: a
/// corpus where every line is alike cannot show an ordering bug, because there
/// are no ties to order wrongly.
fn transcript(session: &str, agent: &str, turns: usize, day: i64) -> String {
    let mut out = String::new();
    let mut uuid = 0u32;
    let mut next = |out: &mut String, line: String| {
        uuid += 1;
        out.push_str(&line);
        out.push('\n');
    };
    for t in 0..turns {
        let minute = day * 1440 + (t as i64 * 7 % 600);
        let stamp = format!(
            "2026-08-{:02}T{:02}:{:02}:00Z",
            1 + (day % 27),
            (minute / 60) % 24,
            minute % 60
        );
        next(
            &mut out,
            format!(
                r#"{{"type":"user","sessionId":"{session}","uuid":"u{t}-{session}","timestamp":"{stamp}","cwd":"/code/{agent}","message":{{"role":"user","content":"turn {t}"}}}}"#
            ),
        );
        // What the shell did is counted apart from what the tools did, and it writes too.
        next(
            &mut out,
            format!(
                r#"{{"type":"assistant","sessionId":"{session}","uuid":"sh{t}-{session}","timestamp":"{stamp}","cwd":"/code/{agent}","message":{{"content":[{{"type":"tool_use","id":"tush-{t}-{session}","name":"Bash","input":{{"command":"cat /code/{agent}/src/a{}.rs && sed -i s/a/b/ /code/{agent}/src/b{}.rs"}}}}]}}}}"#,
                t % 3,
                t % 2
            ),
        );
        for (k, tool, path) in [
            (0, "Read", format!("/code/{agent}/src/a{}.rs", t % 3)),
            (1, "Edit", format!("/code/{agent}/src/b{}.rs", t % 2)),
            (2, "Read", format!("/mem/reference_thing_{}.md", t % 4)),
        ] {
            next(
                &mut out,
                format!(
                    r#"{{"type":"assistant","sessionId":"{session}","uuid":"a{t}-{k}-{session}","timestamp":"{stamp}","cwd":"/code/{agent}","message":{{"content":[{{"type":"tool_use","id":"tu-{t}-{k}-{session}","name":"{tool}","input":{{"file_path":"{path}"}}}}]}}}}"#
                ),
            );
        }
    }
    out
}

struct Corpus {
    root: tempfile::TempDir,
    sessions: tempfile::TempDir,
    /// The transcript the cut is taken in, and its full contents.
    cut_in: std::path::PathBuf,
    whole: String,
}

/// Two files that traded names, which git records as a cycle: applied to a roster that
/// already had it, it would turn them round again on every run.
fn renames() -> BTreeMap<String, String> {
    let (a, b) = ("alpha/src/b0.rs", "alpha/src/b1.rs");
    [(a, b), (b, a)]
        .map(|(was, now)| (was.to_string(), now.to_string()))
        .into()
}

fn corpus() -> Corpus {
    let root = tempfile::tempdir().expect("tempdir");
    let proj = root.path().join("-code");
    std::fs::create_dir_all(&proj).expect("mkdir");
    let mut cut_in = std::path::PathBuf::new();
    let mut whole = String::new();
    // The same day for all three, deliberately: two sessions write one file in one
    // minute only when they OVERLAP in time, and only a tie can depend on the order.
    for (i, (session, agent, turns, day)) in [
        ("s1", "alpha", 9, 20690),
        ("s2", "beta", 7, 20690),
        ("s3", "alpha", 11, 20690),
    ]
    .into_iter()
    .enumerate()
    {
        let text = transcript(session, agent, turns, day);
        let path = proj.join(format!("{session}.jsonl"));
        std::fs::write(&path, &text).expect("write");
        if i == 2 {
            cut_in = path;
            whole = text;
        }
    }
    Corpus {
        root,
        sessions: tempfile::tempdir().expect("tempdir"),
        cut_in,
        whole,
    }
}

impl Corpus {
    fn mine(&self, from: Option<Carried>) -> (Agents, Carried) {
        scan_resumed(
            Roots {
                projects: self.root.path(),
                sessions: self.sessions.path(),
                code_root: "/code",
                memory_root: "/mem",
                home: "/home/example",
            },
            "2026-08-30T00:00:00Z",
            from,
            renames(),
        )
        .expect("scan")
    }
}

/// A short, comparable digest of one dimension, so a failure names the dimension
/// instead of printing two 40 KB artefacts at each other.
fn digest(v: &impl serde::Serialize) -> String {
    let s = serde_json::to_string(v).expect("serialise");
    format!("{} bytes, {:016x}", s.len(), {
        // FNV-1a: a stable fingerprint, no dependency, and enough to separate
        // two artefacts that differ anywhere.
        let mut h: u64 = 0xcbf2_9ce4_8422_2325;
        for b in s.as_bytes() {
            h ^= *b as u64;
            h = h.wrapping_mul(0x100_0000_01b3);
        }
        h
    })
}

/// Every dimension, named, so the first disagreement is the report. The writes are
/// given apart: a resumed run has its tail's, and they are folded onto what was carried.
fn dimensions(a: &Agents, wrote: &LastWriter) -> Vec<(&'static str, String)> {
    vec![
        ("roster", digest(&a.agents)),
        ("wrote", digest(wrote)),
        ("memory_days", digest(&a.memory_days)),
        ("renames", digest(&a.renames)),
    ]
}

/// A fixture that produces nothing would pass every comparison below.
fn refuse_vacuous(a: &Agents) {
    assert!(!a.agents.is_empty(), "fixture produced no agents");
    assert!(!a.wrote.is_empty(), "fixture wrote nothing");
    assert!(!a.memory_days.is_empty(), "fixture opened no memory");
    assert!(
        a.agents.iter().any(|x| x.transcripts > 0),
        "fixture counted no transcripts"
    );
    let alpha = a
        .agents
        .iter()
        .find(|x| x.paths.contains_key("alpha/src/b0.rs"));
    let alpha = &alpha.expect("the traded files are in the roster").paths;
    assert_ne!(
        alpha["alpha/src/b0.rs"], alpha["alpha/src/b1.rs"],
        "trading two files that are alike shows nothing"
    );
}

/// The property: cut anywhere, and resuming lands where reading whole lands.
#[test]
fn a_resumed_mine_equals_a_whole_mine_at_every_cut() {
    let c = corpus();
    let (whole, _) = c.mine(None);
    refuse_vacuous(&whole);
    let expected = dimensions(&whole, &whole.wrote);

    let lines: Vec<&str> = c.whole.lines().collect();
    let cuts = [
        lines.len() / 7,
        lines.len() / 3,
        lines.len() / 2,
        (lines.len() * 4) / 5,
    ];

    for cut in cuts {
        let head = lines[..cut].join("\n") + "\n";
        std::fs::write(&c.cut_in, &head).expect("truncate");
        let (head_pass, carried) = c.mine(None);

        // Restore the withheld REAL content, byte for byte.
        std::fs::write(&c.cut_in, &c.whole).expect("restore");
        let (resumed, _) = c.mine(Some(carried));
        let mut wrote = head_pass.wrote;
        wrote.absorb(&resumed.wrote);

        refuse_vacuous(&resumed);
        for ((name, got), (_, want)) in dimensions(&resumed, &wrote).iter().zip(&expected) {
            assert_eq!(
                got,
                want,
                "cut after {cut} of {} lines: {name} disagreed with a whole mine",
                lines.len()
            );
        }
    }
}

/// A cut that changes nothing must also change nothing. This is the case
/// that cannot catch a per-read counter — it reads no transcript at all — and is
/// kept precisely so the difference between the two is on the record.
#[test]
fn resuming_with_nothing_changed_is_the_same_artefact() {
    let c = corpus();
    let (whole, carried) = c.mine(None);
    refuse_vacuous(&whole);
    let expected = dimensions(&whole, &whole.wrote);

    let (again, _) = c.mine(Some(carried));
    assert!(
        again.wrote.is_empty(),
        "nothing was read, so nothing was written"
    );
    for ((name, got), (_, want)) in dimensions(&again, &whole.wrote).iter().zip(&expected) {
        assert_eq!(got, want, "a no-op resume changed {name}");
    }
}
