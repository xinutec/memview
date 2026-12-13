//! What the client knows.

use crate::completion::{Suggestion, suggest};
use crate::draft::{Draft, difference};
use crate::input::Input;
use crate::lines::{card, laid};
use crate::msg::Page;
use crate::transcript::{Entry, Noted, Tool, Zone, fold, pending};
use crate::usage::bars;
use console::api::Overview;
use console::protocol::{Annotation, Answer, Commands, Event, Reply};
use console::session::{Stands, Summary, Waiting};
use console::usage::Reading;
use ratatui::text::Line;
use std::collections::{BTreeSet, HashMap};

/// How wide the list of sessions is, borders included.
pub const LIST_WIDTH: u16 = 33;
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
    /// What `lines` was laid out for: the width, and calls folded or not.
    laid_for: Option<(usize, bool)>,
    /// What has changed since: entries at the end, or a page before them.
    grown: Option<Grown>,
    /// How many lines above the end the pane shows. Zero follows the end.
    pub up: usize,
    /// The answer being made to the open question.
    pub answer: Answering,
    /// What the session can be told, once it has said.
    pub commands: Option<Commands>,
    /// The message being taken back, until the runner answers.
    pub taking: Option<String>,
}

/// A message said before, brought back into the box.
#[derive(Debug)]
pub struct Recalled {
    /// How many messages back from the newest: zero is the newest.
    pub nth: usize,
    /// What was typed before the first was brought back, for coming back to.
    pub typed: String,
}

/// Where a conversation grew since its lines were laid out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Grown {
    Below,
    Above,
}

/// What the box under a conversation is for while a question waits.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum Writing {
    /// Nothing is typed: the keys pick, allow and refuse.
    #[default]
    Nothing,
    /// The note on the question being picked for.
    Note,
    /// A message to the session, in place of an answer.
    Message,
}

/// An answer to the open question, as far as it has been made. Dropped whole
/// when the question is answered or another comes. `asked` is how many
/// questions the ask puts together.
#[derive(Debug, Default)]
pub struct Answering {
    /// The options picked so far, by question.
    pub picks: Vec<Vec<usize>>,
    /// What was typed about each question, beside or in place of a pick.
    pub notes: Vec<String>,
    /// Which of the questions asked together is being picked for.
    pub question: usize,
    pub writing: Writing,
}

impl Answering {
    /// Go on to the question after this one, where there is one.
    fn next(&mut self, asked: usize) {
        self.question = (self.question + 1).min(asked.saturating_sub(1));
    }

    /// Move among the questions asked together.
    pub fn turn(&mut self, by: isize, asked: usize) {
        let to = self.question.saturating_add_signed(by);
        self.question = to.min(asked.saturating_sub(1));
    }

    /// Pick `option` for the question in hand, or take the pick back. One
    /// that takes a single answer is done with, and the next is in hand.
    pub fn pick(&mut self, option: usize, several: bool, asked: usize) {
        if self.picks.len() <= self.question {
            self.picks.resize(self.question + 1, Vec::new());
        }
        let picked = &mut self.picks[self.question];
        match picked.iter().position(|held| *held == option) {
            Some(held) => {
                picked.remove(held);
            }
            None if several => picked.push(option),
            None => {
                *picked = vec![option];
                self.next(asked);
            }
        }
    }

    /// The note already on the question in hand.
    pub fn noted(&self) -> &str {
        self.notes.get(self.question).map_or("", String::as_str)
    }

    /// Keep `words` as the note on the question in hand, and go on.
    pub fn note(&mut self, words: &str, asked: usize) {
        if self.notes.len() <= self.question {
            self.notes.resize(self.question + 1, String::new());
        }
        self.notes[self.question] = words.trim().to_string();
        self.writing = Writing::Nothing;
        self.next(asked);
    }
}

impl Talk {
    /// The newest message that can still be taken back: written, not read,
    /// and not being taken back already.
    pub fn retractable(&self) -> Option<&Waiting> {
        self.waiting.iter().rev().find(|message| {
            matches!(message.stands, Stands::Held | Stands::Unread)
                && self.taking.as_ref() != Some(&message.id)
        })
    }

    /// The message `id` taken back: gone from under the conversation at once.
    pub fn took_back(&mut self, id: &str) {
        self.waiting.retain(|message| message.id != id);
        self.grown.get_or_insert(Grown::Below);
    }

