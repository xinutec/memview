//! What is known, arranged for a person to look through: every memory under the
//! subject it is about, with who reads it and what it is linked to.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::Path;

use anyhow::{Context, Result};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::agents::{Agent, Agents};
use crate::config::Config;
use crate::couse::{CoUse, Usage};
use crate::store::{Beside, Corpus, MemoryDoc, SearchResult, render_inline};

/// What each memory is about: a record a session keeps beside the corpus, since a
/// memory's own file is its author's to change. What it does not name is placed by
/// [`place`].
#[derive(Debug, Default, Deserialize)]
pub struct Record {
    #[serde(default)]
    pub subjects: BTreeMap<String, Subject>,
    /// Memory name to subject.
    #[serde(default)]
    pub memories: BTreeMap<String, String>,
    /// Memory name to title, where the words of its name make a poor one.
    #[serde(default)]
    pub titles: BTreeMap<String, String>,
    /// Memory name to its description in plain words.
    #[serde(default)]
    pub plain: BTreeMap<String, Plain>,
}

/// A memory's description put plainly for the user, where its author wrote it for
/// other sessions.
#[derive(Debug, Deserialize)]
pub struct Plain {
    /// The description it was written from, as [`digest`] has it. One that changed
    /// since speaks for itself again: the sentence may no longer be true.
    pub of: String,
    pub says: String,
}

/// The first 12 hex digits of a description's SHA-256.
fn digest(description: &str) -> String {
    hex::encode(Sha256::digest(description))[..12].to_string()
}

#[derive(Debug, Default, Clone, Deserialize)]
pub struct Subject {
    /// `project`, `work` (how we work), `tools` (how they behave) or `you`.
    #[serde(default)]
    pub kind: String,
    /// One line on what it holds.
    #[serde(default)]
    pub about: String,
    /// What the names of its memories call it, longest first. A title leaves these
    /// out, as the subject stands beside it: for a project, whose name is no part of
    /// what the title says.
    #[serde(default)]
    pub called: Vec<String>,
}

/// One memory, as a list shows it.
#[derive(Debug, Clone, Serialize)]
pub struct Card {
    pub name: String,
    /// Its name in words.
    pub title: String,
    /// Inline HTML: in plain words where the record has them.
    pub description: String,
    pub subject: String,
    /// user | feedback | project | reference.
    pub mtype: String,
    /// One read is one session opening it on one day, its sweeps left out.
    pub reads: usize,
    pub created: Option<DateTime<Utc>>,
}

/// How often one session read something.
#[derive(Debug, Clone, Serialize)]
pub struct ReadBy {
    pub session: String,
    pub reads: usize,
}

/// A subject as the map shows it.
#[derive(Debug, Clone, Serialize)]
pub struct SubjectDot {
    pub name: String,
    pub kind: String,
    pub about: String,
    pub memories: usize,
}

/// Two subjects whose memories link each other, at least [`FEWEST`] times.
#[derive(Debug, Clone, Serialize)]
pub struct Tie {
    pub a: String,
    pub b: String,
    pub links: usize,
    /// Whether it is the closest either of the two has: what the map draws.
    pub closest: bool,
}

/// Everything, on one page.
#[derive(Debug, Serialize)]
pub struct FrontPage {
    pub memories: usize,
    /// Biggest first.
    pub subjects: Vec<SubjectDot>,
    pub ties: Vec<Tie>,
    /// Who reads most, first.
    pub readers: Vec<ReadBy>,
    /// The newest memories, newest first.
    pub latest: Vec<Card>,
    /// When the reads were counted, or empty when they never were.
    pub counted: String,
}

#[derive(Debug, Serialize)]
pub struct SubjectPage {
    pub name: String,
    pub kind: String,
    pub about: String,
    /// Most read first.
    pub memories: Vec<Card>,
    /// The subjects its memories are linked with, most links first.
    pub near: Vec<Near>,
    pub readers: Vec<ReadBy>,
}

#[derive(Debug, Serialize)]
pub struct Near {
    pub subject: String,
    pub links: usize,
}

/// One session: what it reads.
#[derive(Debug, Serialize)]
pub struct SessionPage {
    pub name: String,
    /// The projects it changes files in, most days first, lately counting most.
    pub works_in: Vec<String>,
    /// When it last did anything.
    pub last: String,
    /// What it has read, each with the session's own reads, most first.
    pub memories: Vec<Card>,
}

