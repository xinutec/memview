//! The checks a call runs — tests, builds, linters, the gate a commit goes
//! through — and what its output says of each.
//!
//! An answer is read off a line the tool prints as one; off the exit status where
//! it is the check's own, or where the script printed it; and off silence where a
//! failure would have been seen, which the evaluator is asked — `cargo clippy 2>&1
//! | grep '^error'` prints nothing when it passes. Anything less is no answer: a
//! wrong verdict is worse than none, so a caller draws [`None`] as unread and
//! never as passed.

use std::sync::LazyLock;

use regex::Regex;

use crate::outcome::refused_dirs;
use crate::predict::{Files, predict};
use crate::shell::{Place, Reached};
use crate::shell_files::Step;
use crate::shell_ops::{Op, basename, flag_values, innermost, is_python, verb_kind};
use crate::syntax::ast::{Item, Script};

/// The shell's own words, which are no work of their own: a check is looked for past them.
/// A program that touches no file is not one of them, whatever [`Op::Nothing`] says.
const CONTEXT: &[&str] = &[
    "cd", "pushd", "popd", "echo", "printf", "sleep", "true", "false", ":", "export", "set",
    "unset", "shift", "wait", "exit", "return", "break", "continue", "pwd", "type", "which",
    "command", "test", "[", "read", "local", "declare", "typeset", "let", "source", ".", "eval",
    "hash", "trap", "ulimit", "umask", "alias", "unalias", "date", "time", "times", "getopts",
    "for", "while", "until", "if", "case", "select", "seq", "basename", "dirname",
];

/// One check a call runs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Check {
    /// What it checks, in a few words: `tests of reader`, `clippy`, `commit gate`.
    pub name: String,
    pub tool: Tool,
    /// The directory it ran in, where the script says.
    pub dir: Option<String>,
    settles: Settles,
    ran: Ran,
    /// The call's next check runs only when this one passes.
    gates: bool,
    /// The line the script prints this check's exit status on, `$?` as written.
    status: Option<String>,
    silence: Silence,
    /// A package manager ran it, and says so when it fails.
    script: bool,
    /// The files its output was sent to, which a later call may read.
    pub logs: Vec<String>,
}

/// Whose words a check answers in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tool {
    CargoTest,
    /// Any other cargo subcommand that compiles.
    Rustc,
    Rustfmt,
    Vitest,
    Playwright,
    /// And stylelint, which prints the same summary.
    Eslint,
    Prettier,
    Tsc,
    /// Angular's.
    Bundler,
    Python,
    Gradle,
    Lake,
    Nix,
    /// `dev-lint`'s gate, which every commit in a repository that has one runs.
    Gate,
    /// Known only by its name: any tool's words will do.
    Other,
}

/// What the call's exit status says about one of its checks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Settles {
    /// It is the check's own.
    Both,
    /// Zero means the check passed; another status may be an earlier command's.
    Zero,
    /// Nothing: something else ran after it, or it ran in the background.
    Neither,
}

/// Whether a check ran at all, which its silence cannot say.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Ran {
    /// Whatever the rest of the call did.
    Surely,
    /// If the call ended with zero: what it waited for is in the same chain.
    IfZero,
    Unsaid,
}

/// What it means that a check's pipe showed nothing.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct Silence {
    /// Had it failed, its pipe would have shown so; had it passed, likewise. When
    /// both would have, silence says it never ran.
    failure_shows: bool,
    pass_shows: bool,
    /// The pipe, whose words tell what of the call's output is the check's.
    pipe: Vec<Vec<String>>,
    /// It is silence only while the call printed fewer lines than this: a `tail`
    /// around the check's shell counts them all.
    under: usize,
}

/// What one run of a check answered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Answer {
    pub ok: bool,
    /// `69 passed`, `1 failed, 67 passed`, `did not build`; empty when only the
    /// exit status or the silence says.
    pub says: String,
}

