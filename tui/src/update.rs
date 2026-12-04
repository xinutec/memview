//! What each message changes. No IO here: what is to be done is returned.

use crate::model::{Focus, Model};
use crate::msg::{Cmd, Msg, Step, Streamed};
use console::protocol::Reply;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers};

pub fn update(model: &mut Model, msg: Msg) -> Step {
    let step = changed(model, msg);
    model.arrange();
    step
}

fn redraw() -> Step {
    Step {
        cmds: Vec::new(),
        redraw: true,
    }
}

fn then(cmds: Vec<Cmd>) -> Step {
    Step { cmds, redraw: true }
}

fn changed(model: &mut Model, msg: Msg) -> Step {
    match msg {
        Msg::Key(key) => key_pressed(model, key),
        Msg::Paste(text) => {
            if model.focus == Focus::Talk && !model.answering() {
                model.input.insert_str(&text);
                redraw()
            } else {
                Step::default()
            }
        }
        Msg::Listed(Ok(overview)) => {
            model.list(*overview);
            redraw()
        }
        Msg::Listed(Err(why)) => {
            let redraw = model.trouble.as_ref() != Some(&why);
            model.trouble = Some(why);
            Step {
                cmds: Vec::new(),
                redraw,
            }
        }
        Msg::Resized(columns, rows) => {
            model.size = (columns, rows);
            redraw()
        }
        // Ages are drawn against the moment, so a tick redraws. A stream that
        // ended is followed again from where it had got to.
        Msg::Tick(now) => {
            model.now = now;
            let mut cmds = vec![Cmd::List];
            if let Some(id) = model.open.clone()
                && let Some(talk) = model.talks.get_mut(&id)
                && !talk.following
            {
                talk.following = true;
                cmds.push(Cmd::Open {
                    session: id,
                    after: talk.seen,
                });
            }
            then(cmds)
        }
        Msg::Stream(id, said) => {
            let shown = model.open.as_deref() == Some(id.as_str());
            if let Streamed::Closed(why) = &said
                && shown
            {
                model.said = Some(format!("the stream ended: {why}"));
            }
            model.stream(&id, said);
            Step {
                cmds: Vec::new(),
                redraw: shown,
            }
        }
        Msg::Earlier(id, Ok(page)) => {
            model.earlier(&id, page);
            redraw()
        }
        Msg::Earlier(id, Err(why)) => {
            if let Some(talk) = model.talks.get_mut(&id) {
                talk.asking_earlier = false;
            }
            model.said = Some(why);
            redraw()
        }
        Msg::Sent {
            outcome: Ok(()), ..
        }
        | Msg::Decided(Ok(())) => Step::default(),
        // What was not sent goes back in the box, unless more was typed since.
        Msg::Sent {
            text,
            outcome: Err(why),
        } => {
            if model.input.is_empty() {
                model.input.insert_str(&text);
            }
            model.said = Some(format!("not sent: {why}"));
            redraw()
        }
        Msg::Decided(Err(why)) => {
            model.said = Some(format!("not answered: {why}"));
            redraw()
        }
    }
}

/// Put the session the cursor is on on screen and follow it.
fn open(model: &mut Model) -> Step {
    let Some(id) = model.selected.clone() else {
        return Step::default();
    };
    model.focus = Focus::Talk;
    let changed = model.show(&id);
    let talk = model.talks.entry(id.clone()).or_default();
    if !changed && talk.following {
        return redraw();
    }
    talk.following = true;
    then(vec![Cmd::Open {
        session: id,
        after: talk.seen,
    }])
}

/// Scroll the conversation by `lines`, up when positive, and ask for the page
/// before what is held once the top is reached.
fn scroll(model: &mut Model, lines: isize) -> Step {
    let height = model.talk_height();
    let Some(id) = model.open.clone() else {
        return Step::default();
    };
    let Some(talk) = model.talks.get_mut(&id) else {
        return Step::default();
    };
    let most = talk.lines.len().saturating_sub(height);
    talk.up = talk.up.saturating_add_signed(lines).min(most);
    if lines > 0 && talk.up == most && talk.from > 0 && !talk.asking_earlier {
        talk.asking_earlier = true;
        return then(vec![Cmd::Earlier {
            session: id,
            before: talk.from,
        }]);
    }
    redraw()
}

