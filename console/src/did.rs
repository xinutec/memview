//! What was done for each message of the person's, from it to their next: the
//! files changed, the checks run and what each answered, the commits, and what
//! was done outside the files.
//!
//! Folded when asked, from three things that only grow — the transcript, what the
//! console predicted each call to change, and whether it did ([`crate::edits`]) —
//! and from git, for what a commit holds. Nothing is stored; a fold is kept in
//! memory and read on from where it got to. A transcript runs to gigabytes, so
//! one starts at the message asked about, never at the file's head.
//!
//! **Git says what changed and the reader says who changed it.** A file is a
//! call's only when the console saw it end as predicted, or an edit tool said so;
//! one a commit holds that no call explains is listed as that.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::io::{BufRead as _, Seek as _};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use parking_lot::Mutex;
use reader::checks::{Answer, Check, answers};
use reader::outside::Outside;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::call::Call;
use crate::edits::{Edited, Hunk};
use crate::protocol::{Ended, Event, Timed};

/// What was done for one message.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
pub struct Done {
    /// The byte its message begins at in the transcript: what to ask for it by.
    pub at: u64,
    /// The message's id, which its own row carries.
    pub message: String,
    /// Enough of it to recognise.
    pub said: String,
    /// No message comes after it, so more may be done for it.
    pub latest: bool,
    /// When the first call began, and the last one ended.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub from: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub to: Option<i64>,
    pub calls: usize,
    pub failed: usize,
    /// Without a result: still running, or, under a message that is not the
    /// latest, stopped before they had one.
    pub running: usize,
    pub changed: Vec<Changed>,
    pub checked: Vec<Checked>,
    pub commits: Vec<Commit>,
    pub outside: Vec<Act>,
}

/// One file, over every call that changed it.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
pub struct Changed {
    pub path: String,
    /// The repository it is in, by its directory's name.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub repo: Option<String>,
    /// Lines, over the whole of it: what one call wrote and a later one took back
    /// is in neither.
    pub added: usize,
    pub removed: usize,
    /// The calls that changed it; none when it is known only from a commit, and a
    /// step nobody could follow changed it.
    pub calls: Vec<String>,
    /// The change itself. Sent for one message, not in a list.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(feature = "ts", ts(as = "Option<Vec<Hunk>>", optional))]
    pub hunks: Vec<Hunk>,
}

/// One check, over every time it ran.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
pub struct Checked {
    pub name: String,
    pub runs: Vec<Ran>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
pub struct Ran {
    pub call: String,
    /// Absent when what it answered could not be read.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub ok: Option<bool>,
    /// In a few words, where it used any: `69 passed`.
    #[serde(skip_serializing_if = "String::is_empty")]
    #[cfg_attr(feature = "ts", ts(as = "Option<String>", optional))]
    pub says: String,
}

/// One commit, in git's own words.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
pub struct Commit {
    pub sha: String,
    pub subject: String,
    /// The repository, by its directory's name.
    pub repo: String,
    pub files: usize,
    pub call: String,
}

/// One act outside the files, with everything it was done to.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
pub struct Act {
    pub did: String,
    pub on: Vec<String>,
    /// Each call that did it, as often as it did.
    pub calls: Vec<String>,
    /// How many of those calls failed: whether the act was done is not known.
    pub failed: usize,
}

/// What was done for one message, with the calls it names, for opening them.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
pub struct Told {
    pub did: Done,
    /// As the transcript has them: each call, its result, and what it was
    /// predicted to change.
    pub events: Vec<Timed>,
}

/// Whose doings, and where they are written down.
pub struct Of<'a> {
    pub session: &'a str,
    pub transcript: &'a Path,
    /// [`crate::edits::edits_root`].
    pub edits: &'a Path,
}

/// Every session's fold, by its id.
#[derive(Default)]
pub struct Dids {
    held: Mutex<BTreeMap<String, Held>>,
}

/// The end of one transcript, as it was asked about from byte `asked`.
struct Held {
    asked: u64,
    fold: Arc<Mutex<Fold>>,
}

