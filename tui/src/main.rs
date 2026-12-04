//! The console in a terminal.
//!
//!     console          on PATH, from home-manager
//!     console-tui      as the crate builds it
//!
//! Asks the runner on its desk socket (`CONSOLE_DESK_ADDR`), so it runs on the
//! machine the console runs on, in a terminal there or over ssh.

use anyhow::Result;
use console::config::Config;
use console_tui::client;
use console_tui::model::Model;
use console_tui::msg::{Cmd, Msg};
use console_tui::update::update;
use console_tui::view::draw;
use ratatui::crossterm::event::{self, Event};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tokio::sync::mpsc;

/// How often the runner is asked for its sessions, and ages are drawn again.
const TICK: Duration = Duration::from_secs(2);

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_millis() as u64)
}

#[tokio::main]
async fn main() -> Result<()> {
    let desk = Config::from_env().desk;
    let http = client::http();
    // Keys at a person's speed, a tick and one answer at a time: never many.
    let (tx, mut rx) = mpsc::channel::<Msg>(64);

    // Reading the terminal blocks, so it has a thread to itself. It ends with
    // the process.
    let keys = tx.clone();
    std::thread::spawn(move || {
        while let Ok(event) = event::read() {
            let msg = match event {
                Event::Key(key) => Msg::Key(key),
                Event::Resize(..) => Msg::Resized,
                _ => continue,
            };
            if keys.blocking_send(msg).is_err() {
                break;
            }
        }
    });

    let ticks = tx.clone();
    tokio::spawn(async move {
        let mut every = tokio::time::interval(TICK);
        loop {
            every.tick().await;
            if ticks.send(Msg::Tick(now())).await.is_err() {
                break;
            }
        }
    });

    let mut terminal = ratatui::init();
    let mut model = Model::default();
    // One asking at a time: a slow runner is not asked again while it answers.
    let mut asking = false;
    let outcome = loop {
        let Some(msg) = rx.recv().await else {
            break Ok(());
        };
        if matches!(msg, Msg::Listed(_)) {
            asking = false;
        }
        let step = update(&mut model, msg);
        let mut quit = false;
        for cmd in step.cmds {
            match cmd {
                Cmd::Quit => quit = true,
                Cmd::List if asking => {}
                Cmd::List => {
                    asking = true;
                    let (http, desk, answers) = (http.clone(), desk.clone(), tx.clone());
                    tokio::spawn(async move {
                        let listed = client::overview(&http, &desk)
                            .await
                            .map(Box::new)
                            .map_err(|why| format!("{why:#}"));
                        // The loop has gone when this fails, and nobody is left to tell.
                        let _gone = answers.send(Msg::Listed(listed)).await;
                    });
                }
            }
        }
        if quit {
            break Ok(());
        }
        if step.redraw
            && let Err(why) = terminal.draw(|frame| draw(frame, &model))
        {
            break Err(why.into());
        }
    };
    ratatui::restore();
    outcome
}
