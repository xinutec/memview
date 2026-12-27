//! What a step did that no file here shows: to another machine, a phone, a
//! service, a database, or a process that was running.
//!
//! In the words the command is told in everywhere ([`crate::screen`]), said as done, and
//! only for what changes something: `kubectl rollout restart` is here and `kubectl get` is
//! not, whichever machine they ran on. A step this has no words for says nothing.

use crate::screen::{acted, passing, past};
use crate::shell_files::Step;
use crate::shell_ops::{Op, basename, innermost, resolve};

/// One act: `Restarted`, on `health`, on the machine `isis`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Outside {
    pub did: String,
    /// What it was done to, where the command says.
    pub on: Option<String>,
    /// The machine or the phone it was done on, where that is another.
    pub host: Option<String>,
    /// Where it ran, for one that is about the repository there: a push, a script.
    pub dir: Option<String>,
}

/// A commit a step makes on this machine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Commit {
    /// Where, when the text says.
    pub dir: Option<String>,
    /// The first line of its message, when that is in the text.
    pub subject: Option<String>,
}

/// The commit a step makes, if it makes one.
pub fn commit(step: &Step, home: &str) -> Option<Commit> {
    let argv = innermost(&step.argv);
    let mut dir = step.cwd.clone();
    let (mut subject, mut commits) = (None, false);
    let mut words = argv.iter().skip(1).map(String::as_str);
    while let Some(word) = words.next() {
        let message = word.strip_prefix("--message=").or(match word {
            // `-m`, and `m` at the end of other letters: `-qm`.
            "--message" => words.next(),
            _ if commits
                && word.ends_with('m')
                && word.starts_with('-')
                && !word.starts_with("--") =>
            {
                words.next()
            }
            _ => None,
        });
        match word {
            "-C" if !commits => {
                dir = words
                    .next()
                    .and_then(|to| resolve(to, dir.as_deref(), home))
            }
            "-c" if !commits => drop(words.next()),
            "commit" => commits = true,
            _ if !commits && !word.starts_with('-') => return None,
            _ => {}
        }
        // One the shell was to work out is not in the text.
        subject = subject.or(message
            .filter(|message| !message.contains(['$', '`']))
            .and_then(|message| message.lines().next())
            .map(str::to_string));
    }
    let here = step.host.is_none() && basename(argv.first()?) == "git";
    (here && commits).then_some(Commit { dir, subject })
}

/// What a tool other than the shell did outside the files, by its name alone: a
/// connector's tool named for a look did nothing.
pub fn of_tool(name: &str) -> Option<Outside> {
    const LOOKS: &[&str] = &[
        "check", "download", "export", "fetch", "find", "get", "guide", "help", "list", "open",
        "preview", "query", "read", "search", "suggest", "view", "wait",
    ];
    let did = match name {
        "SendMessage" => "Sent a message".to_string(),
        "Agent" | "Task" => "Started an agent".to_string(),
        "Workflow" => "Ran a workflow".to_string(),
        _ => {
            let (server, tool) = name.strip_prefix("mcp__")?.split_once("__")?;
            let words = tool.replace(['_', '-'], " ");
            let (verb, what) = words.split_once(' ').unwrap_or((&words, ""));
            if LOOKS.contains(&verb) {
                return None;
            }
            let server = server.trim_start_matches("claude_ai_").replace('_', " ");
            let verb = past(&capital(verb));
            format!("{} in {server}", format!("{verb} {what}").trim_end())
        }
    };
    Some(Outside {
        did,
        ..Outside::default()
    })
}

fn capital(word: &str) -> String {
    let mut letters = word.chars();
    let first = letters.next().map(|first| first.to_ascii_uppercase());
    first.into_iter().chain(letters).collect()
}

/// What a step did outside the files, in the order the command says it.
pub fn of(step: &Step) -> Vec<Outside> {
    let changed = step.away.iter().filter(|used| used.write);
    let changed: Vec<Outside> = changed
        .filter(|used| !passing(&used.path))
        .map(|used| Outside {
            did: "Changed files".to_string(),
            on: short(&used.path),
            host: Some(used.host.clone()),
            dir: None,
        })
        .collect();
    if !changed.is_empty() {
        return changed;
    }
    let text = match &step.op {
        // What another shell was given has steps of its own.
        Some(Op::Nested { .. } | Op::Remote { .. } | Op::RemoteRun { .. }) => return Vec::new(),
        Some(Op::Sql { source, .. }) => Some(source.as_str()),
        _ => None,
    };
    let act = acted(innermost(&step.argv), text);
    let act = act.map(|act| Outside {
        did: act.did,
        on: act.on.as_deref().and_then(short),
        dir: step.cwd.clone().filter(|_| act.here && step.host.is_none()),
        host: act.host.or_else(|| step.host.clone()),
    });
    act.into_iter().collect()
}

/// What an act was on, no longer than a phone's line or two holds.
fn short(words: &str) -> Option<String> {
    const MOST: usize = 80;
    if words.is_empty() {
        return None;
    }
    Some(match words.char_indices().nth(MOST) {
        Some((at, _)) => format!("{}…", &words[..at]),
        None => words.to_string(),
    })
}
