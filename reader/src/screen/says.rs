//! What a program can print, from its arguments and what comes in on its pipe.
//!
//! Only what holds whatever the program meets: a kind of line left out would hand
//! those lines to a neighbour. Each entry is here for the calls it tells apart — a
//! month of them, with it and without.

use regex::Regex;

use super::{Errors, Kind, Lines, OF_A_KIND};
use crate::predict::sed;
use crate::shell_ops::{basename, innermost};

/// One word of a command: its value, where the text gives it, and a pattern of what
/// it looks like.
#[derive(Debug, Clone)]
pub(crate) struct Word {
    pub value: Option<String>,
    pub like: String,
    /// Its last part is not known and may run on over more lines.
    pub open: bool,
}

/// What stands for a word that is not known: no flag, file or pattern has it.
const UNKNOWN: char = '\0';

/// The pattern of what is not known.
pub(crate) const ANYTHING: &str = ".*";

/// What a command prints of what comes in on its pipe, `fed`, or of nothing.
pub(crate) fn says(words: &[Word], fed: Option<&Lines>) -> Lines {
    let value = |word: &Word| word.value.clone().unwrap_or_else(|| UNKNOWN.to_string());
    let values: Vec<String> = words.iter().map(value).collect();
    let argv = innermost(&values);
    let Some((program, args)) = argv.split_first() else {
        return Lines::none();
    };
    let (around, own) = words.split_at(words.len() - argv.len());
    // `xargs` gives the program operands nobody can see here.
    let hidden = around
        .iter()
        .any(|word| word.value.as_deref() == Some("xargs"));
    let said = match hidden || args.iter().any(|arg| arg == "--help") {
        true => None,
        false => known(basename(program), argv, &own[1..], fed),
    };
    let own = match basename(program) {
        "git" => Errors::of("fatal|error|warning|hint"),
        "grep" | "egrep" | "fgrep" => Errors::of("u?grep"),
        program => Errors::of(&regex::escape(program)),
    };
    let lines = match said {
        Some(lines) => lines.beside(own),
        None => Lines::any().beside(own.or_any()),
    };
    let mut around = around.iter().filter_map(|word| word.value.as_deref());
    match around.any(is_nix) {
        true => lines.beside(Errors::nix()),
        false => lines,
    }
}

/// Whether a word names a program that opens a shell of Nix's.
pub(crate) fn is_nix(word: &str) -> bool {
    matches!(basename(word), "nix" | "nix-shell")
}

/// A program's arguments, as `getopt` reads them.
pub(super) struct Given<'a> {
    /// Each letter given, with its value where it takes one.
    pub flags: Vec<(char, &'a str)>,
    /// Each word given, `--exclude=x`, with its value.
    pub long: Vec<(&'a str, Option<&'a str>)>,
    pub operands: Vec<&'a str>,
}

impl<'a> Given<'a> {
    /// `options` are those that are known, as `qn: --all --exclude= --color?`: a letter
    /// before `:` and a word before `=` take a value, one before `?` may have one.
    pub fn read(args: &'a [String], options: &str) -> Self {
        let (mut flags, mut long, mut operands) = (Vec::new(), Vec::new(), Vec::new());
        let mut args = args.iter().map(String::as_str);
        while let Some(arg) = args.next() {
            match arg.strip_prefix('-') {
                None | Some("") => operands.push(arg),
                Some("-") => operands.extend(args.by_ref()),
                Some(flag) if flag.starts_with('-') => long.push(match arg.split_once('=') {
                    Some((name, value)) => (name, Some(value)),
                    None if options.contains(&format!("{arg}=")) => (arg, args.next()),
                    None => (arg, None),
                }),
                Some(letters) => {
                    for (at, letter) in letters.char_indices() {
                        if !options.contains(&format!("{letter}:")) {
                            flags.push((letter, ""));
                            continue;
                        }
                        let joined = &letters[at + letter.len_utf8()..];
                        let value = match joined {
                            "" => args.next().unwrap_or_default(),
                            joined => joined,
                        };
                        flags.push((letter, value));
                        break;
                    }
                }
            }
        }
        Self {
            flags,
            long,
            operands,
        }
    }

