//! Which command of a call printed which lines.
//!
//! A call returns one text for everything its script ran. [`crate::predict::acts`]
//! runs the script in its head and lists the commands whose output reached the
//! terminal, in order, each with what it can have printed: its text, where all it
//! depends on is known, and otherwise the kinds of line its program prints and how
//! many at most (`says.rs`). [`split`] reads the output as those one after another.
//!
//! **A boundary is sure when it can be in one place only, and likely when every
//! other place is clearly worse.** Commands told apart by neither stay together, with
//! the lines they printed between them: a wrong owner is worse than none.

mod says;
mod words;

pub(crate) use says::{ANYTHING, Word, is_nix, python_is_silent, says};
pub use words::{Cut, Phrase, Piece, Role};
pub(crate) use words::{
    Over, Stage, There, acted, checks, counts, elsewhere, holds, made, passing, past, quoted,
    together, told, whole, within,
};

use std::collections::VecDeque;
use std::ops::Range;

use regex::Regex;

use crate::outcome::Verdict;
use crate::shell::Reached;

/// One command of a script, as it ran: a pipeline, or a loop that was not run out.
#[derive(Debug, Clone)]
pub struct Act {
    /// As written, with what the text determines filled in.
    pub command: String,
    /// The machine it ran on, where that is another one.
    pub host: Option<String>,
    /// What it printed, where everything it depends on is known.
    pub text: Option<String>,
    /// What it can have printed, whatever it read.
    pub lines: Lines,
    pub reached: Reached,
    /// It stands after an `||`, for when the command before that fails.
    pub fallback: bool,
    /// Something runs beside it, so what it prints may be among the lines of others.
    pub beside: bool,
    /// The text in the script that it was given: a program, or what goes into a file.
    pub given: Option<String>,
    /// The file it only puts a text into, and the one it runs that the call wrote.
    pub(crate) made: Option<String>,
    pub(crate) runs: Option<String>,
    /// What it did, in words.
    pub phrase: Phrase,
}

impl Act {
    /// One that only serves others, unless told otherwise.
    pub(crate) fn of(command: String, lines: Lines) -> Self {
        Self {
            command,
            host: None,
            text: None,
            lines,
            reached: Reached::Always,
            fallback: false,
            beside: false,
            given: None,
            made: None,
            runs: None,
            phrase: Phrase::new(Role::Aside, ""),
        }
    }

    /// Whether it prints nothing, unless something goes wrong.
    pub fn is_silent(&self) -> bool {
        match &self.text {
            Some(text) => text.is_empty(),
            None => self.lines.is_silent(),
        }
    }
}

/// What a command can have printed: lines of a kind, and how many.
#[derive(Debug, Clone)]
pub struct Lines {
    /// `None` is any line at all.
    kinds: Option<Vec<Kind>>,
    /// How many it prints at least, when it runs, and at most.
    least: usize,
    most: Option<usize>,
    /// What can be among them that says something went wrong: of it and of the
    /// commands before it in its pipe, any number of lines.
    pub(crate) errors: Errors,
    /// The numbers in front of its lines go up: `grep -n` within a file.
    counting: bool,
}

/// What says that something went wrong, among a command's lines and in any number.
#[derive(Debug, Clone, Default)]
pub(crate) struct Errors {
    /// How such a line begins: `rm: a: No such file`.
    named: Vec<Regex>,
    /// It may break off with a traceback.
    python: bool,
    /// Any line may be one: a compiler's progress goes to the same place.
    pub(crate) any: bool,
}

impl Errors {
    /// What programs of these names, a pattern, say, and a shell of any it cannot
    /// run.
    pub(crate) fn of(programs: &str) -> Self {
        let own = format!(r"^(?:\S*/)?(?:{programs}|(?:ba|z)?sh(?::\d+)?): ");
        Self {
            named: vec![regex(&own)],
            python: programs.starts_with("python"),
            any: false,
        }
    }

    /// What Nix says about its own work, before it runs what it was asked to.
    pub(crate) fn nix() -> Self {
        let own = r#"^(?:warning: Git tree '|path ".+" does not contain a 'flake\.nix'|(?:building|copying path|unpacking) '|th(?:is|ese) .*(?:derivation|path)s? will be |  /nix/store/\S+$)"#;
        Self {
            named: vec![regex(own)],
            ..Self::default()
        }
    }

