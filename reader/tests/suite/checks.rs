//! Which checks a call runs, and what its output says of each.

use reader::checks::{Check, answers, of};

const HOME: &str = "/home/example";
const CWD: &str = "/home/example/Code/r";

fn checks(command: &str) -> Vec<Check> {
    let script = reader::syntax::parse(command).expect("parses");
    let ran = reader::project::read(command).expect("reads");
    of(
        &script,
        &reader::shell_files::trace(&ran, Some(CWD), HOME).steps,
    )
}

fn names(command: &str) -> Vec<String> {
    checks(command)
        .into_iter()
        .map(|check| check.name)
        .collect()
}

/// Each check of a call as it would be drawn: `✓ 3 passed`, `✗`, or `?`.
fn said(command: &str, printed: &str, ok: Option<bool>) -> Vec<String> {
    answers(&checks(command), printed, ok)
        .into_iter()
        .map(|answer| match answer {
            None => "?".to_string(),
            Some(answer) => format!("{} {}", if answer.ok { "✓" } else { "✗" }, answer.says)
                .trim_end()
                .to_string(),
        })
        .collect()
}

#[test]
fn a_check_is_named_by_what_it_checks() {
    assert_eq!(
        names("cargo test -p reader --test suite predict"),
        ["tests of reader"]
    );
    assert_eq!(
        names("nix develop -c bash -c 'cd frontend && npx prettier --check src'"),
        ["prettier"]
    );
    assert_eq!(
        names("cargo fmt --all --check && cargo clippy --workspace -- -D warnings && cargo test"),
        ["formatting", "clippy", "tests"]
    );
    assert_eq!(
        names("cd frontend && npx ng test console-web --watch=false"),
        ["tests of console-web"]
    );
    assert_eq!(
        names("pnpm run build:console && pnpm lint"),
        ["build:console", "lint"]
    );
    assert_eq!(
        names("./gradlew :app:testDebugUnitTest"),
        ["testDebugUnitTest"]
    );
    assert_eq!(
        names("nix run 'git+file:../dev-lint?ref=HEAD#gate' -- . gate.json"),
        ["gate"]
    );
    assert_eq!(names("scripts/gen-types.sh --check"), ["gen-types"]);
    assert_eq!(names("ssh isis 'cd /srv/x && cargo test'"), ["tests"]);
}

/// `scripts/dev cargo test` runs the tests, whatever the script does around them.
#[test]
fn a_script_given_a_check_to_run_is_named_by_it() {
    assert_eq!(
        names("scripts/dev cargo nextest run -p backend"),
        ["tests of backend"]
    );
    assert_eq!(names("L=/x; $L/in.sh pnpm run lint"), ["lint"]);
    assert_eq!(names("./sh.sh cargo fmt --check"), ["formatting"]);
    assert_eq!(
        names("nix run ../dev-lint#with-test-db -- --user u --port 33 -- cargo test --test db"),
        ["tests"]
    );
    // It answers in that check's words.
    assert_eq!(
        said(
            "./sh.sh cargo test",
            "test result: ok. 3 passed; 0 failed; 0 ignored",
            None
        ),
        ["✓ 3 passed"]
    );
    // Not one that is only told the words, nor one whose own name says it checks.
    assert!(names("./say.sh 'cargo test'").is_empty());
    assert_eq!(names("./check.sh src"), ["check"]);
}

#[test]
fn a_flake_is_named_by_its_last_part_and_an_unknown_program_not_at_all() {
    assert_eq!(
        names("nix run 'git+file:../dev-lint?ref=HEAD' -- ."),
        ["dev-lint"]
    );
    assert_eq!(names("nix run ../dev-lint -- ."), ["dev-lint"]);
    assert!(names("B=$(cat at.txt); $B --check gate.dhall").is_empty());
}

