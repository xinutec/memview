//! What a `Bash` call will change in the files it writes, as the reader predicts
//! it — and, once it has run, what it did change.
//!
//! The IO edges of [`reader::predict`]: [`Edits::before`] predicts from the
//! `PreToolUse` hook, [`Edits::finished`] (or [`Edits::ended`] for background
//! work) looks at the files afterwards. A divergence is an evaluator defect, kept
//! whole to become a test — `docs/evaluator.md`, "The live oracle". Nothing here
//! runs the command or writes a file it names.

use std::collections::HashMap;
use std::io::Write as _;
use std::path::{Path, PathBuf};

use parking_lot::Mutex;
use reader::predict::{
    Alternatives, Conditional, Dirs, Divergence, Files, Links, Sight, Written, check, predict,
};
use serde::{Deserialize, Serialize};
use similar::TextDiff;

use crate::protocol::{Event, Timed};

/// One changed region of one file, with its context lines on both sides.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
pub struct Hunk {
    pub path: String,
    pub before: String,
    pub after: String,
    /// Present when the file is predicted only if these programs left it alone.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub assumed: Option<Assumed>,
    /// Present when the file will be one of several texts, and this is one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub alternative: Option<Alternative>,
}

/// Which of a file's possible texts a hunk draws: an `if` the reader could not
/// decide leaves it one of several.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
pub struct Alternative {
    /// Counted from 1.
    pub at: usize,
    pub of: usize,
}

/// The unknown programs a conditional prediction assumes left its file alone,
/// before its last write and after it.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
pub struct Assumed {
    pub before: Vec<String>,
    pub after: Vec<String>,
}

impl From<&reader::predict::Assumed> for Assumed {
    fn from(assumed: &reader::predict::Assumed) -> Self {
        Self {
            before: assumed.before.clone(),
            after: assumed.after.clone(),
        }
    }
}

/// What one call is predicted to change, or did, as stored: a client is told it as an
/// [`Event::Edited`], the later one instead of the first.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Edited {
    pub call: String,
    pub hunks: Vec<Hunk>,
    /// Read off the files once the call had run.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub seen: bool,
}

impl Edited {
    /// What a client is told of it: nothing of a file that is only [`throwaway`].
    pub fn told(mut self) -> Option<Event> {
        self.hunks.retain(|hunk| !throwaway(&hunk.path));
        (self.seen || !self.hunks.is_empty()).then_some(Event::Edited {
            call: self.call,
            hunks: self.hunks,
        })
    }
}

/// A call whose files did not end up as predicted, likewise.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Diverged {
    pub call: String,
    pub paths: Vec<String>,
}

impl Diverged {
    /// What a client is told of it, likewise.
    pub fn told(mut self) -> Option<Event> {
        self.paths.retain(|path| !throwaway(path));
        (!self.paths.is_empty()).then_some(Event::Diverged {
            call: self.call,
            paths: self.paths,
        })
    }
}

/// Whether a file is only there for the work: in a temporary or a scratch folder, and in
/// no checkout there. A script written to make an edit is how it was made, not what was
/// changed. A scratch folder that is gone may have been a checkout, so its files are not.
pub fn throwaway(path: &str) -> bool {
    let file = Path::new(path);
    let scratch = || file.components().any(|part| part.as_os_str() == "scratch");
    let there = || file.parent().is_some_and(Path::exists);
    (crate::past::disposable(path) || scratch() && there())
        && !file.ancestors().any(|dir| dir.join(".git").exists())
}

/// What came of a call.
#[derive(Debug)]
pub struct Came {
    pub session: String,
    /// What its files came to, where that is not what was predicted.
    pub edited: Option<Edited>,
    pub diverged: Diverged,
}

impl Came {
    /// What a client is told of it: what was seen, or only that it was not foreseen.
    pub fn told(self) -> Option<Event> {
        let seen = self.edited.and_then(Edited::told);
        seen.or_else(|| self.diverged.told())
    }
}