/// One memory with what surrounds it; the text is rendered by the route.
#[derive(Debug)]
pub struct Page<'a> {
    pub card: Card,
    pub doc: &'a MemoryDoc,
    pub readers: Vec<ReadBy>,
    /// What it links and what links it, most read first.
    pub near: Vec<Card>,
    /// The session that wrote it, when it is still known by a name.
    pub written_by: Option<String>,
}

/// Fewer links than this between two subjects say nothing.
const FEWEST: usize = 3;

/// How many of the newest memories the front page lists.
const LATEST: usize = 6;

/// How many projects a session is said to work in.
const PROJECTS: usize = 3;

pub struct Known {
    pub corpus: Corpus,
    /// How much each memory is used, for ranking a search.
    usage: BTreeMap<String, Usage>,
    record: Record,
    /// Every memory's subject.
    subject: BTreeMap<String, String>,
    title: BTreeMap<String, String>,
    /// Every memory's links, in both directions.
    links: BTreeMap<String, BTreeSet<String>>,
    readers: BTreeMap<String, BTreeMap<String, usize>>,
    /// Session id to the name it goes by.
    sessions: BTreeMap<String, String>,
    /// By name, where each session works and when it last did.
    workers: BTreeMap<String, (Vec<String>, String)>,
    counted: String,
}

impl Known {
    /// The files beside the corpus that this is built from.
    pub fn mined(cfg: &Config) -> impl Iterator<Item = &String> {
        [&cfg.agents_file, &cfg.subjects_file, &cfg.couse_file]
            .into_iter()
            .flatten()
    }

    /// From the files the configuration names. Only the corpus has to be there.
    pub fn load(cfg: &Config) -> Result<Self> {
        let record = match cfg.subjects_file.as_ref().map(std::fs::read_to_string) {
            None => Record::default(),
            // Not written yet: the pages go by the memories' types.
            Some(Err(error)) if error.kind() == std::io::ErrorKind::NotFound => Record::default(),
            Some(text) => serde_json::from_str(&text?).context("the record of subjects")?,
        };
        let roster = cfg
            .agents_file
            .as_ref()
            .and_then(|path| Agents::load(Path::new(path)))
            .unwrap_or_default();
        let usage = cfg
            .couse_file
            .as_ref()
            .and_then(|path| CoUse::load(Path::new(path)))
            .map(|couse| couse.usage)
            .unwrap_or_default();
        Ok(Self::new(
            Corpus::load(&cfg.memory_dir)?,
            &roster,
            record,
            usage,
        ))
    }

    pub fn new(
        corpus: Corpus,
        roster: &Agents,
        record: Record,
        usage: BTreeMap<String, Usage>,
    ) -> Self {
        let mut links: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
        for (name, doc) in &corpus.docs {
            for link in &doc.links {
                if link.target != *name && corpus.docs.contains_key(&link.target) {
                    let mut tie = |a: &str, b: &str| {
                        links
                            .entry(a.to_string())
                            .or_default()
                            .insert(b.to_string());
                    };
                    tie(name, &link.target);
                    tie(&link.target, name);
                }
            }
        }
        let subject: BTreeMap<String, String> = corpus
            .docs
            .values()
            .map(|doc| {
                let name = &doc.meta.name;
                let subject = record
                    .memories
                    .get(name)
                    .cloned()
                    .or_else(|| place(name, &links, &record.memories))
                    .unwrap_or_else(|| doc.meta.mtype.clone());
                (name.clone(), subject)
            })
            .collect();
        let spelling = spellings(&corpus);
        let title = subject
            .iter()
            .map(|(name, of)| {
                let called = record
                    .subjects
                    .get(of)
                    .map_or(&[][..], |s| s.called.as_slice());
                let title = record.titles.get(name).cloned();
                (
                    name.clone(),
                    title.unwrap_or_else(|| titled(name, called, &spelling)),
                )
            })
            .collect();
        let mut readers: BTreeMap<String, BTreeMap<String, usize>> = BTreeMap::new();
        let mut sessions = BTreeMap::new();
        let mut workers = BTreeMap::new();
        for agent in &roster.agents {
            workers.insert(agent.name.clone(), (works_in(agent), agent.last.clone()));
            for (memory, days) in &agent.opened {
                readers
                    .entry(memory.clone())
                    .or_default()
                    .insert(agent.name.clone(), *days);
            }
            for id in agent.sessions.iter().filter(|id| **id != agent.name) {
                sessions.insert(id.clone(), agent.name.clone());
            }
        }
        Self {
            usage,
            record,
            subject,
            title,
            links,
            readers,
            sessions,
            workers,
            counted: roster.generated.clone(),
            corpus,
        }
    }

