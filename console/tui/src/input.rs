//! The line being typed.

use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Input {
    pub text: String,
    /// Where the cursor is, as a byte offset on a character boundary.
    pub at: usize,
}

impl Input {
    pub fn is_empty(&self) -> bool {
        self.text.is_empty()
    }

    pub fn insert(&mut self, c: char) {
        self.text.insert(self.at, c);
        self.at += c.len_utf8();
    }

    pub fn insert_str(&mut self, text: &str) {
        self.text.insert_str(self.at, text);
        self.at += text.len();
    }

    fn before(&self) -> Option<usize> {
        self.text[..self.at]
            .char_indices()
            .next_back()
            .map(|(at, _)| at)
    }

    fn after(&self) -> Option<usize> {
        let c = self.text[self.at..].chars().next()?;
        Some(self.at + c.len_utf8())
    }

    pub fn left(&mut self) {
        if let Some(at) = self.before() {
            self.at = at;
        }
    }

    pub fn right(&mut self) {
        if let Some(at) = self.after() {
            self.at = at;
        }
    }

    pub fn home(&mut self) {
        self.at = self.text[..self.at].rfind('\n').map_or(0, |at| at + 1);
    }

    pub fn end(&mut self) {
        self.at = self.text[self.at..]
            .find('\n')
            .map_or(self.text.len(), |at| self.at + at);
    }

    pub fn backspace(&mut self) {
        if let Some(at) = self.before() {
            self.text.replace_range(at..self.at, "");
            self.at = at;
        }
    }

    pub fn delete(&mut self) {
        if let Some(after) = self.after() {
            self.text.replace_range(self.at..after, "");
        }
    }

    /// Delete the word before the cursor, and the spaces after it.
    pub fn delete_word(&mut self) {
        let before = &self.text[..self.at];
        let trimmed = before.trim_end_matches(' ');
        let start = trimmed.rfind([' ', '\n']).map_or(0, |at| at + 1);
        self.text.replace_range(start..self.at, "");
        self.at = start;
    }

    /// Delete from the start of the line to the cursor.
    pub fn delete_line(&mut self) {
        let start = self.text[..self.at].rfind('\n').map_or(0, |at| at + 1);
        self.text.replace_range(start..self.at, "");
        self.at = start;
    }

    /// Everything typed, leaving the box empty.
    pub fn take(&mut self) -> String {
        self.at = 0;
        std::mem::take(&mut self.text)
    }

    /// The text as lines that fit `width` columns behind a two-column prompt
    /// with the cursor after them, and where the cursor is: column, line.
    /// Whole words are placed in turn: one that does not fit starts the next
    /// line, one longer than a line is cut where the line ends, and spaces that
    /// do not fit hang past the end of theirs, as in any text box.
    pub fn shown(&self, width: usize) -> (Vec<String>, (usize, usize)) {
        // A column is kept free after the last character of a line, for the
        // cursor to stand in: without it the cursor of a full line stood on
        // the pane's border.
        let mut laid = Laid::new(width.saturating_sub(3).max(1));
        for (n, line) in self.text.split('\n').enumerate() {
            if n > 0 {
                laid.stand();
                laid.break_line();
            }
            let mut rest = line;
            while !rest.is_empty() {
                let word_end = rest.find(' ').unwrap_or(rest.len());
                let spaces_end = rest[word_end..]
                    .find(|c| c != ' ')
                    .map_or(rest.len(), |at| word_end + at);
                laid.word(&rest[..word_end]);
                for _ in word_end..spaces_end {
                    laid.space();
                }
                rest = &rest[spaces_end..];
            }
        }
        laid.done(self.text[..self.at].chars().count())
    }
}

/// Lines being filled, and where each character went.
struct Laid {
    room: usize,
    lines: Vec<String>,
    /// Where each character stands, column and line, in the order typed.
    stands: Vec<(usize, usize)>,
    /// Spaces past the end of the line: the next word starts the next one.
    hanging: bool,
}

impl Laid {
    fn new(room: usize) -> Self {
        Self {
            room,
            lines: vec![String::new()],
            stands: Vec::new(),
            hanging: false,
        }
    }

    fn used(&self) -> usize {
        self.lines.last().map_or(0, |line| line.width())
    }

    /// The next character stands where the line ends, or in its free column.
    fn stand(&mut self) {
        let at = (self.used().min(self.room), self.lines.len() - 1);
        self.stands.push(at);
    }

    fn break_line(&mut self) {
        // Spaces before the break are drawn as nothing, and kept as nothing.
        if let Some(last) = self.lines.last_mut() {
            last.truncate(last.trim_end_matches(' ').len());
        }
        self.lines.push(String::new());
        self.hanging = false;
    }

    fn word(&mut self, word: &str) {
        if word.is_empty() {
            return;
        }
        if self.hanging || (self.used() > 0 && self.used() + word.width() > self.room) {
            self.break_line();
        }
        for c in word.chars() {
            if self.used() + c.width().unwrap_or(0) > self.room {
                self.break_line();
            }
            self.stand();
            if let Some(last) = self.lines.last_mut() {
                last.push(c);
            }
        }
    }

    fn space(&mut self) {
        self.stand();
        if self.hanging || self.used() + 1 > self.room {
            self.hanging = true;
        } else if let Some(last) = self.lines.last_mut() {
            last.push(' ');
        }
    }

    /// The lines, and where the cursor stands before character `before`.
    fn done(mut self, before: usize) -> (Vec<String>, (usize, usize)) {
        // After a hanging space the cursor is where the next word will be.
        if self.hanging {
            self.break_line();
        }
        let end = (self.used(), self.lines.len() - 1);
        let cursor = self.stands.get(before).copied().unwrap_or(end);
        (self.lines, cursor)
    }
}