    /// Whether any of these letters is given, or of these words.
    pub fn has(&self, any: &str) -> bool {
        let named = |long: &str| {
            any.split(' ')
                .any(|it| it.trim_end_matches(['=', '?']) == long)
        };
        match any.starts_with("--") {
            true => self.long.iter().any(|(long, _)| named(long)),
            false => self.flags.iter().any(|(flag, _)| any.contains(*flag)),
        }
    }

    pub fn value(&self, letter: char) -> Option<&'a str> {
        let of = |(flag, value): &(char, &'a str)| (*flag == letter).then_some(*value);
        self.flags.iter().find_map(of)
    }

    /// The values of `-f`, or of these words, in their order.
    pub fn values(&self, of: &str) -> Vec<&'a str> {
        let mut letter = of.chars().skip(1);
        let letter = letter.next().filter(|_| letter.next().is_none());
        let letters = self.flags.iter();
        let letters = letters.filter(|(flag, _)| letter == Some(*flag));
        let words = self.long.iter();
        let words = words.filter(|(long, _)| of.split(' ').any(|name| name == *long));
        letters
            .map(|(_, value)| *value)
            .chain(words.filter_map(|(_, value)| *value))
            .collect()
    }

    /// How many lines are asked for: `-n 5`, `-n5` or `-5`. Not `tail -n +5`.
    pub fn count(&self) -> Option<usize> {
        let digits = self.flags.iter().map(|(flag, _)| *flag);
        let digits: String = digits.filter(char::is_ascii_digit).collect();
        let count = self.value('n').unwrap_or(&digits);
        count.parse().ok().filter(|_| !count.starts_with('+'))
    }

    /// Whether what it reads is what comes in, or one file. A word the text does not
    /// give may be several.
    fn reads_one(files: &[&str]) -> bool {
        match files {
            [] => true,
            [file] => !file.contains(['*', '?', '[', UNKNOWN]),
            _ => false,
        }
    }
}

/// What `date` prints in a format.
fn dated(format: &str) -> String {
    let mut out = String::new();
    let mut chars = format.chars();
    while let Some(c) = chars.next() {
        match c {
            UNKNOWN => out += ".*",
            '%' => {
                out += match chars.next() {
                    Some('T') => r"\d\d:\d\d:\d\d",
                    Some('R') => r"\d\d:\d\d",
                    Some('F') => r"\d{4}-\d\d-\d\d",
                    Some('Y') => r"\d{4}",
                    Some('H' | 'M' | 'S' | 'd' | 'm' | 'y') => r"\d\d",
                    Some('s') => r"\d+",
                    _ => ".*",
                }
            }
            c => out += &regex::escape(c.encode_utf8(&mut [0; 4])),
        }
    }
    out
}

