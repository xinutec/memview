//! The model, drawn. Reads the model and changes nothing.

use crate::heat::{cache_heat, context_heat};
use crate::model::{Family, Focus, LIST_WIDTH, Model, Rank, Row, Talk, Writing, doing, model_name};
use crate::usage::{Pace, bars};
use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Position, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Clear, Paragraph};

pub fn draw(frame: &mut Frame, model: &Model) {
    let [main, status] =
        Layout::vertical([Constraint::Min(1), Constraint::Length(1)]).areas(frame.area());
    let [list, right] =
        Layout::horizontal([Constraint::Length(LIST_WIDTH), Constraint::Min(1)]).areas(main);
    sessions(frame, list, model);
    match model.talk() {
        Some(talk) => conversation(frame, right, model, talk),
        None => frame.render_widget(pane(String::new(), false), right),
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
    let whole = block.inner(area);
    frame.render_widget(block, area);
    // The usage bars over the list, and a rule under them, where there are any
    // and room for a list beneath.
    let spent = spent(model, usize::from(whole.width));
    let over = u16::try_from(spent.len()).unwrap_or(0) + 1;
    let inner = if spent.is_empty() || whole.height < over + 3 {
        whole
    } else {
        let [bars, rule, list] = Layout::vertical([
            Constraint::Length(over - 1),
            Constraint::Length(1),
            Constraint::Min(1),
        ])
        .areas(whole);
        frame.render_widget(Paragraph::new(spent), bars);
        frame.render_widget(
            Paragraph::new(Line::styled(
                "─".repeat(usize::from(rule.width)),
                Style::new().fg(Color::DarkGray),
            )),
            rule,
        );
        list
    };
    // What is typed on the list, over the rows it leaves.
    let inner = if model.filter.is_empty() || inner.height < 2 {
        inner
    } else {
        let [search, rows] =
            Layout::vertical([Constraint::Length(1), Constraint::Min(1)]).areas(inner);
        frame.render_widget(
            Paragraph::new(Line::from(vec![
                Span::styled("/ ", Style::new().fg(Color::Cyan)),
                Span::styled(
                    model.filter.clone(),
                    Style::new().add_modifier(Modifier::BOLD),
                ),
            ])),
            search,
        );
        rows
    };
    let shown = model.listed();
    let cursor = model.cursor();
    let lines: Vec<Line> = shown
        .iter()
        .enumerate()
        .skip(model.top())
        .take(inner.height as usize)
        .map(|(at, row)| {
            let under_cursor = cursor == Some(at);
            listed(row, model, inner.width as usize, under_cursor)
        })
        .collect();
    frame.render_widget(Paragraph::new(lines), inner);
}

/// The usage bars as lines of the list's width: a name, the share spent, a
/// bar with the clock marked on it, and how long the window has left.
fn spent(model: &Model, width: usize) -> Vec<Line<'static>> {
    let Some(reading) = &model.usage else {
        return Vec::new();
    };
    let now = i64::try_from(model.now).unwrap_or(i64::MAX);
    bars(reading, now, model.zone)
        .into_iter()
        .map(|bar| {
            let colour = match bar.pace {
                Pace::Even => Color::Cyan,
                Pace::Spare => Color::Green,
                Pace::Over => Color::Yellow,
                Pace::Short => Color::Red,
            };
            let label = format!("{:<7}", fitted(&bar.label, 7));
            let Some(left) = bar.left else {
                return Line::from(vec![
                    Span::raw(label),
                    Span::styled(" reset since", Style::new().fg(Color::DarkGray)),
                ]);
            };
            let pct = format!("{:>4}", format!("{}%", bar.pct));
            let left = format!("{left:>3}");
            // The name, the share, the time left, and a space each side of the bar.
            let cells = width.saturating_sub(7 + 4 + 1 + 1 + 3);
            let filled = (usize::try_from(bar.pct).unwrap_or(0) * cells + 50) / 100;
            let clock = bar
                .elapsed
                .map(|gone| ((gone * cells as f64) as usize).min(cells.saturating_sub(1)));
            let mut spans = vec![
                Span::raw(label),
                Span::styled(pct, Style::new().fg(colour)),
                Span::raw(" "),
            ];
            for cell in 0..cells {
                let (sign, style) = if clock == Some(cell) {
                    ("│", Style::new().add_modifier(Modifier::BOLD))
                } else if cell < filled.min(cells) {
                    ("█", Style::new().fg(colour))
                } else {
                    ("░", Style::new().fg(Color::DarkGray))
                };
                spans.push(Span::styled(sign, style));
            }
            spans.push(Span::raw(" "));
            spans.push(Span::styled(left, Style::new().fg(Color::DarkGray)));
            Line::from(spans)
        })
        .collect()
}

