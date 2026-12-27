//! What a command did, in a few words.
//!
//! A pipeline asks for something (`grep x f`), narrows it (`| grep -v y`) and trims
//! what is shown of it (`| cut -c1-80 | head`). The first two are said. The last shows
//! in what came out, so it is not. A phrase stands only where every word of the command
//! is accounted for: one flag nobody here knows, and it is the command itself, shorter.

use serde::Serialize;

mod asked;
mod git;
mod names;
mod programs;

use asked::{Asked, Count, Kind};
use names::{CLOSE, OPEN, by_name, clipped, code, either, files, one_line, shorter};
use programs::{Search, asks};

use super::says::Given;
use crate::shell_ops::{Op, basename, classify, innermost};
use crate::waiting::Wait;

/// One part of a phrase.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
pub struct Piece {
    pub text: String,
    /// A name, a pattern, a command: as it is in the script.
    pub code: bool,
}

/// What a command is to the script it is in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
pub enum Role {
    /// The author's own words on what comes next: `echo "== tests"`.
    Heading,
    /// Its own text with a value in it: `echo "rc=$?"`.
    Says,
    /// It asks for something: what it prints is the point of it.
    Asks,
    /// It does something: what it prints is a report.
    Does,
    /// Where the commands after it run.
    Place,
    /// It serves the others: a name, a test, `export`.
    Aside,
}

/// Which end of the lines a `head` or a `tail` lets through, and how many.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
pub enum Cut {
    First(usize),
    Last(usize),
}

/// A command in words.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
pub struct Phrase {
    /// None for one that says it itself, or is no step.
    pub words: Vec<Piece>,
    pub role: Role,
    /// How much it shows of what it found, at most.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub cut: Option<Cut>,
    /// It shows a text that was there: a file's.
    pub reads: bool,
}

/// One command of a pipeline: its words, a value nobody knows as it is written, and
/// where its lines come from and go.
#[derive(Debug, Clone, Default)]
pub(crate) struct Stage {
    pub argv: Vec<String>,
    /// The same with their quotes.
    pub words: Vec<String>,
    /// The files `<` gives it.
    pub from: Vec<String>,
    /// The file its output goes to, and whether that is added to.
    pub to: Option<(String, bool)>,
    /// The text in the script that is its input.
    pub text: Option<String>,
    /// The script it runs, where the call wrote that itself.
    pub script: Option<String>,
    /// Every word of it has a value.
    pub known: bool,
}

fn pieces(phrase: &str) -> Vec<Piece> {
    let mut out = Vec::new();
    for part in phrase.split(OPEN) {
        let (code, text) = part.split_once(CLOSE).unwrap_or(("", part));
        out.push(Piece {
            text: code.to_string(),
            code: true,
        });
        out.push(Piece {
            text: text.to_string(),
            code: false,
        });
    }
    out.retain(|piece| !piece.text.is_empty());
    out
}

impl Phrase {
    pub(crate) fn new(role: Role, phrase: &str) -> Self {
        Self {
            words: pieces(phrase),
            role,
            cut: None,
            reads: false,
        }
    }

    /// A command nothing better is known of than itself.
    pub(crate) fn verbatim(command: &str) -> Self {
        let line = clipped(&one_line(command), 80);
        Self::new(Role::Asks, &format!("Run {}", code(&line)))
    }

    /// A loop that waits for a check, which finds what is `held`, to pass or to fail;
    /// `counted` where it also ends by a count.
    pub(crate) fn waiting(held: &str, wait: &Wait, counted: bool) -> Self {
        let how = if wait.until { "until" } else { "while" };
        let most = match wait.bound {
            Some(most) => format!(", at most {most} times"),
            None if counted => ", or give up".to_string(),
            None => String::new(),
        };
        Self::new(Role::Does, &format!("Wait {how} {held}{most}"))
    }