/// `None` for a program this does not know.
fn known(program: &str, argv: &[String], words: &[Word], fed: Option<&Lines>) -> Option<Lines> {
    let args = &argv[1..];
    let through = |files: &[&str]| match (files, fed) {
        ([], Some(fed)) => fed.clone(),
        _ => Lines::any(),
    };
    Some(match program {
        "echo" => echoed(args, words),
        "true" | "false" | ":" | "test" | "[" | "[[" | "sleep" | "wait" | "kill" | "read"
        | "unset" | "shift" | "exit" | "return" | "break" | "continue" => Lines::none(),
        "cd" if args != ["-"] => Lines::none(),
        // Without operands these list what they hold.
        "export" | "set" | "local" | "declare" | "trap" | "shopt" if !args.is_empty() => {
            Lines::none()
        }
        "mkdir" | "rmdir" | "cp" | "mv" | "rm" | "ln" | "touch" | "chmod" | "chown"
            if !Given::read(args, "").has("v") =>
        {
            Lines::none()
        }
        // These say little, and what they do say may be anything.
        "source" | "." | "scp" => Lines::almost_none(),
        "perl" if Given::read(args, "").has("i") => Lines::almost_none(),
        "cargo" if args == ["fmt"] => Lines::almost_none(),
        "date" => Lines::one(&match args.iter().find_map(|arg| arg.strip_prefix('+')) {
            Some(format) => dated(format),
            None => r".*\S.*".to_string(),
        }),
        "uptime" => Lines::one(r".*\b(?:up|load)\b.*"),
        "pwd" | "whoami" | "hostname" | "uname" | "nproc" | "mktemp" => Lines::one(r".*\S.*"),
        "head" | "tail" => {
            let given = Given::read(args, "n:c:");
            let count = given.count().or(given.flags.is_empty().then_some(10));
            match count.filter(|_| Given::reads_one(&given.operands)) {
                Some(count) => through(&given.operands).at_most(count),
                None => Lines::any(),
            }
        }
        "sed" => {
            let sed = sed::invocation(argv).ok()?;
            let files: Vec<&str> = sed.operands.iter().map(String::as_str).collect();
            match sed::most(&sed.scripts, sed.extended).filter(|_| Given::reads_one(&files)) {
                _ if sed.in_place => Lines::none(),
                Some(most) if sed.quiet => through(&files).at_most(most),
                None if sed.quiet => through(&files),
                _ if sed::keep_lines(&sed.scripts, sed.extended) => Lines {
                    kinds: None,
                    counting: false,
                    ..through(&files)
                },
                _ => Lines::any(),
            }
        }
        "wc" => match Given::read(args, "").operands.as_slice() {
            [] => Lines::one(r"\s*\d+(?:\s+\d+)*"),
            files => {
                let lines = Lines::of(Kind::begins(r"^\s*\d+(?:\s+\d+)*\s+\S"));
                match files.iter().all(|file| Given::reads_one(&[file])) {
                    true => lines.at_most(files.len() + usize::from(files.len() > 1)),
                    false => lines,
                }
            }
        },
        "cut" => cut(&Given::read(args, "c:d:f:"), through),
        "grep" | "egrep" | "fgrep" => {
            selected(program, &Given::read(args, "e:f:m:A:B:C:"), through)
        }
        "git" => git(&Given::read(args, "C:c:n:")),
        "ls" => match Given::read(args, "") {
            given if given.has("l") && !given.has("@") => {
                Lines::of(Kind::begins(r"^(?:total \d|[-dlbcps][-rwxsStT]{9}|.*:$|$)"))
            }
            _ => Lines::any(),
        },
        "cat" | "find" | "awk" | "sort" | "uniq" | "tr" | "tee" | "basename" | "dirname"
        | "seq" => Lines::any(),
        _ => return None,
    })
}

/// `echo`: one line, its words with a space between them.
fn echoed(args: &[String], words: &[Word]) -> Lines {
    let is_flag = |arg: &&String| matches!(arg.as_str(), "-n" | "-e" | "-E" | "-ne" | "-en");
    let flags = args.iter().take_while(is_flag).count();
    let given = args[..flags].concat();
    let words = &words[flags..];
    let open = words.iter().position(|word| word.open);
    let first = &words[..open.map_or(words.len(), |at| at + 1)];
    let like: Vec<&str> = first.iter().map(|word| word.like.as_str()).collect();
    let like = like.join(" ");
    // The space before a value goes where that is empty.
    let like = match like.strip_suffix(&format!(" {ANYTHING}")) {
        Some(label) => format!("{label}{ANYTHING}"),
        None => like,
    };
    match open {
        // A blank line after one that was left open only ends it.
        _ if like.is_empty() && !given.contains('n') => {
            Lines::of(Kind::begins(r"^\s*$")).at_most(1)
        }
        _ if given.contains(['n', 'e']) || like.contains('\n') => Lines::any(),
        None => Lines::one(&like),
        // What has a label is seldom longer than its line.
        Some(_) if like != ANYTHING => Lines::one(&like).beside(Errors::default().or_any()),
        Some(_) => Lines::any().at_least(1),
    }
}

