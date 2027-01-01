//! What a command will leave in the files it writes, predicted from its text and
//! the state it is given — see `docs/evaluator.md`, "Two settings, one
//! evaluator".
//!
//! A pure function. It opens nothing and runs nothing: the text of each file it
//! depends on is asked of a [`Sight`] when the command that needs it is reached.
//! From history nothing is shown, and only what the text alone determines is
//! predicted; before a live call the console answers from disk and keeps what
//! it showed, so the prediction can be made again.
//!
//! **Straight-line shell, in order.** Top-level commands run one after another,
//! and a write replaces or extends what the file held at that point. A `for`
//! over words the text spells out runs its body once per word; a brace group is
//! its commands; a subshell is the same with its `cd` and its variables kept
//! inside; each member of a pipeline is a subshell of its own, reading the pipe
//! as its stdin. A variable is known while the text bound it to a literal and
//! nothing since could have changed it, `$HOME` and `$PWD` are known, and a
//! prefix or suffix strip with a spelled-out pattern is computed. What this
//! cannot follow — a program whose output is not modelled, a branch,
//! a word with an expansion in it — yields no prediction for the files it writes,
//! and an [`Unfollowed`] that names why. A file it cannot follow is forgotten from
//! then on, so a later append to it is not guessed at either. A program that
//! writes files itself — `sed -i`, `cp`, `rm` — has them named by the shell
//! tables and refused, so no write it knows of goes unmentioned. One the tables
//! do not know may have written anything, and nothing known survives it — unless
//! it is assumed not to have: a second run makes that assumption, and each file
//! only it predicts is a [`Conditional`] naming the programs assumed. A
//! script handed to another shell — `bash -c`, `nix-shell --run` — is followed
//! in place.
//!
//! **The prediction assumes each command succeeds.** A write after `||` is only
//! sometimes made, and is not followed. Whether the call really went that way is
//! for the check after it to say. A test is a question, not a command that
//! might fail: one sight answers steers `&&`, `||` and `if` exactly, and after
//! one it cannot, what follows is only sometimes run. What a word runs as it
//! expands (`$( )`) runs before its command, followed as a subshell.

use std::collections::{BTreeMap, BTreeSet};

mod fetch;
mod made;
pub mod perl;
mod python;
mod python_re;
pub mod sed;
mod shown;
mod text;
mod told;

pub use made::{Described, Made, Step};
pub use shown::acts;

use crate::shell::Reached;
use crate::shell_files::files_of;
use crate::shell_ops::{
    GitOp, Op, basename, classify, innermost, looks_like_path, resolve, verb_kind,
};
use crate::syntax::ast::{
    AndOr, BinaryTest, Command, CommandKind, Connector, Glob, Heredoc, Item, Parameter,
    ParameterOp, Pipeline, Redirect, RedirectOp, RedirectTarget, Script, Segment, SegmentKind,
    Simple, TestExpr, Tilde, UnaryTest, Word,
};
use crate::syntax::embed::{Embedded, Program, Site, expand_body, python_of};
use crate::syntax::print::print_value;

/// What is known of the files a prediction may depend on, by absolute path:
/// `Some(text)`, or `None` for a file that does not exist. A path with no entry is
/// not known at all.
pub type Files = BTreeMap<String, Option<String>>;

/// What is known of directories, by absolute path: the names in one, in no
/// order, or `None` for one that does not exist.
pub type Dirs = BTreeMap<String, Option<Vec<String>>>;

/// What the evaluator may be shown, asked for when a command needs it. It reads
/// and never runs — `docs/evaluator.md`, "Sight". This crate has no
/// implementation that touches a disk: a [`Files`] answers from what it holds,
/// which is how history (nothing) and a test (a fixture) are shown.
pub trait Sight {
    /// `Some(Some(text))`, `Some(None)` for a file that does not exist, or `None`
    /// when the file cannot be shown.
    fn file(&self, path: &str) -> Option<Option<String>>;

    /// The names in a directory, in no order: `Some(None)` for one that does not
    /// exist, or `None` when it cannot be shown.
    fn dir(&self, _path: &str) -> Option<Option<Vec<String>>> {
        None
    }

    /// The directory with every symlink on the way to it followed, or `None`
    /// when that cannot be told and the path stands as it is spelled. Two
    /// spellings of one directory are one place: `~/Code/x` and the volume it
    /// links to.
    fn real_dir(&self, _dir: &str) -> Option<String> {
        None
    }

    /// Whether whoever asked has waited long enough: a program is then followed
    /// no further, and what it could write is refused.
    fn late(&self) -> bool {
        false
    }
}

impl Sight for Files {
    fn file(&self, path: &str) -> Option<Option<String>> {
        self.get(path).cloned()
    }
}

/// Directories by the path their symlinks lead to, as sight answered.
pub type Links = BTreeMap<String, String>;

/// Files and directories as they were shown: a replay's inputs, or a test's.
#[derive(Debug, Default, Clone)]
pub struct Shown {
    pub files: Files,
    pub dirs: Dirs,
    pub links: Links,
}

impl Sight for Shown {
    fn file(&self, path: &str) -> Option<Option<String>> {
        self.files.get(path).cloned()
    }

    fn dir(&self, path: &str) -> Option<Option<Vec<String>>> {
        self.dirs.get(path).cloned()
    }

    fn real_dir(&self, dir: &str) -> Option<String> {
        self.links.get(dir).cloned()
    }
}

/// A file as it will be after the command: its text, or `None` for a file the
/// command removes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Written {
    pub path: String,
    pub text: Option<String>,
}

/// A write this could not follow, and why. `path` is absent when the target
/// itself could not be named.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unfollowed {
    pub path: Option<String>,
    pub why: Why,
}

/// Why a write was not followed. **Each names what would have to be built** — the
/// census over these is the order the evaluator grows in.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum Why {
    /// A program whose output is not modelled, by name.
    Program(String),
    /// An option of a modelled program that is not: `echo -e`, `printf '%s'`.
    Option(String),
    /// A word or heredoc body whose value is not in the text.
    Expansion,
    /// A write that depends on a file's text, which was not given.
    NotRead,
    /// A file read that does not exist.
    Missing,
    /// A pipeline member reading the pipe, or a path two members both change.
    Pipeline,
    /// A write inside a branch, a `while`, a function, or a loop over words the
    /// text does not spell out.
    Compound,
    /// Only run when something before it failed: after `||`.
    Sometimes,
    /// Run in the background, so not in order.
    Background,
    /// A descriptor other than stdout into the file, whose text is not modelled.
    Descriptor,
    /// A relative path after a `cd` this could not follow.
    Directory,
    /// A Python construct the evaluator does not follow, by name.
    Python(String),
    /// A sed flag, command or pattern it does not follow, by name.
    Sed(String),
    /// A perl flag, statement or pattern it does not follow, by name.
    Perl(String),
    /// A file an undecided `if` left one of several texts, read for its text.
    Branches,
}

impl Why {
    /// The reason as the census names it; a program keeps its name, since which
    /// one is the worklist.
    pub fn census_name(&self) -> String {
        match self {
            Why::Program(program) => format!("program {program}"),
            Why::Option(option) => format!("option {option}"),
            Why::Python(construct) => format!("python {construct}"),
            Why::Sed(construct) => format!("sed {construct}"),
            Why::Perl(construct) => format!("perl {construct}"),
            Why::Branches => "one of several texts".to_string(),
            other => format!("{other:?}").to_lowercase(),
        }
    }
}

/// The unknown programs a conditional prediction assumes left its file alone,
/// by name, each once: those run before the file's last write, which may have
/// changed what that write read, and those run after it.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Assumed {
    pub before: Vec<String>,
    pub after: Vec<String>,
}

/// A file as it will be after the command, if the programs assumed did not
/// touch it. The after-look says whether they did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Conditional {
    pub written: Written,
    pub assumed: Assumed,
}

/// A file that will be one of these, each a text or `None` for absent: an
/// `if` this could not decide left it differently in each arm. Exact as a
/// set — every member comes from an arm the text has.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Alternatives {
    pub path: String,
    pub texts: Vec<Option<String>>,
}

/// What a command will write, and what it writes that could not be followed.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Prediction {
    /// In the order each file was first written.
    pub written: Vec<Written>,
    pub unfollowed: Vec<Unfollowed>,
    /// Files refused only because an unknown program ran, predicted as if it
    /// had left them alone.
    pub conditional: Vec<Conditional>,
    /// Files left one of several texts by an `if` this could not decide.
    pub alternatives: Vec<Alternatives>,
    /// Files refused only because their text was not shown, by what is done to it.
    pub described: Vec<Described>,
}

/// What `script`, run in `cwd`, will leave in the files it writes.
pub fn predict(script: &Script, cwd: &str, home: &str, sight: &dyn Sight) -> Prediction {
    let mut run = Run::new(cwd, home, sight, false);
    run.functions = defined_functions(&script.items);
    run.items(&script.items);
    let written = run.written();
    let alternatives = run.alternatives();
    run.unfollowed
        .retain(|u| !u.path.as_deref().is_some_and(fresh));
    if run.assumed.is_empty() {
        return Prediction {
            written,
            described: run.described(),
            unfollowed: run.unfollowed,
            conditional: Vec::new(),
            alternatives,
        };
    }
    let mut assuming = Run::new(cwd, home, sight, true);
    assuming.functions = defined_functions(&script.items);
    assuming.items(&script.items);
    let conditional = assuming
        .written()
        .into_iter()
        .filter(|file| !written.iter().any(|sure| sure.path == file.path))
        .map(|file| Conditional {
            assumed: assuming.assumed_of(&file.path),
            written: file,
        })
        .collect();
    Prediction {
        written,
        described: assuming.described(),
        unfollowed: run.unfollowed,
        conditional,
        alternatives,
    }
}

/// The files `script` changes, as far as its text alone says: each one followed to the end,
/// whether or not its new text could be told without the earlier one. A write refused for
/// any other reason is not among them, since what it names may be only what an unknown call
/// was handed.
pub fn changes(script: &Script, cwd: &str, home: &str) -> BTreeSet<String> {
    let found = predict(script, cwd, home, &Files::new());
    let followed = found.written.into_iter().map(|file| file.path);
    let unread = found
        .unfollowed
        .into_iter()
        .filter(|write| write.why == Why::NotRead)
        .filter_map(|write| write.path);
    let assuming = found.conditional.into_iter().map(|file| file.written.path);
    followed.chain(unread).chain(assuming).collect()
}

/// How many texts one file is kept as at most: what four undecided `if`s make of
/// it. Each one more may double them, and nobody reads that many diffs.
const MOST_TEXTS: usize = 16;

/// A file that is one of `members`: itself when they agree, unknown when one is
/// or when they are too many, and each distinct text or absence once otherwise.
fn one_of(members: Vec<Held>) -> Held {
    let mut distinct: Vec<Held> = Vec::new();
    for member in members {
        let flat = match member {
            Held::OneOf(inner) => inner,
            Held::Unknown => return Held::Unknown,
            held => vec![held],
        };
        for held in flat {
            if !distinct.contains(&held) {
                distinct.push(held);
            }
        }
    }
    let made = |held: &Held| matches!(held, Held::Made(_));
    match distinct.len() {
        1 => distinct.remove(0),
        _ if distinct.iter().any(made) => Held::Unknown,
        2..=MOST_TEXTS => Held::OneOf(distinct),
        _ => Held::Unknown,
    }
}

/// What a command's exit status is known to be.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Status {
    /// Decided: a test sight could answer, `true`, `false`.
    Known(bool),
    /// A command assumed to succeed, as the prediction assumes of every one.
    Assumed,
    /// A test this could not decide, or a list it could not follow.
    Unknown,
}

/// A file as the run has left it so far.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Held {
    Text(String),
    Absent,
    Unknown,
    /// As unknown, and what was made of the text nobody has shown.
    Made(Made),
    /// One of these, each a text or absent: an `if` this could not decide
    /// left it differently in each branch.
    OneOf(Vec<Held>),
}

impl Held {
    /// Whether a write of it was refused.
    fn is_refused(&self) -> bool {
        matches!(self, Self::Unknown | Self::Made(_))
    }
}

#[derive(Clone)]
struct Run<'a> {
    cwd: Option<String>,
    home: &'a str,
    sight: &'a dyn Sight,
    /// Variables the text bound to a literal, still known to hold it.
    vars: BTreeMap<String, Bound>,
    /// How many fresh paths `mktemp` has handed out, for [`FRESH`].
    fresh: usize,
    /// The functions the text defines anywhere. Calling one runs in this shell and
    /// may rebind any name; a program in its own process cannot.
    functions: BTreeSet<String>,
    /// Inside a pipeline member after the first: stdin is the pipe, carrying
    /// what the member before it printed, or why that is not known.
    pipe: Option<Result<String, Why>>,
    /// A pipeline member before the last: what it prints is kept in
    /// `printed`, for the next one's stdin.
    capture: bool,
    printed: Option<Result<String, Why>>,
    /// The command running now is prefixed `LC_ALL=C` or `LC_COLLATE=C`:
    /// `sort` orders by bytes.
    bytewise: bool,
    /// While a Python program the command gives runs: its `sys.argv`, where
    /// the shell passed it words it knows.
    python_argv: Option<Vec<String>>,
    /// An unconditional `exit` or `return` was reached: nothing after it runs.
    stopped: bool,
    /// Files this run has written or found out about, by path.
    now: BTreeMap<String, Held>,
    /// Paths written, in first-write order.
    order: Vec<String>,
    /// Paths whose given text was asked for and not there.
    asked: Vec<String>,
    /// Each directory asked of [`Sight::real_dir`], by its answer or itself.
    real_dirs: BTreeMap<String, String>,
    /// Directories whose contents this run changed wholesale, oldest first: to
    /// unknown (a formatter's directory) or to absent (`rm -r`). The newest one
    /// over a path decides what it holds.
    trees: Vec<(String, Held)>,
    unfollowed: Vec<Unfollowed>,
    /// Where a command's stdout goes when it redirects none of its own: the
    /// files a redirected group, subshell or loop around it opened. `None`
    /// outside one.
    sink: Option<Vec<String>>,
    /// Inside a `$( )` being expanded: what it has printed so far, or why
    /// that is not known.
    buffer: Option<Result<String, Why>>,
    /// What each `$( )` printed, by the node it is, as the command that holds
    /// it expanded it: a word's value is read from here.
    substituted: BTreeMap<usize, Result<String, Why>>,
    /// Whether an unknown program is assumed to leave every file alone.
    assume: bool,
    /// Counts writes and unknown programs, to put them in order.
    clock: usize,
    /// When each path was last written or removed.
    written_at: BTreeMap<String, usize>,
    /// Each unknown program run, and when.
    assumed: Vec<(usize, String)>,
    /// A directory was made or removed in a way the run does not track
    /// (`mkdir`, `os.makedirs`): no listing is known after it.
    listings_unknown: bool,
    /// An `exit` or `return` in a region not followed, which may have ended
    /// the shell there with success: what follows runs only sometimes.
    maybe_stopped: bool,
    /// What has reached the terminal, when that is asked for: [`acts`].
    screen: Option<shown::Screen>,
}

impl<'a> Run<'a> {
    fn new(cwd: &str, home: &'a str, sight: &'a dyn Sight, assume: bool) -> Self {
        Self {
            cwd: Some(cwd.to_string()),
            home,
            sight,
            vars: BTreeMap::new(),
            fresh: 0,
            functions: BTreeSet::new(),
            pipe: None,
            capture: false,
            printed: None,
            bytewise: false,
            python_argv: None,
            stopped: false,
            now: BTreeMap::new(),
            order: Vec::new(),
            asked: Vec::new(),
            real_dirs: BTreeMap::new(),
            trees: Vec::new(),
            unfollowed: Vec::new(),
            sink: None,
            buffer: None,
            substituted: BTreeMap::new(),
            assume,
            clock: 0,
            written_at: BTreeMap::new(),
            assumed: Vec::new(),
            listings_unknown: false,
            maybe_stopped: false,
            screen: None,
        }
    }

    /// The names in `dir` as this run has left it: what sight showed, with the
    /// files the run wrote there added and those it removed taken away.
    /// `Ok(None)` for a directory that does not exist; `Err` when the listing
    /// is not known — not shown, or changed in a way the run does not track.
    pub(super) fn listing(&mut self, dir: &str) -> Result<Option<Vec<String>>, Why> {
        let dir = &self.real_tree(dir);
        let covered = self.trees.iter().any(|(tree, _)| {
            dir == tree || (dir.starts_with(tree.as_str()) && dir[tree.len()..].starts_with('/'))
        });
        if self.listings_unknown || covered {
            return Err(Why::Python("listing".to_string()));
        }
        let Some(shown) = self.sight.dir(dir) else {
            return Err(Why::NotRead);
        };
        let under = format!("{dir}/");
        let mut names = shown;
        for (path, held) in &self.now {
            let Some(name) = path.strip_prefix(&under).filter(|name| !name.contains('/')) else {
                continue;
            };
            let listed = names.get_or_insert_with(Vec::new);
            match held {
                Held::Text(_) => {
                    if !listed.iter().any(|seen| seen == name) {
                        listed.push(name.to_string());
                    }
                }
                Held::Absent => listed.retain(|seen| seen != name),
                // There in every branch, whatever it holds.
                Held::OneOf(members) if members.iter().all(|m| matches!(m, Held::Text(_))) => {
                    if !listed.iter().any(|seen| seen == name) {
                        listed.push(name.to_string());
                    }
                }
                Held::Unknown | Held::Made(_) | Held::OneOf(_) => {
                    return Err(Why::Python("listing".to_string()));
                }
            }
        }
        Ok(names)
    }

