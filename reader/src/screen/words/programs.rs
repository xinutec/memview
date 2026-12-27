//! What the programs that are known here are asked.

use super::super::says::Given;
use super::acts::{is_far, passing};
use super::asked::{Asked, Count, Kind, given, is_run, known};
use super::book;
use super::git::git;
use super::names::{
    How, Lines, clipped, code, either, files, lines, names, one_line, pattern_of, rewrites,
};
use super::{Cut, Stage, itself};
use crate::program::Program;
use crate::shell_ops::basename;

/// What the first command of a pipeline asks for. `None` for a program, or a way of
/// using one, that is not known here.
pub(super) fn asks(program: &str, args: &[String], stage: &Stage) -> Option<Asked> {
    // Its operands, or the file it is given.
    let named = |operands: &[&str]| match operands {
        [] => files(&stage.from.iter().map(String::as_str).collect::<Vec<_>>()),
        operands => files(operands),
    };
    let show = |what: &str| Asked::of(Kind::Show, "Show", what);
    let in_place = program == "perl" && args.first().is_some_and(|arg| arg.contains('i'));
    if let Some(language) = Language::of(program)
        && let Some(text) = in_line(program, args).or(stage.text.as_deref())
        && !in_place
    {
        let told = self::program(language, text);
        // A script has a name, which says more than that it is one.
        return Some(told).filter(|told| stage.script.is_none() || told.kind == Kind::Do);
    }
    Some(match program {
        "cat" => Asked::read(named(&given(args, "n")?.operands))?,
        "head" | "tail" => {
            let given = given(args, "qn:c:")?;
            let asked = Asked::read(named(&given.operands))?;
            match end(program, given)? {
                End::Lines(cut) => Asked {
                    cut: Some(cut),
                    ..asked
                },
                End::Part(part) => asked.part(part),
            }
        }
        "perl" => {
            let given = given(args, "pie:").filter(|given| given.has("i"))?;
            let script = code(&clipped(&one_line(given.value('e')?), 60));
            Asked::of(Kind::Do, "Change", files(&given.operands)).part(script)
        }
        "sed" if args.iter().any(|arg| arg.starts_with("-i")) => {
            // BSD's has the ending of a copy as the next word, mostly none.
            let rest = args
                .iter()
                .filter(|arg| !arg.is_empty() && !arg.starts_with("-i"));
            let rest: Vec<String> = rest.cloned().collect();
            let given = given(&rest, "Ere:")?;
            let mut operands = given.operands.clone();
            let script = given.value('e').or_else(|| first_of(&mut operands))?;
            let script = code(&clipped(&one_line(script), 60));
            Asked::of(Kind::Do, "Change", files(&operands)).part(script)
        }
        "sed" => {
            let given = Given::read(args, "nEre:");
            if !known(&given, "nEre:") {
                return None;
            }
            let mut operands = given.operands.clone();
            let script = given.value('e').or_else(|| first_of(&mut operands))?;
            if operands.iter().any(|it| is_run(it)) {
                return None;
            }
            let asked = Asked::read(named(&operands))?;
            let scripts = given.flags.iter().filter(|(flag, _)| *flag == 'e').count();
            match (given.has("n"), lines(script)) {
                (true, Some(Lines::First(count))) => asked.part(format!("lines 1–{count}")),
                (true, Some(Lines::Part(part))) => asked.part(part),
                (false, None) if rewrites(script) && scripts < 2 => {
                    asked.part(code(&clipped(&one_line(script), 60)))
                }
                _ => return None,
            }
        }
        "grep" | "egrep" | "fgrep" => Search::read(program, args)?.asked(&stage.from, None)?,
        "ls" => {
            let long = "--time-style= --color? --full-time";
            let given = given(args, &format!("lahtrSFGpdioAgnsTk {long}"))?;
            let of = match given.operands.as_slice() {
                [] => "this folder".to_string(),
                operands => files(operands),
            };
            let order = if given.has("t") { ", newest first" } else { "" };
            Asked::of(Kind::List("files"), "List", of + order)
        }
        "wc" => {
            let given = given(args, "lcwm")?;
            let of = Some(named(&given.operands)).filter(|of| !of.is_empty())?;
            let name = |(flag, _): &(char, &str)| match flag {
                'c' => "bytes".to_string(),
                'w' => "words".to_string(),
                'm' => "characters".to_string(),
                _ => "lines".to_string(),
            };
            let what: Vec<String> = given.flags.iter().map(name).collect();
            let what = match what.as_slice() {
                [] => "lines, words and bytes".to_string(),
                some => either(some, "and"),
            };
            Asked::of(Kind::Show, "Count", format!("the {what} of {of}"))
        }
        "echo" | "printf" => match args {
            [value] if value.starts_with('$') => Asked::read(code(value))?,
            _ => return None,
        },
        "find" => find(args)?,
        "git" => git(args)?,
        "curl" => curl(args)?,
        "date" if args.iter().all(|arg| arg == "-u" || arg.starts_with('+')) => show("the time"),
        "uptime" if args.is_empty() => show("the load"),
        "df" => show("the free space"),
        "du" => {
            let given = given(args, "shkmcxgad: --max-depth=")?;
            match given.operands.as_slice() {
                [] => show("the size of this folder"),
                some => show(&format!("the size of {}", files(some))),
            }
        }
        "ps" => {
            let given = given(args, "axuweflAcrjmMp:o:")?;
            let style = |it: &&str| it.chars().all(|c| "axuwefolj".contains(c));
            match (given.value('p'), given.operands.as_slice()) {
                (Some(id), []) if !id.contains("$(") => show(&format!("process {}", code(id))),
                (None, []) => Asked::of(Kind::List("processes"), "Show", "the processes"),
                (None, [flags, columns @ ..]) if style(flags) && columns.len() < 2 => {
                    Asked::of(Kind::List("processes"), "Show", "the processes")
                }
                _ => return None,
            }
        }
        "pgrep" => {
            let given = given(args, "flaxn")?;
            let of = format!("the processes of {}", code(given.operands.first()?));
            Asked::of(Kind::List("processes"), "Show", of)
        }
        "which" => {
            let given = given(args, "a")?;
            let several = given.operands.len() > 1;
            let is = if several { "are" } else { "is" };
            show(&format!("where {} {is}", files(&given.operands)))
        }
        "diff" | "cmp" => {
            let given = Given::read(args, "rquwbBNsU: --brief --color?");
            let [a, b] = given.operands.as_slice() else {
                return None;
            };
            let printed = |it: &str| {
                let command = it.strip_prefix("<(")?.strip_suffix(')')?;
                Some(format!(
                    "what {} prints",
                    code(&clipped(&one_line(command), 48))
                ))
            };
            let (first, second) = (printed(a), printed(b));
            let named = names(&[a, b]);
            let of = [
                first.unwrap_or(named[0].clone()),
                second.unwrap_or(named[1].clone()),
            ];
            Asked::of(Kind::Show, "Compare", of.join(" with "))
        }
        "jq" => {
            let given = given(args, "rcsSMC")?;
            let (filter, operands) = given.operands.split_first()?;
            let filter = clipped(&one_line(filter), 60);
            Asked::read(named(operands))?.part(code(&filter))
        }
        "sleep" => {
            let time = args.first()?;
            let whole = time.ends_with(char::is_alphabetic);
            let unit = if whole { "" } else { " s" };
            Asked::of(Kind::Do, "Wait", format!("{time}{unit}"))
        }
        "rm" | "rmdir" => {
            let given = given(args, "rRfdv")?;
            Asked::of(Kind::Do, "Remove", files(&given.operands))
        }
        "cp" | "mv" | "rsync" | "scp" => copy(program, args)?,
        "adb" => adb(args, stage)?,
        _ => book::said(program, args, || itself(stage))?,
    })
}