/// The checks a call runs, in order. `steps` is the trace of `script`.
pub fn of(script: &Script, steps: &[Step]) -> Vec<Check> {
    let own_status = ends_plainly(script);
    let found: Vec<(usize, String, Tool)> = steps
        .iter()
        .enumerate()
        .filter_map(|(at, step)| {
            let (name, tool) = named(command(step), step.op.as_ref())?;
            Some((at, name, tool))
        })
        .collect();
    found
        .iter()
        .enumerate()
        .map(|(nth, (at, name, tool))| {
            let readers = through(steps, *at);
            // A pipe's status is its last command's.
            let piped = readers.as_ref().is_none_or(|readers| !readers.is_empty());
            // The status the call reports is that of the chain this one is in.
            let last_chain = own_status
                && steps[at + 1..]
                    .iter()
                    .all(|step| step.reached == Reached::OnSuccess);
            Check {
                name: name.clone(),
                tool: *tool,
                dir: steps[*at].cwd.clone(),
                settles: match (last_chain && !piped, certain(steps, *at)) {
                    (true, true) if at + 1 == steps.len() => Settles::Both,
                    (true, _) if steps[*at].reached != Reached::Sometimes => Settles::Zero,
                    _ => Settles::Neither,
                },
                ran: match (certain(steps, *at), last_chain) {
                    (true, _) => Ran::Surely,
                    (_, true) if steps[*at].reached != Reached::Sometimes => Ran::IfZero,
                    _ => Ran::Unsaid,
                },
                gates: !piped
                    && found.get(nth + 1).is_some_and(|(next, ..)| {
                        steps[at + 1..=*next]
                            .iter()
                            .all(|step| step.said == Reached::OnSuccess)
                    }),
                status: match piped {
                    true => None,
                    false => printed_status(steps, *at),
                },
                silence: readers
                    .filter(|_| within(steps, *at).all(|step| !redirected(&steps[step])))
                    .map(|readers| silence(*tool, is_script(command(&steps[*at])), &readers))
                    .unwrap_or_default(),
                script: is_script(command(&steps[*at])),
                logs: steps[*at]
                    .files
                    .iter()
                    .filter(|file| file.write)
                    .map(|file| file.path.clone())
                    .collect(),
            }
        })
        .collect()
}

/// A step, then each shell it is in, innermost first.
fn within(steps: &[Step], at: usize) -> impl Iterator<Item = usize> {
    std::iter::successors(Some(at), |here| {
        (0..*here)
            .rev()
            .find(|shell| steps[*shell].depth < steps[*here].depth)
    })
}

/// Whether what a step prints goes to a file.
fn redirected(step: &Step) -> bool {
    step.redirects.iter().any(|redirect| redirect.write)
}

/// Whether a step runs whatever the rest does: neither it nor a shell it is in
/// waits for anything but a `cd`.
fn certain(steps: &[Step], at: usize) -> bool {
    within(steps, at).all(|here| match steps[here].said {
        Reached::Always => true,
        Reached::Sometimes => false,
        Reached::OnSuccess => {
            // Its `&&` chain, back to the command that starts it.
            let mut chain = steps[..here]
                .iter()
                .rev()
                .filter(|step| step.depth == steps[here].depth);
            loop {
                match chain.next() {
                    Some(step) if !furniture(step) => return false,
                    Some(step) if step.said == Reached::Always => return true,
                    Some(_) => {}
                    None => return true,
                }
            }
        }
    })
}

/// The commands what a step prints goes through, in order, out of every shell it
/// is in, each with whether it is one of the step's own pipe. `None` when it goes
/// into words instead, as a `$( … )`'s does.
fn through(steps: &[Step], at: usize) -> Option<Vec<(&Step, bool)>> {
    let mut out = Vec::new();
    for here in within(steps, at) {
        let step = &steps[here];
        for place in step.pipes.iter().rev() {
            for next in place.at + 1..place.of {
                let there = |at: &Place| at.pipe == place.pipe && at.at == next;
                let reader = steps[here + 1..]
                    .iter()
                    .take_while(|other| other.depth >= step.depth)
                    .find(|other| other.depth == step.depth && other.pipes.iter().any(there))?;
                out.push((reader, here == at));
            }
        }
    }
    Some(out)
}

/// `echo rc=$?` right after a check: the line it prints the status on.
fn printed_status(steps: &[Step], at: usize) -> Option<String> {
    let next = steps.get(at + 1)?;
    let (echo, words) = next.argv.split_first()?;
    let line = words.join(" ");
    (echo == "echo"
        && next.depth == steps[at].depth
        && next.pipes == steps[at].pipes
        && next.redirects.is_empty()
        && line.matches("$?").count() == 1)
        .then_some(line)
}

/// Whether the script's exit status is its last pipeline's: neither left running
/// nor negated.
fn ends_plainly(script: &Script) -> bool {
    let last = script.items.iter().rev().find_map(|item| match item {
        Item::List(list) => Some(list),
        Item::Comment(_) => None,
    });
    last.is_some_and(|list| {
        let end = list.rest.last().map_or(&list.first, |link| &link.pipeline);
        !list.background && !end.negated
    })
}