    /// How often a memory was read, by every session together.
    pub fn reads(&self, name: &str) -> usize {
        self.readers.get(name).map_or(0, |by| by.values().sum())
    }

    pub fn card(&self, doc: &MemoryDoc) -> Card {
        let name = doc.meta.name.clone();
        Card {
            title: self.title.get(&name).cloned().unwrap_or_default(),
            description: render_inline(self.plain(doc).unwrap_or(&doc.meta.description)),
            subject: self.subject.get(&name).cloned().unwrap_or_default(),
            mtype: doc.meta.mtype.clone(),
            reads: self.reads(&name),
            created: doc.meta.created,
            name,
        }
    }

    pub fn overview(&self) -> FrontPage {
        let mut sizes: BTreeMap<&str, usize> = BTreeMap::new();
        for of in self.subject.values() {
            *sizes.entry(of).or_default() += 1;
        }
        let mut subjects: Vec<SubjectDot> = sizes
            .into_iter()
            .map(|(name, memories)| {
                let Subject { kind, about, .. } = self.about(name);
                SubjectDot {
                    name: name.to_string(),
                    kind,
                    about,
                    memories,
                }
            })
            .collect();
        subjects.sort_by_key(|s| (std::cmp::Reverse(s.memories), s.name.clone()));
        let mut dated: Vec<&MemoryDoc> = self
            .corpus
            .docs
            .values()
            .filter(|doc| doc.meta.created.is_some())
            .collect();
        dated.sort_by_key(|doc| std::cmp::Reverse(doc.meta.created));
        FrontPage {
            memories: self.subject.len(),
            subjects,
            ties: self.ties(),
            readers: self.read_by(self.subject.keys()),
            latest: dated
                .iter()
                .take(LATEST)
                .map(|doc| self.card(doc))
                .collect(),
            counted: self.counted.clone(),
        }
    }

    pub fn subject(&self, name: &str) -> Option<SubjectPage> {
        let members: Vec<&String> = self
            .subject
            .iter()
            .filter(|(_, of)| *of == name)
            .map(|(memory, _)| memory)
            .collect();
        if members.is_empty() {
            return None;
        }
        let Subject { kind, about, .. } = self.about(name);
        let mut near: BTreeMap<&str, usize> = BTreeMap::new();
        for other in members.iter().flat_map(|m| self.links.get(*m)).flatten() {
            if let Some(of) = self.subject.get(other).filter(|of| *of != name) {
                *near.entry(of).or_default() += 1;
            }
        }
        let mut near: Vec<Near> = near
            .into_iter()
            .map(|(subject, links)| Near {
                subject: subject.to_string(),
                links,
            })
            .collect();
        near.sort_by_key(|n| (std::cmp::Reverse(n.links), n.subject.clone()));
        Some(SubjectPage {
            name: name.to_string(),
            kind,
            about,
            memories: self.cards(members.iter().copied()),
            near,
            readers: self.read_by(members.iter().copied()),
        })
    }

    pub fn session(&self, name: &str) -> Option<SessionPage> {
        let (works_in, last) = self.workers.get(name)?.clone();
        let mut memories: Vec<Card> = self
            .readers
            .iter()
            .filter_map(|(memory, by)| {
                let reads = *by.get(name)?;
                let card = self.card(self.corpus.get(memory)?);
                Some(Card { reads, ..card })
            })
            .collect();
        most_read_first(&mut memories);
        Some(SessionPage {
            name: name.to_string(),
            works_in,
            last,
            memories,
        })
    }

