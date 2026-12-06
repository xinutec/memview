//! What happens, and what is to be done about it.

use console::api::Overview;
use console::drafts::DraftDoc;
use console::protocol::{Commands, Reply, Timed};
use ratatui::crossterm::event::KeyEvent;
use serde::Deserialize;

/// One thing a session's stream said.
#[derive(Debug)]
pub enum Streamed {
    /// The stream starts again from the beginning: what is held is dropped.
    Reset,
    /// Everything before this was replay; what follows is happening now.
    CaughtUp,
    Event {
        /// The event's number in the runner's log, when it has one.
        seq: Option<u64>,
        timed: Box<Timed>,
    },
    /// The stream ended, and why.
    Closed(String),
}

/// A page of a conversation older than what is held.
#[derive(Debug, Deserialize)]
pub struct Page {
    pub events: Vec<Timed>,
    /// The byte offset the page began at: the cursor for the one before it.
    pub from: u64,
}

/// Everything the loop is told.
#[derive(Debug)]
pub enum Msg {
    Key(KeyEvent),
    Paste(String),
    /// The runner's answer to [`Cmd::List`], or why there was none.
    Listed(Result<Box<Overview>, String>),
    /// Time passing: the moment, in epoch milliseconds.
    Tick(u64),
    /// The terminal's size, in columns and rows.
    Resized(u16, u16),
    /// From the stream of the session named.
    Stream(String, Streamed),
    Earlier(String, Result<Page, String>),
    /// How sending `text` went.
    Sent {
        text: String,
        outcome: Result<(), String>,
    },
    Decided(Result<(), String>),
    /// How taking back the message `id` with the words `text` went.
    TakenBack {
        session: String,
        id: String,
        text: String,
        outcome: Result<(), String>,
    },
    /// Drafts the runner holds, merged or past the cursor, and the new cursor.
    Drafted {
        documents: Vec<DraftDoc>,
        checkpoint: u64,
    },
    /// A round of drafts failed; those pushed in it are still to send.
    DraftsFailed {
        unsent: Vec<String>,
        why: String,
    },
    /// The cursor has rested since the move numbered.
    Rested(u64),
    /// What the session named can be told, when it has said.
    Commands(String, Option<Box<Commands>>),
}

/// What `update` asks for. Carried out by `main.rs`.
#[derive(Debug, Clone, PartialEq)]
pub enum Cmd {
    /// Ask the runner for its sessions.
    List,
    Quit,
    /// Follow a session's events, after the one numbered, in place of any
    /// stream followed now.
    Open {
        session: String,
        after: Option<u64>,
    },
    /// Say [`Msg::Rested`] with this number once the cursor has had time to
    /// move again.
    Rest {
        moved: u64,
    },
    /// What a session can be told: its slash commands and their values.
    Commands {
        session: String,
    },
    /// The page of a conversation before a byte offset.
    Earlier {
        session: String,
        before: u64,
    },
    Send {
        session: String,
        text: String,
    },
    /// Send the drafts changed here, each session's whole document, then ask
    /// for every draft changed past `since`.
    SyncDrafts {
        since: u64,
        push: Vec<(String, Vec<u8>)>,
    },
    /// Take back a message the session has not read, its words kept here.
    TakeBack {
        session: String,
        id: String,
        text: String,
    },
    /// Answer a question a session is blocked on.
    Decide {
        session: String,
        ask: String,
        allow: bool,
        reply: Reply,
    },
}

/// What one message came to.
#[derive(Debug, Default, PartialEq)]
pub struct Step {
    pub cmds: Vec<Cmd>,
    /// Whether the screen would now be drawn differently.
    pub redraw: bool,
}
