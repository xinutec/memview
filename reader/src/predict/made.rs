//! What a command makes of a file it is not shown.
//!
//! The file stands for the text it held, and its new text is steps over that one. They
//! are the same steps whatever language took them: `sed -i 's/a/b/g' f`, `perl -pi` and a
//! Python program that reads `f`, replaces and writes it back are each one replacement.
//! What the text comes to is not known, so the file is refused as not read, as it would
//! be without this. [`Described`] says what is done to it.

use std::rc::Rc;

use super::{Assumed, FRESH, perl, python_re, sed};
use crate::shell_ops::basename;

/// The most steps one on another: more than anybody reads, and the depth these walk to.
const MOST: u16 = 500;

/// A file changed by steps over a text this was not shown.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Described {
    pub path: String,
    pub text: Made,
    /// The unknown programs it takes to have left the file alone.
    pub assumed: Assumed,
}

/// A text, or a place in one.
#[derive(Debug, Clone)]
pub enum Made {
    /// What the file at this path held before the command.
    Old(String),
    Text(String),
    /// How many characters in.
    Place(i64),
    /// Shared, since a text used twice is made once; and how many led up to it.
    Step(Rc<Step>, u16),
}

/// One thing done to a text, and to what.
#[derive(Debug)]
pub enum Step {
    /// One after another.
    Join(Vec<Made>),
    /// A passage by another, wherever it is, or the first `most` times.
    Replace {
        of: Made,
        old: Made,
        new: Made,
        most: Option<usize>,
    },
    /// What a pattern finds by a template, both as Python's `re.sub` reads them; `most`
    /// of 0 is all.
    Pattern {
        of: Made,
        pattern: String,
        flags: i64,
        template: String,
        most: usize,
    },
    /// From one place to another, or from its start, or to its end.
    Cut {
        of: Made,
        from: Option<Made>,
        to: Option<Made>,
    },
    /// Where a passage is: the first after `from`, or the last.
    Find {
        of: Made,
        passage: Made,
        from: Option<Made>,
        last: bool,
    },
    Plus(Made, Made),
    Minus(Made, Made),
    /// Without these characters, or blanks, at its start or its end.
    Trim {
        of: Made,
        start: bool,
        end: bool,
        these: Option<String>,
    },
    /// A `sed` or `perl` program over each of its lines, as the command gives it.
    Script {
        of: Made,
        argv: Vec<String>,
    },
}

/// Two steps are the same only when they are one: telling more would walk all that led
/// up to them.
impl PartialEq for Made {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Old(mine), Self::Old(theirs)) | (Self::Text(mine), Self::Text(theirs)) => {
                mine == theirs
            }
            (Self::Place(mine), Self::Place(theirs)) => mine == theirs,
            (Self::Step(mine, _), Self::Step(theirs, _)) => Rc::ptr_eq(mine, theirs),
            _ => false,
        }
    }
}

impl Eq for Made {}

impl Step {
    /// What it is made from.
    fn from(&self) -> Vec<&Made> {
        match self {
            Self::Join(parts) => parts.iter().collect(),
            Self::Replace { of, old, new, .. } => vec![of, old, new],
            Self::Cut { of, from, to } => [Some(of), from.as_ref(), to.as_ref()]
                .into_iter()
                .flatten()
                .collect(),
            Self::Find {
                of, passage, from, ..
            } => [Some(of), Some(passage), from.as_ref()]
                .into_iter()
                .flatten()
                .collect(),
            Self::Plus(one, other) | Self::Minus(one, other) => vec![one, other],
            Self::Pattern { of, .. } | Self::Trim { of, .. } | Self::Script { of, .. } => {
                vec![of]
            }
        }
    }
}

impl Made {
    /// `None` past [`MOST`] of them.
    pub(super) fn step(step: Step) -> Option<Self> {
        let behind = step.from().into_iter().map(|made| match made {
            Self::Step(_, before) => *before,
            _ => 0,
        });
        let before = behind.max().unwrap_or(0) + 1;
        (before <= MOST).then(|| Self::Step(Rc::new(step), before))
    }

    pub(super) fn is_place(&self) -> bool {
        match self {
            Self::Place(_) => true,
            Self::Step(step, _) => {
                matches!(**step, Step::Find { .. } | Step::Plus(..) | Step::Minus(..))
            }
            Self::Old(_) | Self::Text(_) => false,
        }
    }

    /// This text and then another.
    pub(super) fn then(self, more: Self) -> Option<Self> {
        let parts = |made: Self| match made {
            Self::Step(step, before) => match &*step {
                Step::Join(parts) => parts.clone(),
                _ => vec![Self::Step(step, before)],
            },
            Self::Text(text) if text.is_empty() => Vec::new(),
            made => vec![made],
        };
        let mut out = parts(self);
        for part in parts(more) {
            match (out.last_mut(), part) {
                (Some(Self::Text(last)), Self::Text(text)) => last.push_str(&text),
                (_, part) => out.push(part),
            }
        }
        match out.len() {
            0 => Some(Self::Text(String::new())),
            1 => out.pop(),
            _ => Self::step(Step::Join(out)),
        }
    }
}