/// One session's line on the list: its mark, its name, how long ago it moved.
fn listed(row: &Row, model: &Model, width: usize, under_cursor: bool) -> Line<'static> {
    let (sign, colour) = mark(row.rank);
    // Four columns: the name, the model's family, how full the context is, how
    // long ago it moved. All but the name are as wide as they ever get, so each
    // lines up down the list.
    let icon = row
        .session
        .model
        .as_deref()
        .and_then(Family::of)
        .map_or("  ", Family::icon);
    let full = fullness(row);
    let filled = format!(
        "{:>4}",
        full.map_or_else(String::new, |full| format!("{full}%"))
    );
    let age = format!("{:>3}", ago(model.now, row.at()));
    // The mark and its space, the gap after the name, the icon and its space.
    let room = width.saturating_sub(2 + 1 + 3 + filled.len() + 1 + age.len());
    let name = fitted(&row.title(), room);
    let gap = " ".repeat(room.saturating_sub(Line::raw(name.as_str()).width()) + 1);
    let style = if under_cursor {
        Style::new().add_modifier(Modifier::REVERSED)
    } else if row.rank == Rank::Off {
        Style::new().fg(Color::DarkGray)
    } else {
        Style::new()
    };
    // The age in the colour of its prompt cache's remaining life, where the
    // session has one to lose.
    let cached = row.session.alive && row.session.context.is_some();
    let aged =
        cache_heat(model.now, row.at(), cached, model.rich).map_or(style, |heat| style.patch(heat));
    let fill = full
        .and_then(|full| context_heat(full, model.rich))
        .map_or(style, |heat| style.patch(heat));
    Line::from(vec![
        Span::styled(format!("{sign} "), style.fg(colour)),
        Span::styled(format!("{name}{gap}"), style),
        Span::styled(format!("{icon} "), style),
        Span::styled(filled, fill),
        Span::styled(" ", style),
        Span::styled(age, aged),
    ])
}

/// How full a session's context is, in percent, where both halves are known.
fn fullness(row: &Row) -> Option<u64> {
    match (row.session.context, row.session.window) {
        (Some(used), Some(window)) if window > 0 => Some(used * 100 / window),
        _ => None,
    }
}

