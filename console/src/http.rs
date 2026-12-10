//! The one way the console's clients are built: every request has a deadline.

use std::time::Duration;

/// How long a connection may take to open.
const CONNECT: Duration = Duration::from_secs(15);
/// How long the socket may stay silent mid-request. Per read, so a long body
/// or an event stream (kept alive every 15 s) is never cut off; a runner that
/// has stopped answering is.
const READ: Duration = Duration::from_secs(120);

/// A client whose requests fail when the runner stops answering, instead of
/// waiting for ever.
pub fn client() -> reqwest::Result<reqwest::Client> {
    with_read(READ)
}

/// [`client`], silent for up to `read`: for a request that waits on a person.
pub fn with_read(read: Duration) -> reqwest::Result<reqwest::Client> {
    reqwest::Client::builder()
        .connect_timeout(CONNECT)
        .read_timeout(read)
        .build()
}
