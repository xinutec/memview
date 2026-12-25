//! What a `Bash` call printed, command by command.
//!
//! The call and its result are read from the transcript, and [`reader::screen`] tells
//! which command printed which lines. The files that depends on are those of now: one
//! changed since the call was made is not shown to it, and it goes by the kind of
//! line a program prints instead.

use std::path::Path;
use std::time::{Duration, Instant, SystemTime};

use reader::predict::{Sight, acts};
use reader::screen::{Act, split};
use serde::Serialize;
use serde_json::Value;

/// What a call printed.
#[derive(Debug, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
pub struct Printed {
    pub parts: Vec<Part>,
    /// It was left running and still is, so this is what it has printed so far.
    pub running: bool,
}

/// Some commands, one after another, and the lines they printed between them: more
/// than one where nothing tells whose a line is, and none for a call that could not
/// be read as commands.
#[derive(Debug, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
pub struct Part {
    pub by: Vec<Prompt>,
    pub lines: Vec<String>,
    /// How many lines came after those.
    pub more: usize,
    /// Whether these can have printed no other lines. If not, these are likely theirs.
    pub sure: bool,
}

/// One command, as a terminal would show it at its prompt.
#[derive(Debug, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
pub struct Prompt {
    /// As it ran, its variables filled in where they are known.
    pub command: String,
    /// The machine it ran on, when it was not this one.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub host: Option<String>,
    /// It prints nothing, unless something goes wrong.
    pub silent: bool,
}

/// The most lines told of one [`Part`].
const MOST: usize = 400;

/// How long the reader may take over the script.
const PATIENCE: Duration = Duration::from_secs(1);

/// What `call` printed. `None` where the transcript has no such call, or no result of
/// it yet.
pub fn printed(transcript: &Path, call: &str, home: &str) -> Option<Vec<Part>> {
    let made = Made::read(transcript, call)?;
    let lines: Vec<&str> = made.printed.lines().collect();
    let then = Then {
        made: made.at,
        until: Instant::now() + PATIENCE,
    };
    let told = |by, lines: &[&str], sure| Part {
        by,
        lines: lines.iter().take(MOST).map(ToString::to_string).collect(),
        more: lines.len().saturating_sub(MOST),
        sure,
    };
    let script = reader::syntax::parse(&made.command).ok();
    let script = script.filter(|_| made.ran);
    let acts = script.and_then(|script| acts(&script, &made.command, &made.cwd, home, &then));
    let Some(acts) = acts else {
        return Some(vec![told(Vec::new(), &lines, true)]);
    };
    let blocks = split(&acts, &lines, made.ok);
    let told = blocks.into_iter().map(|block| {
        // One to fall back on that printed nothing is not known to have run.
        let ran = |act: &&Act| !(act.fallback && (act.is_silent() || block.lines.is_empty()));
        let by = acts[block.acts].iter().filter(ran).map(|act| Prompt {
            command: act.command.clone(),
            host: act.host.clone(),
            silent: act.is_silent(),
        });
        told(by.collect(), &lines[block.lines.clone()], block.sure)
    });
    let told = told.filter(|part| !part.by.is_empty() || !part.lines.is_empty());
    Some(told.collect())
}

/// This disk, as far as it is what it was when a call was made.
struct Then {
    made: SystemTime,
    until: Instant,
}

impl Sight for Then {
    fn file(&self, path: &str) -> Option<Option<String>> {
        let changed = std::fs::metadata(path).ok()?.modified().ok()?;
        let text = crate::edits::read(Path::new(path)).flatten();
        // One that is not there may have been.
        text.filter(|_| changed < self.made).map(Some)
    }

    fn real_dir(&self, dir: &str) -> Option<String> {
        crate::edits::real_dir(Path::new(dir))
    }

    fn late(&self) -> bool {
        Instant::now() >= self.until
    }
}

/// A call as its transcript has it.
struct Made {
    command: String,
    cwd: String,
    at: SystemTime,
    printed: String,
    /// Whether it ran at all. If not, what was printed says why.
    ran: bool,
    /// How it turned out, where `printed` is all of it.
    ok: Option<bool>,
}

impl Made {
    fn read(transcript: &Path, call: &str) -> Option<Self> {
        // The last row about it is its result, or itself while there is none.
        let (at, result) = row(transcript, u64::MAX, call)?;
        let refused = refused(&result, call);
        let (printed, ok) = output(&result, call)?;
        let (_, made) = row(transcript, at, call)?;
        let asked = asked(&made, call)?;
        let stamp = made.get("timestamp")?.as_str()?;
        let format = &time::format_description::well_known::Rfc3339;
        Some(Self {
            command: asked.get("input")?.get("command")?.as_str()?.to_string(),
            cwd: made.get("cwd")?.as_str()?.to_string(),
            at: time::OffsetDateTime::parse(stamp, format).ok()?.into(),
            printed,
            ran: !refused,
            ok,
        })
    }
}