    /// A directory made or removed without a file in it being followed.
    pub(super) fn listings_changed(&mut self) {
        self.listings_unknown = true;
    }

    /// The files written, as the run left them, in first-write order.
    fn written(&self) -> Vec<Written> {
        self.order
            .iter()
            .filter(|path| !fresh(path))
            .filter_map(|path| match self.now.get(path) {
                Some(Held::Text(text)) => Some(Written {
                    path: path.clone(),
                    text: Some(text.clone()),
                }),
                Some(Held::Absent) => Some(Written {
                    path: path.clone(),
                    text: None,
                }),
                _ => None,
            })
            .collect()
    }

    /// The files changed by steps over a text nobody has shown, in first-write order.
    fn described(&self) -> Vec<Described> {
        let made = |path: &String| match self.now.get(path)? {
            Held::Made(text) => Some(Described {
                path: path.clone(),
                text: text.clone(),
                assumed: self.assumed_of(path),
            }),
            _ => None,
        };
        self.order.iter().filter_map(made).collect()
    }

    /// The unknown programs run before the last write of `path`, and after it.
    fn assumed_of(&self, path: &str) -> Assumed {
        let at = self.written_at.get(path).copied().unwrap_or_default();
        let mut out = Assumed::default();
        for (when, program) in &self.assumed {
            let side = match *when < at {
                true => &mut out.before,
                false => &mut out.after,
            };
            if !side.contains(program) {
                side.push(program.clone());
            }
        }
        out
    }

    /// The files left one of several texts, in first-write order.
    fn alternatives(&self) -> Vec<Alternatives> {
        self.order
            .iter()
            .filter(|path| !fresh(path))
            .filter_map(|path| match self.now.get(path) {
                Some(Held::OneOf(members)) => Some(Alternatives {
                    path: path.clone(),
                    texts: members
                        .iter()
                        .map(|member| match member {
                            Held::Text(text) => Some(text.clone()),
                            _ => None,
                        })
                        .collect(),
                }),
                _ => None,
            })
            .collect()
    }

    /// `path` with the symlinks on the way to it followed, as sight tells it:
    /// what every file this run keeps is kept under, so two spellings of one
    /// place are one. Its last name stands as spelled — `rm` and `mv` act on a
    /// link itself, not on what it points to.
    pub(super) fn real(&mut self, path: &str) -> String {
        let Some((dir, name)) = path.rsplit_once('/').filter(|(dir, _)| !dir.is_empty()) else {
            return path.to_string();
        };
        if fresh(path) {
            return path.to_string();
        }
        let real = match self.real_dirs.get(dir) {
            Some(real) => real.clone(),
            None => {
                let real = self.sight.real_dir(dir).unwrap_or_else(|| dir.to_string());
                self.real_dirs.insert(dir.to_string(), real.clone());
                real
            }
        };
        format!("{real}/{name}")
    }

    /// A directory itself, by where its symlinks lead.
    fn real_tree(&mut self, dir: &str) -> String {
        let real = self.real(&format!("{dir}/."));
        real.strip_suffix("/.").unwrap_or(dir).to_string()
    }

    /// Stamps a write or removal of `path` with the time.
    fn touched(&mut self, path: &str) {
        let path = &self.real(path);
        self.clock += 1;
        self.written_at.insert(path.to_string(), self.clock);
    }

    /// A write to a path the text does not determine may have gone to any
    /// file: nothing known survives it.
    fn unnamed_write(&mut self, why: Why) {
        self.forget_everything(why.clone());
        self.unfollowed.push(Unfollowed { path: None, why });
    }

    /// A program the tables do not know, which may have written any file. Under
    /// the assumption it wrote none it was not told of, and only its name is
    /// kept: a path in its words or its environment (`OUT=/tmp/rows`), and
    /// everything under one, is refused either way, and so is a file the
    /// command removed before it. Found live: a test told its output file in
    /// an assignment, and a golden removed before its blessing run, were each
    /// assumed left alone.
    pub(super) fn unknown_program(&mut self, program: String, told: &[String], words: &[String]) {
        self.clock += 1;
        self.assumed.push((self.clock, program.clone()));
        // A function the text defines runs in this shell and may rebind any
        // name; a program runs in its own process and cannot.
        if self.functions.contains(&program) {
            self.vars.clear();
        }
        if self.assume {
            for path in told {
                self.forget_tree(path, Why::Program(program.clone()));
            }
            // Nor one the command removed before running it: clearing an
            // output is how a program is asked to write it again.
            let removed: Vec<String> = self
                .now
                .iter()
                .filter(|(_, held)| match held {
                    Held::Absent => true,
                    Held::OneOf(members) => members.contains(&Held::Absent),
                    _ => false,
                })
                .map(|(path, _)| path.clone())
                .chain(
                    self.trees
                        .iter()
                        .filter(|(_, held)| *held == Held::Absent)
                        .map(|(tree, _)| tree.clone()),
                )
                .collect();
            for path in removed {
                self.forget_tree(&path, Why::Program(program.clone()));
            }
            // Nor what a checker it carries would rewrite: `scripts/dev cargo
            // fmt` formats files it was never told the names of.
            self.carried_checkers(&program, words);
        } else {
            self.forget_everything(Why::Program(program));
        }
    }

    /// The files a checker among an unknown program's words may rewrite, as
    /// the shell tables read it, inside a quoted script too (`bash -c 'cargo
    /// fmt'`). After a `cd` in there, where it ran is not known.
    fn carried_checkers(&mut self, program: &str, words: &[String]) {
        let parts: Vec<String> = words
            .iter()
            .flat_map(|text| text.split_whitespace())
            .map(str::to_string)
            .collect();
        let why = || Why::Program(program.to_string());
        for (at, word) in parts.iter().enumerate() {
            if !matches!(verb_kind(basename(word)), Some("check" | "tree")) {
                continue;
            }
            let end = parts[at..]
                .iter()
                .position(|word| {
                    matches!(word.as_str(), "&&" | "||" | ";" | "|") || word.ends_with(';')
                })
                .map_or(parts.len(), |end| at + end);
            let Op::Write { paths } =
                classify(&parts[at..end], &[], self.cwd.as_deref(), self.home)
            else {
                continue;
            };
            if paths.is_empty() {
                continue;
            }
            if parts[..at].iter().any(|word| word == "cd") {
                self.forget_everything(why());
                return;
            }
            for path in paths {
                self.forget_tree(&path, why());
            }
        }
    }

    fn items(&mut self, items: &[Item]) {
        let last = items.iter().rposition(|item| matches!(item, Item::List(_)));
        for (at, item) in items.iter().enumerate() {
            if self.stopped {
                break;
            }
            if let Item::List(list) = item {
                // Only the last one's status is the whole's.
                self.given(Reached::Always, Some(at) == last, |run| {
                    if run.maybe_stopped {
                        run.forget_list(list, Why::Sometimes);
                    } else {
                        run.list(list);
                    }
                });
            }
        }
    }

    /// A list, each link run or skipped by the status before it: a test this
    /// can decide steers `&&` and `||` exactly; any other command is assumed
    /// to succeed, so what follows `||` after it is only sometimes run; and
    /// after a test it cannot decide, so is what follows either.
    fn list(&mut self, list: &AndOr) -> Status {
        // A background job is a child: its `cd` stays with it.
        if list.background {
            let cwd = self.cwd.clone();
            let before = self.seen();
            self.forget_list(list, Why::Background);
            self.left_running(before);
            self.cwd = cwd;
            return Status::Unknown;
        }
        let mut status = self.pipeline(&list.first);
        let mut given = Reached::Always;
        for (at, link) in list.rest.iter().enumerate() {
            let runs = match (link.connector, status) {
                (Connector::And, Status::Known(true) | Status::Assumed) => Some(true),
                (Connector::And, Status::Known(false)) | (Connector::Or, Status::Known(true)) => {
                    Some(false)
                }
                (Connector::Or, Status::Known(false)) => Some(true),
                (Connector::Or, Status::Assumed) | (_, Status::Unknown) => None,
            };
            let runs = if self.maybe_stopped { None } else { runs };
            if status == Status::Assumed {
                // With an `||` to come the list can succeed without this.
                let mut later = list.rest[at + 1..].iter();
                given = match later.any(|link| link.connector == Connector::Or) {
                    true => Reached::Sometimes,
                    false => Reached::OnSuccess,
                };
            }
            match runs {
                Some(true) => {
                    status = self.given(given, true, |run| run.pipeline(&link.pipeline));
                }
                // Skipped: the status stands.
                Some(false) => {}
                None => {
                    // A `cd` that only sometimes ran leaves the shell somewhere unknown.
                    let cwd = self.cwd.clone();
                    let before = self.seen();
                    self.forget_pipeline(&link.pipeline, Why::Sometimes);
                    if link.connector == Connector::Or {
                        self.fell_back(before);
                    }
                    if self.cwd != cwd {
                        self.cwd = None;
                    }
                    status = Status::Unknown;
                }
            }
        }
        status
    }

    /// A `case`: the arm its word selects, where the word is known; otherwise
    /// every arm, and no arm where none is sure to match, each from the state
    /// before and joined. `false`, with nothing done, for what it does not
    /// follow: an arm that falls through (`;&`, `;;&`), a pattern with more
    /// than `*` and `?`, arms that end the shell differently.
    fn case(&mut self, case: &crate::syntax::ast::Case) -> bool {
        use crate::syntax::ast::ArmEnd;
        let patterns: Option<Vec<Vec<Vec<Piece>>>> = case
            .arms
            .iter()
            .map(|arm| arm.patterns.iter().map(glob).collect())
            .collect();
        let Some(patterns) = patterns else {
            return false;
        };
        if case.arms.iter().any(|arm| arm.end != ArmEnd::Stop) {
            return false;
        }
        self.expansions([&case.word], None);
        if let Some(subject) = self.literal(&case.word) {
            let chosen = patterns
                .iter()
                .position(|arm| arm.iter().any(|pattern| matches(pattern, &subject)));
            if let Some(at) = chosen {
                self.items(&case.arms[at].body);
            }
            return true;
        }
        let before = self.clone();
        let mut worlds: Vec<Run<'a>> = Vec::new();
        for arm in &case.arms {
            *self = before.clone();
            self.items(&arm.body);
            worlds.push(self.clone());
        }
        // Where no arm is sure to match, the word may match none.
        let catches_all = patterns
            .iter()
            .flatten()
            .any(|pattern| matches!(pattern.as_slice(), [Piece::Any]));
        if !catches_all {
            worlds.push(before.clone());
        }
        let alike = worlds
            .windows(2)
            .all(|pair| pair[0].stopped == pair[1].stopped && pair[0].sink == pair[1].sink);
        let Some(first) = worlds.first().cloned().filter(|_| alike) else {
            *self = before;
            return false;
        };
        *self = first;
        for world in worlds.into_iter().skip(1) {
            self.join(world, &before, &Why::Compound);
        }
        true
    }

    /// Both arms of an `if` this cannot decide, each run from the state before
    /// it, and joined: a file they leave alike is that, one they leave
    /// differently is one of the texts. `false`, with nothing done, when the
    /// arms end the shell differently, which a join cannot hold.
    fn both(&mut self, then: &[Item], otherwise: Option<&[Item]>) -> bool {
        let before = self.clone();
        self.items(then);
        let taken = std::mem::replace(self, before.clone());
        if let Some(otherwise) = otherwise {
            self.items(otherwise);
        }
        if taken.stopped != self.stopped || taken.sink != self.sink {
            *self = before;
            return false;
        }
        self.join(taken, &before, &Why::Compound);
        true
    }

