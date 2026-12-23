//! The document-graph rules: whether the corpus is navigable at all.

use memview::lint::{Accepted, Severity, Wrote, check, check_judged, passed_for_session, wrote_by};
use memview::store::Corpus;

/// A corpus of an index plus `(name, body)` memories.
fn corpus(dir: &std::path::Path, index: &str, docs: &[(&str, &str)]) -> Corpus {
    std::fs::write(dir.join("MEMORY.md"), index).expect("write index");
    for (name, body) in docs {
        std::fs::write(
            dir.join(format!("{name}.md")),
            format!(
                "---\nname: {name}\ndescription: d\nmetadata:\n  type: project\n---\n\n{body}\n"
            ),
        )
        .expect("write memory");
    }
    Corpus::load(dir).expect("loads")
}

fn findings(corpus: &Corpus, rule: &str) -> Vec<String> {
    check(corpus, None, None)
        .into_iter()
        .filter(|f| f.rule == rule && f.severity == Severity::Error)
        .map(|f| f.memory)
        .collect()
}

#[test]
fn a_memory_several_hops_from_the_index_is_reachable() {
    // The user: "MEMORY.md doesn't need to index everything. things
    // have to be reachable, but don't need to all be in MEMORY.md". The rule
    // used to demand an index line per memory and failed the gate on a corpus
    // that was perfectly navigable — three memories had just been consolidated
    // under one entry that links them all.
    let dir = tempfile::tempdir().expect("tempdir");
    let found = corpus(
        dir.path(),
        "# Memory index\n- [hub](project_hub.md)\n",
        &[
            ("project_hub", "see [[project_middle]]"),
            ("project_middle", "and [[project_leaf]]"),
            ("project_leaf", "the end, back to [[project_hub]]"),
        ],
    );
    assert!(findings(&found, "unreachable").is_empty());
}

#[test]
fn a_link_to_a_memory_that_does_not_exist_is_an_error() {
    // The user: "I'd say a dangling memory should not be allowed. Let's make it
    // always wrong."
    let dir = tempfile::tempdir().expect("tempdir");
    let found = corpus(
        dir.path(),
        "# Memory index\n- [hub](project_hub.md)\n",
        &[
            ("project_hub", "see [[project_leaf]]"),
            (
                "project_leaf",
                "back to [[project_hub]], and [[project_unwritten]]",
            ),
        ],
    );
    assert_eq!(findings(&found, "dangling-link"), ["project_leaf"]);
}

#[test]
fn a_memory_nothing_links_is_an_error() {
    // The failure the rule is actually for: a memory that exists and that no
    // reader can arrive at.
    let dir = tempfile::tempdir().expect("tempdir");
    let found = corpus(
        dir.path(),
        "# Memory index\n- [hub](project_hub.md)\n",
        &[
            ("project_hub", "see [[project_middle]]"),
            ("project_middle", "nothing further"),
            (
                "project_island",
                "linked from nowhere, links [[project_hub]]",
            ),
        ],
    );
    // It links out, so it is not `stranded` — and it still cannot be found.
    assert_eq!(findings(&found, "unreachable"), ["project_island"]);
}

// --- whose error fails the gate ------------------------------

/// One memory, optionally stamped with the session that wrote it.
fn stamped(dir: &std::path::Path, name: &str, origin: Option<&str>) -> Corpus {
    std::fs::write(
        dir.join("MEMORY.md"),
        format!("# Memory index\n- [x]({name}.md)\n"),
    )
    .expect("write index");
    let origin = origin
        .map(|s| format!("  originSessionId: {s}\n"))
        .unwrap_or_default();
    std::fs::write(
        dir.join(format!("{name}.md")),
        format!(
            "---\nname: {name}\ndescription: d\nmetadata:\n  type: project\n{origin}---\n\nbody\n"
        ),
    )
    .expect("write memory");
    Corpus::load(dir).expect("loads")
}

fn an_error(memory: &str) -> memview::lint::Finding {
    memview::lint::Finding {
        severity: Severity::Error,
        rule: "missing-modified",
        memory: memory.to_string(),
        detail: "d".to_string(),
    }
}

/// No write record for anything — the behaviour before memview#1553, and the
/// one the cases below it are about. It is also the live fallback whenever
/// `last-writer.json` cannot be read, so these are not hypothetical inputs.
fn unrecorded(_: &str) -> Wrote {
    Wrote::Unrecorded
}

/// Outside a session — the nightly, which gates the corpus commit — every error
/// still fails. This is what keeps the corpus's own standard where it was.
#[test]
fn without_a_session_any_error_still_fails() {
    let dir = tempfile::tempdir().expect("tempdir");
    let corpus = stamped(dir.path(), "project_a", Some("session-2"));
    assert!(!passed_for_session(
        &corpus,
        &[an_error("project_a")],
        None,
        unrecorded
    ));
}

