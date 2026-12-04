//! What the client knows.

use crate::input::Input;
use crate::lines::{card, laid};
use crate::msg::Page;
use crate::transcript::{Entry, Noted, Tool, Zone, fold, pending};
use console::api::Overview;
use console::protocol::{Annotation, Answer, Event, Reply};
use console::session::{Summary, Waiting};
use ratatui::text::Line;
use std::collections::HashMap;

/// How wide the list of sessions is, borders included.
pub const LIST_WIDTH: u16 = 30;
/// The most lines the input box or a question takes under a conversation.
const BOTTOM_MOST: usize = 12;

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

/// Which pane the keys go to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Focus {
    #[default]
    List,
    Talk,
}

/// One conversation, as far as it has been read.
#[derive(Debug, Default)]
pub struct Talk {
    pub entries: Vec<Entry>,
    /// Messages written and not yet in the conversation.
    pub waiting: Vec<Waiting>,
    /// The byte offset what is held begins at: the cursor for older pages.
    pub from: u64,
    /// The last numbered event held, where a stream opened again resumes.
    pub seen: Option<u64>,
    /// Whether the replay is over and what arrives is happening now.
    pub live: bool,
    /// Whether its stream is being followed.
    pub following: bool,
    pub asking_earlier: bool,
    /// The entries as lines of the pane's width.
    pub lines: Vec<Line<'static>>,
    /// The width `lines` was laid out for, unless they are stale.
    laid_for: Option<(usize, bool)>,
    /// How many lines above the end the pane shows. Zero follows the end.
    pub up: usize,
    /// The options picked so far, by question.
    pub picks: Vec<Vec<usize>>,
    /// Which of the questions asked together is being picked for.
    pub question: usize,
    /// What was typed about each question, beside or in place of a pick.
    pub notes: Vec<String>,
    /// Typing the note on the question being picked for.
    pub noting: bool,
    /// Typing a message while a question waits, in place of answering it.
    pub typing: bool,
}

impl Talk {
    /// The open question to answer next.
    pub fn ask(&self) -> Option<&Tool> {
        pending(&self.entries)
    }

    /// Drop what was picked and noted: the question is answered, or another
    /// has come.
    pub fn forget_answer(&mut self) {
        self.picks.clear();
        self.notes.clear();
        self.question = 0;
        self.noting = false;
    }

    /// How many questions the open ask puts together.
    pub fn asked(&self) -> usize {
        self.ask()
            .and_then(|tool| tool.ask.as_ref())
            .map_or(0, |ask| ask.questions.len())
    }

    fn stale(&mut self) {
        self.laid_for = None;
    }
}

#[derive(Debug)]
pub struct Model {
    /// Ranked, the most recently active first within a rank.
    pub rows: Vec<Row>,
    /// The session the cursor is on, by id: a list that is ranked again keeps
    /// its cursor on the session, not the line.
    pub selected: Option<String>,
    /// Why the last asking failed, until one succeeds.
    pub trouble: Option<String>,
    /// What the last thing done came to, when it failed, until the next key.
    pub said: Option<String>,
    /// Whether the runner has answered at all.
    pub listed: bool,
    /// The moment, in epoch milliseconds, as last told.
    pub now: u64,
    pub focus: Focus,
    /// The conversations read so far, by session id.
    pub talks: HashMap<String, Talk>,
    /// The conversation on screen.
    pub open: Option<String>,
    pub input: Input,
    /// The terminal's size, in columns and rows.
    pub size: (u16, u16),
    pub zone: Zone,
    /// Whether runs of tool calls are drawn call by call.
    pub expanded: bool,
    pub help: bool,
    /// What message ids are made from, with how many have been.
    seed: u64,
    sent: u64,
}

impl Default for Model {
    fn default() -> Self {
        Self::new(Zone::System, 0)
    }
}

impl Model {
    pub fn new(zone: Zone, seed: u64) -> Self {
        Self {
            rows: Vec::new(),
            selected: None,
            trouble: None,
            said: None,
            listed: false,
            now: 0,
            focus: Focus::List,
            talks: HashMap::new(),
            open: None,
            input: Input::default(),
            size: (80, 24),
            zone,
            expanded: false,
            help: false,
            seed,
            sent: 0,
        }
    }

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

    /// The row of the session with this id.
    pub fn row(&self, id: &str) -> Option<&Row> {
        self.rows.iter().find(|row| row.session.id == id)
    }

    /// The conversation on screen.
    pub fn talk(&self) -> Option<&Talk> {
        self.talks.get(self.open.as_ref()?)
    }

    pub fn talk_mut(&mut self) -> Option<&mut Talk> {
        self.talks.get_mut(self.open.as_ref()?)
    }

    /// How many columns the conversation's text has.
    pub fn talk_width(&self) -> usize {
        usize::from(self.size.0.saturating_sub(LIST_WIDTH + 2))
    }

    /// Whether the keys answer a question, as opposed to typing.
    pub fn answering(&self) -> bool {
        self.talk()
            .is_some_and(|talk| !talk.typing && !talk.noting && talk.ask().is_some())
    }

