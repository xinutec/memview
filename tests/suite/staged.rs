//! Whose work is in the index — exercised through the public API.

use memview::last_writer::LastWriter;
use memview::staged::foreign;

/// The record of these writes: who, which path, at which minute.
fn wrote(rows: &[(&str, &str, i64)]) -> LastWriter {
    let mut last = LastWriter::default();
    for (who, path, minute) in rows {
        last.note(path, who, *minute);
    }
    last
}

#[test]
fn a_path_another_session_wrote_last_is_named() {
    let fx = wrote(&[(
        "hardware",
        "/Users/example/Code/memview/plan/mirror.dhall",
        100,
    )]);
    let got = foreign(
        &fx,
        "/Users/example/Code/memview",
        &["plan/mirror.dhall".to_string()],
        "memview",
    );
    assert_eq!(got.len(), 1, "{got:?}");
    assert_eq!(got[0].who, "hardware");
}

#[test]
fn a_path_i_wrote_last_is_mine() {
    let fx = wrote(&[("memview", "/Users/example/Code/memview/src/lib.rs", 100)]);
    let got = foreign(
        &fx,
        "/Users/example/Code/memview",
        &["src/lib.rs".to_string()],
        "memview",
    );
    assert!(got.is_empty(), "{got:?}");
}

/// The LAST writer, not any writer. Two sessions touch one file all the
/// time; what matters is who touched it most recently, or every shared file
/// warns forever.
#[test]
fn the_most_recent_writer_is_the_one_that_counts() {
    let fx = wrote(&[
        ("hardware", "/Users/example/Code/memview/src/lib.rs", 100),
        ("memview", "/Users/example/Code/memview/src/lib.rs", 200),
    ]);
    let got = foreign(
        &fx,
        "/Users/example/Code/memview",
        &["src/lib.rs".to_string()],
        "memview",
    );
    assert!(got.is_empty(), "the later write was mine: {got:?}");
}

/// Unknown is not foreign. A warning that fires on every new file is one
/// people learn to scroll past — which is the failure this check exists to
/// prevent, not to reproduce.
#[test]
fn a_path_nothing_recorded_is_not_reported() {
    let fx = wrote(&[("hardware", "/Users/example/Code/memview/src/other.rs", 100)]);
    let got = foreign(
        &fx,
        "/Users/example/Code/memview",
        &["src/brand-new.rs".to_string()],
        "memview",
    );
    assert!(got.is_empty(), "{got:?}");
}

// ── The fold itself: carried state is the bug family this repo has paid for.

/// A resumed mine absorbs the tail onto what it carried. The tail alone
/// knows nothing about a path nobody touched today, and answering "nobody wrote
/// it" would clear exactly the files most likely to be somebody else's.
#[test]
fn absorbing_a_tail_keeps_what_the_carried_map_already_knew() {
    let mut last = wrote(&[("hardware", "/Users/example/Code/memview/src/old.rs", 100)]);
    // A later scan that mentions a different file entirely.
    last.absorb(&wrote(&[(
        "memview",
        "/Users/example/Code/memview/src/new.rs",
        200,
    )]));
    assert_eq!(last.len(), 2, "the tail replaced the carried map: {last:?}");
    assert_eq!(
        last.who_wrote("/Users/example/Code/memview/src/old.rs")
            .map(|w| w.who.as_str()),
        Some("hardware"),
    );
}

/// A later write in the tail must WIN over the carried one, or the check
/// keeps blaming whoever touched a file first this week.
#[test]
fn a_later_write_in_the_tail_replaces_the_carried_writer() {
    let mut last = wrote(&[("hardware", "/Users/example/Code/memview/src/lib.rs", 100)]);
    last.absorb(&wrote(&[(
        "memview",
        "/Users/example/Code/memview/src/lib.rs",
        200,
    )]));
    let got = foreign(
        &last,
        "/Users/example/Code/memview",
        &["src/lib.rs".to_string()],
        "memview",
    );
    assert!(got.is_empty(), "the later write was mine: {got:?}");
}

/// An EARLIER row must not overwrite a later one. Transcripts are re-read
/// on a resume and a scan can legitimately hand back a row already folded in;
/// taking it would walk the answer backwards.
#[test]
fn an_older_write_does_not_displace_a_newer_one() {
    let mut last = wrote(&[("memview", "/Users/example/Code/memview/src/lib.rs", 200)]);
    last.absorb(&wrote(&[(
        "hardware",
        "/Users/example/Code/memview/src/lib.rs",
        100,
    )]));
    assert_eq!(
        last.who_wrote("/Users/example/Code/memview/src/lib.rs")
            .map(|w| w.who.as_str()),
        Some("memview"),
        "an older row won",
    );
}

/// Absent is not empty. A missing artefact read as "nobody wrote
/// anything" would report all-clear from no evidence — worse than not running.
#[test]
fn a_missing_artefact_is_none_rather_than_an_empty_map() {
    let dir = tempfile::tempdir().expect("tempdir");
    let got = LastWriter::load(&dir.path().join("absent.json")).expect("load");
    assert!(got.is_none(), "an absent artefact must not read as empty");
}

