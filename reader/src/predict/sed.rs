//! `sed`, where its regular expressions and Rust's mean the same thing.
//!
//! The script is parsed as sed parses it — commands split on newlines and `;`
//! outside a delimited pattern — and `s`, `p`, `d`, `q`, `a\` and `i\` are followed,
//! under a line-number, `$` or `/re/` address or a range of them. A basic regular expression is
//! translated, not copied: `\(`, `\)`, `\{`, `\}`, `\+` and `\?` are the
//! operators and the bare characters are literals, the reverse of Rust's, and
//! `-E` turns that around; inside a bracket expression a backslash is a
//! character, which Rust would read as an escape.
//!
//! **A match is the longest, by construction.** POSIX picks the leftmost
//! match and then the longest; Rust's engine picks the leftmost and then the
//! first its pattern reaches, so `\(a*\)\(ab\)*` on `aab` is `aab` to sed and
//! `aa` to Rust. So Rust is asked only questions both engines answer alike:
//! where a match can start, and whether a whole span matches. The leftmost
//! start is found, then the longest span from it that the anchored pattern
//! accepts. Alternation is refused, since the two also assign groups
//! differently under it.
//!
//! What has no counterpart — a backreference in the pattern, a word edge, an
//! empty pattern reusing the last, a pattern matching the empty string under
//! `g` (the two place such matches differently), a `w`, `e` or `M` flag,
//! any other command — is refused by name, never approximated. The
//! replacement is expanded by sed's rules: `&`, `\1`…`\9`, `\n`, `\t`.
//!
//! Lines are kept as sed keeps them: a final line without a newline stays
//! without one, which is GNU's behaviour; BSD's sed adds it, and the live check
//! is what says which ran.
//!
//! **Flags are read as the host's BSD sed reads them.** `-i` takes the next word
//! as its backup suffix, so the GNU spelling `sed -i 's/a/b/' f` makes the script
//! a suffix and `f` the script, and with no file left BSD refuses ("-i may not be
//! used with stdin") and writes nothing — [`Invocation::fails`].

use regex::{Regex, RegexBuilder};

/// Why a script is not followed, as the census names it after `sed `.
pub type Refused = String;

/// A line longer than this is not rewritten, nor tested by an address: finding
/// the longest match costs a pattern test per possible end.
const LONGEST_LINE: usize = 4096;

/// How `sed` was invoked: the scripts in order, whether `-E`, whether `-n`,
/// whether `-i` and the backup suffix it was given, if any.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Invocation {
    pub scripts: Vec<String>,
    pub extended: bool,
    pub quiet: bool,
    pub in_place: bool,
    pub suffix: Option<String>,
    /// Operands after the flags: the script when no `-e` gave one, then files.
    pub operands: Vec<String>,
}

/// Read `sed`'s flags as BSD's sed does: `-i ''` keeps no backup, and `-i.bak`
/// or `-i .bak` keeps the old text under that suffix. Anything else this does
/// not read is refused.
pub fn invocation(argv: &[String]) -> Result<Invocation, Refused> {
    let mut out = Invocation::default();
    let mut words = argv.iter().skip(1).peekable();
    while let Some(word) = words.next() {
        match word.as_str() {
            "--" => {
                out.operands.extend(words.map(String::clone));
                break;
            }
            "-E" | "-r" | "--regexp-extended" => out.extended = true,
            "-n" | "--quiet" | "--silent" => out.quiet = true,
            "--in-place" => out.in_place = true,
            "-i" => {
                out.in_place = true;
                out.suffix = suffix(words.next())?;
            }
            "-e" | "--expression" => match words.next() {
                Some(script) => out.scripts.push(script.clone()),
                None => return Err("-e".to_string()),
            },
            flag if flag.starts_with("--in-place=") => {
                out.in_place = true;
                out.suffix = Some(flag["--in-place=".len()..].to_string());
            }
            flag if flag.starts_with("--expression=") => {
                out.scripts.push(flag["--expression=".len()..].to_string());
            }
            flag if flag.starts_with('-') && flag.len() > 1 => {
                // Short flags may be joined: `-ne`, `-Ei`, `-i.bak`, `-es/a/b/`.
                let mut rest = flag[1..].chars();
                while let Some(c) = rest.next() {
                    match c {
                        'E' | 'r' => out.extended = true,
                        'n' => out.quiet = true,
                        'i' => {
                            out.in_place = true;
                            let joined: String = rest.by_ref().collect();
                            out.suffix = if joined.is_empty() {
                                suffix(words.next())?
                            } else {
                                Some(joined)
                            };
                        }
                        'e' => {
                            let script: String = rest.by_ref().collect();
                            if script.is_empty() {
                                match words.next() {
                                    Some(script) => out.scripts.push(script.clone()),
                                    None => return Err("-e".to_string()),
                                }
                            } else {
                                out.scripts.push(script);
                            }
                        }
                        other => return Err(format!("-{other}")),
                    }
                }
            }
            operand => out.operands.push(operand.to_string()),
        }
    }
    if out.scripts.is_empty() {
        if out.operands.is_empty() {
            return Err("no script".to_string());
        }
        out.scripts.push(out.operands.remove(0));
    }
    Ok(out)
}