    /// These, or any other.
    pub(crate) fn or_any(self) -> Self {
        Self { any: true, ..self }
    }

    fn says(&self, line: &str) -> bool {
        self.named.iter().any(|own| own.is_match(line))
    }

    pub(crate) fn and(mut self, other: Self) -> Self {
        self.named.extend(other.named);
        self.python |= other.python;
        self.any |= other.any;
        self
    }
}

/// One kind of line: how it begins, what is somewhere in the rest, and what it costs
/// that a line is one.
#[derive(Debug, Clone)]
struct Kind {
    head: Option<Regex>,
    rest: Option<Regex>,
    cost: Cost,
}

impl Kind {
    /// A line known by how it begins.
    fn begins(pattern: &str) -> Self {
        Self {
            head: Some(regex(pattern)),
            rest: None,
            cost: OF_A_KIND,
        }
    }

    /// One the command prints too, but seldom.
    fn seldom(self) -> Self {
        Self { cost: ANY, ..self }
    }

    fn is(&self, line: &str) -> bool {
        let rest = match &self.head {
            None => line,
            Some(head) => match head.find(line) {
                Some(found) => &line[found.end()..],
                None => return false,
            },
        };
        self.rest.as_ref().is_none_or(|this| this.is_match(rest))
    }
}

fn regex(pattern: &str) -> Regex {
    Regex::new(pattern).unwrap_or_else(|why| panic!("{pattern:?}: {why}"))
}

impl Lines {
    /// Any lines, any number of them.
    pub(crate) fn any() -> Self {
        Self {
            kinds: None,
            least: 0,
            most: None,
            errors: Errors::default(),
            counting: false,
        }
    }

    pub(crate) fn none() -> Self {
        Self::any().at_most(0)
    }

    /// Nothing as a rule, and when it does say something it may be anything.
    pub(crate) fn almost_none() -> Self {
        Self::none().beside(Errors::default().or_any())
    }

    fn of(kind: Kind) -> Self {
        Self {
            kinds: Some(vec![kind]),
            ..Self::any()
        }
    }

    /// One line, in the pattern's words from end to end.
    fn one(pattern: &str) -> Self {
        Self::of(Kind::begins(&format!("^(?:{pattern})\\s*$"))).exactly(1)
    }

    fn exactly(self, count: usize) -> Self {
        Self {
            least: count,
            most: Some(count),
            ..self
        }
    }

    fn at_least(self, count: usize) -> Self {
        Self {
            least: count,
            ..self
        }
    }

    fn at_most(self, count: usize) -> Self {
        Self {
            least: self.least.min(count),
            most: Some(self.most.map_or(count, |most| most.min(count))),
            ..self
        }
    }

    /// Beside its own, what these say is wrong.
    pub(crate) fn beside(self, errors: Errors) -> Self {
        Self {
            errors: self.errors.and(errors),
            ..self
        }
    }

    /// Its lines with what it says is wrong among them, as `2>&1` leaves them.
    pub(crate) fn merged(mut self) -> Self {
        let kind = |head| Kind {
            head: Some(head),
            rest: None,
            cost: OF_A_KIND,
        };
        let errors = std::mem::take(&mut self.errors);
        match errors.named.as_slice() {
            _ if errors.any && self.is_silent() => Self::almost_none(),
            _ if errors.any => Self::any(),
            [] => self,
            _ => self.or(Self {
                kinds: Some(errors.named.into_iter().map(kind).collect()),
                ..Self::any()
            }),
        }
    }

    /// Lines of either, any number of them: what a loop prints that runs both.
    pub(crate) fn or(self, other: Self) -> Self {
        let kinds = match (self.is_silent(), other.is_silent()) {
            (true, true) => return self.beside(other.errors),
            (true, false) => other.kinds,
            (false, true) => self.kinds,
            (false, false) => self.kinds.zip(other.kinds).map(|(a, b)| [a, b].concat()),
        };
        let either = Self {
            kinds,
            errors: self.errors,
            ..Self::any()
        };
        either.beside(other.errors)
    }