impl Dids {
    /// What was done for each message of a stretch of the transcript: from the one
    /// byte `from` is in the middle of, to the last that begins before `to`, or to
    /// its end. Blocking.
    ///
    /// The transcript's end is kept, and read on; an older stretch does not
    /// change, so it is read for whoever asks.
    pub fn since(&self, of: &Of, from: u64, to: Option<u64>) -> Vec<Done> {
        let fold = match to {
            Some(_) => Arc::new(Mutex::new(Fold::new(of, began(of.transcript, from), to))),
            None => self.open(of, from),
        };
        let mut fold = fold.lock();
        fold.read_on();
        // One held may begin further back.
        let first = fold.messages.iter().rposition(|one| one.at <= from);
        let mut all: Vec<Done> = Vec::new();
        for nth in first.unwrap_or(0)..fold.messages.len() {
            let Message { at, calls, .. } = &fold.messages[nth];
            if to.is_none_or(|to| *at < to) && !calls.is_empty() {
                all.push(fold.tell(nth));
            }
        }
        for changed in all.iter_mut().flat_map(|did| &mut did.changed) {
            changed.hunks.clear();
        }
        all
    }

    /// What was done for the message that begins at byte `at`. Blocking.
    pub fn one(&self, of: &Of, at: u64) -> Option<Told> {
        let held = self
            .held
            .lock()
            .get(of.session)
            .map(|held| Arc::clone(&held.fold));
        if let Some(told) = held.and_then(|fold| fold.lock().told(at)) {
            return Some(told);
        }
        let mut fold = Fold::new(of, at, Some(at + 1));
        let told = fold.told(at)?;
        if told.did.latest {
            // It reaches the transcript's end, and will be asked for again.
            fold.to = None;
            self.hold(of, at, fold);
        }
        Some(told)
    }

    /// The fold of a transcript's end that covers byte `from`, begun again when the
    /// one held begins later.
    fn open(&self, of: &Of, from: u64) -> Arc<Mutex<Fold>> {
        if let Some(held) = self.held.lock().get(of.session)
            && held.asked <= from
        {
            return Arc::clone(&held.fold);
        }
        self.hold(of, from, Fold::new(of, began(of.transcript, from), None))
    }

    /// Keep this fold, unless one that covers more came first.
    fn hold(&self, of: &Of, asked: u64, fold: Fold) -> Arc<Mutex<Fold>> {
        let fresh = Held {
            asked,
            fold: Arc::new(Mutex::new(fold)),
        };
        let mut held = self.held.lock();
        match held.get(of.session) {
            Some(known) if known.asked <= asked => {}
            _ => drop(held.insert(of.session.to_string(), fresh)),
        }
        Arc::clone(&held[of.session].fold)
    }

    /// Forget a conversation this console no longer holds.
    pub fn forget(&self, session: &str) {
        self.held.lock().remove(session);
    }
}

/// Where the message begins that byte `from` is in the middle of, or `from` itself
/// where none is near.
fn began(transcript: &Path, from: u64) -> u64 {
    /// The longest work for one message seen is half this.
    const FURTHEST: u64 = 512 * 1024 * 1024;
    let begins = |line: &str| {
        let events = crate::protocol::read_recorded(line);
        events.iter().any(|event| message(event).is_some())
    };
    crate::past::last_line(transcript, from, FURTHEST, begins).unwrap_or(from)
}

/// The id and the words of a message of the person's, if an event is one.
fn message(event: &Event) -> Option<(&str, &str)> {
    match event {
        Event::Prompt { text, id } | Event::Shown { text, id, .. } => Some((id.as_deref()?, text)),
        _ => None,
    }
}

/// A file that only grows, read on from where it was last read to.
struct Tail {
    path: PathBuf,
    through: u64,
}

impl Tail {
    /// Each whole line since the last time, with the byte it begins at, until one
    /// is the last wanted. A half-written last line is left.
    fn each(&mut self, mut more: impl FnMut(u64, &str) -> bool) {
        let Ok(mut file) = std::fs::File::open(&self.path) else {
            return;
        };
        if file.seek(std::io::SeekFrom::Start(self.through)).is_err() {
            return;
        }
        let mut lines = std::io::BufReader::with_capacity(1 << 20, file);
        let mut line = Vec::new();
        loop {
            line.clear();
            let read = lines.read_until(b'\n', &mut line).unwrap_or(0) as u64;
            if read == 0 || !line.ends_with(b"\n") {
                return;
            }
            let at = self.through;
            self.through += read;
            if !more(at, &String::from_utf8_lossy(&line)) {
                return;
            }
        }
    }
}