/// A call whose files did not end up as predicted, with what the evaluator was
/// given, so `predict-report --live` can predict it again later.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Finding {
    pub session: String,
    pub call: String,
    pub command: String,
    pub cwd: String,
    /// The files the prediction was made from, as they were before the call.
    pub files: Files,
    /// The directories it listed, likewise.
    #[serde(default, skip_serializing_if = "Dirs::is_empty")]
    pub dirs: Dirs,
    /// Where each directory it asked after really is.
    #[serde(default, skip_serializing_if = "Links::is_empty")]
    pub links: Links,
    pub path: String,
    pub predicted: Option<String>,
    pub actual: Option<String>,
    /// For a file predicted one of several texts: all of them, none of which
    /// it held.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub alternatives: Vec<Option<String>>,
}

/// A conditional prediction that diverged — the assumed-harmless program may be why.
#[derive(Serialize)]
struct Doubted<'a> {
    #[serde(flatten)]
    finding: &'a Finding,
    assumed: &'a Assumed,
}

/// What became of one predicted file: `agreed`, `diverged`, or `unchecked` with
/// why. Kept for good: the rates judge the evaluator.
#[derive(Serialize)]
struct Outcome<'a> {
    at: String,
    session: &'a str,
    call: &'a str,
    path: &'a str,
    outcome: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    why: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    assumed: Option<&'a Assumed>,
    /// For a file predicted one of several texts: how many.
    #[serde(skip_serializing_if = "Option::is_none")]
    of: Option<usize>,
}

/// Larger files are not read: a hook waits on this.
const LARGEST: u64 = 2 * 1024 * 1024;

/// How long a command may be followed: it waits for that. A program still
/// running then is refused with what it writes.
const PATIENCE: std::time::Duration = std::time::Duration::from_secs(1);

/// How many files of one call are looked at once it has run.
const LOOKED_AT: usize = 100;

/// How long two texts are compared: unlike ones of thousands of lines take
/// seconds. What is not aligned by then is all removed and all added.
const COMPARING: std::time::Duration = std::time::Duration::from_millis(200);

/// Lines of unchanged text kept either side of a change.
const CONTEXT: usize = 3;

/// Where predictions and findings go. Overridable because this writes.
pub fn edits_root() -> PathBuf {
    if let Ok(set) = std::env::var("CONSOLE_EDIT_DIR") {
        return PathBuf::from(set);
    }
    PathBuf::from(std::env::var("HOME").unwrap_or_default())
        .join(".console")
        .join("edits")
}

/// What a live call's prediction did not follow, with what the evaluator was
/// given, for `predict-report --live` to predict again.
#[derive(Serialize)]
struct Refused {
    session: String,
    call: String,
    /// When, for pruning.
    at: String,
    command: String,
    cwd: String,
    files: Files,
    #[serde(skip_serializing_if = "Dirs::is_empty")]
    dirs: Dirs,
    #[serde(skip_serializing_if = "Links::is_empty")]
    links: Links,
    /// Files it did predict, beside the refusals.
    predicted: usize,
    /// Files predicted on the condition that an unknown program left them alone.
    conditional: usize,
    refused: Vec<String>,
}

/// A prediction waiting for its call to finish.
struct Pending {
    session: String,
    command: String,
    cwd: String,
    files: Files,
    dirs: Dirs,
    links: Links,
    written: Vec<Written>,
    conditional: Vec<Conditional>,
    alternatives: Vec<Alternatives>,
    /// Every file it names, predicted or not, as it was.
    was: Vec<(String, Option<String>)>,
    hunks: Vec<Hunk>,
    since: std::time::Instant,
    /// A backgrounded call's files when it was backgrounded.
    early: Option<Files>,
    /// Its files a later call of the session predicted a write to before its
    /// task ended: the end look is not this call's to judge.
    overtaken: std::collections::BTreeSet<String>,
}

/// How long a prediction waits for its call to end.
const HELD: std::time::Duration = std::time::Duration::from_secs(24 * 60 * 60);

/// How long a refusal row is kept; the transcript has the rest.
const REFUSALS_KEPT: time::Duration = time::Duration::days(30);

/// How often the refusal rows are pruned, at most. Daily: each prune that drops a
/// row copies the rest, hundreds of megabytes.
const PRUNE_EVERY: std::time::Duration = std::time::Duration::from_secs(24 * 60 * 60);

#[derive(Default)]
pub struct Edits {
    root: PathBuf,
    pending: Mutex<HashMap<String, Pending>>,
    /// The refusal file's lock, holding when it was last pruned.
    pruned: Mutex<Option<std::time::Instant>>,
}

