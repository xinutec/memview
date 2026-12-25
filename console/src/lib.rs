//! A front end for the live Claude Code sessions on this machine.
//!
//! The crate is a library so the tests can drive the API without a socket and
//! without a real CLI; `main.rs` is the process that binds a port. See
//! `docs/agent-console.md` for the design and the threat model.

pub mod api;
pub mod attest;
pub mod call;
pub mod config;
pub mod conversation;
pub mod deaf;
pub mod did;
pub mod drafts;
pub mod edits;
pub mod file;
pub mod gist;
pub mod http;
pub mod images;
pub mod login;
pub mod marks;
pub mod modes;
pub mod named;
pub mod parse;
pub mod past;
pub mod peers;
pub mod printed;
pub mod protocol;
pub mod reach;
pub mod roster;
pub mod sent;
pub mod serving;
pub mod session;
pub mod sudo;
pub mod tasks;
pub mod tls;
pub mod trace;
pub mod tunnel;
pub mod usage;
pub mod workflows;
pub mod zombies;