#[test]
fn a_check_knows_where_it_ran() {
    let ran: Vec<_> = checks("cargo test; cd ../q && cargo test")
        .into_iter()
        .map(|check| check.dir)
        .collect();
    assert_eq!(
        ran,
        [
            Some(CWD.to_string()),
            Some("/home/example/Code/q".to_string())
        ]
    );
}

#[test]
fn what_changes_the_tree_or_only_asks_is_no_check() {
    for command in [
        "cargo fmt --all",
        "npx prettier --write src",
        "eslint --fix src",
        "cargo run -p console",
        "cargo metadata --format-version 1",
        "git diff --check",
        "[ -f x ] && test -d y",
        "pnpm install --frozen-lockfile",
        "grep -c 'cargo test' notes.md",
        "nix run nixpkgs#hello",
    ] {
        assert_eq!(names(command), [""; 0], "{command}");
    }
}

#[test]
fn the_tests_of_every_binary_are_one_answer() {
    assert_eq!(
        said(
            "cargo test -p console-tui 2>&1 | tail -20",
            "test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s\n\
             test result: FAILED. 64 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.02s\n\
             error: test failed, to rerun pass `-p console-tui --test suite`",
            Some(true),
        ),
        ["✗ 1 failed, 67 passed"]
    );
    assert_eq!(
        said(
            "cargo nextest run 2>&1 | tail -3",
            "     Summary [   2.826s] 7 tests run: 6 passed (1 slow), 1 failed, 446 skipped",
            None,
        ),
        ["✗ 1 failed, 6 passed"]
    );
}

/// `error: test failed` is what cargo prints after any failing test. Read as a
/// compiler's error it drew a run of 67 passed and 1 failed as one that did not
/// build.
#[test]
fn a_failing_test_is_not_a_failing_build() {
    assert_eq!(
        said(
            "cargo test 2>&1 | tail -3",
            "error: test failed, to rerun pass `--test suite`",
            None,
        ),
        ["✗ failed"]
    );
    assert_eq!(
        said(
            "cargo test 2>&1 | tail -3",
            "error[E0308]: mismatched types\nerror: could not compile `reader` (lib) due to 1 previous error",
            None,
        ),
        ["✗ did not build"]
    );
}

#[test]
fn each_tool_is_read_in_its_own_words() {
    let one = |command: &str, printed: &str| said(command, printed, None).join(" ");
    assert_eq!(
        one(
            "npx ng test console-web 2>&1 | tail",
            "\x1b[2m      Tests \x1b[22m \x1b[1m\x1b[32m449 passed\x1b[39m\x1b[22m\x1b[90m (449)\x1b[39m"
        ),
        "✓ 449 passed"
    );
    assert_eq!(
        one(
            "npx vitest run | tail",
            "      Tests  2 failed | 10 passed (12)"
        ),
        "✗ 2 failed, 10 passed"
    );
    // Three files would not load, so what they hold never ran.
    assert_eq!(
        one(
            "npx vitest run | tail -5",
            " Test Files  3 failed | 5 passed (8)\n      Tests  62 passed (62)",
        ),
        "✗ a file failed, 62 passed"
    );
    assert_eq!(
        one(
            "npx playwright test | tail -4",
            "  1 failed\n    [chromium] › a.spec.ts:3:5 › it\n  62 passed (27.8s)"
        ),
        "✗ 1 failed, 62 passed"
    );
    assert_eq!(
        one(
            "npx eslint src | tail",
            "✖ 37 problems (37 errors, 0 warnings)"
        ),
        "✗ 37 errors"
    );
    assert_eq!(
        one(
            "lake build | tail -1",
            "Build completed successfully (263 jobs)."
        ),
        "✓ built"
    );
    assert_eq!(
        one("./gradlew assembleDebug | tail -3", "BUILD FAILED in 6s"),
        "✗ failed"
    );
    assert_eq!(
        one("ruff check . | tail -1", "Found 3 errors."),
        "✗ 3 errors"
    );
    assert_eq!(
        one("pytest -q | tail -1", "1 failed, 9 passed in 0.31s"),
        "✗ 1 failed, 9 passed"
    );
    assert_eq!(
        one(
            "transcript-lint | tail -1",
            "43 transcript(s), 6367511 lines, 18 damaged"
        ),
        "✗ 18 damaged rows"
    );
    assert_eq!(one("memory-lint | tail -1", "no errors"), "✓ no errors");
}

