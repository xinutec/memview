//! The memory corpus: markdown with YAML frontmatter and `[[name]]` links, plus
//! the MEMORY.md index. Loaded fresh on every request; small, and written live.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use anyhow::{Context, Result};
use chrono::{DateTime, Utc};
use comrak::nodes::{NodeLink, NodeValue};
use comrak::{Arena, Options, format_html, parse_document};
use serde::Deserialize;

use crate::couse::Usage;
use crate::rank;

#[derive(Debug, Deserialize, Default)]
struct FrontmatterMeta {
    #[serde(rename = "type")]
    mtype: Option<String>,
    /// The session that wrote this memory. Camel-case on disk, so it is renamed.
    #[serde(rename = "originSessionId")]
    origin_session: Option<String>,
    /// When the memory itself says it last changed — not the file's mtime, which
    /// records a touch and is wrong by days (#1219).
    modified: Option<String>,
    /// When the memory was first written, from the transcripts — never an mtime.
    created: Option<String>,
    /// A misplaced `role`, captured only so it can be reported.
    role: Option<String>,
}

#[derive(Debug, Deserialize, Default)]
struct Frontmatter {
    description: Option<String>,
    /// The memory's own line in the index. See [`MemoryMeta::teaser`].
    teaser: Option<String>,
    /// `tripwire` or `pointer`, declared by the author. See [`MemoryMeta::role`].
    role: Option<String>,
    #[serde(default)]
    metadata: Option<FrontmatterMeta>,
}

#[derive(Debug, Clone)]
pub struct MemoryMeta {
    /// Canonical id = filename stem; frontmatter `name` normally matches.
    pub name: String,
    /// The frontmatter description, as markdown: ranking tokenises it and linting
    /// measures it. A page renders it ([`crate::known::Card`]).
    pub description: String,
    /// This memory's line in the index — short, unlike `description`. Absent means
    /// it gets no line.
    pub teaser: Option<String>,
    /// What the index line is for — `tripwire` or `pointer`. Absent is unexamined,
    /// never safe to demote.
    pub role: Option<String>,
    /// Whether a `role:` was written under `metadata:`, where nothing reads it —
    /// reported, not honoured.
    pub misplaced_role: bool,
    /// user | feedback | project | reference (from metadata.type, falling
    /// back to the filename prefix).
    pub mtype: String,
    pub modified: Option<DateTime<Utc>>,
    /// When it was first written, if a transcript still said so when
    /// `memory-dated` ran. See [`FrontmatterMeta::created`].
    pub created: Option<DateTime<Utc>>,
}

#[derive(Debug)]
pub struct MemoryDoc {
    pub meta: MemoryMeta,
    /// Markdown body (frontmatter stripped).
    pub body: String,
    /// This memory's outgoing wikilinks, parsed once at load.
    pub links: Vec<Wikilink>,
    /// The file exactly as written, so linting can see what the frontmatter SAYS.
    pub raw: String,
    /// Why the frontmatter did not parse, when it did not. `Some` means every field
    /// below is a DEFAULT rather than what the file says.
    pub frontmatter_error: Option<String>,
    /// The session that wrote this memory.
    pub origin_session: Option<String>,
}

pub struct Corpus {
    pub docs: BTreeMap<String, MemoryDoc>,
    /// Raw markdown of MEMORY.md (None if absent).
    pub index_md: Option<String>,
}

/// Split "---\n<yaml>\n---\n<body>". Files without frontmatter are all body.
fn split_frontmatter(text: &str) -> (Option<&str>, &str) {
    let Some(rest) = text.strip_prefix("---\n") else {
        return (None, text);
    };
    match rest.find("\n---") {
        Some(end) => {
            let yaml = &rest[..end];
            let after = &rest[end + 4..];
            (Some(yaml), after.strip_prefix('\n').unwrap_or(after))
        }
        None => (None, text),
    }
}