/// The word `-i` took as its suffix: none when it was empty.
fn suffix(word: Option<&String>) -> Result<Option<String>, Refused> {
    match word {
        None => Err("-i".to_string()),
        Some(word) if word.is_empty() => Ok(None),
        Some(word) => Ok(Some(word.clone())),
    }
}

impl Invocation {
    /// What it prints for `text`.
    pub(super) fn over(&self, text: &str) -> Result<String, Refused> {
        apply(&self.scripts, self.extended, self.quiet, text)
    }

    /// Why BSD sed exits non-zero before writing anything, when it does: in
    /// place with no file to rewrite, which is what `sed -i 's/a/b/' f` leaves,
    /// or a script whose first address is empty, which a `$( )` that printed
    /// nothing leaves of `"$(…),+6p"`.
    pub fn fails(&self) -> Option<&'static str> {
        if self.in_place && self.operands.is_empty() {
            return Some("-i may not be used with stdin");
        }
        self.scripts
            .iter()
            .any(|script| script.trim_start().starts_with(','))
            .then_some("invalid command code ,")
    }
}

/// A sed pattern, matched the way sed matches it.
#[derive(Debug)]
pub(super) struct Matcher {
    /// The pattern without its anchors, for where a match can start.
    core: Regex,
    /// The same, anchored at both ends, for whether a span is a match.
    full: Regex,
    at_start: bool,
    at_end: bool,
    /// Whether it can match the empty string.
    empty: bool,
}

impl Matcher {
    /// Whether it can match the empty string.
    pub(super) fn matches_nothing(&self) -> bool {
        self.empty
    }

    /// The leftmost match starting at or after `from`, and the longest from
    /// there.
    pub(super) fn find(&self, text: &str, from: usize) -> Option<(usize, usize)> {
        let len = text.len();
        let boundaries = |range: std::ops::RangeInclusive<usize>| {
            range.filter(move |at| text.is_char_boundary(*at))
        };
        let starts: Vec<usize> = match (self.at_start, self.at_end) {
            (true, _) if from == 0 => vec![0],
            (true, _) => return None,
            // The leftmost start is the same under either rule.
            (false, false) => vec![self.core.find_at(text, from)?.start()],
            (false, true) => boundaries(from..=len).collect(),
        };
        for start in starts {
            let ends: Vec<usize> = if self.at_end {
                vec![len]
            } else {
                boundaries(start..=len).rev().collect()
            };
            for end in ends {
                if self.full.is_match(&text[start..end]) {
                    return Some((start, end));
                }
            }
        }
        None
    }

    pub(super) fn is_match(&self, text: &str) -> bool {
        self.find(text, 0).is_some()
    }

    /// `text[start..end]` matched, expanded through `template` onto `out`.
    fn expand(&self, text: &str, start: usize, end: usize, template: &str, out: &mut String) {
        self.full
            .captures(&text[start..end])
            .expect("a span the anchored pattern accepted")
            .expand(template, out);
    }
}

/// One address of a command.
#[derive(Debug)]
enum Address {
    Line(usize),
    Last,
    Matches(Matcher),
}