#[test]
fn a_commit_answers_with_its_gate() {
    let commit = "git commit -q -m 'a' > /tmp/c.log 2>&1; echo rc=$?; tail -9 /tmp/c.log";
    assert_eq!(names(commit), ["commit gate"]);
    assert_eq!(
        said(
            commit,
            "rc=0\n✓ memview gate passed (26 checks, 6m 53s wall, 13m 02s of rows)",
            Some(true)
        ),
        ["✓ all 26 checks"]
    );
    assert_eq!(
        said(
            commit,
            "rc=1\n✗ travel gate failed (2/15 checks, 1m 41s):",
            Some(true)
        ),
        ["✗ 2 of 15 checks failed"]
    );
    assert_eq!(said(commit, "rc=0", Some(true)), ["✓"]);
    assert_eq!(
        said("git commit -q -m a; git log -1", "", Some(true)),
        ["?"]
    );
}

/// The exit status is a check's own only when nothing else could have set it.
#[test]
fn the_exit_status_answers_where_it_is_the_checks_own() {
    assert_eq!(said("npx tsc -p .", "", Some(true)), ["✓"]);
    assert_eq!(said("cd frontend && npx tsc -p .", "", Some(false)), ["✗"]);
    // A pipe's status is its last command's, and a background job's is no one's.
    assert_eq!(said("shellcheck a.sh | tail -3", "", Some(true)), ["?"]);
    assert_eq!(said("shellcheck a.sh &", "", Some(true)), ["?"]);
    assert_eq!(said("! shellcheck a.sh", "", Some(true)), ["?"]);
    assert_eq!(said("shellcheck a.sh || true", "", Some(true)), ["?"]);
    assert_eq!(said("shellcheck a.sh; ls", "", Some(true)), ["?"]);
    // A chain that worked worked all along; one that failed failed somewhere.
    assert_eq!(
        said("cargo fmt --check && cargo clippy", "", Some(true)),
        ["✓", "✓"]
    );
    assert_eq!(
        said("cargo fmt --check && cargo clippy", "", Some(false)),
        ["?", "?"]
    );
}

#[test]
fn a_check_that_let_the_next_one_run_passed() {
    assert_eq!(
        said(
            "cargo fmt --check && cargo clippy && cargo test",
            "test result: FAILED. 1 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s",
            Some(false),
        ),
        ["✓", "✓", "✗ 1 failed, 1 passed"]
    );
}

/// The words are an earlier run's where the exit status contradicts them: here a
/// crash cargo prints no result for.
#[test]
fn the_exit_status_outranks_the_words() {
    assert_eq!(
        said(
            "cargo test",
            "test result: ok. 10 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s",
            Some(false),
        ),
        ["✗"]
    );
}

#[test]
fn answers_go_to_several_checks_only_when_there_are_as_many() {
    let two = "npx vitest run a | tail -1; npx vitest run b | tail -1";
    let line = |p: usize| format!("      Tests  {p} passed ({p})\n");
    assert_eq!(
        said(two, &(line(1) + &line(2)), None),
        ["✓ 1 passed", "✓ 2 passed"]
    );
    assert_eq!(
        said(two, &(line(1) + &line(2) + &line(3)), None),
        ["?", "?"]
    );
    // Each in its own words: a run that failed two ways is still one run.
    assert_eq!(
        said(
            "pnpm test | grep Tests; pnpm run build | grep -i error | wc -l; npx playwright test | tail -4",
            "      Tests  67 passed (67)\n0\n  1 failed\n    [chromium] › a\n  31 passed (22.0s)",
            None,
        ),
        ["✓ 67 passed", "?", "✗ 1 failed, 31 passed"]
    );
    // `Finished` is printed by both; whose it is is not said.
    assert_eq!(
        said(
            "cargo clippy | grep Fin; cargo test | tail -1",
            "    Finished `dev` profile [unoptimized + debuginfo] target(s) in 1.82s\n\
             test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s",
            None,
        ),
        ["?", "✓ 4 passed"]
    );
}

