//! What each message changes. No IO here: what is to be done is returned.

use crate::model::Model;
use crate::msg::{Cmd, Msg, Step};
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers};

pub fn update(model: &mut Model, msg: Msg) -> Step {
    match msg {
        Msg::Key(key) => key_pressed(model, key),
        Msg::Listed(Ok(overview)) => {
            model.list(*overview);
            Step {
                cmds: Vec::new(),
                redraw: true,
            }
        }
        Msg::Listed(Err(why)) => {
            let redraw = model.trouble.as_ref() != Some(&why);
            model.trouble = Some(why);
            Step {
                cmds: Vec::new(),
                redraw,
            }
        }
        Msg::Resized => Step {
            cmds: Vec::new(),
            redraw: true,
        },
        // Ages are drawn against the moment, so a tick redraws.
        Msg::Tick(now) => {
            model.now = now;
            Step {
                cmds: vec![Cmd::List],
                redraw: true,
            }
        }
    }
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
    let moved = |redraw| Step {
        cmds: Vec::new(),
        redraw,
    };
    match key.code {
        KeyCode::Char('c') if key.modifiers.contains(KeyModifiers::CONTROL) => quit,
        KeyCode::Char('q') => quit,
        KeyCode::Down | KeyCode::Char('j') => moved(model.step(1)),
        KeyCode::Up | KeyCode::Char('k') => moved(model.step(-1)),
        KeyCode::Home | KeyCode::Char('g') => moved(model.step(isize::MIN)),
        KeyCode::End | KeyCode::Char('G') => moved(model.step(isize::MAX)),
        _ => Step::default(),
    }
}
