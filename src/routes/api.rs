//! JSON API. Every route admits the signed-in owner and nobody else.

use axum::Json;
use std::collections::BTreeMap;

use axum::extract::{Path, Query, State};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::access::Owner;
use crate::agents::{Agents, WorkMatch};
use crate::error::AppError;
use crate::known::{Card, FrontPage, ReadBy, SessionPage, SubjectPage};
use crate::state::AppState;
use crate::store::{passage, render_inline, render_markdown, render_titled};

/// GET /api/reading — the corpus survey. 404 rather than an empty body when
/// nothing has been mined, so the view can say "not mined yet".
pub async fn reading(
    State(app): State<AppState>,
    Owner(_): Owner,
) -> Result<Json<reader::reading::CorpusRead>, AppError> {
    let summary = app.reading().ok_or(AppError::NotFound)?;
    Ok(Json((*summary).clone()))
}

/// Who is signed in, and whether signing in is on at all.
#[derive(Serialize)]
pub struct Me {
    user_id: String,
    display_name: String,
    auth_enabled: bool,
}

/// GET /api/me
pub async fn me(State(app): State<AppState>, Owner(user): Owner) -> Json<Me> {
    Json(Me {
        user_id: user.user_id,
        display_name: user.display_name,
        auth_enabled: app.cfg.auth.is_some(),
    })
}

/// `MEMORY.md` rendered, and how many memories the corpus holds.
#[derive(Serialize)]
pub struct IndexPage {
    html: String,
    count: usize,
}

/// GET /api/index — MEMORY.md rendered, links rewritten to /m/<name>.
pub async fn index(
    State(app): State<AppState>,
    Owner(_): Owner,
) -> Result<Json<IndexPage>, AppError> {
    let known = app.known()?;
    let md = known.corpus.index_md.as_ref().ok_or(AppError::NotFound)?;
    Ok(Json(IndexPage {
        html: render_markdown(md)?,
        count: known.corpus.docs.len(),
    }))
}

/// GET /api/overview — every subject, how they are tied, who reads most and what
/// is new: the front page.
pub async fn overview(
    State(app): State<AppState>,
    Owner(_): Owner,
) -> Result<Json<FrontPage>, AppError> {
    Ok(Json(app.known()?.overview()))
}

/// GET /api/subject/{name} — everything known about one subject.
pub async fn subject(
    State(app): State<AppState>,
    Owner(_): Owner,
    Path(name): Path<String>,
) -> Result<Json<SubjectPage>, AppError> {
    let page = app.known()?.subject(&name).ok_or(AppError::NotFound)?;
    Ok(Json(page))
}

/// GET /api/session/{name} — what one session reads.
pub async fn session(
    State(app): State<AppState>,
    Owner(_): Owner,
    Path(name): Path<String>,
) -> Result<Json<SessionPage>, AppError> {
    let page = app.known()?.session(&name).ok_or(AppError::NotFound)?;
    Ok(Json(page))
}

/// One memory: what it says, who reads it and what it is connected to.
#[derive(Serialize)]
pub struct MemoryPage {
    #[serde(flatten)]
    card: Card,
    modified: Option<DateTime<Utc>>,
    /// The session that wrote it, when it is still known by a name.
    written_by: Option<String>,
    readers: Vec<ReadBy>,
    /// What it links and what links it, most read first.
    near: Vec<Card>,
    /// Its description as its author wrote it, as inline HTML, when the card has it
    /// in plain words.
    written: Option<String>,
    html: String,
}

/// GET /api/memory/{name}
pub async fn memory(
    State(app): State<AppState>,
    Owner(_): Owner,
    Path(name): Path<String>,
) -> Result<Json<MemoryPage>, AppError> {
    let known = app.known()?;
    let page = known.memory(&name).ok_or(AppError::NotFound)?;
    Ok(Json(MemoryPage {
        html: render_titled(&page.doc.body, |name| known.title(name))?,
        modified: page.doc.meta.modified,
        card: page.card,
        written_by: page.written_by,
        readers: page.readers,
        near: page.near,
        written: known
            .plain(page.doc)
            .map(|_| render_inline(&page.doc.meta.description)),
    }))
}