/// A `cd` or a shell word, or a wrapper whose commands are steps of their own:
/// not where a chain that ends in a check fails.
fn furniture(step: &Step) -> bool {
    matches!(step.op, Some(Op::ChangeDir { .. } | Op::Nested { .. }))
        || innermost(&step.argv)
            .first()
            .is_some_and(|head| CONTEXT.contains(&basename(head)))
}

/// The command line of the check a step runs: its own, or one it gives a script to
/// run, as `with-test-db -- cargo test` does.
fn command(step: &Step) -> &[String] {
    let argv = innermost(&step.argv);
    let runs = matches!(step.op, Some(Op::Run { .. }))
        || matches!(argv, [nix, run, ..] if nix == "nix" && run == "run");
    let given = (1..argv.len()).filter(|at| runs && (*at == 1 || argv[at - 1] == "--"));
    given
        .map(|at| innermost(&argv[at..]))
        .find(|given| named(given, None).is_some_and(|(_, tool)| tool != Tool::Other))
        .unwrap_or(argv)
}

/// What a command line checks and whose words it answers in, when it is a check.
/// `op` is what the step it is of does.
fn named(argv: &[String], op: Option<&Op>) -> Option<(String, Tool)> {
    if matches!(
        op,
        Some(Op::Nested { .. } | Op::Remote { .. } | Op::RemoteRun { .. } | Op::Write { .. })
    ) {
        return None;
    }
    let head = basename(argv.first()?);
    // An unresolved `$B` names no program.
    if CONTEXT.contains(&head) || head.starts_with('$') {
        return None;
    }
    let words: Vec<&str> = argv[1..]
        .iter()
        .map(String::as_str)
        .filter(|word| !word.starts_with(['-', '+']))
        .collect();
    let has = |flag: &str| argv.iter().any(|word| word == flag);
    let sub = words.first().copied().unwrap_or_default();
    let of = |what: &str, whose: &[&str]| match whose {
        [] => what.to_string(),
        _ => format!("{what} of {}", whose.join(", ")),
    };
    let packages = || flag_values(argv, &["-p", "--package"]);
    let named = words.get(1..2).unwrap_or_default();
    Some(match (head, sub) {
        ("cargo", "test" | "nextest") => (of("tests", &packages()), Tool::CargoTest),
        ("cargo", "clippy" | "check" | "build" | "doc") if !has("--fix") => {
            (of(sub, &packages()), Tool::Rustc)
        }
        ("cargo", "fmt") if has("--check") => ("formatting".to_string(), Tool::Rustfmt),
        ("git", "commit") => ("commit gate".to_string(), Tool::Gate),
        ("cargo" | "git", _) => return None,
        ("ng", "test") => (of("tests", named), Tool::Vitest),
        ("ng", "build") => (of("build", named), Tool::Bundler),
        ("ng", "lint") => (of("lint", named), Tool::Eslint),
        ("pnpm" | "npm" | "yarn" | "bun", _) => {
            let script = match sub {
                "run" => *named.first()?,
                _ => sub,
            };
            (script.to_string(), package_script(script)?)
        }
        ("vitest" | "jest", _) => (head.to_string(), Tool::Vitest),
        ("playwright", _) => (head.to_string(), Tool::Playwright),
        ("eslint" | "stylelint", _) => (head.to_string(), Tool::Eslint),
        ("prettier", _) => (head.to_string(), Tool::Prettier),
        ("tsc", _) => (head.to_string(), Tool::Tsc),
        ("pytest" | "mypy" | "ruff" | "pyright" | "black" | "isort", _) => {
            (head.to_string(), Tool::Python)
        }
        ("gradlew" | "gradle", _) => {
            const CHECKS: &[&str] = &[
                "assemble", "bundle", "compile", "build", "test", "check", "lint",
            ];
            let tasks: Vec<&str> = words
                .iter()
                .map(|task| task.rsplit(':').next().unwrap_or(task))
                .filter(|task| {
                    let task = task.to_lowercase();
                    CHECKS.iter().any(|part| task.contains(part))
                })
                .collect();
            if tasks.is_empty() {
                return None;
            }
            (tasks.join(", "), Tool::Gradle)
        }
        ("lake", "build") => ("Lean build".to_string(), Tool::Lake),
        ("nix", "build") => (of("nix build", named), Tool::Nix),
        ("nix", "flake") if named == ["check"] => ("nix flake check".to_string(), Tool::Nix),
        ("nix", "run") => {
            // `git+file:../dev-lint?ref=HEAD`: a flake whose own program it is.
            let run = named.first()?.rsplit('#').next()?.split('?').next()?;
            let run = basename(run);
            if !says_check(run) {
                return None;
            }
            (run.to_string(), Tool::Other)
        }
        (_, _) if is_python(head) && has("-m") => match flag_values(argv, &["-m"])[..] {
            [module @ ("pytest" | "mypy" | "ruff" | "unittest"), ..] => {
                (module.to_string(), Tool::Python)
            }
            _ => return None,
        },
        (_, _) if is_python(head) => {
            let Some(Op::Run { script }) = op else {
                return None;
            };
            let script = stem(basename(script));
            if !says_check(script) {
                return None;
            }
            (script.to_string(), Tool::Python)
        }
        (_, _) if verb_kind(head) == Some("check") => (head.to_string(), Tool::Other),
        (_, _) if says_check(stem(head)) || has("--check") => (stem(head).to_string(), Tool::Other),
        _ => return None,
    })
}

