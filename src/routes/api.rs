//! JSON API. Every route admits the signed-in owner and nobody else.

use axum::Json;

use axum::extract::{Path, Query, State};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::access::Owner;
use crate::agents::{Agents, WorkMatch};
use crate::error::AppError;
use crate::known::{Card, FrontPage, ReadBy, SessionPage, SubjectPage};
use crate::state::AppState;
use crate::store::{passage, render_inline, render_markdown, render_titled};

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
    let found = known.search(&query.q);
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