impl Corpus {
    pub fn load(dir: impl AsRef<Path>) -> Result<Self> {
        let dir = dir.as_ref();
        let mut docs = BTreeMap::new();
        let mut index_md = None;
        let entries = std::fs::read_dir(dir)
            .with_context(|| format!("reading memory dir {}", dir.display()))?;
        for entry in entries {
            let entry = entry?;
            let path = entry.path();
            let Some(fname) = path.file_name().and_then(|n| n.to_str()) else {
                continue;
            };
            if !fname.ends_with(".md") {
                continue;
            }
            let text = std::fs::read_to_string(&path)
                .with_context(|| format!("reading {}", path.display()))?;
            if fname == "MEMORY.md" {
                index_md = Some(text);
                continue;
            }
            let name = fname.trim_end_matches(".md").to_string();
            let (yaml, body) = split_frontmatter(&text);
            // A parse failure must not read as absent fields: keep the default, and
            // carry the error for the linter to name.
            let mut frontmatter_error = None;
            let fm: Frontmatter = match yaml {
                Some(y) => serde_yaml::from_str(y).unwrap_or_else(|e| {
                    frontmatter_error = Some(e.to_string());
                    Frontmatter::default()
                }),
                None => Frontmatter::default(),
            };
            let meta = fm.metadata.unwrap_or_default();
            // Before `meta` is consumed below.
            let misplaced = meta.role.as_deref().is_some_and(|r| !r.trim().is_empty());
            let mtype = meta
                .mtype
                .unwrap_or_else(|| name.split('_').next().unwrap_or("other").to_string());
            // An empty value is absent: an origin that resolves to nothing renders as an
            // agent that never was.
            let origin_session = meta.origin_session.filter(|s| !s.trim().is_empty());
            // The stamp the memory keeps, falling back to mtime only when it has none —
            // which `memory-lint` reports as an error.
            let modified = meta
                .modified
                .as_deref()
                .and_then(|stamp| DateTime::parse_from_rfc3339(stamp).ok())
                .map(|stamp| stamp.with_timezone(&Utc))
                .or_else(|| {
                    entry
                        .metadata()
                        .ok()
                        .and_then(|m| m.modified().ok())
                        .map(DateTime::<Utc>::from)
                });
            // No mtime fallback here: an mtime is the last touch, a different fact from a
            // creation date, and a wrong date that looks present is worse than an absent one.
            let created = meta
                .created
                .as_deref()
                .and_then(|stamp| DateTime::parse_from_rfc3339(stamp).ok())
                .map(|stamp| stamp.with_timezone(&Utc));
            // Canonical id is the filename stem; a frontmatter mismatch should not hide a file.
            docs.insert(
                name.clone(),
                MemoryDoc {
                    meta: MemoryMeta {
                        name,
                        description: fm.description.unwrap_or_default(),
                        teaser: fm
                            .teaser
                            .map(|t| t.trim().to_string())
                            .filter(|t| !t.is_empty()),
                        role: fm
                            .role
                            .map(|r| r.trim().to_lowercase())
                            .filter(|r| !r.is_empty()),
                        misplaced_role: misplaced,
                        mtype,
                        modified,
                        created,
                    },
                    links: wikilinks(body),
                    body: body.to_string(),
                    raw: text.clone(),
                    frontmatter_error,
                    origin_session,
                },
            );
        }
        Ok(Self { docs, index_md })
    }

    pub fn get(&self, name: &str) -> Option<&MemoryDoc> {
        self.docs.get(name)
    }