fn stem(name: &str) -> &str {
    name.split_once('.').map_or(name, |(stem, _)| stem)
}

/// Whether a package manager runs a command as one of its scripts.
fn is_script(argv: &[String]) -> bool {
    argv.first()
        .is_some_and(|head| matches!(basename(head), "pnpm" | "npm" | "yarn" | "bun"))
}

/// Whose words a package's script answers in, by its name; `None` for one that
/// checks nothing.
fn package_script(name: &str) -> Option<Tool> {
    let says = |parts: &[&str]| parts.iter().any(|part| name.contains(part));
    Some(if says(&["lint"]) {
        Tool::Eslint
    } else if says(&["typecheck", "types"]) {
        Tool::Tsc
    } else if says(&["format:check"]) {
        Tool::Prettier
    } else if says(&["ui-check", "e2e"]) {
        Tool::Playwright
    } else if says(&["test"]) {
        Tool::Vitest
    } else if name.starts_with("build") {
        Tool::Bundler
    } else if says_check(name) {
        Tool::Other
    } else {
        return None;
    })
}

/// Whether a script's own name says that it checks: `sync-check`, `gate`,
/// `check_no_data_lost`, `typecheck`, `lint:styles`.
pub(crate) fn says_check(name: &str) -> bool {
    const WORDS: &[&str] = &[
        "check",
        "checks",
        "lint",
        "test",
        "tests",
        "gate",
        "verify",
        "typecheck",
        "e2e",
    ];
    name.split(|c: char| !c.is_ascii_alphanumeric())
        .any(|word| WORDS.contains(&word))
}

/// What a tool prints when it fails, one text per way it can, and what marks a
/// line of it as one.
fn failures(tool: Tool) -> Option<(&'static [&'static str], &'static Regex)> {
    const BROKEN: &str = "error[E0308]: mismatched types\n --> src/lib.rs:1:1\n  |\n1 | let a: u8 = \"\";\n  |             ^^ expected `u8`, found `&str`\n\nerror: could not compile `a` (lib) due to 1 previous error\n";
    const RED: &str = "running 1 test\ntest a ... FAILED\n\nfailures:\n\n---- a stdout ----\n\nthread 'a' (1) panicked at src/lib.rs:1:1:\nassertion failed: false\n\nfailures:\n    a\n\ntest result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s\n\nerror: test failed, to rerun pass `--lib`\n";
    const LINT: &str = "\n/r/src/a.ts\n  1:7  error  'a' is assigned a value but never used  no-unused-vars\n\n✖ 1 problem (1 error, 0 warnings)\n\n";
    const TYPE: &str =
        "src/a.ts(1,7): error TS2322: Type 'string' is not assignable to type 'number'.\n";
    const BUNDLE: &str = "Application bundle generation failed. [0.899 seconds] - 2026-12-03T14:48:09.910Z\n\nX [ERROR] TS2339: Property 'x' does not exist on type 'A'. [plugin angular-compiler]\n\n    src/a.ts:1:7:\n      1 | let a = b.x;\n\n";
    const PROOF: &str = "error: A.lean:1:1: Unknown identifier `x`\nerror: Lean exited with code 1\nSome required targets logged failures:\n- A\nerror: build failed\n";
    static CARGO: LazyLock<Regex> =
        LazyLock::new(|| pattern(r"^\s*(?:\d+[ :-])?error(\[|:)|\bFAILED\b|panicked at"));
    static WEB: LazyLock<Regex> = LazyLock::new(|| {
        pattern(r"✖ \d+ problem|^\s+\d+:\d+\s+error\b|\berror TS\d+|\[ERROR\]|generation failed")
    });
    static LAKE: LazyLock<Regex> =
        LazyLock::new(|| pattern(r"^\s*(?:\d+[ :-])?error:|Some required targets"));
    Some(match tool {
        Tool::Rustc => (&[BROKEN], &CARGO),
        Tool::CargoTest => (&[BROKEN, RED], &CARGO),
        Tool::Eslint => (&[LINT], &WEB),
        Tool::Tsc => (&[TYPE], &WEB),
        Tool::Bundler => (&[BUNDLE], &WEB),
        Tool::Lake => (&[PROOF], &LAKE),
        _ => return None,
    })
}