/// A session still fails on what it wrote itself.
#[test]
fn a_session_still_fails_on_its_own_memory() {
    let dir = tempfile::tempdir().expect("tempdir");
    let corpus = stamped(dir.path(), "project_a", Some("session-1"));
    assert!(!passed_for_session(
        &corpus,
        &[an_error("project_a")],
        Some("session-1"),
        unrecorded
    ));
}

/// A missing author is REPORTED, and reported as a WARNING — two halves of
/// one claim, pinned together.
///
/// Reported at all, because nothing used to ask. `modified:` was an ERROR and
/// sat at the whole corpus; `originSessionId` was checked by no rule and had
/// drifted. What is measured gets fixed; what is not, drifts.
///
/// A warning, because the finding is unroutable by construction: the field that
/// would say whose it is, is the field that is absent. Promoting it would fail
/// the nightly and no session — the #1047 pathology `passed_for_session` exists
/// to remove. [`an_unstamped_memory_fails_no_session`] below is the other half.
#[test]
fn a_missing_author_is_a_warning_because_nobody_can_be_charged_with_it() {
    // NOT `findings()`, which filters to `Severity::Error`. Reaching for
    // it here reported nothing and then made the negative assertion below pass
    // for the wrong reason — a warning is invisible to that helper whether or
    // not the rule fired, so BOTH halves would have been green with no rule at
    // all (feedback_a_precondition_that_can_pass_wrongly).
    let reported = |corpus: &Corpus| -> Vec<String> {
        check(corpus, None, None)
            .into_iter()
            .filter(|f| f.rule == "missing-origin")
            .map(|f| f.memory)
            .collect()
    };

    let dir = tempfile::tempdir().expect("tempdir");
    let corpus = stamped(dir.path(), "project_a", None);
    assert_eq!(reported(&corpus), ["project_a"]);

    assert_eq!(
        memview::lint::rule_reasons()
            .get("missing-origin")
            .map(|(s, _)| *s),
        Some(Severity::Warning),
        "promoting this needs somewhere to route it first — see the rule's own note"
    );

    // And a memory that HAS one must not be reported, or the rule is just a
    // count of the corpus.
    //
    // A SECOND tempdir: `stamped` rewrites the index but leaves the previous
    // memory file on disk, so reusing this one loads a corpus of both and the
    // unstamped `project_a` is still correctly reported.
    let other = tempfile::tempdir().expect("tempdir");
    let with = stamped(other.path(), "project_b", Some("session-9"));
    assert!(reported(&with).is_empty(), "{:?}", reported(&with));
}

/// An unstamped memory belongs to nobody, so it fails no session's gate — the
/// #1047 class itself, routed to the dashboard rather than to a bystander. The
/// nightly above is what still refuses to commit it.
#[test]
fn an_unstamped_memory_fails_no_session() {
    let dir = tempfile::tempdir().expect("tempdir");
    let corpus = stamped(dir.path(), "project_a", None);
    assert!(passed_for_session(
        &corpus,
        &[an_error("project_a")],
        Some("session-1"),
        unrecorded
    ));
}

/// The index cannot be attributed and every session reads it, so an error there
/// fails whoever is standing in front of it.
#[test]
fn an_error_in_the_index_still_fails_a_session() {
    let dir = tempfile::tempdir().expect("tempdir");
    let corpus = stamped(dir.path(), "project_a", Some("session-2"));
    assert!(!passed_for_session(
        &corpus,
        &[an_error("MEMORY.md")],
        Some("session-1"),
        unrecorded
    ));
}

// --- who BROKE it, not whose it is ----------------------------

/// The case the whole ticket is about: I damaged a memory I did not write.
///
/// `project_a` belongs to `session-2`, so attribution by `originSessionId` alone
/// answers "not yours" and passes — which is what happened for real, when a bad
/// `re.sub` wrote a literal `\g<1>` over another session's `modified:` key and
/// the two errors that followed, thirty seconds old and mine, printed as *"none
/// of them this session's"*.
#[test]
fn damaging_another_sessions_memory_fails_this_session() {
    let dir = tempfile::tempdir().expect("tempdir");
    let corpus = stamped(dir.path(), "project_a", Some("session-2"));
    assert!(!passed_for_session(
        &corpus,
        &[an_error("project_a")],
        Some("session-1"),
        |_| Wrote::Mine
    ));
}

/// And the tolerance #1047 bought is KEPT — this is the control that
/// stops the fix above from becoming "fail on every error", which is what #1047
/// was written to remove. The whole point: another session's memory does not
/// fail this one's commit. Somebody else's memory, somebody else's last write:
/// still not this session's problem.
#[test]
fn inheriting_another_sessions_error_still_fails_nobody() {
    let dir = tempfile::tempdir().expect("tempdir");
    let corpus = stamped(dir.path(), "project_a", Some("session-2"));
    assert!(passed_for_session(
        &corpus,
        &[an_error("project_a")],
        Some("session-1"),
        |_| Wrote::Another
    ));
}