    /// What the person said here, the newest first.
    pub fn mine(&self) -> Vec<&str> {
        self.entries
            .iter()
            .rev()
            .filter_map(|entry| match entry {
                Entry::Asked { text, .. } | Entry::Shown { text, .. } => Some(text.as_str()),
                _ => None,
            })
            .filter(|text| !text.trim().is_empty())
            .collect()
    }

    /// The open question to answer next.
    pub fn ask(&self) -> Option<&Tool> {
        pending(&self.entries)
    }

    /// How many questions the open ask puts together.
    pub fn asked(&self) -> usize {
        self.ask()
            .and_then(|tool| tool.ask.as_ref())
            .map_or(0, |ask| ask.questions.len())
    }
}

#[derive(Debug)]
pub struct Model {
    /// Ranked, the most recently active first within a rank.
    pub rows: Vec<Row>,
    /// The session the cursor is on, by id: a list that is ranked again keeps
    /// its cursor on the session, not the line.
    pub selected: Option<String>,
    /// How much of the subscription is spent, once any reading has arrived.
    pub usage: Option<Reading>,
    /// What is typed on the list: the rows shown are those whose name holds it.
    pub filter: String,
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
    /// Whether the terminal draws any colour, and not only its sixteen.
    pub rich: bool,
    /// Whether runs of tool calls are drawn call by call.
    pub expanded: bool,
    pub help: bool,
    /// How many times the cursor has moved on the list: what a rest is told
    /// apart by.
    pub moved: u64,
    /// Which of the rows offered for what is typed the cursor is on.
    pub offered: usize,
    /// The message said before that is in the box, while one is.
    pub recalled: Option<Recalled>,
    /// What is written and not sent, by session id, as the runner and the
    /// phone hold it. The box is the open conversation's.
    pub drafts: HashMap<String, Draft>,
    /// The runner's draft cursor: every draft changed up to it has been taken.
    pub drafts_since: u64,
    /// Drafts changed here and not yet sent.
    pub unsent: BTreeSet<String>,
    /// The first row the list shows: kept, so that moving up a long list
    /// scrolls it only once the cursor reaches its top.
    pub list_top: usize,
}

impl Default for Model {
    fn default() -> Self {
        Self::new(Zone::System)
    }
}

impl Model {
    pub fn new(zone: Zone) -> Self {
        Self {
            rows: Vec::new(),
            selected: None,
            usage: None,
            filter: String::new(),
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
            rich: false,
            expanded: false,
            help: false,
            moved: 0,
            offered: 0,
            list_top: 0,
            recalled: None,
            drafts: HashMap::new(),
            drafts_since: 0,
            unsent: BTreeSet::new(),
        }
    }

