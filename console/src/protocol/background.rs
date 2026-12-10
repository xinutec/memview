//! Work a tool call left running: a launch and a kill read off the tools'
//! structured answers — [`super::effect`] — and an ending off what the harness
//! notifies.

use serde::{Deserialize, Serialize};

use super::effect::{Acting, Effect};
use super::{Event, between};

/// What one event says about work left running — a decision, testable alone.
#[derive(Debug, PartialEq, Eq)]
pub enum Running {
    /// A call was left running. Both names are kept: a notification names the
    /// `tool`, a kill names the `task`.
    Began {
        tool: String,
        task: Option<String>,
        /// The longest the work said it would last, in milliseconds.
        expires_in: Option<i64>,
    },
    /// The harness says one has finished, by whichever name the notification gave.
    Ended(Named),
    /// A task was stopped from here — the one ending reported nowhere else.
    Killed(String),
    /// Nothing that was running still is.
    Gone,
    /// This event says nothing about background work.
    Quiet,
}

/// Which of a background task's two names an ending speaks: the call (the count's
/// key) or the task.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Named {
    /// The `tool_use` id of the call that started the work.
    Call(String),
    /// The task id the harness gave it, which kills and monitor timeouts speak.
    Task(String),
}

/// Read one event for what it says about work left running. `tool` names the
/// call a result answers, which decides what its structured answer can mean: the
/// to-do tool answers with a `taskId` as a monitor does. `Joined` resets the
/// count; `Started` does not, since every turn opens with one.
pub fn running(event: &Event, tool: Option<&str>) -> Running {
    match event {
        Event::ToolResult { id, effect, .. } => match (tool.map(Acting::named), effect) {
            (Some(tool), Some(Effect::Detached { task, expires_in })) if tool.detaches() => {
                Running::Began {
                    tool: id.clone(),
                    task: Some(task.clone()),
                    expires_in: *expires_in,
                }
            }
            (Some(Acting::TaskStop), Some(Effect::Stopped { task })) => {
                Running::Killed(task.clone())
            }
            _ => Running::Quiet,
        },
        Event::Background { tool, task, .. } => match (tool, task) {
            (Some(call), _) => Running::Ended(Named::Call(call.clone())),
            (None, Some(task)) => Running::Ended(Named::Task(task.clone())),
            // `finished` builds no such event.
            (None, None) => Running::Quiet,
        },
        Event::Joined { .. } => Running::Gone,
        _ => Running::Quiet,
    }
}

/// The call a task notification is about, and how it ended.
pub(super) fn finished(text: &str) -> Option<Event> {
    if !is_notification(text) {
        return None;
    }
    let status = between(text, "<status>", "</status>").map(crate::named::named);
    // The usual case: named by the call.
    if let Some(call) = between(text, "<tool-use-id>", "</tool-use-id>") {
        return Some(Event::Background {
            tool: Some(call.to_string()),
            task: None,
            status,
        });
    }
    let task = between(text, "<task-id>", "</task-id>")?;
    ends_without_naming_the_call(text).then(|| Event::Background {
        tool: None,
        task: Some(task.to_string()),
        status,
    })
}

/// How a background task ended, as its notification says.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
pub enum Ended {
    Completed,
    Failed,
    Killed,
    Stopped,
    Unknown(String),
}

impl crate::named::Named for Ended {
    fn unknown(name: String) -> Self {
        Ended::Unknown(name)
    }
}

/// Whether a notification naming no call is an ending: a monitor's timeout, or the
/// harness giving up on an agent. Matched whole, so a quoting monitor cannot end itself.
fn ends_without_naming_the_call(text: &str) -> bool {
    const TIMED_OUT: &str = "[Monitor timed out — re-arm if needed.]";
    const NO_RECORD: &str = "No completion record was found for background agent";
    between(text, "<event>", "</event>").is_some_and(|event| event == TIMED_OUT || expired(event))
        || between(text, "<summary>", "</summary>").is_some_and(|said| said.starts_with(NO_RECORD))
}