/// The residual, pinned so it is a decision and not a surprise. With no
/// recorded writer the verdict falls back to `originSessionId` and this passes.
/// Almost every memory edited in the last week has a record, while not quite
/// half the corpus does — so this path is rare where it matters and common
/// overall, which is why the narrow population is the one worth quoting.
#[test]
fn an_unrecorded_writer_keeps_the_old_answer() {
    let dir = tempfile::tempdir().expect("tempdir");
    let corpus = stamped(dir.path(), "project_a", Some("session-2"));
    assert!(passed_for_session(
        &corpus,
        &[an_error("project_a")],
        Some("session-1"),
        unrecorded
    ));
}

/// A session's own memory fails it whatever the record says — the older claim
/// still stands on its own.
#[test]
fn my_own_memory_fails_me_even_when_somebody_else_wrote_last() {
    let dir = tempfile::tempdir().expect("tempdir");
    let corpus = stamped(dir.path(), "project_a", Some("session-1"));
    assert!(!passed_for_session(
        &corpus,
        &[an_error("project_a")],
        Some("session-1"),
        |_| Wrote::Another
    ));
}

/// The three-way read, which exists so that "somebody else" and "nothing
/// recorded" cannot be collapsed into one `false`.
#[test]
fn a_recorded_writer_is_read_three_ways() {
    assert_eq!(wrote_by(Some("memview"), "memview"), Wrote::Mine);
    assert_eq!(wrote_by(Some("life"), "memview"), Wrote::Another);
    assert_eq!(wrote_by(None, "memview"), Wrote::Unrecorded);
}

/// Any finding of a rule, whatever its severity — `findings` keeps only errors.
fn of_rule(corpus: &Corpus, rule: &str) -> Vec<String> {
    check(corpus, None, None)
        .into_iter()
        .filter(|f| f.rule == rule)
        .map(|f| f.detail)
        .collect()
}

/// The Read tool stops at 2,000 lines and says nothing about it, so the warning
/// has to arrive while there is still room to act.
///
/// Both of the corpus's splits were reactive — the roadmap was found at 2,403
/// lines and the log it produced was pushed to 2,233 by appending. A rule that
/// only fires past the limit reports a loss rather than preventing one.
#[test]
fn a_memory_growing_toward_the_read_limit_warns_with_headroom() {
    let dir = tempfile::tempdir().expect("tempdir");
    let long = "a line\n".repeat(1100);
    let found = corpus(
        dir.path(),
        "# Memory index\n- [hub](project_hub.md)\n",
        &[("project_hub", long.as_str())],
    );
    let warned = of_rule(&found, "nearing-read-limit");
    assert_eq!(warned.len(), 1, "{warned:?}");
    assert!(warned[0].contains("from the limit"), "{warned:?}");
    assert!(of_rule(&found, "past-read-limit").is_empty());
}

/// Past 2,000 lines the tail is genuinely not returned, so this is an error and
/// the warning stands down — one cliff, reported once.
#[test]
fn a_memory_past_the_read_limit_is_an_error_and_not_also_a_warning() {
    let dir = tempfile::tempdir().expect("tempdir");
    let long = "a line\n".repeat(2100);
    let found = corpus(
        dir.path(),
        "# Memory index\n- [hub](project_hub.md)\n",
        &[("project_hub", long.as_str())],
    );
    assert_eq!(findings(&found, "past-read-limit").len(), 1);
    assert!(of_rule(&found, "nearing-read-limit").is_empty());
}

/// The median memory is 47 lines; the rule must be silent on all of them.
#[test]
fn an_ordinary_memory_says_nothing_about_its_length() {
    let dir = tempfile::tempdir().expect("tempdir");
    let body = "a line\n".repeat(47);
    let found = corpus(
        dir.path(),
        "# Memory index\n- [hub](project_hub.md)\n",
        &[("project_hub", body.as_str())],
    );
    assert!(of_rule(&found, "nearing-read-limit").is_empty());
    assert!(of_rule(&found, "past-read-limit").is_empty());
}

/// A corpus where one memory declares a retracted figure.
fn corpus_with_retraction(dir: &std::path::Path, quoting_body: &str) -> Corpus {
    std::fs::write(
        dir.join("MEMORY.md"),
        "# Memory index\n- [d](project_declarer.md)\n- [q](project_quoter.md)\n",
    )
    .expect("write index");
    std::fs::write(
        dir.join("project_declarer.md"),
        "---\nname: project_declarer\ndescription: d\nmetadata:\n  type: project\n  \
         retracts:\n    - \"173/173\"\n---\n\nThe 173/173 figures are retracted.\n",
    )
    .expect("write declarer");
    std::fs::write(
        dir.join("project_quoter.md"),
        format!(
            "---\nname: project_quoter\ndescription: d\nmetadata:\n  type: project\n---\n\n{quoting_body}\n"
        ),
    )
    .expect("write quoter");
    Corpus::load(dir).expect("loads")
}