impl Edits {
    pub fn new(root: PathBuf) -> Self {
        Self {
            root,
            pending: Mutex::default(),
            pruned: Mutex::default(),
        }
    }

    /// Keep a refusal row and prune old ones, under one lock: the hook runs on a
    /// thread pool.
    fn keep_refusal(&self, refused: &Refused) -> std::io::Result<()> {
        let mut pruned = self.pruned.lock();
        let file = self.root.join("refused.jsonl");
        self.keep(&file, refused)?;
        if pruned.is_some_and(|last| last.elapsed() < PRUNE_EVERY) {
            return Ok(());
        }
        *pruned = Some(std::time::Instant::now());
        prune(&file, time::OffsetDateTime::now_utc() - REFUSALS_KEPT)
    }

    /// Predict what `command` will change, before it runs. `None` when it writes
    /// nothing the reader can follow.
    pub fn before(&self, session: &str, call: &str, command: &str, cwd: &str) -> Option<Edited> {
        let script = reader::syntax::parse(command).ok()?;
        let home = std::env::var("HOME").unwrap_or_default();
        let seen = Seen::until(std::time::Instant::now() + PATIENCE);
        let prediction = predict(&script, cwd, &home, &seen);
        let (mut files, dirs) = (seen.files.into_inner(), seen.dirs.into_inner());
        let links = seen.links.into_inner();
        named_files(command, cwd, &home, &mut files);
        if !prediction.unfollowed.is_empty() {
            let refused = Refused {
                session: session.to_string(),
                call: call.to_string(),
                at: now(),
                command: command.to_string(),
                cwd: cwd.to_string(),
                files: files.clone(),
                dirs: dirs.clone(),
                links: links.clone(),
                predicted: prediction.written.len(),
                conditional: prediction.conditional.len(),
                refused: prediction
                    .unfollowed
                    .iter()
                    .map(|unfollowed| unfollowed.why.census_name())
                    .collect(),
            };
            if let Err(why) = self.keep_refusal(&refused) {
                tracing::warn!("could not keep the refusals of {call}: {why}");
            }
        }
        self.overtake(session, &prediction);
        let mut was: Vec<(String, Option<String>)> = Vec::new();
        for path in named(&prediction) {
            if was.len() < LOOKED_AT
                && !was.iter().any(|(known, _)| known == path)
                && let Some(text) = read(Path::new(path))
            {
                was.push((path.to_string(), text));
            }
        }
        if was.is_empty() {
            return None;
        }
        let sure = prediction.written.iter().map(|written| (written, None));
        let unsure = prediction
            .conditional
            .iter()
            .map(|file| (&file.written, Some(Assumed::from(&file.assumed))));
        // The text each file holds now, for the diff's first side.
        let hunks = sure
            .chain(unsure)
            .flat_map(|(written, assumed)| {
                let now = read(Path::new(&written.path)).flatten().unwrap_or_default();
                // A file the command removes shows as every line of it deleted.
                let mut drawn = hunks(
                    &written.path,
                    &now,
                    written.text.as_deref().unwrap_or_default(),
                );
                for hunk in &mut drawn {
                    hunk.assumed = assumed.clone();
                }
                drawn
            })
            .chain(prediction.alternatives.iter().flat_map(|set| {
                let now = read(Path::new(&set.path)).flatten().unwrap_or_default();
                let of = set.texts.len();
                set.texts.iter().enumerate().flat_map(move |(at, text)| {
                    let mut drawn = hunks(&set.path, &now, text.as_deref().unwrap_or_default());
                    for hunk in &mut drawn {
                        hunk.alternative = Some(Alternative { at: at + 1, of });
                    }
                    drawn
                })
            }))
            .collect();
        let edited = Edited {
            call: call.to_string(),
            hunks,
            seen: false,
        };
        let mut pending = self.pending.lock();
        let expired: Vec<String> = pending
            .iter()
            .filter(|(_, waiting)| waiting.since.elapsed() >= HELD)
            .map(|(call, _)| call.clone())
            .collect();
        for call in expired {
            // A call that failed never reports its end here.
            if let Some(waiting) = pending.remove(&call) {
                self.unchecked(&call, &waiting, "never finished");
            }
        }
        pending.insert(
            call.to_string(),
            Pending {
                session: session.to_string(),
                command: command.to_string(),
                cwd: cwd.to_string(),
                files,
                dirs,
                links,
                written: prediction.written,
                conditional: prediction.conditional,
                alternatives: prediction.alternatives,
                was,
                hunks: edited.hunks.clone(),
                since: std::time::Instant::now(),
                early: None,
                overtaken: Default::default(),
            },
        );
        drop(pending);
        if edited.hunks.is_empty() {
            return None;
        }
        self.keep_edited(session, &edited);
        Some(edited)
    }