/// The text of a program that is among its words: `python3 -c`.
pub(super) fn in_line<'a>(program: &str, args: &'a [String]) -> Option<&'a str> {
    let flag = match Language::of(program)? {
        Language::Python => "-c",
        _ => "-e",
    };
    let flags = args.iter().take_while(|arg| arg.starts_with('-'));
    let at = flags.into_iter().position(|arg| arg == flag)?;
    args.get(at + 1).map(String::as_str)
}

/// A program by the files its text says it writes, or reads. What it does with files it
/// does not name, or by other commands, is left open.
fn program(language: Language, text: &str) -> Asked {
    let read = match language {
        Language::Python => crate::python::read(text),
        Language::JavaScript => crate::javascript::read(text),
        Language::Perl | Language::Ruby => Program::default(),
    };
    let named = |write: bool| -> Vec<&str> {
        let uses = read.uses.iter().filter(|it| it.write == write);
        uses.map(|it| it.path.as_str()).collect()
    };
    let (wrote, given) = (named(true), named(false));
    let verb = match wrote.iter().all(|path| given.contains(path)) {
        true => "Change",
        false => "Write",
    };
    let all = read.unresolved.is_empty() && read.bounded.is_empty() && read.ran.is_empty();
    let of = match (wrote.is_empty(), given.is_empty()) {
        (true, true) => String::new(),
        (true, false) => format!(" over {}", files(&given)),
        (false, _) if all => return Asked::of(Kind::Do, verb, files(&wrote)),
        (false, _) => format!(" that {}s {}", verb.to_lowercase(), files(&wrote)),
    };
    Asked::of(Kind::Show, "Run", format!("a {language:?} program{of}"))
}