/// The failure this exists for: `project_health_verified_core_lean` retracted
/// `compare-match 173/173` and went on quoting it about twelve times, including
/// in its own description, defended only by a hand-written banner.
#[test]
fn quoting_a_retracted_figure_without_linking_the_retraction_is_an_error() {
    let dir = tempfile::tempdir().expect("tempdir");
    let found = corpus_with_retraction(dir.path(), "The gate reported 173/173 bit-exact.");
    assert_eq!(
        findings(&found, "quotes-a-retracted-figure"),
        ["project_quoter"]
    );
}

/// The requirement is a LINK, never a phrasing. A grep for the correction
/// banner in a file that has one returned nothing, because it reads "no 173/173
/// figure IS comparable" rather than "not comparable".
#[test]
fn linking_the_retraction_settles_it_whatever_the_words() {
    let dir = tempfile::tempdir().expect("tempdir");
    let found = corpus_with_retraction(
        dir.path(),
        "The gate reported 173/173 — see [[project_declarer]], no such figure is comparable.",
    );
    assert!(findings(&found, "quotes-a-retracted-figure").is_empty());
}

/// The memory doing the retracting must be able to state the figure it retracts.
#[test]
fn the_memory_that_retracts_a_figure_may_quote_it() {
    let dir = tempfile::tempdir().expect("tempdir");
    let found = corpus_with_retraction(dir.path(), "Nothing to do with that number.");
    assert!(findings(&found, "quotes-a-retracted-figure").is_empty());
}

/// A memory that never mentions the figure is not asked to link anything.
#[test]
fn a_memory_that_does_not_quote_the_figure_is_untouched() {
    let dir = tempfile::tempdir().expect("tempdir");
    let found = corpus_with_retraction(dir.path(), "An unrelated claim entirely.");
    assert!(findings(&found, "quotes-a-retracted-figure").is_empty());
}

// ── The injection ceiling, as a check rather than as prose ────────────

fn all_findings(corpus: &Corpus, rule: &str) -> Vec<memview::lint::Finding> {
    check(corpus, None, None)
        .into_iter()
        .filter(|f| f.rule == rule)
        .collect()
}

/// The rule exists because prose did not work. "A new line is paid for by
/// demoting a finished one" has been in `MEMORY.md`'s own header — injected into
/// every session, every turn — for weeks, and the root grew past the ceiling
/// anyway. A budget that is only ever asked for is not a budget.
#[test]
fn an_index_past_the_ceiling_is_reported() {
    let dir = tempfile::tempdir().expect("tempdir");
    let filler = "x".repeat(memview::lint::INDEX_CEILING + 1);
    let found = all_findings(
        &corpus(
            dir.path(),
            &format!("# Memory index\n- [hub](project_hub.md)\n{filler}\n"),
            &[("project_hub", "body")],
        ),
        "index-over-ceiling",
    );
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(found[0].detail.contains("over"), "{:?}", found[0].detail);
}

#[test]
fn an_index_under_the_ceiling_is_silent() {
    let dir = tempfile::tempdir().expect("tempdir");
    let found = all_findings(
        &corpus(
            dir.path(),
            "# Memory index\n- [hub](project_hub.md)\n",
            &[("project_hub", "body")],
        ),
        "index-over-ceiling",
    );
    assert!(found.is_empty(), "{found:?}");
}

/// It must stay a WARNING until the corpus reaches zero, and this test is
/// the thing that says so. `claude-sync` sets `corpus_ok=false` on any lint
/// ERROR and withholds the entire corpus from its history — so promoting this
/// while the root is over would not tighten the budget, it would stop every
/// memory being committed at all. A gate that can never go green is not a
/// signal; that is how memview's own gate became unpassable. Promote it
/// in a one-word edit once the root is under, and delete this test in the same
/// edit rather than around it.
#[test]
fn the_ceiling_rule_is_a_warning_while_the_corpus_is_over_it() {
    let dir = tempfile::tempdir().expect("tempdir");
    let filler = "x".repeat(memview::lint::INDEX_CEILING + 1);
    let found = all_findings(
        &corpus(
            dir.path(),
            &format!("# Memory index\n- [hub](project_hub.md)\n{filler}\n"),
            &[("project_hub", "body")],
        ),
        "index-over-ceiling",
    );
    assert_eq!(found[0].severity, Severity::Warning);
}

// ── The teaser: a memory's own line in the index ─────────────────────
//
// The user: "Let's make the teaser text part of the doc itself. The
// automation will be structural, not linguistic." So the field is where the
// index line lives, and the only thing lint can say about it is whether it still
// fits the shape the index needs — one line, and short enough that the ceiling
// can carry a corpus of them.

