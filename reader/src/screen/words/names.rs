//! How what a command names is said: files, patterns, the lines `sed` picks, and a
//! command itself, shorter.

use super::programs::Search;
use super::{Stage, bare};
use crate::shell_ops::{basename, machine};

/// Around what is code in a phrase under way.
pub(super) const OPEN: char = '\u{1}';
pub(super) const CLOSE: char = '\u{2}';

pub(super) fn code(text: &str) -> String {
    format!("{OPEN}{text}{CLOSE}")
}

pub(super) fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub(super) fn clipped(text: &str, most: usize) -> String {
    match text.char_indices().nth(most) {
        Some((at, _)) => format!("{}…", text[..at].trim_end()),
        None => text.to_string(),
    }
}

/// `a`, `a or b`, `a, b or c`, and of more the first two.
pub(super) fn either(some: &[String], word: &str) -> String {
    match some {
        [] => String::new(),
        [one] => one.clone(),
        [a, b] => format!("{a} {word} {b}"),
        [a, b, c] => format!("{a}, {b} {word} {c}"),
        [a, b, rest @ ..] => format!("{a}, {b} {word} {} more", rest.len()),
    }
}

/// Files by name, each once. One that is there for `grep` to name the other is not said.
pub(super) fn files(paths: &[&str]) -> String {
    let mut each: Vec<&str> = Vec::new();
    for path in paths {
        if !each.contains(path) && (*path != "/dev/null" || paths.len() == 1) {
            each.push(path);
        }
    }
    either(&names(&each), "and")
}

/// Each path by its name, and by as many folders as it takes to tell it from the others.
pub(super) fn names(paths: &[&str]) -> Vec<String> {
    let deepest = paths
        .iter()
        .map(|path| path.split('/').count())
        .max()
        .unwrap_or(1);
    let alone = |path: &str, parts| {
        let own = name(path, parts);
        let others = paths.iter().filter(|other| **other != path);
        others.into_iter().all(|other| name(other, parts) != own)
    };
    let named = paths.iter().map(|path| {
        let parts = (1..=deepest).find(|parts| alone(path, *parts));
        name(path, parts.unwrap_or(deepest))
    });
    named.collect()
}

/// The last `parts` of a path: with the folder where the last one is a pattern, and the
/// machine where it is on another.
fn name(path: &str, parts: usize) -> String {
    match path.trim_end_matches('/') {
        "" => return code("/"),
        "." => return "this folder".to_string(),
        "~" => return "the home folder".to_string(),
        ".." => return "the folder above".to_string(),
        _ => {}
    }
    if let Some((host, path)) = path.split_once(':')
        && !host.contains(['/', '$', '*'])
        && host.len() > 1
    {
        return format!("{} on {}", name(path, parts), machine(host));
    }
    let all: Vec<&str> = path.split('/').filter(|it| !it.is_empty()).collect();
    let last = all.last().copied().unwrap_or_default();
    let open = last.chars().all(|c| !c.is_alphanumeric()) || last.starts_with('*');
    let parts = if open { parts.max(2) } else { parts };
    code(&all[all.len().saturating_sub(parts)..].join("/"))
}

/// A word that is a path by its name, a pattern with its folder, any other as it is.
pub(super) fn by_name(text: &str) -> String {
    let bare = text.trim_matches('"');
    let path = bare.contains('/')
        && !bare.contains("://")
        && !bare.starts_with("/dev/")
        && !bare.contains(|c: char| c.is_whitespace() || "\"'|()[]{}\\,;:=".contains(c));
    let mut parts = bare.trim_end_matches('/').rsplit('/');
    match parts.next().filter(|name| path && !name.is_empty()) {
        Some(name) if name.starts_with('*') => match parts.next() {
            Some(dir) => format!("{dir}/{name}"),
            None => name.to_string(),
        },
        Some(name) => name.to_string(),
        None => one_line(text),
    }
}

