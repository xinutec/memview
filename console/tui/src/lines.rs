//! The transcript as lines of a given width: what the conversation pane shows,
//! and the question under it.

use crate::markdown::{dim, head, said, wrap};
use crate::model::Answering;
use crate::transcript::{Entry, Noted, Tool, Zone};
use console::session::{Stands, Waiting};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use unicode_width::UnicodeWidthStr;

/// How many tool calls in a row fold into one line.
const A_RUN: usize = 2;

/// What an edit changes: the lines it takes out and the lines it puts in,
/// without those the two texts share at either end, at most `most` of them.
pub fn diff(before: &str, after: &str, width: usize, most: usize) -> Vec<Line<'static>> {
    let (old, new): (Vec<&str>, Vec<&str>) = (before.lines().collect(), after.lines().collect());
    let same_start = old.iter().zip(&new).take_while(|(a, b)| a == b).count();
    let same_end = old[same_start..]
        .iter()
        .rev()
        .zip(new[same_start..].iter().rev())
        .take_while(|(a, b)| a == b)
        .count();
    let gone = &old[same_start..old.len() - same_end];
    let come = &new[same_start..new.len() - same_end];
    let mut out: Vec<Line<'static>> = Vec::new();
    for (sign, lines, colour) in [("-", gone, Color::Red), ("+", come, Color::Green)] {
        for line in lines {
            out.push(Line::styled(
                format!("  {sign} {}", head(line, width.saturating_sub(4))),
                Style::new().fg(colour),
            ));
        }
    }
    if out.len() > most {
        let more = out.len() - most;
        out.truncate(most);
        out.push(Line::styled(format!("  … {more} more lines"), dim()));
    }
    out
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
    if let console::call::Call::Edit { before, after, .. } = &tool.does {
        out.extend(diff(before, after, width, 12));
        return;
    }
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

/// A run of calls as one line: how many, how they went, and the last of
/// them — unless that one is still running and is drawn under the line.
fn run(tools: &[&Tool], width: usize, last_under: bool, out: &mut Vec<Line<'static>>) {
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
    if let Some(last) = tools.last().filter(|_| !last_under) {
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
            // The run is one line whose count grows. While its newest call is
            // still running that call is drawn under it, since it is what is
            // being done now; the ones before it stay folded.
            let running = tools
                .last()
                .filter(|tool| tool.ok.is_none() && !tool.unrecorded);
            if tools.len() >= A_RUN && !expanded {
                run(&tools, width, running.is_some(), &mut out);
                if let Some(now) = running {
                    called(now, width, &mut out);
                }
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
            Stands::Held => "held for the turn's end · ↑ takes it back",
            Stands::Unread => "not read yet · ↑ takes it back",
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
pub fn card(tool: &Tool, answer: &Answering, width: usize) -> Vec<Line<'static>> {
    let ask_style = Style::new().fg(Color::Yellow).add_modifier(Modifier::BOLD);
    let mut out = Vec::new();
    let questions = tool
        .ask
        .as_ref()
        .map_or(&[][..], |ask| ask.questions.as_slice());
    let (picks, notes, question) = (&answer.picks, &answer.notes, answer.question);
    let Some(asked) = questions.get(question) else {
        // A permission: what the call would do.
        out.push(Line::styled(
            format!("? {} wants to run", tool.tool),
            ask_style,
        ));
        match &tool.does {
            console::call::Call::Edit {
                path,
                before,
                after,
                ..
            } => {
                out.push(Line::raw(format!(
                    "  {}",
                    head(path, width.saturating_sub(2))
                )));
                out.extend(diff(before, after, width, 8));
            }
            does => {
                // The command itself, not what the session says it is for.
                let what = match does {
                    console::call::Call::Bash { command, .. } => command.as_str(),
                    _ => tool.text.as_str(),
                };
                for line in wrap(what, width.saturating_sub(2)).into_iter().take(8) {
                    out.push(Line::raw(format!("  {line}")));
                }
            }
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
