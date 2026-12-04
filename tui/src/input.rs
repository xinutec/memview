//! The line being typed.

use unicode_width::UnicodeWidthStr;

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

    /// The text as lines of `width` columns behind a two-column prompt, and
    /// where the cursor is among them: column, line.
    pub fn shown(&self, width: usize) -> (Vec<String>, (usize, usize)) {
        let room = width.saturating_sub(2).max(1);
        let mut lines = vec![String::new()];
        let mut cursor = (0, 0);
        let mut seen = 0;
        for c in self.text.chars() {
            if seen == self.at {
                cursor = (lines.last().map_or(0, |line| line.width()), lines.len() - 1);
            }
            seen += c.len_utf8();
            if c == '\n' {
                lines.push(String::new());
                continue;
            }
            let wide = unicode_width::UnicodeWidthChar::width(c).unwrap_or(0);
            if lines.last().is_some_and(|line| line.width() + wide > room) {
                lines.push(String::new());
            }
            if let Some(line) = lines.last_mut() {
                line.push(c);
            }
        }
        if seen == self.at {
            cursor = (lines.last().map_or(0, |line| line.width()), lines.len() - 1);
        }
        (lines, cursor)
    }
}
