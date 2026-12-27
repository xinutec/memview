//! What a `Bash` call printed, command by command.
//!
//! The call and its result are read from the transcript, and [`reader::screen`] tells
//! which command printed which lines. The files that depends on are those of now: one
//! changed since the call was made is not shown to it, and it goes by the kind of
//! line a program prints instead.

use std::path::Path;
use std::time::{Duration, Instant, SystemTime};

use reader::predict::{Sight, acts, predict};
use reader::screen::{Act, Block, Phrase, split};
use serde::Serialize;
use serde_json::Value;

use crate::edits::{Hunk, throwaway};

/// What a call printed.
#[derive(Debug, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
pub struct Printed {
    pub parts: Vec<Part>,
    /// It has not ended, so this is what it has printed so far.
    pub running: bool,
    /// What it printed is not there to read any more.
    pub gone: bool,
    /// The passages the command puts in place of others, as it says so itself: for a call
    /// whose files nobody saw change.
    pub edits: Vec<Hunk>,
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
    /// The text in the script that it was given: a program, or what goes into a file.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub given: Option<String>,
    /// What it did, in words.
    pub phrase: Phrase,
}

/// The most lines told of one [`Part`].
const MOST: usize = 400;

/// How long the reader may take over the script.
const PATIENCE: Duration = Duration::from_secs(1);

/// What `call` did and printed. `None` where the transcript has no such call.
pub fn printed(transcript: &Path, call: &str, home: &str) -> Option<Printed> {
    let made = Made::read(transcript, call)?;
    let lines: Vec<&str> = made.printed.iter().flat_map(|text| text.lines()).collect();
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
    let of = |parts, edits| Printed {
        parts,
        running: made.running,
        gone: !made.running && made.printed.is_none(),
        edits,
    };
    let script = reader::syntax::parse(&made.command).ok();
    let script = script.filter(|_| made.ran);
    let Some(script) = script else {
        return Some(of(vec![told(Vec::new(), &lines, true)], Vec::new()));
    };
    let edits = match made.ok {
        Some(true) => said(&predict(&script, &made.cwd, home, &then)),
        _ => Vec::new(),
    };
    let acts = acts(&script, &made.command, &made.cwd, home, &then);
    let blocks = match &made.printed {
        Some(_) => split(&acts, &lines, made.ok),
        None => (0..acts.len()).map(Block::silent).collect(),
    };
    let parts = blocks.into_iter().map(|block| {
        // One to fall back on that printed nothing is not known to have run.
        let ran = |act: &&Act| !(act.fallback && (act.is_silent() || block.lines.is_empty()));
        let by = acts[block.acts].iter().filter(ran).map(|act| Prompt {
            command: act.command.clone(),
            host: act.host.clone(),
            silent: act.is_silent(),
            given: act.given.clone(),
            phrase: titled(transcript, act.phrase.clone()),
        });
        told(by.collect(), &lines[block.lines.clone()], block.sure)
    });
    let parts = parts.filter(|part| !part.by.is_empty() || !part.lines.is_empty());
    Some(of(parts.collect(), edits))
}

/// What a command says it does to the files nobody has shown.
fn said(predicted: &reader::predict::Prediction) -> Vec<Hunk> {
    let shown = predicted.described.iter().filter(|it| !throwaway(&it.path));
    let hunks = shown.flat_map(|it| {
        let passages = it.passages().unwrap_or_default().into_iter();
        let unsure = !it.assumed.before.is_empty() || !it.assumed.after.is_empty();
        passages.map(move |(before, after)| Hunk {
            path: it.path.clone(),
            before,
            after,
            assumed: unsure.then(|| (&it.assumed).into()),
            alternative: None,
        })
    });
    hunks.collect()
}

/// The words with the file of a call left running, `b1a2c3d4e.output`, by what that call
/// was for.
fn titled(transcript: &Path, mut told: Phrase) -> Phrase {
    for piece in told.words.iter_mut().filter(|piece| piece.code) {
        let title = piece.text.strip_suffix(".output");
        if let Some(title) = title.and_then(|task| title_of(transcript, task)) {
            piece.text = format!("the output of “{title}”");
            piece.code = false;
        }
    }
    told
}

fn title_of(transcript: &Path, task: &str) -> Option<String> {
    /// How far back to look for its start.
    const FAR: u64 = 128 * 1024 * 1024;
    let named = format!(r#""backgroundTaskId":"{task}""#);
    let call = std::cell::Cell::new(None);
    let at = crate::past::last_line(transcript, u64::MAX, FAR, |line| {
        let row: Option<Value> = line
            .contains(&named)
            .then(|| serde_json::from_str(line).ok())
            .flatten();
        let id = row.and_then(|row| {
            let blocks = row.get("message")?.get("content")?.as_array()?;
            Some(blocks.first()?.get("tool_use_id")?.as_str()?.to_string())
        });
        let found = id.is_some();
        call.set(id);
        found
    })?;
    let call = call.take()?;
    let (_, made) = row(transcript, at, &call)?;
    let title = asked(&made, &call)?.get("input")?.get("description")?;
    title.as_str().map(str::to_string)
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
    /// `None` where there is no result, or its file is gone.
    printed: Option<String>,
    running: bool,
    /// Whether it ran at all. If not, what was printed says why.
    ran: bool,
    /// How it turned out, where `printed` is all of it.
    ok: Option<bool>,
}

impl Made {
    fn read(transcript: &Path, call: &str) -> Option<Self> {
        // The last row about it is its result, or itself while there is none.
        let (at, last) = row(transcript, u64::MAX, call)?;
        let running = asked(&last, call).is_some();
        let (made, result) = match running {
            true => (last, None),
            false => (row(transcript, at, call)?.1, Some(last)),
        };
        let asked = asked(&made, call)?;
        let stamp = made.get("timestamp")?.as_str()?;
        let format = &time::format_description::well_known::Rfc3339;
        let out = result.as_ref().and_then(|result| output(result, call));
        let (printed, ok) = out.map_or((None, None), |(text, ok)| (Some(text), ok));
        Some(Self {
            command: asked.get("input")?.get("command")?.as_str()?.to_string(),
            cwd: made.get("cwd")?.as_str()?.to_string(),
            at: time::OffsetDateTime::parse(stamp, format).ok()?.into(),
            printed,
            running,
            ran: !result.is_some_and(|result| refused(&result, call)),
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