/// Write a memory whose frontmatter carries `teaser`.
fn corpus_with_teaser(dir: &std::path::Path, teaser: &str) -> Corpus {
    std::fs::write(
        dir.join("MEMORY.md"),
        "# Memory index\n- [t](project_t.md)\n",
    )
    .expect("write index");
    std::fs::write(
        dir.join("project_t.md"),
        format!(
            "---\nname: project_t\ndescription: d\nteaser: {teaser}\nmetadata:\n  type: project\n---\n\nbody\n"
        ),
    )
    .expect("write memory");
    Corpus::load(dir).expect("loads")
}

#[test]
fn a_teaser_the_length_of_an_index_line_is_silent() {
    let dir = tempfile::tempdir().expect("tempdir");
    // The corpus median is 8 bytes; this is longer than that and still fine.
    let found = all_findings(&corpus_with_teaser(dir.path(), "co-use"), "teaser-shape");
    assert!(found.is_empty(), "{found:?}");
}

#[test]
fn a_description_pasted_into_the_teaser_is_reported() {
    // The failure this catches: `description` and `teaser` answer different
    // questions — relevance read alone versus a cue read among hundreds — and
    // the wrong one costs the ceiling ~24x per entry.
    let dir = tempfile::tempdir().expect("tempdir");
    let pasted = "x".repeat(memview::lint::TEASER_MAX + 1);
    let found = all_findings(&corpus_with_teaser(dir.path(), &pasted), "teaser-shape");
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(
        found[0].detail.contains("over the"),
        "{:?}",
        found[0].detail
    );
}

#[test]
fn a_teaser_at_the_cap_exactly_is_silent() {
    // The boundary, in the direction that can fail: `>` not `>=`.
    let dir = tempfile::tempdir().expect("tempdir");
    let exact = "x".repeat(memview::lint::TEASER_MAX);
    let found = all_findings(&corpus_with_teaser(dir.path(), &exact), "teaser-shape");
    assert!(found.is_empty(), "{found:?}");
}

#[test]
fn a_memory_without_a_teaser_is_not_a_finding() {
    // 349 of the corpus lack one. A rule that opens with 349 warnings is a wall
    // nobody works down, and the corpus convention is a warning worked to zero —
    // so absence is COUNTED in the index-stamp, never reported per memory.
    let dir = tempfile::tempdir().expect("tempdir");
    let found = all_findings(
        &corpus(
            dir.path(),
            "# Memory index\n- [hub](project_hub.md)\n",
            &[("project_hub", "body")],
        ),
        "teaser-shape",
    );
    assert!(found.is_empty(), "{found:?}");
}

// ── A memory cannot have been changed before it existed ──────────────

/// One memory carrying both stamps, and an index that reaches it.
fn dated(dir: &std::path::Path, created: &str, modified: &str) -> Corpus {
    std::fs::write(
        dir.join("MEMORY.md"),
        "# Memory index\n- [one](project_one.md)\n",
    )
    .expect("write index");
    std::fs::write(
        dir.join("project_one.md"),
        format!(
            "---\nname: project_one\ndescription: d\nmetadata:\n  type: project\n  \
             created: {created}\n  modified: {modified}\n---\n\nbody\n"
        ),
    )
    .expect("write memory");
    Corpus::load(dir).expect("loads")
}

#[test]
fn a_memory_created_after_it_was_modified_is_an_error() {
    // A shape memories have really been in: git shows a file existing
    // before the `created` a later backfill wrote for it. Nothing downstream
    // reads the pair together, so they sat unremarked — a memory whose age is
    // stated backwards still recalls and still renders.
    let dir = tempfile::tempdir().expect("tempdir");
    let found = all_findings(
        &dated(dir.path(), "2026-08-21T00:00:00Z", "2026-08-19T00:00:00Z"),
        "created-after-modified",
    );

    assert_eq!(found.len(), 1, "{found:?}");
    // Both stamps in the message: which one to repair is not decidable from
    // either alone, and the person reading this has to pick.
    assert!(
        found[0].detail.contains("2026-08-21"),
        "{:?}",
        found[0].detail
    );
    assert!(
        found[0].detail.contains("2026-08-19"),
        "{:?}",
        found[0].detail
    );
}

#[test]
fn a_memory_written_and_never_changed_is_silent() {
    // Equal is the ordinary state of a memory nobody has edited, and the
    // commonest single shape in the corpus. A rule that fired on it would be
    // noise on every new memory.
    let dir = tempfile::tempdir().expect("tempdir");
    let same = "2026-08-19T00:00:00Z";
    assert!(all_findings(&dated(dir.path(), same, same), "created-after-modified").is_empty());
}