/// What a package manager prints last when a script it ran fails, whatever the
/// script printed.
const SCRIPT_FAILED: &str = "ELIFECYCLE";

/// What a tool prints when it passes, for those that always say so.
fn passes(tool: Tool) -> Option<&'static str> {
    Some(match tool {
        Tool::CargoTest => {
            "\nrunning 1 test\ntest a ... ok\n\ntest result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s\n\n"
        }
        Tool::Vitest => {
            "\n\x1b[2m Test Files \x1b[22m \x1b[1m\x1b[32m1 passed\x1b[39m\x1b[22m\x1b[90m (1)\x1b[39m\n\x1b[2m      Tests \x1b[22m \x1b[1m\x1b[32m1 passed\x1b[39m\x1b[22m\x1b[90m (1)\x1b[39m\n\x1b[2m   Start at \x1b[22m 16:26:04\n\x1b[2m   Duration \x1b[22m 4.83s\n\n"
        }
        Tool::Playwright => {
            "\nRunning 1 test using 1 worker\n\n  ok 1 [chromium] a.spec.ts:1:1 a (1ms)\n\n  1 passed (1.2s)\n"
        }
        _ => return None,
    })
}

/// What it means when a check's pipe shows nothing: the evaluator is asked what it
/// shows of each way the tool fails, and of a pass. A pipe that prints something
/// for a tool that printed nothing, as `wc -l` does, is never silent.
fn silence(tool: Tool, script: bool, readers: &[(&Step, bool)]) -> Silence {
    let words = |own: bool| {
        let kept = readers.iter().filter(move |(_, its)| *its || !own);
        kept.map(|(step, _)| step.argv.clone()).collect::<Vec<_>>()
    };
    let all = words(false);
    if filtered("", &all).is_none_or(|shown| !shown.is_empty()) {
        return Silence::default();
    }
    let known = failures(tool);
    let ends = match script {
        true => " ELIFECYCLE  Command failed with exit code 1.\n",
        false => "",
    };
    let ways: Vec<String> = match known {
        Some((texts, _)) => texts.iter().map(|text| format!("{text}{ends}")).collect(),
        None if script => vec![ends.to_string()],
        None => Vec::new(),
    };
    let marked = |line: &str| {
        script && line.contains(SCRIPT_FAILED)
            || known.is_some_and(|(_, marks)| marks.is_match(line))
    };
    let shows = |text: &str, sign: &dyn Fn(&str) -> bool| {
        filtered(text, &all).is_some_and(|shown| shown.lines().any(sign))
    };
    let around = readers.iter().filter(|(_, own)| !own).map(|(step, _)| step);
    Silence {
        failure_shows: !ways.is_empty() && ways.iter().all(|way| shows(way, &marked)),
        pass_shows: passes(tool)
            .is_some_and(|pass| shows(pass, &|line| said(line).is_some_and(|(by, _)| by == tool))),
        pipe: words(true),
        under: around
            .filter_map(|step| at_most(step))
            .min()
            .unwrap_or(usize::MAX),
    }
}

/// How many lines a `head` or `tail` lets through.
fn at_most(step: &Step) -> Option<usize> {
    let (head, words) = step.argv.split_first()?;
    if !matches!(basename(head), "head" | "tail") {
        return None;
    }
    let digits = |word: &String| word.trim_start_matches(['-', 'n']).parse().ok();
    Some(words.iter().find_map(digits).unwrap_or(10))
}

/// What a pipe prints of a text, as the evaluator follows it.
fn filtered(text: &str, readers: &[Vec<String>]) -> Option<String> {
    const FROM: &str = "/printed";
    const TO: &str = "/shown";
    let quoted = |word: &String| format!("'{}'", word.replace('\'', r"'\''"));
    let pipe: String = readers
        .iter()
        .map(|argv| {
            let words: Vec<String> = selecting(argv).iter().map(quoted).collect();
            format!(" | LC_ALL=C {}", words.join(" "))
        })
        .collect();
    let script = crate::syntax::parse(&format!("cat {FROM}{pipe} > {TO}")).ok()?;
    let printed = Files::from([(FROM.to_string(), Some(text.to_string()))]);
    predict(&script, "/", "/", &printed)
        .written
        .into_iter()
        .find(|file| file.path == TO)?
        .text
}

