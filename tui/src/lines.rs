//! The transcript as lines of a given width: what the conversation pane shows.

use crate::transcript::{Entry, Noted, Tool, Zone};
use console::session::{Stands, Waiting};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

/// How many tool calls in a row fold into one line.
const A_RUN: usize = 2;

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
fn head(text: &str, width: usize) -> String {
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

fn dim() -> Style {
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

/// The model's words: headings bold, fenced code set apart, tables aligned.
fn said(text: &str, width: usize, out: &mut Vec<Line<'static>>) {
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
        for line in wrap(paragraph, room) {
            out.push(if fenced {
                Line::styled(format!("{indent}{line}"), style)
            } else {
                emphasised(&line, style)
            });
        }
    }
    table(&rows, width, out);
}

/// What the person said, behind a bar.
fn asked(text: &str, width: usize, style: Style, out: &mut Vec<Line<'static>>) {
    for line in wrap(text.trim_end(), width.saturating_sub(2)) {
        out.push(Line::from(vec![
            Span::styled("▌ ", style),
            Span::styled(line, style.add_modifier(Modifier::BOLD)),
        ]));
    }
}

/// The mark a call's standing is drawn with.
fn standing(tool: &Tool) -> (&'static str, Style) {
    if tool.pending() {
        return (
            "?",
            Style::new().fg(Color::Yellow).add_modifier(Modifier::BOLD),
        );
    }
    if tool
        .ask
        .as_ref()
        .is_some_and(|ask| ask.allowed == Some(false))
    {
        return ("⊘", Style::new().fg(Color::Red));
    }
    match tool.ok {
        Some(true) => ("✓", Style::new().fg(Color::Green)),
        Some(false) => ("✗", Style::new().fg(Color::Red)),
        None if tool.unrecorded => ("·", dim()),
        None => ("…", Style::new().fg(Color::Yellow)),
    }
}

fn called(tool: &Tool, width: usize, out: &mut Vec<Line<'static>>) {
    let (mark, style) = standing(tool);
    let name = format!("{} ", tool.tool);
    let room = width.saturating_sub(2 + name.width());
    let mut spans = vec![
        Span::styled(format!("{mark} "), style),
        Span::styled(name, Style::new().add_modifier(Modifier::BOLD)),
        Span::raw(head(&tool.text, room)),
    ];
    if tool.diverged {
        spans.push(Span::styled(
            " (not as predicted)",
            Style::new().fg(Color::Red),
        ));
    }
    out.push(Line::from(spans));
    // The first line of what it returned, as the phone shows under a call.
    let returned = tool.detail.trim();
    if !returned.is_empty() {
        let style = if tool.ok == Some(false) {
            Style::new().fg(Color::Red)
        } else {
            dim()
        };
        out.push(Line::styled(
            format!("  {}", head(returned, width.saturating_sub(2))),
            style,
        ));
    }
}

/// A run of calls as one line: how many, and how they went.
fn run(tools: &[&Tool], width: usize, out: &mut Vec<Line<'static>>) {
    let failed = tools.iter().filter(|tool| tool.ok == Some(false)).count();
    let running = tools
        .iter()
        .filter(|tool| tool.ok.is_none() && !tool.unrecorded)
        .count();
    let mut text = format!("▸ {} calls", tools.len());
    if failed > 0 {
        text.push_str(&format!(" · {failed} failed"));
    }
    if running > 0 {
        text.push_str(&format!(" · {running} running"));
    }
    if let Some(last) = tools.last() {
        let room = width.saturating_sub(text.width() + 3 + last.tool.width() + 1);
        text.push_str(&format!(" · {} {}", last.tool, head(&last.text, room)));
    }
    let style = if failed > 0 {
        Style::new().fg(Color::Red)
    } else {
        dim()
    };
    out.push(Line::styled(text, style));
}

/// A line of its own across the pane: a day, a turn's end.
fn across(text: &str, width: usize) -> Line<'static> {
    let side = width.saturating_sub(text.width() + 2) / 2;
    Line::styled(
        format!("{} {text} {}", "─".repeat(side), "─".repeat(side)),
        dim(),
    )
}