    /// Memories matching `query`, best first. Every term is required, unless that
    /// finds nothing — then any term, and `relaxed` says so.
    pub fn search<'a>(
        &'a self,
        query: &str,
        beside: impl Fn(&str) -> Beside<'a>,
    ) -> SearchResult<'a> {
        if query.trim().is_empty() {
            return SearchResult::default();
        }
        let docs: Vec<rank::Doc<'_>> = self
            .docs
            .values()
            .map(|d| {
                let beside = beside(&d.meta.name);
                rank::Doc {
                    name: &d.meta.name,
                    title: beside.title,
                    teaser: d.meta.teaser.as_deref().unwrap_or(""),
                    description: &d.meta.description,
                    plain: beside.plain,
                    body: &d.body,
                    usage: beside.usage,
                }
            })
            .collect();

        let mut relaxed = false;
        let mut scored = rank::rank(&docs, query, true);
        if scored.is_empty() {
            scored = rank::rank(&docs, query, false);
            relaxed = !scored.is_empty();
        }

        let values: Vec<&MemoryDoc> = self.docs.values().collect();
        let hits = scored
            .into_iter()
            .map(|s| SearchHit {
                doc: values[s.index],
                score: (s.score * 100.0).round() / 100.0,
            })
            .collect();
        SearchResult { hits, relaxed }
    }
}

/// Map each memory to the MEMORY.md section that indexes it, and list the sections
/// in order — one comrak walk.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IndexEntry {
    pub name: String,
    /// The link's visible label — the cue a reader actually meets.
    pub label: String,
    /// The label as the file spells it, markup included.
    pub source: String,
    pub section: Option<String>,
}

/// Every link in the written index, in order. First mention wins per name; a
/// later mention is a cross-reference.
pub fn index_entries(index_md: &str) -> Vec<IndexEntry> {
    let options = markdown_options();
    let arena = Arena::new();
    let root = parse_document(&arena, index_md, &options);
    let mut out: Vec<IndexEntry> = Vec::new();
    let mut seen = BTreeSet::new();
    let mut current: Option<String> = None;
    // Byte offset of each line's start: sourcepos is 1-based lines and columns.
    let starts: Vec<usize> = std::iter::once(0)
        .chain(index_md.match_indices('\n').map(|(i, _)| i + 1))
        .collect();
    for node in root.descendants() {
        let value = node.data.borrow().value.clone();
        match value {
            NodeValue::Heading(h) if h.level == 2 => {
                let title = node_text(node);
                if !title.is_empty() {
                    current = Some(title);
                }
            }
            NodeValue::Link(link) => {
                let Some(stem) = md_link_stem(&link.url) else {
                    continue;
                };
                if !seen.insert(stem.to_string()) {
                    continue;
                }
                out.push(IndexEntry {
                    name: stem.to_string(),
                    label: node_text(node).trim().to_string(),
                    source: link_source(index_md, &starts, node),
                    section: current.clone(),
                });
            }
            _ => {}
        }
    }
    out
}

pub(crate) fn index_sections(index_md: &str) -> (BTreeMap<String, String>, Vec<String>) {
    let options = markdown_options();
    let arena = Arena::new();
    let root = parse_document(&arena, index_md, &options);
    let mut section_of = BTreeMap::new();
    let mut sections: Vec<String> = Vec::new();
    let mut current: Option<String> = None;
    // Pre-order, so a heading is always visited before the links beneath it.
    for node in root.descendants() {
        let value = node.data.borrow().value.clone();
        match value {
            NodeValue::Heading(h) if h.level == 2 => {
                let title = node_text(node);
                if !title.is_empty() {
                    if !sections.contains(&title) {
                        sections.push(title.clone());
                    }
                    current = Some(title);
                }
            }
            NodeValue::Link(link) => {
                let Some(section) = current.as_ref() else {
                    continue;
                };
                if let Some(stem) = md_link_stem(&link.url) {
                    section_of
                        .entry(stem.to_string())
                        .or_insert_with(|| section.clone());
                }
            }
            _ => {}
        }
    }
    (section_of, sections)
}

/// Everything a reader reaches from the index with the whole set `demoting` struck
/// out — never one at a time, or a mutual pair both look safe.
pub fn reachable_without(
    docs: &BTreeMap<String, MemoryDoc>,
    index_md: &str,
    demoting: &BTreeSet<String>,
) -> BTreeSet<String> {
    depths_without(docs, index_md, demoting)
        .into_keys()
        .collect()
}

