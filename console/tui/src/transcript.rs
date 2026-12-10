//! The conversation as drawn: what the events fold into.
//!
//! The same fold as the phone's (`console-web/src/app/transcript.ts`), written
//! again: text deltas run together, a result finds its call, an ask finds the
//! call it is about, and a new day gets a divider.

use chrono::{DateTime, Datelike, FixedOffset, Local, NaiveDateTime, Timelike};
use console::call::{Call, Question};
use console::protocol::{Event, Reply, Timed};

/// Where the wall clock is read: the terminal's own zone, or a fixed one so a
/// test does not inherit the machine's.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Zone {
    System,
    Fixed(FixedOffset),
}

impl Zone {
    pub fn local(self, ms: i64) -> Option<NaiveDateTime> {
        let utc = DateTime::from_timestamp_millis(ms)?;
        Some(match self {
            Self::System => utc.with_timezone(&Local).naive_local(),
            Self::Fixed(offset) => utc.with_timezone(&offset).naive_local(),
        })
    }

    /// The moment a local day's `hour` o'clock is, in epoch milliseconds.
    pub fn moment(self, day: chrono::NaiveDate, hour: u32) -> Option<i64> {
        use chrono::TimeZone;
        let at = day.and_hms_opt(hour, 0, 0)?;
        let found = match self {
            Self::System => Local
                .from_local_datetime(&at)
                .earliest()?
                .timestamp_millis(),
            Self::Fixed(offset) => offset
                .from_local_datetime(&at)
                .earliest()?
                .timestamp_millis(),
        };
        Some(found)
    }

    /// `14:05`.
    pub fn clock(self, ms: i64) -> String {
        self.local(ms).map_or_else(String::new, |at| {
            format!("{:02}:{:02}", at.hour(), at.minute())
        })
    }

    /// `Fri 4 Dec`.
    fn date(self, ms: i64) -> String {
        self.local(ms)
            .map_or_else(String::new, |at| at.format("%a %-d %b").to_string())
    }

    fn day(self, ms: Option<i64>) -> Option<(i32, u32)> {
        let at = self.local(ms?)?;
        Some((at.year(), at.ordinal()))
    }
}