/// `cut`: a line for each that comes in. How it begins stays while enough of it is
/// left.
fn cut(given: &Given, through: impl Fn(&[&str]) -> Lines) -> Lines {
    let width = given.value('c').and_then(|list| list.strip_prefix("1-"));
    let wide = width
        .and_then(|width| width.parse::<usize>().ok())
        .is_some_and(|width| width >= 40);
    let fed = through(&given.operands);
    let ends_there = |head: &Regex| head.as_str().ends_with('$');
    let beginning = |kind: &Kind| {
        Some(Kind {
            head: Some(kind.head.clone().filter(|head| wide && !ends_there(head))?),
            rest: None,
            cost: kind.cost,
        })
    };
    Lines {
        kinds: fed
            .kinds
            .as_ref()
            .and_then(|kinds| kinds.iter().map(beginning).collect()),
        ..fed
    }
}

/// `grep`: the lines its pattern selects, with what `-n` puts in front. A `ugrep`
/// may be running under the name, so only what both print is said.
fn selected(program: &str, given: &Given, through: impl Fn(&[&str]) -> Lines) -> Lines {
    let mut operands = given.operands.iter().copied();
    let pattern = given
        .value('e')
        .or_else(|| operands.next())
        .unwrap_or_default();
    let files: Vec<&str> = operands.collect();
    let about_files =
        |(name, _): &(&str, _)| name.starts_with("--include") || name.starts_with("--exclude");
    if given.has("q") {
        return Lines::none();
    }
    if given.has("lLzZHf") || !given.long.iter().all(about_files) {
        return Lines::any();
    }
    let one = !given.has("rR") && Given::reads_one(&files);
    if given.has("c") {
        return match one {
            true => Lines::one(r"\d+"),
            false => {
                let kind = Kind::begins(r"^.+:\d+$");
                Lines::of(kind).or(Lines::of(Kind::begins(r"^\d+$").seldom()))
            }
        };
    }
    let around = given.has("ABC0123456789");
    // Its path is in front where there are several, unless it is told not to.
    let bare = one || given.has("h");
    let numbered = match around {
        false => r"^(?<n>\d+):",
        true => r"^(?:(?<n>\d+)[:-]|--$)",
    };
    let head = match (given.has("n"), around) {
        (false, _) => None,
        (true, _) if bare => Some(numbered),
        (true, false) => Some(r"^(?<path>.+?):(?<n>\d+):"),
        (true, true) => Some(r"^(?:.+?[:-]\d+[:-]|--$)"),
    };
    // Without a number the path is not told from the line.
    let readable =
        (bare || head.is_some()) && !around && !given.has("voP") && !pattern.contains(UNKNOWN);
    let rest = match given.has("F") || program == "fgrep" {
        _ if !readable => None,
        true => {
            let case = if given.has("i") { "(?i)" } else { "" };
            Regex::new(&format!("{case}{}", regex::escape(pattern))).ok()
        }
        false => {
            let extended = given.has("E") || program == "egrep";
            sed::selector(pattern, extended, given.has("i")).ok()
        }
    };
    let fed = through(&files);
    let lines = match (head, rest) {
        // What it lets through keeps its kind.
        (None, _) if fed.kinds.is_some() && !given.has("o") => Lines {
            least: 0,
            ..fed.clone()
        },
        (None, None) => Lines::any(),
        (head, rest) => {
            let kind = |head: Option<&str>| Kind {
                head: head.map(super::regex),
                rest: rest.clone(),
                cost: OF_A_KIND,
            };
            let lines = Lines::of(kind(head));
            match head {
                // Of several only one may be there.
                Some(_) if !bare => lines.or(Lines::of(kind(Some(numbered)).seldom())),
                _ => lines,
            }
        }
    };
    // One given twice begins again.
    let once = files.len() < 2 || files.iter().all(|file| Given::reads_one(&[file]));
    let lines = Lines {
        counting: head.is_some() && (one || !bare) && once,
        most: fed.most.filter(|_| !around && !given.has("o")),
        ..lines
    };
    match given.value('m').and_then(|most| most.parse().ok()) {
        Some(most) if one && !around => lines.at_most(most),
        _ => lines,
    }
}