    /// Joins the run `other` took into this one, both from `before`; a file
    /// neither arm's text can be named for is refused for `why`.
    fn join(&mut self, mut other: Run<'a>, before: &Run<'a>, why: &Why) {
        self.either(other.screen.take(), before.seen());
        if self.cwd != other.cwd {
            self.cwd = None;
        }
        self.vars
            .retain(|name, value| other.vars.get(name) == Some(value));
        let paths: BTreeSet<String> = self.now.keys().chain(other.now.keys()).cloned().collect();
        let mut before = before.clone();
        for path in paths {
            // A path one arm left alone holds what it held before the `if`.
            let mut side = |run: &Run<'a>| match run.now.get(&path) {
                Some(held) => held.clone(),
                None => before.read(&path),
            };
            let (mine, theirs) = (side(self), side(&other));
            let held = one_of(vec![mine, theirs]);
            let refused = |run: &Run<'a>| run.now.get(&path).is_some_and(Held::is_refused);
            if held == Held::Unknown && !refused(self) && !refused(&other) {
                // Written in one arm, and not known before: neither text can
                // be named.
                self.unfollowed.push(Unfollowed {
                    path: Some(path.clone()),
                    why: why.clone(),
                });
            }
            self.now.insert(path, held);
        }
        for path in other.order {
            if !self.order.contains(&path) {
                self.order.push(path);
            }
        }
        for tree in other.trees {
            if !self.trees.contains(&tree) {
                self.trees.push(tree);
            }
        }
        for asked in other.asked {
            if !self.asked.contains(&asked) {
                self.asked.push(asked);
            }
        }
        for unfollowed in other.unfollowed {
            if !self.unfollowed.contains(&unfollowed) {
                self.unfollowed.push(unfollowed);
            }
        }
        self.clock = self.clock.max(other.clock);
        for (path, at) in other.written_at {
            let mine = self.written_at.entry(path).or_insert(at);
            *mine = (*mine).max(at);
        }
        for assumed in other.assumed {
            if !self.assumed.contains(&assumed) {
                self.assumed.push(assumed);
            }
        }
        self.listings_unknown |= other.listings_unknown;
        // Either arm may have ended the shell there.
        self.maybe_stopped |= other.maybe_stopped;
        // What the arms printed into a `$( )` around them: one of two texts,
        // which a word cannot hold.
        if self.buffer != other.buffer {
            self.buffer = Some(Err(why.clone()));
        }
    }

    /// The status of the last list in `items`, each run in turn.
    fn condition(&mut self, items: &[Item]) -> Status {
        let mut status = Status::Known(true);
        for item in items {
            if self.stopped {
                break;
            }
            if let Item::List(list) = item {
                status = self.given(Reached::Always, false, |run| run.list(list));
            }
        }
        status
    }

    /// What a command's status is known to be: a test decided by sight, or
    /// `true` and `false`; any other command is assumed to succeed.
    fn status(&mut self, command: &Command) -> Status {
        match &command.kind {
            CommandKind::Test(expr) => {
                self.expansions(test_operands(expr), None);
                self.test_expr(expr).map_or(Status::Unknown, Status::Known)
            }
            CommandKind::Simple(simple) if !simple.words.is_empty() => {
                let argv: Option<Vec<String>> =
                    simple.words.iter().map(|w| self.literal(w)).collect();
                let Some(argv) = argv else {
                    return match simple
                        .words
                        .first()
                        .and_then(|w| self.literal(w))
                        .as_deref()
                    {
                        Some("[" | "test") => Status::Unknown,
                        _ => Status::Assumed,
                    };
                };
                match argv[0].as_str() {
                    "true" | ":" => Status::Known(true),
                    "false" => Status::Known(false),
                    "[" if argv.last().map(String::as_str) == Some("]") => self
                        .test_words(&argv[1..argv.len() - 1])
                        .map_or(Status::Unknown, Status::Known),
                    "test" => self
                        .test_words(&argv[1..])
                        .map_or(Status::Unknown, Status::Known),
                    // Whether it selected a line is what `grep` answers, not
                    // whether it failed.
                    "grep" => match self.tool("grep", &argv[1..], &command.redirects) {
                        Ok(text::Printed {
                            selected: Some(selected),
                            ..
                        }) => Status::Known(selected),
                        _ => Status::Unknown,
                    },
                    "[" => Status::Unknown,
                    "sed" if sed::invocation(&argv).is_ok_and(|it| it.fails().is_some()) => {
                        Status::Known(false)
                    }
                    // In place over files it has just rewritten: BSD sed read
                    // each and followed its script, and has nothing left to
                    // fail on, so `sed -i '' … || sed -i …` stops at the first.
                    "sed"
                        if sed::invocation(&argv).is_ok_and(|it| {
                            let files = self.operand_files(&it.operands);
                            it.in_place
                                && !it.quiet
                                && !files.is_empty()
                                && files
                                    .iter()
                                    .all(|path| matches!(self.now.get(path), Some(Held::Text(_))))
                        }) =>
                    {
                        Status::Known(true)
                    }
                    "cp" | "mv" if self.lands_nowhere(&argv) => Status::Known(false),
                    // `git rm`, `mv`, `restore`: each refuses a path it cannot
                    // take — local changes, nothing matching — which the text
                    // does not show.
                    "git"
                        if matches!(
                            classify(&argv, &[], self.cwd.as_deref(), self.home),
                            Op::Git(GitOp::Alter { .. })
                        ) =>
                    {
                        Status::Unknown
                    }
                    _ => Status::Assumed,
                }
            }
            _ => Status::Assumed,
        }
    }

    /// `test` or `[ … ]` over its words: `None` when this cannot decide it.
    fn test_words(&mut self, words: &[String]) -> Option<bool> {
        match words {
            [] => Some(false),
            [bang, rest @ ..] if bang == "!" => self.test_words(rest).map(|b| !b),
            [one] => Some(!one.is_empty()),
            [op, operand] => match op.as_str() {
                "-n" => Some(!operand.is_empty()),
                "-z" => Some(operand.is_empty()),
                file if file.len() == 2 && file.starts_with('-') => {
                    self.file_test(file.chars().nth(1)?, operand)
                }
                _ => None,
            },
            [left, op, right] => match op.as_str() {
                "=" | "==" => Some(left == right),
                "!=" => Some(left != right),
                "-eq" | "-ne" | "-lt" | "-le" | "-gt" | "-ge" => {
                    let (a, b) = (
                        left.trim().parse::<i64>().ok()?,
                        right.trim().parse::<i64>().ok()?,
                    );
                    Some(match op.as_str() {
                        "-eq" => a == b,
                        "-ne" => a != b,
                        "-lt" => a < b,
                        "-le" => a <= b,
                        "-gt" => a > b,
                        _ => a >= b,
                    })
                }
                _ => None,
            },
            _ => None,
        }
    }

    /// `[[ … ]]`: `None` when this cannot decide it.
    fn test_expr(&mut self, expr: &TestExpr) -> Option<bool> {
        match expr {
            TestExpr::Not(inner) => self.test_expr(inner).map(|b| !b),
            // `&&` and `||` short-circuit: an undecided side that is not reached
            // does not matter.
            TestExpr::And(a, b) => match self.test_expr(a)? {
                false => Some(false),
                true => self.test_expr(b),
            },
            TestExpr::Or(a, b) => match self.test_expr(a)? {
                true => Some(true),
                false => self.test_expr(b),
            },
            TestExpr::Unary { op, operand } => {
                let operand = self.literal(operand)?;
                match op {
                    UnaryTest::NonEmpty => Some(!operand.is_empty()),
                    UnaryTest::Empty => Some(operand.is_empty()),
                    UnaryTest::File(letter) => self.file_test(*letter, &operand),
                    _ => None,
                }
            }
            // Only where the right side is literal text: an unquoted glob there
            // is a pattern, and such a word is not literal.
            TestExpr::Binary { op, left, right } => {
                let (left, right) = (self.literal(left)?, self.literal(right)?);
                match op {
                    BinaryTest::Equal => Some(left == right),
                    BinaryTest::NotEqual => Some(left != right),
                    _ => None,
                }
            }
        }
    }

    /// A file test as sight and this run show it: `-e`, `-f`, `-s`, `-d`. A
    /// permission, a link, or a file sight cannot show is not decided.
    fn file_test(&mut self, letter: char, operand: &str) -> Option<bool> {
        let path = self.resolve(operand)?;
        match letter {
            'f' | 'e' | 's' => match self.read(&path) {
                Held::Text(text) => Some(letter != 's' || !text.is_empty()),
                // Shown absent: nothing is there, a directory neither — sight
                // cannot show a directory as a file, and says so.
                Held::Absent => Some(false),
                // Decided only where every branch answers the same.
                Held::OneOf(members) => {
                    let answers: Vec<bool> = members
                        .iter()
                        .map(|m| match m {
                            Held::Text(text) => letter != 's' || !text.is_empty(),
                            _ => false,
                        })
                        .collect();
                    answers
                        .windows(2)
                        .all(|pair| pair[0] == pair[1])
                        .then(|| answers[0])
                }
                Held::Unknown | Held::Made(_) => None,
            },
            'd' => match self.listing(&path) {
                Ok(listed) => Some(listed.is_some()),
                Err(_) => None,
            },
            _ => None,
        }
    }

    /// Each member of a longer pipeline runs in a subshell of its own, all at
    /// once: it keeps its `cd` and bindings inside, sees the files as they
    /// were before the pipeline, and reads the pipe as its stdin. A path two
    /// members both change is left unknown, since their order is not. Found
    /// live: a heredoc edit followed by `2>&1 | grep` was refused whole.
    fn pipeline(&mut self, pipeline: &Pipeline) -> Status {
        let status = self.members(pipeline);
        match (pipeline.negated, status) {
            (false, status) => status,
            (true, Status::Known(b)) => Status::Known(!b),
            // A command assumed to succeed is not assumed to fail.
            (true, _) => Status::Unknown,
        }
    }

    fn members(&mut self, pipeline: &Pipeline) -> Status {
        let members = pipeline.commands.as_slice();
        if let [only] = members {
            self.alone(pipeline, only);
            return self.status(only);
        }
        // Only the last one's output reaches the terminal.
        let screen = self.screen.take();
        let (cwd, vars, outer, capture, stopped) = (
            self.cwd.clone(),
            self.vars.clone(),
            self.pipe.clone(),
            self.capture,
            self.stopped,
        );
        // Each member is a subshell: an exit in one ends only it.
        let maybe = self.maybe_stopped;
        // What the member before printed, fed to the next.
        let mut previous: Result<String, Why> = Err(Why::Pipeline);
        let mut status = Status::Assumed;
        let (base_now, base_trees) = (self.now.clone(), self.trees.clone());
        // Only the last member's stdout leaves the pipeline.
        let sink = self.sink.take();
        let mut buffer = self.buffer.take();
        let mut merged = base_now.clone();
        let mut merged_trees = base_trees.clone();
        let mut changed_by: BTreeMap<String, usize> = BTreeMap::new();
        for (at, member) in members.iter().enumerate() {
            self.now = base_now.clone();
            self.trees = base_trees.clone();
            let last = at + 1 == members.len();
            self.pipe = if at == 0 {
                outer.clone()
            } else {
                Some(previous.clone())
            };
            self.stopped = stopped;
            self.sink = if last { sink.clone() } else { None };
            if last {
                self.buffer = buffer.take();
            }
            // The last prints where the pipeline does, into one around it. What
            // a compound member prints is not followed, so only a simple
            // command's output is kept: never one nested inside another.
            self.capture = if last {
                capture
            } else {
                matches!(member.kind, CommandKind::Simple(_))
            } || screen.is_some();
            self.printed = None;
            self.command(member);
            if last {
                status = self.status(member);
                buffer = self.buffer.take();
            } else {
                // A compound member's output is not followed.
                previous = self.printed.take().unwrap_or(Err(Why::Compound));
            }
            self.cwd = cwd.clone();
            self.vars = vars.clone();
            for (path, held) in &self.now {
                if base_now.get(path) == Some(held) {
                    continue;
                }
                *changed_by.entry(path.clone()).or_insert(0) += 1;
                merged.insert(path.clone(), held.clone());
            }
            merged_trees.extend(self.trees.iter().skip(base_trees.len()).cloned());
        }
        self.pipe = outer;
        self.capture = capture;
        self.stopped = stopped;
        self.maybe_stopped = maybe;
        self.sink = sink;
        self.buffer = buffer;
        self.now = merged;
        self.trees = merged_trees;
        if screen.is_some() {
            self.screen = screen;
            let printed = self.printed.take();
            self.piped(pipeline, printed);
        }
        for (path, members) in changed_by {
            if members > 1 {
                self.now.insert(path.clone(), Held::Unknown);
                if base_now.get(&path).is_some_and(Held::is_refused) {
                    continue;
                }
                self.unfollowed.push(Unfollowed {
                    path: Some(path),
                    why: Why::Pipeline,
                });
            }
        }
        status
    }

    fn command(&mut self, command: &Command) {
        let compound = matches!(
            command.kind,
            CommandKind::Group(_) | CommandKind::Subshell(_) | CommandKind::For(_)
        );
        if compound && !command.redirects.is_empty() && self.redirected(command) {
            return;
        }
        match &command.kind {
            CommandKind::Simple(simple) => self.simple(command, simple),
            CommandKind::Case(case) if command.redirects.is_empty() && self.case(case) => {}
            // An `if` whose condition this can decide runs that branch. Its
            // condition is not assumed to succeed: that is what it asks.
            CommandKind::If(branch) if command.redirects.is_empty() => {
                match self.condition(&branch.condition) {
                    Status::Known(true) => self.items(&branch.then),
                    Status::Known(false) => {
                        if let Some(otherwise) = &branch.otherwise {
                            self.items(otherwise);
                        }
                    }
                    Status::Assumed | Status::Unknown
                        if self.both(&branch.then, branch.otherwise.as_deref()) => {}
                    Status::Assumed | Status::Unknown => {
                        let cwd = self.cwd.clone();
                        let arms = std::iter::once(&branch.then).chain(branch.otherwise.as_ref());
                        for arm in arms {
                            for item in arm {
                                if let Item::List(list) = item {
                                    self.forget_list(list, Why::Compound);
                                }
                            }
                        }
                        if self.cwd != cwd {
                            self.cwd = None;
                        }
                    }
                }
            }
            // A group is its commands; a subshell the same, with its `cd` and
            // its bindings kept inside.
            CommandKind::Group(items) if command.redirects.is_empty() => self.items(items),
            CommandKind::Subshell(items) if command.redirects.is_empty() => {
                let (cwd, vars, stopped) = (self.cwd.clone(), self.vars.clone(), self.stopped);
                let maybe = self.maybe_stopped;
                self.items(items);
                self.cwd = cwd;
                self.vars = vars;
                self.stopped = stopped;
                // Its exit ends only it.
                self.maybe_stopped = maybe;
            }
            // A loop over words the text spells out runs its body once per word,
            // the variable bound to each; it stays bound to the last, as bash
            // leaves it.
            CommandKind::For(it) if !it.select && command.redirects.is_empty() => {
                self.expansions(&it.words, None);
                let values: Option<Vec<String>> =
                    it.words.iter().map(|w| self.literal(w)).collect();
                match values {
                    Some(values) if !controls_flow(&it.body) => {
                        let last = values.len();
                        for (at, value) in values.into_iter().enumerate() {
                            self.vars.insert(it.name.clone(), Bound::To(value));
                            self.given(Reached::Always, at + 1 == last, |run| run.items(&it.body));
                        }
                    }
                    _ => {
                        self.forget_command(command, Why::Compound);
                        if moves(command) {
                            self.cwd = None;
                        }
                    }
                }
            }
            _ => {
                let cwd = self.cwd.clone();
                self.forget_command(command, Why::Compound);
                // A subshell keeps its `cd`; a compound in this shell moves it
                // somewhere this did not follow.
                if matches!(command.kind, CommandKind::Subshell(_)) {
                    self.cwd = cwd;
                } else if moves(command) {
                    self.cwd = None;
                }
            }
        }
    }

    /// `{ …; } > f`, `( … ) >> f`, `for …; done > f`: the file is opened once,
    /// and what each command inside prints without a redirect of its own is
    /// appended to it. `false` when a redirect is not an output this follows —
    /// input into the group — and nothing was done.
    fn redirected(&mut self, command: &Command) -> bool {
        let outputs_only = command.redirects.iter().all(|redirect| {
            !matches!(
                redirect.op,
                RedirectOp::Read
                    | RedirectOp::ReadWrite
                    | RedirectOp::DupIn
                    | RedirectOp::Here
                    | RedirectOp::HereDash
                    | RedirectOp::HereString
            )
        });
        if !outputs_only {
            return false;
        }
        self.expansions(redirect_words(&command.redirects), None);
        let mut opened = Vec::new();
        for target in self.outputs(&command.redirects).unwrap_or_default() {
            match target {
                Target::File { path, append } => {
                    self.write(&path, append, Ok(String::new()));
                    opened.push(path);
                }
                Target::Unnamed(why) => self.unnamed_write(why),
                // What goes to stderr is not modelled.
                Target::Other(path) => self.write(&path, false, Err(Why::Descriptor)),
            }
        }
        // A stdout redirect replaces where the body prints, even to a file this
        // does not keep (`> /dev/null`); a stderr one leaves it.
        let sink = if prints_to_redirect(&command.redirects) {
            Some(opened)
        } else {
            self.sink.clone()
        };
        let outer = std::mem::replace(&mut self.sink, sink);
        let capture = std::mem::replace(&mut self.capture, false);
        // Printing into its own files, a stdout redirect prints nothing out.
        let buffer = if prints_to_redirect(&command.redirects) {
            self.buffer.take()
        } else {
            None
        };
        let bare = Command {
            redirects: Vec::new(),
            ..command.clone()
        };
        self.command(&bare);
        self.sink = outer;
        self.capture = capture;
        if let Some(buffer) = buffer {
            self.buffer = Some(buffer);
        }
        true
    }

    /// What expanding `words` runs, left to right, before the command itself:
    /// a `$( )` written plainly runs in a subshell, followed here (its output
    /// is the word's, not a file's) or, with `why`, forgotten. One inside a
    /// parameter's operand runs only when the parameter says, and `<( )` runs
    /// beside the command: what either runs is forgotten.
    fn expansions<'w>(&mut self, words: impl IntoIterator<Item = &'w Word>, why: Option<&Why>) {
        for word in words {
            for segment in &word.segments {
                match &segment.kind {
                    SegmentKind::Substitution(substitution) => {
                        let printed = self.off_screen(|run| match why {
                            None => run.captured(&substitution.items),
                            Some(why) => {
                                run.subshell(&substitution.items, Some(why));
                                Err(why.clone())
                            }
                        });
                        self.substituted.insert(node(substitution), printed);
                    }
                    SegmentKind::ProcessSubstitution(_) => {
                        self.forget_within(segment, why.cloned().unwrap_or(Why::Background));
                    }
                    _ => self.forget_within(segment, why.cloned().unwrap_or(Why::Sometimes)),
                }
            }
        }
    }

    /// Items run in a subshell: followed, or with `why` forgotten; its `cd`,
    /// bindings and `exit` stay inside, and what it prints is not a file's.
    fn subshell(&mut self, items: &[Item], why: Option<&Why>) {
        let (cwd, vars, stopped) = (self.cwd.clone(), self.vars.clone(), self.stopped);
        let maybe = self.maybe_stopped;
        let sink = self.sink.take();
        let capture = std::mem::replace(&mut self.capture, false);
        match why {
            None => self.items(items),
            Some(why) => {
                for item in items {
                    if let Item::List(list) = item {
                        self.forget_list(list, why.clone());
                    }
                }
            }
        }
        self.cwd = cwd;
        self.vars = vars;
        self.stopped = stopped;
        self.maybe_stopped = maybe;
        self.sink = sink;
        self.capture = capture;
    }

    /// A `$( )` run as its subshell, and what it printed.
    fn captured(&mut self, items: &[Item]) -> Result<String, Why> {
        let outer = self.buffer.replace(Ok(String::new()));
        self.subshell(items, None);
        let printed = std::mem::replace(&mut self.buffer, outer);
        printed.unwrap_or(Err(Why::Expansion))
    }

    /// Every command held inside one part of a word, forgotten for `why`.
    fn forget_within(&mut self, segment: &Segment, why: Why) {
        let mut inside = Vec::new();
        crate::syntax::visit::segment_commands(segment, &mut |command| inside.push(command));
        if inside.is_empty() {
            return;
        }
        let (cwd, vars) = (self.cwd.clone(), self.vars.clone());
        let sink = self.sink.take();
        // The walk reaches every command, inner ones too: each is forgotten
        // once, without its bodies.
        self.off_screen(|run| {
            for command in inside {
                run.forget_command_with(command, why.clone(), false);
            }
        });
        self.cwd = cwd;
        self.vars = vars;
        self.sink = sink;
    }

    /// Appends what a command prints to the files a redirect around it opened.
    fn print_to_sink(
        &mut self,
        name: Option<&str>,
        argv: &[Option<String>],
        redirects: &[Redirect],
    ) {
        if (self.sink.is_none() && self.buffer.is_none()) || prints_to_redirect(redirects) {
            return;
        }
        let text = if quiet(name, argv) {
            Ok(String::new())
        } else {
            self.stdout(name, argv, redirects)
        };
        for path in self.sink.clone().unwrap_or_default() {
            self.write(&path, true, text.clone());
        }
        if let Some(buffer) = &mut self.buffer {
            *buffer = match (std::mem::replace(buffer, Ok(String::new())), text) {
                (Ok(before), Ok(text)) => Ok(before + &text),
                (Err(why), _) | (_, Err(why)) => Err(why),
            };
        }
    }

    fn simple(&mut self, command: &Command, simple: &Simple) {
        let redirects = command.redirects.as_slice();
        self.bytewise = simple.assignments.iter().any(|assignment| {
            matches!(assignment.name.as_str(), "LC_ALL" | "LC_COLLATE")
                && self.literal(&assignment.value).as_deref() == Some("C")
        });
        // Its words expand before it runs, and what they run runs first.
        let words = simple
            .assignments
            .iter()
            .map(|a| &a.value)
            .chain(&simple.words);
        self.expansions(words.chain(redirect_words(redirects)), None);
        if heredoc_runs(redirects) {
            self.unknown_program("heredoc substitution".to_string(), &[], &[]);
        }
        let argv: Vec<Option<String>> = simple.words.iter().map(|w| self.literal(w)).collect();
        let name = argv.first().cloned().flatten();
        if self.change_dir(&argv) {
            // `cd -` prints where it went, into a redirect around it too.
            self.print_to_sink(name.as_deref(), &argv, redirects);
            return;
        }
        // The shell ends here, and what came before stands.
        if matches!(name.as_deref(), Some("exit" | "return")) {
            self.stopped = true;
            return;
        }
        // A bare assignment binds; one whose value the text does not spell out,
        // or that appends, leaves the name unknown. A prefix (`A=1 cmd`) binds
        // for that command alone and is not recorded.
        if simple.words.is_empty() {
            for assignment in &simple.assignments {
                let value = &assignment.value;
                let bound = self.literal(value).map(Bound::To);
                let bound = bound.or_else(|| self.ending(value).map(Bound::Ending));
                match bound.filter(|_| !assignment.append) {
                    Some(bound) => self.vars.insert(assignment.name.clone(), bound),
                    None => self.vars.remove(&assignment.name),
                };
            }
        }
        // Its redirects are expanded before it runs: nothing it does or rebinds
        // changes which file it writes.
        let out = self.outputs(redirects);
        // A builtin that binds names of its own choosing leaves none known.
        if name.as_deref().is_some_and(|name| REBINDS.contains(&name))
            || (name.as_deref() == Some("printf")
                && argv.iter().skip(1).any(|arg| arg.as_deref() == Some("-v")))
        {
            self.vars.clear();
        }
        // `tee` writes its input to the files it names, as well as to stdout.
        if name.as_deref() == Some("tee") {
            self.tee(&argv, redirects);
        } else if let Some(embedded) = python_of(command) {
            self.python_argv = python_argv(&argv);
            let on_input = !matches!(embedded.site, Site::Argument(_));
            let program = self.program(embedded);
            let unread = match &program {
                Program::Text { source, .. } if on_input && cut_on_input(source) => {
                    Some(Why::Python("a wide character cut on its input".to_string()))
                }
                _ => None,
            };
            self.python(program, unread);
            self.python_argv = None;
        } else if let Some((source, script_argv)) = self.python_file(&argv) {
            // A program in a file is the same language as one in a heredoc: run
            // as it is, where sight shows its text.
            self.python_argv = Some(script_argv);
            self.python(
                Program::Text {
                    tree: crate::syntax::python::parse(&source),
                    source,
                },
                None,
            );
            self.python_argv = None;
        } else {
            self.forget_program_writes(simple, redirects, None);
        }
        if !simple.words.is_empty() {
            self.print_to_sink(name.as_deref(), &argv, redirects);
        }
        // A member before the last: what it prints feeds the next.
        if self.capture && !simple.words.is_empty() {
            let printed = if errors_reach_the_pipe(redirects) {
                Err(Why::Descriptor)
            } else if prints_to_redirect(redirects) || quiet(name.as_deref(), &argv) {
                Ok(String::new())
            } else {
                self.stdout(name.as_deref(), &argv, redirects)
            };
            self.printed = Some(printed);
        }
        let Some(out) = out else {
            return;
        };
        let written = self.stdout(name.as_deref(), &argv, redirects);
        for target in out {
            match target {
                Target::File { path, append } => self.write(&path, append, written.clone()),
                Target::Unnamed(why) => self.unnamed_write(why),
                Target::Other(path) => self.write(&path, false, Err(Why::Descriptor)),
            }
        }
    }

    /// Where this command's output goes, when any of it goes to a file. `None`
    /// when nothing is written.
    fn outputs(&mut self, redirects: &[Redirect]) -> Option<Vec<Target>> {
        let mut out = Vec::new();
        for redirect in redirects {
            let RedirectTarget::File(word) = &redirect.target else {
                continue;
            };
            let (stdout, append) = match (redirect.op, redirect.fd) {
                (RedirectOp::Write | RedirectOp::Clobber, Some(1)) => (true, false),
                (RedirectOp::Append, Some(1)) => (true, true),
                (RedirectOp::Both | RedirectOp::BothWord, _) => (true, false),
                (RedirectOp::BothAppend, _) => (true, true),
                (RedirectOp::Write | RedirectOp::Clobber | RedirectOp::Append, Some(_)) => {
                    (false, false)
                }
                // Opened for reading and writing: what the program writes
                // through it is not modelled.
                (RedirectOp::ReadWrite, _) => (false, false),
                _ => continue,
            };
            let Some(literal) = self.literal(word) else {
                out.push(Target::Unnamed(Why::Expansion));
                continue;
            };
            let Some(path) = self.resolve(&literal) else {
                // `/dev/null`, or a relative path after an unfollowed `cd`.
                if self.cwd.is_none() && !literal.starts_with('/') {
                    out.push(Target::Unnamed(Why::Directory));
                }
                continue;
            };
            out.push(if stdout {
                Target::File { path, append }
            } else {
                Target::Other(path)
            });
        }
        (!out.is_empty()).then_some(out)
    }

    /// What the command prints, when it is a program this models.
    /// `mktemp`: a path nobody had, made where it is not `-u`: an empty
    /// directory with `-d`, else an empty file. Named under [`FRESH`], which no
    /// real path can be, so what is written there is followed and never reported.
    fn mktemp(&mut self, args: &[String]) -> String {
        self.fresh += 1;
        let path = format!("{FRESH}/{}", self.fresh);
        let flag = |c: char| {
            args.iter()
                .any(|arg| arg.starts_with('-') && !arg.starts_with("--") && arg.contains(c))
        };
        if flag('d') {
            self.trees.push((path.clone(), Held::Absent));
        } else if !flag('u') {
            self.now.insert(path.clone(), Held::Text(String::new()));
        }
        format!("{path}\n")
    }

    fn stdout(
        &mut self,
        name: Option<&str>,
        argv: &[Option<String>],
        redirects: &[Redirect],
    ) -> Result<String, Why> {
        let args: Vec<String> = argv
            .iter()
            .skip(1)
            .cloned()
            .collect::<Option<_>>()
            .ok_or(Why::Expansion)?;
        match name {
            Some("echo") => echo(&args),
            Some("printf") => printf(&args),
            Some("true" | ":") => Ok(String::new()),
            Some("mktemp") => Ok(self.mktemp(&args)),
            Some("cat") => self.cat(&args, redirects),
            Some("tee") => self.stdin(redirects),
            Some("sed") => {
                let words: Vec<String> = argv.iter().flatten().cloned().collect();
                let invocation = sed::invocation(&words).map_err(Why::Sed)?;
                let files: Vec<&String> = invocation.operands.iter().collect();
                let inputs = match invocation.in_place {
                    true => Vec::new(),
                    // One line after another, whichever file each is of.
                    false => self.inputs(&files, redirects)?,
                };
                let text: String = inputs.into_iter().map(|input| input.text).collect();
                invocation.over(&text).map_err(Why::Sed)
            }
            Some(
                tool @ ("grep" | "head" | "tail" | "cut" | "tr" | "uniq" | "sort" | "basename"
                | "dirname"),
            ) => self
                .tool(tool, &args, redirects)
                .map(|printed| printed.text),
            // Named for the program that prints, behind any carrier.
            Some(other) => {
                let words: Vec<String> = std::iter::once(other.to_string()).chain(args).collect();
                let program = innermost(&words)
                    .first()
                    .map_or(other, |head| basename(head));
                Err(Why::Program(program.to_string()))
            }
            None => Err(Why::Expansion),
        }
    }

    /// What a text tool prints over its input: the files it names, or stdin.
    fn tool(
        &mut self,
        tool: &str,
        args: &[String],
        redirects: &[Redirect],
    ) -> Result<text::Printed, Why> {
        let refused = |why: String| Why::Option(why);
        let (flags, mut operands) = text::split(args);
        match tool {
            "grep" => {
                let Some((pattern, files)) = operands.split_first() else {
                    return Err(Why::Option("grep".to_string()));
                };
                let inputs = self.inputs(files, redirects)?;
                text::grep(&flags, pattern, &inputs).map_err(refused)
            }
            "head" | "tail" => {
                let input = self.one_input(&mut operands, &flags, tool, redirects)?;
                let run = if tool == "head" {
                    text::head
                } else {
                    text::tail
                };
                run(&flags, &mut operands, &input).map_err(refused)
            }
            "cut" | "uniq" | "sort" | "tr" => {
                if tool == "sort" && !self.bytewise {
                    return Err(Why::Option("sort in the host's collation".to_string()));
                }
                let input = if tool == "tr" {
                    self.stdin(redirects)?
                } else {
                    self.one_input(&mut operands, &flags, tool, redirects)?
                };
                let flags_owned: Vec<String> = flags.iter().map(|flag| (*flag).clone()).collect();
                match tool {
                    "cut" => text::cut(&flags_owned, &input),
                    "uniq" => text::uniq(&flags, &input),
                    "sort" => text::sort(&flags, &input),
                    _ => text::tr(args, &input),
                }
                .map_err(refused)
            }
            "basename" => text::basename(args).map_err(refused),
            _ => text::dirname(args).map_err(refused),
        }
    }

    /// A tool's one input: the file it names, or stdin. `head` and `tail`
    /// take their count from the operands first.
    fn one_input(
        &mut self,
        operands: &mut [&String],
        flags: &[&String],
        tool: &str,
        redirects: &[Redirect],
    ) -> Result<String, Why> {
        // `head -n 5 f`: the count is the first operand after `-n`.
        let counted = matches!(tool, "head" | "tail")
            && flags.last().is_some_and(|flag| flag.as_str() == "-n");
        let files = &operands[usize::from(counted).min(operands.len())..];
        match files {
            [] => self.stdin(redirects),
            [file] => {
                let inputs = self.inputs(&[*file], redirects)?;
                Ok(inputs
                    .into_iter()
                    .next()
                    .map(|input| input.text)
                    .unwrap_or_default())
            }
            _ => Err(Why::Option(format!("{tool} over several files"))),
        }
    }

    /// The inputs a tool reads: the files it names, each with its name, or stdin.
    fn inputs(
        &mut self,
        files: &[&String],
        redirects: &[Redirect],
    ) -> Result<Vec<text::Input>, Why> {
        if files.is_empty() {
            return Ok(vec![text::Input {
                name: None,
                text: self.stdin(redirects)?,
            }]);
        }
        let mut inputs = Vec::with_capacity(files.len());
        for file in files {
            let path = self.resolve(file).ok_or(Why::Directory)?;
            let text = match self.read(&path) {
                Held::Text(text) => text,
                Held::Absent => return Err(Why::Missing),
                Held::Unknown | Held::Made(_) => return Err(Why::NotRead),
                Held::OneOf(_) => return Err(Why::Branches),
            };
            inputs.push(text::Input {
                name: Some((*file).clone()),
                text,
            });
        }
        Ok(inputs)
    }

    fn cat(&mut self, args: &[String], redirects: &[Redirect]) -> Result<String, Why> {
        // `-n` over one file or stdin, where BSD's and GNU's `cat` agree; over
        // several, BSD numbers each from one and GNU runs on.
        if let [flag, rest @ ..] = args
            && flag == "-n"
            && !rest.iter().any(|arg| arg.starts_with('-'))
        {
            if rest.len() > 1 {
                return Err(Why::Option("cat -n over several files".to_string()));
            }
            return self.cat(rest, redirects).map(|text| numbered(&text));
        }
        if args.is_empty() {
            return self.stdin(redirects);
        }
        if let Some(flag) = args.iter().find(|arg| arg.starts_with('-')) {
            return Err(Why::Option(format!("cat {flag}")));
        }
        // Every file read before any is judged, so `needs` asks for all of them.
        let held: Vec<Option<Held>> = args
            .iter()
            .map(|arg| self.resolve(arg).map(|path| self.read(&path)))
            .collect();
        let mut out = String::new();
        for file in held {
            match file {
                Some(Held::Text(text)) => out.push_str(&text),
                Some(Held::Absent) => return Err(Why::Missing),
                Some(Held::Unknown | Held::Made(_)) => return Err(Why::NotRead),
                Some(Held::OneOf(_)) => return Err(Why::Branches),
                None => return Err(Why::Directory),
            }
        }
        Ok(out)
    }

    /// What arrives on stdin: a heredoc, a here-string, or a file.
    fn stdin(&mut self, redirects: &[Redirect]) -> Result<String, Why> {
        let mut input = None;
        for redirect in redirects {
            match (&redirect.op, &redirect.target) {
                (RedirectOp::Here | RedirectOp::HereDash, RedirectTarget::Here(heredoc)) => {
                    input = Some(self.heredoc_text(heredoc).ok_or(Why::Expansion));
                }
                (RedirectOp::HereString, RedirectTarget::File(word)) => {
                    input = Some(self.literal(word).map(|w| w + "\n").ok_or(Why::Expansion));
                }
                (RedirectOp::Read, RedirectTarget::File(word)) => {
                    let path = self.literal(word).and_then(|w| self.resolve(&w));
                    input = Some(match path.map(|p| self.read(&p)) {
                        Some(Held::Text(text)) => Ok(text),
                        Some(Held::Absent) => Err(Why::Missing),
                        Some(Held::Unknown | Held::Made(_)) => Err(Why::NotRead),
                        Some(Held::OneOf(_)) => Err(Why::Branches),
                        None => Err(Why::Expansion),
                    });
                }
                _ => {}
            }
        }
        // Nothing redirected in: the pipe, or the terminal.
        input.unwrap_or_else(|| match &self.pipe {
            Some(piped) => piped.clone(),
            None => Err(Why::Program("stdin".to_string())),
        })
    }

    fn tee(&mut self, argv: &[Option<String>], redirects: &[Redirect]) {
        let mut append = false;
        let mut files = Vec::new();
        for arg in argv.iter().skip(1) {
            match arg.as_deref() {
                Some("-a" | "--append") => append = true,
                Some(flag) if flag.starts_with('-') => {
                    self.unfollowed.push(Unfollowed {
                        path: None,
                        why: Why::Option(format!("tee {flag}")),
                    });
                    return;
                }
                Some(file) => files.push(file.to_string()),
                None => self.unfollowed.push(Unfollowed {
                    path: None,
                    why: Why::Expansion,
                }),
            }
        }
        let input = self.stdin(redirects);
        for file in files {
            match self.resolve(&file) {
                Some(path) => self.write(&path, append, input.clone()),
                None => self.unfollowed.push(Unfollowed {
                    path: None,
                    why: Why::Directory,
                }),
            }
        }
    }

    /// Record a write of `text` to `path`, or forget the file when it cannot be followed.
    fn write(&mut self, path: &str, append: bool, text: Result<String, Why>) {
        let path = &self.real(path);
        if !self.order.iter().any(|seen| seen == path) {
            self.order.push(path.to_string());
        }
        self.touched(path);
        // Appending to a file this run already refused leaves it refused, for
        // the reason it first was: `cmd > log; echo "rc=$?" >> log` is unknown
        // because of `cmd`, and a second reason would rank what did not stop it.
        match self.now.get(path) {
            Some(Held::Unknown) if append => return,
            Some(Held::Made(before)) if append => {
                let more = text.ok().map(Made::Text);
                let now = more.and_then(|more| before.clone().then(more));
                let held = now.map_or(Held::Unknown, Held::Made);
                self.now.insert(path.to_string(), held);
                return;
            }
            _ => {}
        }
        // The name `mktemp` picked is random: a real file holding it is unknown.
        let text = text.and_then(|text| {
            if text.contains(FRESH) && !fresh(path) {
                Err(Why::Expansion)
            } else {
                Ok(text)
            }
        });
        let now = match (text, append) {
            (Ok(text), false) => Ok(Held::Text(text)),
            (Ok(text), true) => match self.read(path) {
                Held::Text(before) => Ok(Held::Text(before + &text)),
                Held::Absent => Ok(Held::Text(text)),
                Held::Unknown => {
                    let made = self.unread(path).and_then(|it| it.then(Made::Text(text)));
                    return self.write_made(path, made);
                }
                Held::Made(_) => Err(Why::NotRead),
                // Appended in every branch alike.
                Held::OneOf(members) => Ok(one_of(
                    members
                        .into_iter()
                        .map(|member| match member {
                            Held::Text(before) => Held::Text(before + &text),
                            _ => Held::Text(text.clone()),
                        })
                        .collect(),
                )),
            },
            (Err(why), _) => Err(why),
        };
        match now {
            Ok(held) => {
                self.now.insert(path.to_string(), held);
            }
            Err(why) => {
                self.now.insert(path.to_string(), Held::Unknown);
                self.unfollowed.push(Unfollowed {
                    path: Some(path.to_string()),
                    why,
                });
            }
        }
    }

    /// What was made of a file's text, of one that [`Self::read`] did not know: `None` where
    /// something not followed may have written it.
    fn unread(&mut self, path: &str) -> Option<Made> {
        let path = &self.real(path);
        let under = |(tree, _): &(String, Held)| {
            path.starts_with(tree.as_str()) && path[tree.len()..].starts_with('/')
        };
        match self.now.get(path) {
            Some(Held::Made(made)) => Some(made.clone()),
            Some(_) => None,
            None if self.trees.iter().any(under) || !self.asked.contains(path) => None,
            None => Some(Made::Old(path.clone())),
        }
    }

    /// A `sed` or `perl` program run over a file nobody has shown. `false` where what the
    /// file holds is not its old text either.
    fn scripted(&mut self, path: &str, argv: &[String]) -> bool {
        let Some(of) = self.unread(path) else {
            return false;
        };
        let argv = argv.to_vec();
        self.write_made(path, Made::step(Step::Script { of, argv }));
        true
    }

    /// A file is now what was `made` of a text nobody has shown: refused as not read, and
    /// described.
    pub(super) fn write_made(&mut self, path: &str, made: Option<Made>) {
        self.write(path, false, Err(Why::NotRead));
        self.describe(path, made);
    }

    /// The same written after what the file holds.
    pub(super) fn write_more(&mut self, path: &str, more: Made) {
        let before = match self.read(path) {
            Held::Text(text) => Some(Made::Text(text)),
            Held::Absent => Some(Made::Text(String::new())),
            _ => self.unread(path),
        };
        self.write(path, true, Err(Why::NotRead));
        self.describe(path, before.and_then(|before| before.then(more)));
    }

    fn describe(&mut self, path: &str, made: Option<Made>) {
        if let Some(made) = made {
            let path = self.real(path);
            self.now.insert(path, Held::Made(made));
        }
    }

    /// A write this does not follow to `path` and to everything under it — a
    /// formatter given a directory, `rm -r`.
    fn forget_tree(&mut self, path: &str, why: Why) {
        // A tree is a directory or a file: by the directory's real name where
        // sight knows it as one, else by the file's.
        let path = &match self.sight.real_dir(path) {
            Some(real) => real,
            None => self.real(path),
        };
        let under = format!("{path}/");
        let inside: Vec<String> = self
            .now
            .keys()
            .filter(|known| known.starts_with(&under))
            .cloned()
            .collect();
        for known in inside {
            self.now.insert(known.clone(), Held::Unknown);
            self.unfollowed.push(Unfollowed {
                path: Some(known),
                why: why.clone(),
            });
        }
        self.trees.push((path.to_string(), Held::Unknown));
        self.write(path, false, Err(why));
    }

    /// A program that may have written any file: nothing known survives it.
    fn forget_everything(&mut self, why: Why) {
        for (path, held) in &mut self.now {
            if !std::mem::replace(held, Held::Unknown).is_refused() {
                self.unfollowed.push(Unfollowed {
                    path: Some(path.clone()),
                    why: why.clone(),
                });
            }
        }
        // The root: every path lies under it.
        self.trees.push((String::new(), Held::Unknown));
    }

    /// `rm`: the path, and with `-r` everything under it, is gone. What the run
    /// wrote there is reported removed; anything under it read later is absent.
    fn remove(&mut self, path: &str, recursive: bool) {
        let path = &self.real(path);
        if recursive {
            let under = format!("{path}/");
            let inside: Vec<String> = self
                .now
                .keys()
                .filter(|known| known.starts_with(&under))
                .cloned()
                .collect();
            for known in inside {
                self.now.insert(known, Held::Absent);
            }
            self.trees.push((path.to_string(), Held::Absent));
        }
        if !self.order.iter().any(|seen| seen == path) {
            self.order.push(path.to_string());
        }
        self.touched(path);
        self.now.insert(path.to_string(), Held::Absent);
    }

    /// `cp`: one file to one file, as the text of the source. A flag other than
    /// `-f`, `-p` or `-v` (a tree, no-clobber, a prompt), or several sources,
    /// is refused by name; a destination sight cannot show may be a directory,
    /// under which the written file would have another name, so it is refused
    /// as not read; a source that does not exist fails the copy.
    fn copy(&mut self, argv: &[String], from: &[String], to: &str) {
        let (flags, operands): (Vec<&String>, Vec<&String>) =
            argv.iter().skip(1).partition(|word| word.starts_with('-'));
        if let Some(flag) = flags
            .iter()
            .find(|flag| flag.len() < 2 || !flag[1..].chars().all(|c| "fpv".contains(c)))
        {
            self.write(to, false, Err(Why::Option(format!("cp {flag}"))));
            return;
        }
        if operands.len() != 2 || from.len() != 1 {
            self.write(
                to,
                false,
                Err(Why::Option("cp into a directory".to_string())),
            );
            return;
        }
        let text = match self.read(&from[0]) {
            Held::Text(text) => Ok(text),
            Held::Absent => Err(Why::Missing),
            Held::Unknown | Held::Made(_) => Err(Why::NotRead),
            Held::OneOf(_) => Err(Why::Branches),
        };
        let text = text.and_then(|text| match self.read(to) {
            Held::Unknown | Held::Made(_) => Err(Why::NotRead),
            _ => Ok(text),
        });
        self.write(to, false, text);
    }

    /// `cp` or `mv` of files into the directory `dir`: each lands under its own
    /// name. A flag beyond the plain ones, a source that is not a file sight has
    /// shown, two sources of one name, or a name that may be a directory there
    /// leaves everything under `dir` refused, and a moved source with it.
    fn lands_in(&mut self, argv: &[String], from: &[String], dir: &str, moves: bool) {
        let (program, plain) = if moves { ("mv", "fv") } else { ("cp", "fpv") };
        let flag = argv
            .iter()
            .skip(1)
            .filter(|word| word.as_str() != "--" && word.starts_with('-'))
            .find(|flag| flag.len() < 2 || !flag[1..].chars().all(|c| plain.contains(c)));
        let mut refused = flag.map(|flag| Why::Option(format!("{program} {flag}")));
        let mut landing: Vec<(String, String)> = Vec::new();
        for source in from {
            let name = basename(source.trim_end_matches('/'));
            let target = format!("{dir}/{name}");
            let text = match self.read(source) {
                Held::Text(text) => text,
                Held::Absent => {
                    refused.get_or_insert(Why::Missing);
                    continue;
                }
                Held::Unknown | Held::Made(_) => {
                    refused.get_or_insert(Why::NotRead);
                    continue;
                }
                Held::OneOf(_) => {
                    refused.get_or_insert(Why::Branches);
                    continue;
                }
            };
            if matches!(self.read(&target), Held::Unknown)
                || landing.iter().any(|(held, _)| *held == target)
            {
                refused.get_or_insert(Why::NotRead);
            }
            landing.push((target, text));
        }
        if let Some(why) = refused {
            self.forget_tree(dir, why.clone());
            for source in from.iter().filter(|_| moves) {
                self.forget_tree(source, why.clone());
            }
            return;
        }
        for (target, text) in landing {
            self.write(&target, false, Ok(text));
        }
        for source in from.iter().filter(|_| moves) {
            self.remove(source, false);
        }
    }

    /// The files an in-place rewriter's operands name, by the program's own
    /// grammar: every operand is a file, a bare `f` included. The tables name
    /// only what passes the reader's path guard — a word needs a `/`, a `~` or
    /// an extension, which keeps `src` out of `rg foo src` — so a write to a bare
    /// `f` would be neither predicted nor refused. An operand that does not
    /// resolve — relative, after a `cd` this could not follow — withdraws what
    /// came before, as any write to an unknown path does.
    fn operand_files(&mut self, operands: &[String]) -> Vec<String> {
        let mut files = Vec::new();
        for operand in operands {
            match self.resolve(operand) {
                Some(path) => files.push(path),
                None => self.unnamed_write(Why::Directory),
            }
        }
        files
    }

    /// What a refused in-place rewriter may have written: every word that is
    /// not a flag, resolved, beside what the tables named. Over-refusing is
    /// safe — a word that is no file forgets a path nothing predicted — and
    /// under-refusing left `perl -ni … f` keeping the text written before it.
    fn every_operand(&mut self, argv: &[String], paths: &[String]) -> Vec<String> {
        let mut files = paths.to_vec();
        for word in argv.iter().skip(1).filter(|word| !word.starts_with('-')) {
            if let Some(path) = self.resolve(word)
                && !files.contains(&path)
            {
                files.push(path);
            }
        }
        files
    }

    /// Whether a `cp` or `mv` of one file names a destination in a directory
    /// sight shows does not exist, which fails it before it writes anything.
    fn lands_nowhere(&mut self, argv: &[String]) -> bool {
        let operands: Vec<&String> = argv
            .iter()
            .skip(1)
            .filter(|word| !word.starts_with('-'))
            .collect();
        let [_, word] = operands[..] else {
            return false;
        };
        let Some(to) = self.resolve(word) else {
            return false;
        };
        // Written with a trailing slash it has to be a directory already: one
        // sight shows missing, or one its parent's listing does not hold.
        if word.ends_with('/') {
            let to = to.trim_end_matches('/');
            if matches!(self.listing(to), Ok(None)) {
                return true;
            }
            return to.rsplit_once('/').is_some_and(|(parent, name)| {
                matches!(self.listing(parent), Ok(Some(names)) if !names.iter().any(|held| held == name))
            });
        }
        let Some((dir, _)) = to.rsplit_once('/').filter(|(dir, _)| !dir.is_empty()) else {
            return false;
        };
        matches!(self.read(&to), Held::Absent) && matches!(self.listing(dir), Ok(None))
    }

    /// `sed -i`: each file rewritten by the script, and its old text kept under
    /// the backup suffix when one was given. What the script or the flags say
    /// that [`sed`] does not follow is refused by name, once per file.
    fn sed(&mut self, argv: &[String], paths: &[String]) {
        let invocation = sed::invocation(argv);
        // It exits before reading a file, so every one keeps what it held.
        if invocation.as_ref().is_ok_and(|it| it.fails().is_some()) {
            return;
        }
        let files = match &invocation {
            Ok(invocation) => self.operand_files(&invocation.operands),
            Err(_) => self.every_operand(argv, paths),
        };
        for path in &files {
            let held = self.read(path);
            if held == Held::Unknown && invocation.is_ok() && self.scripted(path, argv) {
                continue;
            }
            let text = match held {
                Held::Text(text) => Ok(text),
                Held::Absent => Err(Why::Missing),
                Held::Unknown | Held::Made(_) => Err(Why::NotRead),
                Held::OneOf(_) => Err(Why::Branches),
            };
            let (after, suffix) = match (&invocation, text) {
                (Err(refused), _) => (Err(Why::Sed(refused.clone())), None),
                (Ok(_), Err(why)) => (Err(why), None),
                (Ok(invocation), Ok(before)) => {
                    let after = invocation.over(&before).map_err(Why::Sed);
                    let backup = invocation
                        .suffix
                        .as_ref()
                        .map(|suffix| (format!("{path}{suffix}"), before));
                    (after, backup)
                }
            };
            if let Some((backup, before)) = suffix {
                self.write(&backup, false, Ok(before));
            }
            self.write(path, false, after);
        }
    }

    /// `perl -pi -e`: each file rewritten by the code, as [`Self::sed`] does
    /// for a script, and its old text kept under the backup suffix when one was
    /// given. What the code or the flags say that [`perl`] does not follow is
    /// refused by name, once per file.
    fn perl(&mut self, argv: &[String], paths: &[String]) {
        let invocation = perl::invocation(argv);
        let files = match &invocation {
            Ok(invocation) => self.operand_files(&invocation.operands),
            Err(_) => self.every_operand(argv, paths),
        };
        for path in &files {
            let held = self.read(path);
            if held == Held::Unknown && invocation.is_ok() && self.scripted(path, argv) {
                continue;
            }
            let text = match held {
                Held::Text(text) => Ok(text),
                Held::Absent => Err(Why::Missing),
                Held::Unknown | Held::Made(_) => Err(Why::NotRead),
                Held::OneOf(_) => Err(Why::Branches),
            };
            let (after, suffix) = match (&invocation, text) {
                (Err(refused), _) => (Err(Why::Perl(refused.clone())), None),
                (Ok(_), Err(why)) => (Err(why), None),
                (Ok(invocation), Ok(before)) => {
                    let code: Vec<&str> = invocation.code.iter().map(String::as_str).collect();
                    let after = perl::apply(&code, invocation.slurp, &before).map_err(Why::Perl);
                    let backup = invocation
                        .suffix
                        .as_ref()
                        .map(|suffix| (format!("{path}{suffix}"), before));
                    (after, backup)
                }
            };
            if let Some((backup, before)) = suffix {
                self.write(&backup, false, Ok(before));
            }
            self.write(path, false, after);
        }
    }

    /// `mv`: one file to one file, as `cp` and then the source removed. A flag
    /// other than `-f` or `-v` (no-clobber, a prompt) and several sources are
    /// refused by name; a destination sight cannot show may be a directory.
    fn rename(&mut self, argv: &[String], from: &[String], to: &str) {
        let flags: Vec<&String> = argv
            .iter()
            .skip(1)
            .filter(|word| word.as_str() != "--" && word.starts_with('-'))
            .collect();
        let refused = if let Some(flag) = flags
            .iter()
            .find(|flag| flag.len() < 2 || !flag[1..].chars().all(|c| "fv".contains(c)))
        {
            Some(Why::Option(format!("mv {flag}")))
        } else if from.len() != 1 {
            Some(Why::Option("mv into a directory".to_string()))
        } else {
            None
        };
        let text = match (refused, from) {
            (Some(why), _) => Err(why),
            (None, [source]) => match self.read(source) {
                Held::Text(text) => Ok(text),
                Held::Absent => Err(Why::Missing),
                Held::Unknown | Held::Made(_) => Err(Why::NotRead),
                Held::OneOf(_) => Err(Why::Branches),
            },
            (None, _) => Err(Why::Option("mv into a directory".to_string())),
        };
        let text = text.and_then(|text| match self.read(to) {
            Held::Unknown | Held::Made(_) => Err(Why::NotRead),
            _ => Ok(text),
        });
        // A move not followed may still have happened, so its sources are
        // refused with its destination rather than left as they were.
        let gone = text.as_ref().map_err(Clone::clone).err();
        self.write(to, false, text);
        for source in from {
            match &gone {
                None => self.remove(source, false),
                Some(why) => self.write(source, false, Err(why.clone())),
            }
        }
    }

    /// A file's text as this run has left it, or as it was given: never [`Held::Made`],
    /// which is [`Self::unread`]'s to tell.
    fn read(&mut self, path: &str) -> Held {
        let path = &self.real(path);
        match self.now.get(path) {
            Some(Held::Made(_)) => return Held::Unknown,
            Some(held) => return held.clone(),
            None => {}
        }
        if let Some((_, held)) = self.trees.iter().rev().find(|(tree, _)| {
            path.starts_with(tree.as_str()) && path[tree.len()..].starts_with('/')
        }) {
            return held.clone();
        }
        // A fresh path holds only what this run put there.
        if fresh(path) {
            return Held::Absent;
        }
        match self.sight.file(path) {
            Some(Some(text)) => Held::Text(text),
            Some(None) => Held::Absent,
            None => {
                if !self.asked.iter().any(|seen| seen == path) {
                    self.asked.push(path.to_string());
                }
                Held::Unknown
            }
        }
    }

    /// Every file a list writes becomes unknown, each for `why`.
    fn forget_list(&mut self, list: &AndOr, why: Why) {
        self.forget_pipeline(&list.first, why.clone());
        for link in &list.rest {
            self.forget_pipeline(&link.pipeline, why.clone());
        }
    }

    /// Each command of a longer pipeline runs in a subshell, so a `cd` in one
    /// reaches no other.
    fn forget_pipeline(&mut self, pipeline: &Pipeline, why: Why) {
        let alone = pipeline.commands.len() == 1;
        self.unsure(pipeline, |run| {
            for command in &pipeline.commands {
                let cwd = run.cwd.clone();
                run.forget_command(command, why.clone());
                if !alone {
                    run.cwd = cwd;
                }
            }
        });
    }

    /// The files a command writes by running rather than through a redirect —
    /// `sed -i`, `cp`, `rm` — as the shell tables read it. None is followed yet, so
    /// each is refused, for `why` or else by the program's name.
    fn forget_program_writes(&mut self, simple: &Simple, redirects: &[Redirect], why: Option<Why>) {
        let literal: Vec<Option<String>> = simple.words.iter().map(|w| self.literal(w)).collect();
        // A directory made or removed changes a listing without a file in it.
        if let Some(Some(head)) = literal.first()
            && matches!(basename(head), "mkdir" | "rmdir")
        {
            self.listings_changed();
        }
        let argv: Vec<String> = simple
            .words
            .iter()
            .zip(&literal)
            .map(|(word, literal)| literal.clone().unwrap_or_else(|| print_value(word)))
            .collect();
        let heredocs: Vec<String> = redirects
            .iter()
            .filter_map(|redirect| match &redirect.target {
                RedirectTarget::Here(heredoc) => Some(heredoc.body.clone()),
                _ => None,
            })
            .collect();
        let op = classify(&argv, &heredocs, self.cwd.as_deref(), self.home);
        if let Op::Nested { script } = &op {
            let literal = literal.iter().all(Option::is_some);
            self.nested(script, &argv, literal, why);
            return;
        }
        // Removed paths the text names exactly are known to be gone.
        if let Op::Remove { paths, recursive } = &op
            && literal.iter().all(Option::is_some)
            && paths.iter().all(|path| glob_root(path).is_none())
            && why.is_none()
        {
            for path in paths {
                self.remove(path, *recursive);
            }
            return;
        }
        // `sed -i` over files sight has shown, where its regex and Rust's agree.
        if let Op::Transform {
            program_file: None,
            paths,
            in_place: true,
            ..
        } = &op
            && literal.iter().all(Option::is_some)
            && why.is_none()
            && argv.first().is_some_and(|head| basename(head) == "sed")
        {
            self.sed(&argv, paths);
            return;
        }
        // `perl -pi -e` the same way, where Perl's regex and Rust's agree.
        if let Op::Transform {
            program_file: None,
            paths,
            in_place: true,
            ..
        } = &op
            && literal.iter().all(Option::is_some)
            && why.is_none()
            && argv.first().is_some_and(|head| basename(head) == "perl")
        {
            self.perl(&argv, paths);
            return;
        }
        // `chmod`, `chown` and `chgrp` change a file's mode or owner and never
        // its text, so there is nothing to predict and nothing to refuse. `touch`
        // creates a file that did not exist, empty, and leaves one that did
        // as it was.
        if let Some(Some(head)) = literal.first() {
            match basename(head) {
                "chmod" | "chown" | "chgrp" => return,
                "touch" => {
                    for word in literal.iter().skip(1) {
                        let Some(word) = word else {
                            self.unnamed_write(Why::Expansion);
                            continue;
                        };
                        if word.starts_with('-') {
                            continue;
                        }
                        let Some(path) = self.resolve(word) else {
                            self.unnamed_write(Why::Directory);
                            continue;
                        };
                        match self.read(&path) {
                            Held::Absent => self.write(&path, false, Ok(String::new())),
                            Held::Text(_) | Held::OneOf(_) => {}
                            Held::Unknown | Held::Made(_) => {
                                self.write(&path, false, Err(Why::NotRead));
                            }
                        }
                    }
                    return;
                }
                _ => {}
            }
        }
        // A move of one file to another: the destination holds the source's
        // text and the source is gone. A copy leaves the source. The operands
        // are read by the programs' grammar, as an in-place rewriter's are: the
        // tables' path guard takes `.gitattributes` for no path at all.
        if let Some(Some(head)) = literal.first()
            && matches!(basename(head), "mv" | "cp")
            && literal.iter().all(Option::is_some)
            && why.is_none()
        {
            // It fails before writing anything.
            if self.lands_nowhere(&argv) {
                return;
            }
            let operands: Vec<String> = argv
                .iter()
                .skip(1)
                .filter(|word| !word.starts_with('-'))
                .cloned()
                .collect();
            let paths = self.operand_files(&operands);
            if paths.len() == operands.len()
                && let Some((to, from)) = paths.split_last()
            {
                let moves = basename(head) == "mv";
                let to = to.trim_end_matches('/');
                // Into a directory sight shows: each file under its own name.
                if matches!(self.listing(to), Ok(Some(_))) {
                    self.lands_in(&argv, from, to, moves);
                    return;
                }
                // A destination written with a trailing slash, given several
                // sources, or one sight cannot show as a file, is a directory
                // or the program fails: where a file lands is not followed.
                let named =
                    operands.last().is_some_and(|word| word.ends_with('/')) || from.len() > 1;
                if named || matches!(self.read(to), Held::Unknown) {
                    // Named for a flag this does not follow before anything else.
                    let plain = if moves { "fv" } else { "fpv" };
                    let flag = argv.iter().skip(1).find(|word| {
                        word.starts_with('-')
                            && word.as_str() != "--"
                            && (word.len() < 2 || !word[1..].chars().all(|c| plain.contains(c)))
                    });
                    let why = match flag {
                        Some(flag) => Why::Option(format!("{} {flag}", basename(head))),
                        None if named => {
                            Why::Option(format!("{} into a directory", basename(head)))
                        }
                        None => Why::NotRead,
                    };
                    self.forget_tree(to, why.clone());
                    for source in from.iter().filter(|_| moves) {
                        self.forget_tree(source, why.clone());
                    }
                    return;
                }
            }
            if paths.len() == operands.len()
                && let Some((to, from)) = paths.split_last()
            {
                if basename(head) == "mv" {
                    self.rename(&argv, from, to);
                } else {
                    self.copy(&argv, from, to);
                }
            }
            return;
        }
        // A copy or move whose destination the text does not determine — a
        // relative path after a `cd` this could not follow — wrote somewhere,
        // and the tables, which only name what resolves, hand it back as a read
        // of the source — so everything predicted before it is withdrawn.
        if matches!(op, Op::Read { .. })
            && self.cwd.is_none()
            && argv
                .first()
                .is_some_and(|head| matches!(basename(head), "cp" | "mv"))
        {
            self.unnamed_write(Why::Directory);
            return;
        }
        // `curl` and `wget` by their own options: the tables name one file of
        // the several either may save.
        let inner = argv.len() - innermost(&argv).len();
        if let Some(saved) = fetch::saved(&argv[inner..]) {
            let program = basename(&argv[inner]).to_string();
            let why = why.unwrap_or(Why::Program(program));
            if argv[..inner].iter().any(|word| basename(word) == "xargs") {
                self.unnamed_write(Why::Pipeline);
                return;
            }
            // An expansion this could not follow is harmless as one word, a URL
            // or a header; unquoted it may split into an option and its file.
            let splits = literal
                .iter()
                .zip(&simple.words)
                .any(|(literal, word)| literal.is_none() && !one_word(word));
            if splits {
                self.unnamed_write(Why::Expansion);
                return;
            }
            if saved.anywhere {
                self.unnamed_write(why);
                return;
            }
            if saved.here {
                match self.cwd.clone() {
                    Some(cwd) => self.forget_tree(&cwd, why.clone()),
                    None => self.unnamed_write(Why::Directory),
                }
            }
            for (at, name) in saved.files {
                if literal[inner + at].is_none() {
                    self.unnamed_write(Why::Expansion);
                } else if let Some(path) = self.resolve(&name) {
                    self.forget_tree(&path, why.clone());
                } else {
                    self.unnamed_write(Why::Directory);
                }
            }
            return;
        }
        if let Some(program) = writes_anything(&op, &argv) {
            // Named for the program whatever holds it: a pipe or a loop is not why
            // what came before is unknown.
            let mut told = self.told(simple, &literal);
            // What it reads on stdin, when that is known, tells it files too.
            if let Ok(input) = self.stdin(redirects) {
                told.extend(self.paths_in(&input));
            }
            let words: Vec<String> = literal.iter().flatten().cloned().collect();
            self.unknown_program(program, &told, &words);
            return;
        }
        // A writer's operand holding an expansion this could not follow is
        // dropped by the tables, and still names files: any, as far as this knows.
        let writer = matches!(
            &op,
            Op::Write { .. }
                | Op::Remove { .. }
                | Op::Transform { in_place: true, .. }
                | Op::Git(GitOp::Alter { .. })
        );
        let unnamed = literal.iter().zip(&argv).skip(1).any(|(literal, word)| {
            literal.is_none() && !word.starts_with('-') && word.contains(['$', '`'])
        });
        // `xargs` hands the program operands off the pipe: it may write any file.
        let carried = &argv[..argv.len() - innermost(&argv).len()];
        if writer && carried.iter().any(|word| basename(word) == "xargs") {
            self.unnamed_write(Why::Pipeline);
            return;
        }
        // A relative path after a `cd` this could not follow resolves to nothing in
        // the tables, so the write would vanish: placed under a directory no real
        // path is in, it shows.
        if writer && self.cwd.is_none() {
            let placed = classify(&argv, &heredocs, Some(NOWHERE), self.home);
            if files_of(&placed, Reached::Always)
                .iter()
                .any(|file| file.write && file.path.starts_with(NOWHERE))
            {
                self.unnamed_write(Why::Directory);
                return;
            }
        }
        if writer && unnamed {
            self.forget_everything(Why::Expansion);
            self.unfollowed.push(Unfollowed {
                path: None,
                why: Why::Expansion,
            });
            return;
        }
        let written: Vec<String> = files_of(&op, Reached::Always)
            .into_iter()
            .filter(|file| file.write)
            .map(|file| file.path)
            .collect();
        if written.is_empty() {
            return;
        }
        let why = why.unwrap_or_else(|| {
            let program = innermost(&argv).first().map_or("", |head| basename(head));
            Why::Program(program.to_string())
        });
        // With every word literal the text determines every path, implied ones
        // too. Otherwise a path not among the words may have come out of an
        // expansion and could be any file, so it is refused without one.
        let determined = literal.iter().all(Option::is_some);
        let named: Vec<String> = literal
            .iter()
            .flatten()
            .filter_map(|word| self.resolve(word))
            .collect();
        for path in written {
            if determined || named.contains(&path) {
                // A pattern the program expands itself stands for the files
                // under its fixed part.
                self.forget_tree(glob_root(&path).unwrap_or(&path), why.clone());
            } else if let Some(root) = glob_root(&path).filter(|_| !path.contains(['$', '`'])) {
                // A glob and nothing else: its fixed part is in the text.
                self.forget_tree(root, why.clone());
            } else {
                // Could be any file, so nothing known survives it.
                self.forget_everything(Why::Expansion);
                self.unfollowed.push(Unfollowed {
                    path: None,
                    why: Why::Expansion,
                });
            }
        }
    }

    /// A Python program, followed where it runs in order, and otherwise every file
    /// it writes refused for `why`. One the Python tree cannot read has its files
    /// named by the flat Python reader, so that none goes unmentioned.
    fn python(&mut self, program: Program, why: Option<Why>) {
        match (program, why) {
            (
                Program::Text {
                    tree: Ok(module), ..
                },
                None,
            ) => python::run(self, &module),
            (
                Program::Text {
                    tree: Ok(module), ..
                },
                Some(why),
            ) => {
                python::forget(self, &module, &why);
            }
            (
                Program::Text {
                    source,
                    tree: Err(_),
                },
                why,
            ) => {
                self.unread_python(&source, why.unwrap_or(Why::Python("unread".to_string())));
            }
            (Program::Expands { written }, why) => {
                self.unread_python(&written, why.unwrap_or(Why::Expansion));
            }
        }
    }

    /// A program not read may write any file: through `open(p, 'w')`, the flat
    /// reader names nothing. What it names is refused by name, and everything
    /// else with it.
    fn unread_python(&mut self, source: &str, why: Why) {
        self.forget_flat_python(source, why.clone());
        self.forget_everything(why);
    }

    fn forget_flat_python(&mut self, source: &str, why: Why) {
        for used in crate::python::read(source)
            .uses
            .into_iter()
            .filter(|u| u.write)
        {
            let path = (!used.path.starts_with('~'))
                .then(|| self.resolve(&used.path))
                .flatten();
            match path {
                Some(path) => self.write(&path, false, Err(why.clone())),
                None => self.unfollowed.push(Unfollowed {
                    path: None,
                    why: why.clone(),
                }),
            }
        }
    }

    /// A script handed to another shell: `bash -c`, `nix-shell --run`. The same
    /// language against the same files, so it is followed in place, in a child
    /// whose `cd` does not reach back out. Text the outer shell expands first is
    /// not known, and what it writes is refused.
    fn nested(&mut self, script: &str, argv: &[String], literal: bool, why: Option<Why>) {
        let why = why.or_else(|| (!literal).then_some(Why::Expansion));
        let before = self.seen();
        if self.child(script, self.cwd.clone(), why.clone()) {
            self.opened(argv, before);
        } else {
            let program = innermost(argv).first().map_or("", |head| basename(head));
            self.unfollowed.push(Unfollowed {
                path: None,
                why: why.unwrap_or_else(|| Why::Program(program.to_string())),
            });
        }
    }

    /// Shell text run as a child process in `cwd`: followed, or with `why` every
    /// file it writes refused. Its `cd` does not reach back out. `false` when the
    /// text does not parse, and nothing was done.
    fn child(&mut self, script: &str, cwd: Option<String>, why: Option<Why>) -> bool {
        let Ok(tree) = crate::syntax::parse(script) else {
            return false;
        };
        self.functions.extend(defined_functions(&tree.items));
        let parent = std::mem::replace(&mut self.cwd, cwd);
        // A child sees only what was exported, which this does not track, and
        // its `exit` ends only itself.
        let (vars, stopped) = (std::mem::take(&mut self.vars), self.stopped);
        self.inside(script, |run| match why {
            None => run.items(&tree.items),
            Some(why) => {
                for item in &tree.items {
                    if let Item::List(list) = item {
                        run.forget_list(list, why.clone());
                    }
                }
            }
        });
        self.cwd = parent;
        self.vars = vars;
        self.stopped = stopped;
        true
    }

    /// Follows a `cd`, which says where every path after it resolves. `false` for
    /// any other command.
    fn change_dir(&mut self, argv: &[Option<String>]) -> bool {
        if argv.first().and_then(Option::as_deref) != Some("cd") {
            return false;
        }
        // `-P` and `-L` choose how links resolve, which a lexical path
        // does not see; `cd -` goes back to where it came from, which this
        // does not keep.
        let operand = argv
            .iter()
            .skip(1)
            .find(|arg| !matches!(arg.as_deref(), Some("-P" | "-L" | "--")));
        self.cwd = match operand {
            Some(Some(to)) if to == "-" => None,
            Some(Some(to)) => self.resolve(to),
            None => Some(self.home.to_string()),
            Some(None) => None,
        };
        true
    }

    fn forget_command(&mut self, command: &Command, why: Why) {
        let before = self.seen();
        self.forget_command_with(command, why, true);
        self.folded(before, command);
    }

    /// `forget_command`, and with `deep` its bodies too; without, for a command
    /// whose inner commands are each forgotten on their own.
    fn forget_command_with(&mut self, command: &Command, why: Why, deep: bool) {
        // What its words run would run too.
        let words: Vec<&Word> = match &command.kind {
            CommandKind::Simple(simple) => simple
                .assignments
                .iter()
                .map(|a| &a.value)
                .chain(&simple.words)
                .collect(),
            CommandKind::For(it) => it.words.iter().collect(),
            CommandKind::Case(case) => vec![&case.word],
            CommandKind::Test(expr) => test_operands(expr),
            _ => Vec::new(),
        };
        self.expansions(
            words.into_iter().chain(redirect_words(&command.redirects)),
            Some(&why),
        );
        // Its own redirects and words are expanded before it runs, with the
        // bindings as they stand; what its body binds is cleared after. Found in
        // history: a group binding a loop variable, redirected to `"$WATCH"`,
        // lost its target and the earlier `: > "$WATCH"` stood as predicted.
        let targets = self.outputs(&command.redirects).unwrap_or_default();
        // What it prints into a redirect or a `$( )` around it is not known
        // either.
        if !prints_to_redirect(&command.redirects) {
            for path in self.sink.clone().unwrap_or_default() {
                self.write(&path, true, Err(why.clone()));
            }
            if let Some(buffer) = &mut self.buffer {
                *buffer = Err(why.clone());
            }
        }
        if let CommandKind::Simple(simple) = &command.kind {
            let argv: Vec<Option<String>> = simple.words.iter().map(|w| self.literal(w)).collect();
            if self.change_dir(&argv) {
                return;
            }
            match python_of(command) {
                Some(embedded) => {
                    let program = self.program(embedded);
                    self.python(program, Some(why.clone()));
                }
                None => self.forget_program_writes(simple, &command.redirects, Some(why.clone())),
            }
        }
        for target in targets {
            match target {
                Target::File { path, .. } | Target::Other(path) => {
                    self.write(&path, false, Err(why.clone()));
                }
                Target::Unnamed(_) => self.unnamed_write(why.clone()),
            }
        }
        // Whatever it bound, this did not see: those names, or every name
        // where which cannot be told.
        match bound_names(command) {
            Some(names) => {
                for name in names {
                    self.vars.remove(&name);
                }
            }
            None => self.vars.clear(),
        }
        // An exit that succeeds may have been taken; one that fails the call
        // leaves it unchecked, so the success assumed excludes it.
        if ends_with_success(command)
            || (deep
                // A subshell's exit ends only it; a function's body does not
                // run where it is defined.
                && !matches!(command.kind, CommandKind::Subshell(_) | CommandKind::Function(_))
                && bodies(&command.kind)
                    .into_iter()
                    .any(|body| any_command(body, &ends_with_success)))
        {
            self.maybe_stopped = true;
        }
        if !deep {
            return;
        }
        // A function's body runs where it is called, not here: an exit in it
        // stops nothing yet.
        let stopped = self.maybe_stopped;
        for items in bodies(&command.kind) {
            for item in items {
                if let Item::List(list) = item {
                    self.forget_list(list, why.clone());
                }
            }
        }
        if matches!(command.kind, CommandKind::Function(_)) {
            self.maybe_stopped = stopped;
        }
    }

    /// The paths a command names, in its words and in the assignments before it,
    /// as absolute paths: a whole word, or what follows `=` in one
    /// (`--out=dir`). Text with whitespace in it is not a path.
    fn told(&self, simple: &Simple, literal: &[Option<String>]) -> Vec<String> {
        let assigned = simple
            .assignments
            .iter()
            .filter_map(|assignment| self.literal(&assignment.value));
        literal
            .iter()
            .flatten()
            .cloned()
            .chain(assigned)
            .flat_map(|word| {
                let value = word.split_once('=').map(|(_, value)| value.to_string());
                std::iter::once(word).chain(value)
            })
            .filter(|word| !word.contains(char::is_whitespace) && looks_like_path(word))
            .filter_map(|word| self.resolve(&word))
            .collect()
    }

    /// The paths a text mentions, each run of path characters that looks like
    /// one: `e2e/a.ts` inside `[{"file":"e2e/a.ts"}]`.
    fn paths_in(&self, text: &str) -> Vec<String> {
        text.split(|c: char| !(c.is_alphanumeric() || "._/~-+@".contains(c)))
            .filter(|word| !word.is_empty() && looks_like_path(word))
            .filter_map(|word| self.resolve(word))
            .collect()
    }

    /// A word's value, when the text determines it: literal text, a home tilde,
    /// or a plain `$name` this run knows the binding of.
    fn literal(&self, word: &Word) -> Option<String> {
        let mut out = String::new();
        for (at, segment) in word.segments.iter().enumerate() {
            match &segment.kind {
                SegmentKind::Literal(text) => out.push_str(text),
                SegmentKind::Tilde(Tilde::Home) if at == 0 => out.push_str(self.home),
                SegmentKind::Parameter(parameter) if parameter.subscript.is_none() => {
                    out.push_str(&self.parameter(parameter)?);
                }
                // What it printed, its trailing newlines removed. Unquoted, it
                // is split and globbed: known only where that changes nothing.
                SegmentKind::Substitution(substitution) => {
                    let printed = self.substituted.get(&node(substitution))?.as_ref().ok()?;
                    let value = printed.trim_end_matches('\n');
                    let splits = value.is_empty()
                        || value.contains(|c: char| c.is_whitespace() || "*?[".contains(c));
                    if !substitution.quoted && splits {
                        return None;
                    }
                    out.push_str(value);
                }
                _ => return None,
            }
        }
        Some(out)
    }

    /// A heredoc body as the command receives it: an unquoted one expanded
    /// with the names this run knows.
    fn heredoc_text(&self, heredoc: &Heredoc) -> Option<String> {
        if heredoc.quoted {
            Some(heredoc.body.clone())
        } else {
            expand_body(&heredoc.body, |name| self.value(name))
        }
    }

    /// `python3 script.py args…` with the script's text in sight: the text, and
    /// `sys.argv` as Python gives it — the script as written, then its arguments.
    /// A flag before the script, or a word the text does not give, leaves it
    /// the unknown program it was.
    fn python_file(&mut self, argv: &[Option<String>]) -> Option<(String, Vec<String>)> {
        let words: Vec<String> = argv.iter().cloned().collect::<Option<_>>()?;
        let (head, rest) = words.split_first()?;
        let interpreter = basename(head);
        if interpreter != "python" && !interpreter.starts_with("python3") {
            return None;
        }
        let script = rest.first().filter(|word| !word.starts_with('-'))?;
        let path = self.resolve(script)?;
        match self.read(&path) {
            Held::Text(source) => Some((source, rest.to_vec())),
            _ => None,
        }
    }

    /// The Python program an embedding runs, its unquoted heredoc expanded
    /// with the names this run knows.
    fn program(&self, embedded: Embedded<'_>) -> Program {
        match (embedded.program, embedded.site) {
            (Program::Expands { written }, Site::Heredoc(heredoc)) => {
                match self.heredoc_text(heredoc) {
                    Some(source) => Program::Text {
                        tree: crate::syntax::python::parse(&source),
                        source,
                    },
                    None => Program::Expands { written },
                }
            }
            (program, _) => program,
        }
    }

    /// The value of a name this run knows: one the text bound, or `HOME` and
    /// `PWD`, which the run itself carries.
    fn value(&self, name: &str) -> Option<String> {
        match self.vars.get(name) {
            Some(Bound::To(value)) => Some(value.clone()),
            Some(Bound::Ending(_)) => None,
            None => match name {
                "HOME" => Some(self.home.to_string()),
                "PWD" => self.cwd.clone(),
                _ => None,
            },
        }
    }

    /// What a word ends in, from a slash, after the last of it that is not known.
    fn ending(&self, word: &Word) -> Option<String> {
        let mut end = String::new();
        for segment in word.segments.iter().rev() {
            let text = match &segment.kind {
                SegmentKind::Literal(text) => Some(text.clone()),
                SegmentKind::Parameter(parameter) => self.parameter(parameter),
                _ => None,
            };
            match text {
                Some(text) => end.insert_str(0, &text),
                None => break,
            }
        }
        end.starts_with('/').then_some(end)
    }

    /// A `$name` this run knows the value of, alone or under a prefix or
    /// suffix strip whose pattern the text spells out.
    fn parameter(&self, parameter: &Parameter) -> Option<String> {
        let value = self.value(&parameter.name)?;
        match &parameter.op {
            None => Some(value),
            Some(ParameterOp::StripPrefix { longest, pattern }) => {
                Some(strip(&value, &glob(pattern)?, Strip::Prefix, *longest))
            }
            Some(ParameterOp::StripSuffix { longest, pattern }) => {
                Some(strip(&value, &glob(pattern)?, Strip::Suffix, *longest))
            }
            Some(_) => None,
        }
    }

    fn resolve(&self, word: &str) -> Option<String> {
        resolve(word, self.cwd.as_deref(), self.home)
    }
}

