//! What a check finds, in words: that `[ -f x ]` or `grep -q y x` passes, or that it fails.

use super::super::says::Given;
use super::Stage;
use super::names::{clipped, code, files, one_line, shorter};
use super::programs::Search;
use crate::shell_ops::{basename, innermost};

/// What a pipeline finds when it `passes`, or when it does not.
pub(crate) fn holds(stages: &[Stage], passes: bool) -> String {
    let is = |yes: &str, no: &str| (if passes { yes } else { no }).to_string();
    let found = || {
        let (last, before) = stages.split_last()?;
        let (program, args) = innermost(&last.argv).split_first()?;
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        let args = match (basename(program), args.as_slice()) {
            ("[", [args @ .., "]"]) | ("test", args) => args,
            ("kill", ["-0", id]) => {
                return Some(format!("process {} {}", code(id), is("runs", "has ended")));
            }
            ("pgrep", args) => {
                let of = args.iter().find(|arg| !arg.starts_with('-'))?;
                let some = is("a", "no");
                return Some(format!("{some} process of {} runs", files(&[of])));
            }
            ("grep", _) => {
                let args = &innermost(&last.argv)[1..];
                let found = Search::read("grep", args).filter(|it| !it.other)?;
                let of = match (found.files.as_slice(), before) {
                    ([], []) => return None,
                    ([], before) => code(&shorter(before)),
                    (some, _) => files(some),
                };
                return Some(format!("{of} {} {}", is("has", "has no"), found.sought));
            }
            _ => return None,
        };
        let value = |it: &str| match it.parse::<i64>() {
            Ok(number) => number.to_string(),
            Err(_) => code(&clipped(&one_line(it), 60)),
        };
        Some(match args {
            ["!", rest @ ..] => {
                let mut plain = last.clone();
                plain.argv = [&["test"], rest]
                    .concat()
                    .iter()
                    .map(|it| it.to_string())
                    .collect();
                return Some(holds(&[plain], !passes));
            }
            ["-s", file] => format!("{} {}", files(&[file]), is("is not empty", "is empty")),
            ["-f" | "-e" | "-d" | "-L" | "-x", file] => {
                format!("{} {}", files(&[file]), is("is there", "is not there"))
            }
            ["-z", it] => format!("{} {}", value(it), is("is empty", "is not empty")),
            ["-n", it] | [it] => format!("{} {}", value(it), is("is not empty", "is empty")),
            [a, op, b] => {
                let how = match *op {
                    "=" | "==" | "-eq" => is("is", "is not"),
                    "!=" | "-ne" => is("is not", "is"),
                    "-gt" => is("is over", "is at most"),
                    "-ge" => is("is at least", "is under"),
                    "-lt" => is("is under", "is at least"),
                    "-le" => is("is at most", "is over"),
                    _ => return None,
                };
                format!("{} {how} {}", value(a), value(b))
            }
            _ => return None,
        })
    };
    let itself = || {
        let test = stages.last().and_then(|last| last.argv.first());
        let test = test.is_some_and(|it| matches!(it.as_str(), "[" | "test"));
        let how = match test {
            true => is("is true", "is not true"),
            false => is("works", "fails"),
        };
        format!("{} {how}", code(&shorter(stages)))
    };
    found().unwrap_or_else(itself)
}

/// Whether a command is there for what comes after it, and only checks something.
pub(crate) fn checks(stages: &[Stage]) -> bool {
    let last = stages
        .last()
        .and_then(|stage| innermost(&stage.argv).split_first());
    last.is_some_and(|(program, args)| match basename(program) {
        "[" | "test" | "pgrep" => true,
        "kill" => args.first().is_some_and(|arg| arg == "-0"),
        "grep" => Given::read(args, "e:f:m:A:B:C:").has("q"),
        _ => false,
    })
}

/// Whether a test only compares a count with a number: `[ $n -ge 9 ]`.
pub(crate) fn counts(stages: &[Stage]) -> bool {
    let [Stage { argv, .. }] = stages else {
        return false;
    };
    let words: Vec<&str> = argv.iter().map(String::as_str).collect();
    let ["[", count, "-ge" | "-gt" | "-lt" | "-le" | "-eq", most, "]"] = words.as_slice() else {
        return false;
    };
    most.parse::<u32>().is_ok() && !count.replace("$((", "").contains("$(")
}
