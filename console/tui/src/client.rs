//! Asking the runner, over its desk socket.

use crate::msg::{Msg, Page, Streamed};
use anyhow::{Context, Result, bail};
use console::api::Overview;
use console::drafts::DraftDoc;
use console::protocol::{Commands, Reply, Timed};
use tokio::sync::mpsc;

/// The client every request is made with.
pub fn http() -> reqwest::Client {
    // An `Err` is the provider already installed, which is what is wanted.
    let _installed = console::tls::provider().install_default();
    console::http::client().expect("a client with deadlines builds")
}

/// A reply's body, or the runner's own words for why not.
async fn answered(reply: reqwest::Response) -> Result<reqwest::Response> {
    if reply.status().is_success() {
        return Ok(reply);
    }
    let status = reply.status();
    let said = reply.text().await.unwrap_or_default();
    bail!("{status}: {}", said.trim())
}

/// The runner's sessions and everything else its front page draws.
pub async fn overview(http: &reqwest::Client, desk: &str) -> Result<Overview> {
    let url = format!("http://{desk}/api/state");
    let reply = http
        .get(&url)
        .send()
        .await
        .with_context(|| format!("asking the console at {url}"))?;
    answered(reply)
        .await?
        .json::<Overview>()
        .await
        .context("reading the session list")
}

/// What a session can be told, once it has said: `None` before then.
pub async fn commands(
    http: &reqwest::Client,
    desk: &str,
    session: &str,
) -> Result<Option<Commands>> {
    let url = format!("http://{desk}/api/sessions/{session}/commands");
    let reply = http.get(&url).send().await.context("asking for commands")?;
    answered(reply)
        .await?
        .json::<Option<Commands>>()
        .await
        .context("reading the commands")
}

/// The page of a conversation before a byte offset.
pub async fn earlier(
    http: &reqwest::Client,
    desk: &str,
    session: &str,
    before: u64,
) -> Result<Page> {
    let url = format!("http://{desk}/api/sessions/{session}/earlier?before={before}");
    let reply = http.get(&url).send().await.context("asking for earlier")?;
    answered(reply)
        .await?
        .json::<Page>()
        .await
        .context("reading the earlier page")
}

/// Say `text` to a session, as the message `message`.
pub async fn send(
    http: &reqwest::Client,
    desk: &str,
    session: &str,
    text: &str,
    message: &str,
) -> Result<()> {
    let url = format!("http://{desk}/api/sessions/{session}/input");
    let body = serde_json::json!({ "text": text, "id": message });
    let reply = http
        .post(&url)
        .json(&body)
        .send()
        .await
        .context("sending")?;
    answered(reply).await.map(|_| ())
}

/// One round of drafts: push `push`, each a session and its document, then pull
/// everything past `since`. What both answer, and the new cursor.
pub async fn sync_drafts(
    http: &reqwest::Client,
    desk: &str,
    since: u64,
    push: &[(String, Vec<u8>)],
    now: u64,
) -> Result<(Vec<DraftDoc>, u64)> {
    use base64::Engine as _;
    let url = format!("http://{desk}/api/sync/drafts");
    let mut documents = Vec::new();
    if !push.is_empty() {
        let entries: Vec<serde_json::Value> = push
            .iter()
            .map(|(id, state)| {
                let update = base64::engine::general_purpose::STANDARD.encode(state);
                serde_json::json!({ "ulid": id, "update": update, "at": now })
            })
            .collect();
        let reply = http
            .post(&url)
            .json(&entries)
            .send()
            .await
            .context("saving drafts")?;
        documents = answered(reply)
            .await?
            .json::<Vec<DraftDoc>>()
            .await
            .context("reading saved drafts")?;
    }
    #[derive(serde::Deserialize)]
    struct Pulled {
        documents: Vec<DraftDoc>,
        checkpoint: console::drafts::Checkpoint,
    }
    let reply = http
        .get(format!("{url}?since={since}"))
        .send()
        .await
        .context("asking for drafts")?;
    let pulled = answered(reply)
        .await?
        .json::<Pulled>()
        .await
        .context("reading drafts")?;
    documents.extend(pulled.documents);
    Ok((documents, pulled.checkpoint.rev))
}