/// One conversation: its lines, a rule, and under it the question to answer
/// or the box to type in.
fn conversation(frame: &mut Frame, area: Rect, model: &Model, talk: &Talk) {
    let row = model.open.as_deref().and_then(|id| model.row(id));
    let title = match row {
        Some(row) => {
            let mut parts = vec![row.title()];
            if let Some(model) = &row.session.model {
                parts.push(model_name(model));
            }
            if let (Some(used), Some(window)) = (row.session.context, row.session.window)
                && window > 0
            {
                parts.push(format!("{}%", used * 100 / window));
            }
            // Last, being the part of any length: it is what a narrow pane cuts.
            parts.push(doing(row));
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

    offered(frame, lines, model);

    let note = if talk.answer.writing == Writing::Note {
        " your answer in words · Enter keep · Esc drop ".to_string()
    } else if talk.answer.writing == Writing::Message {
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

/// The rows offered for what is typed, in a box over the foot of the
/// conversation, after toxxi's command menu: the name, what it takes, and
/// what it is against the right edge; the row the cursor is on marked.
fn offered(frame: &mut Frame, over: Rect, model: &Model) {
    let rows = model.suggestions();
    if rows.is_empty() || over.height < 3 {
        return;
    }
    let cursor = model.offered.min(rows.len() - 1);
    let most = usize::from(over.height - 2).min(8);
    // Scrolled so the cursor's row is among those shown.
    let top = (cursor + 1).saturating_sub(most);
    let wide = |text: &str| Line::raw(text).width();
    let names = rows.iter().map(|row| wide(&row.label)).max().unwrap_or(0);
    let inner = usize::from(over.width).saturating_sub(2);
    let lines: Vec<Line> = rows
        .iter()
        .enumerate()
        .skip(top)
        .take(most)
        .map(|(at, row)| {
            let chosen = at == cursor;
            let name = format!("{:<names$}", row.label);
            // The mark, the name, two spaces; then what it takes and what it is.
            let room = inner.saturating_sub(2 + names + 2);
            let takes = fitted(&row.takes, room / 2);
            let detail = fitted(&row.detail, room.saturating_sub(wide(&takes) + 2));
            let gap = " ".repeat(room.saturating_sub(wide(&takes) + wide(&detail)));
            let base = if chosen {
                Style::new().add_modifier(Modifier::BOLD)
            } else {
                Style::new()
            };
            Line::from(vec![
                Span::styled(if chosen { "> " } else { "  " }, base.fg(Color::Cyan)),
                Span::styled(format!("{name}  "), base.fg(Color::Cyan)),
                Span::styled(takes, base.fg(Color::Yellow)),
                Span::styled(format!("{gap}{detail}"), base),
            ])
        })
        .collect();
    let height = u16::try_from(lines.len()).unwrap_or(0) + 2;
    let area = Rect::new(over.x, over.y + over.height - height, over.width, height);
    let block = Block::bordered()
        .border_type(BorderType::Rounded)
        .border_style(Style::new().fg(Color::Cyan));
    frame.render_widget(Clear, area);
    frame.render_widget(Paragraph::new(lines).block(block), area);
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
        Focus::List if !model.filter.is_empty() => "Enter go to it · Esc all sessions",
        Focus::List => "↑↓ choose · type to search · Enter go · F1 keys · Ctrl-Q quit",
        Focus::Talk if model.answering() => "Esc list · F1 keys",
        Focus::Talk => "Enter send · PgUp/PgDn scroll · Esc list · F1 keys",
    };
    Line::raw(format!(" {} · {keys}", said.join(" · ")))
}

const KEYS: &[(&str, &str)] = &[
    ("↑ ↓ Home End", "move on the list"),
    ("type", "on the list: search it by name"),
    ("Enter  Tab", "to the conversation, to type to it"),
    ("Esc  Tab", "back to the list"),
    ("Ctrl-N  Ctrl-P", "the next, the previous conversation"),
    ("Enter", "send what is typed"),
    ("Alt-Enter  Ctrl-J", "a new line in the message"),
    ("↑  ↓", "take back a message not read; else earlier ones"),
    ("PgUp  PgDn", "a page; at the top, read earlier"),
    ("Ctrl-T", "show each command run, or fold them"),
    ("y  n", "allow or refuse what a session asks"),
    ("1-9  Enter", "pick an answer, send it"),
    ("Tab", "answer in words; on a permission, a message"),
    (
        "/  ↑ ↓  Tab",
        "a command: move among those offered, take it",
    ),
    ("Ctrl-C", "clear what is typed; quit when empty"),
    ("Ctrl-Q", "quit"),
    ("F1", "these keys"),
];

/// What each mark on the list says of its session, in the list's order.
const MARKS: &[(Rank, &str)] = &[
    (Rank::Working, "working on a turn"),
    (Rank::Waiting, "waiting for your answer"),
    (Rank::Background, "idle, a command of its own still running"),
    (Rank::Idle, "idle"),
    (Rank::Off, "not running"),
];

/// How wide the column of keys and marks is in the help.
const KEY_COLUMN: usize = 20;

fn help(frame: &mut Frame, within: Rect) {
    // As wide as its longest line, the borders and a space past it included.
    let longest = KEYS
        .iter()
        .map(|(_, what)| *what)
        .chain(MARKS.iter().map(|(_, what)| *what))
        .map(|what| Line::raw(what).width())
        .max()
        .unwrap_or(0);
    let wanted = u16::try_from(KEY_COLUMN + longest + 3).unwrap_or(u16::MAX);
    let width = wanted.min(within.width);
    let rows = KEYS.len() + 1 + MARKS.len() + 1;
    let height = (u16::try_from(rows).unwrap_or(0) + 2).min(within.height);
    let area = Rect::new(
        within.x + (within.width - width) / 2,
        within.y + (within.height - height) / 2,
        width,
        height,
    );
    let mut lines: Vec<Line> = KEYS
        .iter()
        .map(|(keys, what)| {
            Line::from(vec![
                Span::styled(
                    format!(" {keys:<w$}", w = KEY_COLUMN - 1),
                    Style::new().add_modifier(Modifier::BOLD),
                ),
                Span::raw(*what),
            ])
        })
        .collect();
    lines.push(Line::default());
    lines.extend(MARKS.iter().map(|(rank, what)| {
        let (sign, colour) = mark(*rank);
        Line::from(vec![
            Span::styled(
                format!(" {sign:<w$}", w = KEY_COLUMN - 1),
                Style::new().fg(colour),
            ),
            Span::raw(*what),
        ])
    }));
    // The model icons, on one line: the help is as tall as most screens already.
    let families: Vec<String> = Family::ALL
        .iter()
        .map(|family| format!("{} {}", family.icon(), family.name()))
        .collect();
    lines.push(Line::raw(format!(" {}", families.join("   "))));
    frame.render_widget(Clear, area);
    frame.render_widget(
        Paragraph::new(lines).block(pane(" keys and marks ".to_string(), true)),
        area,
    );
}