impl Address {
    fn matches(&self, line: usize, last: bool, text: &str) -> bool {
        match self {
            Address::Line(n) => *n == line,
            Address::Last => last,
            Address::Matches(matcher) => matcher.is_match(text),
        }
    }
}

/// The lines a command applies to: all, one address, or a range.
#[derive(Debug)]
struct Range {
    from: Option<Address>,
    to: Option<Address>,
    /// Inside a range, from the line `from` matched until `to` matches.
    active: bool,
}

/// One command of a script, with the lines it applies to.
#[derive(Debug)]
enum Step {
    Substitute(Substitute),
    /// `d`: the line is not printed, and the commands after it do not run.
    Delete(Range),
    /// `p`: the line is printed here, beside what is printed at the end.
    Print(Range),
    /// `q`: this line is the last.
    Quit(Range),
    /// `i\`: text printed before the line.
    Insert(Range, String),
    /// `a\`: text printed after the line, deleted or not.
    Append(Range, String),
}

/// `s`, with what it applies to and how.
#[derive(Debug)]
struct Substitute {
    range: Range,
    matcher: Matcher,
    template: String,
    /// Every match, or only the nth.
    which: Which,
    /// `p`: a line it changed is printed there and then.
    prints: bool,
}

#[derive(Debug, Clone, Copy)]
enum Which {
    First,
    All,
    Nth(usize),
}

/// Whether `scripts` print every line they read, and no other: they only change what is
/// in one.
pub(crate) fn keep_lines(scripts: &[String], extended: bool) -> bool {
    let within = |step: &Step| match step {
        Step::Substitute(it) => !it.prints && !it.template.contains('\n'),
        _ => false,
    };
    let mut steps = scripts.iter().map(|script| parse(script, extended));
    steps.all(|steps| steps.is_ok_and(|steps| steps.iter().all(within)))
}

/// What each `s` of plain characters finds and puts there: `None` where the script does
/// anything else.
pub(super) fn passages(argv: &[String]) -> Option<Vec<(String, String)>> {
    let it = invocation(argv).ok().filter(|it| !it.quiet)?;
    let mut out = Vec::new();
    for script in &it.scripts {
        for step in parse(script, it.extended).ok()? {
            let Step::Substitute(it) = step else {
                return None;
            };
            let anchored = it.prints || it.matcher.at_start || it.matcher.at_end;
            let found = super::made::plain(&it.matcher.core).filter(|_| !anchored)?;
            let which = Which::First;
            let put = Substitute { which, ..it }.run(&found).ok()??;
            out.push((found, put));
        }
    }
    Some(out)
}

/// How many lines `scripts` print at most under `-n`: those of their `p`s, where
/// each is of lines by number.
pub(crate) fn most(scripts: &[String], extended: bool) -> Option<usize> {
    let mut most = 0;
    for script in scripts {
        for step in parse(script, extended).ok()? {
            most += match step {
                Step::Substitute(substitute) if !substitute.prints => 0,
                Step::Delete(_) | Step::Quit(_) => 0,
                Step::Substitute(Substitute { range, .. }) | Step::Print(range) => range.width()?,
                Step::Insert(..) | Step::Append(..) => return None,
            };
        }
    }
    Some(most)
}

