//! memview — read-only viewer for the Claude memory corpus. Loads config and
//! serves. All logic lives in the `memview` library crate.

use anyhow::Result;
use memview::{config::Config, routes, state::AppState};
use tracing_subscriber::EnvFilter;

#[tokio::main]
async fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .init();

    let cfg = Config::from_env()?;
    match &cfg.auth {
        Some(auth) => {
            if auth.allowed_users.is_empty() {
                anyhow::bail!("ALLOWED_USERS is empty — refusing to start (would deny everyone)");
            }
            tracing::info!("auth enabled; allow-list: {:?}", auth.allowed_users);
        }
        None => tracing::warn!("auth NOT configured — serving open (dev mode)"),
    }
    let http = reqwest::Client::builder()
        .connect_timeout(std::time::Duration::from_secs(15))
        .read_timeout(std::time::Duration::from_secs(120))
        .build()?;
    let bind_addr = cfg.bind_addr.clone();
    let state = AppState::new(cfg, http);
    // An unreadable corpus stops it here rather than failing every request, and the
    // first page does not wait for the files to be read.
    let known = state.known()?;
    tracing::info!(
        "{} memories in {} at startup; read again when one changes",
        known.corpus.docs.len(),
        state.cfg.memory_dir
    );
    let app = routes::router(state);

    let listener = tokio::net::TcpListener::bind(&bind_addr).await?;
    tracing::info!("memview listening on {bind_addr}");
    axum::serve(listener, app)
        .with_graceful_shutdown(shutdown_signal())
        .await?;
    Ok(())
}

/// Resolves when the platform asks us to stop, so `serve` finishes the requests
/// already in flight instead of dropping them on every rollout. A handler that
/// fails to install is logged and never fires: losing a clean stop is no reason
/// to refuse to run.
async fn shutdown_signal() {
    use tokio::signal::unix::{SignalKind, signal};

    let sigterm = async {
        match signal(SignalKind::terminate()) {
            Ok(mut s) => {
                s.recv().await;
            }
            Err(e) => {
                tracing::error!("cannot listen for SIGTERM, shutdown will not be graceful: {e:#}");
                std::future::pending::<()>().await;
            }
        }
    };
    let sigint = async {
        if let Err(e) = tokio::signal::ctrl_c().await {
            tracing::error!("cannot listen for ctrl-c: {e:#}");
            std::future::pending::<()>().await;
        }
    };

    tokio::select! {
        () = sigterm => tracing::info!("SIGTERM — draining in-flight requests"),
        () = sigint => tracing::info!("interrupted — draining in-flight requests"),
    }
}
