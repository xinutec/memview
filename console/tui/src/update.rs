//! What each message changes. No IO here: what is to be done is returned.

use crate::model::{Answering, Focus, Model, Recalled, Talk, Writing};
use crate::msg::{Cmd, Msg, Step, Streamed};
use console::protocol::Reply;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers};

fn quit() -> Step {
    Step {
        cmds: vec![Cmd::Quit],
        redraw: false,
    }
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

pub fn update(model: &mut Model, msg: Msg) -> Step {
    let step = changed(model, msg);
    // Whatever changed the box, the draft follows: typing, a message taken
    // back or brought back, one that failed to send.
    model.keep_draft();
    step
}

/// Pasted text as the box holds it. A terminal pastes a line break as a
/// carriage return, which the box counted as a column and drew as nothing; a
/// tab, which the box cannot place, is four spaces.
fn pasted(text: &str) -> String {
    text.replace("\r\n", "\n")
        .replace('\r', "\n")
        .replace('\t', "    ")
        .chars()
        .filter(|c| *c == '\n' || !c.is_control())
        .collect()
}

fn changed(model: &mut Model, msg: Msg) -> Step {
    match msg {
        Msg::Key(key) => key_pressed(model, key),
        Msg::Paste(text) => {
            if model.focus == Focus::Talk && !model.answering() {
                model.input.insert_str(&pasted(&text));
                redraw()
            } else {
                Step::default()
            }
        }
        // The first list puts its first session's conversation on screen.
        Msg::Listed(Ok(overview)) => {
            model.list(*overview);
            if model.open.is_none() {
                let mut step = show(model);
                step.redraw = true;
                return step;
            }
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
            let mut cmds = vec![
                Cmd::List,
                Cmd::SyncDrafts {
                    since: model.drafts_since,
                    push: model.unsent_drafts(),
                },
            ];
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
            let noting = model
                .talk()
                .is_some_and(|talk| talk.answer.writing == Writing::Note);
            if let Streamed::Closed(why) = &said
                && shown
            {
                model.said = Some(format!("the stream ended: {why}"));
            }
            model.stream(&id, said);
            // A question settled elsewhere ends the note on it: the box is the
            // draft again, not the note.
            if shown
                && noting
                && model
                    .talk()
                    .is_some_and(|talk| talk.answer.writing != Writing::Note)
            {
                model.load_draft();
            }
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
        Msg::TakenBack {
            session,
            id,
            text,
            outcome,
        } => {
            if let Some(talk) = model.talks.get_mut(&session) {
                talk.taking = None;
                if outcome.is_ok() {
                    talk.took_back(&id);
                }
            }
            match outcome {
                // Its words go before whatever is typed, the cursor after them.
                Ok(()) => {
                    let typed = model.input.take();
                    model.input.insert_str(&text);
                    let at = model.input.at;
                    if !typed.is_empty() {
                        model.input.insert_str(&format!("\n\n{typed}"));
                        model.input.at = at;
                    }
                }
                Err(why) => model.said = Some(format!("not taken back: {why}")),
            }
            redraw()
        }
        Msg::Drafted {
            documents,
            checkpoint,
        } => {
            model.drafted(documents, checkpoint);
            redraw()
        }
        // Said only when words were being saved: a runner that cannot be
        // reached for drafts cannot be reached for the list either, which says so.
        Msg::DraftsFailed { unsent, why } => {
            if unsent.is_empty() {
                return Step::default();
            }
            model.unsent.extend(unsent);
            model.said = Some(format!("draft not saved: {why}"));
            redraw()
        }
        Msg::Commands(id, commands) => {
            if let Some(talk) = model.talks.get_mut(&id) {
                talk.commands = commands.map(|commands| *commands);
            }
            redraw()
        }
        // Rested since the last move, and not since an earlier one.
        Msg::Rested(moved) if moved == model.moved => show(model),
        Msg::Rested(_) => Step::default(),
        Msg::Decided(Err(why)) => {
            model.said = Some(format!("not answered: {why}"));
            redraw()
        }
    }
}

/// Put the conversation of the session under the cursor on screen and follow
/// it: the pane beside the list always shows the session the cursor is on.
fn show(model: &mut Model) -> Step {
    let Some(id) = model.selected.clone() else {
        return Step::default();
    };
    let changed = model.show(&id);
    let talk = model.talks.entry(id.clone()).or_default();
    if !changed && talk.following {
        return redraw();
    }
    talk.following = true;
    let mut cmds = vec![Cmd::Open {
        session: id.clone(),
        after: talk.seen,
    }];
    if talk.commands.is_none() {
        cmds.push(Cmd::Commands { session: id });
    }
    then(cmds)
}

/// Move the keys to the conversation of the session under the cursor, the
/// search put away: the whole list is back, the cursor on the session gone to.
fn open(model: &mut Model) -> Step {
    if model.cursor().is_none() {
        return Step::default();
    }
    model.filter.clear();
    model.focus = Focus::Talk;
    show(model)
}

/// Scroll the conversation by `lines`, up when positive, and ask for the page
/// before what is held once the top is reached.
fn scroll(model: &mut Model, lines: isize) -> Step {
    model.arrange();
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
    let control = key.modifiers.contains(KeyModifiers::CONTROL);
    // From anywhere, whatever is typed.
    if control && key.code == KeyCode::Char('q') {
        return quit();
    }
    let had_said = model.said.take().is_some();
    if model.help {
        model.help = false;
        return redraw();
    }
    let page = isize::try_from(model.talk_height().saturating_sub(2).max(1)).unwrap_or(1);
    let mut step = match key.code {
        KeyCode::F(1) => {
            model.help = true;
            redraw()
        }
        KeyCode::PageUp | KeyCode::PageDown if model.focus == Focus::List => list_key(model, key),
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
        _ if model.focus == Focus::List => list_key(model, key),
        _ if model.answering() => answer_key(model, key),
        _ => typing_key(model, key),
    };
    step.redraw |= had_said;
    step
}

fn list_key(model: &mut Model, key: KeyEvent) -> Step {
    // The cursor moved: the list says so at once, and the conversation beside
    // it follows once the cursor rests, so that going down the list draws the
    // list alone. Over ssh the big pane is what is slow to draw.
    let moved = |model: &mut Model, by: isize| {
        if !model.step(by) {
            return Step::default();
        }
        model.moved += 1;
        then(vec![Cmd::Rest { moved: model.moved }])
    };
    let control = key.modifiers.contains(KeyModifiers::CONTROL);
    let page = isize::try_from(model.list_height().saturating_sub(1).max(1)).unwrap_or(1);
    match key.code {
        KeyCode::Char('c') if control => quit(),
        KeyCode::Down => moved(model, 1),
        KeyCode::Up => moved(model, -1),
        // A page keeps the line it leaves on screen.
        KeyCode::PageUp => moved(model, -page),
        KeyCode::PageDown => moved(model, page),
        KeyCode::Home => moved(model, isize::MIN),
        KeyCode::End => moved(model, isize::MAX),
        KeyCode::Enter | KeyCode::Right | KeyCode::Tab => open(model),
        // What is typed on the list searches it: no letter is a command. The
        // cursor stays on its session while that still shows, else goes to
        // the first that does.
        KeyCode::Char(c) if !control => {
            model.filter.push(c);
            narrowed(model)
        }
        KeyCode::Backspace if !model.filter.is_empty() => {
            model.filter.pop();
            narrowed(model)
        }
        KeyCode::Esc if !model.filter.is_empty() => {
            model.filter.clear();
            narrowed(model)
        }
        _ => Step::default(),
    }
}

/// The search on the list changed: the cursor is on a row that shows, and
/// the conversation beside the list follows it once it rests.
fn narrowed(model: &mut Model) -> Step {
    if model.cursor().is_none() {
        model.step(0);
    }
    if model.cursor().is_none() {
        // Nothing has that name: an empty list, and the pane as it was.
        return redraw();
    }
    model.moved += 1;
    then(vec![Cmd::Rest { moved: model.moved }])
}

/// Answer the open question with `reply`, allowed or refused.
fn decide(model: &mut Model, allow: bool, reply: Reply) -> Step {
    let Some(session) = model.open.clone() else {
        return Step::default();
    };
    let Some(talk) = model.talk_mut() else {
        return Step::default();
    };
    let Some(ask) = talk
        .ask()
        .and_then(|tool| tool.ask.as_ref())
        .map(|ask| ask.id.clone())
    else {
        return Step::default();
    };
    talk.answer = Answering::default();
    then(vec![Cmd::Decide {
        session,
        ask,
        allow,
        reply,
    }])
}

/// Keys while a question waits and nothing is being typed.
fn answer_key(model: &mut Model, key: KeyEvent) -> Step {
    let Some(talk) = model.talk_mut() else {
        return Step::default();
    };
    let asked = talk.asked();
    let choosing = asked > 0;
    match key.code {
        KeyCode::Esc => model.focus = Focus::List,
        // On a choice, words are an answer to it: a note on the question. On
        // a permission there is nothing to note, and they are a message.
        KeyCode::Tab if choosing => {
            talk.answer.writing = Writing::Note;
            let noted = talk.answer.noted().to_string();
            model.input.take();
            model.input.insert_str(&noted);
        }
        KeyCode::Tab => talk.answer.writing = Writing::Message,
        KeyCode::Char('n') => return decide(model, false, Reply::default()),
        KeyCode::Char('y') if !choosing => return decide(model, true, Reply::default()),
        KeyCode::Left if choosing => talk.answer.turn(-1, asked),
        KeyCode::Right if choosing => talk.answer.turn(1, asked),
        KeyCode::Char(digit @ '1'..='9') if choosing => {
            let option = digit as usize - '1' as usize;
            let question = talk
                .ask()
                .and_then(|tool| tool.ask.as_ref())
                .and_then(|ask| ask.questions.get(talk.answer.question));
            let Some((several, options)) =
                question.map(|question| (question.multi_select, question.options.len()))
            else {
                return Step::default();
            };
            if option >= options {
                return Step::default();
            }
            talk.answer.pick(option, several, asked);
        }
        // Whatever is picked or noted is the answer: a question may be left
        // without one.
        KeyCode::Enter if choosing => {
            return match model.answer() {
                Some(reply) => decide(model, true, reply),
                None => Step::default(),
            };
        }
        _ => return Step::default(),
    }
    redraw()
}

/// Keys while a note on a question is typed: Enter keeps it and goes on to
/// the next question, Esc drops what was typed. `None` for any other key,
/// which edits the note as it would a message.
fn noting_key(model: &mut Model, key: KeyEvent) -> Option<Step> {
    let noting = |talk: &Talk| talk.answer.writing == Writing::Note;
    if !model.talk().is_some_and(noting) {
        return None;
    }
    let keep = match key.code {
        KeyCode::Enter if !key.modifiers.contains(KeyModifiers::ALT) => true,
        KeyCode::Esc => false,
        _ => return None,
    };
    let typed = model.input.take();
    let talk = model.talk_mut()?;
    if keep {
        let asked = talk.asked();
        talk.answer.note(&typed, asked);
    } else {
        talk.answer.writing = Writing::Nothing;
    }
    // The note is kept with the answer; the box is the draft again.
    model.load_draft();
    Some(redraw())
}

fn typing_key(model: &mut Model, key: KeyEvent) -> Step {
    if let Some(step) = noting_key(model, key) {
        return step;
    }
    let control = key.modifiers.contains(KeyModifiers::CONTROL);
    let alt = key.modifiers.contains(KeyModifiers::ALT);
    // What is offered for what is typed: the arrows move among the rows, and
    // Tab takes the one the cursor is on.
    let rows = model.suggestions();
    if !rows.is_empty() {
        let last = rows.len() - 1;
        match key.code {
            KeyCode::Down => {
                model.offered = (model.offered + 1).min(last);
                return redraw();
            }
            KeyCode::Up => {
                model.offered = model.offered.saturating_sub(1);
                return redraw();
            }
            KeyCode::Tab => {
                if let Some(fill) = rows
                    .get(model.offered.min(last))
                    .and_then(|row| row.fill.as_ref())
                {
                    model.input.take();
                    model.input.insert_str(fill);
                }
                model.offered = 0;
                return redraw();
            }
            _ => {}
        }
    }
    // Any other key changes what is typed, and so what is offered.
    model.offered = 0;
    match key.code {
        KeyCode::Up => return back(model),
        KeyCode::Down => return forward(model),
        _ => {}
    }
    let input = &mut model.input;
    match key.code {
        KeyCode::Char('c') if control => {
            if input.is_empty() {
                return quit();
            }
            input.take();
        }
        // Tab too: it came in from the list, and with nothing offered and no
        // question it has no other meaning here.
        KeyCode::Esc | KeyCode::Tab => {
            // Back to the question, where one waits; else to the list.
            match model.talk_mut() {
                Some(talk) if talk.answer.writing == Writing::Message => {
                    talk.answer.writing = Writing::Nothing;
                }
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
            model.recalled = None;
            // Sent while a question waits, the question is what shows again.
            if let Some(talk) = model.talk_mut() {
                talk.up = 0;
                talk.answer.writing = Writing::Nothing;
            }
            return then(vec![Cmd::Send { session, text }]);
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

/// Up in the box: take back the newest message the session has not read; with
/// none, bring back the message said before the one in the box, asking for an
/// older page of the conversation once what is held has run out.
fn back(model: &mut Model) -> Step {
    let Some(session) = model.open.clone() else {
        return Step::default();
    };
    let Some(talk) = model.talks.get_mut(&session) else {
        return Step::default();
    };
    if model.recalled.is_none()
        && let Some(message) = talk.retractable()
    {
        let (id, text) = (message.id.clone(), message.text.clone());
        talk.taking = Some(id.clone());
        return then(vec![Cmd::TakeBack { session, id, text }]);
    }
    let nth = model
        .recalled
        .as_ref()
        .map_or(0, |recalled| recalled.nth + 1);
    let Some(said) = talk.mine().get(nth).map(ToString::to_string) else {
        if talk.from == 0 || talk.asking_earlier {
            return Step::default();
        }
        talk.asking_earlier = true;
        return then(vec![Cmd::Earlier {
            session,
            before: talk.from,
        }]);
    };
    let typed = match model.recalled.take() {
        Some(recalled) => recalled.typed,
        None => model.input.text.clone(),
    };
    model.input.take();
    model.input.insert_str(&said);
    model.recalled = Some(Recalled { nth, typed });
    redraw()
}

/// Down in the box: the message said after the one brought back, and past the
/// newest what was being typed before.
fn forward(model: &mut Model) -> Step {
    let Some(recalled) = model.recalled.take() else {
        return Step::default();
    };
    let newer = recalled.nth.checked_sub(1).and_then(|nth| {
        let said = model.talk()?.mine().get(nth)?.to_string();
        Some((nth, said))
    });
    model.input.take();
    match newer {
        Some((nth, said)) => {
            model.input.insert_str(&said);
            model.recalled = Some(Recalled {
                nth,
                typed: recalled.typed,
            });
        }
        None => model.input.insert_str(&recalled.typed),
    }
    redraw()
}
