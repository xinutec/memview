//! Which named Claude session works on which part of the codebase: what each
//! one actually opened and changed, counted per project directory.
//!
//! Read off the file paths of tool calls, not text, with reads and writes counted
//! apart; weighted by recent days present ([`recency`]). Only names, project
//! names and integers leave this module.
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

use crate::last_writer::LastWriter;

/// One named session, and where its work actually landed.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct Agent {
    /// The name it goes by — "recall", "health" — or its session id when it was
    /// never named.
    pub name: String,
    /// Main-loop transcripts filed under this name. More than one when a
    /// session is resumed, or when the same name has been reused over time.
    pub transcripts: usize,
    /// Transcripts of subagents and workflow agents this session dispatched.
    /// Their work is counted as this agent's — see [`transcripts_under`].
    #[serde(default)]
    pub delegated: usize,
    /// The session ids filed under this name — the join between a memory's
    /// `originSessionId` and the roster.
    #[serde(default)]
    pub sessions: BTreeSet<String>,
    /// Files opened, per project directory. Lifetime totals, undecayed.
    pub reads: BTreeMap<String, usize>,
    /// Files written or edited, per project directory. Lifetime, undecayed.
    pub writes: BTreeMap<String, usize>,
    /// Every file this agent touched under the code root, by relative path, build
    /// output excluded — [`attributable`].
    #[serde(default)]
    pub paths: BTreeMap<String, MemoryUse>,
    /// The same for files used by shell commands, kept apart and unioned with
    /// [`paths`](Self::paths) at query time.
    #[serde(default)]
    pub shell_paths: BTreeMap<String, MemoryUse>,
    /// Files used on other machines, keyed `host:/absolute/path`, from `ssh` and
    /// `kubectl exec` payloads.
    #[serde(default)]
    pub remote_paths: BTreeMap<String, MemoryUse>,
    /// Which memories this agent works with, keyed by memory name — what it has
    /// CONSULTED, where `reads`/`writes` say where it is responsible.
    #[serde(default)]
    pub memories: BTreeMap<String, MemoryUse>,
    /// Days this agent opened each memory outside a sweep: what it reads. One it
    /// reached only in an audit is in [`memories`](Self::memories) and not here.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub opened: BTreeMap<String, usize>,
    /// The same, over the last [`RETURN_WINDOW`] days.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub returned: BTreeMap<String, usize>,
    /// Recency-weighted days on which it changed files, per project: where it works.
    /// See [`recency`] for why this is days rather than files.
    #[serde(default)]
    pub recent_writes: BTreeMap<String, f64>,
    /// First and last activity, ISO-8601.
    pub first: String,
    pub last: String,
}

/// Distinct memories an agent may open in a day before it counts as a sweep: the
/// 95th percentile day opens 30, an audit 100 to 700.
pub const SWEEP: usize = 50;

/// The days, counted back from the mine, over which [`Agent::returned`] counts.
pub const RETURN_WINDOW: i64 = 30;

/// How one agent uses one memory: times it opened or changed the file, by path —
/// never by the memory being named, which injected text repeats.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct MemoryUse {
    /// Times this agent opened the memory with `Read`.
    pub reads: usize,
    /// Times this agent wrote or edited it — the strongest claim to it.
    pub edits: usize,
    /// Times a command that may have opened it did — a weaker claim, kept apart.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub maybe_reads: usize,
    /// Times a corpus-wide search printed a line of this memory back — a third kind
    /// of evidence, kept out of `reads` and breadth.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub grep_matches: usize,
    /// Times a command that **may** have changed it did. See
    /// [`maybe_reads`](Self::maybe_reads).
    #[serde(default, skip_serializing_if = "is_zero")]
    pub maybe_edits: usize,
}

/// Kept out of the artefact when nothing is uncertain, which is most entries;
/// the file is read over a VPN.
fn is_zero(n: &usize) -> bool {
    *n == 0
}

/// One agent's answer to "who works on this", with the evidence attached.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkMatch {
    pub name: String,
    /// Writes and edits across every matching file — the ranking signal.
    pub edits: usize,
    /// Reads across the same files. Reported, never added to `edits`: consulting
    /// a subtree and being responsible for it are different claims.
    pub reads: usize,
    /// How many files match.
    pub matching: usize,
    /// The first [`SHOWN`] of them, heaviest first — the evidence for the row above.
    pub files: Vec<WorkFile>,
}

/// How many files stand as evidence for a session. A common word is in thousands.
const SHOWN: usize = 5;

/// One file a query matched, and how one agent used it.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkFile {
    pub path: String,
    /// The names this file used to have, newest last — why a file created last
    /// week can carry a year of history.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub was: Vec<String>,
    /// Every use, tool call and shell command together.
    pub reads: usize,
    pub edits: usize,
    /// The machine this file is on, when it is not this one. `None` is local.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub host: Option<String>,
}

#[derive(Debug, Default, Serialize, Deserialize)]
pub struct Agents {
    /// When this was mined, ISO-8601: an mtime records the last copy, not the last
    /// derivation.
    #[serde(default)]
    pub generated: String,
    /// Who last wrote each path, kept in its own file. See [`crate::last_writer`].
    #[serde(skip)]
    pub wrote: LastWriter,
    /// Where each renamed file ended up, old name to current — kept so a query for
    /// a file's old name still finds it.
    #[serde(default)]
    pub renames: BTreeMap<String, String>,
    /// When each memory was opened and changed, corpus-wide, saved beside the roster
    /// for `memory-rank`. See [`MemoryDays`].
    #[serde(skip)]
    pub memory_days: BTreeMap<String, MemoryDays>,
    /// Named sessions, busiest first.
    pub agents: Vec<Agent>,
}

/// The index's stem, which lives in the corpus directory and is not a memory.
pub const INDEX_STEM: &str = "MEMORY";

/// What a mined artefact has not seen — a refusal where a number is used, not a
/// field nobody consults.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Freshness {
    /// The artefact's own stamp.
    pub generated: String,
    /// Inputs modified after it, newest first. Empty means the artefact has
    /// seen everything.
    pub unseen: Vec<String>,
}

impl Freshness {
    pub fn is_stale(&self) -> bool {
        !self.unseen.is_empty()
    }
}