fn key_pressed(model: &mut Model, key: KeyEvent) -> Step {
    // A terminal that reports releases sends each key twice.
    if key.kind == KeyEventKind::Release {
        return Step::default();
    }
    let quit = Step {
        cmds: vec![Cmd::Quit],
        redraw: false,
    };
    let had_said = model.said.take().is_some();
    if model.help {
        model.help = false;
        return redraw();
    }
    let control = key.modifiers.contains(KeyModifiers::CONTROL);
    let page = isize::try_from(model.talk_height().saturating_sub(2).max(1)).unwrap_or(1);
    let mut step = match key.code {
        KeyCode::F(1) => {
            model.help = true;
            redraw()
        }
        KeyCode::PageUp => scroll(model, page),
        KeyCode::PageDown => scroll(model, -page),
        KeyCode::Char('t') if control => {
            model.expanded = !model.expanded;
            redraw()
        }
        KeyCode::Char('n') if control => {
            model.step(1);
            open(model)
        }
        KeyCode::Char('p') if control => {
            model.step(-1);
            open(model)
        }
        _ if model.focus == Focus::List => list_key(model, key, quit),
        _ if model.answering() => answer_key(model, key),
        _ => typing_key(model, key, quit),
    };
    step.redraw |= had_said;
    step
}

fn list_key(model: &mut Model, key: KeyEvent, quit: Step) -> Step {
    let moved = |redraw| Step {
        cmds: Vec::new(),
        redraw,
    };
    match key.code {
        KeyCode::Char('c') if key.modifiers.contains(KeyModifiers::CONTROL) => quit,
        KeyCode::Char('q') => quit,
        KeyCode::Char('?') => {
            model.help = true;
            redraw()
        }
        KeyCode::Down | KeyCode::Char('j') => moved(model.step(1)),
        KeyCode::Up | KeyCode::Char('k') => moved(model.step(-1)),
        KeyCode::Home | KeyCode::Char('g') => moved(model.step(isize::MIN)),
        KeyCode::End | KeyCode::Char('G') => moved(model.step(isize::MAX)),
        KeyCode::Enter | KeyCode::Right | KeyCode::Char('l') | KeyCode::Tab => open(model),
        KeyCode::Char('t') => {
            model.expanded = !model.expanded;
            redraw()
        }
        _ => Step::default(),
    }
}

/// Answer the open question with `reply`, allowed or refused.
fn decide(model: &mut Model, allow: bool, reply: Reply) -> Step {
    let Some(session) = model.open.clone() else {
        return Step::default();
    };
    let Some(ask) = model
        .talk()
        .and_then(|talk| talk.ask())
        .and_then(|tool| tool.ask.as_ref())
        .map(|ask| ask.id.clone())
    else {
        return Step::default();
    };
    if let Some(talk) = model.talk_mut() {
        talk.forget_answer();
    }
    then(vec![Cmd::Decide {
        session,
        ask,
        allow,
        reply,
    }])
}