/// A `grep`'s words without the flags that add the lines around a match: what it
/// selects, which the evaluator follows.
fn selecting(argv: &[String]) -> Vec<String> {
    if argv.first().is_none_or(|head| basename(head) != "grep") {
        return argv.to_vec();
    }
    let number = |word: &str| !word.is_empty() && word.bytes().all(|b| b.is_ascii_digit());
    let (mut flags, mut operands) = (Vec::new(), Vec::new());
    let mut words = argv[1..].iter().peekable();
    while let Some(word) = words.next() {
        let around = ["-A", "-B", "-C"]
            .iter()
            .find_map(|flag| word.strip_prefix(flag));
        match around {
            Some("") if words.peek().is_some_and(|next| number(next)) => drop(words.next()),
            Some(lines) if number(lines) => {}
            _ if word == "--" => {
                operands.push(word.clone());
                operands.extend(words.by_ref().cloned());
            }
            _ if word.starts_with('-') && word.len() > 1 => flags.push(word.clone()),
            _ => operands.push(word.clone()),
        }
    }
    [vec!["grep".to_string()], flags, operands].concat()
}

/// One line a tool prints as its answer.
enum Said {
    Tests { passed: usize, failed: usize },
    Passed(String),
    Failed(String),
}

/// What each of a call's checks answered, in order: `printed` is what the call
/// showed of them, `ok` its exit status where it is known. `None` where neither
/// says.
pub fn answers(checks: &[Check], printed: &str, ok: Option<bool>) -> Vec<Option<Answer>> {
    let said: Vec<(Tool, Said)> = printed.lines().filter_map(said).collect();
    // The harness shows only the head of a long output, and nothing of a call that
    // went on in the background; and a program that is not there, or a `cd` that
    // failed, is not a check that ran.
    let stopped = printed.starts_with("<persisted-output>")
        || printed.contains("command not found")
        || !refused_dirs(printed).is_empty()
        || checks.iter().any(|check| {
            let line = check.status.as_ref().and_then(|line| line.split_once("$?"));
            line.is_some_and(|(before, after)| {
                !printed
                    .lines()
                    .any(|l| l.starts_with(before) && l.ends_with(after))
            })
        });
    // What the checks may have printed: not what nix says of a tree with changes.
    // What a `grep -i` finds in text that is not ASCII is not followed.
    let plain: String = printed
        .split_inclusive('\n')
        .filter(|line| !line.starts_with("warning: Git tree "))
        .collect::<String>()
        .replace(|c: char| !c.is_ascii(), "?");
    let mut out: Vec<Option<Answer>> = checks
        .iter()
        .enumerate()
        .map(|(at, check)| {
            let settled = match (check.settles, ok) {
                (Settles::Both, Some(ok)) => Some(ok),
                (Settles::Zero, Some(true)) => Some(true),
                _ => status(checks, at, printed),
            };
            let silent = || {
                let silence = &check.silence;
                let ran = check.ran == Ran::Surely || check.ran == Ran::IfZero && ok == Some(true);
                let shown = filtered(&plain, &silence.pipe)?;
                let nothing = shown.is_empty() && printed.lines().count() < silence.under;
                match (silence.failure_shows, silence.pass_shows) {
                    _ if !ran || !nothing || stopped => None,
                    (true, false) => Some(bare(true)),
                    (false, true) => Some(Answer {
                        ok: false,
                        says: "no result".to_string(),
                    }),
                    _ => None,
                }
            };
            match (read(checks, at, &said), settled) {
                // The words are another run's, or the tool died after them.
                (Some(answer), Some(ok)) if answer.ok != ok => Some(bare(ok)),
                (None, Some(ok)) => Some(bare(ok)),
                (read, _) => read.or_else(silent),
            }
        })
        .collect();
    // One that ran only because the one before it passed.
    for at in (1..out.len()).rev() {
        if checks[at - 1].gates && out[at].is_some() && out[at - 1].is_none() {
            out[at - 1] = Some(bare(true));
        }
    }
    out
}

fn bare(ok: bool) -> Answer {
    Answer {
        ok,
        says: String::new(),
    }
}