/// Which memories were written after `generated`, from the transcripts, not file
/// times. The running session is excluded, or this always refuses.
pub fn freshness(
    generated: &str,
    roots: &[&Path],
    live_session: Option<&str>,
    home: &str,
) -> Freshness {
    let mut unseen: Vec<(String, String)> = Vec::new();
    for root in roots {
        let mut stack = vec![root.to_path_buf()];
        while let Some(dir) = stack.pop() {
            let Ok(entries) = std::fs::read_dir(&dir) else {
                continue;
            };
            for entry in entries.flatten() {
                let path = entry.path();
                let Ok(meta) = entry.metadata() else { continue };
                if meta.is_dir() {
                    stack.push(path);
                    continue;
                }
                // The live session writes as this runs; see above.
                if let Some(live) = live_session
                    && path.to_string_lossy().contains(live)
                {
                    continue;
                }
                if !reader::transcript::is_transcript(&path) {
                    continue;
                }
                // One tail read decides whether the whole file is worth opening.
                let Some(newest) = newest_event(&path) else {
                    continue;
                };
                if newest.as_str() <= generated {
                    continue;
                }
                // An edit to the index is not staleness: both readers load `MEMORY.md` live,
                // and a refusal that fires on a harmless change is one people learn to override.
                let a_memory = |name: &String| name != INDEX_STEM;
                for name in memories_written_after(&path, generated)
                    .into_iter()
                    .filter(a_memory)
                {
                    unseen.push((newest.clone(), name));
                }
                for name in shell_written_after(&path, generated, home)
                    .into_iter()
                    .filter(a_memory)
                {
                    unseen.push((newest.clone(), name));
                }
            }
        }
    }
    unseen.sort_by(|a, b| b.0.cmp(&a.0));
    unseen.dedup_by(|a, b| a.1 == b.1);
    Freshness {
        generated: generated.to_string(),
        unseen: unseen.into_iter().map(|(_, path)| path).collect(),
    }
}

/// The newest event timestamp in a transcript, from its last complete line.
fn newest_event(path: &Path) -> Option<String> {
    use std::io::{Read, Seek, SeekFrom};
    const TAIL: i64 = 64 * 1024;
    let mut file = std::fs::File::open(path).ok()?;
    let len = file.metadata().ok()?.len();
    let from = len.saturating_sub(TAIL as u64);
    file.seek(SeekFrom::Start(from)).ok()?;
    let mut tail = String::new();
    file.take(TAIL as u64 * 2).read_to_string(&mut tail).ok()?;
    // Last wins: the newest event is the last one written.
    tail.rmatch_indices("\"timestamp\":\"")
        .find_map(|(at, marker)| {
            let rest = &tail[at + marker.len()..];
            rest.find('"').map(|end| rest[..end].to_string())
        })
}

/// The memories a transcript records being written after `generated`. Names,
/// not paths.
fn memories_written_after(path: &Path, generated: &str) -> Vec<String> {
    let Ok(text) = std::fs::read_to_string(path) else {
        return Vec::new();
    };
    let mut found: Vec<String> = Vec::new();
    for line in text.lines() {
        // Cheap reject first: most lines mention no memory at all.
        if !line.contains("/memory/") {
            continue;
        }
        let Some(at) = line.find("\"timestamp\":\"") else {
            continue;
        };
        let rest = &line[at + 13..];
        let Some(end) = rest.find('"') else { continue };
        if &rest[..end] <= generated {
            continue;
        }
        // A write names its file; a read cannot change what a mine should have seen.
        if !line.contains("\"Write\"") && !line.contains("\"Edit\"") {
            continue;
        }
        // Anchored on the argument, never a bare `/memory/`: prose such as
        // "memory/preferences cannot fulfil them" invented a memory.
        for (start, marker) in line.match_indices("\"file_path\":\"") {
            let rest = &line[start + marker.len()..];
            let Some(end) = rest.find('"') else { continue };
            let path = &rest[..end];
            let Some(name) = path
                .rsplit_once("/memory/")
                .map(|(_, leaf)| leaf)
                .and_then(|leaf| leaf.strip_suffix(".md"))
            else {
                continue;
            };
            if !name.contains('/') && !found.contains(&name.to_string()) {
                found.push(name.to_string());
            }
        }
    }
    found
}

/// Memories a transcript records being written by a shell command, read by
/// `reader::shell_files` rather than by spotting a `>`.
fn shell_written_after(path: &Path, generated: &str, home: &str) -> Vec<String> {
    // Streamed, not slurped: `read_to_string` on every transcript whose tail
    // postdates the mine cost 30s.
    let Ok(file) = std::fs::File::open(path) else {
        return Vec::new();
    };
    let mut found: Vec<String> = Vec::new();
    for line in std::io::BufRead::lines(std::io::BufReader::new(file)).map_while(Result::ok) {
        // Cheap rejects before any parsing: most lines are neither.
        if !line.contains("\"name\":\"Bash\"") || !line.contains(".md") {
            continue;
        }
        let Some(at) = line.find("\"timestamp\":\"") else {
            continue;
        };
        let rest = &line[at + 13..];
        let Some(end) = rest.find('"') else { continue };
        if &rest[..end] <= generated {
            continue;
        }
        let Ok(row) = serde_json::from_str::<serde_json::Value>(&line) else {
            continue;
        };
        for command in bash_commands(&row) {
            let Ok(parsed) = reader::project::read(&command) else {
                continue;
            };
            let cwd = row["cwd"].as_str();
            for use_ in reader::shell_files::extract(&parsed, cwd, home).files {
                // A read of a memory cannot change what a mine should have seen.
                if !use_.write {
                    continue;
                }
                if let Some(name) = memory_stem(&use_.path)
                    && !found.contains(&name)
                {
                    found.push(name);
                }
            }
        }
    }
    found
}

/// Every `Bash` command a transcript row invokes.
fn bash_commands(row: &serde_json::Value) -> Vec<String> {
    let mut out = Vec::new();
    let mut stack = vec![row];
    while let Some(node) = stack.pop() {
        match node {
            serde_json::Value::Array(items) => stack.extend(items),
            serde_json::Value::Object(map) => {
                if map.get("name").and_then(|n| n.as_str()) == Some("Bash")
                    && let Some(command) = map
                        .get("input")
                        .and_then(|i| i.get("command"))
                        .and_then(|c| c.as_str())
                {
                    out.push(command.to_string());
                }
                stack.extend(map.values());
            }
            _ => {}
        }
    }
    out
}

/// The memory a path names, or `None`. Anchored on `/memory/` in a resolved
/// path, not on a bare filename.
fn memory_stem(path: &str) -> Option<String> {
    let (_, leaf) = path.rsplit_once("/memory/")?;
    let name = leaf.strip_suffix(".md")?;
    (!name.is_empty() && !name.contains('/')).then(|| name.to_string())
}

impl Agents {
    /// What this mine has not seen. See [`freshness`].
    pub fn freshness(&self, roots: &[&Path], live_session: Option<&str>, home: &str) -> Freshness {
        freshness(&self.generated, roots, live_session, home)
    }

    pub fn load(path: &Path) -> Option<Self> {
        serde_json::from_str(&std::fs::read_to_string(path).ok()?).ok()
    }

    pub fn save(&self, path: &Path) -> Result<()> {
        crate::atomic::write(path, serde_json::to_string_pretty(self)?.as_bytes())
            .with_context(|| format!("writing {}", path.display()))?;
        Ok(())
    }

