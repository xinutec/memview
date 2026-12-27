//! What a command did, in a few words.
//!
//! A pipeline asks for something (`grep x f`), narrows it (`| grep -v y`) and trims
//! what is shown of it (`| cut -c1-80 | head`). The first two are said. The last shows
//! in what came out, so it is not. A phrase stands only where every word of the command
//! is accounted for: one flag nobody here knows, and it is the command itself, shorter.

use serde::Serialize;

mod acts;
mod asked;
mod book;
mod checks;
mod git;
mod names;
mod programs;

use acts::done;
pub(crate) use acts::{passing, past};
use asked::{Asked, Count, Kind};
pub(crate) use checks::{checks, counts, holds};
pub(crate) use names::whole;
use names::{CLOSE, OPEN, by_name, clipped, code, either, files, one_line, ran, shorter};
use programs::asks;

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

    /// The same where it runs only if a check finds what is `held`.
    pub(crate) fn provided(self, held: &str) -> Self {
        let words = pieces(&format!("If {held}, {}", self.lower()));
        Self { words, ..self }
    }

    /// The same, and what is done where it does not run or fails.
    pub(crate) fn or_else(self, other: &Self) -> Self {
        let words = pieces(&format!("{}, or else {}", self.marked(), other.lower()));
        let does = other.role == Role::Does;
        Self {
            words,
            role: if does { Role::Does } else { self.role },
            ..self
        }
    }

    /// The same, run by another program: `dev bash -c '…'`.
    pub(crate) fn through(self, program: &str) -> Self {
        let words = pieces(&format!("Through {}: {}", code(program), self.lower()));
        Self { words, ..self }
    }

    /// The text its words are from, as the rest of a sentence.
    fn lower(&self) -> String {
        beginning(&self.marked(), str::to_lowercase)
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
    let argv = innermost(&first.argv);
    // What it does is the same as another, and what it may is not.
    let sudo = matches!(bare(&first.argv), [sudo, ..] if basename(sudo) == "sudo");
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
    let asked = meant(argv, first).map(|asked| match sudo {
        true => asked.also(", as root"),
        false => asked,
    });
    // One nobody knows is run, and what is shown of it may still be known.
    let run = || Asked::of(Kind::Show, "Run", code(&itself(first)));
    let asked = asked.unwrap_or_else(run).through_all(rest);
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

/// What one command asks for or does. `None` where nothing better is known of it than
/// itself.
fn meant(argv: &[String], stage: &Stage) -> Option<Asked> {
    let (program, args) = argv.split_first()?;
    let asked = asks(basename(program), args, stage).or_else(|| {
        let ran: Vec<String> = ran(argv).iter().map(|at| argv[*at].clone()).collect();
        let (program, args) = ran.split_first()?;
        asks(basename(program), args, stage).or_else(|| done(&ran, stage))
    });
    let acts = asked.as_ref().is_none_or(|asked| asked.kind == Kind::Act);
    let about = |word: &String| word == "--version" || acts && word == "-h";
    if args.iter().any(|arg| arg == "--help") || args.last().is_some_and(about) {
        return None;
    }
    let dry = |word: &String| word.starts_with("--dry-run") && word != "--dry-run=none";
    if acts && args.iter().any(dry) {
        let mut plain = stage.clone();
        plain.argv.retain(|word| !dry(word));
        plain.words.retain(|word| !dry(word));
        let of = format!("what {} would do", code(&itself(&plain)));
        return Some(Asked::of(Kind::Show, "Show", of));
    }
    asked
}

/// A command as it is, shorter.
fn itself(stage: &Stage) -> String {
    clipped(&shorter(std::slice::from_ref(stage)), 80)
}

/// What a command did that no file here shows: a verb as of something done and what kind of
/// thing it was done to, and which.
pub(crate) struct Acted {
    pub did: String,
    pub on: Option<String>,
    /// The machine or the phone, where its words name one.
    pub host: Option<String>,
    /// It is about the repository it ran in, which its words do not name.
    pub here: bool,
}

/// `None` for a look, and for what is done to files. `text` is what the command was given
/// to read, where that is a program.
pub(crate) fn acted(argv: &[String], text: Option<&str>) -> Option<Acted> {
    let word = |word: &String| match word.contains(char::is_whitespace) {
        true => quoted(std::slice::from_ref(word)),
        false => word.clone(),
    };
    let stage = Stage {
        words: argv.iter().map(word).collect(),
        argv: argv.to_vec(),
        text: text.map(str::to_string),
        known: true,
        ..Stage::default()
    };
    let asked = meant(argv, &stage).filter(|asked| asked.kind == Kind::Act)?;
    let of = asked.of + &asked.also;
    let (noun, name) = of.split_at(of.find([OPEN, '“', '#']).unwrap_or(of.len()));
    let plain = |text: &str| text.replace([OPEN, CLOSE], "");
    let (name, host) = match name.rsplit_once(" on ") {
        // Not one in a title or a name.
        Some((name, host)) if !host.contains([OPEN, CLOSE, '”']) => {
            (name, Some(host.to_string()))
        }
        _ => (name, None),
    };
    let (noun, name) = match (asked.verb, plain(name)) {
        // Each script is an act of its own.
        ("Run", name) if noun.is_empty() => match name.split_once(' ') {
            Some((script, rest)) => (script.to_string(), rest.replace("--apply", "")),
            None => (name, String::new()),
        },
        // `Push in x`: the repository is what is pushed.
        (_, name) if noun == "in " => (String::new(), name),
        (_, name) => (noun.trim().trim_end_matches(':').to_string(), name),
    };
    Some(Acted {
        did: format!("{} {noun}", past(asked.verb)).trim().to_string(),
        here: matches!(asked.verb, "Push" | "Force-push" | "Run"),
        on: Some(one_line(&name)).filter(|name| !name.is_empty()),
        host,
    })
}

/// One of the commands of a loop or a group, whose lines are not shown apart: what an
/// `echo` there works out is said, and all of it where it is `checked` whether it runs.
pub(crate) fn within(stages: &[Stage], checked: bool) -> Phrase {
    let works_out = |argv: &[String]| argv.iter().any(|word| word.contains("$("));
    match (told(stages, true), stages) {
        (told, [Stage { argv, .. }])
            if told.role == Role::Says && works_out(argv)
                || checked && matches!(told.role, Role::Says | Role::Heading) =>
        {
            let text = match argv.split_first() {
                Some((program, args)) if basename(program) == "printf" => formatted(args),
                _ => argv[1..].join(" "),
            };
            let text = clipped(&one_line(&text), 80);
            Phrase::new(Role::Asks, &format!("Say {}", code(&text)))
        }
        (told, _) => told,
    }
}

/// What `printf` prints, each value in its place.
fn formatted(args: &[String]) -> String {
    let Some((format, values)) = args.split_first() else {
        return String::new();
    };
    let mut values = values.iter();
    let mut parts = format.split('%');
    let mut out = parts.next().unwrap_or_default().to_string();
    while let Some(part) = parts.next() {
        let Some(at) = part.find(|c: char| c.is_ascii_alphabetic()) else {
            // `%%`
            out += "%";
            out += parts.next().unwrap_or_default();
            continue;
        };
        out += values.next().map_or("", String::as_str);
        out += &part[at + 1..];
    }
    out.replace("\\n", " ")
}

/// What a loop goes over: the name each has in it, and the things, or what the lines are of.
pub(crate) struct Over<'a> {
    pub name: &'a str,
    pub things: Vec<String>,
    pub lines: bool,
}

