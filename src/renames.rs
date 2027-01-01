//! What each renamed file is called now, from git: the only evidence there is that two
//! names are one file.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result};

/// Every repository directly under the code root. An error is an error, never an
/// empty fleet; only an absent root and a plain file (`ENOTDIR`) are definite.
pub fn repositories(code_root: &Path) -> Result<Vec<PathBuf>> {
    let mut out = Vec::new();
    let entries = match std::fs::read_dir(code_root) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(out),
        other => other.with_context(|| format!("listing {}", code_root.display()))?,
    };
    for entry in entries {
        let path = entry
            .with_context(|| format!("listing {}", code_root.display()))?
            .path();
        // `try_exists`, because `exists()` reports "could not ask" as `false`.
        let is_repo = match path.join(".git").try_exists() {
            Err(e) if e.kind() == std::io::ErrorKind::NotADirectory => false,
            other => other.with_context(|| format!("probing {}", path.display()))?,
        };
        if is_repo {
            out.push(path);
        }
    }
    out.sort();
    Ok(out)
}

/// Every rename in one repository's history, newest first, as the old name and the new.
fn history(repo: &Path) -> Result<Vec<(String, String)>> {
    let mut cmd = Command::new("git");
    cmd.arg("-C").arg(repo);
    // Strip every `GIT_*` variable: a hook's `GIT_DIR` beats `-C`.
    for (key, _) in std::env::vars() {
        if key.starts_with("GIT_") {
            cmd.env_remove(key);
        }
    }
    let out = cmd
        .args([
            "-c",
            "core.quotePath=false",
            "log",
            "--diff-filter=R",
            "--find-renames",
            "--no-merges",
            "--name-status",
            "--format=",
        ])
        .output()
        // A failure here must not read as an empty history.
        .with_context(|| format!("running git log in {}", repo.display()))?;
    anyhow::ensure!(
        out.status.success(),
        "git log in {} exited {}: {}",
        repo.display(),
        out.status,
        String::from_utf8_lossy(&out.stderr)
    );
    // `R100 \t old \t new`.
    Ok(String::from_utf8_lossy(&out.stdout)
        .lines()
        .filter_map(|line| {
            let mut cols = line.split('\t').skip(1);
            Some((cols.next()?.to_string(), cols.next()?.to_string()))
        })
        .collect())
}

/// Every file some commit renamed and where it ended up, both by their path under the
/// code root.
pub fn of(code_root: &Path) -> Result<BTreeMap<String, String>> {
    let mut step: BTreeMap<String, String> = BTreeMap::new();
    for repo in repositories(code_root)? {
        let prefix = repo.strip_prefix(code_root).unwrap_or(&repo).display();
        for (was, now) in history(&repo)? {
            // Newest first, so an earlier commit's rename is the older fact.
            step.entry(format!("{prefix}/{was}"))
                .or_insert_with(|| format!("{prefix}/{now}"));
        }
    }
    // A chain of renames is walked to its end; bounded, since git will record a cycle.
    Ok(step
        .keys()
        .map(|from| {
            let mut to = from;
            for _ in 0..8 {
                match step.get(to) {
                    Some(next) if next != from => to = next,
                    _ => break,
                }
            }
            (from.clone(), to.clone())
        })
        .filter(|(from, to)| from != to)
        .collect())
}