    /// Every session that used a file whose path, or a path it once had, holds `query`.
    pub fn who_works_on(&self, query: &str) -> Vec<WorkMatch> {
        let needle = query.trim().to_lowercase();
        if needle.is_empty() {
            return Vec::new();
        }
        // A file keeps its evidence under the names it used to have, so a query for one
        // of those must find it.
        let mut aliases: BTreeMap<&String, Vec<&String>> = BTreeMap::new();
        for (was, now) in &self.renames {
            aliases.entry(now).or_default().push(was);
        }
        let named = |path: &String| -> bool {
            path.to_lowercase().contains(&needle)
                || aliases
                    .get(path)
                    .is_some_and(|was| was.iter().any(|old| old.to_lowercase().contains(&needle)))
        };
        // A command that may have touched a file is no work on it.
        let used = |use_: &MemoryUse| use_.reads + use_.edits > 0;
        let mut out: Vec<WorkMatch> = self
            .agents
            .iter()
            .filter_map(|agent| {
                // The two dimensions are unioned here, so a file used both ways is one row.
                let mut merged: BTreeMap<&String, WorkFile> = BTreeMap::new();
                for (path, use_) in agent.paths.iter().chain(&agent.shell_paths) {
                    if !used(use_) || !named(path) {
                        continue;
                    }
                    let file = merged.entry(path).or_insert_with(|| WorkFile {
                        path: path.clone(),
                        was: aliases
                            .get(path)
                            .map(|was| was.iter().map(|s| (*s).clone()).collect())
                            .unwrap_or_default(),
                        host: None,
                        reads: 0,
                        edits: 0,
                    });
                    file.reads += use_.reads;
                    file.edits += use_.edits;
                }
                let mut files: Vec<WorkFile> = merged.into_values().collect();
                // Work on other machines, each row saying which: a remote path is a different path.
                for (key, use_) in &agent.remote_paths {
                    if !used(use_) || !key.to_lowercase().contains(&needle) {
                        continue;
                    }
                    let (host, path) = key.split_once(':').unwrap_or(("", key));
                    files.push(WorkFile {
                        path: path.to_string(),
                        // Renames are git's knowledge, and git is not watching
                        // the other machine.
                        was: Vec::new(),
                        host: Some(host.to_string()),
                        reads: use_.reads,
                        edits: use_.edits,
                    });
                }
                if files.is_empty() {
                    return None;
                }
                files.sort_by_key(|f| {
                    (
                        std::cmp::Reverse(f.edits),
                        std::cmp::Reverse(f.reads),
                        f.path.clone(),
                    )
                });
                Some(WorkMatch {
                    name: agent.name.clone(),
                    edits: files.iter().map(|f| f.edits).sum(),
                    reads: files.iter().map(|f| f.reads).sum(),
                    matching: files.len(),
                    files: files.into_iter().take(SHOWN).collect(),
                })
            })
            .collect();
        out.sort_by_key(|m| {
            (
                std::cmp::Reverse(m.edits),
                std::cmp::Reverse(m.reads),
                m.name.clone(),
            )
        });
        out
    }

    /// How many sessions read each memory.
    pub fn readers(&self) -> BTreeMap<&str, usize> {
        let mut out = BTreeMap::new();
        for memory in self.agents.iter().flat_map(|agent| agent.opened.keys()) {
            *out.entry(memory.as_str()).or_default() += 1;
        }
        out
    }

    /// The agent a session id belongs to; `None` when the transcript predates the archive.
    pub fn name_of_session(&self, session: &str) -> Option<&str> {
        self.agents
            .iter()
            .find(|a| a.sessions.contains(session))
            .map(|a| a.name.as_str())
    }
}

/// The tool calls that name a file, and whether they change it.
const TOOLS: [(&str, bool); 3] = [("Read", false), ("Write", true), ("Edit", true)];

/// How long until a day's presence counts half as much; halving it moved nothing.
pub const HALF_LIFE_DAYS: f64 = 14.0;

/// Days since the epoch for an ISO-8601 stamp. Hinnant's civil-days algorithm,
/// inline, so the miner has no date dependency.
pub fn day_number(stamp: &str) -> Option<i64> {
    let bytes = stamp.as_bytes();
    if bytes.len() < 10 || bytes[4] != b'-' || bytes[7] != b'-' {
        return None;
    }
    let y: i64 = stamp.get(0..4)?.parse().ok()?;
    let m: i64 = stamp.get(5..7)?.parse().ok()?;
    let d: i64 = stamp.get(8..10)?.parse().ok()?;
    if !(1..=12).contains(&m) || !(1..=31).contains(&d) {
        return None;
    }
    let y = if m <= 2 { y - 1 } else { y };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let doy = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    Some(era * 146097 + doe - 719468)
}

/// Weight a set of active days against `today`, newest most — days, not files,
/// so one busy afternoon cannot outvote a fortnight.
pub fn recency(days: &std::collections::BTreeSet<i64>, today: i64) -> f64 {
    weighted(days.iter().copied(), today, HALF_LIFE_DAYS)
}

/// The same, over any days and any half-life — a parameter so that the constant
/// can be doubted on demand.
pub fn weighted(days: impl Iterator<Item = i64>, today: i64, half_life: f64) -> f64 {
    let total: f64 = days
        .map(|d| 0.5f64.powf(((today - d).max(0)) as f64 / half_life))
        .sum();
    // `+ 0.0` is not redundant: Rust sums `f64` from `-0.0`, so a memory with no
    // days prints as `-0.00`.
    total + 0.0
}

/// The days one memory was opened and changed, corpus-wide — days, not a score,
/// so the weighting can change. Sorted and unique.
#[derive(Debug, Default, Clone, serde::Serialize, serde::Deserialize)]
pub struct MemoryDays {
    /// Days something opened it with `Read`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub reads: Vec<i64>,
    /// Days something wrote or edited it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub edits: Vec<i64>,
}

/// Union an earlier `memory-days.json` into this run's — days are history — and
/// report how many only it had. Unparseable is an error, never an empty record.
pub fn carry_forward(
    path: &std::path::Path,
    days: &mut BTreeMap<String, MemoryDays>,
) -> Result<usize> {
    // No file at all is the first run, and is fine.
    let Ok(text) = std::fs::read_to_string(path) else {
        return Ok(0);
    };
    // Fatal, not zero, which would read as nothing to carry.
    let earlier: BTreeMap<String, MemoryDays> = serde_json::from_str(&text).with_context(|| {
        format!(
            "{} exists but will not parse — refusing to overwrite it, because that \
             would delete every day it records",
            path.display()
        )
    })?;
    let mut carried = 0usize;
    for (name, was) in earlier {
        let now = days.entry(name).or_default();
        for (mine, theirs) in [(&mut now.reads, was.reads), (&mut now.edits, was.edits)] {
            let before = mine.len();
            mine.extend(theirs);
            mine.sort_unstable();
            mine.dedup();
            carried += mine.len() - before;
        }
    }
    Ok(carried)
}