/// What the text bound a name to.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Bound {
    To(String),
    /// To a value that is not known and ends in this: `$(nix build)/bin/a`. It names what
    /// is run, and no file.
    Ending(String),
}

/// One piece of a shell pattern: a character, `*`, or `?`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Piece {
    Char(char),
    Any,
    One,
}

/// A pattern word as pieces, when the text spells it out; a character class or
/// an expansion in it is not followed.
fn glob(word: &Word) -> Option<Vec<Piece>> {
    let mut out = Vec::new();
    for segment in &word.segments {
        match &segment.kind {
            SegmentKind::Literal(text) => out.extend(text.chars().map(Piece::Char)),
            SegmentKind::Glob(Glob::Any) => out.push(Piece::Any),
            SegmentKind::Glob(Glob::One) => out.push(Piece::One),
            _ => return None,
        }
    }
    Some(out)
}

/// Whether `pattern` matches all of `text`.
fn matches(pattern: &[Piece], text: &str) -> bool {
    let chars: Vec<char> = text.chars().collect();
    // The classic wildcard walk: on `*`, remember where to resume.
    let (mut p, mut t) = (0usize, 0usize);
    let mut star: Option<(usize, usize)> = None;
    while t < chars.len() {
        match pattern.get(p) {
            Some(Piece::Any) => {
                star = Some((p, t));
                p += 1;
            }
            Some(Piece::One) => {
                p += 1;
                t += 1;
            }
            Some(Piece::Char(c)) if *c == chars[t] => {
                p += 1;
                t += 1;
            }
            _ => match star {
                Some((sp, st)) => {
                    p = sp + 1;
                    t = st + 1;
                    star = Some((sp, st + 1));
                }
                None => return false,
            },
        }
    }
    pattern[p..].iter().all(|piece| *piece == Piece::Any)
}