/// What a program's text can be in, by the name each goes by.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Language {
    Python,
    JavaScript,
    Perl,
    Ruby,
}

impl Language {
    pub fn of(program: &str) -> Option<Self> {
        let version = |c: char| c.is_ascii_digit() || c == '.';
        Some(match basename(program).trim_end_matches(version) {
            "python" => Self::Python,
            "node" => Self::JavaScript,
            "perl" => Self::Perl,
            "ruby" => Self::Ruby,
            _ => return None,
        })
    }
}

pub(super) enum End {
    Lines(Cut),
    Part(String),
}

/// What a `head` or a `tail` leaves.
pub(super) fn end(program: &str, given: Given) -> Option<End> {
    let first = program == "head";
    let cut = |count| match first {
        true => End::Lines(Cut::First(count)),
        false => End::Lines(Cut::Last(count)),
    };
    Some(match (given.value('c'), given.count(), given.value('n')) {
        (Some(_), ..) => End::Part(if first { "its start" } else { "its end" }.to_string()),
        (_, Some(count), _) => cut(count),
        (_, None, Some(from)) => End::Part(format!("from line {}", from.strip_prefix('+')?)),
        (_, None, None) => cut(10),
    })
}

/// A page `curl` gets, or what it sends to one.
fn curl(args: &[String]) -> Option<Asked> {
    let options = "sSfLkiIgNGvO#o:w:m:H:A:b:c:D:e:u:X:d:F:T:x: --request= --header= --data= \
                   --data-raw= --data-binary= --data-urlencode= --json= --form= --form-string= \
                   --upload-file= --max-time= --connect-timeout= --retry= --retry-delay= \
                   --resolve= --output= --write-out= --user= --cookie= --user-agent= --get --head \
                   --compressed --fail --silent --show-error --location --insecure --include \
                   --no-buffer --http1.1 --http2";
    let given = given(args, options)?;
    let [address] = given.operands.as_slice() else {
        return None;
    };
    let address = address.split_once("://").map_or(*address, |(_, rest)| rest);
    let sent = "--data --data-raw --data-binary --data-urlencode --json --form --form-string \
                --upload-file";
    let sends = (given.has("dFT") || given.has(sent)) && !given.has("G") && !given.has("--get");
    let method = [given.values("-X"), given.values("--request")].concat();
    let (kind, verb, of) = match method.first().copied() {
        Some("POST") => (Kind::Act, "Post", format!("to {}", page(address, "at"))),
        None if sends => (Kind::Act, "Post", format!("to {}", page(address, "at"))),
        Some("PUT") => (Kind::Act, "Put", page(address, "at")),
        Some("PATCH") => (Kind::Act, "Change", page(address, "at")),
        Some("DELETE") => (Kind::Act, "Delete", page(address, "at")),
        None | Some("GET" | "HEAD" | "OPTIONS") => (Kind::Show, "Get", page(address, "from")),
        _ => return None,
    };
    let asked = Asked::of(kind, verb, of);
    Some(match given.value('o').filter(|file| *file != "/dev/null") {
        Some(file) => asked.also(&format!(", into {}", files(&[file]))),
        None => asked,
    })
}

