//! The concept census: what lifts, what the lens refused, and what is biggest
//! in the remainder — instrument 2 of `docs/concept-model.md`.
//!
//!     cargo run --release -p reader --bin concept-report -- <corpus.jsonl> [--show <n>] [--sample SUBSTRING]
//!
//! Keyed on the variant PLUS the command, never on the variant alone. A
//! census keyed on the `Op` variant would rediscover `reading::naming` and read
//! as success — `head -5 f` and
//! `cat f` are one `Op::Read` and the `-5` is gone. So the queue's key is the
//! operation's phrase, the unwrapped command name, its subcommand where it has
//! one, and its flags with their values abstracted. **The key errs toward
//! splitting**: a group split in two undercounts a shape, where a wrong merge
//! would rank a shape that does not exist — the same direction every count in
//! this reader errs.
//!
//! Two counts per bucket, and the RANK uses rows: the reader unrolls loops, so
//! steps weight a shape by iterations, while a vocabulary is what authors reach
//! for. Steps stay beside it as the execution mass.
//!
//! The ranking is half the instrument; the diff is the other half. The
//! automation roadmap is the null hypothesis, never the seed
//! (`docs/concept-model.md`, Decided): read this queue beside the roadmap's
//! target list, and the *disagreement* is the finding — a roadmap item the
//! corpus barely holds, or a top shape no roadmap entry names.
//!
//! Every step is counted exactly once — lifted, refused by name, or queued —
//! and the balance is printed, so a bucket that leaks says so in its own
//! output.

use std::collections::BTreeMap;

use clap::Parser;

use reader::concept::{self, Why, name as concept_name, shape};
use reader::shell_files::trace;

/// The first word of each command in a loop's body, as a sorted set: what a
/// waiting loop holds beside its check and its sleep. An assignment is `name=`.
fn body_words(command: &reader::syntax::ast::Command) -> String {
    use reader::syntax::ast::CommandKind;
    let body = match &command.kind {
        CommandKind::While(loop_) => &loop_.body,
        CommandKind::For(loop_) => &loop_.body,
        _ => return String::new(),
    };
    let mut words = std::collections::BTreeSet::new();
    reader::syntax::visit::commands(body, &mut |inner| {
        if let CommandKind::Simple(simple) = &inner.kind {
            words.insert(match simple.words.first() {
                Some(head) => reader::syntax::print::print_word(head, true),
                None => "name=".to_string(),
            });
        }
    });
    words.into_iter().collect::<Vec<_>>().join(" ")
}

/// What one refusal is called on screen and matched against for `--sample`.
fn refusal(why: Why) -> &'static str {
    match why {
        Why::NoLens => "no lens",
        Why::Carrier => "carrier — its work is its children's, counted there",
        Why::NotInPlace => "not in place — prints, a different act",
        Why::Remote => "remote — another machine's world",
        Why::Described => "described subject — a loop's language, unlowerable",
        Why::NotLines => "search whose product is not lines (-c, -l, -q, -o)",
        Why::WithContext => "search showing more or fewer than the matches (-A, -B, -C, -m)",
        Why::Inverted => "search for the complement (-v)",
        Why::Filtered => "search with a subject filter (--include, --type)",
        Why::PatternInFlag => "search whose pattern is in a flag (-e, -f)",
        Why::UnreadSubject => "names an operand nothing resolved — silence would read as a stream",
        Why::WithMetadata => "listing that hands back mode/size/time, not names (ls -l)",
        Why::NotTheContents => "names the directory instead of enumerating it (ls -d)",
        Why::Predicate => "find — its operands are a predicate expression, not a pattern",
        Why::ImplicitLocus => "listing with no operand — the locus is real and unwritten (bare ls)",
        Why::OtherSelection => "git log picking a different SET (--all, --since, --grep, -S)",
        Why::Formatted => "git log whose product is not a commit list (--format, -p, --stat)",
        Why::Appends => "cat >> f <<EOF, which adds to the file rather than replacing it",
        Why::LoopDoesMore => "a waiting loop whose body does more than check and sleep",
        Why::ReadsInput => "a while read loop, stepping through its input",
    }
}