#[derive(Debug, Clone, Copy)]
enum Strip {
    Prefix,
    Suffix,
}

/// `${x#pat}`, `${x##pat}`, `${x%pat}`, `${x%%pat}`: the value with the shortest
/// or longest matching prefix or suffix removed, or unchanged when none matches.
fn strip(value: &str, pattern: &[Piece], end: Strip, longest: bool) -> String {
    let mut cuts: Vec<usize> = (0..=value.len())
        .filter(|at| value.is_char_boundary(*at))
        .collect();
    // Shortest first for a prefix means ascending; for a suffix, descending.
    if matches!(end, Strip::Suffix) != longest {
        cuts.reverse();
    }
    for at in cuts {
        let (removed, kept) = match end {
            Strip::Prefix => (&value[..at], &value[at..]),
            Strip::Suffix => (&value[at..], &value[..at]),
        };
        if matches(pattern, removed) {
            return kept.to_string();
        }
    }
    value.to_string()
}

/// Builtins that bind names this cannot see the values of, or run text it has
/// not read.
const REBINDS: &[&str] = &[
    "read",
    "mapfile",
    "readarray",
    "declare",
    "typeset",
    "local",
    "export",
    "unset",
    "eval",
    "source",
    ".",
    "shift",
    "getopts",
    "let",
];

