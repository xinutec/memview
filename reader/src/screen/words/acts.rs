//! What is done outside the files here where no sentence of [`super::book`] says it: a
//! signal, something sent, a script by its own name. And what is done, said as done.

use std::collections::BTreeMap;

use super::super::says::Given;
use super::asked::{Asked, Kind};
use super::names::{clipped, code, either, files, one_line};
use super::{Stage, itself};
use crate::checks::says_check;
use crate::shell_ops::{Op, basename, classify};

/// What a command does by its name alone, or by one option: it is run.
pub(super) fn done(argv: &[String], stage: &Stage) -> Option<Asked> {
    let (program, args) = argv.split_first()?;
    let act = |verb, of: String| Some(Asked::of(Kind::Act, verb, of));
    let run = || act("Run", code(&itself(stage)));
    let text: Vec<String> = stage.text.iter().cloned().collect();
    if let Op::Sql { source, database } = classify(argv, &text, Some("/"), "~") {
        return tables(&source, &database);
    }
    match (basename(program), args) {
        ("kill" | "pkill" | "killall", _) => signal(basename(program), args),
        ("curl", _) if sends(args) => run(),
        ("scp" | "rsync", [.., to]) if is_far(to) => run(),
        ("git", _) => {
            let verb = |arg: &&String| *arg == "push" || *arg == "stash";
            (args.iter().find(verb)? == "push").then(run)?
        }
        ("agent-console", [sudo, command]) if sudo == "sudo" => {
            let command = clipped(&one_line(command), 80);
            act("Run", format!("as root {}", code(&command)))
        }
        ("pnpm" | "npm" | "yarn", [run, name, ..]) if run == "run" && deploys(name) => {
            act("Run", code(name))
        }
        // What `nix` applies is a function.
        ("nix", _) => None,
        (name, args) => {
            // A tool that only plans is told so to act.
            let applies = args.iter().take_while(|word| *word != "--");
            let applies = applies.into_iter().any(|word| word == "--apply") && name != "grep";
            let script = program.contains('/') || name.contains('.');
            (applies || script && deploys(name)).then(run)?
        }
    }
}

/// What a database is asked, or has done to it, by its tables.
fn tables(source: &str, database: &[String]) -> Option<Asked> {
    let queried = crate::sql::read(source);
    let whole = source.to_lowercase();
    let whole = whole.contains("drop database") || whole.contains("create database");
    let of = |tables: &BTreeMap<String, usize>| {
        let named: Vec<String> = tables.keys().map(|name| code(name)).collect();
        let noun = if whole { "database" } else { "table" };
        let some = if named.len() == 1 { "" } else { "s" };
        let place = database
            .first()
            .map(|file| format!(" in {}", files(&[file])));
        let place = place.unwrap_or_default();
        format!("the {noun}{some} {}{place}", either(&named, "and"))
    };
    if queried.writes.is_empty() {
        return match queried.reads.is_empty() {
            true => None,
            false => Asked::read(of(&queried.reads)),
        };
    }
    let looks = ["select", "show", "describe"];
    let mut verbs = queried
        .verbs
        .keys()
        .filter(|verb| !looks.contains(&verb.as_str()));
    let only = verbs.next().filter(|_| verbs.next().is_none());
    let (verb, to) = match only.map(String::as_str) {
        Some("insert") => ("Add", "to "),
        Some("delete") => ("Delete", "from "),
        Some("truncate") => ("Empty", ""),
        Some("create") => ("Make", ""),
        Some("drop") => ("Remove", ""),
        _ => ("Change", ""),
    };
    Some(Asked::of(
        Kind::Act,
        verb,
        to.to_string() + &of(&queried.writes),
    ))
}