/// How many links a reader follows from the index to reach each memory, breadth
/// first, `demoting` struck out. 1 is directly linked; absent is unreachable.
pub fn depths_without(
    docs: &BTreeMap<String, MemoryDoc>,
    index_md: &str,
    demoting: &BTreeSet<String>,
) -> BTreeMap<String, usize> {
    let mut depth: BTreeMap<String, usize> = BTreeMap::new();
    let mut queue: std::collections::VecDeque<(String, usize)> = index_links(index_md)
        .into_iter()
        .filter(|name| docs.contains_key(name) && !demoting.contains(name))
        .map(|name| (name, 1))
        .collect();
    while let Some((name, at)) = queue.pop_front() {
        let Some(doc) = docs.get(&name) else { continue };
        // First arrival wins: BFS reaches a name by its shortest path.
        if depth.contains_key(&name) {
            continue;
        }
        depth.insert(name, at);
        for link in &doc.links {
            if docs.contains_key(&link.target) && !depth.contains_key(&link.target) {
                queue.push_back((link.target.clone(), at + 1));
            }
        }
    }
    depth
}

/// Every `name.md` the index links, in order — including any written before the
/// first heading, which `index_sections` deliberately files under no section.
pub fn index_links(index_md: &str) -> Vec<String> {
    let options = markdown_options();
    let arena = Arena::new();
    let root = parse_document(&arena, index_md, &options);
    let mut out = Vec::new();
    for node in root.descendants() {
        if let NodeValue::Link(link) = &node.data.borrow().value
            && let Some(stem) = md_link_stem(&link.url)
        {
            out.push(stem.to_string());
        }
    }
    out
}

/// Every bold run in a document, as plain text. Parsed, not string-matched:
/// `**Why:**` inside a fenced example is a sample, not a rule.
pub fn bold_runs(body: &str) -> Vec<String> {
    let options = markdown_options();
    let arena = Arena::new();
    let root = parse_document(&arena, body, &options);
    let mut out = Vec::new();
    for node in root.descendants() {
        if matches!(node.data.borrow().value, NodeValue::Strong) {
            out.push(node_text(node));
        }
    }
    out
}

/// Whether some bold run opens a section named `heading`, whatever follows it.
pub fn has_section(body: &str, heading: &str) -> bool {
    bold_runs(body).iter().any(|run| {
        let run = run.trim();
        let Some(rest) = run
            .to_ascii_lowercase()
            .strip_prefix(&heading.to_ascii_lowercase())
            .map(str::to_string)
        else {
            return false;
        };
        // A whole word opening the run: `**Why (2026-07-21):**` is this section,
        // `**Whyever**` is not.
        rest.is_empty() || rest.starts_with([':', '.', ' ', ',', '(', '—', '-'])
    })
}

/// The plain text of a node — its descendant text and code runs, concatenated.
/// The text between a link's `[` and `](`, as written.
fn link_source<'a>(
    md: &str,
    starts: &[usize],
    node: &'a comrak::arena_tree::Node<'a, std::cell::RefCell<comrak::nodes::Ast>>,
) -> String {
    let pos = node.data.borrow().sourcepos;
    let at = |line: usize, column: usize| starts.get(line - 1).map(|s| s + column - 1);
    let span = at(pos.start.line, pos.start.column)
        .zip(at(pos.end.line, pos.end.column))
        .and_then(|(from, to)| md.get(from..=to));
    span.and_then(|link| link.strip_prefix('['))
        .and_then(|link| link.rfind("](").map(|end| link[..end].trim().to_string()))
        .unwrap_or_default()
}

fn node_text<'a>(
    node: &'a comrak::arena_tree::Node<'a, std::cell::RefCell<comrak::nodes::Ast>>,
) -> String {
    let mut out = String::new();
    for child in node.descendants() {
        match &child.data.borrow().value {
            NodeValue::Text(text) => out.push_str(text),
            NodeValue::Code(code) => out.push_str(&code.literal),
            NodeValue::CodeBlock(code) => out.push_str(&code.literal),
            NodeValue::HtmlInline(html) => out.push_str(html),
            NodeValue::SoftBreak | NodeValue::LineBreak => out.push(' '),
            _ => {}
        }
    }
    out.trim().to_string()
}