/// Where a command's output lands.
enum Target {
    /// Stdout into a file, replacing or appending.
    File { path: String, append: bool },
    /// Another descriptor into a file.
    Other(String),
    /// A file whose name could not be known.
    Unnamed(Why),
}

/// `cat -n`: every line, empty ones too, numbered right-aligned in six columns
/// and a tab; a last line without a newline keeps none.
fn numbered(text: &str) -> String {
    text.split_inclusive('\n')
        .enumerate()
        .map(|(at, line)| format!("{:>6}\t{line}", at + 1))
        .collect()
}

/// `echo` as bash's builtin runs it: words joined by spaces, then a newline.
fn echo(args: &[String]) -> Result<String, Why> {
    let mut newline = true;
    let mut rest = args;
    while let Some((first, tail)) = rest.split_first() {
        let flags = first
            .strip_prefix('-')
            .filter(|f| !f.is_empty() && f.chars().all(|c| "neE".contains(c)));
        let Some(flags) = flags else { break };
        if flags.contains('e') {
            return Err(Why::Option("echo -e".to_string()));
        }
        newline &= !flags.contains('n');
        rest = tail;
    }
    let mut out = rest.join(" ");
    if newline {
        out.push('\n');
    }
    Ok(out)
}

/// `printf` with a format alone: its escapes, and `%%`.
fn printf(args: &[String]) -> Result<String, Why> {
    let [format] = args else {
        return Err(Why::Option("printf with arguments".to_string()));
    };
    let mut out = String::new();
    let mut chars = format.chars();
    while let Some(c) = chars.next() {
        match c {
            '\\' => out.push(match chars.next() {
                Some('n') => '\n',
                Some('t') => '\t',
                Some('r') => '\r',
                Some('\\') => '\\',
                Some('"') => '"',
                Some('\'') => '\'',
                Some(other) => return Err(Why::Option(format!("printf \\{other}"))),
                None => '\\',
            }),
            '%' => match chars.next() {
                Some('%') => out.push('%'),
                Some(other) => return Err(Why::Option(format!("printf %{other}"))),
                None => return Err(Why::Option("printf %".to_string())),
            },
            c => out.push(c),
        }
    }
    Ok(out)
}