    pub fn memory(&self, name: &str) -> Option<Page<'_>> {
        let doc = self.corpus.get(name)?;
        let of = [name.to_string()];
        Some(Page {
            card: self.card(doc),
            readers: self.read_by(of.iter()),
            near: self.cards(self.links.get(name).into_iter().flatten()),
            written_by: doc
                .origin_session
                .as_ref()
                .and_then(|id| self.sessions.get(id).cloned()),
            doc,
        })
    }

    /// The memories that have these words, in their text or as their cards put it.
    pub fn search(&self, query: &str) -> SearchResult<'_> {
        self.corpus.search(query, |name| Beside {
            title: self.title(name).unwrap_or_default(),
            plain: self
                .corpus
                .get(name)
                .and_then(|doc| self.plain(doc))
                .unwrap_or_default(),
            usage: self.usage.get(name),
        })
    }

    /// A memory's description in plain words, if the record has them for what it
    /// says now.
    pub fn plain(&self, doc: &MemoryDoc) -> Option<&str> {
        let plain = self.record.plain.get(&doc.meta.name)?;
        (plain.of == digest(&doc.meta.description)).then_some(plain.says.as_str())
    }

    /// A memory's name in words.
    pub fn title(&self, name: &str) -> Option<&str> {
        self.title.get(name).map(String::as_str)
    }

    fn about(&self, subject: &str) -> Subject {
        self.record
            .subjects
            .get(subject)
            .cloned()
            .unwrap_or_default()
    }

    /// These memories as a list: most read first.
    fn cards<'a>(&self, names: impl Iterator<Item = &'a String>) -> Vec<Card> {
        let mut cards: Vec<Card> = names
            .filter_map(|name| self.corpus.get(name))
            .map(|doc| self.card(doc))
            .collect();
        most_read_first(&mut cards);
        cards
    }

    /// Who reads these memories, most first.
    fn read_by<'a>(&self, names: impl Iterator<Item = &'a String>) -> Vec<ReadBy> {
        let mut by: BTreeMap<&str, usize> = BTreeMap::new();
        for (session, reads) in names.filter_map(|name| self.readers.get(name)).flatten() {
            *by.entry(session).or_default() += reads;
        }
        let mut out: Vec<ReadBy> = by
            .into_iter()
            .map(|(session, reads)| ReadBy {
                session: session.to_string(),
                reads,
            })
            .collect();
        out.sort_by_key(|r| (std::cmp::Reverse(r.reads), r.session.clone()));
        out
    }

    /// The subjects that link each other. How close two are is their links, by how
    /// much oftener they link than their sizes explain: a big subject links
    /// everything a little, so the count alone would tie all of them to it, and the
    /// ratio alone is moved by three links between two small ones.
    fn ties(&self) -> Vec<Tie> {
        let mut between: BTreeMap<(&str, &str), usize> = BTreeMap::new();
        let mut of: BTreeMap<&str, usize> = BTreeMap::new();
        for (name, others) in &self.links {
            for other in others.iter().filter(|other| *other > name) {
                let (a, b) = (self.subject[name].as_str(), self.subject[other].as_str());
                if a != b {
                    *between.entry((a.min(b), a.max(b))).or_default() += 1;
                    *of.entry(a).or_default() += 1;
                    *of.entry(b).or_default() += 1;
                }
            }
        }
        let all: usize = between.values().sum();
        let close = |(a, b): (&str, &str), links: usize| {
            let chance = (of[a] * of[b]) as f64 / (2 * all) as f64;
            links as f64 * (links as f64 / chance).ln()
        };
        between.retain(|_, links| *links >= FEWEST);
        let mut closest: BTreeMap<&str, (f64, (&str, &str))> = BTreeMap::new();
        for (&pair, &links) in &between {
            let close = close(pair, links);
            for one in [pair.0, pair.1] {
                let best = closest.entry(one).or_insert((close, pair));
                if close > best.0 {
                    *best = (close, pair);
                }
            }
        }
        let drawn: BTreeSet<(&str, &str)> = closest.into_values().map(|(_, pair)| pair).collect();
        between
            .into_iter()
            .map(|(pair, links)| Tie {
                a: pair.0.to_string(),
                b: pair.1.to_string(),
                links,
                closest: drawn.contains(&pair),
            })
            .collect()
    }
}

fn most_read_first(cards: &mut [Card]) {
    cards.sort_by_key(|card| (std::cmp::Reverse(card.reads), card.name.clone()));
}

/// The projects a session works in: where it changes files at least a fifth as often
/// as where it does most. Not the files that lie beside the projects.
fn works_in(agent: &Agent) -> Vec<String> {
    let mut projects: Vec<(&String, &f64)> = agent
        .recent_writes
        .iter()
        .filter(|(project, _)| !project.contains(['.', '*', '?', '[']))
        .collect();
    projects.sort_by(|a, b| b.1.total_cmp(a.1));
    let least = projects.first().map_or(0.0, |(_, most)| *most / 5.0);
    projects
        .into_iter()
        .take(PROJECTS)
        .filter(|(_, days)| **days >= least)
        .map(|(project, _)| project.clone())
        .collect()
}