/// `scripts`, applied in order to each line of `text`, as `sed` prints it: with
/// `quiet`, only what they print themselves.
pub fn apply(
    scripts: &[String],
    extended: bool,
    quiet: bool,
    text: &str,
) -> Result<String, Refused> {
    let mut commands: Vec<Step> = Vec::new();
    for script in scripts {
        commands.extend(parse(script, extended)?);
    }
    let lines: Vec<&str> = text.split_inclusive('\n').collect();
    let mut out = String::with_capacity(text.len());
    for (at, line) in lines.iter().enumerate() {
        let number = at + 1;
        let last = at + 1 == lines.len();
        let (body, newline) = match line.strip_suffix('\n') {
            Some(body) => (body, true),
            None => (*line, false),
        };
        if body.len() > LONGEST_LINE {
            return Err("long line".to_string());
        }
        let mut space = body.to_string();
        let (mut appended, mut deleted, mut quit) = (String::new(), quiet, false);
        let print = |space: &str, out: &mut String| {
            if !newline && !quiet {
                return Err("p of a last line without a newline".to_string());
            }
            out.push_str(space);
            out.push_str(if newline { "\n" } else { "" });
            Ok(())
        };
        for command in &mut commands {
            match command {
                Step::Substitute(substitute) => {
                    if substitute.range.selects(number, last, &space)
                        && let Some(changed) = substitute.run(&space)?
                    {
                        space = changed;
                        if substitute.prints {
                            print(&space, &mut out)?;
                        }
                    }
                }
                Step::Delete(range) => {
                    if range.selects(number, last, &space) {
                        deleted = true;
                        break;
                    }
                }
                Step::Print(range) => {
                    if range.selects(number, last, &space) {
                        print(&space, &mut out)?;
                    }
                }
                Step::Quit(range) => {
                    if range.selects(number, last, &space) {
                        quit = true;
                        break;
                    }
                }
                Step::Insert(range, text) => {
                    if range.selects(number, last, &space) {
                        out.push_str(text);
                        out.push('\n');
                    }
                }
                Step::Append(range, text) => {
                    if range.selects(number, last, &space) {
                        appended.push_str(text);
                        appended.push('\n');
                    }
                }
            }
        }
        if !deleted {
            out.push_str(&space);
            if newline {
                out.push('\n');
            }
        }
        if !appended.is_empty() {
            // After a last line without a newline, BSD sed joins the text to
            // it and GNU sed does not: which one runs is the host's.
            if !newline && !deleted {
                return Err("a after a last line without a newline".to_string());
            }
            out.push_str(&appended);
        }
        if quit {
            break;
        }
    }
    Ok(out)
}

impl Range {
    /// How many lines it can hold, where that does not depend on them.
    fn width(&self) -> Option<usize> {
        match (&self.from, &self.to) {
            (Some(Address::Line(_) | Address::Last), None) => Some(1),
            (Some(Address::Line(from)), Some(Address::Line(to))) => {
                Some(to.saturating_sub(*from) + 1)
            }
            _ => None,
        }
    }

    /// Whether this line is addressed, keeping the range state as sed does.
    fn selects(&mut self, line: usize, last: bool, text: &str) -> bool {
        match (&self.from, &self.to) {
            (None, _) => true,
            (Some(from), None) => from.matches(line, last, text),
            (Some(from), Some(to)) => {
                if self.active {
                    // A numeric end already behind the range's start ends it at
                    // once, as sed does; otherwise the end line is included.
                    if match to {
                        Address::Line(n) => *n <= line,
                        other => other.matches(line, last, text),
                    } {
                        self.active = false;
                    }
                    true
                } else if from.matches(line, last, text) {
                    self.active = !matches!(to, Address::Line(n) if *n <= line);
                    true
                } else {
                    false
                }
            }
        }
    }
}

impl Substitute {
    /// The line changed; `None` where nothing in it is.
    fn run(&self, space: &str) -> Result<Option<String>, Refused> {
        let wanted = match self.which {
            Which::First => 1,
            Which::Nth(n) => n,
            Which::All => usize::MAX,
        };
        if !matches!(self.which, Which::First) && self.matcher.empty {
            return Err("empty match".to_string());
        }
        let mut out = String::with_capacity(space.len());
        let (mut from, mut seen, mut changed) = (0usize, 0usize, false);
        while let Some((start, end)) = self.matcher.find(space, from) {
            seen += 1;
            out.push_str(&space[from..start]);
            if matches!(self.which, Which::All) || seen == wanted {
                changed = true;
                self.matcher
                    .expand(space, start, end, &self.template, &mut out);
            } else {
                out.push_str(&space[start..end]);
            }
            from = end;
            if seen == wanted || end == space.len() {
                break;
            }
        }
        out.push_str(&space[from..]);
        Ok(changed.then_some(out))
    }
}