    /// What `time` prints after what it timed: a blank line first, unless as POSIX has it.
    pub(crate) fn timed(posix: bool) -> Self {
        let lines = Self::of(Kind::begins(r"^(?:$|(?:real|user|sys)\s)"));
        Self {
            most: Some(if posix { 3 } else { 4 }),
            ..lines.exactly(3)
        }
    }

    pub(crate) fn is_silent(&self) -> bool {
        self.most == Some(0)
    }

    /// Whether it cannot have printed one line right after another: the numbers in
    /// front go back or stand still, or Python had broken off.
    fn parts(&self, before: &Line, line: &Line) -> bool {
        if self.errors.python && before.traceback && !line.traceback {
            return true;
        }
        let head = self
            .kinds
            .iter()
            .flatten()
            .find_map(|kind| kind.head.as_ref());
        let Some(head) = head.filter(|_| self.counting) else {
            return false;
        };
        let number = |line: &str| -> Option<(String, u64)> {
            let found = head.captures(line)?;
            let path = found.name("path").map_or("", |path| path.as_str());
            Some((path.to_string(), found.name("n")?.as_str().parse().ok()?))
        };
        match (number(before.text), number(line.text)) {
            (Some((a, before)), Some((b, after))) => a == b && after <= before,
            _ => false,
        }
    }

    /// Whether a line is one of its own, which count, and what it costs that it is of
    /// this command. `None` where it cannot be.
    fn takes(&self, line: &Line) -> Option<(bool, Cost)> {
        let (traceback, line) = (line.traceback, line.text);
        if traceback && self.errors.python || self.errors.says(line) {
            return Some((false, OF_A_KIND));
        }
        match &self.kinds {
            _ if self.is_silent() => {}
            None => return Some((true, ANY)),
            Some(kinds) => {
                let kinds = kinds.iter().filter(|kind| kind.is(line));
                if let Some(cost) = kinds.map(|kind| kind.cost).min() {
                    return Some((true, cost));
                }
            }
        }
        self.errors.any.then_some((false, WRONG))
    }
}

/// Some commands one after another, by their places among a script's, and the lines
/// they printed between them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Block {
    pub acts: Range<usize>,
    pub lines: Range<usize>,
    /// Whether they can have printed no others. Where not, these are the likely ones.
    pub sure: bool,
}

impl Block {
    /// The command at `act`, with nothing it printed.
    pub fn silent(act: usize) -> Self {
        Self {
            acts: act..act + 1,
            lines: 0..0,
            sure: true,
        }
    }
}

/// How unlikely a reading is: what each line would be, added up. [`NEVER`] cannot be.
type Cost = i64;
const NEVER: Cost = Cost::MAX / 4;

/// A line of a kind the command prints; one of a command that prints anything; and
/// one that says something is wrong.
const OF_A_KIND: Cost = 1;
const ANY: Cost = 4;
const WRONG: Cost = 9;
/// Fewer lines than a `head` or `tail` lets through, where those are [`FEW`] and mostly
/// all there: of ten they are half the time, of forty one time in five.
const SHORT: Cost = 3;
const FEW: usize = 4;
/// A command that did not run after all.
const SKIPPED: Cost = 6;
/// How much likelier a place must be than the next best to be told.
const CLEAR: Cost = 3;