fn answer_key(model: &mut Model, key: KeyEvent) -> Step {
    let choosing = model
        .talk()
        .and_then(|talk| talk.ask())
        .and_then(|tool| tool.ask.as_ref())
        .is_some_and(|ask| !ask.questions.is_empty());
    match key.code {
        KeyCode::Esc => {
            model.focus = Focus::List;
            redraw()
        }
        // On a choice, words are an answer to it: a note on the question. On
        // a permission there is nothing to note, and they are a message.
        KeyCode::Tab | KeyCode::Char('i') => {
            let held = model.talk_mut().and_then(|talk| {
                if !choosing {
                    talk.typing = true;
                    return None;
                }
                talk.noting = true;
                talk.notes.get(talk.question).cloned()
            });
            if let Some(note) = held
                && model.input.is_empty()
            {
                model.input.insert_str(&note);
            }
            redraw()
        }
        KeyCode::Char('n') => decide(model, false, Reply::default()),
        KeyCode::Char('y') if !choosing => decide(model, true, Reply::default()),
        KeyCode::Left | KeyCode::Right if choosing => {
            let Some(talk) = model.talk_mut() else {
                return Step::default();
            };
            let asked = talk
                .ask()
                .and_then(|tool| tool.ask.as_ref())
                .map_or(0, |ask| ask.questions.len());
            let by = if key.code == KeyCode::Left { -1 } else { 1 };
            talk.question = talk
                .question
                .saturating_add_signed(by)
                .min(asked.saturating_sub(1));
            redraw()
        }
        KeyCode::Char(digit @ '1'..='9') if choosing => {
            let option = digit as usize - '1' as usize;
            let Some(talk) = model.talk_mut() else {
                return Step::default();
            };
            let at = talk.question;
            let Some((asked, several, options)) = talk
                .ask()
                .and_then(|tool| tool.ask.as_ref())
                .and_then(|ask| {
                    let question = ask.questions.get(at)?;
                    Some((
                        ask.questions.len(),
                        question.multi_select,
                        question.options.len(),
                    ))
                })
            else {
                return Step::default();
            };
            if option >= options {
                return Step::default();
            }
            if talk.picks.len() <= at {
                talk.picks.resize(at + 1, Vec::new());
            }
            let picked = &mut talk.picks[at];
            match picked.iter().position(|held| *held == option) {
                Some(held) => {
                    picked.remove(held);
                }
                None if several => picked.push(option),
                None => {
                    *picked = vec![option];
                    // One answer to this one: on to the next asked with it.
                    talk.question = (at + 1).min(asked - 1);
                }
            }
            redraw()
        }
        // Whatever is picked is the answer: a question may be left without one.
        KeyCode::Enter if choosing => match model.answer() {
            Some(reply) => decide(model, true, reply),
            None => Step::default(),
        },
        _ => Step::default(),
    }
}

/// Keys while a note on a question is typed: Enter keeps it and goes on to
/// the next question, Esc drops what was typed. `None` for any other key,
/// which edits the note as it would a message.
fn noting_key(model: &mut Model, key: KeyEvent) -> Option<Step> {
    if !model.talk().is_some_and(|talk| talk.noting) {
        return None;
    }
    let keep = match key.code {
        KeyCode::Enter if !key.modifiers.contains(KeyModifiers::ALT) => true,
        KeyCode::Esc => false,
        _ => return None,
    };
    let typed = model.input.take();
    let talk = model.talk_mut()?;
    talk.noting = false;
    if keep {
        let at = talk.question;
        if talk.notes.len() <= at {
            talk.notes.resize(at + 1, String::new());
        }
        talk.notes[at] = typed.trim().to_string();
        talk.question = (at + 1).min(talk.asked().saturating_sub(1));
    }
    Some(redraw())
}

fn typing_key(model: &mut Model, key: KeyEvent, quit: Step) -> Step {
    if let Some(step) = noting_key(model, key) {
        return step;
    }
    let control = key.modifiers.contains(KeyModifiers::CONTROL);
    let alt = key.modifiers.contains(KeyModifiers::ALT);
    let input = &mut model.input;
    match key.code {
        KeyCode::Char('c') if control => {
            if input.is_empty() {
                return quit;
            }
            input.take();
        }
        KeyCode::Esc => {
            // Back to the question, where one waits; else to the list.
            match model.talk_mut() {
                Some(talk) if talk.typing => talk.typing = false,
                _ => model.focus = Focus::List,
            }
        }
        KeyCode::Enter if alt => input.insert('\n'),
        KeyCode::Char('j') if control => input.insert('\n'),
        KeyCode::Enter => {
            let Some(session) = model.open.clone() else {
                return Step::default();
            };
            if input.text.trim().is_empty() {
                return Step::default();
            }
            let text = input.take();
            let message = model.message_id();
            // Sent while a question waits, the question is what shows again.
            if let Some(talk) = model.talk_mut() {
                talk.up = 0;
                talk.typing = false;
            }
            return then(vec![Cmd::Send {
                session,
                text,
                message,
            }]);
        }
        KeyCode::Char('a') if control => input.home(),
        KeyCode::Char('e') if control => input.end(),
        KeyCode::Char('u') if control => input.delete_line(),
        KeyCode::Char('w') if control => input.delete_word(),
        KeyCode::Backspace if alt => input.delete_word(),
        KeyCode::Backspace => input.backspace(),
        KeyCode::Delete => input.delete(),
        KeyCode::Left => input.left(),
        KeyCode::Right => input.right(),
        KeyCode::Home => input.home(),
        KeyCode::End => input.end(),
        KeyCode::Char(c) if !control => input.insert(c),
        _ => return Step::default(),
    }
    redraw()
}