/// A script's commands, in order: `s`, `d`, `p`, `q`, and `a\` and `i\` with
/// their text on the next line, the form BSD and GNU sed both read.
fn parse(script: &str, extended: bool) -> Result<Vec<Step>, Refused> {
    let chars: Vec<char> = script.chars().collect();
    let mut at = 0;
    let mut out = Vec::new();
    while at < chars.len() {
        match chars[at] {
            ' ' | '\t' | '\n' | ';' => {
                at += 1;
                continue;
            }
            '#' => {
                while at < chars.len() && chars[at] != '\n' {
                    at += 1;
                }
                continue;
            }
            _ => {}
        }
        let from = address(&chars, &mut at, extended)?;
        let to = if from.is_some() && chars.get(at) == Some(&',') {
            at += 1;
            Some(address(&chars, &mut at, extended)?.ok_or_else(|| "address".to_string())?)
        } else {
            None
        };
        while chars.get(at).is_some_and(|c| *c == ' ') {
            at += 1;
        }
        let range = Range {
            from,
            to,
            active: false,
        };
        match chars.get(at) {
            Some('s') => {
                at += 1;
                out.push(Step::Substitute(substitute(
                    &chars, &mut at, range, extended,
                )?));
            }
            Some(command @ ('d' | 'p' | 'q')) => {
                at += 1;
                out.push(match command {
                    'd' => Step::Delete(range),
                    'p' => Step::Print(range),
                    _ => Step::Quit(range),
                });
            }
            Some(command @ ('a' | 'i')) => {
                let command = *command;
                at += 1;
                // `a\` and a newline, then the text to the end of that line.
                if chars.get(at) != Some(&'\\') || chars.get(at + 1) != Some(&'\n') {
                    return Err(format!("{command} text on its line"));
                }
                at += 2;
                let start = at;
                while at < chars.len() && chars[at] != '\n' {
                    at += 1;
                }
                let text: String = chars[start..at].iter().collect();
                // A backslash escapes, or continues the text: not followed.
                if text.contains('\\') {
                    return Err(format!("{command} text with a backslash"));
                }
                out.push(if command == 'a' {
                    Step::Append(range, text)
                } else {
                    Step::Insert(range, text)
                });
            }
            Some('!') => return Err("!".to_string()),
            Some(other) => return Err(other.to_string()),
            None => return Err("address".to_string()),
        }
    }
    Ok(out)
}

/// An address at `at`, if one is written there.
fn address(chars: &[char], at: &mut usize, extended: bool) -> Result<Option<Address>, Refused> {
    match chars.get(*at) {
        Some('$') => {
            *at += 1;
            Ok(Some(Address::Last))
        }
        Some(c) if c.is_ascii_digit() => {
            let start = *at;
            while chars.get(*at).is_some_and(char::is_ascii_digit) {
                *at += 1;
            }
            let n: usize = chars[start..*at]
                .iter()
                .collect::<String>()
                .parse()
                .map_err(|_| "address".to_string())?;
            if n == 0 {
                return Err("address 0".to_string());
            }
            if chars.get(*at) == Some(&'~') {
                return Err("address ~".to_string());
            }
            Ok(Some(Address::Line(n)))
        }
        Some('/') => {
            *at += 1;
            let pattern = delimited(chars, at, '/', Delimited::Pattern { extended })?;
            if chars.get(*at) == Some(&'I') {
                return Err("address I".to_string());
            }
            Ok(Some(Address::Matches(compile(
                &pattern,
                extended,
                false,
                Dialect::Sed,
            )?)))
        }
        Some('\\') => Err("address \\".to_string()),
        _ => Ok(None),
    }
}

/// What a delimited text is read as, which decides how `\delim` is spelled
/// back: the character itself, as a literal under the syntax in force.
#[derive(Clone, Copy)]
enum Delimited {
    Pattern { extended: bool },
    Replacement,
}

/// The text up to the next unescaped `delim`, with `\delim` read as the
/// delimiter itself and every other escape kept for the regex or template.
fn delimited(
    chars: &[char],
    at: &mut usize,
    delim: char,
    read_as: Delimited,
) -> Result<String, Refused> {
    let mut out = String::new();
    loop {
        match chars.get(*at) {
            None => return Err("unterminated".to_string()),
            Some(c) if *c == delim => {
                *at += 1;
                return Ok(out);
            }
            Some('\\') => match chars.get(*at + 1) {
                Some(c) if *c == delim => {
                    let escaped = match read_as {
                        Delimited::Pattern { extended } => {
                            ".*[]^$".contains(delim) || (extended && SWAPPED.contains(delim))
                        }
                        Delimited::Replacement => false,
                    };
                    if escaped {
                        out.push('\\');
                    }
                    out.push(delim);
                    *at += 2;
                }
                Some('\n') => {
                    out.push('\n');
                    *at += 2;
                }
                Some(c) => {
                    out.push('\\');
                    out.push(*c);
                    *at += 2;
                }
                None => return Err("unterminated".to_string()),
            },
            Some(c) => {
                out.push(*c);
                *at += 1;
            }
        }
    }
}