/// One message and the calls made for it, in order.
struct Message {
    at: u64,
    /// When it was said, in epoch milliseconds.
    when: Option<i64>,
    id: String,
    said: String,
    calls: Vec<Called>,
}

/// One call, and what was read of it.
#[derive(Default)]
struct Called {
    id: String,
    /// The call as the transcript has it, then its result.
    events: Vec<Timed>,
    /// `None` until it ends; a call left in the background ends with its task.
    ok: Option<bool>,
    ended: Option<i64>,
    checks: Vec<Check>,
    answers: Vec<Option<Answer>>,
    outside: Vec<Outside>,
    commits: Vec<reader::outside::Commit>,
    /// Where its steps ran, for a commit a script of its made.
    dirs: Vec<String>,
    /// What an edit tool says it changed.
    patch: Vec<Hunk>,
    /// Abbreviated commit ids it printed, each perhaps one it made; and those git
    /// printed as made.
    shas: Vec<String>,
    made: Vec<String>,
    /// Files it read, which may hold what an earlier call printed.
    reads: Vec<String>,
    /// Where a call left in the background prints to.
    output: Option<String>,
}

struct Fold {
    home: String,
    /// Where the messages asked about end, when they do; and whether that end was
    /// reached.
    to: Option<u64>,
    over: bool,
    rows: Tail,
    /// What each call was predicted to change, and which of it was seen to.
    predicted: Tail,
    outcomes: Tail,
    session: String,
    messages: Vec<Message>,
    /// Where each call is: its message, and its place under it.
    calls: HashMap<String, (usize, usize)>,
    /// The call each background task is of.
    tasks: HashMap<String, String>,
    /// The call whose output each file holds.
    outputs: HashMap<String, String>,
    hunks: HashMap<String, Vec<Hunk>>,
    agreed: HashMap<String, HashSet<String>>,
    /// Git's answers, by directory and id: a commit does not change.
    shown: HashMap<(String, String), Option<Shown>>,
    roots: HashMap<PathBuf, Option<PathBuf>>,
}

/// What git says of one commit.
#[derive(Clone)]
struct Shown {
    at: i64,
    sha: String,
    subject: String,
    root: String,
    files: Vec<(String, usize, usize)>,
}

/// The fields of a transcript line this reads beside its [`Event`]s.
#[derive(Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct Row {
    cwd: Option<String>,
    tool_use_result: Value,
}

/// One row of `outcomes.jsonl`, as far as this reads it.
#[derive(Deserialize)]
struct Outcome {
    call: String,
    path: String,
    outcome: String,
}

impl Fold {
    fn new(of: &Of, from: u64, to: Option<u64>) -> Self {
        let tail = |path: PathBuf, through| Tail { path, through };
        Self {
            home: std::env::var("HOME").unwrap_or_default(),
            to,
            over: false,
            rows: tail(of.transcript.to_path_buf(), from),
            predicted: tail(crate::edits::file(of.edits, of.session), 0),
            outcomes: tail(crate::edits::outcomes(of.edits), 0),
            session: of.session.to_string(),
            messages: Vec::new(),
            calls: HashMap::new(),
            tasks: HashMap::new(),
            outputs: HashMap::new(),
            hunks: HashMap::new(),
            agreed: HashMap::new(),
            shown: HashMap::new(),
            roots: HashMap::new(),
        }
    }

