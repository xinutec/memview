//! The console in a terminal.
//!
//!     console-tui
//!
//! Asks the runner on its desk socket (`CONSOLE_DESK_ADDR`), so it runs on the
//! machine the console runs on, in a terminal there or over ssh.

use anyhow::Result;
use console::config::Config;
use console_tui::client;
use console_tui::model::Model;
use console_tui::msg::{Cmd, Msg};
use console_tui::transcript::Zone;
use console_tui::update::update;
use console_tui::view::draw;
use ratatui::crossterm::event::{self, DisableBracketedPaste, EnableBracketedPaste, Event};
use ratatui::crossterm::execute;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tokio::sync::mpsc;

/// How long the cursor rests on a session before its conversation is drawn:
/// longer than a held key repeats, shorter than a wait.
const REST: Duration = Duration::from_millis(300);

/// How often the runner is asked for its sessions, and ages are drawn again.
const TICK: Duration = Duration::from_secs(2);

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_millis() as u64)
}

/// Tell the loop how something went, where it is still there to be told.
async fn tell(to: &mpsc::Sender<Msg>, msg: Msg) {
    // The loop has gone when this fails, and nobody is left to tell.
    let _gone = to.send(msg).await;
}

#[tokio::main]
async fn main() -> Result<()> {
    let desk = Config::from_env().desk;
    let http = client::http();
    // A stream replaying a conversation says hundreds of things at once.
    let (tx, mut rx) = mpsc::channel::<Msg>(1024);

    // Reading the terminal blocks, so it has a thread to itself. It ends with
    // the process.
    let keys = tx.clone();
    std::thread::spawn(move || {
        while let Ok(event) = event::read() {
            let msg = match event {
                Event::Key(key) => Msg::Key(key),
                Event::Paste(text) => Msg::Paste(text),
                Event::Resize(columns, rows) => Msg::Resized(columns, rows),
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
    execute!(std::io::stdout(), EnableBracketedPaste)?;
    let mut model = Model::new(Zone::System);
    // The convention terminals announce any-colour support by.
    model.rich =
        std::env::var("COLORTERM").is_ok_and(|said| matches!(said.as_str(), "truecolor" | "24bit"));
    if let Ok(size) = terminal.size() {
        model.size = (size.width, size.height);
    }
    // One asking at a time: a slow runner is not asked again while it answers.
    let mut asking = false;
    // One round of drafts at a time, for the same reason.
    let mut syncing = false;
    // The one stream followed.
    let mut stream: Option<tokio::task::JoinHandle<()>> = None;
    let outcome = 'run: loop {
        let Some(first) = rx.recv().await else {
            break Ok(());
        };
        // Everything that has arrived, then one drawing.
        let mut batch = vec![first];
        while let Ok(more) = rx.try_recv() {
            batch.push(more);
        }
        let mut redraw = false;
        for msg in batch {
            if matches!(msg, Msg::Listed(_)) {
                asking = false;
            }
            if matches!(msg, Msg::Drafted { .. } | Msg::DraftsFailed { .. }) {
                syncing = false;
            }
            let step = update(&mut model, msg);
            redraw |= step.redraw;
            for cmd in step.cmds {
                let (http, desk, back) = (http.clone(), desk.clone(), tx.clone());
                match cmd {
                    Cmd::Quit => {
                        // What was typed since the last round, before going.
                        let push = model.unsent_drafts();
                        if !push.is_empty() {
                            let saved = client::sync_drafts(&http, &desk, 0, &push, now()).await;
                            if let Err(why) = saved {
                                break 'run Err(why.context("the last of the drafts"));
                            }
                        }
                        break 'run Ok(());
                    }
                    Cmd::SyncDrafts { push, .. } if syncing => {
                        model.unsent.extend(push.into_iter().map(|(id, _)| id))
                    }
                    Cmd::SyncDrafts { since, push } => {
                        syncing = true;
                        tokio::spawn(async move {
                            let msg = match client::sync_drafts(&http, &desk, since, &push, now())
                                .await
                            {
                                Ok((documents, checkpoint)) => Msg::Drafted {
                                    documents,
                                    checkpoint,
                                },
                                Err(why) => Msg::DraftsFailed {
                                    unsent: push.into_iter().map(|(id, _)| id).collect(),
                                    why: format!("{why:#}"),
                                },
                            };
                            tell(&back, msg).await;
                        });
                    }
                    Cmd::List if asking => {}
                    Cmd::List => {
                        asking = true;
                        tokio::spawn(async move {
                            let listed = client::overview(&http, &desk)
                                .await
                                .map(Box::new)
                                .map_err(|why| format!("{why:#}"));
                            tell(&back, Msg::Listed(listed)).await;
                        });
                    }
                    Cmd::Open { session, after } => {
                        if let Some(old) = stream.take() {
                            old.abort();
                        }
                        stream = Some(tokio::spawn(client::follow(
                            http, desk, session, after, back,
                        )));
                    }
                    Cmd::Rest { moved } => {
                        tokio::spawn(async move {
                            tokio::time::sleep(REST).await;
                            tell(&back, Msg::Rested(moved)).await;
                        });
                    }
                    Cmd::Commands { session } => {
                        tokio::spawn(async move {
                            // Unanswered, there is nothing to complete from, and
                            // the next opening asks again.
                            let commands = client::commands(&http, &desk, &session)
                                .await
                                .ok()
                                .flatten()
                                .map(Box::new);
                            tell(&back, Msg::Commands(session, commands)).await;
                        });
                    }
                    Cmd::Earlier { session, before } => {
                        tokio::spawn(async move {
                            let page = client::earlier(&http, &desk, &session, before)
                                .await
                                .map_err(|why| format!("{why:#}"));
                            tell(&back, Msg::Earlier(session, page)).await;
                        });
                    }
                    Cmd::Send { session, text } => {
                        // The message's own id, by which the runner tells a
                        // retry from a second message.
                        let message = uuid::Uuid::new_v4().to_string();
                        tokio::spawn(async move {
                            let outcome = client::send(&http, &desk, &session, &text, &message)
                                .await
                                .map_err(|why| format!("{why:#}"));
                            tell(&back, Msg::Sent { text, outcome }).await;
                        });
                    }
                    Cmd::TakeBack { session, id, text } => {
                        tokio::spawn(async move {
                            let outcome = client::withdraw(&http, &desk, &session, &id)
                                .await
                                .map_err(|why| format!("{why:#}"));
                            tell(
                                &back,
                                Msg::TakenBack {
                                    session,
                                    id,
                                    text,
                                    outcome,
                                },
                            )
                            .await;
                        });
                    }
                    Cmd::Decide {
                        session,
                        ask,
                        allow,
                        reply,
                    } => {
                        tokio::spawn(async move {
                            let outcome =
                                client::decide(&http, &desk, &session, &ask, allow, &reply)
                                    .await
                                    .map_err(|why| format!("{why:#}"));
                            tell(&back, Msg::Decided(outcome)).await;
                        });
                    }
                }
            }
        }
        if redraw {
            model.arrange();
            if let Err(why) = terminal.draw(|frame| draw(frame, &model)) {
                break Err(why.into());
            }
        }
    };
    let pasted = execute!(std::io::stdout(), DisableBracketedPaste);
    ratatui::restore();
    pasted?;
    outcome
}
