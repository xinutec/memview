//! Mine the session transcripts for which agent works where.
//!
//!     cargo run --release --bin agents
//!
//! Release build: it reads gigabytes. Writes beside `memory/`, never inside it —
//! the sync replaces that directory.

use anyhow::{Context, Result};
use clap::Parser;
use memview::{agents, last_writer::LastWriter, mine::Carried};

/// Mine the session transcripts for which agent works where.
#[derive(Parser)]
struct Cli {
    /// The projects root [default: ~/.claude/projects].
    root: Option<String>,
    /// Where to write [default: agents.json in memview's cache].
    out: Option<String>,
    /// Read only what was written since the last run.
    #[arg(long)]
    resume: bool,
}

fn main() -> Result<()> {
    let cli = Cli::parse();
    let home = std::env::var("HOME").unwrap_or_default();
    let root = cli
        .root
        .unwrap_or_else(|| format!("{home}/.claude/projects"));
    let sessions = format!("{home}/.claude/sessions");
    let out = cli.out.unwrap_or_else(|| {
        reader::home::cache("agents.json")
            .to_string_lossy()
            .into_owned()
    });
    // Overridable so the miner is not welded to one machine's layout, and so
    // nothing publishes a home directory from a public repo.
    let code_root = std::env::var("CODE_ROOT").unwrap_or_else(|_| format!("{home}/Code"));

    // Where the corpus lives — the same override `scripts/sync.sh` uses.
    let memory_dir = reader::home::memory_dir().to_string_lossy().into_owned();

    let generated = agents::now();

    let resume_file = reader::home::cache(memview::mine::FILE);
    let from = if cli.resume {
        Carried::load(&resume_file)?
    } else {
        None
    };
    match &from {
        Some(carried) => println!(
            "resuming from {} transcript mark(s) recorded {}",
            carried.marks.len(),
            carried.generated
        ),
        None if cli.resume => println!(
            "no resume state at {} — reading whole",
            resume_file.display()
        ),
        None => {}
    }

    let (mut found, resume_state) = agents::scan_resumed(
        agents::Roots {
            projects: std::path::Path::new(&root),
            sessions: std::path::Path::new(&sessions),
            code_root: &code_root,
            memory_root: &memory_dir,
            home: &home,
        },
        &generated,
        from,
        memview::renames::of(std::path::Path::new(&code_root))?,
    )?;

    println!("{} agents", found.agents.len());
    for agent in &found.agents {
        let reads: usize = agent.reads.values().sum();
        let writes: usize = agent.writes.values().sum();
        // By recent days present, not by lifetime writes, as the page has it.
        let top: Vec<String> = {
            let mut v: Vec<(&String, &f64)> = agent.recent_writes.iter().collect();
            v.sort_by(|a, b| b.1.total_cmp(a.1).then_with(|| a.0.cmp(b.0)));
            v.into_iter()
                .take(3)
                .map(|(name, score)| {
                    let n = agent.writes.get(name).copied().unwrap_or(0);
                    format!("{name}({n}w, {score:.1})")
                })
                .collect()
        };
        println!(
            "  {:<18} {:>6} reads {:>6} writes {:>5} deleg  recent: {}",
            agent.name,
            reads,
            writes,
            agent.delegated,
            top.join(" ")
        );
    }

    // Who last wrote each path, in its own file. A full mine builds it from empty; a
    // resumed one absorbs onto what it carried, and must not create it: a tail alone
    // looks complete and answers "nobody" for the rest.
    let file = reader::home::cache(memview::last_writer::FILE);
    let carried = LastWriter::load(&file)?;
    if cli.resume && carried.is_none() {
        println!("no {} to extend — a full mine writes it", file.display());
    } else {
        let mut last = carried.filter(|_| cli.resume).unwrap_or_default();
        last.absorb(&found.wrote);
        last.save(&file)?;
        println!(
            "{} path(s) carry a last writer → {}",
            last.len(),
            file.display()
        );
    }

    // The memory days, for `memory-rank`, written atomically like the rest.
    let mut days = std::mem::take(&mut found.memory_days);
    let days_file = std::path::Path::new(&out).with_file_name("memory-days.json");
    // Union with what earlier runs saw — [`memview::agents::carry_forward`].
    let carried = memview::agents::carry_forward(&days_file, &mut days)?;
    if carried > 0 {
        // Said out loud: a silent carry reads like a complete re-mine. It states
        // the observation, not a cause.
        println!("carried {carried} memory-day(s) from sessions with no surviving transcript");
    }
    memview::atomic::write(&days_file, serde_json::to_string(&days)?.as_bytes())
        .with_context(|| format!("writing {}", days_file.display()))?;
    println!(
        "{} memories carry days → {}",
        days.len(),
        days_file.display()
    );
    found.save(std::path::Path::new(&out))?;
    println!("wrote {out}");

    // Every run writes it — a full mine bootstraps it — and last, after the
    // artefacts it vouches for, or a crash would leave it promising work.
    resume_state.save(&resume_file)?;
    println!(
        "wrote {} ({} transcript mark(s))",
        resume_file.display(),
        resume_state.marks.len()
    );
    Ok(())
}
