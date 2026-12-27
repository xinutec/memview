//! What a pipeline asks for: what its first command does, as each one after it leaves it.

use super::super::says::Given;
use super::names::{Lines, clipped, code, lines, one_line, prints, rewrites};
use super::programs::{End, Language, Search, end, in_line};
use super::{Cut, Role, Stage, bare};
use crate::shell_ops::{basename, innermost};

/// What a pipeline asks for, so far.
#[derive(Debug, Clone, Default)]
pub(super) struct Asked {
    pub kind: Kind,
    pub verb: &'static str,
    /// What it is about: a file, the last commit.
    pub of: String,
    /// Which part of it: its lines 1 to 9.
    pub part: Option<String>,
    /// What its lines have, and have not.
    pub with: Vec<String>,
    pub without: Vec<String>,
    /// How many there are, and not which; or of each how many.
    pub count: Count,
    /// What more is done, or left out.
    pub also: String,
    pub cut: Option<Cut>,
}

impl Asked {
    pub fn of(kind: Kind, verb: &'static str, of: impl Into<String>) -> Self {
        Self {
            kind,
            verb,
            of: of.into(),
            ..Self::default()
        }
    }

    pub fn read(files: String) -> Option<Self> {
        (!files.is_empty()).then(|| Self::of(Kind::Read, "Read", files))
    }

    pub fn role(&self) -> Role {
        match self.kind {
            Kind::Do | Kind::Act => Role::Does,
            _ => Role::Asks,
        }
    }

    pub fn part(self, part: String) -> Self {
        let part = match &self.part {
            Some(before) => format!("{before}, of that {part}"),
            None => part,
        };
        Self {
            part: Some(part),
            ..self
        }
    }

    pub fn also(mut self, more: &str) -> Self {
        self.also += more;
        self
    }

    pub fn through_all(self, rest: &[Stage]) -> Option<Self> {
        rest.iter().try_fold(self, |asked, stage| {
            let (program, args) = bare(&stage.argv).split_first()?;
            asked.through(basename(program), args)
        })
    }

    /// What is left of it after one more command of the pipe.
    fn through(mut self, program: &str, args: &[String]) -> Option<Self> {
        match program {
            "head" | "tail" => match end(program, given(args, "qn:c:")?)? {
                End::Lines(cut) => self.cut = Some(cut),
                End::Part(_) => {}
            },
            "wc" if args == ["-l"] => (self.count, self.cut) = (Count::All, None),
            "uniq" => {
                if given(args, "c")?.has("c") {
                    self.count = Count::Each;
                }
            }
            "grep" | "egrep" | "fgrep" => {
                let found = Search::read(program, args)?;
                if !found.files.is_empty() || found.names.is_some() {
                    return None;
                }
                match found.other {
                    // What is shown of its report is no part of what it did.
                    _ if self.role() == Role::Does => {}
                    true => self.without.push(found.sought),
                    false => self.with.push(found.sought),
                }
                if found.counted {
                    self.count = Count::All;
                }
            }
            "sed" => {
                let given = given(args, "nEe:")?;
                let script = given.value('e').or(given.operands.first().copied())?;
                match (given.has("n"), lines(script)) {
                    (true, Some(Lines::First(count))) => self.cut = Some(Cut::First(count)),
                    (true, Some(Lines::Part(part))) => self = self.part(part),
                    (false, None) if rewrites(script) => {}
                    _ => return None,
                }
            }
            "awk" if args.last().is_some_and(|script| prints(script)) => {}
            "jq" => {
                let given = given(args, "rcsSMC")?;
                let [filter] = given.operands.as_slice() else {
                    return None;
                };
                self = self.part(code(&clipped(&one_line(filter), 60)));
            }
            // The files that were listed are searched.
            "xargs" if self.kind == Kind::List("files") && self.verb != "List" => {
                let (program, args) = innermost(args).split_first()?;
                let found = Search::read(basename(program), args)?;
                if basename(program) != "grep" || !found.files.is_empty() || found.other {
                    return None;
                }
                let listed = self.said();
                let listed = listed.split_once(' ')?.1;
                self = match found.names {
                    Some(has) => {
                        let with = if has { "with" } else { "without" };
                        let of = format!("the files {with} {} among {listed}", found.sought);
                        Self::of(self.kind, "Find", of)
                    }
                    None => Self {
                        with: vec![found.sought],
                        ..Self::of(Kind::Read, "Read", listed)
                    },
                };
            }
            _ if in_line(program, args).is_some() => {
                let language = Language::of(program)?;
                self.also += &format!(", through a {language:?} program");
            }
            // How it looks, and not what it is.
            "cut" | "sort" | "column" | "nl" | "tr" | "cat" | "fold" | "paste" | "rev" | "tac"
            | "strings" | "expand" | "fmt" => {}
            _ => return None,
        }
        Some(self)
    }