/// What a search weighs of a memory that its own file does not say.
#[derive(Debug, Default, Clone, Copy)]
pub struct Beside<'a> {
    /// As [`rank::Doc`] has them.
    pub title: &'a str,
    pub plain: &'a str,
    pub usage: Option<&'a Usage>,
}

/// A memory a search found.
#[derive(Debug)]
pub struct SearchHit<'a> {
    pub doc: &'a MemoryDoc,
    /// BM25 score.
    pub score: f64,
}

/// What a search found, and whether it had to widen the question to find it.
#[derive(Debug, Default)]
pub struct SearchResult<'a> {
    pub hits: Vec<SearchHit<'a>>,
    /// True when nothing matched every term and the query fell back to "any
    /// term" — see the note in [`Corpus::search`].
    pub relaxed: bool,
}

/// The relations a link may declare — closed: an unknown prefix shows as dangling.
pub const MEMORY_TYPES: [&str; 4] = ["user", "feedback", "project", "reference"];

pub const RELATIONS: [&str; 6] = [
    // This memory is a component of that one.
    "part-of",
    // This rule applies to that work.
    "governs",
    // That memory is the reason for what this one says.
    "because",
    // This narrows or extends that one.
    "refines",
    // This replaces that one, which is now history.
    "supersedes",
    // A known, unresolved tension between the two.
    "contradicts",
];

/// One `[[link]]`: who it points at, and what it claims about the relationship.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Wikilink {
    /// `None` for a plain `[[name]]` — a mention, with nothing asserted.
    pub relation: Option<String>,
    pub target: String,
}

/// Split a wikilink's inner text into an optional relation and a target. Only a
/// prefix in [`RELATIONS`] counts; anything else fails loudly as dangling.
pub fn split_relation(inner: &str) -> (Option<String>, String) {
    if let Some((prefix, rest)) = inner.split_once(':')
        && RELATIONS.contains(&prefix)
        && !rest.is_empty()
    {
        return (Some(prefix.to_string()), rest.to_string());
    }
    (None, inner.to_string())
}

/// Every `[[wikilink]]` in the body, in order, with its relation — parsed with
/// comrak, so this and the rendered HTML agree. Read once, at load: [`MemoryDoc::links`].
fn wikilinks(body: &str) -> Vec<Wikilink> {
    let options = markdown_options();
    let arena = Arena::new();
    let root = parse_document(&arena, body, &options);
    let mut out = Vec::new();
    for node in root.descendants() {
        if let NodeValue::WikiLink(wl) = &node.data.borrow().value {
            let target = wl.url.split('|').next().unwrap_or(&wl.url);
            let target = target.split_whitespace().collect::<Vec<_>>().join(" ");
            let (relation, target) = split_relation(&target);
            if !target.is_empty() {
                out.push(Wikilink { relation, target });
            }
        }
    }
    out
}

/// Where a word of `text` begins with `start`, which is in small letters: `train` is in
/// `training`, and not in `constraint`. The offset is valid in `text` itself: case
/// folding can change byte lengths.
fn find_word(text: &str, start: &str) -> Option<usize> {
    let mut before = ' ';
    text.char_indices().find_map(|(i, c)| {
        if std::mem::replace(&mut before, c).is_alphanumeric() {
            return None;
        }
        // Lowercase the tail lazily, char by char (one char can fold to several).
        let mut folded = text[i..].chars().flat_map(char::to_lowercase);
        start.chars().all(|c| folded.next() == Some(c)).then_some(i)
    })
}

