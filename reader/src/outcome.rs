//! How a call turned out, as its result says: the verdict, the directories the shell
//! refused to enter, and the minute it happened.

use serde::{Deserialize, Serialize};

/// How a piece of work turned out.
///
/// `Rejected` is not a kind of failure — it means the command never ran. Every
/// other state here is about a process that started. A file named by a rejected call
/// was never opened, and recording it invents work out of an intention.
///
/// Reading the output to tell the two apart is the one exception to the rule that
/// this must not interpret what a command printed: the harness writes one fixed
/// sentence at the start of the content, and matching it **anchored there** is
/// reading a structural marker. Anchoring is what makes it safe — sessions that
/// merely *searched* for the phrase wrote it into their own record.
///
/// `Unknown` is a real state, not a synonym for `Ok`: an interruption is a separate
/// message, so the call it stopped never gets an answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Verdict {
    Unknown,
    Ok,
    Failed,
    Rejected,
}

impl Verdict {
    /// Whether a call that does exactly **one** thing did it.
    ///
    /// A tool call is atomic — an `Edit` either replaced the text or changed nothing at
    /// all — so its result settles the matter outright, with none of the reachability
    /// reasoning a shell script needs. Without this, failed `Edit`s and `Write`s count
    /// as changes to files they left exactly as they were.
    ///
    /// `Unknown` counts: silence means the outcome went unrecorded, not that the tool
    /// declined to act.
    pub fn completed(self) -> bool {
        matches!(self, Verdict::Ok | Verdict::Unknown)
    }

    /// Whether a file use in a command reached this way may be attributed.
    ///
    /// The join between what the *text* says had to hold and what the *result* says
    /// happened — neither alone answers it. Deliberately one-sided: `true` means
    /// certain, `false` means "cannot say", never "did not run".
    /// [`crate::shell::Reached::Always`] carries most of the corpus, and it is the case
    /// the exit status cannot spoil: `a; b; c` runs all three whatever any returns.
    ///
    /// `Failed` cannot distinguish "ran and returned non-zero" from "bash refused
    /// the text", and those are opposite facts. A runtime failure attempted its reads;
    /// a *syntax* error started nothing, because bash parses its whole input before
    /// running any of it. That is the shape [`Verdict::Rejected`] is written for, but
    /// `Rejected` means the harness declined, and bash declining arrives here as an
    /// ordinary `Failed`.
    ///
    /// Left alone deliberately: telling them apart needs bash in the mining path, and
    /// gate 2 found the case costs no uses.
    pub fn admits(self, reached: crate::shell::Reached) -> bool {
        use crate::shell::Reached;
        match (self, reached) {
            // Refused before it began: nothing in it ran, whatever it said. The one verdict
            // that is a fact about the *process* rather than how the process went, which is why
            // it alone overrides the text.
            (Verdict::Rejected, _) => false,
            // Everything else started. An unconditional command in a script that started is
            // the one thing no exit status can take away.
            //
            // `Unknown` — no result line at all — is read as "started, outcome unrecorded".
            // A transcript can lack results for reasons that say nothing about the shell: it
            // was interrupted, it is still running, mining caught it mid-turn. Reading silence
            // as refusal would drop every shell file use in such a transcript at once.
            (_, Reached::Always) => true,
            // Exit 0 at the end of an `&&` chain means every link in it
            // succeeded, so every link ran. Only the final segment's chain
            // reaches the reported status — the parser has already demoted the
            // rest, so this needs no further condition.
            (Verdict::Ok, Reached::OnSuccess) => true,
            _ => false,
        }
    }
}

/// The `cd` targets the shell said it could not enter, read off a call's output.
///
/// **Why the text and not the exit code.** `cd nope; cat x` can succeed as a whole,
/// so a verdict cannot say the directory never moved. The shell says it in words,
/// naming the target it refused, and that is the only place it is said. It matters
/// because a `cd` the parser applies and the shell did not leaves every later
/// relative path resolved against a directory the command never entered.
///
/// **Anchored to the whole message, not to `cd: `.** That prefix alone matches prose
/// — the corpus has `cd: harden inspircd …`, a commit subject in a `git log`. What
/// identifies a refusal is the shell's own suffix after the target.
///
/// **Two shells, because the corpus has two.** bash puts the target before the
/// message and zsh puts it after:
///
/// ```text
/// bash: line 1: cd: memcheck: No such file or directory
/// (eval):cd:1: no such file or directory: src
/// ```
///
/// This read bash's form only, on the stated grounds that no measured call used
/// zsh's. That was wrong by a lot: zsh-worded refusals are nearly as common, so a
/// large fraction of the corpus's refusals were invisible. `SHELL` says what the
/// session's own shell is, not what the `nix develop -c`, `nix-shell --run` and
/// `ssh` invocations inside these commands run.
///
/// The zsh grammar is anchored on the message *in position*, so the same prose that
/// `cd: ` alone would match cannot reach it.
pub fn refused_dirs(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut keep = |target: &str| {
        let target = target.trim().trim_end_matches('/');
        if !target.is_empty() && !out.iter().any(|seen| seen == target) {
            out.push(target.to_string());
        }
    };
    for line in text.lines() {
        let line = line.trim_end();
        if let Some(target) = refused_by_bash(line) {
            keep(target);
        } else if let Some(target) = refused_by_zsh(line) {
            keep(target);
        }
    }
    out
}