/// `s` after its letter: delimiter, pattern, replacement, flags.
fn substitute(
    chars: &[char],
    at: &mut usize,
    range: Range,
    extended: bool,
) -> Result<Substitute, Refused> {
    let delim = match chars.get(*at) {
        Some(c) if !matches!(c, '\\' | '\n') => *c,
        _ => return Err("s delimiter".to_string()),
    };
    *at += 1;
    let pattern = delimited(chars, at, delim, Delimited::Pattern { extended })?;
    let replacement = delimited(chars, at, delim, Delimited::Replacement)?;
    let mut which = Which::First;
    let (mut ignore_case, mut prints) = (false, false);
    loop {
        match chars.get(*at) {
            None | Some(';' | '\n') => break,
            Some('g') => which = Which::All,
            Some('p') => prints = true,
            Some('i' | 'I') => ignore_case = true,
            Some(c) if c.is_ascii_digit() => {
                let start = *at;
                while chars.get(*at).is_some_and(char::is_ascii_digit) {
                    *at += 1;
                }
                let n: usize = chars[start..*at]
                    .iter()
                    .collect::<String>()
                    .parse()
                    .map_err(|_| "s flag".to_string())?;
                if n == 0 {
                    return Err("s flag 0".to_string());
                }
                which = Which::Nth(n);
                continue;
            }
            Some(' ') => {}
            Some('}') => return Err("}".to_string()),
            Some(c) => return Err(format!("s flag {c}")),
        }
        *at += 1;
    }
    if pattern.is_empty() {
        return Err("empty pattern".to_string());
    }
    let matcher = compile(&pattern, extended, ignore_case, Dialect::Sed)?;
    let template = template(&replacement, matcher.full.captures_len() - 1)?;
    Ok(Substitute {
        range,
        matcher,
        template,
        which,
        prints,
    })
}

/// Whose pattern it is. `grep`'s is read by two programs, the shell's wrapped
/// `ugrep` and the system's own, and only what both read alike is followed.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Dialect {
    Sed,
    Grep,
    /// One alternative of a [`selector`]'s, whose groups may hold more.
    Select,
}

/// Whether a pattern matches a line anywhere. Which of its alternatives did is no
/// matter to a `grep` that prints whole lines, so `a|b` is followed here where
/// [`compile`], which must find the same span, refuses it.
pub(crate) fn selector(pattern: &str, extended: bool, ignore_case: bool) -> Result<Regex, Refused> {
    let mut parts = Vec::new();
    for alternative in alternatives(pattern, extended) {
        let (core, at_start, at_end) = translate(&alternative, extended, Dialect::Select)?;
        let hir = regex_syntax::Parser::new()
            .parse(&core)
            .map_err(|_| "pattern".to_string())?;
        if hir.properties().minimum_len() == Some(0) {
            return Err("a pattern that matches nothing".to_string());
        }
        let (start, end) = (
            if at_start { "^" } else { "" },
            if at_end { "$" } else { "" },
        );
        parts.push(format!("{start}(?:{core}){end}"));
    }
    RegexBuilder::new(&parts.join("|"))
        .case_insensitive(ignore_case)
        .build()
        .map_err(|_| "pattern".to_string())
}