    /// The text its words are from.
    fn marked(&self) -> String {
        let text = |it: &Piece| match it.code {
            true => code(&it.text),
            false => it.text.clone(),
        };
        self.words.iter().map(text).collect()
    }

    /// The same on another machine.
    pub(crate) fn on(mut self, host: &str) -> Self {
        if matches!(self.role, Role::Asks | Role::Does) {
            self.words.extend(pieces(&format!(" on {host}")));
        }
        self
    }

    /// The same with its output in a file.
    fn into(mut self, to: Option<&(String, bool)>) -> Self {
        if let Some((file, _)) = to {
            self.words
                .extend(pieces(&format!(", into {}", files(&[file]))));
        }
        self
    }

    /// `cd`: the commands after it run in `dir`.
    pub(crate) fn place(dir: &str) -> Self {
        Self::new(Role::Place, &format!("in {dir}"))
    }
}

/// A pipeline in words. `always` where it runs whatever happened before.
pub(crate) fn told(stages: &[Stage], always: bool) -> Phrase {
    let aside = Phrase::new(Role::Aside, "");
    let Some((first, rest)) = stages.split_first() else {
        return aside;
    };
    // Without `-v` it only runs what follows it, and is taken off below.
    if let [command, flag, name] = first.argv.as_slice()
        && command == "command"
        && flag == "-v"
    {
        return Phrase::new(Role::Asks, &format!("Show where {} is", code(name)));
    }
    let argv = match bare(&first.argv) {
        [sudo, ..] if basename(sudo) == "sudo" => &first.argv,
        _ => innermost(&first.argv),
    };
    let Some((program, args)) = argv.split_first() else {
        return aside;
    };
    let program = basename(program);
    let to = stages.last().and_then(|last| last.to.as_ref());
    match (program, to) {
        _ if !rest.is_empty() => {}
        ("cd", _) => return Phrase::place(args.first().map_or("~", String::as_str)),
        ("echo" | "printf", None) => return spoken(args, first.known, always),
        _ if serves(argv) => return aside,
        (_, Some((file, added))) if writes(first) => {
            let verb = if *added { "Add to" } else { "Write" };
            return Phrase::new(Role::Does, &format!("{verb} {}", files(&[file])));
        }
        _ => {}
    }
    let help = |arg: &String| arg == "--help" || arg == "--version";
    let asked = asks(program, args, first).filter(|_| !args.iter().any(help));
    let asked = asked.and_then(|asked| asked.through_all(rest));
    let cut = asked.as_ref().and_then(|asked| asked.cut);
    let told = match asked {
        Some(asked) => Phrase {
            reads: asked.kind == Kind::Read && asked.with.is_empty() && asked.count == Count::None,
            ..Phrase::new(asked.role(), &asked.said())
        },
        None => Phrase::verbatim(&shorter(stages)),
    };
    Phrase {
        cut,
        ..told.into(to)
    }
}

/// One of the commands of a loop or a group, whose lines are not shown apart: what an
/// `echo` there works out is said.
pub(crate) fn within(stages: &[Stage]) -> Phrase {
    match (told(stages, true), stages) {
        (told, [Stage { argv, .. }])
            if told.role == Role::Says && argv.iter().any(|word| word.contains("$(")) =>
        {
            let text = clipped(&one_line(&argv[1..].join(" ")), 80);
            Phrase::new(Role::Asks, &format!("Say {}", code(&text)))
        }
        (told, _) => told,
    }
}

