//! Ranking for the memory search: tokenise, require every term, order by BM25.
//!
//! BM25 saturates term frequency, normalises for length, and lets the rare word decide.
use std::collections::HashMap;

use crate::couse::Usage;

/// Saturation: how fast extra occurrences stop helping. The standard 1.2.
const K1: f64 = 1.2;
/// Length normalisation, 0 = off, 1 = full. The standard 0.75.
const B: f64 = 0.75;

/// How much a term in what a memory is known by — its name, its title, its line in the
/// index, its plain sentence — counts over one in its body.
const CUE_BOOST: f64 = 3.0;

/// What a term in the name adds besides, apart from what the text scores: a long text
/// has every word as often, and saturates as high. Less for each other word of the
/// name, so that of two named for a term the plainer is first.
const NAME: f64 = 2.0;

/// The description is also chosen, and is a summary rather than a title.
const DESC_BOOST: f64 = 2.0;

/// Bonus for the query's terms appearing adjacently, as typed. Multiplied rather
/// than added, so it scales with the underlying relevance.
const PHRASE_BOOST: f64 = 1.8;

/// How much a prefix-only match counts against an exact one: "backup" should
/// find "backups" but not "background" as eagerly.
const PREFIX_WEIGHT: f64 = 0.45;

/// Most-used memories get at most this multiplier over never-used ones. Mild: a
/// tiebreaker, or a search becomes a list of favourites.
const PRIOR_MAX: f64 = 0.35;

/// A term as searched: lowercase, alphanumeric, plus the joined form of a
/// hyphenated compound (`one-way` finds `oneway`).
pub fn tokenize(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    for run in text.split(|c: char| !c.is_alphanumeric() && c != '-') {
        let parts: Vec<String> = run
            .split('-')
            .filter(|p| !p.is_empty())
            .map(str::to_lowercase)
            .collect();
        if parts.is_empty() {
            continue;
        }
        if parts.len() > 1 {
            out.push(parts.concat());
        }
        out.extend(parts);
    }
    out
}

/// A word with its commonest English inflection taken off — `-ing`, `-ed`, `-es`,
/// `-s`, a final `-e` — never below three letters.
pub fn stem(word: &str) -> String {
    let w = word;
    let keep = |n: usize| w.len() >= n + 3;
    let base = if w.ends_with("ing") && keep(3) {
        &w[..w.len() - 3]
    } else if (w.ends_with("ed") && keep(2))
        || (w.ends_with("es")
            && keep(2)
            && ["s", "x", "z", "ch", "sh"]
                .iter()
                .any(|end| w[..w.len() - 2].ends_with(end)))
    {
        &w[..w.len() - 2]
    } else if w.ends_with('s') && !w.ends_with("ss") && keep(1) {
        &w[..w.len() - 1]
    } else {
        w
    };
    match base.strip_suffix('e') {
        Some(rest) if rest.len() >= 3 => rest.to_string(),
        _ => base.to_string(),
    }
}

/// Exact-token hits and prefix-only hits, counted separately. A token whose stem
/// is the term's stem is an exact hit.
fn term_hits(tokens: &[String], term: &str) -> (usize, usize) {
    let mut exact = 0;
    let mut prefix = 0;
    let rooted = stem(term);
    for t in tokens {
        if t == term || stem(t) == rooted {
            exact += 1;
        } else if t.starts_with(term) {
            prefix += 1;
        }
    }
    (exact, prefix)
}

/// Effective term frequency, discounting inexact matches.
fn weighted(hits: (usize, usize)) -> f64 {
    hits.0 as f64 + hits.1 as f64 * PREFIX_WEIGHT
}

/// What the caller supplies per candidate memory.
pub struct Doc<'a> {
    pub name: &'a str,
    /// The name in words, as the user's pages have it, or empty.
    pub title: &'a str,
    /// The memory's line in the index, or empty: the cue a session remembers.
    pub teaser: &'a str,
    pub description: &'a str,
    /// The description in plain words, as the user's pages have it, or empty: the cue
    /// the user remembers.
    pub plain: &'a str,
    pub body: &'a str,
    /// How much the work actually uses it, when a co-use artefact was mined.
    pub usage: Option<&'a Usage>,
}

impl Doc<'_> {
    fn texts(&self) -> [&str; 6] {
        [
            self.name,
            self.title,
            self.teaser,
            self.description,
            self.plain,
            self.body,
        ]
    }
}

/// One candidate's tokenised fields, and its total length for the BM25 norm.
struct Tokens {
    name: Vec<String>,
    title: Vec<String>,
    /// The teaser and the plain sentence.
    cues: Vec<String>,
    description: Vec<String>,
    body: Vec<String>,
    len: usize,
}

/// A scored match.
#[derive(Debug, Clone, Copy)]
pub struct Scored {
    pub index: usize,
    pub score: f64,
}