/// A pattern split at every alternation in no group and no bracket: `|`, `(` and
/// `)` in extended syntax, the same behind a backslash in basic.
fn alternatives(pattern: &str, extended: bool) -> Vec<String> {
    let chars: Vec<char> = pattern.chars().collect();
    let mut out = vec![String::new()];
    let (mut at, mut depth) = (0, 0usize);
    while at < chars.len() {
        let escaped = chars[at] == '\\';
        let taken = if chars[at] == '[' {
            // A `]` first, or after a `^`, is a member; a class has its own.
            let mut end = at + 1;
            end += usize::from(chars.get(end) == Some(&'^'));
            end += usize::from(chars.get(end) == Some(&']'));
            while end < chars.len() && chars[end] != ']' {
                let class = chars[end] == '[' && chars.get(end + 1) == Some(&':');
                let closes = chars[end..].iter().position(|c| *c == ']');
                end += closes.filter(|_| class).unwrap_or(0) + 1;
            }
            end + 1 - at
        } else {
            1 + usize::from(escaped)
        };
        let token = &chars[at..(at + taken).min(chars.len())];
        at += taken;
        if escaped != extended {
            match token.last() {
                Some('|') if depth == 0 => {
                    out.push(String::new());
                    continue;
                }
                Some('(') => depth += 1,
                Some(')') => depth = depth.saturating_sub(1),
                _ => {}
            }
        }
        if let Some(last) = out.last_mut() {
            last.extend(token);
        }
    }
    out
}

/// A pattern as a [`Matcher`] that finds the same spans.
pub(super) fn compile(
    pattern: &str,
    extended: bool,
    ignore_case: bool,
    dialect: Dialect,
) -> Result<Matcher, Refused> {
    let (translated, at_start, at_end) = translate(pattern, extended, dialect)?;
    let hir = regex_syntax::Parser::new()
        .parse(&translated)
        .map_err(|_| "pattern".to_string())?;
    let build = |source: &str| {
        RegexBuilder::new(source)
            .case_insensitive(ignore_case)
            .dot_matches_new_line(true)
            .build()
            .map_err(|_| "pattern".to_string())
    };
    Ok(Matcher {
        core: build(&translated)?,
        full: build(&format!("\\A(?:{translated})\\z"))?,
        at_start,
        at_end,
        empty: hir.properties().minimum_len() == Some(0),
    })
}

/// The characters that are operators in extended syntax and literals in basic.
const SWAPPED: &str = "(){}+?|";

