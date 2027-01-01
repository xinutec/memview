//! Mine the session transcripts for memories used together.
//!
//!     cargo run --release --bin couse [-- <transcript dir>]
//!
//! Writes `couse.json` beside the transcripts — deliberately NOT inside the
//! memory directory, which `scripts/sync.sh` pushes wholesale to a server. The
//! artefact holds only names and counts, but it describes working patterns, and
//! the corpus directory is for memories.
//!
//! Release build on purpose: this reads every byte of every transcript, which is
//! gigabytes.
use std::collections::BTreeSet;
use std::path::PathBuf;

use anyhow::Result;
use clap::Parser;
use memview::couse;
use memview::store::Corpus;

/// Mine the session transcripts for memories used together.
#[derive(Parser)]
struct Cli {
    /// The transcripts' project directory [default: this machine's code project].
    dir: Option<String>,
}

fn main() -> Result<()> {
    let cli = Cli::parse();
    let dir: PathBuf = cli
        .dir
        .unwrap_or_else(|| {
            reader::home::code_project_dir()
                .to_string_lossy()
                .into_owned()
        })
        .into();

    // Filtered against the live corpus, and this is not a formality. The first
    // run of this ranked memview's own test fixtures at the very top —
    // project_alpha, feedback_gamma and reference_beta co-occur in every run of
    // the test suite, which is a fact about the harness, not about the memory.
    let corpus = Corpus::load(dir.join("memory"))?;
    let names: BTreeSet<String> = corpus.docs.keys().cloned().collect();
    println!("{} memories, scanning {}", names.len(), dir.display());

    let generated = couse::stamp(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0),
    );

    let found = couse::scan(&dir, &names, &generated)?;
    let out = dir.join("couse.json");
    found.save(&out)?;

    println!(
        "{} turns named two or more memories; {} pairs used together in >= {} sessions",
        found.turns,
        found.pairs.len(),
        couse::MIN_SESSIONS
    );
    for pair in found.pairs.iter().take(15) {
        println!(
            "  {:5.2}  {} sessions, {:3} turns  {}  ~  {}",
            pair.npmi, pair.sessions, pair.turns, pair.a, pair.b
        );
    }
    println!("\nwrote {}", out.display());
    Ok(())
}