/// How much the usage prior lifts one memory, in `[1, 1 + PRIOR_MAX]`. Breadth
/// of sessions rather than raw mentions.
fn prior(usage: Option<&Usage>) -> f64 {
    let Some(u) = usage else { return 1.0 };
    1.0 + PRIOR_MAX * (u.sessions as f64).sqrt().min(3.6) / 3.6
}

/// Score every memory against `query`, best first. Empty when nothing carries
/// every term — the caller decides whether to relax, and must say so.
pub fn rank(docs: &[Doc<'_>], query: &str, require_all: bool) -> Vec<Scored> {
    let terms = tokenize(query);
    if terms.is_empty() || docs.is_empty() {
        return Vec::new();
    }
    let phrase = query.trim().to_lowercase();
    // Each term's stem, for the prefilter: `abandoned` must reach a memory that
    // says `abandoning`, which a substring test on the word as typed cannot.
    let roots: Vec<String> = terms.iter().map(|term| stem(term)).collect();

    // Document frequency over every doc, not the candidates, or idf is constant.
    let mut df: HashMap<&str, usize> = HashMap::new();
    let mut candidates: Vec<usize> = Vec::new();
    for (i, doc) in docs.iter().enumerate() {
        let hay = doc.texts().join(" ").to_lowercase();
        // Hyphens stripped as well, so the joined form of a compound survives the
        // prefilter.
        let joined = hay.replace('-', "");
        let mut all = true;
        let mut any = false;
        for (term, rooted) in terms.iter().zip(&roots) {
            if hay.contains(term.as_str())
                || joined.contains(term.as_str())
                || hay.contains(rooted.as_str())
            {
                *df.entry(term.as_str()).or_insert(0) += 1;
                any = true;
            } else {
                all = false;
            }
        }
        if if require_all { all } else { any } {
            candidates.push(i);
        }
    }
    if candidates.is_empty() {
        return Vec::new();
    }

    // Pass two: tokenise the survivors only.
    let mut prepared: Vec<Tokens> = Vec::with_capacity(candidates.len());
    let mut total_len = 0usize;
    for &i in &candidates {
        let name = tokenize(docs[i].name);
        let title = tokenize(docs[i].title);
        let mut cues = tokenize(docs[i].teaser);
        cues.extend(tokenize(docs[i].plain));
        let description = tokenize(docs[i].description);
        let body = tokenize(docs[i].body);
        let len = name.len() + title.len() + cues.len() + description.len() + body.len();
        total_len += len;
        prepared.push(Tokens {
            name,
            title,
            cues,
            description,
            body,
            len,
        });
    }
    // Scored against the WHOLE corpus, so idf means what it says.
    let n = docs.len() as f64;
    let avg_len = (total_len as f64 / candidates.len() as f64).max(1.0);

    let mut out = Vec::new();
    for (slot, &i) in candidates.iter().enumerate() {
        let doc = &docs[i];
        let t = &prepared[slot];
        let named = match t.title.len() {
            0 => t.name.len().max(1),
            words => words,
        };
        let mut score = 0.0;
        let mut matched_any = false;

        for term in &terms {
            let in_name = weighted(term_hits(&t.name, term));
            let in_title = weighted(term_hits(&t.title, term));
            let in_cues = in_name + in_title + weighted(term_hits(&t.cues, term));
            let in_desc = weighted(term_hits(&t.description, term));
            let in_body = weighted(term_hits(&t.body, term));
            // Field weights applied to the frequency, so a hit in a cue behaves like
            // several body hits and still saturates rather than running away.
            let tf = in_cues * CUE_BOOST + in_desc * DESC_BOOST + in_body;
            if tf <= 0.0 {
                continue;
            }
            matched_any = true;
            // Standard BM25 IDF with +0.5 smoothing, floored at zero: a term in more than
            // half the corpus would otherwise score negative.
            let d = *df.get(term.as_str()).unwrap_or(&0) as f64;
            let idf = (((n - d + 0.5) / (d + 0.5)) + 1.0).ln().max(0.0);
            let norm = 1.0 - B + B * (t.len as f64 / avg_len);
            score += idf * (tf * (K1 + 1.0)) / (tf + K1 * norm);
            score += idf * NAME * in_name.max(in_title).min(1.0) / (named as f64).sqrt();
        }

        // The substring prefilter is looser than the scoring rule — "vpn" sits inside
        // "advpn" — so a candidate can reach here with no scoring hit.
        if !matched_any {
            continue;
        }

        // The terms as typed, adjacent, checked on the raw text so punctuation inside a
        // phrase still counts.
        if terms.len() > 1
            && doc
                .texts()
                .iter()
                .any(|text| text.to_lowercase().contains(&phrase))
        {
            score *= PHRASE_BOOST;
        }

        score *= prior(doc.usage);
        out.push(Scored { index: i, score });
    }

    out.sort_by(|a, b| {
        b.score
            .partial_cmp(&a.score)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    out
}