/// The days an agent was present in each project, kept for a resumed mine —
/// [`crate::mine::Carried`].
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct DaysSeen {
    writes: BTreeMap<String, std::collections::BTreeSet<i64>>,
    memory_reads: BTreeMap<String, std::collections::BTreeSet<i64>>,
    memory_edits: BTreeMap<String, std::collections::BTreeSet<i64>>,
}

/// The project a path belongs to: its first element under the code root.
fn project_of(path: &str, code_root: &str) -> Option<String> {
    let root = code_root.trim_end_matches('/');
    let rest = path.strip_prefix(root)?.strip_prefix('/')?;
    let name = rest.split('/').next()?;
    (!name.is_empty()).then(|| name.to_string())
}

/// A path's position under the code root, prefix kept, so a query naming a
/// repository works like any other substring.
fn relative_to(path: &str, code_root: &str) -> Option<String> {
    let root = code_root.trim_end_matches('/');
    let rest = path.strip_prefix(root)?.strip_prefix('/')?;
    (!rest.is_empty() && rest.contains('/')).then(|| rest.to_string())
}

/// Whether work can be attributed to a path: not build output, dependencies or logs.
fn attributable(rel: &str) -> bool {
    const GENERATED: [&str; 14] = [
        "node_modules",
        "dist",
        "build",
        "target",
        "coverage",
        "logs",
        "log",
        ".venv",
        "venv",
        "__pycache__",
        ".gradle",
        ".angular",
        ".next",
        ".cache",
    ];
    const LEFTOVER: [&str; 5] = [".log", ".bak", ".tmp", ".orig", ".rej"];
    let mut segments = rel.split('/');
    !segments.any(|s| GENERATED.contains(&s)) && !LEFTOVER.iter().any(|s| rel.ends_with(s))
}

/// Whether a path on another machine is one work can be attributed to — the
/// same idea and a different list, since a remote path answers to no code root.
fn remotely_attributable(path: &str) -> bool {
    const SCRATCH: [&str; 5] = ["/tmp/", "/var/tmp/", "/proc/", "/sys/", "/dev/"];
    !SCRATCH.iter().any(|dir| path.starts_with(dir)) && attributable(path)
}

/// The memory a corpus path names, by its stem. A glob names none.
fn memory_of(path: &str, memory_root: &str) -> Option<String> {
    let root = memory_root.trim_end_matches('/');
    let rest = path.strip_prefix(root)?.strip_prefix('/')?;
    let stem = rest.strip_suffix(".md")?;
    let pattern = stem.contains(['*', '?', '[', ']', '{', '}']);
    (!stem.is_empty() && !stem.contains('/') && stem != "MEMORY" && !pattern)
        .then(|| stem.to_string())
}

/// One transcript file and the session whose work it records.
struct Transcript {
    path: std::path::PathBuf,
    /// The session id that owns this work — for a delegated transcript, the session
    /// that dispatched it.
    owner: String,
    delegated: bool,
}

/// Every transcript under a project directory, by owner; a subagent's work
/// belongs to the session that dispatched it.
fn transcripts_under(projects_root: &Path) -> Vec<Transcript> {
    fn descend(dir: &Path, owner: &str, out: &mut Vec<Transcript>) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            // `file_type` does not follow symlinks, where `is_dir` would recurse a link
            // back to an ancestor until the stack gives out.
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            if kind.is_dir() {
                descend(&path, owner, out);
            } else if reader::transcript::is_transcript(&path) {
                out.push(Transcript {
                    path,
                    owner: owner.to_string(),
                    delegated: true,
                });
            }
        }
    }

    let mut out = Vec::new();
    let Ok(roots) = std::fs::read_dir(projects_root) else {
        return out;
    };
    for root in roots.flatten() {
        if !root.path().is_dir() {
            continue;
        }
        let Ok(entries) = std::fs::read_dir(root.path()) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let stem = path
                .file_stem()
                .unwrap_or_default()
                .to_string_lossy()
                .to_string();
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            if kind.is_dir() {
                // A session's own directory: everything beneath it is work it
                // dispatched, however deeply nested.
                descend(&path, &stem, &mut out);
            } else if reader::transcript::is_transcript(&path) {
                out.push(Transcript {
                    path,
                    owner: stem,
                    delegated: false,
                });
            }
        }
    }
    // A session's own transcript before anything it dispatched, so the name is
    // resolved before a subagent can settle the agent under a bare id.
    out.sort_by(|a, b| {
        a.owner
            .cmp(&b.owner)
            .then(a.delegated.cmp(&b.delegated))
            .then(a.path.cmp(&b.path))
    });
    out
}

/// Session id → name, from the live registry at `~/.claude/sessions`, keyed by pid.
pub fn registry_names(dir: &Path) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    let Ok(entries) = std::fs::read_dir(dir) else {
        return out;
    };
    for entry in entries.flatten() {
        let Ok(text) = std::fs::read_to_string(entry.path()) else {
            continue;
        };
        let Ok(json) = serde_json::from_str::<serde_json::Value>(&text) else {
            continue;
        };
        if let (Some(id), Some(name)) = (json["sessionId"].as_str(), json["name"].as_str())
            && !name.is_empty()
        {
            out.insert(id.to_string(), name.to_string());
        }
    }
    out
}

/// The name a transcript first records for itself; stale after a rename.
fn named_in_transcript(text: &[u8]) -> Option<String> {
    let needle = b"named this session ";
    let mut start = find_at(text, needle, 0)? + needle.len();
    // Skip the opening quote in whichever form it takes.
    while matches!(text.get(start), Some(b'\\') | Some(b'"')) {
        start += 1;
    }
    let end = (start..text.len()).find(|&i| text[i] == b'\\' || text[i] == b'"')?;
    let name = std::str::from_utf8(&text[start..end]).ok()?;
    (!name.is_empty() && name.len() <= 40).then(|| name.to_string())
}

/// The name a session goes by now: the last `agent-name` line carrying its own
/// session id.
fn titled_in_transcript(text: &[u8], owner: &str) -> Option<String> {
    // The actor's order: the name it was given wins over the title, where the
    // console prefers the title — see [`reader::transcript::AS_ACTOR`].
    let written: Vec<Vec<u8>> = reader::transcript::AS_ACTOR
        .iter()
        .map(|line| reader::transcript::name_needle(line))
        .collect();
    written
        .iter()
        .find_map(|needle| last_titled(text, needle, owner))
}

/// The value on the last line opening with `needle`, when that line is `owner`'s.
fn last_titled(text: &[u8], needle: &[u8], owner: &str) -> Option<String> {
    let start = last_at(text, needle)? + needle.len();
    let end = find_at(text, b"\"", start)?;
    let line = find_at(text, b"\n", end).unwrap_or(text.len());
    // A line naming another session is not this session's name.
    find_at(&text[end..line], owner.as_bytes(), 0)?;
    let name = std::str::from_utf8(&text[start..end]).ok()?;
    (!name.is_empty() && name.len() <= 40).then(|| name.to_string())
}