/// The pattern in Rust's syntax without its anchors, and whether it had one at
/// either end. An anchor anywhere else is refused: basic syntax makes it a
/// literal there and extended syntax an anchor, and neither is worth a rule.
fn translate(
    pattern: &str,
    extended: bool,
    dialect: Dialect,
) -> Result<(String, bool, bool), Refused> {
    // `ugrep` reads these three its own way: a newline escape matches every
    // line, a star with nothing before it is an error, and an anchor inside
    // the pattern stays an anchor.
    let both = dialect != Dialect::Sed;
    let chars: Vec<char> = pattern.chars().collect();
    let mut out = String::new();
    let mut at = 0;
    let at_start = chars.first() == Some(&'^');
    if at_start {
        at += 1;
    }
    let at_end = chars.len() > at
        && chars.last() == Some(&'$')
        && chars[..chars.len() - 1]
            .iter()
            .rev()
            .take_while(|c| **c == '\\')
            .count()
            % 2
            == 0;
    let stop = if at_end { chars.len() - 1 } else { chars.len() };
    // Where a `*` is a literal in basic syntax: at the start or after `\(`.
    let mut opens = true;
    while at < stop {
        let c = chars[at];
        at += 1;
        match c {
            '\\' => {
                let Some(next) = chars.get(at).copied().filter(|_| at < stop) else {
                    return Err("escape".to_string());
                };
                at += 1;
                match next {
                    '|' if !extended && dialect == Dialect::Select => {
                        if opens || at >= stop || chars[at..].starts_with(&['\\', ')']) {
                            return Err("an empty alternative".to_string());
                        }
                        out.push('|');
                        opens = true;
                        continue;
                    }
                    '|' if !extended => return Err("alternation".to_string()),
                    c if SWAPPED.contains(c) => {
                        if extended {
                            out.push('\\');
                            out.push(c);
                        } else {
                            out.push(c);
                        }
                        opens = c == '(';
                        continue;
                    }
                    '.' | '*' | '[' | ']' | '^' | '$' | '\\' | '/' | '-' => {
                        out.push('\\');
                        out.push(next);
                    }
                    'n' if both => return Err("escape \\n".to_string()),
                    'n' => out.push_str("\\n"),
                    't' => out.push_str("\\t"),
                    // GNU's literal ampersand, which Rust needs no escape for.
                    '&' => out.push('&'),
                    // A boundary is judged against a span, not the line.
                    'b' | 'B' => return Err("word boundary".to_string()),
                    // GNU's classes. The host's sed is BSD's, which reads `\s` as
                    // the letter s: `^\(\s*\)x` leaves "  x" alone.
                    's' | 'S' | 'w' | 'W' => return Err(format!("GNU class \\{next}")),
                    '1'..='9' => return Err("backreference".to_string()),
                    '<' | '>' | '`' | '\'' => return Err("word edge".to_string()),
                    other => return Err(format!("escape \\{other}")),
                }
            }
            '|' if extended && dialect == Dialect::Select => {
                if opens || matches!(chars.get(at), None | Some(')' | '|')) {
                    return Err("an empty alternative".to_string());
                }
                out.push('|');
                opens = true;
                continue;
            }
            '|' if extended => return Err("alternation".to_string()),
            c if SWAPPED.contains(c) => {
                if extended {
                    out.push(c);
                    opens = c == '(';
                    continue;
                }
                out.push('\\');
                out.push(c);
            }
            '*' if opens && !extended && both => return Err("leading star".to_string()),
            '*' if opens && !extended => out.push_str("\\*"),
            '^' if extended => return Err("anchor".to_string()),
            '$' if extended => return Err("anchor".to_string()),
            '^' | '$' if both => return Err("anchor".to_string()),
            '^' => out.push_str("\\^"),
            '$' => out.push_str("\\$"),
            '[' => {
                out.push('[');
                if chars.get(at) == Some(&'^') {
                    out.push('^');
                    at += 1;
                }
                // A `]` first is a member, not the end.
                if chars.get(at) == Some(&']') {
                    out.push_str("\\]");
                    at += 1;
                }
                loop {
                    let Some(member) = chars.get(at).copied() else {
                        return Err("bracket".to_string());
                    };
                    at += 1;
                    match member {
                        ']' => break,
                        '[' if chars.get(at) == Some(&':') => {
                            let Some(end) = chars[at..].iter().position(|c| *c == ']') else {
                                return Err("bracket".to_string());
                            };
                            let class: String = chars[at..at + end].iter().collect();
                            out.push('[');
                            out.push_str(&class);
                            out.push(']');
                            at += end + 1;
                        }
                        '[' if matches!(chars.get(at), Some('.' | '=')) => {
                            return Err("collating".to_string());
                        }
                        // A character to sed and an escape to Rust; GNU reads a
                        // few of them its own way, so none is guessed at.
                        '\\' => return Err("bracket escape".to_string()),
                        '[' | '&' | '~' => {
                            out.push('\\');
                            out.push(member);
                        }
                        other => out.push(other),
                    }
                }
                out.push(']');
                opens = false;
                continue;
            }
            other => out.push(other),
        }
        opens = false;
    }
    if at_end && at > stop {
        return Err("escape".to_string());
    }
    Ok((out, at_start, at_end))
}

/// A sed replacement as a Rust template: `&` is the match, `\N` a group,
/// `\n` and `\t` themselves, and a `$` is spelled `$$`.
fn template(replacement: &str, groups: usize) -> Result<String, Refused> {
    let mut out = String::new();
    let mut chars = replacement.chars();
    while let Some(c) = chars.next() {
        match c {
            '&' => out.push_str("${0}"),
            '$' => out.push_str("$$"),
            '\\' => match chars.next() {
                None => return Err("replacement".to_string()),
                Some('&') => out.push('&'),
                Some('n') => out.push('\n'),
                Some('t') => out.push('\t'),
                Some('\\') => out.push('\\'),
                Some(d @ '0'..='9') => {
                    let n = d.to_digit(10).expect("a digit") as usize;
                    if n > groups {
                        return Err("group".to_string());
                    }
                    out.push_str(&format!("${{{n}}}"));
                }
                Some('L' | 'U' | 'E' | 'l' | 'u') => return Err("case conversion".to_string()),
                Some(other) => out.push(other),
            },
            other => out.push(other),
        }
    }
    Ok(out)
}