/// The `git` commands that print lines of a kind of their own.
fn git(given: &Given) -> Lines {
    match given.operands.first().copied() {
        Some("status") if given.has("s") || given.has("--short --porcelain") => {
            Lines::of(Kind::begins(r"^(?:##|[MADRCUT?!][ MADRCUT?!]| [MADRCUT]) "))
        }
        Some("add") if !given.has("vip") && given.long.is_empty() => Lines::almost_none(),
        // Not `commit`: its hooks speak.
        Some("push" | "fetch" | "pull" | "checkout" | "switch")
            if given.has("q") || given.has("--quiet") =>
        {
            Lines::almost_none()
        }
        Some("diff") if given.has("--stat") && !given.has("p") => Lines::of(Kind::begins(
            r"^ (?:.*\| +(?:\d+|Bin)\b|\d+ files? changed)",
        )),
        Some("log") => {
            let format = |(name, value): &(&str, Option<&str>)| match *name {
                "--format" | "--pretty" => value.map(commit_line),
                _ => None,
            };
            let head = match given.long.iter().find_map(format) {
                None if given.has("--oneline") => Some(r"^[0-9a-f]{7,40} ".to_string()),
                None => None,
                Some(head) => head,
            };
            let kept = |(name, _): &(&str, _)| {
                matches!(
                    *name,
                    "--oneline"
                        | "--format"
                        | "--pretty"
                        | "--date"
                        | "--no-merges"
                        | "--reverse"
                        | "--all"
                        | "--no-decorate"
                        | "--decorate"
                        | "--first-parent"
                        | "--since"
                        | "--until"
                        | "--author"
                        | "--grep"
                )
            };
            let plain = given.long.iter().all(kept) && !given.has("pLGc");
            let lines = match head.as_deref().filter(|_| plain) {
                None => return Lines::any(),
                Some("^") => Lines::any(),
                Some(head) => Lines::of(Kind::begins(head)),
            };
            match given.count() {
                Some(count) => lines.at_most(count),
                None => lines,
            }
        }
        _ => Lines::any(),
    }
}

/// How a commit begins in a `--format` that gives each a line. `None` for one that may
/// give it more.
fn commit_line(format: &str) -> Option<String> {
    let format = ["format:", "tformat:"]
        .iter()
        .find_map(|name| format.strip_prefix(name))
        .unwrap_or(format);
    let more = ["%b", "%B", "%n", "%N"];
    if !format.contains('%')
        || format.contains(UNKNOWN)
        || more.iter().any(|it| format.contains(it))
    {
        return None;
    }
    let id = format
        .strip_prefix("%h")
        .or_else(|| format.strip_prefix("%H"));
    let (head, rest) = match id {
        Some(rest) => ("[0-9a-f]{7,40}", rest),
        None => ("", format),
    };
    let literal = rest.split('%').next().unwrap_or_default();
    Some(format!("^{head}{}", regex::escape(literal)))
}

/// Whether nothing a Python program names prints. What it imports may, and so may
/// Python when it breaks off.
pub(crate) fn python_is_silent(source: &str) -> bool {
    const SPEAKERS: &[&str] = &[
        "print",
        "pprint",
        "stdout",
        "stderr",
        "input",
        "help",
        "exec",
        "eval",
        "exit",
        "quit",
        "SystemExit",
        "system",
        "subprocess",
        "main",
        "logging",
    ];
    use crate::syntax::python::lex::{Tok, lex};
    lex(source).is_ok_and(|tokens| {
        tokens.iter().all(|token| match &token.tok {
            Tok::Name(name) => !SPEAKERS.contains(&name.as_str()),
            // A call written inside an f-string.
            Tok::Str(text) if text.formatted => {
                !SPEAKERS.iter().any(|name| text.body.contains(name))
            }
            _ => true,
        })
    })
}