/// The key holding the path, inside a tool call's `input` object.
const PATH_KEY: &[u8] = b"\"file_path\":\"";

/// One `Bash` call: the command, the id its result will name, and what the
/// author said it was for.
#[derive(Debug, Clone)]
pub struct BashCall {
    pub id: String,
    pub command: String,
    /// The caller's description of the command — a claim, never evidence of what ran.
    pub description: Option<String>,
}

/// The `Bash` calls on one transcript line, with the directory they ran in.
#[derive(Debug, Clone)]
pub struct BashLine {
    pub cwd: Option<String>,
    /// When the line was written (RFC 3339, UTC) — the time of the CALL, not its
    /// result. Absent rather than defaulted: these rows are counted into days.
    pub at: Option<String>,
    pub calls: Vec<BashCall>,
}

/// The `Bash` calls on one transcript line, each with its id — the join to the result
/// that arrives on a later line.
pub fn bash_calls_with_ids(line: &[u8]) -> Option<BashLine> {
    find_at(line, b"\"name\":\"Bash\"", 0)?;
    let row: serde_json::Value = serde_json::from_slice(line).ok()?;
    let cwd = row["cwd"]
        .as_str()
        .filter(|c| !c.is_empty())
        .map(str::to_string);
    let content = row["message"]["content"].as_array()?;
    let commands = content
        .iter()
        .filter(|item| item["type"] == "tool_use" && item["name"] == "Bash")
        .filter_map(|item| {
            Some(BashCall {
                id: item["id"].as_str().unwrap_or_default().to_string(),
                command: item["input"]["command"].as_str()?.to_string(),
                description: item["input"]["description"].as_str().map(str::to_string),
            })
        })
        .collect();
    Some(BashLine {
        cwd,
        at: row["timestamp"].as_str().map(str::to_string),
        calls: commands,
    })
}

/// Now, as the artefacts are stamped: ISO-8601, to the second.
pub fn now() -> String {
    chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true)
}

/// Find `needle` in `hay` starting at `from`. `memmem`, not a byte-by-byte
/// compare: the mine searches every line of every transcript this way.
fn find_at(hay: &[u8], needle: &[u8], from: usize) -> Option<usize> {
    if needle.is_empty() || from > hay.len() {
        return None;
    }
    memchr::memmem::find(&hay[from..], needle).map(|at| at + from)
}

/// Find the LAST `needle` in `hay`, searched from the end: the line the CLI
/// re-appends sits a few kilobytes from the end of a file that can be gigabytes.
fn last_at(hay: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() {
        return None;
    }
    memchr::memmem::rfind(hay, needle)
}

/// The value of a `"key":"…"` field, as bytes, without parsing the line.
fn field<'a>(line: &'a [u8], key: &str) -> Option<&'a [u8]> {
    let needle = format!("\"{key}\":\"");
    let start = find_at(line, needle.as_bytes(), 0)? + needle.len();
    let end = find_at(line, b"\"", start)?;
    Some(&line[start..end])
}

/// The harness's own words for a call the user would not allow, anchored to the
/// front — see [`reader::outcome::Verdict`].
const REFUSED: &[u8] = b"\"content\":\"The user doesn't want to proceed with this tool use";

/// How often a result printed a line of each memory back with the memory's name in
/// front, as a search over the corpus does.
fn grep_matched_memories(text: &[u8], memory_root: &str) -> BTreeMap<String, usize> {
    // Built from `memory_root`, never a hardcoded `/memory/`, which silently
    // matches nothing in a test.
    let needle = format!("{}/", memory_root.trim_end_matches('/'));
    let needle = needle.as_bytes();
    let mut out = BTreeMap::new();
    for line in text.split(|c| *c == b'\n') {
        if find_at(line, b"\"type\":\"tool_result\"", 0).is_none()
            || find_at(line, needle, 0).is_none()
        {
            continue;
        }
        // Counted ONCE per result, not per matching line: this records that the session
        // was shown the memory, not how loudly.
        let mut seen: BTreeSet<String> = BTreeSet::new();
        let mut at = 0;
        while let Some(found) = find_at(line, needle, at) {
            let start = found + needle.len();
            let rest = &line[start..];
            let Some(end) = rest.iter().position(|c| !is_name_byte(*c)) else {
                break;
            };
            at = start + end;
            // The stem must be followed by exactly `.md:`.
            if !rest[end..].starts_with(b".md:") {
                continue;
            }
            if end == 0 {
                continue;
            }
            if let Ok(name) = std::str::from_utf8(&rest[..end]) {
                seen.insert(name.to_string());
            }
        }
        for name in seen {
            *out.entry(name).or_default() += 1;
        }
    }
    out
}

/// A byte that may appear in a memory's canonical id (its filename stem).
fn is_name_byte(c: u8) -> bool {
    c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'_'
}

/// What became of every call in one transcript, by id. `Ok` is kept: absent means
/// no result came back at all ([`reader::outcome::Verdict::Unknown`]).
fn outcomes(text: &[u8]) -> std::collections::HashMap<String, reader::outcome::Verdict> {
    let mut out = std::collections::HashMap::new();
    for line in text.split(|c| *c == b'\n') {
        if let Some((call, verdict)) = tool_result(line) {
            out.insert(call, verdict);
        }
    }
    out
}

/// The `cd` targets each call's output says the shell refused — not the exit
/// status: `cd nope; cat x` exits 0.
pub fn refusals(text: &[u8]) -> std::collections::HashMap<String, Vec<String>> {
    let mut out = std::collections::HashMap::new();
    for line in text.split(|c| *c == b'\n') {
        // The gate comes from the parser, not from here: a private needle hid zsh's
        // lower-cased wording and bash's `Not a directory`.
        if !reader::outcome::may_hold_refusal(line)
            || find_at(line, b"\"type\":\"tool_result\"", 0).is_none()
        {
            continue;
        }
        let Ok(row) = serde_json::from_slice::<serde_json::Value>(line) else {
            continue;
        };
        let Some(items) = row["message"]["content"].as_array() else {
            continue;
        };
        for item in items {
            let Some(call) = item["tool_use_id"].as_str() else {
                continue;
            };
            // A result's content is a string on some rows and a list of blocks on others.
            // Not `to_string()` on the list — that re-escapes every newline.
            let said = match &item["content"] {
                serde_json::Value::String(text) => text.clone(),
                serde_json::Value::Array(blocks) => blocks
                    .iter()
                    .filter_map(|block| block["text"].as_str())
                    .collect::<Vec<_>>()
                    .join("\n"),
                _ => continue,
            };
            let refused = reader::outcome::refused_dirs(&said);
            if !refused.is_empty() {
                out.insert(call.to_string(), refused);
            }
        }
    }
    out
}

