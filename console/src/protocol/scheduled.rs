//! Prompts a session has set to reach it later — `CronCreate`, and a `/loop`'s
//! next turn by `ScheduleWakeup` — read off what those tools answer. They live
//! in the CLI's memory alone: the answers are the only place a host sees them,
//! and the CLI itself rebuilds them from the same answers when it resumes.
//!
//! A firing is not on the stream: the CLI starts a turn and writes the prompt
//! to the transcript only. So a prompt that fires once is taken as gone once
//! its time is past, which for a job is read off its cron line.

use serde::{Deserialize, Serialize};

use super::between;

/// The key a `/loop`'s wakeup is held under: there is one at a time, and it
/// has no id of its own.
pub const WAKEUP: &str = "wakeup";

/// How long after its time a prompt that fires once is still taken to be
/// coming: the CLI fires early or late, and only while the session is idle.
pub const GRACE_MS: i64 = 120_000;

/// A prompt set to reach the session later.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
pub struct Scheduled {
    /// What `CronDelete` names it by; [`WAKEUP`] for a `/loop`'s next turn.
    pub id: String,
    /// What the session will be told, cut like a running call's label.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub label: Option<String>,
    /// The schedule as the CLI words it. None for a wakeup, which has a time.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub schedule: Option<String>,
    /// Whether it fires again after firing.
    pub recurring: bool,
    /// When it fires, in epoch milliseconds: a wakeup's, and a one-shot job's
    /// where its cron line could be read.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(type = "number", optional))]
    pub at: Option<i64>,
    /// When the CLI drops it unasked, in epoch milliseconds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(type = "number", optional))]
    pub expires: Option<i64>,
}

impl Scheduled {
    /// Whether it is still to come at `now`.
    pub fn pending(&self, now: i64) -> bool {
        let fired = !self.recurring && self.at.is_some_and(|at| at + GRACE_MS <= now);
        let expired = self.expires.is_some_and(|expires| expires <= now);
        !fired && !expired
    }
}

/// A session's prompts set for later, kept as its tools answer.
#[derive(Clone, Debug, Default)]
pub struct Schedule {
    jobs: std::collections::BTreeMap<String, Scheduled>,
}

impl Schedule {
    /// A tool answered: `label` is what its call was to tell the session.
    pub fn answered(&mut self, tool: &str, label: Option<&str>, ok: bool, said: &str, at: i64) {
        match scheduling(Setter::named(tool), ok, said, at) {
            Scheduling::Set(mut job) => {
                job.label = label.map(str::to_owned);
                self.jobs.insert(job.id.clone(), job);
            }
            Scheduling::Dropped(id) => {
                self.jobs.remove(&id);
            }
            Scheduling::Quiet => {}
        }
    }

    /// Those still to come at `now`.
    pub fn pending(&self, now: i64) -> Vec<Scheduled> {
        self.jobs
            .values()
            .filter(|job| job.pending(now))
            .cloned()
            .collect()
    }
}

/// The tools whose answers set and drop prompts for later.
#[derive(Clone, Copy, Deserialize)]
enum Setter {
    CronCreate,
    CronDelete,
    ScheduleWakeup,
    #[serde(other)]
    Other,
}

impl Setter {
    /// The tool a CLI name stands for, by serde's own reading of the name.
    fn named(name: &str) -> Setter {
        Setter::deserialize(serde::de::value::StrDeserializer::<serde::de::value::Error>::new(name))
            .unwrap_or(Setter::Other)
    }
}

/// What one tool's answer says about prompts set for later.
enum Scheduling {
    /// A job was set. Its label is the call's, which the answer does not repeat.
    Set(Scheduled),
    /// The job of this id was taken off.
    Dropped(String),
    /// This answer sets or drops nothing.
    Quiet,
}

/// Read the answer `said` by `tool` at `at` (epoch milliseconds).
fn scheduling(tool: Setter, ok: bool, said: &str, at: i64) -> Scheduling {
    match tool {
        Setter::CronCreate if ok => created(said, at).map_or(Scheduling::Quiet, Scheduling::Set),
        Setter::CronDelete if ok => between(said, "Cancelled job ", ".")
            .map_or(Scheduling::Quiet, |id| Scheduling::Dropped(id.to_string())),
        // Asked to stop, or refused: either way no wakeup is coming.
        Setter::ScheduleWakeup => {
            woken(said, at).map_or_else(|| Scheduling::Dropped(WAKEUP.to_string()), Scheduling::Set)
        }
        Setter::CronCreate | Setter::CronDelete | Setter::Other => Scheduling::Quiet,
    }
}