    fn keep_edited(&self, session: &str, edited: &Edited) {
        if let Err(why) = self.keep(&file(&self.root, session), edited) {
            tracing::warn!("could not keep what {} changes: {why}", edited.call);
        }
    }

    /// The call's hook says it is done: looked at now, or at [`Self::ended`] for a
    /// backgrounded call.
    pub fn finished(&self, call: &str, response: &serde_json::Value) -> Option<Came> {
        if response
            .get("backgroundTaskId")
            .is_some_and(serde_json::Value::is_string)
        {
            if let Some(pending) = self.pending.lock().get_mut(call) {
                pending.early = Some(look(&pending.paths()));
            }
            return None;
        }
        let pending = self.pending.lock().remove(call)?;
        // A script that raised did not do what it says, whatever the exit code.
        let unjudged = raised(response).then_some("raised");
        Some(self.came(call, pending, unjudged))
    }

    /// `unjudged` is why its files are not held against what was predicted.
    fn came(&self, call: &str, pending: Pending, unjudged: Option<&'static str>) -> Came {
        // One left in the background shares its files with the calls after it.
        let alone = pending.early.is_none();
        let edited = alone.then(|| Self::seen(call, &pending)).flatten();
        if let Some(edited) = &edited {
            self.keep_edited(&pending.session, edited);
        }
        let diverged = match unjudged {
            None => self.check(call, &pending),
            Some(why) => {
                self.unchecked(call, &pending, why);
                Diverged {
                    call: call.to_string(),
                    paths: Vec::new(),
                }
            }
        };
        Came {
            session: pending.session,
            edited,
            diverged,
        }
    }

    /// What the files a call names came to, whatever else it ran after writing them.
    /// `None` where that is what was predicted.
    fn seen(call: &str, pending: &Pending) -> Option<Edited> {
        let changed = pending.was.iter().filter_map(|(path, was)| {
            let now = read(Path::new(path))?;
            let text = |side: &Option<String>| side.clone().unwrap_or_default();
            Some(hunks(path, &text(was), &text(&now)))
        });
        let hunks: Vec<Hunk> = changed.flatten().collect();
        (hunks != pending.hunks).then(|| Edited {
            call: call.to_string(),
            hunks,
            seen: true,
        })
    }

    /// Every file this prediction writes or refuses, marked on the session's
    /// backgrounded calls still waiting on it.
    fn overtake(&self, session: &str, prediction: &reader::predict::Prediction) {
        let touched: Vec<&str> = named(prediction).collect();
        for waiting in self.pending.lock().values_mut() {
            if waiting.session != session || waiting.early.is_none() {
                continue;
            }
            for path in waiting.paths() {
                if touched.contains(&path.as_str()) {
                    waiting.overtaken.insert(path);
                }
            }
        }
    }

    /// A call's task ended: one left in the background, and also one that only took long,
    /// whose hook comes after this and finds nothing left to do.
    pub fn ended(&self, call: &str, status: Option<&crate::protocol::Ended>) -> Option<Came> {
        let pending = self.pending.lock().remove(call)?;
        let completed = matches!(status, Some(crate::protocol::Ended::Completed));
        let unjudged = (!completed).then_some("did not complete");
        Some(self.came(call, pending, unjudged))
    }

