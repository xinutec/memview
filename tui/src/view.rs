//! The model, drawn. Reads the model and changes nothing.

use crate::model::{Model, Rank, Row};
use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Paragraph, Wrap};

/// How wide the list of sessions is, borders included.
const LIST_WIDTH: u16 = 30;

pub fn draw(frame: &mut Frame, model: &Model) {
    let [main, status] =
        Layout::vertical([Constraint::Min(1), Constraint::Length(1)]).areas(frame.area());
    let [list, detail] =
        Layout::horizontal([Constraint::Length(LIST_WIDTH), Constraint::Min(1)]).areas(main);
    sessions(frame, list, model);
    selected(frame, detail, model);
    frame.render_widget(Paragraph::new(standing(model)), status);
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
    let block = Block::bordered().title(" sessions ");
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

/// What a session is doing, in a sentence.
fn doing(row: &Row) -> String {
    let session = &row.session;
    match row.rank {
        Rank::Working => format!("working: {}", session.busy.as_deref().unwrap_or("")),
        Rank::Waiting if session.waiting == 1 => "asking a question".to_string(),
        Rank::Waiting => format!("asking {} questions", session.waiting),
        Rank::Background => format!("idle, {} running in the background", session.background),
        Rank::Idle => "idle".to_string(),
        Rank::Off => "not running".to_string(),
    }
}

fn selected(frame: &mut Frame, area: Rect, model: &Model) {
    let Some(row) = model.cursor().and_then(|at| model.rows.get(at)) else {
        frame.render_widget(Block::bordered(), area);
        return;
    };
    let session = &row.session;
    let block = Block::bordered().title(format!(" {} ", row.title()));
    let mut lines = vec![Line::raw(session.dir.clone()), Line::raw(doing(row))];
    let context = match (session.context, session.window) {
        (Some(used), Some(window)) if window > 0 => Some(format!(
            "context {}k of {}k ({}%)",
            used / 1000,
            window / 1000,
            used * 100 / window
        )),
        (Some(used), _) => Some(format!("context {}k", used / 1000)),
        _ => None,
    };
    let model_line = [session.model.clone(), context]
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

/// The line under everything: what stands in the way, else how many sessions
/// there are and what the keys do.
fn standing(model: &Model) -> Line<'static> {
    if let Some(trouble) = &model.trouble {
        return Line::styled(format!(" {trouble}"), Style::new().fg(Color::Red));
    }
    if !model.listed {
        return Line::raw(" asking the console…");
    }
    let count = |rank| model.rows.iter().filter(|row| row.rank == rank).count();
    let mut said = vec![format!("{} sessions", model.rows.len())];
    for (rank, what) in [(Rank::Working, "working"), (Rank::Waiting, "asking")] {
        if count(rank) > 0 {
            said.push(format!("{} {what}", count(rank)));
        }
    }
    Line::raw(format!(" {} · j/k move · q quit", said.join(" · ")))
}