/// Which of `acts` printed which of `lines`, in as many blocks as can be told
/// apart: in one, where nothing can. `ok` is how the call turned out.
pub fn split(acts: &[Act], lines: &[&str], ok: Option<bool>) -> Vec<Block> {
    // Those that ran at the same time are read as one that prints anything.
    let mut each: Vec<Range<usize>> = Vec::new();
    for (at, act) in acts.iter().enumerate() {
        match each.last_mut() {
            Some(last) if act.beside && acts[last.start].beside => last.end = at + 1,
            _ => each.push(at..at + 1),
        }
    }
    let anything = Lines::any();
    // One that says a line break may only have ended a line left open.
    let told = |text: &&str| text.is_empty() || !text.trim().is_empty();
    let read = |by_text: bool| -> Vec<Reading> {
        each.iter()
            .map(|some| match &acts[some.clone()] {
                [act] => Reading {
                    text: act
                        .text
                        .as_deref()
                        .filter(|text| by_text && told(text))
                        .map(in_lines),
                    lines: &act.lines,
                    // A call that failed may have been stopped anywhere.
                    ran: ok == Some(true) && Verdict::Ok.admits(act.reached),
                },
                _ => Reading {
                    text: None,
                    lines: &anything,
                    ran: false,
                },
            })
            .collect()
    };
    let printed = Line::all(lines);
    // What was computed is wrong where a file has changed since, and then nothing
    // fits; what a program prints is not.
    let ends = ends(&read(true), &printed).or_else(|| ends(&read(false), &printed));
    let ends = ends.unwrap_or_else(|| vec![None; each.len()]);
    let mut blocks = Vec::new();
    let (mut act, mut line, mut sure) = (0, 0, true);
    for (some, end) in each.iter().zip(ends) {
        let last = (some.end == acts.len()).then_some((lines.len(), true));
        let Some((end, known)) = last.or(end) else {
            continue;
        };
        blocks.push(Block {
            acts: act..some.end,
            lines: line..end.max(line),
            sure: sure && known,
        });
        (act, line, sure) = (some.end, end.max(line), known);
    }
    blocks
}

/// One line of the output.
#[derive(Clone, Copy)]
struct Line<'a> {
    text: &'a str,
    /// Whether it is of a traceback: from the line that begins it, over those
    /// indented under it, to the one that names the exception, or the last of several
    /// that led to one another.
    traceback: bool,
}

impl<'a> Line<'a> {
    fn all(lines: &[&'a str]) -> Vec<Self> {
        let mut inside = false;
        let line = |text: &&'a str| {
            let begins = text.starts_with("Traceback (most recent call last)");
            let traceback = inside || begins;
            inside = begins || inside && text.starts_with(' ');
            Self { text, traceback }
        };
        let mut all: Vec<Self> = lines.iter().map(line).collect();
        for at in 1..all.len() {
            let leads_on = [
                "During handling of the above",
                "The above exception was the",
            ];
            if leads_on.iter().any(|start| all[at].text.starts_with(start)) {
                let around = at - 1..(at + 2).min(lines.len());
                all[around]
                    .iter_mut()
                    .for_each(|line| line.traceback = true);
            }
        }
        all
    }
}

fn in_lines(text: &str) -> Vec<&str> {
    match text.strip_suffix('\n').unwrap_or(text) {
        "" if text.is_empty() => Vec::new(),
        text => text.split('\n').collect(),
    }
}

/// Where each command's lines end, and whether they can end nowhere else: `None`
/// for one that several places are as good for. `None` for the whole where the
/// commands cannot have printed this.
fn ends(acts: &[Reading], lines: &[Line]) -> Option<Vec<Option<(usize, bool)>>> {
    let mut start = vec![NEVER; lines.len() + 1];
    start[0] = 0;
    let mut forward = vec![start.clone()];
    for act in acts {
        forward.push(act.over(&forward[forward.len() - 1], lines, false));
    }
    if forward[acts.len()][lines.len()] >= NEVER {
        return None;
    }
    let turned: Vec<Line> = lines.iter().rev().copied().collect();
    let mut back = start;
    let mut ends = vec![None; acts.len()];
    for at in (0..acts.len()).rev() {
        // What each place costs, with the best there is on either side of it.
        let whole = |end: usize| forward[at + 1][end] + back[lines.len() - end];
        let places = (0..=lines.len()).map(|end| (whole(end), end));
        let mut places: Vec<(Cost, usize)> = places.filter(|(cost, _)| *cost < NEVER).collect();
        places.sort_unstable();
        ends[at] = match places.as_slice() {
            [] => None,
            [(_, end)] => Some((*end, true)),
            [(best, end), (next, _), ..] => (next - best >= CLEAR).then_some((*end, false)),
        };
        back = acts[at].over(&back, &turned, true);
    }
    Some(ends)
}

/// One command as the output is read against it.
struct Reading<'a> {
    text: Option<Vec<&'a str>>,
    lines: &'a Lines,
    /// Whether it surely ran, so that what it prints is surely there.
    ran: bool,
}