    pub fn said(&self) -> String {
        let what = match &self.part {
            Some(part) => format!("{}, {part}", self.of),
            None => self.of.clone(),
        };
        let has = self.with.join(" and ");
        let (lines, with) = match has.is_empty() {
            true => ("of".to_string(), String::new()),
            false => (format!("with {has} in"), format!(" with {has}")),
        };
        let mut out = match (&self.kind, self.count) {
            (Kind::Read, Count::None) if !has.is_empty() => format!("Search {what} for {has}"),
            (Kind::Read | Kind::List("lines"), Count::All) => {
                format!("Count the lines {lines} {what}")
            }
            (Kind::Read | Kind::List("lines"), Count::Each) => {
                format!("Count each line {lines} {what}")
            }
            (Kind::List(things), Count::All) if self.verb == "List" => {
                format!("Count the {things} in {what}{with}")
            }
            (Kind::List(_), Count::All) => format!("Count {what}{with}"),
            (_, Count::All) => format!("{} {what}, only how many lines{with}", self.verb),
            (Kind::Show, _) if !has.is_empty() => format!("{} {what}, lines{with}", self.verb),
            _ => format!("{} {what}{with}", self.verb),
        };
        out = out.trim().to_string();
        if !self.without.is_empty() {
            out += &format!(", without {}", self.without.join(" or "));
        }
        if self.count == Count::Each && !matches!(self.kind, Kind::Read | Kind::List("lines")) {
            out += ", each counted";
        }
        out + &self.also
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(super) enum Count {
    #[default]
    None,
    All,
    Each,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) enum Kind {
    /// The text of files.
    Read,
    /// Things with a name, by what they are called: files, commits.
    List(&'static str),
    /// Anything else that is shown.
    #[default]
    Show,
    /// Something is done, and nothing asked.
    Do,
    /// And it is done where no file here shows it: to another machine, a phone, a service,
    /// a database, or a process that was running.
    Act,
}

/// A command's arguments, where every option is one of `options`, as [`Given::read`] has
/// them, and every operand has a name.
pub(super) fn given<'a>(args: &'a [String], options: &str) -> Option<Given<'a>> {
    let given = Given::read(args, options);
    let named = given.operands.iter().all(|it| !is_run(it));
    (known(&given, options) && named).then_some(given)
}

/// Whether a word is what a command prints.
pub(super) fn is_run(word: &str) -> bool {
    word.contains("$(") || word.contains("<(") || word.contains('`')
}

/// Whether every option of a command is one of `options`.
pub(super) fn known(given: &Given, options: &str) -> bool {
    let (words, letters): (Vec<&str>, Vec<&str>) =
        options.split(' ').partition(|it| it.starts_with("--"));
    let letter = |(flag, _): &(char, &str)| {
        flag.is_ascii_digit() || letters.iter().any(|some| some.contains(*flag))
    };
    let word = |(name, value): &(&str, Option<&str>)| {
        words
            .iter()
            .any(|word| match word.strip_suffix(['=', '?']) {
                Some(word) => word == *name,
                None => word == name && value.is_none(),
            })
    };
    given.flags.iter().all(letter) && given.long.iter().all(word)
}