#[derive(Deserialize)]
pub struct SearchQuery {
    q: String,
}

/// One memory a search found.
#[derive(Serialize)]
pub struct Hit {
    #[serde(flatten)]
    card: Card,
    /// Where its text has what was searched for, as inline HTML.
    passage: Option<String>,
}

/// How many memories a search shows. Of 150 memories looked for by a word of their
/// name, 149 were among so many, and a common word is in hundreds.
const BEST: usize = 50;

/// What a search found, and whether it had to widen the question to find it.
#[derive(Serialize)]
pub struct Found {
    /// The best of them, best first.
    hits: Vec<Hit>,
    /// How many there are.
    found: usize,
    /// Nothing matched every term, so these match some. The page says so.
    relaxed: bool,
}

/// GET /api/search?q=
pub async fn search(
    State(app): State<AppState>,
    Owner(_): Owner,
    Query(query): Query<SearchQuery>,
) -> Result<Json<Found>, AppError> {
    let known = app.known()?;
    let found = known.corpus.search(&query.q, &known.usage);
    Ok(Json(Found {
        found: found.hits.len(),
        hits: found
            .hits
            .iter()
            .take(BEST)
            .map(|hit| Hit {
                card: known.card(hit.doc),
                passage: passage(&hit.doc.body, &query.q, |name| known.title(name)),
            })
            .collect(),
        relaxed: found.relaxed,
    }))
}

/// GET /api/work?q= — who has been changing the files a query names. The
/// companion to `/api/search`: what was WORKED ON rather than written down.
pub async fn work(
    State(app): State<AppState>,
    Owner(_): Owner,
    Query(query): Query<SearchQuery>,
) -> Result<Json<Vec<WorkMatch>>, AppError> {
    // Nothing mined is normal on a fresh checkout, and then nobody works on anything.
    let roster = app
        .cfg
        .agents_file
        .as_deref()
        .and_then(|path| Agents::load(std::path::Path::new(path)))
        .unwrap_or_default();
    Ok(Json(roster.who_works_on(&query.q)))
}

/// What to show of the timeline. Every field narrows it; none is required.
#[derive(Debug, Deserialize)]
pub struct DoingQuery {
    pub agent: Option<String>,
    pub project: Option<String>,
    pub kind: Option<String>,
    /// Rows older than this minute, for paging backwards through the history.
    pub before: Option<i64>,
    pub limit: Option<usize>,
}

/// One thing an agent did, with its dictionaries resolved.
#[derive(Debug, Serialize)]
pub struct Moment {
    pub at: i64,
    pub agent: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub project: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub host: Option<String>,
    pub kind: String,
    pub n: u32,
    pub verdict: reader::doing::Verdict,
    /// How many effects `/api/effects` would return for this row.
    pub effects: u32,
    /// Which instruction this was part of — an index into [`Timeline::episodes`]. An
    /// id, not the episode: a stretch of one instruction is dozens of rows.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub episode: Option<usize>,
}

/// One instruction, as much of it as the page can see. Not `Episode`, which
/// `reader::doing::Episode` already is — the wire-mirror check pairs types BY NAME.
#[derive(Debug, Serialize)]
pub struct TimelineEpisode {
    pub agent: String,
    /// The minute of its first row, which may be older than anything on this page.
    pub at: i64,
    pub until: i64,
    pub n: u32,
}

/// A slice of the timeline, and what the whole of the filtered range contains.
#[derive(Debug, Serialize)]
pub struct Timeline {
    pub moments: Vec<Moment>,
    /// The instructions the moments above were carried out under, referenced by
    /// `Moment::episode`. Only those the page touches.
    pub episodes: Vec<TimelineEpisode>,
    /// Kinds of work in the filtered range, biggest first — the shape of the answer.
    pub summary: Vec<(String, usize)>,
    pub total: usize,
    pub failed: usize,
}