/// An address, and a long one by its last part and its site, `from` it.
fn page(address: &str, from: &str) -> String {
    let (path, query) = address.split_at(address.find('?').unwrap_or(address.len()));
    match (path.split_once('/'), path.rsplit('/').next()) {
        (Some((site, _)), Some(last)) if address.len() > 48 => {
            let what = clipped(&format!("{last}{query}"), 60);
            format!("{} {from} {site}", code(&what))
        }
        _ => code(address),
    }
}

/// What is done to a phone from here, which goes by its address without a port.
fn adb(args: &[String], stage: &Stage) -> Option<Asked> {
    let named = |arg: &String| match arg.split_once(':') {
        Some((phone, port)) if port.parse::<u16>().is_ok() => phone.to_string(),
        _ => arg.clone(),
    };
    let args: Vec<String> = args.iter().map(named).collect();
    let (phone, rest) = match args.as_slice() {
        [flag, phone, rest @ ..] if flag == "-s" && !phone.contains('$') => (phone.as_str(), rest),
        [flag, _, rest @ ..] if flag == "-s" => ("the phone", rest),
        rest => ("the phone", rest),
    };
    match rest {
        [push, from @ .., to] if push == "push" => {
            let kind = if passing(to) { Kind::Do } else { Kind::Act };
            let from = Given::read(from, "").operands;
            let of = from_to(&from, &format!("{phone}:{to}"));
            Some(Asked::of(kind, "Copy", of))
        }
        [pull, from, to] if pull == "pull" => {
            let names = names(&[from, to]).join(&format!(" on {phone} to "));
            Some(Asked::of(Kind::Do, "Copy", names))
        }
        [reboot, into @ ..] if reboot == "reboot" => {
            let into = into.first().map(|into| format!(" into {}", code(into)));
            let of = phone.to_string() + &into.unwrap_or_default();
            Some(Asked::of(Kind::Act, "Restart", of))
        }
        _ => book::said("adb", rest, || itself(stage)).map(|asked| match asked.kind {
            Kind::Act => asked.also(&format!(" on {phone}")),
            _ => asked,
        }),
    }
}

/// Files and where they go: to another machine, where each keeps its name, that alone.
fn from_to(from: &[&str], to: &str) -> String {
    let mut names = names(&[from, &[to]].concat());
    let to = names.pop().unwrap_or_default();
    let to = match names.as_slice() {
        [one] => to.strip_prefix(&format!("{one} on ")).unwrap_or(&to),
        _ => &to,
    };
    format!("{} to {to}", either(&names, "and"))
}

/// `cp`, `mv` and those that reach another machine.
fn copy(program: &str, args: &[String]) -> Option<Asked> {
    let given = match program {
        "cp" => given(args, "apRrfvPLc")?,
        "mv" => given(args, "fv")?,
        "scp" => given(args, "qCrpBvi:P:o:F:c:J:l:S:")?,
        _ => {
            let long = "--delete --exclude= --progress --partial --stats --info= \
                        --timeout= --numeric-ids --one-file-system --itemize-changes --archive \
                        --compress --hard-links --max-delete= --checksum --chown= \
                        --chmod= --rsync-path= --omit-dir-times --delete-excluded --no-owner \
                        --no-group --no-times --rsh=";
            given(args, &format!("avzhPrltpgoDquHxcWLOAXKSJise: {long}"))?
        }
    };
    let (to, from) = given.operands.split_last()?;
    if from.is_empty() {
        return None;
    }
    let kind = if is_far(to) { Kind::Act } else { Kind::Do };
    let verb = if program == "mv" { "Move" } else { "Copy" };
    let mut asked = Asked::of(kind, verb, from_to(from, to));
    asked.without = given
        .values("--exclude")
        .iter()
        .map(|it| code(it))
        .collect();
    Some(match given.has("--delete --delete-excluded") {
        true => asked.also(", removing what else is there"),
        false => asked,
    })
}

/// A `grep`: what it looks for and where.
pub(super) struct Search<'a> {
    pub sought: String,
    pub files: Vec<&'a str>,
    /// `--include`, and `--exclude`.
    pub only: Vec<&'a str>,
    pub not: Vec<&'a str>,
    /// Those that do not have it.
    pub other: bool,
    pub counted: bool,
    /// The files that have it, or have it not, and not the lines.
    pub names: Option<bool>,
    /// It looks into folders, and into this one unless told otherwise.
    pub deep: bool,
}

