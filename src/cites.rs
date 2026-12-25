//! Claims about tickets, checked against the service that holds them: the `#N`
//! a memory cites, and the subject of a closed ticket. Neither is checkable
//! offline, so they belong in the nightly (memview#1179). Report, never rewrite
//! (memview#1227).

use std::collections::BTreeSet;

/// A task's number as a `#N` cites it: the tasks service's id, its own type so
/// it cannot be taken for a count or a line.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct TaskNumber(pub u64);

impl std::fmt::Display for TaskNumber {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.fmt(f)
    }
}

/// A `#N` as written, with whatever qualified it.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Cited {
    /// The token immediately before the `#`, if any — `memview`, `rxdb`,
    /// `angular/components`.
    pub qualifier: Option<String>,
    pub id: TaskNumber,
}

/// Every `#N` a body cites, qualifier included. A `#` opening a heading is not a
/// citation, so a digit must follow immediately; a CSS colour carries letters
/// and is refused; a six-digit run is refused too, since a false dangling report
/// is worse than a missed one on a check whose whole yield is about five.
pub fn citations(body: &str) -> BTreeSet<Cited> {
    let mut out = BTreeSet::new();
    let bytes = body.as_bytes();
    for (at, _) in body.match_indices('#') {
        let rest = &body[at + 1..];
        let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
        if digits.is_empty() || digits.len() > 5 {
            continue;
        }
        // A hex colour is digits then letters with no separator; a citation ends
        // at a word boundary.
        let after = rest[digits.len()..].chars().next();
        if after.is_some_and(|c| c.is_alphanumeric() || c == '_') {
            continue;
        }
        // A digit before the `#` is a range or a version, not a reference.
        if at > 0 && bytes[at - 1].is_ascii_digit() {
            continue;
        }
        let head = &body[..at];
        let start = head
            .rfind(|c: char| !(c.is_alphanumeric() || c == '_' || c == '-' || c == '/'))
            .map_or(0, |i| {
                i + head[i..].chars().next().map_or(1, char::len_utf8)
            });
        let qualifier = (start < at).then(|| head[start..].to_string());
        if let Ok(id) = digits.parse().map(TaskNumber) {
            out.insert(Cited { qualifier, id });
        }
    }
    out
}

/// Is this citation about OUR task service, or another project's tracker? A
/// qualified id is foreign unless the qualifier is ours: `rxdb#7804` and
/// `angular/components#33091` were reported as corpus rot. `ours` comes from the
/// service.
pub fn is_ours(cited: &Cited, ours: &BTreeSet<String>) -> bool {
    match &cited.qualifier {
        None => true,
        Some(name) => ours.contains(name),
    }
}

/// Phrases that assert a question is still open. Narrow on purpose: only the
/// phrased-as-a-question form has an oracle (memview#1227).
const STILL_OPEN: &[&str] = &[
    "is still unknown",
    "are still unknown",
    "remains unknown",
    "remain unknown",
    "still not known",
    "nobody has said",
    "nobody knows",
    "nobody can say",
    "no one knows",
    "and nothing checks",
    "and nothing uses",
    "and nothing says",
    "and nothing proposes",
    "and nothing reports",
    "and nothing tells",
    "is unclear",
    "we do not know",
    "it is not known",
];

/// Does this subject still ask the question the ticket was closed on?
///
/// Case-insensitive, because a subject may open with the phrase.
pub fn still_asks(subject: &str) -> bool {
    let lower = subject.to_lowercase();
    STILL_OPEN.iter().any(|phrase| lower.contains(phrase))
}

/// A repo-relative path a task's body cites in backticks. Backticks and an
/// extension both required, or prose is accused: over 140 open tasks, 98
/// citations of which 55 were absent. A path the text itself calls gone is no
/// claim that it is there.
pub fn cited_paths(body: &str) -> std::collections::BTreeSet<String> {
    let mut out = std::collections::BTreeSet::new();
    let chars: Vec<char> = body.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        if chars[i] != '`' {
            i += 1;
            continue;
        }
        let start = i + 1;
        let mut j = start;
        while j < chars.len() && chars[j] != '`' && chars[j] != '\n' {
            j += 1;
        }
        if j >= chars.len() || chars[j] != '`' {
            i = j;
            continue;
        }
        let tok: String = chars[start..j].iter().collect();
        i = j + 1;
        let after: String = chars[i..].iter().take(12).collect();
        if path_shaped(&tok) && !called_gone(&after) {
            out.insert(tok);
        }
    }
    out
}