impl Reading<'_> {
    /// The least it costs to have read the output up to each line once this command
    /// is over, given `from`, what it cost before it. Or, with the output `turned`
    /// around, from the other end.
    fn over(&self, from: &[Cost], lines: &[Line], turned: bool) -> Vec<Cost> {
        let skipped = |cost: &Cost| (cost + SKIPPED).min(NEVER);
        let mut to = match self.ran {
            true => vec![NEVER; from.len()],
            false => from.iter().map(skipped).collect(),
        };
        match &self.text {
            Some(text) => self.word_for_word(text, from, lines, turned, &mut to),
            None => self.line_by_line(from, lines, turned, &mut to),
        }
        to
    }

    fn word_for_word(
        &self,
        text: &[&str],
        from: &[Cost],
        lines: &[Line],
        turned: bool,
        to: &mut [Cost],
    ) {
        let text: Vec<&str> = match turned {
            true => text.iter().rev().copied().collect(),
            false => text.to_vec(),
        };
        let is_blank = |line: &&&str| line.trim_end().is_empty();
        let blank = text.iter().take_while(is_blank).count();
        for at in (0..from.len()).filter(|at| from[*at] < NEVER) {
            // The tool takes blank lines off either end of the whole.
            for lost in 0..=if at == 0 { blank } else { 0 } {
                let (rest, there) = (&text[lost..], &lines[at..]);
                let same = there
                    .iter()
                    .zip(rest)
                    .take_while(|(line, text)| line.text.trim_end() == text.trim_end())
                    .count();
                let taken_off =
                    same == there.len() && rest[same..].iter().all(|line| is_blank(&line));
                if same == rest.len() || taken_off {
                    to[at + same] = to[at + same].min(from[at]);
                }
            }
        }
    }

    fn line_by_line(&self, from: &[Cost], lines: &[Line], turned: bool, to: &mut [Cost]) {
        let (least, most) = (if self.ran { self.lines.least } else { 0 }, self.lines.most);
        let short = match most {
            Some(most) if most > least && most <= FEW => SHORT,
            _ => 0,
        };
        // Its one line may be among the blank ones the tool takes off either end.
        let blank = Line {
            text: "",
            traceback: false,
        };
        let blank = least == 1 && self.lines.takes(&blank).is_some_and(|(own, _)| own);
        // Up to each line, how many count, and what they cost.
        let (mut counts, mut costs) = (vec![0usize; from.len()], vec![0; from.len()]);
        let value = |at: usize, costs: &[Cost]| from[at] - costs[at];
        // Where it can begin, the cheapest first: each later one is dearer than all after it.
        let mut begins: VecDeque<usize> = VecDeque::new();
        let (mut low, mut next) = (0, 0);
        for end in 0..from.len() {
            if end > 0 {
                let line = lines[end - 1];
                let taken = self.lines.takes(&line);
                let (own, cost) = taken.unwrap_or_default();
                counts[end] = counts[end - 1] + usize::from(own);
                costs[end] = costs[end - 1] + cost;
                let parts = end > 1
                    && match turned {
                        true => self.lines.parts(&line, &lines[end - 2]),
                        false => self.lines.parts(&lines[end - 2], &line),
                    };
                // It has not printed this line, or not after the one before it.
                low = match taken {
                    None => end,
                    Some(_) if parts => end - 1,
                    Some(_) => low,
                };
            }
            while most.is_some_and(|most| counts[end] - counts[low] > most) {
                low += 1;
            }
            // Every place that leaves it enough lines.
            while next <= end && counts[end] - counts[next] >= least {
                let dearer = |at: &usize| value(*at, &costs) >= value(next, &costs);
                while begins.back().is_some_and(dearer) {
                    begins.pop_back();
                }
                begins.push_back(next);
                next += 1;
            }
            while begins.front().is_some_and(|at| *at < low) {
                begins.pop_front();
            }
            let mut best = begins
                .front()
                .map_or(NEVER, |at| value(*at, &costs) + short);
            // Filled to the brim.
            if short > 0 && most.is_some_and(|most| counts[end] - counts[low] == most) {
                best = best.min(value(low, &costs));
            }
            if blank && end + 1 == from.len() {
                let anywhere = (low..=end).map(|at| value(at, &costs));
                best = anywhere.fold(best, Cost::min);
            } else if blank && low == 0 {
                best = best.min(value(0, &costs));
            }
            to[end] = to[end].min((best + costs[end]).min(NEVER));
        }
    }
}