/// How many moments one request may take: the artefact is two hundred thousand rows.
const PAGE: usize = 200;

/// GET /api/doing — what the sessions did, newest first. Derived throughout; no
/// command line or prompt text exists in the artefact.
pub async fn doing(
    State(app): State<AppState>,
    Owner(_): Owner,
    Query(query): Query<DoingQuery>,
) -> Result<Json<Timeline>, AppError> {
    let log = app.doing();
    // Counted with the artefact rather than here — see `effects_and_counts`.
    let (effects_log, counts) = app.effects_and_counts();
    // The two artefacts index their agents separately, so the join is by name —
    // built ONCE, not per row.
    let effects_agent: Vec<Option<u32>> = log
        .agents
        .iter()
        .map(|name| {
            effects_log
                .agents
                .iter()
                .position(|other| other.eq_ignore_ascii_case(name))
                .map(|at| at as u32)
        })
        .collect();
    let at = |names: &[String], want: &Option<String>| -> Option<Option<u32>> {
        match want {
            None => Some(None),
            Some(want) => names
                .iter()
                .position(|name| name.eq_ignore_ascii_case(want))
                .map(|at| Some(at as u32)),
        }
    };
    // A filter naming something the corpus has never seen matches nothing, not everything.
    let (Some(agent), Some(project), Some(kind)) = (
        at(&log.agents, &query.agent),
        at(&log.projects, &query.project),
        at(&log.kinds, &query.kind),
    ) else {
        return Ok(Json(Timeline {
            moments: Vec::new(),
            episodes: Vec::new(),
            summary: Vec::new(),
            total: 0,
            failed: 0,
        }));
    };
    let matching = log.rows.iter().rev().filter(|row| {
        agent.is_none_or(|a| row.a == a)
            && project.is_none_or(|p| row.p == Some(p))
            && kind.is_none_or(|k| row.k == k)
            && query.before.is_none_or(|before| row.t < before)
    });
    let mut summary: BTreeMap<&str, usize> = BTreeMap::new();
    let mut total = 0usize;
    let mut failed = 0usize;
    let mut moments = Vec::new();
    // The episodes this page touches, numbered for the page.
    let mut episodes: Vec<TimelineEpisode> = Vec::new();
    let mut episode_at: BTreeMap<u32, usize> = BTreeMap::new();
    let limit = query.limit.unwrap_or(PAGE).min(PAGE);
    for row in matching {
        total += 1;
        failed += usize::from(row.v == reader::doing::Verdict::Failed);
        let kind = log
            .kinds
            .get(row.k as usize)
            .map(String::as_str)
            .unwrap_or("");
        *summary.entry(kind).or_default() += row.n as usize;
        if moments.len() < limit {
            let agent = log.agents.get(row.a as usize).cloned().unwrap_or_default();
            let effects = effects_agent
                .get(row.a as usize)
                .copied()
                .flatten()
                .and_then(|a| counts.get(&(a, row.t)).copied())
                .unwrap_or(0);
            let episode = row.e.and_then(|at| {
                let known = episode_at.get(&at).copied();
                known.or_else(|| {
                    let episode = log.episodes.get(at as usize)?;
                    let agent = log
                        .agents
                        .get(episode.a as usize)
                        .cloned()
                        .unwrap_or_default();
                    episodes.push(TimelineEpisode {
                        agent,
                        at: episode.t,
                        until: episode.until,
                        n: episode.n,
                    });
                    let here = episodes.len() - 1;
                    episode_at.insert(at, here);
                    Some(here)
                })
            });
            moments.push(Moment {
                at: row.t,
                agent,
                project: row.p.and_then(|p| log.projects.get(p as usize).cloned()),
                host: row.h.and_then(|h| log.hosts.get(h as usize).cloned()),
                kind: kind.to_string(),
                n: row.n,
                verdict: row.v,
                effects,
                episode,
            });
        }
    }
    let mut summary: Vec<(String, usize)> = summary
        .into_iter()
        .map(|(kind, n)| (kind.to_string(), n))
        .collect();
    summary.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    Ok(Json(Timeline {
        moments,
        episodes,
        summary,
        total,
        failed,
    }))
}