/// Commands that stand as one: all that a group `does`, or a loop with each of the things
/// it is `over`. The first of `stages` has their streams, the rest what they are piped into.
pub(crate) fn together(over: Option<Over>, does: &[Phrase], stages: &[Stage]) -> Option<Phrase> {
    let one = over.as_ref().map(|over| code(&format!("${}", over.name)));
    let shown = one.as_ref().map(|one| format!("show {one}"));
    let mut place = String::new();
    let mut steps: Vec<(String, &Phrase)> = Vec::new();
    for told in does {
        let text = told.lower();
        match told.role {
            // Said with the first that is done there.
            Role::Place => place = format!("{text}: "),
            Role::Asks | Role::Does if Some(&text) != shown.as_ref() => {
                steps.push((std::mem::take(&mut place) + &text, told));
            }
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
        steps => {
            // What comes after a loop is not in it, and after a condition not under it.
            let ends = |step: &Phrase| {
                let text = step.lower();
                let begins = |some: &[&str]| some.iter().any(|it| text.starts_with(it));
                match (
                    begins(&["for each ", "wait until ", "wait while "]),
                    text.starts_with("if "),
                ) {
                    (true, _) => ". Then ",
                    (_, true) => "; then ",
                    _ => ", then ",
                }
            };
            let most = if steps.len() > 3 { 2 } else { steps.len() };
            let mut said = String::new();
            for (nth, (text, step)) in steps[..most].iter().enumerate() {
                said += text;
                if nth + 1 < most {
                    said += ends(step);
                }
            }
            if let (1.., Some((_, last))) = (steps.len() - most, steps[..most].last()) {
                said += &format!("{}{} more", ends(last), steps.len() - most);
            }
            said
        }
    };
    let looped = over.is_some();
    let of = match over {
        Some(Over { things, lines, .. }) => {
            let named = things.iter().map(|it| code(&clipped(&by_name(it), 80)));
            let things = either(&named.collect::<Vec<_>>(), "and");
            let each = if lines { "each line" } else { "each" };
            match (one, said.is_empty()) {
                (Some(one), false) => format!("for {each} {one} of {things}: {said}"),
                _ => format!("show {each} of {things}"),
            }
        }
        None => said,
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

/// Where a script that a command gives another shell runs.
pub(crate) enum There {
    Here,
    On(String),
    /// Here, by a program that runs what it is given: `dev bash -c '…'`.
    Through(String),
}

impl Phrase {
    pub(crate) fn there(self, there: &There) -> Self {
        match there {
            There::Here => self,
            There::On(host) => self.on(host),
            There::Through(program) => self.through(program),
        }
    }
}

/// The script the first command of a pipeline gives another shell, and the pipeline as it
/// is there.
pub(crate) fn elsewhere(stages: &[Stage]) -> Option<(There, Vec<Stage>)> {
    let (first, rest) = stages.split_first()?;
    let (there, script) = match classify(&first.argv, &[], None, "~") {
        Op::Remote { host, script } => (There::On(host), script),
        Op::RemoteRun { host, argv } => (There::On(host), quoted(&argv)),
        Op::Nested { script } => (There::Here, script),
        Op::Unknown { .. } | Op::Run { .. } => {
            let [program, .., shell, flag, script] = innermost(&first.argv) else {
                return None;
            };
            let shell = matches!(basename(shell), "bash" | "sh" | "zsh");
            if !shell || !matches!(flag.as_str(), "-c" | "-lc" | "-ec") {
                return None;
            }
            let program = basename(program).to_string();
            (There::Through(program), script.clone())
        }
        _ => return None,
    };
    let plain = !script.contains(['|', ';', '&', '<', '>', '(', '$', '\'', '"', '`', '\n']);
    let argv: Vec<String> = match plain {
        true => script.split_whitespace().map(str::to_string).collect(),
        false => vec![script],
    };
    let given = Stage {
        words: argv.clone(),
        argv,
        ..first.clone()
    };
    Some((there, [&[given], rest].concat()))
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
        "grep" => Given::read(args, "e:f:m:A:B:C:").has("q"),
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