#[test]
fn what_is_written_is_what_is_read_back() {
    let dir = tempfile::tempdir().expect("tempdir");
    let at = dir.path().join("last-writer.json");
    let last = wrote(&[("hardware", "/Users/example/Code/memview/src/lib.rs", 100)]);
    last.save(&at).expect("save");
    let back = LastWriter::load(&at).expect("load").expect("present");
    assert_eq!(back, last);
    assert!(!back.is_empty(), "a round trip of nothing proves nothing");
}

/// Two sessions in one minute: the same one is named in whatever order their
/// transcripts are read, or a resumed mine would differ from a whole one.
#[test]
fn a_tie_does_not_depend_on_the_order() {
    let (a, b) = (("coach", "/code/a.rs", 100), ("life", "/code/a.rs", 100));
    assert_eq!(wrote(&[a, b]), wrote(&[b, a]));
}

/// An empty path is not a path. The real artefact grew one on its first
/// full mine — harmless, because a lookup is always `repo/path`, but an entry
/// nothing can address is one a reader has to re-explain every time.
#[test]
fn an_empty_path_is_not_recorded() {
    let last = wrote(&[("hardware", "", 100)]);
    assert!(last.is_empty(), "{last:?}");
}

/// An all-clear and a broken path shape must not look the same. Both make
/// `foreign` empty; only one is good news.
#[test]
fn a_resolved_symlink_is_reported_rather_than_read_as_clean() {
    // The shape the record actually holds, plus TWO stragglers under the
    // resolved spelling — which is what the live artefact looks like, and what
    // defeated an existence check.
    let mut rows: Vec<(&str, &str, i64)> = vec![
        ("hardware", "/Users/example/Code/memview/src/a.rs", 100),
        ("hardware", "/Users/example/Code/memview/src/b.rs", 100),
        ("hardware", "/Users/example/Code/memview/src/c.rs", 100),
    ];
    rows.push(("hardware", "/Volumes/Backup/code/memview/src/z.rs", 100));
    let last = wrote(&rows);

    let shape = memview::staged::wrong_shape(&last, "/Volumes/Backup/code/memview", &[])
        .expect("the lopsided spelling must be reported");
    assert_eq!(
        shape.given, 1,
        "the stragglers are why existence was not the test"
    );
    assert_eq!(shape.better, "/Users/example/Code/memview");
    assert_eq!(shape.better_count, 3);

    // And the spelling the record knows best raises nothing.
    assert_eq!(
        memview::staged::wrong_shape(&last, "/Users/example/Code/memview", &[]),
        None,
    );
}

/// A repository the record has never heard of at all is still reported, not
/// silently cleared.
#[test]
fn a_repo_with_no_entries_at_all_is_reported() {
    let last = wrote(&[("hardware", "/Users/example/Code/memview/src/a.rs", 100)]);
    assert!(memview::staged::wrong_shape(&last, "/elsewhere/memview", &[]).is_some());
}

/// A sibling repository whose name merely STARTS the same must not be taken
/// for this one.
#[test]
fn a_sibling_repo_is_not_mistaken_for_this_one() {
    let last = wrote(&[(
        "hardware",
        "/Users/example/Code/memview-web/src/lib.rs",
        100,
    )]);
    // `memview-web` is a different repository; nothing here is a better
    // spelling of `memview`, so there is nothing to report and also nothing
    // to match.
    assert_eq!(
        memview::staged::wrong_shape(&last, "/Users/example/Code/memview", &[]),
        None
    );
}

/// Two spellings of one repository whose BASENAMES DIFFER.
///
/// The corpus is reached as `/Volumes/Backup/claude` and as `~/.claude`, so a
/// needle built from the caller's last path segment — `/claude/` — never matches
/// `/.claude/`. Measured: feeding all 733 memory paths under the
/// resolved spelling reported ONE known writer and no complaint, where the
/// logical spelling reported 390. **The guard was silent across a 390-to-1
/// discrepancy**, which is precisely what it exists to catch.
///
/// A real directory and a real symlink, because the fix's exact route is
/// `canonicalize` and a fixture of paths that do not exist cannot exercise it —
/// which is the reason this defect survived: every existing case here shares a
/// basename and so never needed the exact test.
#[test]
fn two_spellings_with_different_basenames_are_still_one_repository() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let real = tmp.path().join("real-corpus");
    std::fs::create_dir_all(real.join("projects")).expect("real dir");
    std::fs::write(real.join("projects/x.md"), "x").expect("file");
    let dotted = tmp.path().join(".dotted");
    std::os::unix::fs::symlink(&real, &dotted).expect("symlink");

    // The record holds the DOTTED spelling; the caller hands over the resolved
    // one, which is what `pwd -P` and `git rev-parse --show-toplevel` produce.
    let key = format!("{}/projects/x.md", dotted.display());
    let last = wrote(&[("hardware", &key, 100)]);

    let shape = memview::staged::wrong_shape(
        &last,
        &real.display().to_string(),
        &["projects/x.md".to_string()],
    )
    .expect("a spelling the record knows better must be reported");
    assert_eq!(shape.given, 0);
    assert_eq!(shape.better, dotted.display().to_string());
    assert_eq!(shape.better_count, 1);

    // And handed the spelling the record uses, there is nothing to report.
    assert_eq!(
        memview::staged::wrong_shape(
            &last,
            &dotted.display().to_string(),
            &["projects/x.md".to_string()]
        ),
        None
    );
}
