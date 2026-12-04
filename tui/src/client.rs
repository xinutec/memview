//! Asking the runner, over its desk socket.

use anyhow::{Context, Result};
use console::api::Overview;

/// The client every request is made with.
pub fn http() -> reqwest::Client {
    // An `Err` is the provider already installed, which is what is wanted.
    let _installed = rustls::crypto::ring::default_provider().install_default();
    reqwest::Client::new()
}

/// The runner's sessions and everything else its front page draws.
pub async fn overview(http: &reqwest::Client, desk: &str) -> Result<Overview> {
    let url = format!("http://{desk}/api/state");
    http.get(&url)
        .send()
        .await
        .with_context(|| format!("asking the console at {url}"))?
        .error_for_status()?
        .json::<Overview>()
        .await
        .context("reading the session list")
}
