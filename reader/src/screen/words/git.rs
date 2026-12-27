//! What `git` is asked, or does.

use super::super::says::Given;
use super::asked::{Asked, Kind, given};
use super::names::{clipped, code, either, files};
use super::programs::Search;

const HOW_MUCH: &str = "--stat --shortstat --numstat";
const WHICH: &str = "--name-only --name-status";
const LOOKS: &str = "--no-color --color? --date= --format= --pretty?";

pub(super) fn git(args: &[String]) -> Option<Asked> {
    // Before its command only where it runs.
    let (mut rest, mut place) = (args, None);
    while let [flag, more @ ..] = rest
        && flag.starts_with('-')
    {
        let valued = match flag.as_str() {
            "-C" | "-c" => true,
            "--no-pager" | "-P" => false,
            _ => return None,
        };
        place = more.first().filter(|_| flag == "-C").or(place);
        rest = more.get(usize::from(valued)..)?;
    }
    let (command, args) = rest.split_first()?;
    let mut asked = command_of(command, args)?;
    if let Some(dir) = place {
        let of = format!("{} in {}", asked.of, files(&[dir]));
        asked.of = of.trim_start().to_string();
    }
    Some(asked)
}

fn command_of(command: &str, args: &[String]) -> Option<Asked> {
    let show = |of: String| Asked::of(Kind::Show, "Show", of);
    let does = |verb, of: String| Asked::of(Kind::Do, verb, of);
    let of_paths = |word: &str, paths: &[&str]| match paths {
        [] => String::new(),
        paths => format!(" {word} {}", files(paths)),
    };
    let changed = |given: &Given, verb: &str| match (given.has(HOW_MUCH), given.has(WHICH)) {
        (true, _) => format!("how much {verb}"),
        (_, true) if verb == "is staged" => "which files are staged".to_string(),
        (_, true) => format!("which files {verb}"),
        _ => format!("what {verb}"),
    };
    Some(match command {
        "grep" => Search::read("grep", args)?.asked(&[], Some("the repository"))?,
        "status" => {
            let given = given(args, "sb --short --porcelain --branch")?;
            let of = format!("what is not committed{}", of_paths("in", &given.operands));
            Asked::of(Kind::List("uncommitted files"), "Show", of)
        }
        "log" => {
            let more = "--oneline --decorate --no-decorate --reverse --follow --graph --patch \
                        --grep= --since= --until= --author= --all --no-merges";
            let long = [HOW_MUCH, WHICH, LOOKS, more].join(" ");
            let given = given(args, &format!("pn:S:G: {long}"))?;
            let (spans, commits, paths) = sorted(&given);
            let mut of = match given.count() {
                Some(1) => "the last commit".to_string(),
                Some(count) => format!("the last {count} commits"),
                None => "the commits".to_string(),
            };
            of += &of_paths("of", &paths);
            match (spans.as_slice(), commits.as_slice()) {
                ([], []) | ([], ["HEAD"]) => {}
                ([span], []) => of += &format!(" in {}", code(span)),
                ([], [commit]) => of += &format!(" of {}", code(commit)),
                _ => return None,
            }
            let mut whole = false;
            for (flag, value) in &given.long {
                match (*flag, value.unwrap_or_default()) {
                    ("--grep", about) => of += &format!(" about {}", code(about)),
                    ("--since", time) => of += &format!(" since {time}"),
                    ("--until", time) => of += &format!(" until {time}"),
                    ("--author", name) => of += &format!(" by {name}"),
                    ("--all", _) => of += " of every branch",
                    ("--no-merges", _) => of += " that are no merges",
                    ("--format" | "--pretty", format) => whole |= format.contains(['b', 'B']),
                    _ => {}
                }
            }
            if let Some(text) = given.value('S').or(given.value('G')) {
                of += &format!(" touching {}", code(text));
            }
            let things = if whole { "lines" } else { "commits" };
            let asked = Asked::of(Kind::List(things), "Show", of);
            let detail = [HOW_MUCH, WHICH, "--patch"].join(" ");
            match given.has("p") || given.has(&detail) {
                true => asked.also(", with what changed"),
                false => asked,
            }
        }
        "diff" => {
            let long = [HOW_MUCH, WHICH, LOOKS, "--cached --staged"].join(" ");
            let given = given(args, &format!("pwbMU: {long}"))?;
            let (spans, commits, paths) = sorted(&given);
            let staged = given.has("--cached --staged");
            let mut of = changed(&given, if staged { "is staged" } else { "changed" });
            match (spans.as_slice(), commits.as_slice()) {
                ([], []) => {}
                ([span], []) => of += &format!(" in {}", code(span)),
                ([], [since]) => of += &format!(" since {}", code(since)),
                ([], [from, to]) => of += &format!(" from {} to {}", code(from), code(to)),
                _ => return None,
            }
            show(of + &of_paths("in", &paths))
        }
        "show" => {
            let long = [HOW_MUCH, WHICH, LOOKS, "--no-patch --oneline"].join(" ");
            let given = given(args, &format!("sp {long}"))?;
            let (_, commits, paths) = sorted(&given);
            if let [only] = given.operands.as_slice()
                && let Some((commit, path)) = only.split_once(':')
            {
                return Asked::read(format!("{} as of {}", files(&[path]), code(commit)));
            }
            let commits: Vec<String> = commits.iter().map(|it| code(it)).collect();
            let of = match commits.as_slice() {
                [] => code("HEAD"),
                some => either(some, "and"),
            };
            match given.has("s") || given.has("--no-patch") {
                true => show(format!("commit {of}")),
                false => show(changed(&given, &format!("{of} changed")) + &of_paths("in", &paths)),
            }
        }
        "ls-files" => {
            let given = given(args, "z")?;
            let of = format!("the tracked files{}", of_paths("of", &given.operands));
            Asked::of(Kind::List("files"), "Show", of)
        }
        "fetch" => {
            given(args, "qpt --quiet --prune --tags --all")?;
            does("Fetch", String::new())
        }
        "pull" => {
            given(args, "q --quiet --ff-only --rebase")?;
            does("Pull", String::new())
        }
        "push" => push(args)?,
        "checkout" | "restore" if args.first().is_some_and(|arg| arg == "--") => does(
            "Put back",
            format!("{} as committed", files(&Given::read(args, "").operands)),
        ),
        "restore" => {
            let given = given(args, "S --staged")?;
            match given.has("S") || given.has("--staged") {
                true => does("Unstage", files(&given.operands)),
                false => does(
                    "Put back",
                    format!("{} as committed", files(&given.operands)),
                ),
            }
        }
        "add" => {
            let given = given(args, "Af --all")?;
            does(
                "Stage",
                match given.operands.as_slice() {
                    [] => "everything".to_string(),
                    some => files(some),
                },
            )
        }
        "commit" => {
            let long = "--quiet --amend --no-edit --no-verify --allow-empty";
            let given = given(args, &format!("qam:F: {long}"))?;
            let about = given.value('m').and_then(|message| message.lines().next());
            let about = about.map(|about| format!("“{}”", clipped(about, 90)));
            let paths = (!given.operands.is_empty()).then(|| files(&given.operands));
            let last = given
                .has("--amend")
                .then(|| "to the last commit".to_string());
            let verb = if last.is_some() { "Add" } else { "Commit" };
            let of: Vec<String> = [paths, last, about].into_iter().flatten().collect();
            let mut asked = does(verb, of.join(", "));
            if given.has("a") {
                asked = asked.also(", with every change");
            }
            if given.has("--no-verify") {
                asked = asked.also(", without its checks");
            }
            asked
        }
        _ => return None,
    })
}

