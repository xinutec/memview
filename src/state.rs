//! Shared application state, and the short-lived OAuth `state` store (in-memory,
//! per process).

use std::collections::HashMap;
use std::convert::Infallible;
use std::ffi::OsString;
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime};

use anyhow::Context;
use parking_lot::Mutex;
use rand::Rng;

use crate::config::Config;
use crate::known::Known;
use reader::doing::Doing;
use reader::effects::Effects;
use reader::reading::CorpusRead;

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

/// Something built from files and held until one of them changes: a page is built
/// from every memory and the roster, and the evidence is hundreds of thousands of
/// rows. `S` is what the files looked like when it was built.
type Kept<S, T> = Arc<Mutex<Option<(S, Arc<T>)>>>;

/// What `held` has for files that look like `now`, built again if they changed.
fn kept<S: PartialEq, T, E>(
    held: &Kept<S, T>,
    now: S,
    build: impl FnOnce() -> Result<T, E>,
) -> Result<Arc<T>, E> {
    let mut held = held.lock();
    if let Some((was, it)) = held.as_ref()
        && *was == now
    {
        return Ok(it.clone());
    }
    let it = Arc::new(build()?);
    *held = Some((now, it.clone()));
    Ok(it)
}

/// When a file last changed; nothing when it is not there.
type Changed = Option<SystemTime>;

fn changed(path: &Path) -> Changed {
    std::fs::metadata(path).and_then(|m| m.modified()).ok()
}

/// How many effects each `(agent, minute)` has, keyed by the EFFECTS artefact's
/// own agent index. Built once with the artefact: a page is 200 moments.
pub type EffectCounts = Arc<HashMap<(u32, i64), u32>>;

#[derive(Clone)]
pub struct AppState {
    pub cfg: Arc<Config>,
    pub http: reqwest::Client,
    oauth: Arc<Mutex<HashMap<String, PendingOauth>>>,
    timeline: Kept<Changed, Doing>,
    effects: Kept<Changed, (Arc<Effects>, EffectCounts)>,
    reading: Kept<Changed, Option<Arc<CorpusRead>>>,
    known: Kept<Vec<(OsString, Changed)>, Known>,
}

impl AppState {
    pub fn new(cfg: Config, http: reqwest::Client) -> Self {
        Self {
            cfg: Arc::new(cfg),
            http,
            oauth: Arc::new(Mutex::new(HashMap::new())),
            timeline: Kept::default(),
            effects: Kept::default(),
            reading: Kept::default(),
            known: Kept::default(),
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
        kept(&self.known, now, || Known::load(&self.cfg))
    }

    /// The effects, from memory unless the file has changed. Absent config means an
    /// empty artefact, not a 500.
    pub fn effects(&self) -> Arc<Effects> {
        self.effects_and_counts().0
    }

    /// The effects and the per-`(agent, minute)` count, from one cache: they go
    /// stale at the same instant.
    pub fn effects_and_counts(&self) -> (Arc<Effects>, EffectCounts) {
        let Some(path) = self.cfg.effects_file.as_deref().map(Path::new) else {
            return Default::default();
        };
        let Ok(both) = kept(&self.effects, changed(path), || {
            let effects = Effects::load(path).unwrap_or_default();
            let mut counts: HashMap<(u32, i64), u32> = HashMap::new();
            for row in &effects.rows {
                *counts.entry((row.a, row.t)).or_insert(0) += 1;
            }
            Ok::<_, Infallible>((Arc::new(effects), Arc::new(counts)))
        });
        (*both).clone()
    }

    /// The timeline, from memory unless the file has changed since.
    pub fn doing(&self) -> Arc<Doing> {
        let Some(path) = self.cfg.doing_file.as_deref().map(Path::new) else {
            return Arc::default();
        };
        let Ok(doing) = kept(&self.timeline, changed(path), || {
            Ok::<_, Infallible>(Doing::load(path).unwrap_or_default())
        });
        doing
    }

    /// The corpus survey, from memory unless the file has changed. `None` is a real
    /// answer: "not mined yet" is not "an artefact saying zero".
    pub fn reading(&self) -> Option<Arc<CorpusRead>> {
        let path = Path::new(self.cfg.reading_file.as_deref()?);
        let Ok(reading) = kept(&self.reading, changed(path), || {
            let survey = std::fs::read_to_string(path)
                .ok()
                .and_then(|text| serde_json::from_str::<CorpusRead>(&text).ok());
            Ok::<_, Infallible>(survey.map(Arc::new))
        });
        (*reading).clone()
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