/// Whether this transcript only titles another conversation: it makes no tool
/// call and writes an `ai-title`. The tool-call test runs first.
fn titling(text: &[u8]) -> bool {
    if find_at(text, b"\"type\":\"tool_use\"", 0).is_some() {
        return false;
    }
    const TITLED: &[u8] = b"\"type\":\"ai-title\"";
    const ASKED: &[u8] = b"Below is part of a conversation between a person and a coding agent";
    find_at(text, TITLED, 0).is_some() || find_at(text, ASKED, 0).is_some()
}

/// Whether the tool call whose name begins at `at` succeeded; an unreadable id
/// counts as completed.
fn call_completed(
    line: &[u8],
    at: usize,
    outcomes: &std::collections::HashMap<String, reader::outcome::Verdict>,
) -> bool {
    let Some(id) = call_id(line, at) else {
        return true;
    };
    outcomes
        .get(id)
        .copied()
        .unwrap_or(reader::outcome::Verdict::Unknown)
        .completed()
}

/// The `file_path` inside one tool call's input, looked up within `limit`.
fn path_in(line: &[u8], input: usize, limit: usize) -> Option<&str> {
    let key = find_at(line, PATH_KEY, input)?;
    if key >= limit {
        return None;
    }
    let start = key + PATH_KEY.len();
    let end = find_at(line, b"\"", start)?;
    std::str::from_utf8(&line[start..end]).ok()
}

/// The tool-use id of the call a needle landed inside, shared with
/// [`call_completed`] so the two cannot disagree.
fn call_id(line: &[u8], at: usize) -> Option<&str> {
    const ID: &[u8] = b"\"id\":\"";
    let start = last_at(&line[..at], ID).map(|pos| pos + ID.len())?;
    let end = find_at(line, b"\"", start)?;
    std::str::from_utf8(&line[start..end]).ok()
}

/// The call a `tool_result` line answers, and what became of it. Needles rather
/// than a parse: a result carries the command's whole output.
pub fn tool_result(line: &[u8]) -> Option<(String, reader::outcome::Verdict)> {
    find_at(line, b"\"type\":\"tool_result\"", 0)?;
    const ID: &[u8] = b"\"tool_use_id\":\"";
    let start = find_at(line, ID, 0)? + ID.len();
    let end = start + line[start..].iter().position(|c| *c == b'"')?;
    let id = std::str::from_utf8(&line[start..end]).ok()?.to_string();
    let verdict = if find_at(line, REFUSED, 0).is_some() {
        reader::outcome::Verdict::Rejected
    } else if find_at(line, b"\"is_error\":true", 0).is_some() {
        reader::outcome::Verdict::Failed
    } else {
        reader::outcome::Verdict::Ok
    };
    Some((id, verdict))
}

/// Whether a transcript line is somebody typing, not a tool result — matched on
/// the JSON key, which a string cannot spell.
pub fn is_prompt(line: &[u8]) -> bool {
    field(line, "type") == Some(b"user") && find_at(line, b"\"type\":\"tool_result\"", 0).is_none()
}

/// A prompt's own id, so a re-appended prompt is the same instruction, not a new one.
pub fn prompt_id(line: &[u8]) -> Option<String> {
    field(line, "uuid").and_then(|id| std::str::from_utf8(id).ok().map(str::to_string))
}

/// Count one transcript's tool calls into `agent`, and note the days.
fn scan_transcript(
    text: &[u8],
    code_root: &str,
    memory_root: &str,
    home: &str,
    agent: &mut Agent,
    seen: &mut DaysSeen,
    wrote: &mut LastWriter,
) {
    // Borrowed field by field: the compiler cannot see the two counters are disjoint.
    let Agent {
        name: agent_name,
        reads: agent_reads,
        writes: agent_writes,
        memories,
        paths,
        shell_paths,
        remote_paths,
        first: earliest,
        last,
        ..
    } = agent;
    // What became of each call — read ahead, because the answer is always below
    // the question.
    let outcomes = outcomes(text);
    // A whole-transcript pass: the evidence is a tool RESULT, which the walk below
    // does not visit.
    for (name, hits) in grep_matched_memories(text, memory_root) {
        memories.entry(name).or_default().grep_matches += hits;
    }
    // What the shell said it could not do — see [`refusals`]. A refused `cd` must
    // not be applied to the walk below.
    let refusals = refusals(text);
    // Built once per transcript rather than once per line — the needles are
    // fixed and the corpus is millions of lines.
    let needles: Vec<(String, bool)> = TOOLS
        .iter()
        .map(|(tool, is_write)| (format!("\"name\":\"{tool}\",\"input\":{{"), *is_write))
        .collect();
    for line in text.split(|&c| c == b'\n') {
        if line.is_empty() {
            continue;
        }
        let mut day = None;
        let stamp = field(line, "timestamp").and_then(|t| std::str::from_utf8(t).ok());
        if let Some(stamp) = stamp {
            if earliest.is_empty() || stamp < earliest.as_str() {
                *earliest = stamp.to_string();
            }
            if stamp > last.as_str() {
                *last = stamp.to_string();
            }
            day = day_number(stamp);
        }
        let minute = stamp.and_then(reader::outcome::minute);
        // The miner takes its time from the row it is already walking, so the
        // call's own stamp is not needed here.
        if let Some(BashLine { cwd, calls, .. }) = bash_calls_with_ids(line) {
            // The description is deliberately not read: the miner is a static analysis of
            // what ran. See [`BashCall::description`].
            for BashCall {
                id: call, command, ..
            } in calls
            {
                let Ok(parsed) = reader::project::read(&command) else {
                    continue;
                };
                let found = reader::shell_files::extract_knowing(
                    &parsed,
                    cwd.as_deref(),
                    home,
                    refusals.get(&call).map_or(&[][..], Vec::as_slice),
                );
                // A path counts only if its command certainly ran.
                let verdict = outcomes
                    .get(&call)
                    .copied()
                    .unwrap_or(reader::outcome::Verdict::Unknown);
                // A refusal drops the whole call; everything else is recorded under one of two
                // claims, never thrown away for being unsure.
                for used in found
                    .files
                    .into_iter()
                    .filter(|_| verdict != reader::outcome::Verdict::Rejected)
                {
                    if let (true, Some(minute)) = (used.write, minute) {
                        wrote.note(&used.path, agent_name, minute);
                    }
                    let certain = verdict.admits(used.reached);
                    let Some(rel) = relative_to(&used.path, code_root).filter(|p| attributable(p))
                    else {
                        // The corpus lies outside the code root: counted here.
                        if let Some(memory) = memory_of(&used.path, memory_root) {
                            if let Some(day) = day {
                                let days = if used.write {
                                    &mut seen.memory_edits
                                } else {
                                    &mut seen.memory_reads
                                };
                                days.entry(memory.clone()).or_default().insert(day);
                            }
                            // Four-way where the tool call is two-way: a command only may have opened it.
                            let use_ = memories.entry(memory).or_default();
                            match (certain, used.write) {
                                (true, true) => use_.edits += 1,
                                (true, false) => use_.reads += 1,
                                (false, true) => use_.maybe_edits += 1,
                                (false, false) => use_.maybe_reads += 1,
                            }
                        }
                        continue;
                    };
                    // The day counts, even though the count does not: recency decides which project
                    // an agent is listed under, and a session editing through `sed` was present.
                    if let (true, Some(project), Some(day)) =
                        (used.write, project_of(&used.path, code_root), day)
                    {
                        seen.writes.entry(project).or_default().insert(day);
                    }
                    let use_ = shell_paths.entry(rel).or_default();
                    match (certain, used.write) {
                        (true, true) => use_.edits += 1,
                        (true, false) => use_.reads += 1,
                        (false, true) => use_.maybe_edits += 1,
                        (false, false) => use_.maybe_reads += 1,
                    }
                }
                // Work on another machine, kept under its host, with no code-root filter.
                for used in found
                    .remote
                    .into_iter()
                    .filter(|_| verdict != reader::outcome::Verdict::Rejected)
                {
                    if !remotely_attributable(&used.path) {
                        continue;
                    }
                    let use_ = remote_paths
                        .entry(format!("{}:{}", used.host, used.path))
                        .or_default();
                    if used.write {
                        use_.edits += 1;
                    } else {
                        use_.reads += 1;
                    }
                }
            }
        }
        // A line can carry more than one tool call; a batched turn that opens six files
        // is six reads.
        for (head, is_write) in &needles {
            let is_write = *is_write;
            let mut from = 0;
            while let Some(at) = find_at(line, head.as_bytes(), from) {
                let input = at + head.len();
                from = input;
                // Bounded by the next tool call so a call carrying no path cannot borrow the
                // following call's. A payload cannot forge the marker: its quotes are escaped.
                let limit = find_at(line, b"\"name\":\"", input).unwrap_or(line.len());
                // A tool call that failed did nothing: 990 failed `Edit`s and 289 `Write`s were
                // counted as changes to files they never altered.
                if !call_completed(line, at, &outcomes) {
                    continue;
                }
                let Some(path) = path_in(line, input, limit) else {
                    continue;
                };
                if let (true, Some(minute)) = (is_write, minute) {
                    wrote.note(path, agent_name, minute);
                }
                if let Some(project) = project_of(path, code_root) {
                    let counter = if is_write {
                        &mut *agent_writes
                    } else {
                        &mut *agent_reads
                    };
                    *counter.entry(project.clone()).or_insert(0) += 1;
                    if let (true, Some(day)) = (is_write, day) {
                        seen.writes.entry(project).or_default().insert(day);
                    }
                    if let Some(rel) = relative_to(path, code_root).filter(|p| attributable(p)) {
                        let use_ = paths.entry(rel).or_default();
                        if is_write {
                            use_.edits += 1;
                        } else {
                            use_.reads += 1;
                        }
                    }
                } else if let Some(memory) = memory_of(path, memory_root) {
                    // The day, beside the count: a memory opened forty times in one afternoon
                    // outranks one opened daily for a fortnight, on counts alone.
                    if let Some(day) = day {
                        let days = if is_write {
                            &mut seen.memory_edits
                        } else {
                            &mut seen.memory_reads
                        };
                        days.entry(memory.clone()).or_default().insert(day);
                    }
                    let use_ = memories.entry(memory).or_default();
                    if is_write {
                        use_.edits += 1;
                    } else {
                        use_.reads += 1;
                    }
                }
            }
        }
    }
}