    /// The files the call did not leave as predicted, each kept as a finding.
    fn check(&self, call: &str, pending: &Pending) -> Diverged {
        let all = pending.all();
        let seen = look(&pending.paths());
        let mut diverged = check(&all, &seen);
        // Either look agreeing will do: a later edit may overtake the first.
        if let Some(early) = &pending.early {
            let first = check(&all, early);
            diverged.retain(|late| first.iter().any(|d| d.path == late.path));
        }
        // Neither, on a file a later call rewrote first, is not this call's.
        let (overtaken, kept): (Vec<_>, Vec<_>) = diverged
            .into_iter()
            .partition(|d| pending.overtaken.contains(&d.path));
        let mut diverged = kept;
        // A file predicted one of several texts agrees when it holds any.
        for set in &pending.alternatives {
            let Some(actual) = seen.get(&set.path) else {
                continue;
            };
            let holds = |actual: &Option<String>| set.texts.contains(actual);
            let early = pending
                .early
                .as_ref()
                .and_then(|early| early.get(&set.path));
            let agreed = holds(actual) || early.is_some_and(holds);
            let overtaken = !agreed && pending.overtaken.contains(&set.path);
            self.outcome(&Outcome {
                at: now(),
                session: &pending.session,
                call,
                path: &set.path,
                outcome: match (agreed, overtaken) {
                    (true, _) => "agreed",
                    (false, true) => "unchecked",
                    (false, false) => "diverged",
                },
                why: overtaken.then_some("overtaken"),
                assumed: None,
                of: Some(set.texts.len()),
            });
            if !agreed && !overtaken {
                diverged.push(Divergence {
                    path: set.path.clone(),
                    predicted: None,
                    actual: actual.clone(),
                });
            }
        }
        for written in &all {
            let assumed = pending.assumed(&written.path);
            let (outcome, why) = if overtaken.iter().any(|d| d.path == written.path) {
                ("unchecked", Some("overtaken"))
            } else if diverged.iter().any(|d| d.path == written.path) {
                ("diverged", None)
            } else {
                ("agreed", None)
            };
            self.outcome(&Outcome {
                at: now(),
                session: &pending.session,
                call,
                path: &written.path,
                outcome,
                why,
                assumed: assumed.as_ref(),
                of: None,
            });
        }
        for divergence in &diverged {
            let finding = Finding {
                session: pending.session.clone(),
                call: call.to_string(),
                command: pending.command.clone(),
                cwd: pending.cwd.clone(),
                files: pending.files.clone(),
                dirs: pending.dirs.clone(),
                links: pending.links.clone(),
                path: divergence.path.clone(),
                predicted: divergence.predicted.clone(),
                actual: divergence.actual.clone(),
                alternatives: pending
                    .alternatives
                    .iter()
                    .find(|set| set.path == divergence.path)
                    .map(|set| set.texts.clone())
                    .unwrap_or_default(),
            };
            tracing::warn!("{call}: {} did not end up as predicted", divergence.path);
            let kept = match pending.assumed(&divergence.path) {
                Some(assumed) => self.keep(
                    &self.root.join("conditional.jsonl"),
                    &Doubted {
                        finding: &finding,
                        assumed: &assumed,
                    },
                ),
                None => self.keep(&self.root.join("findings.jsonl"), &finding),
            };
            if let Err(why) = kept {
                tracing::warn!("could not keep the finding for {call}: {why}");
            }
        }
        let diverged = Diverged {
            call: call.to_string(),
            paths: diverged.into_iter().map(|d: Divergence| d.path).collect(),
        };
        if !diverged.paths.is_empty()
            && let Err(why) = self.keep(&diverged_file(&self.root, &pending.session), &diverged)
        {
            tracing::warn!("could not keep the divergence of {call}: {why}");
        }
        diverged
    }

    /// An outcome row for each file a prediction named that was never checked.
    fn unchecked(&self, call: &str, pending: &Pending, why: &'static str) {
        for written in pending.all() {
            let assumed = pending.assumed(&written.path);
            self.outcome(&Outcome {
                at: now(),
                session: &pending.session,
                call,
                path: &written.path,
                outcome: "unchecked",
                why: Some(why),
                assumed: assumed.as_ref(),
                of: None,
            });
        }
        for set in &pending.alternatives {
            self.outcome(&Outcome {
                at: now(),
                session: &pending.session,
                call,
                path: &set.path,
                outcome: "unchecked",
                why: Some(why),
                assumed: None,
                of: Some(set.texts.len()),
            });
        }
    }