/// The words of a command that say what is run and with what, whatever runs it: of `python3
/// a.py x` and of `cargo run --bin a -- x` the `a` and the `x`.
pub(super) fn ran(argv: &[String]) -> Vec<usize> {
    const RUNS: &[&str] = &["bash", "sh", "zsh", "python3", "python", "node"];
    let whole = (0..argv.len()).collect();
    let Some((program, args)) = argv.split_first() else {
        return whole;
    };
    if basename(program) == "cargo" && args.first().is_some_and(|arg| arg == "run") {
        let end = argv.iter().position(|word| word == "--");
        let end = end.unwrap_or(argv.len());
        let of = |flags: &[&str]| {
            argv[..end]
                .iter()
                .position(|it| flags.contains(&it.as_str()))
        };
        let named = of(&["--bin", "--example"]).or_else(|| of(&["-p", "--package"]));
        return match named.map(|at| at + 1).filter(|at| *at < end) {
            Some(name) => std::iter::once(name).chain(end + 1..argv.len()).collect(),
            None => whole,
        };
    }
    let flags = args.iter().take_while(|arg| arg.starts_with('-'));
    let own = flags.clone().count() + 1;
    let node = basename(program) == "node";
    let given =
        |arg: &String| arg.ends_with('c') || arg == "-" || node && arg.ends_with(['e', 'p']);
    let given = flags.clone().any(given);
    match RUNS.contains(&basename(program)) && !given && own < argv.len() {
        true => (own..argv.len()).collect(),
        false => whole,
    }
}

/// The command itself, without what only trims what is shown, and its files by name.
pub(crate) fn shorter(stages: &[Stage]) -> String {
    piped(stages, &["head", "tail", "cut", "cat"])
}

/// The same with all that trims it: what the lines of a loop are from.
pub(crate) fn whole(stages: &[Stage]) -> String {
    piped(stages, &["cat"])
}