/// Where a memory's text has the longest word of `query` that it has at all: whole
/// words around it and no markup, as inline HTML with that one in bold.
pub fn passage<'t>(
    body: &str,
    query: &str,
    title: impl Fn(&str) -> Option<&'t str>,
) -> Option<String> {
    let mut words = rank::tokenize(query);
    words.sort_by_key(|word| std::cmp::Reverse(word.len()));
    // Only what stands between two empty lines is read as markdown, and only where
    // it has the word: a long memory is a hundred times that.
    let (text, at, word) = words.iter().find_map(|word| {
        body.split("\n\n")
            .filter(|part| find_word(part, word).is_some())
            .flat_map(|part| texts(part, &title))
            .find_map(|text| {
                let at = find_word(&text, word)?;
                Some((text, at, word))
            })
    })?;
    let (before, rest) = text.split_at(at);
    // As many letters as were searched for: in the text they may take other bytes.
    let (found, after) = rest.split_at(
        rest.char_indices()
            .nth(word.chars().count())
            .map_or(rest.len(), |(end, _)| end),
    );
    let (start, end) = (last_words(before), first_words(after));
    let plain = |text: &str| {
        let mut out = String::new();
        let _ = comrak::html::escape(&mut out, text);
        out
    };
    Some(format!(
        "{}{}<b>{}</b>{}{}",
        if start.len() < before.len() {
            "… "
        } else {
            ""
        },
        plain(start),
        plain(found),
        plain(end),
        if end.len() < after.len() { " …" } else { "" },
    ))
}

/// What a part of a memory's text says without its markup: its paragraphs, headings,
/// cells and samples, each by itself.
fn texts<'t>(part: &str, title: impl Fn(&str) -> Option<&'t str>) -> Vec<String> {
    // By itself it is indented under nothing, and would read as a sample.
    let part: Vec<&str> = part.lines().map(str::trim_start).collect();
    let arena = Arena::new();
    let root = parse_document(&arena, &part.join("\n"), &markdown_options());
    link_memories(root, title);
    root.descendants()
        .filter(|node| {
            matches!(
                node.data.borrow().value,
                NodeValue::Paragraph
                    | NodeValue::Heading(_)
                    | NodeValue::TableCell
                    | NodeValue::CodeBlock(_)
            )
        })
        .map(node_text)
        .collect()
}

/// How many letters of a memory's text stand on either side of the word searched for.
const AROUND: usize = 80;

/// The whole words `text` ends with.
fn last_words(text: &str) -> &str {
    match text.char_indices().rev().nth(AROUND) {
        None => text,
        Some((far, _)) => text[far..]
            .split_once(char::is_whitespace)
            .map_or("", |(_, words)| words),
    }
}

/// The whole words `text` begins with.
fn first_words(text: &str) -> &str {
    match text.char_indices().nth(AROUND) {
        None => text,
        Some((far, _)) => text[..far]
            .rsplit_once(char::is_whitespace)
            .map_or("", |(words, _)| words),
    }
}

/// Render a fragment of corpus markdown as inline HTML, links unwrapped to text.
pub fn render_inline(md: &str) -> String {
    let options = markdown_options();
    let arena = Arena::new();
    let root = parse_document(&arena, md, &options);
    let mut out = String::new();
    inline_html(root, &options, &mut out);
    out.trim().to_string()
}

/// Walk blocks and links transparently; render everything else as it is.
fn inline_html<'a>(node: &'a comrak::nodes::AstNode<'a>, options: &Options, out: &mut String) {
    for child in node.children() {
        let (block, transparent) = {
            let value = &child.data.borrow().value;
            (
                value.block(),
                value.block()
                    || matches!(
                        value,
                        NodeValue::Link(_) | NodeValue::WikiLink(_) | NodeValue::Image(_)
                    ),
            )
        };
        if !transparent {
            let _ = format_html(child, options, out);
            continue;
        }
        let before = out.len();
        inline_html(child, options, out);
        // One block running into the next would join two sentences into one word.
        if block && out.len() > before && !out.ends_with(' ') {
            out.push(' ');
        }
    }
}