/// Take back the message `message` while the session has not read it. Its
/// words stay with the caller: the runner does not put them in the draft.
pub async fn withdraw(
    http: &reqwest::Client,
    desk: &str,
    session: &str,
    message: &str,
) -> Result<()> {
    let url = format!("http://{desk}/api/sessions/{session}/withdraw");
    let body = serde_json::json!({ "id": message, "keep": true });
    let reply = http
        .post(&url)
        .json(&body)
        .send()
        .await
        .context("taking back")?;
    if reply.status() == reqwest::StatusCode::CONFLICT {
        bail!("the session has read it");
    }
    answered(reply).await.map(|_| ())
}

/// Answer the question `ask` a session is blocked on.
pub async fn decide(
    http: &reqwest::Client,
    desk: &str,
    session: &str,
    ask: &str,
    allow: bool,
    reply: &Reply,
) -> Result<()> {
    let url = format!("http://{desk}/api/sessions/{session}/decide");
    // The reply's fields sit beside the decision's, as the runner reads them.
    let mut body = serde_json::to_value(reply).context("writing the answer")?;
    body["id"] = ask.into();
    body["allow"] = allow.into();
    let reply = http
        .post(&url)
        .json(&body)
        .send()
        .await
        .context("answering")?;
    answered(reply).await.map(|_| ())
}

/// The whole events in `buffer`, taken out of it: what a stream said so far.
/// An event is its lines up to a blank one; a part of one stays for more.
pub fn frames(buffer: &mut Vec<u8>) -> Vec<Streamed> {
    let mut out = Vec::new();
    while let Some(end) = buffer.windows(2).position(|pair| pair == b"\n\n") {
        let frame: Vec<u8> = buffer.drain(..end + 2).collect();
        let frame = String::from_utf8_lossy(&frame);
        let (mut name, mut seq, mut data) = (None, None, Vec::new());
        for line in frame.lines() {
            if let Some(value) = line.strip_prefix("event:") {
                name = Some(value.trim().to_string());
            } else if let Some(value) = line.strip_prefix("id:") {
                seq = value.trim().parse::<u64>().ok();
            } else if let Some(value) = line.strip_prefix("data:") {
                data.push(value.strip_prefix(' ').unwrap_or(value).to_string());
            }
        }
        match name.as_deref() {
            Some("reset") => out.push(Streamed::Reset),
            Some("caught-up") => out.push(Streamed::CaughtUp),
            // A comment keeping the connection open carries no data.
            _ if data.is_empty() => {}
            _ => match serde_json::from_str::<Timed>(&data.join("\n")) {
                Ok(timed) => out.push(Streamed::Event {
                    seq,
                    timed: Box::new(timed),
                }),
                Err(why) => out.push(Streamed::Closed(format!("an event did not read: {why}"))),
            },
        }
    }
    out
}

/// Follow a session's events until the stream ends, telling the loop each.
pub async fn follow(
    http: reqwest::Client,
    desk: String,
    session: String,
    after: Option<u64>,
    tell: mpsc::Sender<Msg>,
) {
    let ended = async {
        let mut url = format!("http://{desk}/api/sessions/{session}/events");
        if let Some(after) = after {
            url.push_str(&format!("?after={after}"));
        }
        let reply = http.get(&url).send().await.context("opening the stream")?;
        let mut reply = answered(reply).await?;
        let mut buffer = Vec::new();
        while let Some(chunk) = reply.chunk().await.context("reading the stream")? {
            buffer.extend_from_slice(&chunk);
            for said in frames(&mut buffer) {
                if tell.send(Msg::Stream(session.clone(), said)).await.is_err() {
                    return Ok(());
                }
            }
        }
        bail!("the console closed it")
    };
    let outcome: Result<()> = ended.await;
    if let Err(why) = outcome {
        // The loop has gone when this fails, and nobody is left to tell.
        let _gone = tell
            .send(Msg::Stream(session, Streamed::Closed(format!("{why:#}"))))
            .await;
    }
}