/// Where a scan reads from. Bundled because passing five paths positionally is
/// how `memory_root` ends up handed to `code_root`.
#[derive(Clone, Copy)]
pub struct Roots<'a> {
    pub projects: &'a Path,
    pub sessions: &'a Path,
    pub code_root: &'a str,
    pub memory_root: &'a str,
    pub home: &'a str,
}

/// Read only what changed since `from` and return the next run's state. One
/// unprovable append forces a full re-read. `renames` is [`crate::renames::of`] the
/// code root, or empty for a caller that asks nothing about files: git takes seconds.
pub fn scan_resumed(
    at: Roots<'_>,
    generated: &str,
    from: Option<crate::mine::Carried>,
    renames: BTreeMap<String, String>,
) -> Result<(Agents, crate::mine::Carried)> {
    let Roots {
        projects: projects_root,
        sessions: sessions_dir,
        code_root,
        memory_root,
        home,
    } = at;
    let names = registry_names(sessions_dir);
    let held = from.unwrap_or_default();
    // Seeded from the CARRIED raw roster, never `agents.json` — the rename map is
    // not idempotent. See [`crate::mine::Carried::agents`].
    let mut by_name: BTreeMap<String, Agent> = held
        .agents
        .iter()
        .cloned()
        .map(|a| (a.name.clone(), a))
        .collect();
    let mut wrote = LastWriter::default();
    let mut days: BTreeMap<String, DaysSeen> = held.days;
    // "Now" is the mine's own stamp, so the weights are a property of the artefact.
    let today = day_number(generated).unwrap_or(0);

    std::fs::metadata(projects_root)
        .with_context(|| format!("reading {}", projects_root.display()))?;
    // The name an owner settled on, carried because a session is named in the HEAD
    // of its transcript and a resumed run reads only the tail.
    let mut resolved: BTreeMap<String, String> = held.resolved;

    let found = transcripts_under(projects_root);
    let present: Vec<std::path::PathBuf> = found.iter().map(|t| t.path.clone()).collect();
    let plan = reader::watermark::plan(&held.marks, &present);
    // A full re-read discards what was carried, or everything doubles.
    let incoherent = held.marks.is_empty() && !held.agents.is_empty();
    if incoherent {
        eprintln!(
            "⚠ resume state has no watermarks but a roster of {} — re-reading everything",
            held.agents.len()
        );
    }
    if incoherent || matches!(plan, reader::watermark::Plan::Full { .. }) {
        by_name.clear();
        days.clear();
        resolved.clear();
    }
    let mut marks: BTreeMap<String, reader::watermark::Watermark> = BTreeMap::new();

    for transcript in &found {
        let key = transcript.path.to_string_lossy().into_owned();
        // Where this run starts in this file: the beginning unless the plan proved the
        // prefix untouched.
        let resume = match &plan {
            reader::watermark::Plan::Full { .. } => None,
            reader::watermark::Plan::Resume { tails, .. } => match tails.get(&key) {
                Some(held) => Some(held.clone()),
                None => match held.marks.get(&key) {
                    // Unchanged since the last run: nothing to read, but its
                    // watermark has to survive into the next run's state.
                    Some(unchanged) => {
                        marks.insert(key, unchanged.clone());
                        continue;
                    }
                    // Never seen before: read it whole, carrying nothing.
                    None => None,
                },
            },
        };
        let start = resume.as_ref().map_or(0, |mark| mark.read_to);
        let Ok(text) = read_from(&transcript.path, start) else {
            continue;
        };
        // Only meaningful for a whole read: a tail does not contain the header.
        if start == 0 && titling(&text) {
            continue;
        }
        // The name it goes by now, then the registry, then the reminder, then the id:
        // the registry now holds a CLI-invented name (`code-c4`), so it cannot come
        // first — see [`titled_in_transcript`]. An unnamed session shows its id rather
        // than joining an "unknown" bucket.
        let name = resolved
            .entry(transcript.owner.clone())
            .or_insert_with(|| {
                // Only a session's own transcript names it; quoting a name is not being called one.
                (!transcript.delegated)
                    .then(|| titled_in_transcript(&text, &transcript.owner))
                    .flatten()
                    .or_else(|| names.get(&transcript.owner).cloned())
                    .or_else(|| {
                        (!transcript.delegated)
                            .then(|| named_in_transcript(&text))
                            .flatten()
                    })
                    .unwrap_or_else(|| transcript.owner.clone())
            })
            .clone();
        let agent = by_name.entry(name.clone()).or_insert_with(|| Agent {
            name,
            ..Agent::default()
        });
        // The owner id, so a delegated transcript records the session that dispatched it.
        agent.sessions.insert(transcript.owner.clone());
        // Counted once per transcript, not once per READ: a resumed run reads the tail
        // of a file already counted. `resume.is_none()` is "reading from the start".
        if resume.is_none() {
            if transcript.delegated {
                agent.delegated += 1;
            } else {
                agent.transcripts += 1;
            }
        }
        scan_transcript(
            &text,
            code_root,
            memory_root,
            home,
            agent,
            days.entry(agent.name.clone()).or_default(),
            &mut wrote,
        );
        // Taken AFTER the read, at the length consumed.
        if let Some(mark) = reader::watermark::observe(&transcript.path) {
            marks.insert(key, mark);
        }
    }

    // Memory days are unioned across agents, where project days are not: a memory
    // is the corpus's, and two agents opening it on one day is one day of it being live.
    type DaySet = std::collections::BTreeSet<i64>;
    let mut memory_read_days: BTreeMap<String, DaySet> = BTreeMap::new();
    let mut memory_edit_days: BTreeMap<String, DaySet> = BTreeMap::new();
    for agent in by_name.values_mut() {
        agent.opened.clear();
        agent.returned.clear();
    }
    for (name, seen) in &days {
        // Sets, because two agents opening one memory on the same day is one day
        // of it being live — appending to a list would count it twice and make
        // the shared memories look busier than the depended-on ones.
        for (memory, when) in &seen.memory_reads {
            memory_read_days
                .entry(memory.clone())
                .or_default()
                .extend(when);
        }
        for (memory, when) in &seen.memory_edits {
            memory_edit_days
                .entry(memory.clone())
                .or_default()
                .extend(when);
        }

        let Some(agent) = by_name.get_mut(name) else {
            continue;
        };
        for (project, when) in &seen.writes {
            agent
                .recent_writes
                .insert(project.clone(), recency(when, today));
        }
        let mut distinct: BTreeMap<i64, usize> = BTreeMap::new();
        for day in seen.memory_reads.values().flatten() {
            *distinct.entry(*day).or_default() += 1;
        }
        let since = |first: i64| -> BTreeMap<String, usize> {
            seen.memory_reads
                .iter()
                .map(|(memory, when)| {
                    let days = when.range(first..).filter(|day| distinct[*day] <= SWEEP);
                    (memory.clone(), days.count())
                })
                .filter(|(_, days)| *days > 0)
                .collect()
        };
        agent.opened = since(i64::MIN);
        agent.returned = since(today - RETURN_WINDOW + 1);
    }

    // A renamed file has been filed under both names by tools and shell; git alone
    // knows they are one file, so its answer is applied here, at the end.
    let mut agents: Vec<Agent> = by_name.into_values().collect();
    // Taken BEFORE `rename_keys`: what is carried is the raw accumulation.
    let raw_roster = agents.clone();
    for agent in &mut agents {
        agent.paths = rename_keys(std::mem::take(&mut agent.paths), &renames);
        agent.shell_paths = rename_keys(std::mem::take(&mut agent.shell_paths), &renames);
    }
    agents.sort_by_key(|a| {
        let total: usize = a.reads.values().sum::<usize>() + a.writes.values().sum::<usize>();
        (std::cmp::Reverse(total), a.name.clone())
    });
    let memory_days = memory_read_days
        .keys()
        .chain(memory_edit_days.keys())
        .cloned()
        .collect::<std::collections::BTreeSet<_>>()
        .into_iter()
        .map(|memory| {
            let days = |from: &BTreeMap<String, DaySet>| {
                from.get(&memory)
                    .map(|set| set.iter().copied().collect())
                    .unwrap_or_default()
            };
            let use_ = MemoryDays {
                reads: days(&memory_read_days),
                edits: days(&memory_edit_days),
            };
            (memory, use_)
        })
        .collect();

    let carried = crate::mine::Carried {
        generated: generated.to_string(),
        marks,
        resolved,
        days,
        agents: raw_roster,
    };
    Ok((
        Agents {
            generated: generated.to_string(),
            wrote,
            renames,
            memory_days,
            agents,
        },
        carried,
    ))
}