#[test]
fn a_check_whose_output_went_to_a_file_says_which() {
    assert_eq!(
        checks("cargo test > /tmp/t.log 2>&1")[0].logs,
        ["/tmp/t.log"]
    );
}

/// A filter that shows only failures says a pass by printing nothing: whether it
/// would have shown one is what the evaluator answers.
#[test]
fn silence_is_a_pass_where_a_failure_would_have_shown() {
    let clippy =
        "cd x && cargo clippy -q --all-targets 2>&1 | grep -E '^(warning|error)' -A6 | head -12";
    assert_eq!(said(clippy, "", Some(true)), ["✓"]);
    // A lint is an error the reader has no words for; it is not silence.
    assert_eq!(
        said(
            clippy,
            "error: consider using `sort_by_key`\n  --> src/a.rs:3:5",
            Some(true)
        ),
        ["?"]
    );
    // This one shows no error, whatever happened.
    assert_eq!(
        said("cargo clippy 2>&1 | grep -c '^warning'", "0", Some(true)),
        ["?"]
    );
    assert_eq!(
        said(
            "cargo clippy 2>&1 | grep -- '-->' | head",
            "  --> src/a.rs:3:5",
            Some(true)
        ),
        ["?"]
    );
    // A build that breaks is not shown by a filter for failing tests.
    assert_eq!(
        said(
            "cargo test 2>&1 | grep -E 'FAILED|panicked' | head",
            "",
            Some(true)
        ),
        ["?"]
    );
    assert_eq!(
        said(
            "cargo test 2>&1 | grep -E '^error|FAILED|panicked' | head",
            "",
            Some(true)
        ),
        ["✓"]
    );
    // Nothing it waited for may have stopped it: then it said nothing for not
    // having run.
    let after = "./edit.sh && cargo clippy 2>&1 | grep '^error' | head -3";
    assert_eq!(said(after, "", Some(true)), ["✓"]);
    assert_eq!(said(after, "", Some(false)), ["?"]);
    assert_eq!(said(&format!("{after}; ls"), "", Some(true)), ["?"]);
    assert_eq!(
        said(
            "cd a && ./edit.sh\ncd b && nix develop -c bash -c \"cd c && cargo clippy 2>&1 | grep '^error'\"; ls",
            "",
            Some(true),
        ),
        ["✓"]
    );
    let inside =
        "./edit.sh && nix develop -c bash -c \"cargo clippy 2>&1 | grep '^error' | head -3\"; ls";
    assert_eq!(said(inside, "", Some(true)), ["?"]);
    assert_eq!(
        said(&format!("cd x; {}", &inside[13..]), "", Some(true)),
        ["✓"]
    );
    // A program that is not there says so in the shell's words.
    assert_eq!(
        said(
            "cargo test 2>&1 | tail -15",
            "bash: line 102: cargo: command not found",
            Some(true)
        ),
        ["?"]
    );
    // Nine lines came through a `tail` of ten, so nothing was cut; at ten, the
    // failure may have been.
    let around = "bash -c \"cargo clippy 2>&1 | grep '^error'; ls\" 2>&1 | tail";
    assert_eq!(said(around, &"a\n".repeat(9), Some(true)), ["✓"]);
    assert_eq!(said(around, &"a\n".repeat(10), Some(true)), ["?"]);
    // A package manager's last word on a script that failed, whatever ran.
    let script = "pnpm run check:all 2>&1 | tail -3";
    assert_eq!(said(script, "", Some(true)), ["✓"]);
    assert_eq!(
        said(
            script,
            "[ELIFECYCLE] Command failed with exit code 1.",
            Some(true)
        ),
        ["✗ failed"]
    );
    // Where a pass would have shown, silence is none; where both would have, the
    // check never ran.
    let results = "cargo test 2>&1 | grep -E 'test result|FAILED' | head -2";
    assert_eq!(said(results, "", Some(true)), ["✗ no result"]);
    assert_eq!(said("cargo test 2>&1 | tail -3", "", Some(true)), ["?"]);
    assert_eq!(
        said(
            &format!("cd a && {results}"),
            "bash: line 1: cd: a: No such file or directory",
            Some(true)
        ),
        ["?"]
    );
    // Two lines came through, so a third may have been cut.
    assert_eq!(
        said(results, "test a ... FAILED\ntest b ... FAILED", Some(true)),
        ["?"]
    );
    assert_eq!(
        said(
            "bash -c 'cargo clippy' > /tmp/c.log 2>&1; echo done",
            "done",
            Some(true)
        ),
        ["?"]
    );
    // The status it prints is missing, so this is not all it printed.
    assert_eq!(
        said(&format!("{results}; cargo doc; echo rc=$?"), "", Some(true)),
        ["?", "?"]
    );
    assert_eq!(
        said(
            clippy,
            "warning: Git tree '/home/example/Code/r' is dirty",
            Some(true)
        ),
        ["✓"]
    );
    // What went into words or a file was not shown.
    assert_eq!(
        said(
            "n=$(cargo clippy 2>&1 | grep '^error'); echo done",
            "done",
            Some(true)
        ),
        ["?"]
    );
    assert_eq!(
        said(
            "cargo clippy > /tmp/c.log 2>&1; echo done",
            "done",
            Some(true)
        ),
        ["?"]
    );
    // Nor was what the harness cut off.
    assert_eq!(
        said(
            clippy,
            "<persisted-output>\nOutput too large (36.3KB).",
            Some(true)
        ),
        ["?"]
    );
}