    /// What is under the conversation: the question to answer, else nothing,
    /// and the input box draws itself.
    pub fn card(&self) -> Option<Vec<Line<'static>>> {
        let talk = self.talk()?;
        if talk.typing || talk.noting {
            return None;
        }
        let mut lines = card(
            talk.ask()?,
            &talk.picks,
            &talk.notes,
            talk.question,
            self.talk_width(),
        );
        lines.truncate(BOTTOM_MOST);
        Some(lines)
    }

    /// How many lines the box under the conversation takes.
    pub fn bottom_height(&self) -> usize {
        match self.card() {
            Some(lines) => lines.len(),
            None => self.input.shown(self.talk_width()).0.len().min(BOTTOM_MOST),
        }
    }

    /// How many lines of the conversation fit: the rows less the status line,
    /// the pane's borders, the rule and the box under it.
    pub fn talk_height(&self) -> usize {
        usize::from(self.size.1).saturating_sub(4 + self.bottom_height())
    }

    /// Lay the open conversation out again, where it or the pane has changed.
    pub fn arrange(&mut self) {
        let (width, expanded, zone) = (self.talk_width(), self.expanded, self.zone);
        if let Some(talk) = self.talk_mut()
            && talk.laid_for != Some((width, expanded))
        {
            talk.lines = laid(&talk.entries, &talk.waiting, width, expanded, zone);
            talk.laid_for = Some((width, expanded));
        }
        let height = self.talk_height();
        if let Some(talk) = self.talk_mut() {
            talk.up = talk.up.min(talk.lines.len().saturating_sub(height));
        }
    }

    /// Put a session's conversation on screen. `true` when it was not already.
    pub fn show(&mut self, id: &str) -> bool {
        let changed = self.open.as_deref() != Some(id);
        self.open = Some(id.to_string());
        self.selected = Some(id.to_string());
        self.talks.entry(id.to_string()).or_default();
        changed
    }

    /// One thing a stream said about the session `id`.
    pub fn stream(&mut self, id: &str, said: crate::msg::Streamed) {
        use crate::msg::Streamed;
        let zone = self.zone;
        let talk = self.talks.entry(id.to_string()).or_default();
        match said {
            Streamed::Reset => {
                *talk = Talk {
                    following: true,
                    ..Talk::default()
                };
            }
            Streamed::CaughtUp => talk.live = true,
            Streamed::Closed(_) => talk.following = false,
            Streamed::Event { seq, timed } => {
                if seq.is_some() {
                    talk.seen = seq;
                }
                match &timed.event {
                    // The first is the seed's: where what is held begins.
                    Event::Joined { from, .. } if !talk.live => talk.from = *from,
                    Event::Messages { messages, .. } => talk.waiting = messages.clone(),
                    Event::Answered { .. } | Event::Ask { .. } => {
                        talk.forget_answer();
                    }
                    _ => {}
                }
                fold(&mut talk.entries, *timed, zone);
                if talk.ask().is_none() {
                    talk.typing = false;
                    talk.noting = false;
                }
                talk.stale();
            }
        }
    }

    /// An older page of the conversation `id`, put before what is held.
    pub fn earlier(&mut self, id: &str, page: Page) {
        let zone = self.zone;
        let Some(talk) = self.talks.get_mut(id) else {
            return;
        };
        talk.asking_earlier = false;
        let mut older = Vec::new();
        for timed in page.events {
            fold(&mut older, timed, zone);
        }
        // One divider for a day the page and what is held share.
        let day_of = |entry: Option<&Entry>| match entry {
            Some(Entry::Note {
                kind: Noted::Day,
                text,
                ..
            }) => Some(text.clone()),
            _ => None,
        };
        let last_day = older.iter().rev().find_map(|entry| day_of(Some(entry)));
        if last_day.is_some() && day_of(talk.entries.first()) == last_day {
            talk.entries.remove(0);
        }
        older.append(&mut talk.entries);
        talk.entries = older;
        talk.from = page.from;
        talk.stale();
    }

    /// The id for the next message: a uuid, made from the seed and a count.
    pub fn message_id(&mut self) -> String {
        self.sent += 1;
        // SplitMix64, twice, for the sixteen bytes.
        let mut state = self.seed ^ self.sent.wrapping_mul(0x9E37_79B9_7F4A_7C15);
        let mut next = || {
            state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
            let mut z = state;
            z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
            z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
            z ^ (z >> 31)
        };
        let mut bytes = [0u8; 16];
        bytes[..8].copy_from_slice(&next().to_le_bytes());
        bytes[8..].copy_from_slice(&next().to_le_bytes());
        uuid::Builder::from_random_bytes(bytes)
            .into_uuid()
            .to_string()
    }

    /// The answer the picks and notes so far make. A question with nothing
    /// picked is left out of the answers, as the phone leaves it out; one with
    /// a note and no pick the session still counts as answered.
    pub fn answer(&self) -> Option<Reply> {
        let talk = self.talk()?;
        let ask = talk.ask()?.ask.as_ref()?;
        let mut reply = Reply::default();
        for (at, question) in ask.questions.iter().enumerate() {
            if let Some(note) = talk.notes.get(at).filter(|note| !note.is_empty()) {
                let notes = Some(note.clone());
                reply
                    .annotations
                    .insert(question.question.clone(), Annotation { notes });
            }
            let Some(picked) = talk.picks.get(at).filter(|picked| !picked.is_empty()) else {
                continue;
            };
            let labels: Vec<String> = picked
                .iter()
                .filter_map(|option| question.options.get(*option))
                .map(|option| option.label.clone())
                .collect();
            let answer = match (question.multi_select, labels.as_slice()) {
                (false, [one]) => Answer::One(one.clone()),
                _ => Answer::Many(labels),
            };
            reply.answers.insert(question.question.clone(), answer);
        }
        Some(reply)
    }
}

/// What a session is doing, in a few words.
pub fn doing(row: &Row) -> String {
    let session = &row.session;
    match row.rank {
        Rank::Working => format!("working: {}", session.busy.as_deref().unwrap_or("")),
        Rank::Waiting if session.waiting == 1 => "asking a question".to_string(),
        Rank::Waiting => format!("asking {} questions", session.waiting),
        Rank::Background => format!("idle, {} running in the background", session.background),
        Rank::Idle => "idle".to_string(),
        Rank::Off => "not running".to_string(),
    }
}