pub(crate) fn markdown_options() -> Options<'static> {
    let mut options = Options::default();
    options.extension.table = true;
    options.extension.strikethrough = true;
    options.extension.tasklist = true;
    options.extension.autolink = true;
    options.extension.wikilinks_title_after_pipe = true;
    // Raw HTML in bodies renders escaped, not omitted.
    options.render.escape = true;
    options
}

/// If `url` is a plain relative link to a corpus file (`foo.md`), its stem.
fn md_link_stem(url: &str) -> Option<&str> {
    if url.contains(':') || url.contains('/') {
        return None;
    }
    url.strip_suffix(".md")
}

/// Render corpus markdown to HTML, rewriting `[[name]]` wikilinks and
/// relative `(file.md)` links (MEMORY.md style) to the SPA route `/m/<name>`.
pub fn render_markdown(md: &str) -> Result<String> {
    render_titled(md, |_| None)
}

/// The same, a wikilink that gives no words of its own reading as the title of the
/// memory it names.
pub fn render_titled<'t>(md: &str, title: impl Fn(&str) -> Option<&'t str>) -> Result<String> {
    let options = markdown_options();
    let arena = Arena::new();
    let root = parse_document(&arena, md, &options);
    link_memories(root, title);
    let mut out = String::new();
    format_html(root, &options, &mut out).context("rendering markdown")?;
    Ok(out)
}

/// Point every link to a memory at its page, and have one without words of its own
/// read as the memory's title.
fn link_memories<'a, 't>(
    root: &'a comrak::nodes::AstNode<'a>,
    title: impl Fn(&str) -> Option<&'t str>,
) {
    for node in root.descendants() {
        let mut data = node.data.borrow_mut();
        match &mut data.value {
            NodeValue::WikiLink(wl) => {
                let written = std::mem::take(&mut wl.url);
                let (relation, target) = split_relation(&written);
                wl.url = format!("/m/{target}");
                // A typed link becomes an ordinary link with the relation as its `title`:
                // "governs:project_x" mid-sentence puts structure into the wording.
                if let Some(relation) = relation {
                    data.value = NodeValue::Link(Box::new(NodeLink {
                        url: format!("/m/{target}"),
                        title: relation,
                    }));
                }
                drop(data);
                let label = title(&target).unwrap_or(&target);
                for child in node.children() {
                    if let NodeValue::Text(text) = &mut child.data.borrow_mut().value
                        && **text == *written
                    {
                        *text = label.to_string().into();
                    }
                }
            }
            NodeValue::Link(link) => {
                if let Some(stem) = md_link_stem(&link.url) {
                    link.url = format!("/m/{stem}");
                }
            }
            _ => {}
        }
    }
}

/// Who links to each memory, over the whole corpus, computed once.
pub fn incoming_links(docs: &BTreeMap<String, MemoryDoc>) -> BTreeMap<String, BTreeSet<String>> {
    let mut out: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for (name, doc) in docs {
        for link in &doc.links {
            out.entry(link.target.clone())
                .or_default()
                .insert(name.clone());
        }
    }
    out
}

/// The memories that link to `target` and are themselves reachable. Takes the
/// map from [`incoming_links`], built once and asked many times.
pub fn homes_for(
    incoming: &BTreeMap<String, BTreeSet<String>>,
    target: &str,
    reached: &BTreeSet<String>,
) -> Vec<String> {
    incoming
        .get(target)
        .into_iter()
        .flatten()
        .filter(|name| name.as_str() != target && reached.contains(*name))
        .cloned()
        .collect()
}

/// The bytes a memory's own entry spends in the index — not its whole line.
pub fn index_entry_cost(index_md: &str, name: &str) -> usize {
    let Some(link) = index_md.find(&format!("]({name}.md)")) else {
        return 0;
    };
    // Back to the `[` that opens this entry's teaser.
    let Some(open) = index_md[..link].rfind('[') else {
        return 0;
    };
    let close = link + format!("]({name}.md)").len();
    // Plus the `, ` that joins it to its neighbour.
    (close - open) + 2
}