/// The command lists a compound carries.
fn bodies(kind: &CommandKind) -> Vec<&[Item]> {
    match kind {
        CommandKind::Simple(_) | CommandKind::Test(_) | CommandKind::Arithmetic(_) => Vec::new(),
        CommandKind::For(it) => vec![&it.body],
        CommandKind::ForArith(it) => vec![&it.body],
        CommandKind::While(it) => vec![&it.condition, &it.body],
        CommandKind::If(it) => {
            let mut out: Vec<&[Item]> = vec![&it.condition, &it.then];
            if let Some(otherwise) = &it.otherwise {
                out.push(otherwise);
            }
            out
        }
        CommandKind::Case(it) => it.arms.iter().map(|arm| arm.body.as_slice()).collect(),
        CommandKind::Subshell(items) | CommandKind::Group(items) => vec![items],
        CommandKind::Function(it) => vec![&it.body],
    }
}

/// Whether any command in `items`, at any depth, is one `wanted` says.
fn any_command(items: &[Item], wanted: &dyn Fn(&Command) -> bool) -> bool {
    items.iter().any(|item| match item {
        Item::List(list) => std::iter::once(&list.first)
            .chain(list.rest.iter().map(|link| &link.pipeline))
            .flat_map(|pipeline| &pipeline.commands)
            .any(|command| {
                wanted(command)
                    || bodies(&command.kind)
                        .into_iter()
                        .any(|body| any_command(body, wanted))
            }),
        Item::Comment(_) => false,
    })
}

/// An `exit` or `return` that may end the shell with success: bare, whose
/// status is the last command's, or `0`.
fn ends_with_success(command: &Command) -> bool {
    let CommandKind::Simple(simple) = &command.kind else {
        return false;
    };
    if !matches!(named(command), Some("exit" | "return")) {
        return false;
    }
    match simple.words.get(1).map(|word| word.segments.as_slice()) {
        None => true,
        Some([segment]) => match &segment.kind {
            SegmentKind::Literal(status) => status.trim() == "0",
            _ => true,
        },
        Some(_) => true,
    }
}

/// Every function name the text defines, however deep.
fn defined_functions(items: &[Item]) -> BTreeSet<String> {
    let mut names = BTreeSet::new();
    crate::syntax::visit::commands(items, &mut |command| {
        if let CommandKind::Function(function) = &command.kind {
            names.insert(function.name.clone());
        }
    });
    names
}

/// A simple command's name, when it is one literal word.
fn named(command: &Command) -> Option<&str> {
    let CommandKind::Simple(simple) = &command.kind else {
        return None;
    };
    match simple.words.first()?.segments.as_slice() {
        [segment] => match &segment.kind {
            SegmentKind::Literal(name) => Some(name),
            _ => None,
        },
        _ => None,
    }
}

/// Whether a compound runs a `cd` anywhere inside it.
fn moves(command: &Command) -> bool {
    bodies(&command.kind)
        .into_iter()
        .any(|body| any_command(body, &|command| named(command) == Some("cd")))
}

/// Whether a loop body leaves the loop or the shell early anywhere inside it,
/// which unrolling every iteration would not honour.
fn controls_flow(body: &[Item]) -> bool {
    any_command(body, &|command| {
        matches!(
            named(command),
            Some("break" | "continue" | "exit" | "return")
        )
    })
}

/// Whether a command this does not follow could bind a name: an assignment, a
/// builtin that binds, arithmetic, a loop's variable, or any of those inside.
/// The names a command binds: `None` where which cannot be told — a builtin
/// that binds names of its own choosing, arithmetic, a function.
fn bound_names(command: &Command) -> Option<BTreeSet<String>> {
    let mut names = BTreeSet::new();
    match &command.kind {
        CommandKind::Simple(simple) => {
            if named(command).is_some_and(|name| REBINDS.contains(&name) || name == "printf") {
                return None;
            }
            names.extend(simple.assignments.iter().map(|a| a.name.clone()));
        }
        CommandKind::Arithmetic(_) | CommandKind::ForArith(_) | CommandKind::Function(_) => {
            return None;
        }
        kind => {
            if let CommandKind::For(it) = kind {
                names.insert(it.name.clone());
            }
            for body in bodies(kind) {
                for item in body {
                    let Item::List(list) = item else { continue };
                    let pipelines =
                        std::iter::once(&list.first).chain(list.rest.iter().map(|l| &l.pipeline));
                    for command in pipelines.flat_map(|pipeline| &pipeline.commands) {
                        names.extend(bound_names(command)?);
                    }
                }
            }
        }
    }
    Some(names)
}