/// A question put to the person about a call: a permission, or a set of
/// choices.
#[derive(Debug, Clone, PartialEq)]
pub struct Ask {
    /// The request's id, which the answer carries back.
    pub id: String,
    /// `None` until decided.
    pub allowed: Option<bool>,
    /// The choices, when the tool asks the person to pick.
    pub questions: Vec<Question>,
    pub reply: Option<Reply>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Tool {
    /// The call's id, which its result and its ask both name. `None` for an ask
    /// that found no call.
    pub call: Option<String>,
    pub tool: String,
    /// The one thing worth showing of it.
    pub text: String,
    pub does: Call,
    pub at: Option<i64>,
    /// `None` while running.
    pub ok: Option<bool>,
    pub detail: String,
    /// The full length, when `detail` was cut.
    pub cut: Option<usize>,
    /// Was running when the runner restarted, so no result will come.
    pub unrecorded: bool,
    pub ask: Option<Ask>,
    /// How many places the runner predicts it changes.
    pub hunks: usize,
    /// Its files did not end up as predicted.
    pub diverged: bool,
}

impl Tool {
    /// Whether it waits for the person.
    pub fn pending(&self) -> bool {
        self.ask.as_ref().is_some_and(|ask| ask.allowed.is_none())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Noted {
    /// A turn's end, with what it took.
    Turn,
    Note,
    Day,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Entry {
    /// The model speaking; consecutive deltas are one entry.
    Said {
        text: String,
        at: Option<i64>,
    },
    /// Something the person said or ran.
    Asked {
        text: String,
        at: Option<i64>,
        id: Option<String>,
    },
    /// One message with pictures.
    Shown {
        pictures: Vec<String>,
        text: String,
        at: Option<i64>,
    },
    Tool(Box<Tool>),
    Note {
        kind: Noted,
        text: String,
        at: Option<i64>,
    },
}

impl Entry {
    fn at(&self) -> Option<i64> {
        match self {
            Self::Said { at, .. }
            | Self::Asked { at, .. }
            | Self::Shown { at, .. }
            | Self::Note { at, .. } => *at,
            Self::Tool(tool) => tool.at,
        }
    }
}

/// Fold one event into the transcript so far.
pub fn fold(entries: &mut Vec<Entry>, timed: Timed, zone: Zone) {
    let at = timed.at;
    let add = |entries: &mut Vec<Entry>, entry: Entry| {
        let day = zone.day(entry.at());
        if day.is_some() && day != zone.day(entries.last().and_then(Entry::at)) {
            entries.push(Entry::Note {
                kind: Noted::Day,
                text: zone.date(entry.at().unwrap_or(0)),
                at: entry.at(),
            });
        }
        entries.push(entry);
    };
    let note = |text: String| Entry::Note {
        kind: Noted::Note,
        text,
        at,
    };
    match timed.event {
        Event::Text { text } => match entries.last_mut() {
            // A tool call interrupts, and starts a new block.
            Some(Entry::Said { text: said, .. }) => said.push_str(&text),
            _ => add(entries, Entry::Said { text, at }),
        },
        Event::Command { text } => add(entries, Entry::Asked { text, at, id: None }),
        Event::Prompt { text, id } => add(entries, Entry::Asked { text, at, id }),
        Event::Shown { names, text, .. } => add(
            entries,
            Entry::Shown {
                pictures: names,
                text,
                at,
            },
        ),
        Event::Tool { id, name, does, .. } => {
            if call_in(entries, &id).is_none() {
                let text = describe(&name, &does);
                add(
                    entries,
                    Entry::Tool(Box::new(tool(Some(id), name, text, does, at))),
                );
            }
        }
        Event::ToolResult {
            id,
            ok,
            detail,
            cut,
            ..
        } => {
            let found = call_in(entries, &id).or_else(|| running(entries));
            if let Some(Entry::Tool(call)) = found.and_then(|at| entries.get_mut(at)) {
                call.ok = Some(ok);
                call.unrecorded = false;
                call.detail = detail;
                call.cut = cut;
            }
        }
        Event::Ask {
            id,
            call,
            tool: name,
            title,
            does,
            ..
        } => {
            let questions = match &does {
                Call::Question { questions } => questions.clone(),
                _ => Vec::new(),
            };
            let ask = Ask {
                id,
                allowed: None,
                questions,
                reply: None,
            };
            let called = call.as_deref().and_then(|call| call_in(entries, call));
            if let Some(Entry::Tool(called)) = called.and_then(|at| entries.get_mut(at)) {
                called.ask = Some(ask);
                if let Some(title) = title {
                    called.text = title;
                }
            } else {
                let text = title.unwrap_or_else(|| describe(&name, &does));
                let mut asked = tool(None, name, text, does, at);
                asked.ask = Some(ask);
                add(entries, Entry::Tool(Box::new(asked)));
            }
        }
        Event::Answered { id, allowed, reply } => {
            for entry in entries.iter_mut() {
                if let Entry::Tool(tool) = entry
                    && let Some(ask) = tool.ask.as_mut()
                    && ask.id == id
                {
                    ask.allowed = Some(allowed);
                    ask.reply = reply;
                    break;
                }
            }
        }
        Event::Edited { call, hunks } => {
            if let Some(Entry::Tool(tool)) =
                call_in(entries, &call).and_then(|at| entries.get_mut(at))
            {
                tool.hunks = hunks.len();
            }
        }
        Event::Diverged { call, .. } => {
            if let Some(Entry::Tool(tool)) =
                call_in(entries, &call).and_then(|at| entries.get_mut(at))
            {
                tool.diverged = true;
            }
        }
        Event::Turn {
            turns, duration_ms, ..
        } => add(
            entries,
            Entry::Note {
                kind: Noted::Turn,
                text: format!("{turns} requests · {}", elapsed(duration_ms)),
                at,
            },
        ),
        Event::Exited { code } => add(
            entries,
            note(match code {
                Some(0) => "session ended".to_string(),
                Some(code) => format!("session ended ({code})"),
                None => "session ended (killed)".to_string(),
            }),
        ),
        Event::Trouble { detail } => add(entries, note(detail)),
        Event::Joined {
            earlier, restarted, ..
        } => {
            if restarted {
                for entry in entries.iter_mut() {
                    if let Entry::Tool(tool) = entry
                        && tool.ok.is_none()
                    {
                        tool.unrecorded = true;
                    }
                }
            }
            // What was read from the transcript is above, and the pane says
            // when there is more before it; only its absence is worth a line.
            if earlier == 0 {
                add(
                    entries,
                    note("nothing earlier could be read from the transcript".to_string()),
                );
            }
        }
        Event::Compacted => add(
            entries,
            note("conversation compacted — everything above was summarised".to_string()),
        ),
        Event::Deaf { unread, seconds } => add(
            entries,
            note(format!(
                "not reading — {} written and untouched for {}",
                count(unread, "message"),
                elapsed(seconds * 1000)
            )),
        ),
        // Carried in the session's own state, not on the transcript.
        Event::SignedOut
        | Event::Started { .. }
        | Event::Context { .. }
        | Event::Background { .. }
        | Event::Limit { .. }
        | Event::Busy { .. }
        | Event::Messages { .. } => {}
    }
}

fn tool(call: Option<String>, name: String, text: String, does: Call, at: Option<i64>) -> Tool {
    Tool {
        call,
        tool: name,
        text,
        does,
        at,
        ok: None,
        detail: String::new(),
        cut: None,
        unrecorded: false,
        ask: None,
        hunks: 0,
        diverged: false,
    }
}

/// Where the tool call with this id is, if it is on the transcript.
fn call_in(entries: &[Entry], call: &str) -> Option<usize> {
    entries
        .iter()
        .position(|entry| matches!(entry, Entry::Tool(tool) if tool.call.as_deref() == Some(call)))
}

/// The newest call still without a result, for a result that names no call.
fn running(entries: &[Entry]) -> Option<usize> {
    entries
        .iter()
        .rposition(|entry| matches!(entry, Entry::Tool(tool) if tool.ok.is_none()))
}

/// The one thing worth showing for a call.
fn describe(tool: &str, does: &Call) -> String {
    match does {
        // What it is for, where the session said; else the command.
        Call::Bash {
            description: Some(description),
            ..
        } => description.clone(),
        Call::Bash { command, .. } => command.clone(),
        Call::Edit { path, .. } => path.clone(),
        Call::Question { questions } => questions
            .first()
            .map_or_else(|| tool.to_string(), |first| first.question.clone()),
        Call::Workflow { name } => name.clone().unwrap_or_else(|| tool.to_string()),
        Call::Other { shown, .. } => shown.clone(),
    }
}

fn count(n: usize, thing: &str) -> String {
    format!("{n} {thing}{}", if n == 1 { "" } else { "s" })
}

/// How long something took, as the phone says it.
pub fn elapsed(ms: u64) -> String {
    match ms {
        0 => "0s".to_string(),
        1..1000 => format!("{ms}ms"),
        1000..60_000 => format!("{:.1}s", ms as f64 / 1000.0),
        _ => {
            let total = (ms + 500) / 1000;
            let (minutes, seconds) = (total / 60, total % 60);
            if minutes < 60 {
                format!("{minutes}m {seconds}s")
            } else {
                format!("{}h {}m", minutes / 60, minutes % 60)
            }
        }
    }
}

/// The open question the person is to answer next: the oldest.
pub fn pending(entries: &[Entry]) -> Option<&Tool> {
    entries.iter().find_map(|entry| match entry {
        Entry::Tool(tool) if tool.pending() => Some(tool.as_ref()),
        _ => None,
    })
}