/// A push, and which branches it is of where that is not the main one.
fn push(args: &[String]) -> Option<Asked> {
    let force = "--force --force-with-lease?";
    let long = "--quiet --set-upstream --no-verify --tags --delete";
    let given = given(args, &format!("quf {long} {force}"))?;
    let (at, refs) = match given.operands.split_first() {
        Some((at, refs)) => (*at, refs),
        None => ("", [].as_slice()),
    };
    // Of `a:b` what it is there.
    let branch = |it: &&&str| {
        let name = it.rsplit(':').next().unwrap_or(it).trim_start_matches('+');
        name.strip_prefix("refs/heads/").unwrap_or(name).to_string()
    };
    let names = |refs: Vec<String>| {
        let names: Vec<String> = refs.iter().map(|it| code(it)).collect();
        either(&names, "and")
    };
    let all: Vec<String> = refs.iter().map(|it| branch(&it)).collect();
    let act = |verb, of: String| Asked::of(Kind::Act, verb, of);
    let is_gone = |it: &&str| it.starts_with(':');
    let asked = match refs {
        [_, ..] if given.has("--delete") || refs.iter().all(is_gone) => {
            act("Remove", format!("the branch {} on {at}", names(all)))
        }
        _ if refs.iter().any(is_gone) => return None,
        _ if given.has("--tags") => act("Push", "the tags".to_string()),
        _ => {
            let forced = given.has("f") || given.has(force);
            let forced = forced || refs.iter().any(|it| it.starts_with('+'));
            let others = all.into_iter().filter(|it| !is_commit(it)).collect();
            act(if forced { "Force-push" } else { "Push" }, names(others))
        }
    };
    Some(match given.has("--no-verify") {
        true => asked.also(", without its checks"),
        false => asked,
    })
}

/// What a command is asked about: spans of commits, single ones, files.
fn sorted<'a>(given: &Given<'a>) -> (Vec<&'a str>, Vec<&'a str>, Vec<&'a str>) {
    let (mut spans, mut commits, mut paths) = (Vec::new(), Vec::new(), Vec::new());
    for operand in &given.operands {
        match operand {
            span if is_span(span) => spans.push(*span),
            commit if is_commit(commit) => commits.push(*commit),
            path => paths.push(*path),
        }
    }
    (spans, commits, paths)
}

/// Whether a word names a commit: `HEAD~1`, `origin/main`, an id.
fn is_commit(word: &str) -> bool {
    let id = word.len() >= 7 && word.bytes().all(|b| b.is_ascii_hexdigit());
    let mut named = ["HEAD", "origin/", "@"].iter();
    id || named.any(|start| word.starts_with(start)) || matches!(word, "main" | "master")
}

/// `main..HEAD`, with a commit or nothing on either side.
fn is_span(word: &str) -> bool {
    word.split_once("..").is_some_and(|(a, b)| {
        let side = |it: &str| it.is_empty() || is_commit(it.trim_start_matches('.'));
        side(a) && side(b)
    })
}