/// Every wording the two readers below accept, as bytes to scan for.
///
/// A caller that prescans MUST use this, and nothing narrower. `agents::
/// refusals` had its own one-needle gate before parsing a line, and that silently
/// decided what [`refused_dirs`] would ever be asked about: zsh's wording never
/// reached it, and neither did bash's own `Not a directory`. Widening the parser
/// alone changed nothing measurably, because the gate in front of it was the real
/// limit. Two places holding one list is how that happened; this is the list.
pub const REFUSAL_PHRASES: [&str; 4] = [
    "No such file or directory",
    "no such file or directory",
    "Not a directory",
    "not a directory",
];

/// Whether a line could carry a refusal at all — the cheap test worth running
/// before paying to parse one.
///
/// Bytes rather than `str`, because the caller is scanning a transcript line it
/// has not decoded yet, and deciding to decode it is the whole point.
#[must_use]
pub fn may_hold_refusal(line: &[u8]) -> bool {
    REFUSAL_PHRASES
        .iter()
        .any(|phrase| memchr::memmem::find(line, phrase.as_bytes()).is_some())
}

/// bash: the target sits between `cd: ` and the message at the end of the line.
///
/// The LAST `cd: ` on the line: bash prefixes its own name and the line number —
/// `bash: line 1: cd: memcheck: …` — and a path in the target could itself
/// contain the needle.
fn refused_by_bash(line: &str) -> Option<&str> {
    const ENDINGS: [&str; 2] = ["No such file or directory", "Not a directory"];
    let at = line.rfind("cd: ")?;
    let rest = &line[at + "cd: ".len()..];
    ENDINGS.iter().find_map(|ending| {
        rest.strip_suffix(ending)
            .and_then(|head| head.strip_suffix(": "))
    })
}

/// zsh: the message comes first and the target is the rest of the line.
///
/// `cd:1: no such file or directory: src`, and `(eval):cd:1: …` when the command
/// reached the shell through `eval` — which is how a `nix develop -c` or an
/// `ssh` one-liner usually arrives. The line number is optional.
fn refused_by_zsh(line: &str) -> Option<&str> {
    const ENDINGS: [&str; 2] = ["no such file or directory: ", "not a directory: "];
    let at = line.rfind("cd:")?;
    let rest = line[at + "cd:".len()..].trim_start_matches(|c: char| c.is_ascii_digit());
    let rest = rest.strip_prefix(':').unwrap_or(rest).strip_prefix(' ')?;
    ENDINGS
        .iter()
        .find_map(|ending| rest.strip_prefix(ending))
        .filter(|target| !target.is_empty())
}

/// Minutes since the epoch, from an ISO-8601 stamp.
///
/// Parsed by hand rather than through chrono: the stamps are all
/// `YYYY-MM-DDTHH:MM:SS…Z` from one producer, and the miner reads millions of
/// them.
pub fn minute(stamp: &str) -> Option<i64> {
    let bytes = stamp.as_bytes();
    if bytes.len() < 16 {
        return None;
    }
    let num = |from: usize, to: usize| stamp.get(from..to)?.parse::<i64>().ok();
    let (year, month, day) = (num(0, 4)?, num(5, 7)?, num(8, 10)?);
    let (hour, min) = (num(11, 13)?, num(14, 16)?);
    Some((days_from_civil(year, month, day) * 24 + hour) * 60 + min)
}

/// Howard Hinnant's civil-days algorithm, as the viewer's roster uses it — the
/// whole need is a day number, and a date crate would be a dependency for it.
/// Twice over now that this is a leaf: see `Cargo.toml` for why the list there
/// is the boundary rather than a convenience.
fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let year = year - i64::from(month <= 2);
    let era = if year >= 0 { year } else { year - 399 } / 400;
    let yoe = year - era * 400;
    let doy = (153 * (month + if month > 2 { -3 } else { 9 }) + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}