/// The words of a memory's name, without the type it opens with.
fn words(name: &str) -> Vec<&str> {
    let bare = name
        .split_once('_')
        .filter(|(prefix, _)| crate::store::MEMORY_TYPES.contains(prefix))
        .map_or(name, |(_, rest)| rest);
    bare.split('_').collect()
}

/// The subject of a memory the record does not name: the one its links have and
/// the memories named like it, half each. A memory linked from everywhere counts
/// for less. Of the ones the record names, each hidden in turn, seven in ten land
/// where it has them.
fn place(
    name: &str,
    links: &BTreeMap<String, BTreeSet<String>>,
    sorted: &BTreeMap<String, String>,
) -> Option<String> {
    let first = words(name)[0];
    let linked = links.get(name).into_iter().flatten().filter_map(|other| {
        let weight = 1.0 / (links.get(other).map_or(1, BTreeSet::len) as f64).sqrt();
        Some((sorted.get(other)?, weight))
    });
    let namesakes = sorted
        .iter()
        .filter(|(other, _)| other.as_str() != name && words(other)[0] == first)
        .map(|(_, subject)| (subject, 1.0));
    let mut votes: BTreeMap<&str, f64> = BTreeMap::new();
    for side in [linked.collect::<Vec<_>>(), namesakes.collect()] {
        let all: f64 = side.iter().map(|(_, weight)| weight).sum();
        for (subject, weight) in side {
            *votes.entry(subject).or_default() += weight / all;
        }
    }
    votes
        .into_iter()
        .max_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(subject, _)| subject.to_string())
}

/// How the corpus spells each word a name uses: `webkit` is `WebKit` and `dont` is
/// `don't`. Counted in running text, as a path or an address spells its own way,
/// and by half of the uses, so that a sentence it opens does not decide.
fn spellings(corpus: &Corpus) -> HashMap<String, String> {
    let mut seen: HashMap<String, HashMap<&str, usize>> = corpus
        .docs
        .keys()
        .flat_map(|name| words(name))
        .map(|word| (word.to_string(), HashMap::new()))
        .collect();
    for doc in corpus.docs.values() {
        for text in [&doc.meta.description, &doc.body] {
            for word in text.split_whitespace() {
                let word = word.trim_matches(|c: char| !c.is_alphanumeric());
                if !word
                    .chars()
                    .all(|c| c.is_alphanumeric() || QUOTES.contains(&c))
                {
                    continue;
                }
                // Most words are in small letters already, and there are a million.
                let small = word.bytes().all(|b| b.is_ascii_lowercase());
                let spelled = if small {
                    seen.get_mut(word)
                } else {
                    seen.get_mut(&word.to_lowercase().replace(QUOTES, ""))
                };
                if let Some(spelled) = spelled {
                    *spelled.entry(word).or_default() += 1;
                }
            }
        }
    }
    seen.into_iter()
        .filter_map(|(word, spelled)| {
            let all: usize = spelled.values().sum();
            let (best, _) = spelled.into_iter().find(|(_, n)| *n > 1 && n * 2 > all)?;
            Some((word, best.to_string()))
        })
        .collect()
}

const QUOTES: [char; 2] = ['\'', '’'];

/// A memory's name as a title: its words as the corpus spells them, without what
/// its subject is called, unless nothing would be left.
fn titled(name: &str, called: &[String], spelling: &HashMap<String, String>) -> String {
    let all = words(name);
    let own = called
        .iter()
        .map(|c| c.split([' ', '-']).collect::<Vec<_>>())
        .find(|c| all.starts_with(c))
        .map(|c| &all[c.len()..])
        .filter(|rest| !rest.is_empty())
        .unwrap_or(&all);
    let spelled: Vec<&str> = own
        .iter()
        .map(|word| spelling.get(*word).map_or(*word, String::as_str))
        .collect();
    let text = spelled.join(" ");
    // `iOS` opens a title as it is.
    let small = !spelled[0].contains(char::is_uppercase);
    let mut chars = text.chars();
    match chars.next() {
        Some(first) if small => first.to_uppercase().chain(chars).collect(),
        _ => text,
    }
}
