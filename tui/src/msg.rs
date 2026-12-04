//! What happens, and what is to be done about it.

use console::api::Overview;
use ratatui::crossterm::event::KeyEvent;

/// Everything the loop is told.
#[derive(Debug)]
pub enum Msg {
    Key(KeyEvent),
    /// The runner's answer to [`Cmd::List`], or why there was none.
    Listed(Result<Box<Overview>, String>),
    /// Time passing: the moment, in epoch milliseconds.
    Tick(u64),
    /// The terminal changed size.
    Resized,
}

/// What `update` asks for. Carried out by `main.rs`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cmd {
    /// Ask the runner for its sessions.
    List,
    Quit,
}

/// What one message came to.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Step {
    pub cmds: Vec<Cmd>,
    /// Whether the screen would now be drawn differently.
    pub redraw: bool,
}