#[test]
fn the_stamps_are_compared_as_instants_and_not_as_text() {
    // The case a string comparison gets backwards. `08:00:00+03:00` is
    // 05:00 UTC, which is BEFORE `06:00:00Z` — but sorts after it as text, and
    // both shapes are written into this corpus. A rule on the raw frontmatter
    // would report a memory that is perfectly in order.
    let dir = tempfile::tempdir().expect("tempdir");
    let found = all_findings(
        &dated(
            dir.path(),
            "2026-08-21T08:00:00+03:00",
            "2026-08-21T06:00:00Z",
        ),
        "created-after-modified",
    );

    assert!(found.is_empty(), "{found:?}");
}

/// Every racy rule must be a rule, and this test exists because one was
/// not. `RACY` named `"not-in-index"`, renamed to
/// `"unreachable"` when the rule became reachability rather than
/// membership. The dead string compiled, read as deliberate, and matched no
/// finding — so `memory-lint`'s settle-and-retry protected one of its two rules
/// and not the likelier one, in a repository where several sessions write
/// memories at once.
///
/// A name outliving its thing is invisible to every gate that does not compare
/// the two. This is that comparison.
#[test]
fn every_racy_rule_is_a_real_rule() {
    let rules = memview::lint::rule_reasons();
    for id in memview::lint::RACY {
        assert!(
            rules.contains_key(id),
            "RACY names `{id}`, which is not a rule — renamed or deleted, and \
             the retry that quietly stopped covering it is what this catches"
        );
    }
}

/// The retry is for rules a mid-write corpus trips, so each must be an ERROR:
/// a warning does not fail the gate and would need no protection.
#[test]
fn every_racy_rule_is_an_error() {
    let rules = memview::lint::rule_reasons();
    for id in memview::lint::RACY {
        let (severity, _) = rules[id];
        assert_eq!(severity, Severity::Error, "`{id}` is racy but not an error");
    }
}

/// The three ways an indexed memory can carry a role, and the one way it cannot
/// — memview#1537.
///
/// The record counts as a judgement. 597 memories were judged into
/// `memory-roles.json` before the frontmatter field existed, and a rule that
/// read only the frontmatter would report a gap of 597 that is not there. The
/// field is how a memory declares its own role from now on; the record is what
/// the corpus already knows.
#[test]
fn an_indexed_memory_needs_a_role_from_either_source() {
    let dir = tempfile::tempdir().expect("tempdir");
    let d = dir.path();
    let index = "- [a](declares.md)\n- [b](in_record.md)\n- [c](neither.md)\n- [d](typo.md)\n";
    for (name, role) in [
        ("declares", Some("tripwire")),
        ("in_record", None),
        ("neither", None),
        // An unrecognised word must read as UNJUDGED, not as a third kind —
        // otherwise a typo silently exempts a memory from demotion forever,
        // which is the failure this rule exists to catch.
        ("typo", Some("tripwyre")),
    ] {
        let front = role.map_or(String::new(), |r| format!("role: {r}\n"));
        std::fs::write(
            d.join(format!("{name}.md")),
            format!(
                "---\nname: {name}\ndescription: d\n{front}metadata:\n  type: project\n---\n\nbody\n"
            ),
        )
        .expect("write");
    }
    std::fs::write(d.join("MEMORY.md"), index).expect("write index");
    let corpus = Corpus::load(d).expect("loads");

    let roles = serde_json::json!({ "roles": { "in_record": "pointer" } });
    let flagged: Vec<String> = check(&corpus, None, Some(&roles))
        .into_iter()
        .filter(|f| f.rule == "unjudged-role")
        .map(|f| f.memory)
        .collect();
    assert_eq!(flagged, vec!["neither".to_string(), "typo".to_string()]);

    // Without the record the rule is SKIPPED, not inverted — a lint run on a
    // fresh checkout must not invent 597 findings it has no evidence for.
    let none: Vec<String> = check(&corpus, None, None)
        .into_iter()
        .filter(|f| f.rule == "unjudged-role")
        .map(|f| f.memory)
        .collect();
    assert!(none.is_empty(), "skipped without the record, got {none:?}");
}

/// The hook's half of the rule: only a line THIS change adds is judged, so the
/// session that adds it is the one told — not the nightly, not the memory's last
/// writer. A line already there, or moved, is not this change's doing.
#[test]
fn only_an_index_line_this_change_adds_must_bring_a_role() {
    let dir = tempfile::tempdir().expect("tempdir");
    let d = dir.path();
    for (name, role) in [
        ("old_unjudged", None),
        ("declares", Some("pointer")),
        ("in_record", None),
        ("neither", None),
    ] {
        let front = role.map_or(String::new(), |r| format!("role: {r}\n"));
        std::fs::write(
            d.join(format!("{name}.md")),
            format!(
                "---\nname: {name}\ndescription: d\n{front}metadata:\n  type: project\n---\n\nbody\n"
            ),
        )
        .expect("write");
    }
    let before = "## A\n- [o](old_unjudged.md)\n";
    let after = "## B\n- [o](old_unjudged.md)\n- [d](declares.md)\n- [r](in_record.md)\n- [n](neither.md)\n";
    std::fs::write(d.join("MEMORY.md"), after).expect("write index");
    let corpus = Corpus::load(d).expect("loads");
    let roles = serde_json::json!({ "roles": { "in_record": "tripwire" } });

    assert_eq!(
        memview::lint::newly_unjudged(before, after, &corpus, &roles),
        vec!["neither".to_string()],
        "an old line, moved to another section, is not this change's"
    );
}

