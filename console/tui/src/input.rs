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

    /// The text as lines that fit `width` columns behind a two-column prompt
    /// with the cursor after them, and where the cursor is: column, line.
    /// A line breaks before the word that does not fit; a word longer than a
    /// line is cut where the line ends.
    pub fn shown(&self, width: usize) -> (Vec<String>, (usize, usize)) {
        // A column is kept free after the last character of a line, for the
        // cursor to stand in: without it the cursor of a full line stood on
        // the pane's border.
        let room = width.saturating_sub(3).max(1);
        let wide = |c: char| unicode_width::UnicodeWidthChar::width(c).unwrap_or(0);
        let mut lines = vec![String::new()];
        // Where each character stands, column and line, in the order typed;
        // and where in its line the word being typed began, with its index
        // here.
        let mut stands: Vec<(usize, usize)> = Vec::new();
        let mut word: Option<(usize, usize)> = None;
        for c in self.text.chars() {
            if c == '\n' {
                stands.push((lines.last().map_or(0, |line| line.width()), lines.len() - 1));
                lines.push(String::new());
                word = None;
                continue;
            }
            let line = lines.len() - 1;
            let used = lines[line].width();
            if used + wide(c) > room {
                match word {
                    // The word began after something else on this line: it
                    // goes to the next line whole.
                    Some((from, first)) if from > 0 && c != ' ' => {
                        let moved = lines[line].split_off(from);
                        let trimmed = lines[line].trim_end().len();
                        lines[line].truncate(trimmed);
                        let mut column = 0;
                        for (at, moved_char) in moved.chars().enumerate() {
                            stands[first + at] = (column, line + 1);
                            column += wide(moved_char);
                        }
                        lines.push(moved);
                        word = Some((0, first));
                    }
                    _ => {
                        lines.push(String::new());
                        word = None;
                    }
                }
            }
            let line = lines.len() - 1;
            if c == ' ' {
                word = None;
            } else if word.is_none() {
                word = Some((lines[line].len(), stands.len()));
            }
            stands.push((lines[line].width(), line));
            lines[line].push(c);
        }
        let before = self.text[..self.at].chars().count();
        let end = (lines.last().map_or(0, |line| line.width()), lines.len() - 1);
        let cursor = stands.get(before).copied().unwrap_or(end);
        (lines, cursor)
    }
}