impl Described {
    /// The passages it puts in place of others, in order: what was there, empty for one that
    /// is added, and what is there then. `None` where the command does not say them all:
    /// one that a pattern finds, or that lies between two places.
    pub fn passages(&self) -> Option<Vec<(String, String)>> {
        let mut out = Vec::new();
        told(&self.text, &self.path, &mut out)?;
        // The name `mktemp` picked is random, and stands in no text.
        let random = |(old, new): &(String, String)| old.contains(FRESH) || new.contains(FRESH);
        (!out.is_empty() && !out.iter().any(random)).then_some(out)
    }
}

/// The characters a regular expression stands for, where they are all it is.
pub(super) fn plain(pattern: &regex::Regex) -> Option<String> {
    let hir = regex_syntax::parse(pattern.as_str()).ok()?;
    let regex_syntax::hir::HirKind::Literal(it) = hir.kind() else {
        return None;
    };
    let plain = String::from_utf8(it.0.to_vec()).ok()?;
    // One that takes capitals for small letters does not say so in its text.
    let turned = match plain.to_uppercase() {
        same if same == plain => plain.to_lowercase(),
        other => other,
    };
    (turned == plain || !pattern.is_match(&turned)).then_some(plain)
}

fn told(made: &Made, path: &str, out: &mut Vec<(String, String)>) -> Option<()> {
    let step = match made {
        Made::Step(step, _) => &**step,
        Made::Old(of) if of == path => return Some(()),
        _ => return None,
    };
    match step {
        Step::Replace {
            of,
            old: Made::Text(old),
            new: Made::Text(new),
            ..
        } => {
            told(of, path, out)?;
            out.push((old.clone(), new.clone()));
        }
        Step::Pattern {
            of,
            pattern,
            flags,
            template,
            ..
        } => {
            told(of, path, out)?;
            out.push(python_re::passage(pattern, *flags, template)?);
        }
        Step::Script { of, argv } => {
            told(of, path, out)?;
            out.extend(match basename(argv.first()?) {
                "perl" => perl::passages(argv)?,
                _ => sed::passages(argv)?,
            });
        }
        // Blanks at an end are no passage.
        Step::Trim { of, .. } => told(of, path, out)?,
        Step::Join(parts) => joined(parts, path, out)?,
        _ => return None,
    }
    Some(())
}

/// Texts around one that was there, or put into one at a place.
fn joined(parts: &[Made], path: &str, out: &mut Vec<(String, String)>) -> Option<()> {
    let text = |made: &Made| match made {
        Made::Text(text) => Some(text.clone()),
        _ => None,
    };
    let first = parts.iter().position(|part| text(part).is_none())?;
    let last = parts.iter().rposition(|part| text(part).is_none())?;
    let added: Option<String> = parts[first + 1..last.max(first + 1)]
        .iter()
        .map(text)
        .collect();
    if first == last {
        told(&parts[first], path, out)?;
    } else {
        let put = put_into(&parts[first], &added?, &parts[last], path, out)?;
        out.push(put);
    }
    let around = parts[..first].iter().chain(&parts[last + 1..]);
    out.extend(around.filter_map(text).map(|text| (String::new(), text)));
    Some(())
}

/// `s[:i] + added + s[i:]`, as the passage that `i` was found by with `added` beside it.
fn put_into(
    before: &Made,
    added: &str,
    after: &Made,
    path: &str,
    out: &mut Vec<(String, String)>,
) -> Option<(String, String)> {
    let cut = |made: &Made| match made {
        Made::Step(step, _) => match &**step {
            Step::Cut { of, from, to } => Some((of.clone(), from.clone(), to.clone())),
            _ => None,
        },
        _ => None,
    };
    let ((of, None, Some(at)), (same, Some(from), None)) = (cut(before)?, cut(after)?) else {
        return None;
    };
    if of != same || at != from {
        return None;
    }
    told(&of, path, out)?;
    let found = |place: &Made| match place {
        Made::Step(step, _) => match &**step {
            Step::Find {
                passage: Made::Text(passage),
                ..
            } => Some(passage.clone()),
            _ => None,
        },
        _ => None,
    };
    if let Some(passage) = found(&at) {
        return Some((passage.clone(), format!("{added}{passage}")));
    }
    // `i + len(passage)`: after it.
    let Made::Step(step, _) = &at else {
        return None;
    };
    let Step::Plus(start, Made::Place(length)) = &**step else {
        return None;
    };
    let passage = found(start).filter(|it| it.chars().count() as i64 == *length)?;
    Some((passage.clone(), format!("{passage}{added}")))
}