    /// Keeps one outcome row.
    fn outcome(&self, row: &Outcome<'_>) {
        if let Err(why) = self.keep(&outcomes(&self.root), row) {
            tracing::warn!("could not keep the outcome of {}: {why}", row.call);
        }
    }

    fn keep(&self, file: &Path, value: &impl Serialize) -> std::io::Result<()> {
        std::fs::create_dir_all(&self.root)?;
        let mut out = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(file)?;
        writeln!(out, "{}", serde_json::to_string(value)?)
    }
}

/// Events read from a transcript, with what each call was predicted to change behind
/// it, and whether it did otherwise: the live stream says so there, and a transcript
/// does not.
pub fn beside(root: &Path, session: &str, events: Vec<Timed>) -> Vec<Timed> {
    let mut behind: HashMap<String, (Option<Edited>, Option<Diverged>)> = HashMap::new();
    for timed in &events {
        if let Event::Tool { id, .. } = &timed.event {
            behind.insert(id.clone(), (None, None));
        }
    }
    // A session's file runs to tens of megabytes: only these calls' rows are read.
    for line in lines(&file(root, session)) {
        if let Some((edited, _)) = call_of(&line).and_then(|call| behind.get_mut(call)) {
            *edited = serde_json::from_str(&line).ok().or(edited.take());
        }
    }
    for line in lines(&diverged_file(root, session)) {
        if let Some((edited, diverged)) = call_of(&line).and_then(|call| behind.get_mut(call))
            // Where what it did change is told, that this was not foreseen is no news.
            && edited.as_ref().is_none_or(|edited| !edited.seen)
        {
            *diverged = serde_json::from_str(&line).ok();
        }
    }
    let mut told = Vec::with_capacity(events.len());
    for timed in events {
        let behind = match &timed.event {
            Event::Tool { id, .. } => behind.remove(id),
            _ => None,
        };
        let at = timed.at;
        told.push(timed);
        let (edited, diverged) = behind.unwrap_or_default();
        let edited = edited.and_then(Edited::told);
        let diverged = diverged.and_then(Diverged::told);
        let behind = edited.into_iter().chain(diverged);
        told.extend(behind.map(|event| Timed { at, event }));
    }
    told
}