/// The last row before byte `end` that makes `call` or has its result, and the byte it
/// begins at.
fn row(path: &Path, end: u64, call: &str) -> Option<(u64, Value)> {
    let found = std::cell::Cell::new(None);
    let at = crate::past::last_line(path, end, u64::MAX, |line| {
        if !line.contains(call) {
            return false;
        }
        let row: Option<Value> = serde_json::from_str(line).ok();
        let row = row.filter(|row| asked(row, call).or_else(|| result(row, call)).is_some());
        let is_it = row.is_some();
        found.set(row);
        is_it
    })?;
    Some((at, found.take()?))
}

fn asked<'a>(row: &'a Value, call: &str) -> Option<&'a Value> {
    block(row, "assistant", "id", call)
}

fn result<'a>(row: &'a Value, call: &str) -> Option<&'a Value> {
    block(row, "user", "tool_use_id", call)
}

/// Only in a row of the conversation itself: the CLI writes copies of it too.
fn block<'a>(row: &'a Value, kind: &str, key: &str, call: &str) -> Option<&'a Value> {
    row.get("type").filter(|it| *it == kind)?;
    let mut blocks = row.get("message")?.get("content")?.as_array()?.iter();
    blocks.find(|block| block.get(key).and_then(Value::as_str) == Some(call))
}

/// Whether a result is of a call that was not run: one that failed says how it exited.
fn refused(row: &Value, call: &str) -> bool {
    let error =
        result(row, call).filter(|result| result.get("is_error") == Some(&Value::Bool(true)));
    let told = error.and_then(|error| error.get("content")?.as_str());
    told.is_some_and(|told| !told.starts_with("Exit code "))
}

/// What a result says was printed, without what the tool says around it, and how the
/// call turned out — unknown where that is not all of it.
fn output(row: &Value, call: &str) -> Option<(String, Option<bool>)> {
    let result = result(row, call)?;
    let of = |key: &str| row.get("toolUseResult")?.get(key)?.as_str();
    let told = match result.get("content")? {
        Value::String(text) => text.clone(),
        content => {
            let texts = content.as_array()?.iter();
            let texts = texts.filter_map(|block| block.get("text")?.as_str());
            texts.collect::<Vec<_>>().join("\n")
        }
    };
    let ok = result.get("is_error").and_then(Value::as_bool) != Some(true);
    // One left running writes to a file, and says how it ended there.
    if of("backgroundTaskId").is_some() {
        let (_, file) = told.split_once("Output is being written to: ")?;
        let file = file.split(". You will").next()?;
        let text = trimmed(&crate::edits::read(Path::new(file)).flatten()?);
        let (before, end) = text.rsplit_once('\n').unwrap_or(("", &text));
        return Some(match end {
            "[exited with code 0]" => (trimmed(before), Some(true)),
            end if end == "[killed]" || end.starts_with("[exited with code ") => {
                (trimmed(before), Some(false))
            }
            _ => (text, None),
        });
    }
    let whole = of("persistedOutputPath").map(|file| crate::edits::read(Path::new(file)));
    if let Some(Some(Some(text))) = whole {
        return Some((trimmed(&text), Some(ok)));
    }
    let own = of("stdout").filter(|text| !text.is_empty());
    if whole.is_some() {
        return Some((trimmed(own?), None));
    }
    let text = own.unwrap_or(&told);
    // The tool's own: how a call failed, that it printed nothing, and where the shell
    // went after it.
    let text = match text.strip_prefix("Exit code ") {
        Some(failed) if !ok => failed.split_once('\n').map_or("", |(_, text)| text),
        _ => text,
    };
    let own = |line: &str| {
        line == "(Bash completed with no output)"
            || line.starts_with("Shell cwd was reset to ")
            || line.starts_with("[This command modified ")
    };
    let mut text = trimmed(text);
    while text.lines().last().is_some_and(own) {
        text = trimmed(text.rsplit_once('\n').map_or("", |(text, _)| text));
    }
    Some((text, Some(ok)))
}

/// Without the blank lines at either end, which the tool leaves out of some.
fn trimmed(text: &str) -> String {
    text.trim_matches('\n').to_string()
}