/// Commands that stand as one: all that a group `does`, or a loop with each of the things
/// it is `over`. The first of `stages` has their streams, the rest what they are piped into.
pub(crate) fn together(
    over: Option<(&str, Vec<String>)>,
    does: &[Phrase],
    stages: &[Stage],
) -> Option<Phrase> {
    let one = over.as_ref().map(|(name, _)| code(&format!("${name}")));
    let shown = one.as_ref().map(|one| format!("show {one}"));
    let mut place = String::new();
    let mut steps: Vec<(String, &Phrase)> = Vec::new();
    for told in does {
        let text = beginning(&told.marked(), str::to_lowercase);
        match told.role {
            Role::Place if steps.is_empty() => place = format!("{text}: "),
            Role::Place => return None,
            Role::Asks | Role::Does if Some(&text) != shown.as_ref() => steps.push((text, told)),
            _ => {}
        }
    }
    let to = stages.last().and_then(|last| last.to.as_ref());
    let said = match steps.as_slice() {
        [] if one.is_none() => {
            return Some(Phrase::new(
                Role::Does,
                &format!("Write {}", files(&[&to?.0])),
            ));
        }
        [_, _, _, _, ..] => return None,
        steps => steps
            .iter()
            .map(|(text, _)| text.as_str())
            .collect::<Vec<_>>()
            .join(", then "),
    };
    let looped = over.is_some();
    let of = match over {
        Some((_, things)) => {
            let named = things.iter().map(|it| code(&clipped(&by_name(it), 80)));
            let things = either(&named.collect::<Vec<_>>(), "and");
            match (one, said.is_empty()) {
                (Some(one), false) => format!("{place}for each {one} of {things}: {said}"),
                _ => format!("{place}show each of {things}"),
            }
        }
        None => place + &said,
    };
    let of = beginning(&of, str::to_uppercase);
    let asked = Asked::of(Kind::Show, "", of).through_all(&stages[1..])?;
    let does = |(_, step): &(String, &Phrase)| step.role == Role::Does;
    let role = match !steps.is_empty() && steps.iter().all(does) {
        true => Role::Does,
        false => Role::Asks,
    };
    let alone = match steps.as_slice() {
        [(_, only)] => Some(only),
        _ => None,
    };
    Some(Phrase {
        cut: asked
            .cut
            .or(alone.filter(|_| !looped).and_then(|only| only.cut)),
        reads: alone.is_some_and(|only| only.reads),
        ..Phrase::new(role, &asked.said()).into(to)
    })
}

/// A text with its first letter turned large or small.
fn beginning(text: &str, turned: fn(&str) -> String) -> String {
    let first = text.chars().next().map_or(0, char::len_utf8);
    turned(&text[..first]) + &text[first..]
}