/// The status the script printed for the check at `at`: `rc=0`. Of several that
/// print the same line, as many lines as checks, in order.
fn status(checks: &[Check], at: usize, printed: &str) -> Option<bool> {
    let line = checks[at].status.as_ref()?;
    let (before, after) = line.split_once("$?")?;
    let statuses: Vec<u8> = printed
        .lines()
        .filter_map(|line| line.strip_prefix(before)?.strip_suffix(after)?.parse().ok())
        .collect();
    let same: Vec<usize> = (0..checks.len())
        .filter(|other| checks[*other].status.as_ref() == Some(line))
        .collect();
    let nth = same.iter().position(|other| *other == at)?;
    (statuses.len() == same.len()).then(|| statuses[nth] == 0)
}

/// What the lines say of the check at `at`.
fn read(checks: &[Check], at: usize, said: &[(Tool, Said)]) -> Option<Answer> {
    let tool = checks[at].tool;
    let from = |tool: Tool| -> Vec<&Said> {
        said.iter()
            .filter(|(by, _)| *by == tool)
            .map(|(_, said)| said)
            .collect()
    };
    if tool == Tool::Other {
        // Any line no other check of the call would print.
        let free: Vec<&Said> = said
            .iter()
            .filter(|(by, _)| !checks.iter().any(|check| check.tool == *by && *by != tool))
            .map(|(_, said)| said)
            .collect();
        let alone = checks.iter().filter(|check| check.tool == tool).count() == 1;
        return alone.then(|| together(&free)).flatten();
    }
    let own = from(tool);
    let same: Vec<usize> = (0..checks.len())
        .filter(|other| checks[*other].tool == tool)
        .collect();
    let compiles = checks
        .iter()
        .filter(|check| matches!(check.tool, Tool::CargoTest | Tool::Rustc))
        .count();
    match tool {
        // Tests compile first, and say nothing when that fails.
        Tool::CargoTest if own.is_empty() && compiles == 1 => {
            together(&from(Tool::Rustc)).filter(|answer| !answer.ok)
        }
        // Whose build a line is of is not said.
        Tool::Rustc if compiles > same.len() => None,
        // The one script of the call that could have ended so.
        _ if own.is_empty()
            && checks[at].script
            && checks.iter().filter(|check| check.script).count() == 1 =>
        {
            together(&from(Tool::Other)).filter(|answer| !answer.ok)
        }
        _ if same.len() == 1 => together(&own),
        // As many answers as checks: they come in the order the checks ran.
        _ if own.len() == same.len() => {
            together(&[own[same.iter().position(|other| *other == at)?]])
        }
        _ => None,
    }
}

/// Several lines of one run, as its answer: every test binary's counts summed,
/// else the last word, a failure before a pass.
fn together(lines: &[&Said]) -> Option<Answer> {
    let (mut passed, mut failed, mut tests) = (0, 0, false);
    let mut word: Option<(bool, &str)> = None;
    for line in lines {
        match line {
            Said::Tests {
                passed: p,
                failed: f,
            } => {
                tests = true;
                passed += p;
                failed += f;
            }
            Said::Failed(says) => word = Some((false, says)),
            Said::Passed(says) if word.is_none_or(|(ok, _)| ok) => word = Some((true, says)),
            Said::Passed(_) => {}
        }
    }
    let ok = failed == 0 && word.is_none_or(|(ok, _)| ok);
    let says = match (tests && passed + failed > 0, failed) {
        // Every test passed, and the run did not: a file that would not load.
        (true, 0) if !ok => format!("{}, {passed} passed", word?.1),
        (true, 0) => format!("{passed} passed"),
        (true, _) if passed == 0 => format!("{failed} failed"),
        (true, _) => format!("{failed} failed, {passed} passed"),
        // An empty test binary says nothing.
        (false, _) => word?.1.to_string(),
    };
    Some(Answer { ok, says })
}

/// The answer a line is, and whose.
fn said(line: &str) -> Option<(Tool, Said)> {
    static ANSI: LazyLock<Regex> = LazyLock::new(|| pattern(r"\x1b\[[0-9;]*m"));
    let line = ANSI.replace_all(line, "");
    LINES.iter().find_map(|(tool, pattern, what)| {
        let found = pattern.captures(&line)?;
        let count = |name: &str| -> Option<usize> { found.name(name)?.as_str().parse().ok() };
        let said = match *what {
            Line::Tests => match (count("passed"), count("failed")) {
                (None, None) => return None,
                (passed, failed) => Said::Tests {
                    passed: passed.unwrap_or(0),
                    failed: failed.unwrap_or(0),
                },
            },
            Line::Good(says) => Said::Passed(says.to_string()),
            Line::Bad(says) => Said::Failed(says.to_string()),
            Line::Failing(what) => match count("failed").unwrap_or(0) {
                0 => Said::Passed(format!("no {what}s")),
                1 => Said::Failed(format!("1 {what}")),
                n => Said::Failed(format!("{n} {what}s")),
            },
            Line::Checks => match (count("failed"), count("all")?) {
                (None, all) => Said::Passed(format!("all {all} checks")),
                (Some(failed), all) => Said::Failed(format!("{failed} of {all} checks failed")),
            },
        };
        Some((*tool, said))
    })
}

