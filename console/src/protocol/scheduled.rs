//! Prompts a session has set to reach it later — `CronCreate`, and a `/loop`'s
//! next turn by `ScheduleWakeup` — read off those tools' structured answers.
//! They live in the CLI's memory alone: the answers are the only place a host
//! sees them, and the CLI itself rebuilds them from the same answers when it
//! resumes.
//!
//! A firing is not on the stream: the CLI starts a turn and writes the prompt
//! to the transcript only. So a prompt that fires once is taken as gone once
//! its time is past.

use serde::{Deserialize, Serialize};

use super::effect::{Acting, Effect};
use super::{Called, between};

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
    /// `call` was answered: `effect` is what its structured answer said it did, `said`
    /// its words, read only for how long a recurring job lasts.
    pub fn answered(
        &mut self,
        call: &Called,
        ok: bool,
        effect: Option<&Effect>,
        said: &str,
        at: i64,
    ) {
        let tool = Acting::named(&call.tool);
        match (tool, effect) {
            (
                Acting::CronCreate,
                Some(Effect::Job {
                    id,
                    schedule,
                    recurring,
                    next,
                }),
            ) if ok => {
                let job = Scheduled {
                    id: id.clone(),
                    label: call.label.clone(),
                    schedule: Some(schedule.clone()),
                    recurring: *recurring,
                    // Where the CLI does not say (2.1.289), a one-shot's is its line's
                    // next match; a recurring job's moves on with each firing.
                    at: next.or_else(|| (!recurring).then(|| next_match(schedule, at)).flatten()),
                    expires: lasts(said).map(|days| at + days * DAY_MS),
                };
                self.jobs.insert(job.id.clone(), job);
            }
            (Acting::CronDelete, Some(Effect::Cancelled { id, ended_loop })) if ok => {
                self.jobs.remove(id);
                if *ended_loop {
                    self.jobs.remove(WAKEUP);
                }
            }
            (Acting::ScheduleWakeup, Some(Effect::Wakeup { at })) if ok => {
                let wakeup = Scheduled {
                    id: WAKEUP.to_string(),
                    label: call.label.clone(),
                    schedule: None,
                    recurring: false,
                    at: Some(*at),
                    expires: None,
                };
                self.jobs.insert(WAKEUP.to_string(), wakeup);
            }
            // Asked to stop, or refused: either way no wakeup is coming.
            (Acting::ScheduleWakeup, _) => {
                self.jobs.remove(WAKEUP);
            }
            // Said and not read: the CLI's shape has moved, and what it set is not
            // shown. Out loud, or the list is quietly short.
            (Acting::CronCreate | Acting::CronDelete, _) if ok => tracing::warn!(
                "{} answered in a shape this does not read; what it set is not shown",
                call.tool
            ),
            _ => {}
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

const DAY_MS: i64 = 86_400_000;

/// How many days a recurring job lasts, as its answer words it: `… Auto-expires
/// after 7 days.` The one thing the structured answer leaves out; unread, the job
/// is shown until it is cancelled.
fn lasts(said: &str) -> Option<i64> {
    between(said, "Auto-expires after ", " days")?.parse().ok()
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