/// The newer words for a monitor's timeout, whole; the advice to widen the filter
/// follows only silence:
///
/// `[Monitor expired after 5m with no events delivered. Re-arm it if you still
/// need the watch — and widen the filter if silence was unexpected.]`
///
/// `[Monitor expired after 30m with 5 events delivered. Re-arm it if you still
/// need the watch.]`
fn expired(event: &str) -> bool {
    const BEFORE: &str = "[Monitor expired after ";
    const RE_ARM: &str = " delivered. Re-arm it if you still need the watch";
    const AFTER_SILENCE: &str = " — and widen the filter if silence was unexpected.]";
    const AFTER_EVENTS: &str = ".]";
    let Some(rest) = event.strip_prefix(BEFORE) else {
        return false;
    };
    let (rest, silent) = match rest.strip_suffix(AFTER_SILENCE) {
        Some(rest) => (rest, true),
        None => match rest.strip_suffix(AFTER_EVENTS) {
            Some(rest) => (rest, false),
            None => return false,
        },
    };
    let Some((duration, delivered)) = rest
        .strip_suffix(RE_ARM)
        .and_then(|rest| rest.split_once(" with "))
    else {
        return false;
    };
    let delivered_fits = match silent {
        true => delivered == "no events",
        false => delivered
            .strip_suffix(" events")
            .or_else(|| delivered.strip_suffix(" event"))
            .is_some_and(number),
    };
    delivered_fits && duration.strip_suffix(['s', 'm', 'h']).is_some_and(number)
}

/// Digits, at least one.
fn number(text: &str) -> bool {
    !text.is_empty() && text.chars().all(|c| c.is_ascii_digit())
}

/// Whether a call was asked to leave its work running: a `Monitor` or a
/// `Workflow` always, having no foreground form; an `Agent` unless told not to;
/// anything else when asked to.
pub(super) fn detaches(tool: &str, input: &serde_json::Value) -> bool {
    let asked = input
        .get("run_in_background")
        .and_then(serde_json::Value::as_bool);
    match Acting::named(tool) {
        Acting::Monitor | Acting::Workflow => true,
        // In the background unless told otherwise.
        Acting::Agent => asked != Some(false),
        _ => asked == Some(true),
    }
}

/// Whether a notification names neither a call nor a task, as no shape this
/// reads does. A monitor's events name their task and are not endings; this is
/// a notification moved on from the words read here.
pub(super) fn unnamed(text: &str) -> bool {
    between(text, "<tool-use-id>", "</tool-use-id>").is_none()
        && between(text, "<task-id>", "</task-id>").is_none()
}

/// Whether this text is a task notification — even one that will not parse, which
/// must still not become a prompt. It must end the message, or a quoting summary
/// would match.
pub(super) fn is_notification(text: &str) -> bool {
    text.contains("<task-notification>") && text.trim_end().ends_with("</task-notification>")
}

/// A background call, named the way somebody looking at the strip would name it.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
pub struct Called {
    /// The tool, as the CLI names it: `Bash`, `Monitor`, `Agent`.
    pub tool: String,
    /// A short label for what this call is doing, when the input carries one.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub label: Option<String>,
    /// The harness's task id, which is what a kill names.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub task: Option<String>,
}

/// How long a label may be before it is cut.
const LABEL_MAX: usize = 60;

/// A call as the running strip names it: the tool, and [`crate::call::Call::label`]
/// flattened to one line and cut to [`LABEL_MAX`].
pub fn called(tool: &str, does: &crate::call::Call) -> Called {
    Called {
        tool: tool.to_owned(),
        label: does.label().map(labelled),
        task: None,
    }
}

/// A text as a label: on one line, cut to [`LABEL_MAX`].
pub fn labelled(text: &str) -> String {
    let flat = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if flat.chars().count() > LABEL_MAX {
        let cut: String = flat.chars().take(LABEL_MAX).collect();
        format!("{}…", cut.trim_end())
    } else {
        flat
    }
}