/// A file that did not end up holding what was predicted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Divergence {
    pub path: String,
    /// What the file was to hold, or `None` if it was to be removed.
    pub predicted: Option<String>,
    /// What the file held after the call, or `None` if it did not exist.
    pub actual: Option<String>,
}

/// Compare a prediction with the files as they were after the call. Every predicted
/// path must be in `after`; one that is not is not judged.
pub fn check(predicted: &[Written], after: &Files) -> Vec<Divergence> {
    predicted
        .iter()
        .filter_map(|written| {
            let actual = after.get(&written.path)?;
            (actual != &written.text).then(|| Divergence {
                path: written.path.clone(),
                predicted: written.text.clone(),
                actual: actual.clone(),
            })
        })
        .collect()
}

/// Git subcommands that rewrite files in the working tree, whatever they name:
/// `git checkout main` as much as `git checkout a.txt`.
const REWRITES_TREE: &[&str] = &[
    "checkout",
    "switch",
    "stash",
    "reset",
    "pull",
    "rebase",
    "merge",
    "cherry-pick",
    "revert",
    "apply",
    "am",
    "clean",
];

/// Test runners the tables read as checkers: each runs the project's own code.
const RUNS_TESTS: &[&str] = &["pytest", "vitest", "jest", "playwright", "ctest", "nextest"];

/// `git switch -c name` and `git checkout -b name` with no start point: a new
/// branch where HEAD is, which changes no file, a dirty one included.
fn makes_a_branch_here(argv: &[String]) -> bool {
    let words: Vec<&str> = innermost(argv).iter().map(String::as_str).collect();
    let Some(at) = words
        .iter()
        .position(|word| matches!(*word, "switch" | "checkout"))
    else {
        return false;
    };
    let rest: Vec<&str> = words[at + 1..]
        .iter()
        .copied()
        .filter(|word| !matches!(*word, "-q" | "--quiet"))
        .collect();
    match (words[at], rest.as_slice()) {
        ("switch", ["-c" | "--create", name]) | ("checkout", ["-b", name]) => {
            !name.starts_with('-')
        }
        _ => false,
    }
}

/// Whether the shell hands `word` on as one word whatever its expansions
/// hold: each of them is quoted, and nothing in it is a pattern or a list.
fn one_word(word: &Word) -> bool {
    word.segments.iter().all(|segment| match &segment.kind {
        SegmentKind::Literal(_) | SegmentKind::Tilde(_) | SegmentKind::Arithmetic(_) => true,
        SegmentKind::Parameter(parameter) => parameter.quoted,
        SegmentKind::Substitution(substitution) => substitution.quoted,
        _ => false,
    })
}

/// The name of a program that may write any file: one the tables do not know,
/// a script run from a file, or git rewriting the working tree.
fn writes_anything(op: &Op, argv: &[String]) -> Option<String> {
    match op {
        // `mktemp` makes only a path nobody had.
        Op::Unknown { .. } => Some(
            innermost(argv)
                .first()
                .map_or("", |head| basename(head))
                .to_string(),
        )
        .filter(|program| program != "mktemp"),
        Op::Run { script } => Some(basename(script).to_string()),
        Op::Opaque { name } => Some(name.clone()),
        Op::Git(GitOp::Other { subcommand })
            if REWRITES_TREE.contains(&subcommand.as_str()) && !makes_a_branch_here(argv) =>
        {
            Some(format!("git {subcommand}"))
        }
        Op::Nothing => runs_here(innermost(argv)),
        // A test runner writes nothing of its own, as the tables say, and runs
        // the project's tests, which write what they like.
        _ if innermost(argv)
            .first()
            .is_some_and(|head| RUNS_TESTS.contains(&basename(head))) =>
        {
            innermost(argv)
                .first()
                .map(|head| basename(head).to_string())
        }
        // A dot command that writes a file is sqlite3's own, not SQL's, and the
        // tables read no statement from an operand: the words are asked.
        Op::Sql { source, .. }
            if std::iter::once(source.as_str())
                .chain(argv.iter().map(String::as_str))
                .flat_map(str::lines)
                .any(|line| {
                    let line = line.trim_start();
                    [".output", ".once", ".save", ".backup", ".excel"]
                        .iter()
                        .any(|dot| line.starts_with(dot))
                }) =>
        {
            Some("sqlite3".to_string())
        }
        _ => None,
    }
}

/// A program the shell tables file as touching no files may still write one:
/// that is an attribution, not a claim about writes. Named as an unknown
/// program unless the evaluator's own list says it writes nothing here.
fn runs_here(argv: &[String]) -> Option<String> {
    let (head, rest) = argv.split_first()?;
    let program = basename(head);
    if WRITES_NOTHING.contains(&program) {
        return None;
    }
    // A finder writes nothing until it is told to act on what it finds.
    if program == "find" {
        let acts = [
            "-delete", "-exec", "-execdir", "-ok", "-okdir", "-fprint", "-fprint0", "-fls",
        ];
        let acts = rest
            .iter()
            .any(|word| acts.contains(&word.as_str()) || word.starts_with("-fprintf"));
        return acts.then(|| "find".to_string());
    }
    // `python3 -m json.tool` reading stdin prints, and writes only an outfile.
    if matches!(program, "python" | "python3")
        && let [m, module, flags @ ..] = rest
        && (m.as_str(), module.as_str()) == ("-m", "json.tool")
        && flags.iter().all(|word| word.starts_with('-'))
    {
        return None;
    }
    // The subcommands that write nothing here, and the flags before a
    // subcommand that take a value.
    let (harmless, valued): (&[&str], &[&str]) = match program {
        "adb" => (
            &[
                "shell",
                "logcat",
                "devices",
                "connect",
                "disconnect",
                "reconnect",
                "forward",
                "reverse",
                "install",
                "install-multiple",
                "uninstall",
                "exec-out",
                "push",
                "get-state",
                "get-serialno",
                "wait-for-device",
                "mdns",
                "version",
                "kill-server",
                "start-server",
            ],
            &["-s", "-t", "-H", "-P", "-L"],
        ),
        "gh" => (
            &["run", "api", "pr", "issue", "search", "workflow", "auth"],
            &["-R", "--repo"],
        ),
        "systemctl" => (
            &[
                "is-active",
                "is-enabled",
                "is-failed",
                "is-system-running",
                "status",
                "show",
                "cat",
                "list-units",
                "list-timers",
                "list-unit-files",
            ],
            &["-H", "--host", "-M", "--machine"],
        ),
        // Starting a job is classified apart, as an unknown program.
        "launchctl" => (
            &[
                "list",
                "print",
                "print-disabled",
                "bootout",
                "remove",
                "unload",
                "disable",
                "enable",
            ],
            &[],
        ),
        // A build writes under its build directory by convention, as
        // `cargo build` does under `target`; running the project's code does not.
        "cargo" => (
            &[
                "build", "check", "clippy", "doc", "tree", "metadata", "version",
            ],
            &["-C", "--manifest-path", "--config", "-Z"],
        ),
        "lake" => (&["build"], &["-d", "--dir", "-f", "--file"]),
        "swift" => (&["build"], &[]),
        "ng" => (&["build"], &[]),
        "nix" => (
            &[
                "eval",
                "path-info",
                "log",
                "search",
                "why-depends",
                "hash",
                "flake",
            ],
            &["--option", "--extra-experimental-features"],
        ),
        "pnpm" | "npm" | "yarn" => (
            &[
                "list", "ls", "why", "outdated", "view", "info", "help", "root", "bin",
            ],
            &["-C", "--dir", "--prefix"],
        ),
        "docker" => (
            &["ps", "info", "version", "images", "inspect", "logs"],
            &["-H", "--host", "--context"],
        ),
        "kubectl" => (
            &[
                "get",
                "describe",
                "logs",
                "top",
                "version",
                "rollout",
                "scale",
                "delete",
                "apply",
                "annotate",
                "label",
                "explain",
                "api-resources",
                "wait",
                "auth",
                "events",
            ],
            &[
                "-n",
                "--namespace",
                "--context",
                "--kubeconfig",
                "-l",
                "--selector",
            ],
        ),
        _ => return Some(program.to_string()),
    };
    let mut words = rest.iter();
    let sub = loop {
        match words.next() {
            Some(word) if valued.contains(&word.as_str()) => {
                words.next();
            }
            Some(word) if word.starts_with('-') => {}
            word => break word,
        }
    };
    // `gh run download` and `gh pr checkout` write here, under subcommands
    // that otherwise only read; `nix flake` only asks with these three.
    let then = words.next().map(String::as_str);
    let writes = matches!(
        (program, sub.map(String::as_str), then),
        ("gh", Some("run"), Some("download")) | ("gh", Some("pr"), Some("checkout"))
    ) || (program, sub.map(String::as_str)) == ("nix", Some("flake"))
        && !matches!(then, Some("show" | "metadata" | "info"));
    match sub {
        Some(sub) if harmless.contains(&sub.as_str()) && !writes => None,
        Some(sub) => Some(format!("{program} {sub}")),
        None => Some(program.to_string()),
    }
}

/// Where `mktemp`'s paths are put: a NUL is in no real path, so nothing here
/// is a file anybody predicts, asks for or checks.
const FRESH: &str = "/\u{0}fresh";

/// A stand-in for a working directory this could not follow; a NUL is in no
/// real path.
const NOWHERE: &str = "/\u{0}nowhere";

fn fresh(path: &str) -> bool {
    path.strip_prefix(FRESH)
        .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
}

/// Programs that write no file here, whatever they are told: the shell's own
/// words, and what asks about processes, the network, the machine or the time.
/// `verified_cli` opens no file at all (`health/lean/ServeEntry.lean`), and
/// `task` talks to a server. `mkdir` and `rmdir` change listings, which are
/// followed apart.
const WRITES_NOTHING: &[&str] = &[
    "sleep",
    "break",
    "continue",
    "exit",
    "return",
    "true",
    "false",
    ":",
    "set",
    "unset",
    "export",
    "local",
    "shift",
    "wait",
    "jobs",
    "disown",
    "read",
    "readonly",
    "declare",
    "typeset",
    "alias",
    "hash",
    "type",
    "which",
    "getopts",
    "let",
    "for",
    "done",
    "fi",
    "esac",
    "case",
    "in",
    "select",
    "function",
    "[",
    "[[",
    "test",
    "echo",
    "printf",
    "id",
    "whoami",
    "hostname",
    "uptime",
    "pwd",
    "date",
    "seq",
    "basename",
    "dirname",
    "tr",
    "rev",
    "yes",
    "df",
    "nproc",
    "uname",
    "sw_vers",
    "clear",
    "ps",
    "pgrep",
    "kill",
    "pkill",
    "killall",
    "lsof",
    "top",
    "nc",
    "ping",
    "dig",
    "ss",
    "wg",
    "journalctl",
    "dmesg",
    "nixos-version",
    "mysqladmin",
    "mariadb-admin",
    "verified_cli",
    "task",
    "ssh",
    "mkdir",
    "rmdir",
    "pushd",
    "popd",
];

/// `sys.argv` for a Python program run straight from its interpreter:
/// `python3 - a b` gives `['-', 'a', 'b']`, `python3 -c code a` gives
/// `['-c', 'a']`, a bare `python3` reading stdin `['']`. A flag, a wrapper,
/// or a word the text does not give leaves it unknown.
fn python_argv(argv: &[Option<String>]) -> Option<Vec<String>> {
    let words: Vec<&str> = argv.iter().map(Option::as_deref).collect::<Option<_>>()?;
    let (head, rest) = words.split_first()?;
    let interpreter = basename(head);
    if interpreter != "python" && !interpreter.starts_with("python3") {
        return None;
    }
    let (first, args) = match rest {
        [] => ("", &[][..]),
        ["-", args @ ..] => ("-", args),
        ["-c", _, args @ ..] => ("-c", args),
        _ => return None,
    };
    Some(
        std::iter::once(first)
            .chain(args.iter().copied())
            .map(str::to_string)
            .collect(),
    )
}

/// A `$( )` node's identity while its tree lives: where it is. Every word
/// expanded records its substitutions afresh, so an address a dropped tree
/// once had is overwritten before it is read.
fn node(substitution: &crate::syntax::ast::Substitution) -> usize {
    std::ptr::from_ref(substitution) as usize
}

/// The words a redirect list expands: its file targets.
fn redirect_words(redirects: &[Redirect]) -> impl Iterator<Item = &Word> {
    redirects
        .iter()
        .filter_map(|redirect| match &redirect.target {
            RedirectTarget::File(word) => Some(word),
            _ => None,
        })
}

/// A `[[ ]]` test's operands.
fn test_operands(expr: &TestExpr) -> Vec<&Word> {
    match expr {
        TestExpr::Unary { operand, .. } => vec![operand],
        TestExpr::Binary { left, right, .. } => vec![left, right],
        TestExpr::Not(inner) => test_operands(inner),
        TestExpr::And(a, b) | TestExpr::Or(a, b) => {
            let mut words = test_operands(a);
            words.extend(test_operands(b));
            words
        }
    }
}

/// Whether an unquoted heredoc runs a command as it expands: its body is text
/// here, not a tree, so what it runs is not followed.
fn heredoc_runs(redirects: &[Redirect]) -> bool {
    redirects.iter().any(|redirect| match &redirect.target {
        RedirectTarget::Here(heredoc) => {
            !heredoc.quoted && (heredoc.body.contains("$(") || heredoc.body.contains('`'))
        }
        _ => false,
    })
}

/// Whether a redirect list sends stdout somewhere: `>`, `>>`, `>|`, `&>`,
/// `&>>`, `1>&2`.
fn prints_to_redirect(redirects: &[Redirect]) -> bool {
    redirects.iter().any(|redirect| {
        matches!(
            (redirect.op, redirect.fd),
            (
                RedirectOp::Write | RedirectOp::Append | RedirectOp::Clobber | RedirectOp::DupOut,
                Some(1),
            ) | (
                RedirectOp::Both | RedirectOp::BothAppend | RedirectOp::BothWord,
                _
            )
        )
    })
}

/// Whether stderr was pointed at the pipe before stdout was sent elsewhere:
/// `tool 2>&1 >/dev/null | …` pipes what the program says on stderr, which is
/// not modelled.
fn errors_reach_the_pipe(redirects: &[Redirect]) -> bool {
    let Some(away) = redirects
        .iter()
        .position(|redirect| prints_to_redirect(std::slice::from_ref(redirect)))
    else {
        return false;
    };
    redirects[..away].iter().any(|redirect| {
        (redirect.op, redirect.fd) == (RedirectOp::DupOut, Some(2))
            && matches!(redirect.target, RedirectTarget::Fd(1))
    })
}

/// Commands that print nothing when they succeed, which the prediction
/// assumes: a builtin that binds or moves, and a file utility without `-v`.
fn quiet(name: Option<&str>, argv: &[Option<String>]) -> bool {
    const BUILTINS: &[&str] = &["unset", "shift", "exit", "return"];
    // Without operands, or asked to, these list what they hold.
    const LISTING: &[&str] = &["set", "export", "declare", "typeset", "local"];
    const UTILITIES: &[&str] = &["rm", "mkdir", "cp", "mv", "touch", "chmod", "ln", "rmdir"];
    let args: Vec<Option<&str>> = argv.iter().skip(1).map(Option::as_deref).collect();
    match name {
        Some(name) if BUILTINS.contains(&name) => true,
        // `cd -` prints where it went.
        Some("cd") => args.first() != Some(&Some("-")),
        Some(name) if LISTING.contains(&name) => {
            !args.is_empty()
                && !args.contains(&Some("-p"))
                && !matches!(args.last(), Some(Some("-o" | "+o")))
        }
        Some(name) if UTILITIES.contains(&name) => argv.iter().skip(1).all(|arg| {
            arg.as_deref().is_some_and(|arg| {
                !(arg.starts_with('-') && !arg.starts_with("--") && arg.contains('v'))
                    && arg != "--verbose"
            })
        }),
        _ => false,
    }
}

/// The directory a glob's matches all lie under — the path up to its first
/// pattern character — or `None` for a path with none.
fn glob_root(path: &str) -> Option<&str> {
    let at = path.find(['*', '?', '['])?;
    Some(path[..at].rfind('/').map_or("", |slash| &path[..slash]))
}

/// Whether Apple's Python 3.9 refuses this script on its standard input: it
/// reads a line 1,023 bytes at a time, and a character cut by the end of one is
/// "Non-UTF-8 code". A newer Python reads it, but which one runs is not in the text.
fn cut_on_input(source: &str) -> bool {
    const PIECE: usize = 1023;
    source.lines().any(|line| {
        (PIECE..line.len())
            .step_by(PIECE)
            .any(|end| !line.is_char_boundary(end))
    })
}