    /// Read what was written since the last time.
    fn read_on(&mut self) {
        let mut rows = std::mem::replace(&mut self.rows, Tail::none());
        rows.each(|at, line| {
            self.row(at, line);
            !self.done(at)
        });
        self.rows = rows;
        // The record holds the session's whole past, in order: what is read here
        // begins at the first call known. Until one is, it is looked for again.
        let mut begun = self.predicted.through > 0;
        let (calls, hunks, agreed) = (&self.calls, &mut self.hunks, &mut self.agreed);
        self.predicted.each(|_, line| {
            let named = line.strip_prefix(r#"{"call":""#);
            let call = named.and_then(|rest| rest.split('"').next());
            begun = begun || call.is_some_and(|call| calls.contains_key(call));
            if begun && let Ok(Edited { call, hunks: new }) = serde_json::from_str(line) {
                hunks.insert(call, new);
            }
            true
        });
        if !begun {
            self.predicted.through = 0;
        }
        let session = &self.session;
        self.outcomes.each(|_, line| {
            if line.contains(session.as_str())
                && let Ok(row) = serde_json::from_str::<Outcome>(line)
                && row.outcome == "agreed"
            {
                agreed.entry(row.call).or_default().insert(row.path);
            }
            true
        });
    }

    /// Whether every message asked about has been read, and each of its calls has
    /// ended: one left in the background may end under a later message.
    fn done(&mut self, at: u64) -> bool {
        /// How far past them to look for that.
        const PAST: u64 = 64 * 1024 * 1024;
        let Some(to) = self.to else {
            return false;
        };
        if self.messages.last().is_none_or(|last| last.at < to) {
            return false;
        }
        let mut mine = self.messages.iter().filter(|one| one.at < to);
        self.over =
            at > to + PAST || mine.all(|one| one.calls.iter().all(|call| call.ok.is_some()));
        if self.over {
            self.messages.retain(|one| one.at < to);
        }
        self.over
    }

    /// The message that begins at byte `at`, read as far as it goes.
    fn told(&mut self, at: u64) -> Option<Told> {
        self.read_on();
        let nth = self.messages.iter().position(|one| one.at == at)?;
        let did = self.tell(nth);
        let events = self.events(nth, &did);
        Some(Told { did, events })
    }

    fn row(&mut self, begins: u64, line: &str) {
        // Most of a transcript is requests kept whole, megabytes each.
        const KINDS: [&str; 4] = ["user", "assistant", "attachment", "queue-operation"];
        let mut kinds = KINDS.iter().map(|kind| format!(r#""type":"{kind}""#));
        if !kinds.any(|kind| line.contains(&kind)) {
            return;
        }
        let Ok(row) = serde_json::from_str::<Row>(line) else {
            return;
        };
        let at = crate::protocol::recorded_at(line);
        // A compaction copies the last stretch in again below it, with the times it
        // had: what is older than the first message read here is an earlier one's.
        let first = self.messages.first().and_then(|first| first.when);
        if at.zip(first).is_some_and(|(at, first)| at < first) {
            return;
        }
        for event in crate::protocol::read_recorded(line) {
            if let Some((id, text)) = message(&event) {
                // Or one read already, copied in again.
                if !self.messages.iter().any(|one| one.id == id) {
                    self.messages.push(Message {
                        at: begins,
                        when: at,
                        id: id.to_string(),
                        said: crate::past::sign(text),
                        calls: Vec::new(),
                    });
                }
                continue;
            }
            match event {
                Event::Tool { .. } => self.called(Timed { at, event }, row.cwd.as_deref()),
                Event::ToolResult { .. } => self.returned(Timed { at, event }, line, &row),
                Event::Background { tool, task, status } => {
                    let call = tool.or_else(|| self.tasks.get(&task?).cloned());
                    if let Some(call) = call {
                        self.ended(&call, status, at);
                    }
                }
                _ => {}
            }
        }
    }

    fn call(&mut self, id: &str) -> Option<&mut Called> {
        let (message, at) = *self.calls.get(id)?;
        self.messages[message].calls.get_mut(at)
    }

    fn called(&mut self, timed: Timed, cwd: Option<&str>) {
        let Event::Tool { id, name, does, .. } = &timed.event else {
            return;
        };
        // One made before the first message read here is an earlier one's.
        let Some(last) = self.messages.len().checked_sub(1) else {
            return;
        };
        if self.calls.contains_key(id) {
            return;
        }
        let mut call = Called {
            id: id.clone(),
            ..Called::default()
        };
        match does {
            Call::Bash { command, .. } => self.read_command(&mut call, command, cwd),
            Call::Other { shown, .. } if name == "Read" => call.reads.push(shown.clone()),
            _ => call.outside.extend(reader::outside::of_tool(name)),
        }
        self.calls
            .insert(id.clone(), (last, self.messages[last].calls.len()));
        call.events.push(timed);
        self.messages[last].calls.push(call);
    }

    /// What the text of a command says it checks, commits, reads and does outside.
    fn read_command(&self, call: &mut Called, command: &str, cwd: Option<&str>) {
        let Ok(script) = reader::syntax::parse(command) else {
            return;
        };
        let ran = reader::project::run_out(&script);
        let steps = reader::shell_files::trace(&ran, cwd, &self.home).steps;
        call.checks = reader::checks::of(&script, &steps);
        call.answers = vec![None; call.checks.len()];
        for step in &steps {
            call.outside.extend(reader::outside::of(step));
            call.commits
                .extend(reader::outside::commit(step, &self.home));
            if let Some(dir) = &step.cwd
                && !call.dirs.contains(dir)
            {
                call.dirs.push(dir.clone());
            }
            let read = step.files.iter().filter(|file| !file.write);
            call.reads.extend(read.map(|file| file.path.clone()));
        }
    }

    fn returned(&mut self, timed: Timed, line: &str, row: &Row) {
        let Event::ToolResult { id, ok, .. } = &timed.event else {
            return;
        };
        let (id, ok, at) = (id.clone(), *ok, timed.at);
        let Some(printed) = crate::protocol::printed(line, &id) else {
            return;
        };
        let answer = &row.tool_use_result;
        let text = |key: &str| answer.get(key).and_then(Value::as_str);
        // The model saw the head of a long output; the rest is in a file.
        let printed = text("persistedOutputPath")
            .and_then(|path| whole(Path::new(path)))
            .unwrap_or(printed);
        let patch = patched(answer);
        let Some(call) = self.call(&id) else {
            return;
        };
        call.events.push(timed);
        call.patch = patch;
        // The CLI reads git's words too, where it saw them.
        let made = answer
            .pointer("/gitOperation/commit/sha")
            .and_then(Value::as_str);
        let made = made.filter(|id| abbreviates(id));
        call.made.extend(made.map(str::to_string));
        if let Some(task) = text("backgroundTaskId") {
            let output = text("backgroundOutputPath")
                .or_else(|| {
                    let (_, after) = printed.split_once("Output is being written to: ")?;
                    Some(after.split_whitespace().next()?.trim_end_matches('.'))
                })
                .map(str::to_string);
            call.output.clone_from(&output);
            self.tasks.insert(task.to_string(), id.clone());
            self.outputs.extend(output.map(|output| (output, id)));
            return;
        }
        call.ended = at;
        call.ok = Some(ok);
        call.hear(&printed, Some(ok));
        let (reads, logs) = (std::mem::take(&mut call.reads), call.logs());
        let tools: Vec<_> = call.checks.iter().map(|check| check.tool).collect();
        self.outputs
            .extend(logs.into_iter().map(|log| (log, id.clone())));
        // What it read may be what an earlier call printed.
        for read in reads {
            let Some(earlier) = self.outputs.get(&read).filter(|call| **call != id).cloned() else {
                continue;
            };
            if let Some(call) = self.call(&earlier)
                && !call.checks.iter().any(|check| tools.contains(&check.tool))
            {
                call.hear(&printed, None);
            }
        }
    }

    /// A call left in the background is over: what it printed is in its file, while
    /// that lasts.
    fn ended(&mut self, id: &str, status: Option<Ended>, at: Option<i64>) {
        let Some(call) = self.call(id) else {
            return;
        };
        let printed = call.output.as_ref().and_then(|path| whole(Path::new(path)));
        let ok = status == Some(Ended::Completed);
        call.ended = at;
        call.ok = Some(ok);
        call.hear(&printed.unwrap_or_default(), Some(ok));
        let logs = call.logs();
        self.outputs
            .extend(logs.into_iter().map(|log| (log, id.to_string())));
    }

    /// The whole of what was done for the message at `at`.
    fn tell(&mut self, at: usize) -> Done {
        let mut files: Vec<(String, Net)> = Vec::new();
        let mut checked: Vec<Checked> = Vec::new();
        let mut commits: Vec<Commit> = Vec::new();
        let mut outside: Vec<Act> = Vec::new();
        let mut held: Vec<(String, usize, usize)> = Vec::new();
        for nth in 0..self.messages[at].calls.len() {
            for shown in self.committed(at, nth) {
                // One made again, amended or after a reset, stands for the first.
                let repo = leaf(&shown.root).to_string();
                let again =
                    |known: &&mut Commit| known.repo == repo && known.subject == shown.subject;
                if let Some(known) = commits.iter_mut().find(again) {
                    known.sha = shown.sha;
                    known.files = shown.files.len();
                    continue;
                }
                commits.push(Commit {
                    sha: shown.sha,
                    subject: shown.subject,
                    repo,
                    files: shown.files.len(),
                    call: self.messages[at].calls[nth].id.clone(),
                });
                let root = shown.root;
                held.extend(
                    shown
                        .files
                        .into_iter()
                        .map(|(path, added, removed)| (format!("{root}/{path}"), added, removed)),
                );
            }
            let call = &self.messages[at].calls[nth];
            let agreed = self.agreed.get(&call.id);
            let seen = |hunk: &&Hunk| {
                // Which of several texts a file ended as is not kept.
                hunk.alternative.is_none() && agreed.is_some_and(|held| held.contains(&hunk.path))
            };
            let predicted = self.hunks.get(&call.id).into_iter().flatten().filter(seen);
            for hunk in predicted.chain(&call.patch) {
                if crate::past::disposable(&hunk.path) {
                    continue;
                }
                let known = files.iter().position(|(path, _)| *path == hunk.path);
                let known = known.unwrap_or_else(|| {
                    files.push((hunk.path.clone(), Net::default()));
                    files.len() - 1
                });
                files[known].1.take(&call.id, hunk);
            }
            for (check, answer) in call.checks.iter().zip(&call.answers) {
                let ran = Ran {
                    call: call.id.clone(),
                    ok: answer.as_ref().map(|answer| answer.ok),
                    says: answer.as_ref().map(|a| a.says.clone()).unwrap_or_default(),
                };
                // A repository with no gate says nothing when it is committed to.
                if check.tool == reader::checks::Tool::Gate
                    && ran.says.is_empty()
                    && ran.ok != Some(false)
                {
                    continue;
                }
                match checked.iter_mut().find(|known| known.name == check.name) {
                    Some(known) => known.runs.push(ran),
                    None => checked.push(Checked {
                        name: check.name.clone(),
                        runs: vec![ran],
                    }),
                }
            }
            for act in &call.outside {
                let known = outside.iter().position(|known| known.did == act.did);
                let known = known.unwrap_or_else(|| {
                    outside.push(Act {
                        did: act.did.clone(),
                        on: Vec::new(),
                        calls: Vec::new(),
                        failed: 0,
                    });
                    outside.len() - 1
                });
                let known = &mut outside[known];
                known
                    .on
                    .extend(act.on.clone().filter(|on| !known.on.contains(on)));
                known.calls.push(call.id.clone());
                known.failed += usize::from(call.ok == Some(false));
            }
        }
        let mut changed: Vec<Changed> = files
            .into_iter()
            .filter_map(|(path, net)| self.changed(path, net))
            .collect();
        for (path, added, removed) in held {
            if changed.iter().any(|known| known.path == path) {
                continue;
            }
            changed.push(Changed {
                repo: self.repo(&path),
                path,
                added,
                removed,
                calls: Vec::new(),
                hunks: Vec::new(),
            });
        }
        let message = &self.messages[at];
        let calls = &message.calls;
        Done {
            at: message.at,
            latest: !self.over && at + 1 == self.messages.len(),
            message: message.id.clone(),
            said: message.said.clone(),
            from: calls.first().and_then(|call| call.events.first()?.at),
            to: calls.iter().filter_map(|call| call.ended).max(),
            calls: calls.len(),
            failed: calls.iter().filter(|call| call.ok == Some(false)).count(),
            running: calls.iter().filter(|call| call.ok.is_none()).count(),
            changed,
            checked,
            commits,
            outside,
        }
    }

    fn changed(&mut self, path: String, net: Net) -> Option<Changed> {
        let hunks: Vec<Hunk> = net
            .regions
            .into_iter()
            .filter(|(before, after)| before != after)
            .map(|(before, after)| Hunk {
                path: path.clone(),
                before,
                after,
                assumed: None,
                alternative: None,
            })
            .collect();
        // What one call wrote and a later one took back is no change.
        if hunks.is_empty() {
            return None;
        }
        let (mut added, mut removed) = (0, 0);
        for hunk in &hunks {
            let diff = similar::TextDiff::from_lines(&hunk.before, &hunk.after);
            for change in diff.iter_all_changes() {
                match change.tag() {
                    similar::ChangeTag::Insert => added += 1,
                    similar::ChangeTag::Delete => removed += 1,
                    similar::ChangeTag::Equal => {}
                }
            }
        }
        Some(Changed {
            repo: self.repo(&path),
            path,
            added,
            removed,
            calls: net.calls,
            hunks,
        })
    }

    /// The name of the repository a file is in.
    fn repo(&mut self, path: &str) -> Option<String> {
        let dir = Path::new(path).parent()?;
        let root = self.roots.entry(dir.to_path_buf()).or_insert_with(|| {
            let root = dir.ancestors().find(|dir| dir.join(".git").exists());
            root.map(Path::to_path_buf)
        });
        Some(root.as_ref()?.file_name()?.to_str()?.to_string())
    }

    /// The commits one call made, as git shows them.
    fn committed(&mut self, at: usize, nth: usize) -> Vec<Shown> {
        let call = &self.messages[at].calls[nth];
        let Some(began) = call.events.first().and_then(|event| event.at) else {
            return Vec::new();
        };
        // Where, and under what words, each id printed may have been made.
        let mut asked: Vec<(String, String, Option<String>)> = Vec::new();
        for commit in &call.commits {
            for sha in call.shas.iter().chain(&call.made) {
                let dir = commit.dir.iter().cloned();
                asked.extend(dir.map(|dir| (dir, sha.clone(), commit.subject.clone())));
            }
        }
        if call.commits.is_empty() {
            for sha in &call.made {
                let dirs = call.dirs.iter().cloned();
                asked.extend(dirs.map(|dir| (dir, sha.clone(), None)));
            }
        }
        let mut found = Vec::new();
        for (dir, sha, subject) in asked {
            let shown = self
                .shown
                .entry((dir.clone(), sha.clone()))
                .or_insert_with(|| shown(&dir, &sha));
            // Its words where the command has them; and an older one the call only
            // printed, as `git log` does, was not made by it.
            if let Some(shown) = shown
                && subject.is_none_or(|subject| subject == shown.subject)
                && shown.at >= began / 1000
            {
                found.push(shown.clone());
            }
        }
        found
    }

    /// The calls a [`Done`] names, as the transcript has them.
    fn events(&self, at: usize, did: &Done) -> Vec<Timed> {
        let named: HashSet<&str> = (did.changed.iter().flat_map(|one| &one.calls))
            .chain(
                did.checked
                    .iter()
                    .flat_map(|one| &one.runs)
                    .map(|ran| &ran.call),
            )
            .chain(did.commits.iter().map(|commit| &commit.call))
            .chain(did.outside.iter().flat_map(|act| &act.calls))
            .map(String::as_str)
            .collect();
        let calls = self.messages[at].calls.iter();
        calls
            .filter(|call| named.contains(call.id.as_str()))
            .flat_map(|call| {
                let hunks = self.hunks.get(&call.id).map(|hunks| Timed {
                    at: None,
                    event: Event::Edited {
                        call: call.id.clone(),
                        hunks: hunks.clone(),
                    },
                });
                call.events.iter().cloned().chain(hunks)
            })
            .collect()
    }
}

impl Tail {
    fn none() -> Self {
        Self {
            path: PathBuf::new(),
            through: 0,
        }
    }
}

impl Called {
    /// Take in what its checks printed: only the ones not yet answered.
    fn hear(&mut self, printed: &str, ok: Option<bool>) {
        let heard = answers(&self.checks, printed, ok);
        for (answer, new) in self.answers.iter_mut().zip(heard) {
            *answer = answer.take().or(new);
        }
        // `[main b5f2b2f] subject`: git's own words for a commit made.
        self.made.extend(printed.lines().filter_map(|line| {
            let (head, _) = line.strip_prefix('[')?.split_once("] ")?;
            let id = head.split_whitespace().next_back()?;
            abbreviates(id).then(|| id.to_string())
        }));
        if !self.commits.is_empty() {
            let first = |line: &str| line.split_whitespace().next().map(str::to_string);
            let ids = printed.lines().filter_map(first);
            self.shas.extend(ids.filter(|id| abbreviates(id)));
        }
    }

    /// The files its unanswered checks printed to.
    fn logs(&self) -> Vec<String> {
        self.checks
            .iter()
            .zip(&self.answers)
            .filter(|(_, answer)| answer.is_none())
            .flat_map(|(check, _)| check.logs.clone())
            .collect()
    }
}

/// Whether a word could be a commit's id.
fn abbreviates(word: &str) -> bool {
    (7..=40).contains(&word.len())
        && word
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// A file's change over several calls: each changed region, before the first and
/// after the last of them.
#[derive(Default)]
struct Net {
    regions: Vec<(String, String)>,
    calls: Vec<String>,
}

impl Net {
    /// A later change into the region that holds it, where it can be only one
    /// place in it; else a region of its own, and the two are summed.
    fn take(&mut self, call: &str, hunk: &Hunk) {
        if self.calls.last().is_none_or(|last| last != call) {
            self.calls.push(call.to_string());
        }
        let once = |text: &str, part: &str| !part.is_empty() && text.matches(part).count() == 1;
        let (before, after) = (&hunk.before, &hunk.after);
        for (was, is) in &mut self.regions {
            if once(is, before) {
                *is = is.replacen(before.as_str(), after, 1);
                return;
            }
            if once(before, is) {
                *was = before.replacen(is.as_str(), was, 1);
                is.clone_from(after);
                return;
            }
        }
        self.regions.push((before.clone(), after.clone()));
    }
}

/// What an `Edit` or a `Write` says it changed, as hunks.
fn patched(answer: &Value) -> Vec<Hunk> {
    let Some(path) = answer.get("filePath").and_then(Value::as_str) else {
        return Vec::new();
    };
    let path = crate::edits::real_file(path);
    let hunk = |before: String, after: String| Hunk {
        path: path.clone(),
        before,
        after,
        assumed: None,
        alternative: None,
    };
    let patch = answer.get("structuredPatch").and_then(Value::as_array);
    let patch = patch.map_or(&[][..], Vec::as_slice);
    if patch.is_empty()
        && answer.get("type").and_then(Value::as_str) == Some("create")
        && let Some(content) = answer.get("content").and_then(Value::as_str)
    {
        return vec![hunk(String::new(), content.to_string())];
    }
    // One hunk's lines, each under `+`, `-` or a space.
    let side = |one: &Value, marks: [char; 2]| -> String {
        let lines = one.get("lines").and_then(Value::as_array);
        let lines = lines.into_iter().flatten().filter_map(Value::as_str);
        lines
            .filter(|line| line.starts_with(marks))
            .map(|line| format!("{}\n", &line[1..]))
            .collect()
    };
    let hunks = patch
        .iter()
        .map(|one| hunk(side(one, [' ', '-']), side(one, [' ', '+'])));
    hunks.collect()
}

/// A file a call printed to, unless it is gone or too long to be worth it.
fn whole(path: &Path) -> Option<String> {
    const LONGEST: u64 = 4 * 1024 * 1024;
    let size = std::fs::metadata(path).ok()?.len();
    if size > LONGEST {
        return None;
    }
    Some(String::from_utf8_lossy(&std::fs::read(path).ok()?).into_owned())
}

/// The last name in a path.
fn leaf(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

/// One commit, by git's own account. Reads only.
fn shown(dir: &str, sha: &str) -> Option<Shown> {
    let git = |args: &[&str]| -> Option<String> {
        let mut git = std::process::Command::new("git");
        // Of a hook this may run under: its `GIT_DIR` beats `-C`.
        for (key, _) in std::env::vars_os() {
            if key.to_string_lossy().starts_with("GIT_") {
                git.env_remove(key);
            }
        }
        let out = git
            .args(["-c", "core.quotePath=false", "-C", dir])
            .args(args)
            .output()
            .ok()?;
        out.status
            .success()
            .then(|| String::from_utf8_lossy(&out.stdout).into_owned())
    };
    let root = git(&["rev-parse", "--show-toplevel"])?.trim().to_string();
    let said = git(&[
        "show",
        "--numstat",
        "--no-renames",
        "--no-ext-diff",
        "--no-textconv",
        "--format=%ct%x09%h%x09%s",
        sha,
        "--",
    ])?;
    let (head, files) = said.split_once('\n').unwrap_or((&said, ""));
    let mut head = head.splitn(3, '\t');
    Some(Shown {
        at: head.next()?.parse().ok()?,
        sha: head.next()?.to_string(),
        subject: head.next()?.to_string(),
        root,
        files: files
            .lines()
            .filter_map(|line| {
                let mut cells = line.splitn(3, '\t');
                let (added, removed, path) = (cells.next()?, cells.next()?, cells.next()?);
                // A picture has no lines: git writes `-`.
                let lines = |n: &str| n.parse().unwrap_or(0);
                Some((path.to_string(), lines(added), lines(removed)))
            })
            .collect(),
    })
}