/// Whether what follows a path says it is gone: `(now …)`, `(deleted …)`, or an
/// arrow to its new name.
fn called_gone(after: &str) -> bool {
    [" (now ", " (deleted ", " → "]
        .iter()
        .any(|mark| after.starts_with(mark))
}

/// A URL is not a path, a leading `/` is not repo-relative, and a script after
/// `./` is a command run somewhere.
fn path_shaped(tok: &str) -> bool {
    if tok.starts_with('/') || tok.contains("://") || tok.contains(' ') {
        return false;
    }
    let Some((dir, file)) = tok.rsplit_once('/') else {
        return false;
    };
    if dir.is_empty() || dir == "." {
        return false;
    }
    let Some((stem, ext)) = file.rsplit_once('.') else {
        return false;
    };
    !stem.is_empty()
        && !ext.is_empty()
        && ext.len() <= 6
        && ext.chars().all(|c| c.is_ascii_alphanumeric())
        && tok
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '/' | '.' | '_' | '-'))
}

/// Where a session's repository is, or `None`. The FILESYSTEM decides, never
/// `git ls-files`: health gitignores its golden fixtures, and keying on git
/// reported five present files as deleted (memview#1279).
pub fn repo_of(session: &str, code_root: &std::path::Path) -> Option<std::path::PathBuf> {
    [
        code_root.join(session),
        code_root.join("kubes").join(session),
    ]
    .into_iter()
    .find(|candidate| candidate.is_dir())
}

/// A place a cited path may be read from: a directory, and the tracked files
/// under it, which a shortened path is the end of.
pub struct Root {
    pub dir: std::path::PathBuf,
    pub tracked: Vec<String>,
}

impl Root {
    /// The repository at `dir`; one git cannot list has no shortened paths, so
    /// more is reported, never less.
    pub fn read(dir: std::path::PathBuf) -> Self {
        let mut cmd = std::process::Command::new("git");
        cmd.arg("-C").arg(&dir).arg("ls-files");
        // Strip every `GIT_*` variable: a hook's `GIT_DIR` beats `-C`.
        for (key, _) in std::env::vars() {
            if key.starts_with("GIT_") {
                cmd.env_remove(key);
            }
        }
        let tracked = match cmd.output() {
            Ok(out) if out.status.success() => String::from_utf8_lossy(&out.stdout)
                .lines()
                .map(str::to_string)
                .collect(),
            _ => Vec::new(),
        };
        Root { dir, tracked }
    }

    /// A directory read by whole paths only.
    pub fn bare(dir: std::path::PathBuf) -> Self {
        Root {
            dir,
            tracked: Vec::new(),
        }
    }
}

/// Whether a cited path is in any of `roots`: a file there, tracked or not, or
/// the end of a tracked one. Tasks write `routes/api.rs` for
/// `src/routes/api.rs`; read as "gone", that was a sixth of what was reported.
pub fn still_there(path: &str, roots: &[&Root]) -> bool {
    let path = path.strip_prefix("./").unwrap_or(path);
    roots.iter().any(|r| {
        r.dir.join(path).exists()
            || r.tracked.iter().any(|f| {
                f.strip_suffix(path)
                    .is_some_and(|before| before.is_empty() || before.ends_with('/'))
            })
    })
}

/// Which of `names` a text names as a word: a task of one session about a file
/// in another's repository says whose.
pub fn named<'a>(text: &str, names: impl Iterator<Item = &'a str>) -> Vec<&'a str> {
    let words: std::collections::BTreeSet<&str> = text
        .split(|c: char| !(c.is_ascii_alphanumeric() || c == '-' || c == '_'))
        .collect();
    names.filter(|n| words.contains(n)).collect()
}