/// Which turn's effects to show. `agent` and `at` together are one timeline row.
#[derive(Debug, Deserialize)]
pub struct EffectsQuery {
    pub agent: Option<String>,
    /// The minute a [`Moment`] carries. Given alone it is the whole fleet's
    /// minute; given with `agent` it is one turn.
    pub at: Option<i64>,
    /// Substring of the path, for "what happened to this file" — the other
    /// direction through the same rows.
    pub path: Option<String>,
    pub limit: Option<usize>,
}

/// One thing a turn did to one file, with its dictionaries resolved.
#[derive(Debug, Serialize)]
pub struct Effect {
    pub at: i64,
    pub agent: String,
    pub did: reader::effects::Did,
    /// Absent when the subject was not named and nothing bounded it — the row
    /// still exists, and that is the point of it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pattern: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub host: Option<String>,
    /// The command that did it, as the shell would have run it.
    pub command: String,
    pub reached: reader::shell::Reached,
    pub verdict: reader::doing::Verdict,
    /// Whether this use may be attributed — [`reader::doing::Verdict::admits`],
    /// decided here so no client copies the rule. `false` means cannot say.
    pub certain: bool,
}

/// What one turn did, and how much of it there was.
#[derive(Debug, Serialize)]
pub struct Evidence {
    pub effects: Vec<Effect>,
    pub total: usize,
    /// How many of the total were subjects nobody could name. Reported beside the
    /// rows: a page that happens to contain no admission would read as complete.
    pub unnamed: usize,
}

/// GET /api/effects — what a turn actually did, and to what. Keyed by
/// `(agent, at)`, which a `/api/doing` row already carries.
pub async fn effects(
    State(app): State<AppState>,
    Owner(_): Owner,
    Query(query): Query<EffectsQuery>,
) -> Result<Json<Evidence>, AppError> {
    let log = app.effects();
    // An unknown agent matches nothing — same rule as the timeline.
    let agent = match &query.agent {
        None => None,
        Some(want) => {
            let Some(at) = log
                .agents
                .iter()
                .position(|name| name.eq_ignore_ascii_case(want))
            else {
                return Ok(Json(Evidence {
                    effects: Vec::new(),
                    total: 0,
                    unnamed: 0,
                }));
            };
            Some(at as u32)
        }
    };
    let wanted = |row: &reader::effects::Row| {
        agent.is_none_or(|a| row.a == a)
            && query.at.is_none_or(|at| row.t == at)
            && query.path.as_ref().is_none_or(|want| {
                row.p
                    .and_then(|p| log.paths.get(p as usize))
                    .is_some_and(|path| path.contains(want.as_str()))
            })
    };
    let limit = query.limit.unwrap_or(PAGE).min(PAGE);
    let (mut total, mut unnamed, mut effects) = (0usize, 0usize, Vec::new());
    for row in log.rows.iter().rev().filter(|row| wanted(row)) {
        total += 1;
        unnamed += usize::from(matches!(
            row.k,
            reader::effects::Did::Unnamed | reader::effects::Did::Located
        ));
        if effects.len() < limit {
            effects.push(Effect {
                at: row.t,
                agent: log.agents.get(row.a as usize).cloned().unwrap_or_default(),
                did: row.k,
                path: row.p.and_then(|p| log.paths.get(p as usize).cloned()),
                pattern: row.q.and_then(|q| log.patterns.get(q as usize).cloned()),
                host: row.h.and_then(|h| log.hosts.get(h as usize).cloned()),
                command: log
                    .commands
                    .get(row.c as usize)
                    .cloned()
                    .unwrap_or_default(),
                reached: row.r,
                verdict: row.v,
                certain: row.v.admits(row.r),
            });
        }
    }
    Ok(Json(Evidence {
        effects,
        total,
        unnamed,
    }))
}
