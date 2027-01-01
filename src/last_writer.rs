//! Who last wrote each file — the one question `staged-check` asks.
//!
//! By a tool or by a command, and a command that may not have got that far counts: for
//! a warning, somebody who probably wrote it is better than who certainly did before.
//! A full mine builds from empty; only a resumed mine absorbs onto the carried map.

use std::collections::BTreeMap;
use std::path::Path;

use anyhow::{Context, Result};

/// The artefact's name under the cache directory.
pub const FILE: &str = "last-writer.json";

/// The last recorded write of one path.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Wrote {
    /// The agent the evidence says wrote it.
    pub who: String,
    /// Minutes since the epoch, so a caller can say how recent the claim is.
    pub minute: i64,
}

/// Absolute path → its last recorded writer. Keyed absolutely, like its rows.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct LastWriter(pub BTreeMap<String, Wrote>);

impl LastWriter {
    /// One write. The later one stands, and of two sessions in one minute always the
    /// same, in whatever order the transcripts are read.
    pub fn note(&mut self, path: &str, who: &str, minute: i64) {
        // An empty path is not a path.
        if path.is_empty() {
            return;
        }
        match self.0.get_mut(path) {
            Some(seen) if (minute, who) <= (seen.minute, seen.who.as_str()) => {}
            Some(seen) => {
                seen.who = who.to_string();
                seen.minute = minute;
            }
            None => {
                let who = who.to_string();
                self.0.insert(path.to_string(), Wrote { who, minute });
            }
        }
    }

    /// Fold the writes of a later scan on top of what is known.
    pub fn absorb(&mut self, tail: &LastWriter) {
        for (path, wrote) in &tail.0 {
            self.note(path, &wrote.who, wrote.minute);
        }
    }

    /// What the record says about one absolute path.
    pub fn who_wrote(&self, path: &str) -> Option<&Wrote> {
        self.0.get(path)
    }

    /// The agent last recorded writing a memory, by stem. `memory_dir` must be the
    /// logical `~/.claude` spelling, or every lookup misses silently.
    pub fn of_memory(&self, memory_dir: &str, memory: &str) -> Option<&str> {
        let dir = memory_dir.trim_end_matches('/');
        // The index is named in full; every other memory is a stem.
        let file = if memory.ends_with(".md") {
            memory.to_string()
        } else {
            format!("{memory}.md")
        };
        self.who_wrote(&format!("{dir}/{file}"))
            .map(|wrote| wrote.who.as_str())
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Absent is `None`, never an empty map that would read as all-clear.
    pub fn load(at: &Path) -> Result<Option<Self>> {
        if !at.exists() {
            return Ok(None);
        }
        let text =
            std::fs::read_to_string(at).with_context(|| format!("reading {}", at.display()))?;
        Ok(Some(
            serde_json::from_str(&text).with_context(|| format!("parsing {}", at.display()))?,
        ))
    }

    pub fn save(&self, at: &Path) -> Result<()> {
        crate::atomic::write(at, &serde_json::to_vec(self)?)
    }
}
