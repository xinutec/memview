//! The model, drawn. Reads the model and changes nothing.

use crate::model::{Focus, LIST_WIDTH, Model, Rank, Row, Talk, doing};
use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Position, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Clear, Paragraph, Wrap};

pub fn draw(frame: &mut Frame, model: &Model) {
    let [main, status] =
        Layout::vertical([Constraint::Min(1), Constraint::Length(1)]).areas(frame.area());
    let [list, right] =
        Layout::horizontal([Constraint::Length(LIST_WIDTH), Constraint::Min(1)]).areas(main);
    sessions(frame, list, model);
    match model.talk() {
        Some(talk) => conversation(frame, right, model, talk),
        None => selected(frame, right, model),
    }
    frame.render_widget(Paragraph::new(standing(model)), status);
    if model.help {
        help(frame, main);
    }
}

/// A pane's frame: bright where the keys go.
fn pane(title: String, focused: bool) -> Block<'static> {
    let style = if focused {
        Style::new().fg(Color::Cyan)
    } else {
        Style::new().fg(Color::DarkGray)
    };
    Block::bordered().border_style(style).title(title)
}

/// The mark a session's standing is drawn with, and its colour.
fn mark(rank: Rank) -> (&'static str, Color) {
    match rank {
        Rank::Working => ("●", Color::Green),
        Rank::Waiting => ("?", Color::Yellow),
        Rank::Background => ("◐", Color::Cyan),
        Rank::Idle => ("○", Color::Reset),
        Rank::Off => ("·", Color::DarkGray),
    }
}

/// How long ago, in the shortest form that is not a lie.
fn ago(now: u64, at: u64) -> String {
    let secs = now.saturating_sub(at) / 1000;
    match secs {
        0..60 => format!("{secs}s"),
        60..3600 => format!("{}m", secs / 60),
        3600..86400 => format!("{}h", secs / 3600),
        _ => format!("{}d", secs / 86400),
    }
}

/// `text` in at most `width` columns, its end given to an ellipsis if cut.
fn fitted(text: &str, width: usize) -> String {
    if Line::raw(text).width() <= width {
        return text.to_string();
    }
    let mut kept = String::new();
    for c in text.chars() {
        if Line::raw(format!("{kept}{c}…")).width() > width {
            break;
        }
        kept.push(c);
    }
    format!("{kept}…")
}

fn sessions(frame: &mut Frame, area: Rect, model: &Model) {
    let block = pane(" sessions ".to_string(), model.focus == Focus::List);
    let inner = block.inner(area);
    frame.render_widget(block, area);
    let cursor = model.cursor();
    // Scrolled so the cursor's line is on screen.
    let height = inner.height as usize;
    let top = cursor.map_or(0, |at| at.saturating_sub(height.saturating_sub(1)));
    let lines: Vec<Line> = model
        .rows
        .iter()
        .enumerate()
        .skip(top)
        .take(height)
        .map(|(at, row)| listed(row, model.now, inner.width as usize, cursor == Some(at)))
        .collect();
    frame.render_widget(Paragraph::new(lines), inner);
}

/// One session's line on the list: its mark, its name, how long ago it moved.
fn listed(row: &Row, now: u64, width: usize, under_cursor: bool) -> Line<'static> {
    let (sign, colour) = mark(row.rank);
    let age = ago(now, row.at());
    // The mark and a space before the name; a space and the age after it.
    let room = width.saturating_sub(2 + 1 + age.len());
    let name = fitted(&row.title(), room);
    let gap = " ".repeat(room.saturating_sub(Line::raw(name.as_str()).width()) + 1);
    let style = if under_cursor {
        Style::new().add_modifier(Modifier::REVERSED)
    } else if row.rank == Rank::Off {
        Style::new().fg(Color::DarkGray)
    } else {
        Style::new()
    };
    Line::from(vec![
        Span::styled(format!("{sign} "), style.fg(colour)),
        Span::styled(format!("{name}{gap}{age}"), style),
    ])
}

/// How full a session's context is, in a few words.
fn context(row: &Row) -> Option<String> {
    let session = &row.session;
    match (session.context, session.window) {
        (Some(used), Some(window)) if window > 0 => Some(format!(
            "context {}k of {}k ({}%)",
            used / 1000,
            window / 1000,
            used * 100 / window
        )),
        (Some(used), _) => Some(format!("context {}k", used / 1000)),
        _ => None,
    }
}

/// The session under the cursor, described: what the pane shows before a
/// conversation is opened.
fn selected(frame: &mut Frame, area: Rect, model: &Model) {
    let Some(row) = model.cursor().and_then(|at| model.rows.get(at)) else {
        frame.render_widget(pane(String::new(), false), area);
        return;
    };
    let session = &row.session;
    let block = pane(format!(" {} ", row.title()), false);
    let mut lines = vec![Line::raw(session.dir.clone()), Line::raw(doing(row))];
    let model_line = [session.model.clone(), context(row)]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(" · ");
    if !model_line.is_empty() {
        lines.push(Line::raw(model_line));
    }
    if session.unread > 0 {
        lines.push(Line::raw(format!("{} unread", session.unread)));
    }
    if let Some(asked) = &session.asked {
        lines.push(Line::raw(""));
        lines.push(Line::raw(asked.clone()));
    }
    frame.render_widget(
        Paragraph::new(lines)
            .wrap(Wrap { trim: false })
            .block(block),
        area,
    );
}