/// What a check finds when it passes: `[ -f x ]`, `… | grep -q y`.
pub(crate) fn holds(stages: &[Stage]) -> String {
    let found = || {
        let (last, before) = stages.split_last()?;
        let (program, args) = innermost(&last.argv).split_first()?;
        Some(match (basename(program), args) {
            ("[", [test, path, _]) | ("test", [test, path]) => match test.as_str() {
                "-s" => format!("{} is not empty", files(&[path])),
                "-f" | "-e" | "-d" => format!("{} is there", files(&[path])),
                _ => return None,
            },
            ("kill", [flag, id]) if flag == "-0" => format!("process {} runs", code(id)),
            ("grep", _) => {
                let found = Search::read("grep", args).filter(|it| !it.other)?;
                let of = match (found.files.as_slice(), before) {
                    ([], []) => return None,
                    ([], before) => code(&shorter(before)),
                    (some, _) => files(some),
                };
                format!("{of} has {}", found.sought)
            }
            _ => return None,
        })
    };
    found().unwrap_or_else(|| code(&shorter(stages)))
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

/// A command without what runs it: `timeout`, `nix develop -c`. Not `xargs`, which gives
/// it more words, or `sudo`, which gives it more rights.
fn bare(argv: &[String]) -> &[String] {
    let inner = innermost(argv);
    let around = &argv[..argv.len() - inner.len()];
    let matters = |word: &String| matches!(basename(word), "xargs" | "sudo");
    match around.iter().position(matters) {
        Some(at) => &argv[at..],
        None => inner,
    }
}

/// The machine or the phone the first command of a pipeline runs a script on, and the
/// pipeline as it is there.
pub(crate) fn elsewhere(stages: &[Stage]) -> Option<(String, Vec<Stage>)> {
    let (first, rest) = stages.split_first()?;
    let (host, script) =
        on_a_phone(&first.argv).or_else(|| match classify(&first.argv, &[], None, "~") {
            Op::Remote { host, script } => Some((host, script)),
            Op::RemoteRun { host, argv } => Some((host, quoted(&argv))),
            _ => None,
        })?;
    let plain = !script.contains(['|', ';', '&', '<', '>', '(', '$', '\'', '"', '`']);
    let argv: Vec<String> = match plain {
        true => script.split_whitespace().map(str::to_string).collect(),
        false => vec![script],
    };
    let there = Stage {
        words: argv.clone(),
        argv,
        ..first.clone()
    };
    Some((host, [&[there], rest].concat()))
}

/// `adb shell`: the phone, by its address, and what is run there.
pub(crate) fn on_a_phone(argv: &[String]) -> Option<(String, String)> {
    let argv = innermost(argv);
    let shell = argv.iter().position(|word| word == "shell")?;
    let script = argv[shell + 1..].join(" ");
    let named = argv[..shell].iter().skip_while(|word| *word != "-s").nth(1);
    let host = named.map_or("the phone", |name| name.split(':').next().unwrap_or(name));
    let adb = argv
        .first()
        .is_some_and(|program| basename(program) == "adb");
    (adb && !script.is_empty() && !host.contains('$')).then(|| (host.to_string(), script))
}

/// `echo`: a heading where the script has all of it, and what it says where a value is
/// in it, or where it is said only if something held. One value alone is something to
/// show.
fn spoken(args: &[String], known: bool, always: bool) -> Phrase {
    let marked = |arg: &String| arg.starts_with(['=', '-', '#', '*']) || arg.ends_with(':');
    match args {
        _ if known && (always || args.iter().any(marked)) => Phrase::new(Role::Heading, ""),
        [value] if value.starts_with('$') && !value.contains(char::is_whitespace) => {
            Phrase::new(Role::Asks, &format!("Show {}", code(value)))
        }
        _ => Phrase::new(Role::Says, ""),
    }
}

/// Whether a command is no step of its own.
fn serves(argv: &[String]) -> bool {
    let Some((program, args)) = argv.split_first() else {
        return true;
    };
    match basename(program) {
        "true" | ":" | "[" | "[[" | "test" | "exit" | "return" | "break" | "continue"
        | "export" | "set" | "unset" | "shopt" | "local" | "declare" | "trap" | "umask"
        | "ulimit" | "wait" | "source" | "." | "shift" | "read" | "hash" => true,
        "chmod" => args.first().is_some_and(|mode| mode == "+x"),
        "mkdir" => args.iter().any(|arg| arg == "-p"),
        "grep" => Given::read(args, "efmABC").has("q"),
        _ => false,
    }
}

/// The file a command puts a text of the script into, and does nothing else.
pub(crate) fn made(stage: &Stage) -> Option<&str> {
    let (file, _) = stage.to.as_ref()?;
    writes(stage).then_some(file)
}

/// Whether all a program does with its own text or its input is put it into a file.
fn writes(stage: &Stage) -> bool {
    match bare(&stage.argv) {
        [cat] if basename(cat) == "cat" => stage.text.is_some(),
        [program, ..] => matches!(basename(program), "echo" | "printf"),
        [] => false,
    }
}

/// Words as one command for a shell.
pub(crate) fn quoted(argv: &[String]) -> String {
    let plain = |c: char| c.is_alphanumeric() || "_-./=:,@%+~".contains(c);
    let quote = |word: &String| match !word.is_empty() && word.chars().all(plain) {
        true => word.clone(),
        false => format!("'{}'", word.replace('\'', r"'\''")),
    };
    argv.iter().map(quote).collect::<Vec<_>>().join(" ")
}