impl<'a> Search<'a> {
    pub fn read(program: &str, args: &'a [String]) -> Option<Self> {
        let long = "--include= --exclude= --exclude-dir= --color?";
        let given = given(args, &format!("nEiwFrRHhcvlLosaIqPe:m:A:B:C: {long}"))?;
        let mut operands = given.operands.clone();
        let pattern = given.value('e').or_else(|| first_of(&mut operands))?;
        let how = match program {
            "fgrep" => How::Literal,
            _ if given.has("F") => How::Literal,
            _ if given.has("EP") || program == "egrep" => How::Extended,
            _ => How::Basic,
        };
        Some(Self {
            sought: pattern_of(pattern, how),
            files: operands,
            only: given.values("--include"),
            not: given.values("--exclude --exclude-dir"),
            other: given.has("v"),
            counted: given.has("c"),
            names: match (given.has("l"), given.has("L")) {
                (true, _) => Some(true),
                (_, true) => Some(false),
                _ => None,
            },
            deep: given.has("rR"),
        })
    }

    /// As what a pipeline asks for, in the files `from` gives it, or `by_default`.
    pub fn asked(self, from: &[String], by_default: Option<&str>) -> Option<Asked> {
        let from: Vec<&str> = from.iter().map(String::as_str).collect();
        let mut of = match (self.files.as_slice(), from.as_slice()) {
            ([], []) if self.deep => "this folder".to_string(),
            ([], []) => by_default?.to_string(),
            ([], from) => files(from),
            (named, _) => files(named),
        };
        if !self.only.is_empty() {
            let only: Vec<String> = self.only.iter().take(3).map(|name| code(name)).collect();
            let more = if self.only.len() > 3 { ", …" } else { "" };
            of += &format!(" ({}{more})", only.join(", "));
        }
        let mut asked = match (self.names, self.other) {
            (Some(has), _) => {
                let with = if has { "with" } else { "without" };
                let of = format!("the files {with} {} in {of}", self.sought);
                Asked::of(Kind::List("files"), "Find", of)
            }
            (None, true) => Asked {
                without: vec![self.sought],
                ..Asked::read(of)?
            },
            (None, false) => Asked {
                with: vec![self.sought],
                ..Asked::read(of)?
            },
        };
        asked.without.extend(self.not.iter().map(|name| code(name)));
        if self.counted {
            asked.count = Count::All;
        }
        Some(asked)
    }
}

/// `find`, by the tests that say what it finds.
fn find(args: &[String]) -> Option<Asked> {
    let tests = args.iter().position(|arg| arg.starts_with(['-', '(', '!']));
    let (dirs, tests) = args.split_at(tests.unwrap_or(args.len()));
    let (mut names, mut either_of) = (Vec::new(), 1);
    let (mut things, mut also) = ("files", String::new());
    let mut tests = tests.iter().map(String::as_str);
    while let Some(test) = tests.next() {
        match test {
            "-o" | "-or" => either_of += 1,
            "(" | ")" | "-print" => {}
            "-name" | "-iname" | "-path" => names.push(code(tests.next()?)),
            "-maxdepth" | "-mindepth" => {
                tests.next()?;
            }
            "-type" => {
                things = match tests.next()? {
                    "f" => "files",
                    "d" => "folders",
                    _ => return None,
                }
            }
            "-newer" => also += &format!(" changed after {}", files(&[tests.next()?])),
            "-mmin" => {
                let minutes = tests.next()?.strip_prefix('-')?;
                also += &format!(" changed in the last {minutes} minutes");
            }
            "-mtime" => {
                let days = tests.next()?.strip_prefix('-')?;
                also += &format!(" changed in the last {days} days");
            }
            "-size" => also += &format!(" over {}", tests.next()?.strip_prefix('+')?),
            _ => return None,
        }
    }
    let what = match names.as_slice() {
        [] => things.to_string(),
        names if names.len() == either_of => names.join(" and "),
        _ => return None,
    };
    let dirs: Vec<&str> = dirs.iter().map(String::as_str).collect();
    let dirs = if dirs.is_empty() { vec!["."] } else { dirs };
    let of = format!("{what}{also} in {}", files(&dirs));
    Some(Asked::of(Kind::List(things), "Find", of))
}

fn first_of<'a>(operands: &mut Vec<&'a str>) -> Option<&'a str> {
    (!operands.is_empty()).then(|| operands.remove(0))
}