fn piped(stages: &[Stage], without: &[&str]) -> String {
    let mut out: Vec<String> = Vec::new();
    for (at, stage) in stages.iter().enumerate() {
        let argv = bare(&stage.argv);
        let words = &stage.words[stage.words.len() - argv.len()..];
        let Some(program) = argv.first().map(|program| basename(program)) else {
            continue;
        };
        if at > 0 && without.contains(&program) {
            continue;
        }
        let ran = ran(argv);
        let words: Vec<String> = ran.iter().map(|at| by_name(&words[*at])).collect();
        out.push(words.join(" "));
    }
    out.join(" | ")
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum How {
    Literal,
    Basic,
    Extended,
}

/// A pattern to read: each of its alternatives, without what only escapes, and as it is
/// where it has groups or sets of letters.
pub(super) fn pattern_of(pattern: &str, how: How) -> String {
    if how == How::Literal {
        return code(pattern);
    }
    let plain = |(text, nested): (&str, bool)| {
        if nested {
            return code(text);
        }
        let text = text.replace(r"\b", "");
        let mut out = String::new();
        let mut chars = text.chars().peekable();
        while let Some(c) = chars.next() {
            match chars.next_if(|next| c == '\\' && !next.is_alphanumeric()) {
                Some(next) => out.push(next),
                None => out.push(c),
            }
        }
        code(&out)
    };
    let some = alternatives(pattern, how).into_iter();
    let some = some.filter(|(text, _)| !text.is_empty()).map(plain);
    either(&some.collect::<Vec<_>>(), "or")
}

/// The alternatives of a pattern, at the bars that are in no group, and whether each has
/// a group or a set.
fn alternatives(pattern: &str, how: How) -> Vec<(&str, bool)> {
    let mut out = Vec::new();
    let (mut from, mut depth, mut nested) = (0, 0, false);
    let mut chars = pattern.char_indices().peekable();
    while let Some((at, mut c)) = chars.next() {
        let escaped = c == '\\';
        if escaped {
            c = chars.next().map_or(c, |(_, next)| next);
        }
        // A bar or a bracket means itself with a backslash in one kind, without in the other.
        match (c, escaped == (how == How::Basic)) {
            ('[', _) if !escaped => {
                nested = true;
                chars.next_if(|(_, next)| *next == '^');
                chars.next();
                while chars.next().is_some_and(|(_, next)| next != ']') {}
            }
            ('(', true) => (depth, nested) = (depth + 1, true),
            (')', true) => depth -= 1,
            ('|', true) if depth == 0 => {
                out.push((&pattern[from..at], nested));
                (from, nested) = (at + if escaped { 2 } else { 1 }, false);
            }
            _ => {}
        }
    }
    out.push((&pattern[from..], nested));
    out
}

pub(super) enum Lines {
    First(usize),
    Part(String),
}

/// Which lines `sed -n` prints: `640,800p`, `/from/,/to/p`.
pub(super) fn lines(script: &str) -> Option<Lines> {
    let script = script.trim().trim_end_matches(';');
    if let Some((found, rest)) = script.strip_prefix("$(").and_then(|it| it.rsplit_once(')')) {
        return found_by(found, rest).map(Lines::Part);
    }
    if script.starts_with('/') {
        let (from, rest) = delimited(script)?;
        let from = pattern_of(from, How::Basic);
        return Some(Lines::Part(match rest {
            "p" => format!("lines with {from}"),
            ",$p" => format!("from {from} on"),
            rest => match delimited(rest.strip_prefix(',')?)? {
                (to, "p") => format!("from {from} to {}", pattern_of(to, How::Basic)),
                _ => return None,
            },
        }));
    }
    let mut spans = Vec::new();
    for part in script.split(';').map(str::trim) {
        let span = part.strip_suffix('p')?;
        let (a, b) = span.split_once(',').unwrap_or((span, span));
        let first: usize = a.parse().ok()?;
        match b.parse::<usize>() {
            Ok(last) => spans.push((first, Some(last))),
            Err(_) if b == "$" => spans.push((first, None)),
            Err(_) => return None,
        }
    }
    Some(match spans.as_slice() {
        [(1, Some(last))] => Lines::First(*last),
        [(one, Some(last))] if one == last => Lines::Part(format!("line {one}")),
        [(from, None)] => Lines::Part(format!("from line {from}")),
        spans => {
            let span = |(a, b): &(usize, Option<usize>)| match b {
                Some(b) if a == b => a.to_string(),
                Some(b) => format!("{a}–{b}"),
                None => format!("{a} on"),
            };
            let some: Vec<String> = spans.iter().take(3).map(span).collect();
            let more = if spans.len() > 3 { ", …" } else { "" };
            Lines::Part(format!("lines {}{more}", some.join(", ")))
        }
    })
}

/// The lines from the one a `grep -n` finds: of `$(grep -n x f | cut -d: -f1),+9p` the
/// `grep`, and what follows it.
fn found_by(command: &str, rest: &str) -> Option<String> {
    let script = crate::project::read(command).ok()?;
    let argv = &script.commands.first()?.argv;
    let sought = Search::read(basename(argv.first()?), argv.get(1..)?)?.sought;
    let more = rest.strip_prefix(',').and_then(|it| it.strip_suffix('p'));
    Some(match (rest, more?.strip_prefix('+')) {
        (_, Some(more)) if more.parse::<u32>().is_ok() => format!("from {sought}, {more} lines on"),
        (",$p", _) => format!("from {sought} on"),
        _ => return None,
    })
}

/// The text between the first two slashes that are not escaped, and what follows.
fn delimited(script: &str) -> Option<(&str, &str)> {
    let inner = script.strip_prefix('/')?;
    let mut escaped = false;
    let end = inner.find(|c| {
        let ends = c == '/' && !escaped;
        escaped = c == '\\' && !escaped;
        ends
    })?;
    Some((&inner[..end], &inner[end + 1..]))
}

/// Whether a `sed` script only rewrites each line.
pub(super) fn rewrites(script: &str) -> bool {
    let mut chars = script.chars();
    chars.next() == Some('s') && chars.next().is_some_and(|c| !c.is_alphanumeric())
}

/// Whether an `awk` script only prints parts of each line.
pub(super) fn prints(script: &str) -> bool {
    let inner = script.trim().strip_prefix('{');
    let inner = inner.and_then(|inner| inner.strip_suffix('}'));
    inner.is_some_and(|inner| {
        let inner = inner.trim();
        inner.starts_with("print") && !inner.contains(['{', '}'])
    })
}
