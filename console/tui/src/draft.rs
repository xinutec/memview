//! One conversation's unsent words as the runner keeps them: a `yrs` document,
//! so what is typed here and on the phone merges rather than overwrites. The
//! runner's side is `console::drafts`; the phone's is `drafts.ts`.

use console::drafts::TEXT;
use yrs::updates::decoder::Decode;
use yrs::{Doc, GetString, ReadTxn, StateVector, Text, Transact, Update};

#[derive(Default)]
pub struct Draft {
    doc: Doc,
}

impl std::fmt::Debug for Draft {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("Draft").field(&self.text()).finish()
    }
}

impl Draft {
    /// What the document reads as.
    pub fn text(&self) -> String {
        let text = self.doc.get_or_insert_text(TEXT);
        text.get_string(&self.doc.transact())
    }

    /// Make the document read `wants`, as the one span that changed: a
    /// keystroke is one insert, which merges with an edit made elsewhere where
    /// a whole new text would merge as two people retyping it. `false` when it
    /// already did.
    pub fn write(&mut self, wants: &str) -> bool {
        let had = self.text();
        if had == wants {
            return false;
        }
        let (at, removed, added) = difference(&had, wants);
        let text = self.doc.get_or_insert_text(TEXT);
        let mut txn = self.doc.transact_mut();
        let index = |n: usize| u32::try_from(n).unwrap_or(u32::MAX);
        if removed > 0 {
            text.remove_range(&mut txn, index(at), index(removed));
        }
        if !added.is_empty() {
            text.insert(&mut txn, index(at), added);
        }
        true
    }

    /// Merge a document the runner sent. `false` for bytes that are not one.
    pub fn merge(&mut self, update: &[u8]) -> bool {
        let Ok(update) = Update::decode_v1(update) else {
            return false;
        };
        self.doc.transact_mut().apply_update(update).is_ok()
    }

    /// The whole document, as the runner takes a push.
    pub fn state(&self) -> Vec<u8> {
        self.doc
            .transact()
            .encode_state_as_update_v1(&StateVector::default())
    }
}

/// The one span that differs between two texts: where it starts, how many
/// bytes of `had` it takes, and what `wants` has there. On character
/// boundaries, so a character is never cut in two.
pub fn difference<'a>(had: &str, wants: &'a str) -> (usize, usize, &'a str) {
    let head = had
        .char_indices()
        .zip(wants.chars())
        .find(|((_, a), b)| a != b)
        .map_or_else(|| had.len().min(wants.len()), |((at, _), _)| at);
    // The common tail, not reaching back into the common head.
    let tail = had[head..]
        .chars()
        .rev()
        .zip(wants[head..].chars().rev())
        .take_while(|(a, b)| a == b)
        .map(|(a, _)| a.len_utf8())
        .sum::<usize>();
    (
        head,
        had.len() - head - tail,
        &wants[head..wants.len() - tail],
    )
}
