//! The model's words as lines of a given width: wrapped at words, with the
//! little of markdown a terminal can draw — emphasis, headings, fenced code,
//! lists that hang, tables in columns.

use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

/// `text` in lines of at most `width` columns, broken at spaces where it can be.
pub fn wrap(text: &str, width: usize) -> Vec<String> {
    let width = width.max(1);
    let mut out = Vec::new();
    for paragraph in text.split('\n') {
        let mut line = String::new();
        let mut used = 0;
        for word in paragraph.split_inclusive(' ') {
            let wide = word.width();
            if used + word.trim_end().width() > width && used > 0 {
                out.push(std::mem::take(&mut line).trim_end().to_string());
                used = 0;
            }
            if wide <= width {
                line.push_str(word);
                used += wide;
                continue;
            }
            // A word longer than the line: cut where the line ends.
            for c in word.chars() {
                let w = c.width().unwrap_or(0);
                if used + w > width {
                    out.push(std::mem::take(&mut line));
                    used = 0;
                }
                line.push(c);
                used += w;
            }
        }
        out.push(line.trim_end().to_string());
    }
    out
}

/// The first line of `text`, in at most `width` columns.
pub(crate) fn head(text: &str, width: usize) -> String {
    let first = text.lines().next().unwrap_or("");
    if first.width() <= width && !text.contains('\n') {
        return first.to_string();
    }
    let mut kept = String::new();
    for c in first.chars() {
        if kept.width() + c.width().unwrap_or(0) + 1 > width {
            break;
        }
        kept.push(c);
    }
    format!("{kept}…")
}

pub(crate) fn dim() -> Style {
    Style::new().fg(Color::DarkGray)
}

/// One line of the model's words with its emphasis drawn: `**bold**` bold and
/// `` `code` `` in the colour of code, the marks themselves left out.
fn emphasised(line: &str, base: Style) -> Line<'static> {
    let code = Style::new().fg(Color::Cyan);
    let mut spans = Vec::new();
    let (mut bold, mut coded) = (false, false);
    let mut text = String::new();
    let mut flush = |text: &mut String, bold: bool, coded: bool| {
        if !text.is_empty() {
            let style = match (coded, bold) {
                (true, _) => code,
                (false, true) => base.add_modifier(Modifier::BOLD),
                (false, false) => base,
            };
            spans.push(Span::styled(std::mem::take(text), style));
        }
    };
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '`' => {
                flush(&mut text, bold, coded);
                coded = !coded;
            }
            '*' if !coded && chars.peek() == Some(&'*') => {
                chars.next();
                flush(&mut text, bold, coded);
                bold = !bold;
            }
            c => text.push(c),
        }
    }
    flush(&mut text, bold, coded);
    Line::from(spans)
}

/// `text` without the marks of emphasis, as a table's cell is drawn.
fn plain(text: &str) -> String {
    text.replace("**", "").replace('`', "")
}

/// The cells of one row of a table, when the line is one.
fn cells(line: &str) -> Option<Vec<String>> {
    let inner = line.trim().strip_prefix('|')?;
    let inner = inner.strip_suffix('|').unwrap_or(inner);
    Some(inner.split('|').map(|cell| plain(cell.trim())).collect())
}

/// Whether a row is the rule between a table's head and its body: `|---|:--|`.
fn is_rule(row: &[String]) -> bool {
    row.iter()
        .all(|cell| !cell.is_empty() && cell.chars().all(|c| matches!(c, '-' | ':' | ' ')))
}