/// The whole conversation, and under it what waits to enter it.
pub fn laid(
    entries: &[Entry],
    waiting: &[Waiting],
    width: usize,
    expanded: bool,
    zone: Zone,
) -> Vec<Line<'static>> {
    let mut out: Vec<Line<'static>> = Vec::new();
    let mut at = 0;
    while at < entries.len() {
        // Calls in a row, none of them waiting for an answer.
        let settled = |entry: &Entry| matches!(entry, Entry::Tool(tool) if !tool.pending());
        let end = at
            + entries[at..]
                .iter()
                .take_while(|entry| settled(entry))
                .count();
        if end > at {
            let tools: Vec<&Tool> = entries[at..end]
                .iter()
                .filter_map(|entry| match entry {
                    Entry::Tool(tool) => Some(tool.as_ref()),
                    _ => None,
                })
                .collect();
            // A run with a call still running stays open: the newest calls
            // are the ones being made now.
            let running = tools
                .iter()
                .any(|tool| tool.ok.is_none() && !tool.unrecorded);
            if tools.len() >= A_RUN && !expanded && !running {
                run(&tools, width, &mut out);
            } else {
                for tool in tools {
                    called(tool, width, &mut out);
                }
            }
            out.push(Line::default());
            at = end;
            continue;
        }
        match &entries[at] {
            Entry::Said { text, .. } => said(text, width, &mut out),
            Entry::Asked { text, at: when, .. } => {
                let style = Style::new().fg(Color::Cyan);
                asked(text, width, style, &mut out);
                if let Some(when) = when {
                    out.push(Line::styled(format!("  {}", zone.clock(*when)), dim()));
                }
            }
            Entry::Shown { pictures, text, .. } => {
                let style = Style::new().fg(Color::Cyan);
                let shown = format!(
                    "[{} picture{}]",
                    pictures.len(),
                    if pictures.len() == 1 { "" } else { "s" }
                );
                asked(&format!("{shown} {text}"), width, style, &mut out);
            }
            Entry::Tool(tool) => called(tool, width, &mut out),
            Entry::Note {
                kind,
                text,
                at: when,
            } => match kind {
                Noted::Day => out.push(across(text, width)),
                Noted::Turn => {
                    let clock =
                        when.map_or_else(String::new, |when| format!("{} · ", zone.clock(when)));
                    out.push(Line::styled(format!("{clock}{text}"), dim()));
                }
                Noted::Note => {
                    for line in wrap(text, width) {
                        out.push(Line::styled(line, dim().add_modifier(Modifier::ITALIC)));
                    }
                }
            },
        }
        out.push(Line::default());
        at += 1;
    }
    for message in waiting {
        let how = match message.stands {
            Stands::Held => "held for the turn's end",
            Stands::Unread => "not read yet",
            Stands::Read | Stands::Dropped => continue,
        };
        asked(&message.text, width, dim(), &mut out);
        out.push(Line::styled(format!("  {how}"), dim()));
        out.push(Line::default());
    }
    // No blank line under the last thing said.
    if out.last().is_some_and(|line| line.width() == 0) {
        out.pop();
    }
    out
}

/// A question the session is blocked on, as the box under the conversation
/// shows it: what is asked, the choices, and the keys.
pub fn card(
    tool: &Tool,
    picks: &[Vec<usize>],
    notes: &[String],
    question: usize,
    width: usize,
) -> Vec<Line<'static>> {
    let ask_style = Style::new().fg(Color::Yellow).add_modifier(Modifier::BOLD);
    let mut out = Vec::new();
    let questions = tool
        .ask
        .as_ref()
        .map_or(&[][..], |ask| ask.questions.as_slice());
    let Some(asked) = questions.get(question) else {
        // A permission: what the call would do.
        out.push(Line::styled(
            format!("? {} wants to run", tool.tool),
            ask_style,
        ));
        let what = match &tool.does {
            console::call::Call::Edit {
                path,
                before,
                after,
                ..
            } => format!(
                "{path}\n- {}\n+ {}",
                head(before, width),
                head(after, width)
            ),
            console::call::Call::Bash { command, .. } => command.clone(),
            _ => tool.text.clone(),
        };
        for line in wrap(&what, width.saturating_sub(2)).into_iter().take(8) {
            out.push(Line::raw(format!("  {line}")));
        }
        out.push(Line::styled(
            "y allow · n refuse · Tab type a message instead",
            dim(),
        ));
        return out;
    };
    let which = if questions.len() > 1 {
        format!(" ({} of {})", question + 1, questions.len())
    } else {
        String::new()
    };
    for line in wrap(&format!("? {}{which}", asked.question), width) {
        out.push(Line::styled(line, ask_style));
    }
    let picked = picks.get(question).map_or(&[][..], Vec::as_slice);
    for (at, option) in asked.options.iter().enumerate().take(9) {
        let mark = if picked.contains(&at) { "●" } else { "○" };
        let text = if option.description.is_empty() {
            option.label.clone()
        } else {
            format!("{} — {}", option.label, option.description)
        };
        let style = if picked.contains(&at) {
            Style::new().add_modifier(Modifier::BOLD)
        } else {
            Style::new()
        };
        out.push(Line::styled(
            format!("{mark} {} {}", at + 1, head(&text, width.saturating_sub(4))),
            style,
        ));
    }
    let many = if asked.multi_select {
        "1-9 pick several"
    } else {
        "1-9 pick"
    };
    if let Some(note) = notes.get(question).filter(|note| !note.is_empty()) {
        out.push(Line::styled(
            format!("✎ {}", head(note, width.saturating_sub(2))),
            Style::new().fg(Color::Cyan),
        ));
    }
    let other = if questions.len() > 1 {
        " · ←/→ other question"
    } else {
        ""
    };
    out.push(Line::styled(
        format!("{many}{other} · Tab write an answer · Enter send · n refuse"),
        dim(),
    ));
    out
}
