//! What a call did, as its tool's structured answer says: the copy of its
//! output the CLI puts
//! beside the words the model reads, `tool_use_result` on the stream and
//! `toolUseResult` in a transcript. Read by shape, for the few tools whose
//! answers the runner acts on; which tool answered is checked where an answer
//! is used, since shapes are shared — the to-do tool answers with a `taskId`
//! as a monitor does.

use serde::Deserialize;

/// What a call did, as far as the runner acts on it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Effect {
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
    /// Work left running, by the id its ending and a kill name — a command's, a
    /// monitor's, a workflow's, an agent's. A monitor's deadline, in milliseconds.
    Detached {
        task: String,
        expires_in: Option<i64>,
    },
    /// `TaskStop`'s: the task it stopped.
    Stopped { task: String },
}

/// The tools whose structured answers are read. Any other is [`Acting::Other`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
pub enum Acting {
    CronCreate,
    CronDelete,
    ScheduleWakeup,
    Bash,
    Monitor,
    Workflow,
    Agent,
    TaskStop,
    #[serde(other)]
    Other,
}

impl Acting {
    /// The tool a CLI name stands for, by serde's own reading of the name.
    pub fn named(name: &str) -> Acting {
        Acting::deserialize(serde::de::value::StrDeserializer::<serde::de::value::Error>::new(name))
            .unwrap_or(Acting::Other)
    }

    /// Whether this tool's work can be left running.
    pub fn detaches(self) -> bool {
        matches!(
            self,
            Acting::Bash | Acting::Monitor | Acting::Workflow | Acting::Agent
        )
    }
}

/// A structured answer as it arrives, read only as far as the shapes [`Effect`]
/// has; anything else is passed over.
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
    /// A command left running, asked to or moved there at its timeout.
    #[serde(rename_all = "camelCase")]
    Command {
        background_task_id: String,
    },
    /// An agent; one that ran to the end in the foreground is not `isAsync`.
    #[serde(rename_all = "camelCase")]
    Agent {
        is_async: bool,
        agent_id: String,
    },
    /// A monitor's, with its deadline unless it is persistent; a workflow's.
    #[serde(rename_all = "camelCase")]
    Task {
        task_id: String,
        #[serde(default)]
        timeout_ms: Option<f64>,
        #[serde(default)]
        persistent: bool,
    },
    /// `TaskStop`'s, the one that answers in snake case.
    Stop {
        task_id: String,
        /// Required, not read: with it the shape is `TaskStop`'s alone.
        #[serde(rename = "message")]
        _message: serde::de::IgnoredAny,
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
    pub(super) fn effect(self) -> Option<Effect> {
        // Whole milliseconds: the CLI's are fractional.
        let ms = |at: f64| at.round() as i64;
        match self {
            Output::Job {
                id,
                human_schedule,
                recurring,
                next_fire_at,
            } => Some(Effect::Job {
                id,
                schedule: human_schedule,
                recurring,
                next: next_fire_at.map(ms),
            }),
            Output::Wakeup { scheduled_for } => Some(Effect::Wakeup {
                at: ms(scheduled_for),
            }),
            Output::Command { background_task_id } => Some(Effect::Detached {
                task: background_task_id,
                expires_in: None,
            }),
            Output::Agent { is_async, agent_id } => is_async.then_some(Effect::Detached {
                task: agent_id,
                expires_in: None,
            }),
            Output::Task {
                task_id,
                timeout_ms,
                persistent,
            } => Some(Effect::Detached {
                task: task_id,
                expires_in: timeout_ms.filter(|_| !persistent).map(ms),
            }),
            Output::Stop { task_id, .. } => Some(Effect::Stopped { task: task_id }),
            Output::Cancelled(Cancelled {
                id,
                ended_loop_wakeup,
            }) => Some(Effect::Cancelled {
                id,
                ended_loop: ended_loop_wakeup,
            }),
            Output::Other(_) => None,
        }
    }
}
