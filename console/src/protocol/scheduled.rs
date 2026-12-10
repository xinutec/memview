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
    /// `call` was answered: `set` is what its structured answer said, `said`
    /// its words, read only for how long a recurring job lasts.
    pub fn answered(
        &mut self,
        call: &Called,
        ok: bool,
        set: Option<&Setting>,
        said: &str,
        at: i64,
    ) {
        let tool = Setter::named(&call.tool);
        match (tool, set) {
            (
                Setter::CronCreate,
                Some(Setting::Job {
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
            (Setter::CronDelete, Some(Setting::Cancelled { id, ended_loop })) if ok => {
                self.jobs.remove(id);
                if *ended_loop {
                    self.jobs.remove(WAKEUP);
                }
            }
            (Setter::ScheduleWakeup, Some(Setting::Wakeup { at })) if ok => {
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
            (Setter::ScheduleWakeup, _) => {
                self.jobs.remove(WAKEUP);
            }
            // Said and not read: the CLI's shape has moved, and what it set is not
            // shown. Out loud, or the list is quietly short.
            (Setter::CronCreate | Setter::CronDelete, _) if ok => tracing::warn!(
                "{} answered in a shape this does not read; what it set is not shown",
                call.tool
            ),
            (Setter::CronCreate | Setter::CronDelete | Setter::Other, _) => {}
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

const DAY_MS: i64 = 86_400_000;

/// How many days a recurring job lasts, as its answer words it: `… Auto-expires
/// after 7 days.` The one thing the structured answer leaves out; unread, the job
/// is shown until it is cancelled.
fn lasts(said: &str) -> Option<i64> {
    between(said, "Auto-expires after ", " days")?.parse().ok()
}

/// What a scheduling tool's structured answer says, by its shape. The tool it
/// came from is checked where it is used.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Setting {
    /// `CronCreate`'s: the job, and when it next fires where the CLI says.
    Job {
        id: String,
        schedule: String,
        recurring: bool,
        next: Option<i64>,
    },
    /// `ScheduleWakeup`'s: when the loop's next turn comes.
    Wakeup { at: i64 },
    /// `CronDelete`'s: the job taken off, and whether that ended a loop.
    Cancelled { id: String, ended_loop: bool },
}

/// A tool's structured answer as the stream and the transcript carry it, read
/// only as far as the three shapes [`Setting`] has; anything else is passed over.
#[derive(Debug, Deserialize)]
#[serde(untagged)]
pub(super) enum Output {
    #[serde(rename_all = "camelCase")]
    Job {
        id: String,
        human_schedule: String,
        recurring: bool,
        /// Epoch milliseconds, the CLI's offset included; fractional.
        #[serde(default)]
        next_fire_at: Option<f64>,
    },
    #[serde(rename_all = "camelCase")]
    Wakeup {
        scheduled_for: f64,
    },
    Cancelled(Cancelled),
    Other(serde::de::IgnoredAny),
}

/// `CronDelete`'s answer, exactly: any wider shape is some other tool's.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(super) struct Cancelled {
    id: String,
    #[serde(default)]
    ended_loop_wakeup: bool,
}

impl Output {
    pub(super) fn setting(self) -> Option<Setting> {
        // Whole milliseconds: the CLI's are fractional.
        let ms = |at: f64| at.round() as i64;
        match self {
            Output::Job {
                id,
                human_schedule,
                recurring,
                next_fire_at,
            } => Some(Setting::Job {
                id,
                schedule: human_schedule,
                recurring,
                next: next_fire_at.map(ms),
            }),
            Output::Wakeup { scheduled_for } => Some(Setting::Wakeup {
                at: ms(scheduled_for),
            }),
            Output::Cancelled(Cancelled {
                id,
                ended_loop_wakeup,
            }) => Some(Setting::Cancelled {
                id,
                ended_loop: ended_loop_wakeup,
            }),
            Output::Other(_) => None,
        }
    }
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
