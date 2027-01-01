//! Shared application state, and the short-lived OAuth `state` store (in-memory,
//! per process).

use std::collections::HashMap;
use std::ffi::OsString;
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime};

use anyhow::Context;
use parking_lot::Mutex;
use rand::Rng;

use crate::config::Config;
use crate::known::Known;

/// How long a pending sign-in stays valid. Public because the cookie carrying
/// the same sign-in must expire with it.
pub const OAUTH_TTL: Duration = Duration::from_secs(600); // 10 minutes

pub struct PendingOauth {
    created: Instant,
    pub return_to: Option<String>,
    /// The state this sign-in was issued under, compared with the callback's.
    pub state: String,
    /// Already sent back once for a missing `state`; a second miss is refused.
    pub retried: bool,
}

/// When a file last changed; nothing when it is not there.
type Changed = Option<SystemTime>;

fn changed(path: &Path) -> Changed {
    std::fs::metadata(path).and_then(|m| m.modified()).ok()
}

/// The pages' data, with what the files it was built from looked like then.
type Held = Option<(Vec<(OsString, Changed)>, Arc<Known>)>;

#[derive(Clone)]
pub struct AppState {
    pub cfg: Arc<Config>,
    pub http: reqwest::Client,
    oauth: Arc<Mutex<HashMap<String, PendingOauth>>>,
    known: Arc<Mutex<Held>>,
}

impl AppState {
    pub fn new(cfg: Config, http: reqwest::Client) -> Self {
        Self {
            cfg: Arc::new(cfg),
            http,
            oauth: Arc::new(Mutex::new(HashMap::new())),
            known: Arc::default(),
        }
    }

    /// What is known: the memories and what was mined about them. Never stale — a
    /// live session writes memories — so every file is looked at on each request,
    /// and read only when one changed.
    pub fn known(&self) -> anyhow::Result<Arc<Known>> {
        let mut now = Vec::new();
        let dir = Path::new(&self.cfg.memory_dir);
        for entry in std::fs::read_dir(dir).with_context(|| format!("reading {}", dir.display()))? {
            let path = entry?.path();
            now.push((path.file_name().unwrap_or_default().into(), changed(&path)));
        }
        now.sort();
        for mined in Known::mined(&self.cfg) {
            now.push((mined.into(), changed(Path::new(mined))));
        }
        let mut held = self.known.lock();
        if let Some((was, known)) = held.as_ref()
            && *was == now
        {
            return Ok(known.clone());
        }
        let known = Arc::new(Known::load(&self.cfg)?);
        *held = Some((now, known.clone()));
        Ok(known)
    }

    pub fn create_oauth_state(&self, return_to: Option<String>, retried: bool) -> String {
        let mut bytes = [0u8; 24];
        rand::rng().fill_bytes(&mut bytes);
        let state = hex::encode(bytes);
        let mut map = self.oauth.lock();
        map.retain(|_, v| v.created.elapsed() < OAUTH_TTL);
        map.insert(
            state.clone(),
            PendingOauth {
                created: Instant::now(),
                state: state.clone(),
                return_to,
                retried,
            },
        );
        state
    }

    pub fn consume_oauth_state(&self, state: &str) -> Option<PendingOauth> {
        let mut map = self.oauth.lock();
        let entry = map.remove(state)?;
        if entry.created.elapsed() > OAUTH_TTL {
            return None;
        }
        Some(entry)
    }
}