/// What ends a process, or sends it another signal. `kill -0` only asks for it.
fn signal(program: &str, args: &[String]) -> Option<Asked> {
    const ENDS: &[&str] = &["9", "15", "KILL", "TERM", "INT", "HUP", "QUIT"];
    let named = |arg: &String| {
        let name = arg.strip_prefix('-')?;
        let says = |c: char| c.is_ascii_uppercase() || c.is_ascii_digit();
        (name != "P" && name != "U" && name.chars().all(says)).then(|| name.to_string())
    };
    let signal = args.iter().find_map(named);
    let verb = match signal.as_deref() {
        Some("0") => "",
        Some("STOP") => "Pause",
        Some("CONT") => "Resume",
        Some(other) if !ENDS.contains(&other) => "Signal",
        _ => "Stop",
    };
    let rest: Vec<String> = args
        .iter()
        .filter(|arg| named(arg).is_none())
        .cloned()
        .collect();
    let given = Given::read(&rest, "P:u:U:s:");
    let with = match signal.filter(|_| verb == "Signal") {
        Some(name) => format!(" with {}", code(&name)),
        None => String::new(),
    };
    let act = |of: String| Asked::of(Kind::Act, verb, of + &with);
    Some(match (program, given.operands.as_slice()) {
        (_, ids) if verb.is_empty() => Asked::of(
            Kind::Show,
            "Show",
            format!("whether process {} runs", files(ids)),
        ),
        (_, []) => act("the processes it is given".to_string()),
        ("kill", ids) => Asked {
            part: Some(files(ids)),
            ..act("a process".to_string())
        },
        (_, names) => act(format!("the processes of {}", files(names))),
    })
}

/// Whether a `curl` sends something, whatever else it is told.
fn sends(args: &[String]) -> bool {
    let after = |flags: &[&str]| {
        let at = args.iter().position(|arg| flags.contains(&arg.as_str()));
        at.and_then(|at| args.get(at + 1)).map(String::as_str)
    };
    let data = |arg: &String| {
        let flag = ["-d", "-F", "-T", "--json", "--upload-file"].contains(&arg.as_str());
        flag || arg.starts_with("--data") || arg.starts_with("--form")
    };
    let asks = args.iter().any(|arg| arg == "-G" || arg == "--get");
    match after(&["-X", "--request"]) {
        Some(method) => !matches!(method, "GET" | "HEAD" | "OPTIONS"),
        None => !asks && args.iter().any(data),
    }
}

/// Whether a script's own name says that it puts something in place, and not that it checks
/// it.
fn deploys(name: &str) -> bool {
    const DEPLOYS: &[&str] = &[
        "deploy",
        "enrol",
        "install",
        "provision",
        "publish",
        "release",
        "switch",
        "sync",
        "upgrade",
        "upload",
    ];
    let mut words = name.split(|c: char| !c.is_ascii_alphanumeric());
    !says_check(name) && words.any(|word| DEPLOYS.contains(&word))
}

/// Whether a copy goes to another machine, and to a place somebody keeps.
pub(super) fn is_far(to: &str) -> bool {
    to.split_once(':').is_some_and(|(host, path)| {
        host.len() > 1 && !host.contains('/') && !path.starts_with("//") && !passing(path)
    })
}

/// A path nobody keeps: where a script leaves what it needs for a moment, on a machine or
/// a phone.
pub(crate) fn passing(path: &str) -> bool {
    const GONE: &[&str] = &[
        "/tmp/",
        "/private/tmp/",
        "/var/tmp/",
        "/dev/",
        "/run/",
        "/data/local/tmp/",
    ];
    let screen = path.strip_prefix("/sdcard/").is_some_and(|name| {
        !name.contains('/') && (name.ends_with(".xml") || name.ends_with(".png"))
    });
    screen || GONE.iter().any(|gone| path.starts_with(gone))
}

/// A verb of something done: `Deploy` is `Deployed`.
pub(crate) fn past(verb: &str) -> String {
    const OWN: &[(&str, &str)] = &[
        ("Forbid", "Forbade"),
        ("Forget", "Forgot"),
        ("Keep", "Kept"),
        ("Let", "Let"),
        ("Make", "Made"),
        ("Put", "Put"),
        ("Rerun", "Reran"),
        ("Run", "Ran"),
        ("Send", "Sent"),
        ("Set", "Set"),
        ("Take", "Took"),
        ("Tell", "Told"),
        ("Undo", "Undid"),
        ("Signal", "Signalled"),
        ("Label", "Labelled"),
        ("Write", "Wrote"),
    ];
    if let Some((_, past)) = OWN.iter().find(|(own, _)| *own == verb) {
        return past.to_string();
    }
    match verb.strip_suffix('y') {
        Some(stem) if !stem.ends_with(['a', 'e', 'o']) => format!("{stem}ied"),
        _ if verb.ends_with('e') => format!("{verb}d"),
        _ if verb.ends_with(['p']) && !verb.ends_with("mp") => format!("{verb}ped"),
        _ => format!("{verb}ed"),
    }
}
