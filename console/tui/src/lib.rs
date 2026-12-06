//! The console in a terminal.
//!
//! One loop, in the shape of toxxi's: everything that happens arrives as a
//! [`msg::Msg`]; [`update::update`] changes the [`model::Model`] and says what
//! to do next as [`msg::Cmd`]s, doing none of it itself; [`view::draw`] draws
//! the model and changes nothing. `main.rs` is the only place that touches the
//! terminal, the clock or the runner.

pub mod client;
pub mod completion;
pub mod draft;
pub mod heat;
pub mod input;
pub mod lines;
pub mod markdown;
pub mod model;
pub mod msg;
pub mod transcript;
pub mod update;
pub mod usage;
pub mod view;