/// A table as aligned columns: each as wide as its widest cell, the widest
/// narrowed until the row fits and its cells wrapped; the head bold over a rule.
fn table(rows: &[Vec<String>], width: usize, out: &mut Vec<Line<'static>>) {
    let columns = rows.iter().map(Vec::len).max().unwrap_or(0);
    if columns == 0 {
        return;
    }
    let mut widths = vec![1usize; columns];
    for row in rows.iter().filter(|row| !is_rule(row)) {
        for (at, cell) in row.iter().enumerate() {
            widths[at] = widths[at].max(cell.width());
        }
    }
    // Three columns between cells: a space, a bar, a space.
    let room = width.saturating_sub(3 * (columns - 1)).max(columns);
    while widths.iter().sum::<usize>() > room {
        let Some(widest) = widths.iter_mut().max() else {
            break;
        };
        if *widest <= 1 {
            break;
        }
        *widest -= 1;
    }
    let ruled = rows.get(1).is_some_and(|row| is_rule(row));
    for (at, row) in rows.iter().enumerate() {
        if is_rule(row) {
            let bars: Vec<String> = widths.iter().map(|wide| "─".repeat(*wide)).collect();
            out.push(Line::styled(bars.join("─┼─"), dim()));
            continue;
        }
        let wrapped: Vec<Vec<String>> = widths
            .iter()
            .enumerate()
            .map(|(column, wide)| wrap(row.get(column).map_or("", String::as_str), *wide))
            .collect();
        let tall = wrapped.iter().map(Vec::len).max().unwrap_or(1);
        let style = if at == 0 && ruled {
            Style::new().add_modifier(Modifier::BOLD)
        } else {
            Style::new()
        };
        for line in 0..tall {
            let mut spans = Vec::new();
            for (column, wide) in widths.iter().enumerate() {
                if column > 0 {
                    spans.push(Span::styled(" │ ", dim()));
                }
                let text = wrapped[column].get(line).map_or("", String::as_str);
                let pad = " ".repeat(wide.saturating_sub(text.width()));
                spans.push(Span::styled(format!("{text}{pad}"), style));
            }
            out.push(Line::from(spans));
        }
    }
}

/// A line as a list item: what goes before its text — the indent and a bullet
/// or its number — and the text. Both empty and whole for any other line.
fn item(line: &str) -> (String, &str) {
    let text = line.trim_start();
    let indent = &line[..line.len() - text.len()];
    if let Some(rest) = text.strip_prefix("- ").or_else(|| text.strip_prefix("* ")) {
        return (format!("{indent}• "), rest);
    }
    let digits = text.chars().take_while(char::is_ascii_digit).count();
    if digits > 0
        && let Some(rest) = text[digits..].strip_prefix(". ")
    {
        return (format!("{indent}{}. ", &text[..digits]), rest);
    }
    (String::new(), line)
}

/// The model's words: headings bold, fenced code set apart, tables aligned.
pub(crate) fn said(text: &str, width: usize, out: &mut Vec<Line<'static>>) {
    let mut fenced = false;
    let mut rows: Vec<Vec<String>> = Vec::new();
    for paragraph in text.trim_end().split('\n') {
        // Rows gather until a line that is not one, then are drawn together.
        if !fenced && let Some(row) = cells(paragraph) {
            rows.push(row);
            continue;
        }
        if !rows.is_empty() {
            table(&std::mem::take(&mut rows), width, out);
        }
        if paragraph.trim_start().starts_with("```") {
            fenced = !fenced;
            continue;
        }
        let style = if fenced {
            Style::new().fg(Color::Cyan)
        } else if paragraph.starts_with('#') {
            Style::new().add_modifier(Modifier::BOLD)
        } else {
            Style::new()
        };
        let (indent, room) = if fenced {
            ("  ", width.saturating_sub(2))
        } else {
            ("", width)
        };
        if fenced {
            for line in wrap(paragraph, room) {
                out.push(Line::styled(format!("{indent}{line}"), style));
            }
            continue;
        }
        // A list item hangs: what wraps starts under its first word.
        let (lead, rest) = item(paragraph);
        let hang = " ".repeat(lead.width());
        for (at, line) in wrap(rest, width.saturating_sub(lead.width()))
            .into_iter()
            .enumerate()
        {
            let mut drawn = emphasised(&line, style);
            let before = if at == 0 { lead.clone() } else { hang.clone() };
            if !before.is_empty() {
                drawn.spans.insert(0, Span::styled(before, style));
            }
            out.push(drawn);
        }
    }
    table(&rows, width, out);
}