/// How a line makes an answer, from its groups `passed`, `failed` and `all`.
#[derive(Clone, Copy)]
enum Line {
    Tests,
    Good(&'static str),
    Bad(&'static str),
    /// How many of what: none is a pass.
    Failing(&'static str),
    /// The gate's: how many of its rows.
    Checks,
}

fn pattern(source: &str) -> Regex {
    Regex::new(source).expect("a constant pattern")
}

/// The lines each tool answers in, as the corpus has them.
static LINES: LazyLock<Vec<(Tool, Regex, Line)>> = LazyLock::new(|| {
    use Line::{Bad, Checks, Failing, Good, Tests};
    [
        (Tool::CargoTest, r"test result: \w+\. (?<passed>\d+) passed; (?<failed>\d+) failed", Tests),
        (Tool::CargoTest, r"^\s*Summary \[.*\d+ tests? run: (?<passed>\d+) passed(?:[^,]*, (?<failed>\d+) failed)?", Tests),
        (Tool::CargoTest, r"^error: (?:test failed|doctest failed|\d+ targets? failed)", Bad("failed")),
        (Tool::Rustc, r"^error: could not compile|^error\[E\d+\]", Bad("did not build")),
        (Tool::Rustc, r"^\s*Finished `", Good("no errors")),
        (Tool::Rustfmt, r"^Diff in ", Bad("not formatted")),
        (
            Tool::Vitest,
            r"^\s*Test Files\s+\d+ failed",
            Bad("a file failed"),
        ),
        (Tool::Vitest, r"^\s*Tests\s+(?:(?<failed>\d+) failed)?(?: \| )?(?:(?<passed>\d+) passed)?", Tests),
        (Tool::Playwright, r"^\s+(?<passed>\d+) passed \(", Tests),
        (Tool::Playwright, r"^\s+(?<failed>\d+) failed$", Tests),
        (Tool::Eslint, r"✖ \d+ problems? \((?<failed>\d+) errors?", Failing("error")),
        (Tool::Prettier, r"All matched files use Prettier code style", Good("formatted")),
        (Tool::Prettier, r"Code style issues found in ", Bad("not formatted")),
        (Tool::Tsc, r"\berror TS\d+:", Bad("type errors")),
        (Tool::Bundler, r"^Application bundle generation complete", Good("built")),
        (Tool::Bundler, r"^Application bundle generation failed", Bad("did not build")),
        (Tool::Python, r"^=*\s*(?:(?<failed>\d+) failed)?(?:, )?(?:(?<passed>\d+) passed)?\b.* in [\d.]+s", Tests),
        (Tool::Python, r"^E   +\S", Bad("failed")),
        (Tool::Python, r"^Success: no issues found|^All checks passed!", Good("no errors")),
        (Tool::Python, r"^Found (?<failed>\d+) errors?\b", Failing("error")),
        (Tool::Gradle, r"^BUILD SUCCESSFUL", Good("built")),
        (Tool::Gradle, r"^BUILD FAILED", Bad("failed")),
        (Tool::Lake, r"^Build completed successfully", Good("built")),
        (Tool::Lake, r"^error: build failed|Some required targets logged failures", Bad("did not build")),
        (Tool::Nix, r"^error: (?:builder for|build of|Cannot build)", Bad("did not build")),
        (Tool::Gate, r"^✓ \S+ gate passed \((?<all>\d+) checks", Checks),
        (Tool::Gate, r"^✗ \S+ gate failed \((?<failed>\d+)/(?<all>\d+) checks", Checks),
        (Tool::Other, r"^\s*(?<failed>\d+) (?:new )?violation\(s\)", Failing("violation")),
        (Tool::Other, r"^(?:no|(?<failed>\d+)) errors?$", Failing("error")),
        (Tool::Other, r"\b(?<failed>\d+) damaged$", Failing("damaged row")),
        (Tool::Other, r"\bELIFECYCLE\b", Bad("failed")),
    ]
    .into_iter()
    .map(|(tool, source, line)| (tool, pattern(source), line))
    .collect()
});