    /// The runner's sessions, ranked.
    pub fn list(&mut self, overview: Overview) {
        self.usage = overview.usage;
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
            self.step(0);
        }
    }

    /// The rows the list shows: all of them, or with something typed on the
    /// list those whose name holds it, whatever the case.
    pub fn listed(&self) -> Vec<&Row> {
        let wanted = self.filter.to_lowercase();
        self.rows
            .iter()
            .filter(|row| row.title().to_lowercase().contains(&wanted))
            .collect()
    }

    /// The line the cursor is on, among those the list shows.
    pub fn cursor(&self) -> Option<usize> {
        let selected = self.selected.as_ref()?;
        self.listed()
            .iter()
            .position(|row| &row.session.id == selected)
    }

    /// Move the cursor by `lines` among the rows shown, stopping at either
    /// end. A cursor on a row no longer shown goes to the first that is.
    pub fn step(&mut self, lines: isize) -> bool {
        let shown = self.listed();
        let Some(last) = shown.len().checked_sub(1) else {
            return false;
        };
        let to = match self.cursor() {
            Some(from) => from.saturating_add_signed(lines).min(last),
            None => 0,
        };
        let id = shown.get(to).map(|row| row.session.id.clone());
        let moved = self.selected != id;
        self.selected = id;
        self.list_top = self.top();
        moved
    }

    /// How many rows of sessions the list has room for: the rows less the
    /// status line, the pane's borders, the usage bars with their rule where
    /// they fit, and the search where something is typed.
    pub fn list_height(&self) -> usize {
        let mut height = usize::from(self.size.1).saturating_sub(3);
        let over = self.usage.as_ref().map_or(0, |reading| {
            let now = i64::try_from(self.now).unwrap_or(i64::MAX);
            bars(reading, now, self.zone).len()
        });
        if over > 0 && height >= over + 4 {
            height -= over + 1;
        }
        if !self.filter.is_empty() && height >= 2 {
            height -= 1;
        }
        height
    }

    /// The first row the list shows: where it was left, moved only as far as
    /// keeps the cursor on screen.
    pub fn top(&self) -> usize {
        let Some(at) = self.cursor() else {
            return 0;
        };
        let height = self.list_height().max(1);
        self.list_top.min(at).max((at + 1).saturating_sub(height))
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

    /// What is offered for what is typed: nothing while a question is being
    /// answered or noted, or outside a conversation.
    pub fn suggestions(&self) -> Vec<Suggestion> {
        match self.talk() {
            Some(talk)
                if self.focus == Focus::Talk
                    && talk.answer.writing != Writing::Note
                    && !self.answering() =>
            {
                suggest(&self.input.text, talk.commands.as_ref())
            }
            _ => Vec::new(),
        }
    }

    /// How many columns the conversation's text has.
    pub fn talk_width(&self) -> usize {
        usize::from(self.size.0.saturating_sub(LIST_WIDTH + 2))
    }

    /// Whether the keys answer a question, as opposed to typing.
    pub fn answering(&self) -> bool {
        self.talk()
            .is_some_and(|talk| talk.answer.writing == Writing::Nothing && talk.ask().is_some())
    }

    /// What is under the conversation: the question to answer, else nothing,
    /// and the input box draws itself.
    pub fn card(&self) -> Option<Vec<Line<'static>>> {
        let talk = self.talk()?;
        if talk.answer.writing != Writing::Nothing {
            return None;
        }
        let mut lines = card(talk.ask()?, &talk.answer, self.talk_width());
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
    /// Before drawing and before scrolling, not after each message: a stream
    /// replaying a conversation says hundreds of things between two drawings.
    pub fn arrange(&mut self) {
        let (width, expanded, zone) = (self.talk_width(), self.expanded, self.zone);
        if let Some(talk) = self.talk_mut()
            && (talk.grown.is_some() || talk.laid_for != Some((width, expanded)))
        {
            let before = talk.lines.len();
            talk.lines = laid(&talk.entries, &talk.waiting, width, expanded, zone);
            talk.laid_for = Some((width, expanded));
            // Somebody reading back keeps their place while more is said
            // under it: the pane is as many lines further from the end.
            if talk.grown.take() == Some(Grown::Below) && talk.up > 0 {
                talk.up += talk.lines.len().saturating_sub(before);
            }
        }
        let height = self.talk_height();
        if let Some(talk) = self.talk_mut() {
            talk.up = talk.up.min(talk.lines.len().saturating_sub(height));
        }
    }

    /// Put a session's conversation on screen. `true` when it was not already.
    pub fn show(&mut self, id: &str) -> bool {
        let changed = self.open.as_deref() != Some(id);
        if changed {
            self.recalled = None;
        }
        self.open = Some(id.to_string());
        if changed {
            self.load_draft();
        }
        self.selected = Some(id.to_string());
        self.talks.entry(id.to_string()).or_default();
        changed
    }

    /// Whether the box holds a note on a question rather than a message: that
    /// is no draft.
    fn noting(&self) -> bool {
        self.talk()
            .is_some_and(|talk| talk.answer.writing == Writing::Note)
    }

    /// The box into the open conversation's draft, where it differs.
    pub fn keep_draft(&mut self) {
        let Some(id) = self.open.clone() else {
            return;
        };
        if self.noting() {
            return;
        }
        if self
            .drafts
            .entry(id.clone())
            .or_default()
            .write(&self.input.text)
        {
            self.unsent.insert(id);
        }
    }

    /// The open conversation's draft into the box, the cursor at its end.
    pub fn load_draft(&mut self) {
        let text = self
            .open
            .as_ref()
            .and_then(|id| self.drafts.get(id))
            .map(Draft::text)
            .unwrap_or_default();
        self.input = Input::default();
        self.input.insert_str(&text);
    }

    /// Drafts the runner sent, merged with what is here. The box follows the
    /// open conversation's, its cursor kept on the words it was among.
    pub fn drafted(&mut self, documents: Vec<console::drafts::DraftDoc>, checkpoint: u64) {
        for doc in documents {
            if let Some(update) = console::drafts::from_base64(&doc.update) {
                self.drafts.entry(doc.ulid).or_default().merge(&update);
            }
        }
        self.drafts_since = self.drafts_since.max(checkpoint);
        let Some(id) = self.open.clone() else {
            return;
        };
        if self.noting() {
            return;
        }
        let now = self.drafts.get(&id).map(Draft::text).unwrap_or_default();
        if now == self.input.text {
            return;
        }
        let (at, removed, added) = difference(&self.input.text, &now);
        let cursor = self.input.at;
        // Into an empty box, as on opening: the cursor after the words.
        self.input.at = if self.input.text.is_empty() {
            now.len()
        } else if cursor <= at {
            cursor
        } else if cursor >= at + removed {
            cursor - removed + added.len()
        } else {
            at + added.len()
        };
        self.input.text = now;
    }

    /// The drafts to send, each a session and its whole document; no longer
    /// unsent until a round fails.
    pub fn unsent_drafts(&mut self) -> Vec<(String, Vec<u8>)> {
        std::mem::take(&mut self.unsent)
            .into_iter()
            .filter_map(|id| {
                let state = self.drafts.get(&id)?.state();
                Some((id, state))
            })
            .collect()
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
                    commands: talk.commands.take(),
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
                        talk.answer = Answering::default();
                    }
                    _ => {}
                }
                fold(&mut talk.entries, *timed, zone);
                if talk.ask().is_none() {
                    talk.answer.writing = Writing::Nothing;
                }
                talk.grown.get_or_insert(Grown::Below);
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
        talk.grown = Some(Grown::Above);
    }

    /// The answer the picks and notes so far make. A question with nothing
    /// picked is left out of the answers, as the phone leaves it out; one with
    /// a note and no pick the session still counts as answered.
    pub fn answer(&self) -> Option<Reply> {
        let talk = self.talk()?;
        let ask = talk.ask()?.ask.as_ref()?;
        let mut reply = Reply::default();
        for (at, question) in ask.questions.iter().enumerate() {
            if let Some(note) = talk.answer.notes.get(at).filter(|note| !note.is_empty()) {
                let notes = Some(note.clone());
                reply
                    .annotations
                    .insert(question.question.clone(), Annotation { notes });
            }
            let picked = talk.answer.picks.get(at);
            let Some(picked) = picked.filter(|picked| !picked.is_empty()) else {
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

/// What to call a model, given the id the CLI reports: `claude-opus-5-5[1m]` is
/// *Opus 5.5*. A `claude-` prefix or none, hyphens for dots, a build date on the
/// end, a bracketed variant. An id not recognised is returned as it is: the id
/// is at least true.
pub fn model_name(id: &str) -> String {
    if Family::of(id).is_none() {
        return id.to_string();
    }
    let bare = id.find('[').map_or(id, |at| &id[..at]);
    let mut parts: Vec<&str> = bare
        .strip_prefix("claude-")
        .unwrap_or(bare)
        .split('-')
        .collect();
    let family = parts.remove(0);
    // A build date is not part of the name anybody says out loud.
    if parts
        .last()
        .is_some_and(|last| last.len() == 8 && last.bytes().all(|b| b.is_ascii_digit()))
    {
        parts.pop();
    }
    let mut named = family.to_string();
    if let Some(first) = named.get_mut(..1) {
        first.make_ascii_uppercase();
    }
    if parts.is_empty() {
        named
    } else {
        format!("{named} {}", parts.join("."))
    }
}

/// A model's family, as the CLI's id names it: what the list shows of a
/// session's model, the version left to the conversation's title.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Family {
    Haiku,
    Sonnet,
    Opus,
    Fable,
}

impl Family {
    /// Smallest first, as the help lists them.
    pub const ALL: [Family; 4] = [Family::Haiku, Family::Sonnet, Family::Opus, Family::Fable];

    /// The family an id names — `claude-opus-5-5[1m]` is Opus — by serde's own
    /// reading of its first word. None for an id not recognised.
    pub fn of(id: &str) -> Option<Family> {
        let bare = id.find('[').map_or(id, |at| &id[..at]);
        let first = bare
            .strip_prefix("claude-")
            .unwrap_or(bare)
            .split('-')
            .next()?;
        let named = serde::de::value::StrDeserializer::<serde::de::value::Error>::new(first);
        serde::Deserialize::deserialize(named).ok()
    }

    /// Two columns wide in any terminal: emoji drawn as emoji by default, with
    /// no variation selector to be honoured or not.
    pub fn icon(self) -> &'static str {
        match self {
            Family::Haiku => "🌸",
            Family::Sonnet => "📜",
            Family::Opus => "🎻",
            Family::Fable => "🦊",
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Family::Haiku => "haiku",
            Family::Sonnet => "sonnet",
            Family::Opus => "opus",
            Family::Fable => "fable",
        }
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
