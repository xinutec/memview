//! What the client knows.

use console::api::Overview;
use console::session::Summary;

/// Where a session stands, in the order the list shows them: the phone's
/// order, so the two lists read alike.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Rank {
    Working,
    /// Blocked on a question.
    Waiting,
    /// Idle with a command of its own still running.
    Background,
    Idle,
    /// No process.
    Off,
}

impl Rank {
    fn of(session: &Summary) -> Self {
        if !session.alive {
            Self::Off
        } else if session.busy.is_some() {
            Self::Working
        } else if session.waiting > 0 {
            Self::Waiting
        } else if session.background > 0 {
            Self::Background
        } else {
            Self::Idle
        }
    }
}

/// One session on the list.
#[derive(Debug, Clone)]
pub struct Row {
    pub rank: Rank,
    pub session: Summary,
}

impl Row {
    /// What to call it: its name, else where it runs and the start of its id.
    pub fn title(&self) -> String {
        let session = &self.session;
        match &session.name {
            Some(name) => name.clone(),
            None => {
                let place = session.dir.rsplit('/').find(|part| !part.is_empty());
                let id: String = session.id.chars().take(8).collect();
                format!("{} · {id}", place.unwrap_or(&session.dir))
            }
        }
    }

    /// When anything last happened, in milliseconds: the transcript's, else
    /// when the process started.
    pub fn at(&self) -> u64 {
        self.session.touched.unwrap_or(self.session.started * 1000)
    }
}

#[derive(Debug, Default)]
pub struct Model {
    /// Ranked, the most recently active first within a rank.
    pub rows: Vec<Row>,
    /// The session the cursor is on, by id: a list that is ranked again keeps
    /// its cursor on the session, not the line.
    pub selected: Option<String>,
    /// Why the last asking failed, until one succeeds.
    pub trouble: Option<String>,
    /// Whether the runner has answered at all.
    pub listed: bool,
    /// The moment, in epoch milliseconds, as last told.
    pub now: u64,
}

impl Model {
    /// The runner's sessions, ranked.
    pub fn list(&mut self, overview: Overview) {
        let mut rows: Vec<Row> = overview
            .sessions
            .into_iter()
            .map(|session| Row {
                rank: Rank::of(&session),
                session,
            })
            .collect();
        rows.sort_by(|a, b| a.rank.cmp(&b.rank).then(b.at().cmp(&a.at())));
        self.rows = rows;
        self.listed = true;
        self.trouble = None;
        if self.cursor().is_none() {
            self.selected = self.rows.first().map(|row| row.session.id.clone());
        }
    }

    /// The line the cursor is on.
    pub fn cursor(&self) -> Option<usize> {
        let selected = self.selected.as_ref()?;
        self.rows.iter().position(|row| &row.session.id == selected)
    }

    /// Move the cursor by `lines`, stopping at either end.
    pub fn step(&mut self, lines: isize) -> bool {
        let Some(last) = self.rows.len().checked_sub(1) else {
            return false;
        };
        let from = self.cursor().unwrap_or(0);
        let to = from.saturating_add_signed(lines).min(last);
        let moved = self.cursor() != Some(to);
        self.selected = self.rows.get(to).map(|row| row.session.id.clone());
        moved
    }
}