/// Whose row a line of a session's predictions is, without reading the row.
pub(crate) fn call_of(line: &str) -> Option<&str> {
    line.strip_prefix(r#"{"call":""#)?.split('"').next()
}

/// Where a session's predictions are kept.
// dev-lint: sanitises path — letters, digits and `-` only
pub(crate) fn file(root: &Path, session: &str) -> PathBuf {
    // A session id is a UUID; anything else must not become a path.
    let safe: String = session
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-')
        .collect();
    root.join(format!("{safe}.jsonl"))
}

fn diverged_file(root: &Path, session: &str) -> PathBuf {
    file(root, session).with_extension("diverged.jsonl")
}

/// Where what became of every prediction is kept.
pub(crate) fn outcomes(root: &Path) -> PathBuf {
    root.join("outcomes.jsonl")
}

impl Pending {
    /// Every file predicted, the certain ones first.
    fn all(&self) -> Vec<Written> {
        self.written
            .iter()
            .cloned()
            .chain(self.conditional.iter().map(|file| file.written.clone()))
            .collect()
    }

    /// Every path a check reads: the files predicted, and those predicted one
    /// of several texts.
    fn paths(&self) -> Vec<String> {
        self.all()
            .into_iter()
            .map(|written| written.path)
            .chain(self.alternatives.iter().map(|set| set.path.clone()))
            .collect()
    }

    /// What the prediction of `path` assumed, if it was conditional.
    fn assumed(&self, path: &str) -> Option<Assumed> {
        self.conditional
            .iter()
            .find(|file| file.written.path == path)
            .map(|file| Assumed::from(&file.assumed))
    }
}

/// Drop the rows before `oldest`. Appended in time order, so they are the head:
/// read up to the first row kept, which is usually the first, and the rest is
/// copied unread — the file runs to hundreds of megabytes, and a hook waits.
fn prune(file: &Path, oldest: time::OffsetDateTime) -> std::io::Result<()> {
    use std::io::BufRead as _;

    let mut rows = std::io::BufReader::new(std::fs::File::open(file)?);
    let mut dropped = 0;
    let mut first_kept = Vec::new();
    loop {
        first_kept.clear();
        let read = rows.read_until(b'\n', &mut first_kept)?;
        if read == 0 || dated(&first_kept).is_some_and(|at| at >= oldest) {
            break;
        }
        dropped += 1;
    }
    if dropped == 0 {
        return Ok(());
    }
    crate::file::replace_with(file, |out| {
        out.write_all(&first_kept)?;
        std::io::copy(&mut rows, out).map(drop)
    })
}

/// When a refusal row was written; `None` for one that does not say.
fn dated(row: &[u8]) -> Option<time::OffsetDateTime> {
    #[derive(Deserialize)]
    struct Dated {
        at: String,
    }
    let row: Dated = serde_json::from_slice(row).ok()?;
    time::OffsetDateTime::parse(&row.at, &time::format_description::well_known::Rfc3339).ok()
}

/// This instant, as the rows date themselves.
fn now() -> String {
    time::OffsetDateTime::now_utc()
        .format(&time::format_description::well_known::Rfc3339)
        .expect("RFC 3339 formats any instant")
}

/// The lines of `file`; none when it is not there.
fn lines(file: &Path) -> impl Iterator<Item = String> + use<> {
    use std::io::BufRead as _;

    let file = std::fs::File::open(file).ok().map(std::io::BufReader::new);
    file.into_iter()
        .flat_map(|file| file.lines().map_while(Result::ok))
}

/// Sight from this disk, recording what it showed for a later replay. Reads only.
struct Seen {
    files: std::cell::RefCell<Files>,
    dirs: std::cell::RefCell<Dirs>,
    links: std::cell::RefCell<Links>,
    until: std::time::Instant,
}

impl Seen {
    fn until(until: std::time::Instant) -> Self {
        Self {
            files: Default::default(),
            dirs: Default::default(),
            links: Default::default(),
            until,
        }
    }
}

impl Sight for Seen {
    fn late(&self) -> bool {
        std::time::Instant::now() >= self.until
    }

    fn file(&self, path: &str) -> Option<Option<String>> {
        let shown = read(Path::new(path))?;
        self.files
            .borrow_mut()
            .insert(path.to_string(), shown.clone());
        Some(shown)
    }

    fn dir(&self, path: &str) -> Option<Option<Vec<String>>> {
        let shown = list(Path::new(path))?;
        self.dirs
            .borrow_mut()
            .insert(path.to_string(), shown.clone());
        Some(shown)
    }

    fn real_dir(&self, dir: &str) -> Option<String> {
        let real = real_dir(Path::new(dir))?;
        self.links
            .borrow_mut()
            .insert(dir.to_string(), real.clone());
        Some(real)
    }
}

/// A directory with the symlinks on the way to it followed. One that is not
/// there yet is its nearest ancestor that is, followed, and the rest as spelled;
/// `None` for a file, or where this may not look.
pub(crate) fn real_dir(dir: &Path) -> Option<String> {
    match std::fs::metadata(dir) {
        Ok(meta) if meta.is_dir() => dir.canonicalize().ok()?.to_str().map(str::to_string),
        Ok(_) => None,
        Err(why) if why.kind() == std::io::ErrorKind::NotFound => {
            let (parent, name) = (dir.parent()?, dir.file_name()?.to_str()?);
            let parent = real_dir(parent)?;
            Some(format!("{}/{name}", parent.trim_end_matches('/')))
        }
        Err(_) => None,
    }
}

/// A file's path with the symlinks on the way to its directory followed, as the
/// evaluator names it.
pub(crate) fn real_file(path: &str) -> String {
    let file = Path::new(path);
    match (
        file.parent().and_then(real_dir),
        file.file_name().and_then(|name| name.to_str()),
    ) {
        (Some(dir), Some(name)) => format!("{}/{name}", dir.trim_end_matches('/')),
        _ => path.to_string(),
    }
}

/// The most text [`named_files`] keeps beside what the evaluator asked for.
const NAMED_KEPT: usize = 4 * 1024 * 1024;

/// Every file the command names, as it was before the call, kept for a later
/// evaluator that reaches further. Reads only.
fn named_files(command: &str, cwd: &str, home: &str, files: &mut Files) {
    let Ok(parsed) = reader::project::read(command) else {
        return;
    };
    let named = reader::shell_files::extract_knowing(&parsed, Some(cwd), home, &[]);
    let mut budget = NAMED_KEPT;
    for file in named.files {
        // Under the name the evaluator asks for it by.
        let path = real_file(&file.path);
        if files.contains_key(&path) {
            continue;
        }
        let Some(shown) = read(Path::new(&path)) else {
            continue;
        };
        let size = shown.as_ref().map_or(0, String::len);
        if size > budget {
            continue;
        }
        budget -= size;
        files.insert(path, shown);
    }
}

/// Larger directories are not listed: a hook waits on this.
const LARGEST_DIR: usize = 10_000;

/// A directory's names: `Some(None)` when absent, `None` when unlistable here.
fn list(path: &Path) -> Option<Option<Vec<String>>> {
    let entries = match std::fs::read_dir(path) {
        Err(why) if why.kind() == std::io::ErrorKind::NotFound => return Some(None),
        Err(_) => return None,
        Ok(entries) => entries,
    };
    let mut names = Vec::new();
    for entry in entries {
        if names.len() == LARGEST_DIR {
            return None;
        }
        names.push(entry.ok()?.file_name().into_string().ok()?);
    }
    Some(Some(names))
}

/// Whether a Python interpreter in the call reported an uncaught exception.
fn raised(response: &serde_json::Value) -> bool {
    ["stdout", "stderr"].iter().any(|stream| {
        response[stream]
            .as_str()
            .unwrap_or("")
            .lines()
            .any(|line| line.starts_with("Traceback (most recent call last):"))
    })
}

/// A file's text: `Some(None)` when absent, `None` when unreadable here.
pub(crate) fn read(path: &Path) -> Option<Option<String>> {
    match std::fs::metadata(path) {
        Err(why) if why.kind() == std::io::ErrorKind::NotFound => Some(None),
        // Not allowed to look is not the same as nothing there.
        Err(_) => None,
        Ok(meta) if !meta.is_file() || meta.len() > LARGEST => None,
        Ok(_) => std::fs::read_to_string(path).ok().map(Some),
    }
}

/// The lines of two texts, set against each other for no longer than [`COMPARING`].
pub(crate) fn compared<'a>(was: &'a str, now: &'a str) -> TextDiff<'a, 'a, 'a, str> {
    TextDiff::configure()
        .timeout(COMPARING)
        .diff_lines(was, now)
}

/// The changed regions between two texts, each with [`CONTEXT`] lines around it.
pub fn hunks(path: &str, was: &str, now: &str) -> Vec<Hunk> {
    if was == now {
        return Vec::new();
    }
    let diff = compared(was, now);
    diff.grouped_ops(CONTEXT)
        .iter()
        .map(|group| {
            let (mut before, mut after) = (String::new(), String::new());
            for op in group {
                for change in diff.iter_changes(op) {
                    match change.tag() {
                        similar::ChangeTag::Equal => {
                            before.push_str(change.value());
                            after.push_str(change.value());
                        }
                        similar::ChangeTag::Delete => before.push_str(change.value()),
                        similar::ChangeTag::Insert => after.push_str(change.value()),
                    }
                }
            }
            Hunk {
                path: path.to_string(),
                before,
                after,
                assumed: None,
                alternative: None,
            }
        })
        .collect()
}

/// Every file a command names as one it writes, whether or not what to is known.
fn named(prediction: &reader::predict::Prediction) -> impl Iterator<Item = &str> {
    let written = prediction.written.iter().map(|it| &it.path);
    let conditional = prediction.conditional.iter().map(|it| &it.written.path);
    let alternatives = prediction.alternatives.iter().map(|it| &it.path);
    let unfollowed = prediction
        .unfollowed
        .iter()
        .filter_map(|it| it.path.as_ref());
    let all = written.chain(conditional).chain(alternatives);
    all.chain(unfollowed).map(String::as_str)
}

/// The files a prediction names, as they are now.
fn look(paths: &[String]) -> Files {
    paths
        .iter()
        .filter_map(|path| Some((path.clone(), read(Path::new(path))?)))
        .collect()
}
