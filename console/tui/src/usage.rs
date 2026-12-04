//! How much of the subscription is spent, as the bars over the list: the
//! phone's strip (`console-web/src/app/usage-strip.ts` and `pace.ts`), written
//! again. A bar is the share spent; the mark on it is where the clock is in
//! the window, so fill behind the mark is room to spare.

use crate::transcript::Zone;
use console::usage::{Reading, Window};

const HOUR: i64 = 3_600_000;
const DAY: i64 = 24 * HOUR;

/// The hours of a day a week's allowance is spent in.
const WAKE: u32 = 8;
const SLEEP: u32 = 22;

/// How the spending stands against the clock.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pace {
    Even,
    /// Room to spare at this rate.
    Spare,
    /// Runs out before the window does.
    Over,
    /// Runs out well before, with long to wait.
    Short,
}

/// One window's bar.
#[derive(Debug, Clone, PartialEq)]
pub struct Bar {
    pub label: String,
    /// Percent spent.
    pub pct: u32,
    /// How long until the window turns over; `None` when it has since.
    pub left: Option<String>,
    pub pace: Pace,
    /// How much of the window has passed, 0 to 1.
    pub elapsed: Option<f64>,
}

/// The waking time between two moments, in milliseconds: a week's allowance
/// is spent between eight and ten at night, so that is what a week is made of.
fn awake(zone: Zone, from: i64, to: i64) -> i64 {
    let Some(first) = zone.local(from).map(|at| at.date()) else {
        return 0;
    };
    let mut total = 0;
    let mut day = first;
    // A window is a week at most; the bound stops a clock gone wrong.
    for _ in 0..16 {
        let (Some(up), Some(down)) = (zone.moment(day, WAKE), zone.moment(day, SLEEP)) else {
            break;
        };
        if up >= to {
            break;
        }
        total += (down.min(to) - up.max(from)).max(0);
        let Some(next) = day.succ_opt() else {
            break;
        };
        day = next;
    }
    total
}

/// The phone's judgement: `pct` spent with `through` of the window gone and
/// `ahead` milliseconds of it left.
fn pace(pct: f64, through: f64, ahead: i64, weekly: bool) -> Pace {
    // Too early to say, over, or nothing spent.
    if !(1.0 / 7.0..1.0).contains(&through) || pct <= 0.0 {
        return Pace::Even;
    }
    let rest = pct * (1.0 - through) / through;
    let room = 100.0 - pct;
    if rest > room {
        let lost = 1.0 - room / rest;
        let dry = lost * ahead as f64;
        let (over, short) = if weekly {
            (2 * HOUR, i64::from(SLEEP - WAKE) * HOUR)
        } else {
            (HOUR / 2, HOUR / 2)
        };
        if lost >= 0.5 && dry >= short as f64 {
            return Pace::Short;
        }
        return if lost >= 0.15 && dry >= over as f64 {
            Pace::Over
        } else {
            Pace::Even
        };
    }
    if room - rest >= 15.0 {
        Pace::Spare
    } else {
        Pace::Even
    }
}

/// A span of time in its largest whole unit.
fn span(ms: i64) -> String {
    let minutes = ((ms + 30_000) / 60_000).max(1);
    if minutes < 60 {
        return format!("{minutes}m");
    }
    let hours = (minutes + 30) / 60;
    if hours < 24 {
        return format!("{hours}h");
    }
    format!("{}d", (hours + 12) / 24)
}

/// The bars for a reading, at `now`: five hours where anything of it is
/// spent, the week, then each model's own week.
pub fn bars(reading: &Reading, now: i64, zone: Zone) -> Vec<Bar> {
    let bar = |label: &str, window: &Window, length: i64| {
        let pct = window.pct.round().max(0.0) as u32;
        let Some(left) = window.resets_in_ms else {
            return Bar {
                label: label.to_string(),
                pct,
                left: None,
                pace: Pace::Even,
                elapsed: None,
            };
        };
        let end = now + left;
        let start = end - length;
        let weekly = length >= 2 * DAY;
        // Share of the window gone by `at`: of its waking time for a week.
        let share = |at: i64| {
            let gone = if weekly {
                awake(zone, start, at) as f64 / awake(zone, start, end).max(1) as f64
            } else {
                (at - start) as f64 / length as f64
            };
            gone.clamp(0.0, 1.0)
        };
        let taken = now - reading.age_ms;
        let through = share(taken);
        let ahead = if weekly {
            awake(zone, taken, end)
        } else {
            end - taken
        };
        let judged = pace(window.pct, through, ahead, weekly);
        Bar {
            label: label.to_string(),
            pct,
            left: Some(span(left)),
            // A five-hour surplus is back within the day; only a week's is spent at night.
            pace: if judged == Pace::Spare && !weekly {
                Pace::Even
            } else {
                judged
            },
            elapsed: Some(through),
        }
    };
    let mut out = Vec::new();
    // An account without the five-hour limit reads as nothing spent: no row.
    if let Some(window) = reading
        .five_hour
        .as_ref()
        .filter(|window| window.pct.round() > 0.0)
    {
        out.push(bar("5 hours", window, 5 * HOUR));
    }
    if let Some(window) = &reading.seven_day {
        out.push(bar("Week", window, 7 * DAY));
    }
    for scoped in &reading.models {
        out.push(bar(&scoped.model, &scoped.window, 7 * DAY));
    }
    out
}