/// One conversation: its lines, a rule, and under it the question to answer
/// or the box to type in.
fn conversation(frame: &mut Frame, area: Rect, model: &Model, talk: &Talk) {
    let row = model.open.as_deref().and_then(|id| model.row(id));
    let title = match row {
        Some(row) => {
            let mut parts = vec![row.title(), doing(row)];
            if let (Some(used), Some(window)) = (row.session.context, row.session.window)
                && window > 0
            {
                parts.push(format!("{}%", used * 100 / window));
            }
            format!(" {} ", parts.join(" · "))
        }
        None => " … ".to_string(),
    };
    let focused = model.focus == Focus::Talk;
    let block = pane(title, focused);
    let inner = block.inner(area);
    frame.render_widget(block, area);
    let bottom = u16::try_from(model.bottom_height()).unwrap_or(1);
    let [lines, rule, under] = Layout::vertical([
        Constraint::Min(0),
        Constraint::Length(1),
        Constraint::Length(bottom),
    ])
    .areas(inner);

    let height = lines.height as usize;
    let end = talk.lines.len().saturating_sub(talk.up);
    let start = end.saturating_sub(height);
    let shown: Vec<Line> = talk.lines[start..end].to_vec();
    // What there is sits against the rule, as a conversation does.
    let pad = height.saturating_sub(shown.len());
    let mut padded = vec![Line::default(); pad];
    padded.extend(shown);
    frame.render_widget(Paragraph::new(padded), lines);

    let note = if talk.noting {
        " your answer in words · Enter keep · Esc drop ".to_string()
    } else if talk.typing {
        " a message, not an answer · Esc back to the question ".to_string()
    } else if !talk.live {
        " reading… ".to_string()
    } else if talk.asking_earlier {
        " reading earlier… ".to_string()
    } else if talk.up > 0 {
        format!(" ↓ {} more ", talk.up)
    } else {
        String::new()
    };
    let dashes = usize::from(rule.width).saturating_sub(Line::raw(note.as_str()).width());
    frame.render_widget(
        Paragraph::new(Line::styled(
            format!("{}{note}", "─".repeat(dashes)),
            Style::new().fg(Color::DarkGray),
        )),
        rule,
    );

    if let Some(card) = model.card() {
        frame.render_widget(Paragraph::new(card), under);
        return;
    }
    let (text, cursor) = model.input.shown(usize::from(under.width));
    // The cursor's line stays in the box when more is typed than fits.
    let skip = (cursor.1 + 1).saturating_sub(usize::from(under.height));
    let typed: Vec<Line> = text
        .iter()
        .enumerate()
        .skip(skip)
        .map(|(at, line)| {
            let prompt = if at == 0 { "> " } else { "  " };
            Line::from(vec![
                Span::styled(prompt, Style::new().fg(Color::Cyan)),
                Span::raw(line.clone()),
            ])
        })
        .collect();
    frame.render_widget(Paragraph::new(typed), under);
    if focused && !model.help {
        frame.set_cursor_position(Position::new(
            under.x + 2 + u16::try_from(cursor.0).unwrap_or(0),
            under.y + u16::try_from(cursor.1 - skip).unwrap_or(0),
        ));
    }
}

/// The line under everything: what stands in the way, else what the keys do.
fn standing(model: &Model) -> Line<'static> {
    if let Some(trouble) = model.said.as_ref().or(model.trouble.as_ref()) {
        return Line::styled(format!(" {trouble}"), Style::new().fg(Color::Red));
    }
    if !model.listed {
        return Line::raw(" asking the console…");
    }
    let count = |rank| model.rows.iter().filter(|row| row.rank == rank).count();
    let plural = if model.rows.len() == 1 { "" } else { "s" };
    let mut said = vec![format!("{} session{plural}", model.rows.len())];
    for (rank, what) in [(Rank::Working, "working"), (Rank::Waiting, "asking")] {
        if count(rank) > 0 {
            said.push(format!("{} {what}", count(rank)));
        }
    }
    let keys = match model.focus {
        Focus::List => "Enter open · ? keys · q quit",
        Focus::Talk if model.answering() => "Esc list · F1 keys",
        Focus::Talk => "Enter send · PgUp/PgDn scroll · Esc list · F1 keys",
    };
    Line::raw(format!(" {} · {keys}", said.join(" · ")))
}

const KEYS: &[(&str, &str)] = &[
    ("j k ↑ ↓ g G", "move on the list"),
    ("Enter  l  Tab", "open the conversation"),
    ("Esc", "back to the list"),
    ("Ctrl-N  Ctrl-P", "the next, the previous conversation"),
    ("Enter", "send what is typed"),
    ("Alt-Enter  Ctrl-J", "a new line in the message"),
    ("PgUp  PgDn", "scroll; at the top, read earlier"),
    ("Ctrl-T", "tool calls one by one, or folded"),
    ("y  n", "allow or refuse what a session asks"),
    ("1-9  Enter", "pick an answer, send it"),
    (
        "Tab",
        "write an answer in words; on a permission, a message",
    ),
    ("Ctrl-C", "clear what is typed; quit when empty"),
    ("q", "quit, from the list"),
];

fn help(frame: &mut Frame, within: Rect) {
    let width = 62.min(within.width);
    let height = (u16::try_from(KEYS.len()).unwrap_or(0) + 2).min(within.height);
    let area = Rect::new(
        within.x + (within.width - width) / 2,
        within.y + (within.height - height) / 2,
        width,
        height,
    );
    let lines: Vec<Line> = KEYS
        .iter()
        .map(|(keys, what)| {
            Line::from(vec![
                Span::styled(
                    format!(" {keys:<19}"),
                    Style::new().add_modifier(Modifier::BOLD),
                ),
                Span::raw(*what),
            ])
        })
        .collect();
    frame.render_widget(Clear, area);
    frame.render_widget(
        Paragraph::new(lines).block(pane(" keys ".to_string(), true)),
        area,
    );
}