/// A lone topic word is CORRECT for a pointer and mute for a tripwire
///: it names a subject and warns nobody. The pointer half
/// is the control that makes the tripwire half mean anything.
#[test]
fn a_tripwire_whose_line_states_no_claim_is_reported_and_a_pointers_is_not() {
    let dir = tempfile::tempdir().expect("tempdir");
    let d = dir.path();
    let index = concat!(
        "## Rules\n",
        "- [TDD](mute_trip.md)\n",
        "- [**a SILENT ablation is TWO findings**](bold_trip.md)\n",
        "- [the state doc already held it](wordy_trip.md)\n",
        "- [no CoA](short_trip.md)\n",
        "- [absence≠evid](relation_trip.md)\n",
        "- [amun](mute_pointer.md)\n"
    );
    for name in [
        "mute_trip",
        "bold_trip",
        "wordy_trip",
        "short_trip",
        "relation_trip",
        "mute_pointer",
    ] {
        std::fs::write(
            d.join(format!("{name}.md")),
            format!("---\nname: {name}\ndescription: d\nmetadata:\n  type: project\n---\n\nb\n"),
        )
        .expect("write");
    }
    std::fs::write(d.join("MEMORY.md"), index).expect("write index");
    let corpus = Corpus::load(d).expect("loads");
    let roles = serde_json::json!({ "roles": {
        "mute_trip": "tripwire", "bold_trip": "tripwire",
        "wordy_trip": "tripwire", "short_trip": "tripwire",
        "relation_trip": "tripwire", "mute_pointer": "pointer",
    }});
    let flagged: Vec<String> = check(&corpus, None, Some(&roles))
        .into_iter()
        .filter(|f| f.rule == "mute-tripwire")
        .map(|f| f.memory)
        .collect();
    // Only the lone topic word. A short rule (`no CoA`) or relation
    // (`absence≠evid`) says something; the pointer is left alone by design.
    assert_eq!(flagged, vec!["mute_trip".to_string()]);
    assert_eq!(
        memview::lint::rule_reasons()
            .get("mute-tripwire")
            .map(|(s, _)| *s),
        Some(Severity::Error),
        "promoted after a week at zero (memview#1788)"
    );
}

/// The same shape test, accusing the other role. `memory-tiers` demotes on the
/// record, so a pointer whose line states a claim loses that claim its only
/// firing place. The mute-tripwire case above is this one's mirror.
#[test]
fn a_pointer_whose_line_states_a_claim_is_reported_and_a_tripwires_is_not() {
    let dir = tempfile::tempdir().expect("tempdir");
    let d = dir.path();
    let index = concat!(
        "## Rules\n",
        "- [amun](bare_pointer.md)\n",
        "- [the exe's `main` SILENTLY WINS](loud_pointer.md)\n",
        // Short, so only the emphasis can mark it — the rendered label has lost it.
        "- [**SILENTLY WINS**](bold_pointer.md)\n",
        "- [a tripwire states its claim, correctly](loud_trip.md)\n"
    );
    for name in ["bare_pointer", "loud_pointer", "bold_pointer", "loud_trip"] {
        std::fs::write(
            d.join(format!("{name}.md")),
            format!("---\nname: {name}\ndescription: d\nmetadata:\n  type: project\n---\n\nb\n"),
        )
        .expect("write");
    }
    std::fs::write(d.join("MEMORY.md"), index).expect("write index");
    let corpus = Corpus::load(d).expect("loads");
    let roles = serde_json::json!({ "roles": {
        "bare_pointer": "pointer", "loud_pointer": "pointer",
        "bold_pointer": "pointer", "loud_trip": "tripwire",
    }});
    let flagged: Vec<String> = check(&corpus, None, Some(&roles))
        .into_iter()
        .filter(|f| f.rule == "loud-pointer")
        .map(|f| f.memory)
        .collect();
    // Both ways of stating a claim — a four-word clause and an emphasised run —
    // and NEITHER the bare pointer, which is correct, nor the tripwire, whose
    // loud line is its job.
    assert_eq!(
        flagged,
        vec!["bold_pointer".to_string(), "loud_pointer".to_string()]
    );
}