/// A transcript from `start` to its end. Seeks rather than reading and slicing:
/// the files are gigabytes.
fn read_from(path: &Path, start: u64) -> std::io::Result<Vec<u8>> {
    use std::io::{Read, Seek, SeekFrom};
    let mut file = std::fs::File::open(path)?;
    if start > 0 {
        file.seek(SeekFrom::Start(start))?;
    }
    let mut buf = Vec::new();
    file.read_to_end(&mut buf)?;
    Ok(buf)
}

/// Re-key a path map onto the names those files now have.
fn rename_keys<T: Default + Merge>(
    map: BTreeMap<String, T>,
    renames: &BTreeMap<String, String>,
) -> BTreeMap<String, T> {
    let mut out: BTreeMap<String, T> = BTreeMap::new();
    for (path, value) in map {
        let key = renames.get(&path).cloned().unwrap_or(path);
        out.entry(key).or_default().merge(value);
    }
    out
}

/// Adding one file's figures to another's, for re-keying two names onto one file.
pub trait Merge {
    fn merge(&mut self, other: Self);
}

impl Merge for MemoryUse {
    fn merge(&mut self, other: Self) {
        // Destructured so a new field cannot quietly go unmerged — a counter missing
        // here is reset to zero for every entry, which is how `maybe_reads` was first lost.
        let MemoryUse {
            reads,
            edits,
            maybe_reads,
            maybe_edits,
            grep_matches,
        } = other;
        self.reads += reads;
        self.edits += edits;
        self.maybe_reads += maybe_reads;
        self.maybe_edits += maybe_edits;
        self.grep_matches += grep_matches;
    }
}