/// `cd x && check | tail` ends with `tail`'s status, inside a shell or out.
#[test]
fn a_pipe_hides_the_checks_status() {
    for command in [
        "cd x && shellcheck a.sh | tail -3",
        "cd x && shellcheck a.sh | tail -3 && echo done",
        "nix develop -c bash -c 'cd x && shellcheck a.sh | tail -3'",
        "nix develop -c bash -c 'cd x && shellcheck a.sh' | tail -3",
        "(cd x && shellcheck a.sh) | tail -3",
    ] {
        assert_eq!(said(command, "", Some(true)), ["?"], "{command}");
    }
    assert_eq!(
        said(
            "nix develop -c bash -c 'cd x && shellcheck a.sh'",
            "",
            Some(true)
        ),
        ["✓"]
    );
}

#[test]
fn a_status_the_script_prints_is_the_checks() {
    let two = "shellcheck a.sh > /tmp/a.log 2>&1; echo \"lint rc=$?\"; npx tsc -p . > /dev/null; echo rc=$?; ls";
    assert_eq!(said(two, "lint rc=0\nrc=2\na.ts", Some(true)), ["✓", "✗"]);
    let same = "shellcheck a.sh; echo $?; shellcheck b.sh; echo $?";
    assert_eq!(said(same, "0\n1", Some(true)), ["✓", "✗"]);
    assert_eq!(said(same, "0", Some(true)), ["?", "?"]);
    // The status `echo` prints here is `tail`'s.
    assert_eq!(
        said("shellcheck a.sh | tail -3; echo rc=$?", "rc=0", Some(true)),
        ["?"]
    );
}