/// A `role:` under `metadata:` is dropped by serde without a word, so the memory
/// reads as unjudged while its author believes it judged. The second file is the
/// control: the same declaration, spelled correctly, must not be accused.
#[test]
fn a_role_under_metadata_is_reported_and_a_top_level_one_is_not() {
    let dir = tempfile::tempdir().expect("tempdir");
    let d = dir.path();
    std::fs::write(
        d.join("buried.md"),
        "---\nname: buried\ndescription: d\nmetadata:\n  type: reference\n  role: tripwire\n---\n\nb\n",
    )
    .expect("write");
    std::fs::write(
        d.join("plain.md"),
        "---\nname: plain\ndescription: d\nrole: tripwire\nmetadata:\n  type: reference\n---\n\nb\n",
    )
    .expect("write");
    std::fs::write(
        d.join("MEMORY.md"),
        "## R\n- [b](buried.md)\n- [p](plain.md)\n",
    )
    .expect("write");

    let corpus = Corpus::load(d).expect("loads");
    let flagged: Vec<String> = check(&corpus, None, None)
        .into_iter()
        .filter(|f| f.rule == "misplaced-role")
        .map(|f| f.memory)
        .collect();
    assert_eq!(flagged, vec!["buried".to_string()]);
    // And the correctly-spelled one is actually READ, which is the point of moving it.
    assert_eq!(corpus.docs["plain"].meta.role.as_deref(), Some("tripwire"));
    assert_eq!(corpus.docs["buried"].meta.role, None);
}

#[test]
fn a_duplicate_key_is_reported_as_an_unparsable_frontmatter_not_a_missing_field() {
    // The whole frontmatter is defaulted when it does not parse, so EVERY field
    // rule fires on a file that states the field perfectly well. Two of the user's
    // memories sat flagged `missing-description` for a day with descriptions in
    // them; serde_yaml had rejected a second `modified:` a stamping hook appended
    // (reference_an_api_error_can_blame_the_wrong_field).
    let dir = tempfile::tempdir().expect("tempdir");
    std::fs::write(dir.path().join("MEMORY.md"), "# Memory index\n").expect("write index");
    std::fs::write(
        dir.path().join("project_dup.md"),
        "---\nname: project_dup\ndescription: a description the duplicate key hides\n\
         metadata:\n  modified: 2026-09-20T09:00:00.000Z\n  type: project\n  \
         modified: 2026-09-11T08:40:00.000Z\n---\n\nBody.\n",
    )
    .expect("write memory");
    let corpus = Corpus::load(dir.path()).expect("loads");

    assert_eq!(findings(&corpus, "unparsable-frontmatter"), ["project_dup"]);
    // The consequence rules must stay SILENT: reporting both names the wrong
    // repair, which is how this cost a day.
    assert!(findings(&corpus, "missing-description").is_empty());
}

/// One-word tripwires judged and kept stop being warnings, so a NEW one is seen
/// rather than arriving as number 73 of 73. The acceptance is of
/// a label, not a memory: relabelled, it is new again.
#[test]
fn an_accepted_one_word_tripwire_is_quiet_and_a_new_one_is_not() {
    let dir = tempfile::tempdir().expect("tempdir");
    let d = dir.path();
    let index = concat!(
        "## Rules\n",
        "- [terse](kept_trip.md)\n",
        "- [TDD](new_trip.md)\n",
        "- [rebase](relabelled_trip.md)\n"
    );
    for name in ["kept_trip", "new_trip", "relabelled_trip", "gone_trip"] {
        std::fs::write(
            d.join(format!("{name}.md")),
            format!(
                "---\nname: {name}\ndescription: d\nrole: tripwire\nmetadata:\n  type: feedback\n---\n\nb\n"
            ),
        )
        .expect("write");
    }
    std::fs::write(d.join("MEMORY.md"), index).expect("write index");
    let corpus = Corpus::load(d).expect("loads");
    let roles = serde_json::json!({ "roles": {} });
    let accepted: Accepted = serde_json::from_value(serde_json::json!({
        "decided": "2026-09-25",
        "labels": {
            "kept_trip": "terse",
            "relabelled_trip": "amend",
            "gone_trip": "cd",
        }
    }))
    .expect("parses");

    let findings = check_judged(&corpus, None, Some(&roles), Some(&accepted));
    let named = |rule: &str| -> Vec<String> {
        findings
            .iter()
            .filter(|f| f.rule == rule)
            .map(|f| f.memory.clone())
            .collect()
    };
    assert_eq!(
        named("mute-tripwire"),
        ["new_trip".to_string(), "relabelled_trip".to_string()]
    );
    assert_eq!(
        named("stale-acceptance"),
        ["gone_trip".to_string(), "relabelled_trip".to_string()]
    );

    // The control: without the record every one-word tripwire is reported.
    let unrecorded: Vec<String> = check(&corpus, None, Some(&roles))
        .into_iter()
        .filter(|f| f.rule == "mute-tripwire")
        .map(|f| f.memory)
        .collect();
    assert_eq!(unrecorded.len(), 3, "{unrecorded:?}");
}
