//! memview — web viewer for the Claude memory markdown corpus.

//! What the sessions *did* is read by the `reader` crate beside this one, and
//! reached as `reader::shell`, `reader::outcome` and so on. It moved out because
//! the console must be able to read a command without linking a viewer; see
//! `reader/src/lib.rs` for the boundary that makes that safe.

pub mod access;
pub mod agents;
pub mod atomic;
pub mod blame;
pub mod bytes;
pub mod ceiling;
pub mod cites;
pub mod config;
pub mod dates;
pub mod error;
pub mod filing;
pub mod fresh;
pub mod index_history;
pub mod known;
pub mod last_writer;
pub mod lint;
pub mod mine;
pub mod nextcloud;
pub mod rank;
pub mod renames;
pub mod routes;
pub mod session;
pub mod shadow;
pub mod staged;
pub mod stamped;
pub mod state;
pub mod store;
pub mod study;
pub mod tiers;