/// `Scheduled recurring job 1a2b3c4d (every 5 minutes). … Auto-expires after 7 days.`
/// or `Scheduled one-shot task 1a2b3c4d (16 14 2 9 *). …`.
fn created(said: &str, at: i64) -> Option<Scheduled> {
    const DAY_MS: i64 = 86_400_000;
    let (recurring, rest) = match said.strip_prefix("Scheduled recurring job ") {
        Some(rest) => (true, rest),
        None => (false, said.strip_prefix("Scheduled one-shot task ")?),
    };
    let (id, rest) = rest.split_once(" (")?;
    let (schedule, rest) = rest.split_once(").")?;
    let expires = between(rest, "Auto-expires after ", " days")
        .and_then(|days| days.parse::<i64>().ok())
        .map(|days| at + days * DAY_MS);
    Some(Scheduled {
        id: id.to_string(),
        label: None,
        schedule: Some(schedule.to_string()),
        recurring,
        // A recurring job's next time moves on with each firing; a one-shot's is
        // the first match after it was set.
        at: if recurring {
            None
        } else {
            next_match(schedule, at)
        },
        expires,
    })
}

/// `Next wakeup scheduled for 14:16:05 (in 270s). …`: the seconds, being the
/// part that needs no clock of this machine's to read.
fn woken(said: &str, at: i64) -> Option<Scheduled> {
    let seconds: i64 = between(
        said.strip_prefix("Next wakeup scheduled for ")?,
        "(in ",
        "s)",
    )?
    .parse()
    .ok()?;
    Some(Scheduled {
        id: WAKEUP.to_string(),
        label: None,
        schedule: None,
        recurring: false,
        at: Some(at + seconds * 1000),
        expires: None,
    })
}

/// The first minute after `after` (epoch milliseconds) that a five-field cron
/// line matches, in this machine's local time, as epoch milliseconds. Numbers,
/// `*`, ranges, steps and lists; day of month and day of week either matching
/// when both are given, as cron has it. None for a line this does not read, or
/// one that matches nothing within a year.
pub fn next_match(line: &str, after: i64) -> Option<i64> {
    use chrono::{Datelike, Duration, Local, NaiveTime, TimeZone, Timelike};
    let fields: Vec<&str> = line.split_whitespace().collect();
    let [minute, hour, day, month, weekday] = fields.as_slice() else {
        return None;
    };
    let minutes = field(minute, 0, 59)?;
    let hours = field(hour, 0, 23)?;
    let days = field(day, 1, 31)?;
    let months = field(month, 1, 12)?;
    // 7 is Sunday too.
    let mut weekdays = field(weekday, 0, 7)?;
    weekdays[0] |= weekdays[7];
    let either = *day != "*" && *weekday != "*";
    let from = Local
        .timestamp_millis_opt(after)
        .single()?
        .with_second(0)?
        .with_nanosecond(0)?
        + Duration::minutes(1);
    let first = from.date_naive();
    for ahead in 0..=366 {
        let date = first + Duration::days(ahead);
        let on_day = days[date.day() as usize];
        let on_weekday = weekdays[date.weekday().num_days_from_sunday() as usize];
        let today = if either {
            on_day || on_weekday
        } else {
            on_day && on_weekday
        };
        if !months[date.month() as usize] || !today {
            continue;
        }
        for h in (0..24).filter(|h| hours[*h]) {
            for m in (0..60).filter(|m| minutes[*m]) {
                let time = NaiveTime::from_hms_opt(h as u32, m as u32, 0)?;
                // A minute a clock change skips is not a minute anything fires in.
                let Some(when) = Local.from_local_datetime(&date.and_time(time)).earliest() else {
                    continue;
                };
                if when >= from {
                    return Some(when.timestamp_millis());
                }
            }
        }
    }
    None
}

/// Which values of `low..=high` one cron field takes, indexed by value.
fn field(text: &str, low: usize, high: usize) -> Option<Vec<bool>> {
    let mut takes = vec![false; high + 1];
    for part in text.split(',') {
        let (range, step) = match part.split_once('/') {
            Some((range, step)) => (range, step.parse::<usize>().ok().filter(|s| *s > 0)?),
            None => (part, 1),
        };
        let (from, to) = match range {
            "*" => (low, high),
            _ => match range.split_once('-') {
                Some((from, to)) => (from.parse().ok()?, to.parse().ok()?),
                // `5/15` runs from 5 to the end, as `5-59/15`.
                None if step > 1 => (range.parse().ok()?, high),
                None => {
                    let only = range.parse().ok()?;
                    (only, only)
                }
            },
        };
        if from < low || to > high || from > to {
            return None;
        }
        for value in (from..=to).step_by(step) {
            takes[value] = true;
        }
    }
    Some(takes)
}