/// Shorten for display, on character boundaries.
fn truncate(s: &str, n: usize) -> String {
    if s.chars().count() <= n {
        return s.replace('\n', "⏎");
    }
    s.chars().take(n).collect::<String>().replace('\n', "⏎") + "…"
}

/// The concept census: what lifts, what the lens refused, and what is biggest
/// in the remainder.
#[derive(Parser)]
struct Cli {
    /// The command corpus, from `bash-corpus`.
    corpus: String,
    /// How many rows of each table.
    #[arg(long, default_value_t = 30)]
    show: usize,
    /// Print sample commands containing this.
    #[arg(long, value_name = "SUBSTRING")]
    sample: Option<String>,
}

fn main() -> anyhow::Result<()> {
    let cli = Cli::parse();
    let (path, show, sample) = (&cli.corpus, cli.show, cli.sample.clone());
    let home = std::env::var("HOME").unwrap_or_default();

    let text = std::fs::read_to_string(path)?;

    let mut rows = 0usize;
    let mut unparsed = 0usize;
    let mut steps_seen = 0usize;
    let mut lifted: BTreeMap<&'static str, usize> = BTreeMap::new();
    let mut refused: BTreeMap<&'static str, usize> = BTreeMap::new();
    // Key → (steps, first witness). The first witness rather than a chosen
    // one: an instrument that picked its own examples would show the reader
    // what it wanted seen.
    let mut queue: BTreeMap<String, (usize, String)> = BTreeMap::new();
    // Bucket → rows holding it, once per row whatever a loop unrolled to.
    let mut rows_of: BTreeMap<String, usize> = BTreeMap::new();
    let mut examples: Vec<String> = Vec::new();
    // Waiting loops, counted beside the steps rather than inside them:
    // a loop is a compound, and its steps lift on their own. Name → loops.
    let mut loops: BTreeMap<&'static str, usize> = BTreeMap::new();
    let mut loop_witness: BTreeMap<&'static str, String> = BTreeMap::new();
    let mut bodies: BTreeMap<String, (usize, String)> = BTreeMap::new();

    for line in text.lines() {
        let Ok(row) = serde_json::from_str::<serde_json::Value>(line) else {
            continue;
        };
        let Some(cmd) = row["cmd"].as_str() else {
            continue;
        };
        rows += 1;
        let cwd = row["cwd"].as_str().filter(|c| !c.is_empty());
        let Ok(script) = reader::project::read(cmd) else {
            unparsed += 1;
            continue;
        };
        // Parsed again for its tree: the projection above has unrolled the loops.
        if let Ok(tree) = reader::syntax::parse(cmd) {
            reader::syntax::visit::commands(&tree.items, &mut |command| {
                let name = match concept::poll(command) {
                    None => return,
                    Some(Ok(concept)) => concept_name(&concept),
                    Some(Err(why)) => refusal(why),
                };
                *loops.entry(name).or_default() += 1;
                if matches!(concept::poll(command), Some(Err(Why::LoopDoesMore))) {
                    let entry = bodies
                        .entry(body_words(command))
                        .or_insert((0, String::new()));
                    entry.0 += 1;
                    if entry.1.is_empty() {
                        entry.1 = truncate(cmd, 80);
                    }
                }
                loop_witness
                    .entry(name)
                    .or_insert_with(|| truncate(cmd, 80));
            });
        }
        let mut here: std::collections::BTreeSet<String> = Default::default();
        for step in trace(&script, cwd, &home).steps {
            steps_seen += 1;
            let bucket = match concept::lift(&step) {
                Ok(concept) => {
                    let name = concept_name(&concept);
                    *lifted.entry(name).or_default() += 1;
                    name.to_string()
                }
                Err(Why::NoLens) => {
                    let key = shape(&step);
                    let entry = queue.entry(key.clone()).or_insert((0, String::new()));
                    entry.0 += 1;
                    if entry.1.is_empty() {
                        entry.1 = truncate(&step.argv.join(" "), 60);
                    }
                    key
                }
                Err(why) => {
                    let name = refusal(why);
                    *refused.entry(name).or_default() += 1;
                    name.to_string()
                }
            };
            if let Some(wanted) = &sample
                && bucket.contains(wanted.as_str())
                && examples.len() < show
            {
                examples.push(truncate(&step.argv.join(" "), 110));
            }
            here.insert(bucket);
        }
        for bucket in here {
            *rows_of.entry(bucket).or_default() += 1;
        }
    }

    println!("{rows} rows, {unparsed} did not parse, {steps_seen} steps from the rest");

    let by_rows = |bucket: &str| rows_of.get(bucket).copied().unwrap_or(0);

    let lifted_total: usize = lifted.values().sum();
    let share = 100.0 * lifted_total as f64 / steps_seen.max(1) as f64;
    println!("\nlifted — {lifted_total} steps ({share:.2}%):        rows    steps");
    for (name, count) in &lifted {
        println!("  {name:<52} {:>8} {count:>8}", by_rows(name));
    }

    println!("\nrefused by the lens, by name:                          rows    steps");
    let refused_total: usize = refused.values().sum();
    let mut named: Vec<_> = refused.iter().collect();
    named.sort_by_key(|(name, _)| std::cmp::Reverse(by_rows(name)));
    for (name, count) in named {
        println!("  {name:<52} {:>8} {count:>8}", by_rows(name));
    }

    println!("\nno lens — the queue, most rows first:                  rows    steps");
    let queued_total: usize = queue.values().map(|(count, _)| count).sum();
    let mut ranked: Vec<_> = queue.iter().collect();
    ranked.sort_by_key(|(key, _)| (std::cmp::Reverse(by_rows(key)), (*key).clone()));
    for (key, (count, witness)) in ranked.iter().take(show) {
        println!("  {key:<52} {:>8} {count:>8}   {witness}", by_rows(key));
    }
    let shown: usize = ranked.iter().take(show).map(|(_, (count, _))| count).sum();
    println!(
        "  … {} further shapes holding {} steps (raise --show to see them)",
        ranked.len().saturating_sub(show),
        queued_total - shown
    );

    // Every step landed in exactly one bucket, or this instrument is lying
    // about one of them.
    let accounted = lifted_total + refused_total + queued_total;
    assert_eq!(steps_seen, accounted, "steps leaked from the census");
    println!(
        "\nbalanced to the unit: {steps_seen} = {lifted_total} lifted + {refused_total} refused + {queued_total} queued"
    );

    // Loops inside a carrier's payload — `ssh host 'until …'` — are words to the
    // outer tree and are not counted here.
    let loops_total: usize = loops.values().sum();
    println!(
        "\nloops in the outer script — while/until, and for over a counted range — {loops_total}, read for a Poll:"
    );
    let mut by_count: Vec<_> = loops.iter().collect();
    by_count.sort_by_key(|(_, count)| std::cmp::Reverse(**count));
    for (name, count) in by_count {
        let witness = loop_witness.get(name).map(String::as_str).unwrap_or("");
        println!("  {name:<52} {count:>8}   {witness}");
    }

    println!("\nwhat the bodies that do more hold — the first word of each command, a set:");
    let mut by_count: Vec<_> = bodies.iter().collect();
    by_count.sort_by_key(|(_, (count, _))| std::cmp::Reverse(*count));
    for (words, (count, witness)) in by_count.into_iter().take(show) {
        println!("  {words:<52} {count:>8}   {witness}");
    }

    if let Some(wanted) = &sample {
        println!("\nwhat `{wanted}` looked like:");
        for cmd in &examples {
            println!("  {cmd}");
        }
    }

    Ok(())
}
