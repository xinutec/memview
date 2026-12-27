//! What `git` is asked, or does.

use super::super::says::Given;
use super::asked::{Asked, Kind, given};
use super::names::{clipped, code, either, files};
use super::programs::Search;

const HOW_MUCH: &str = "--stat --shortstat --numstat";
const WHICH: &str = "--name-only --name-status";
const LOOKS: &str = "--no-color --color= --date= --format= --pretty=";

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
    let has = |given: &Given, flags: &str| given.long.iter().any(|it| among(it, flags));
    let of_paths = |word: &str, paths: &[&str]| match paths {
        [] => String::new(),
        paths => format!(" {word} {}", files(paths)),
    };
    let changed = |given: &Given, verb: &str| match (has(given, HOW_MUCH), has(given, WHICH)) {
        (true, _) => format!("how much {verb}"),
        (_, true) if verb == "is staged" => "which files are staged".to_string(),
        (_, true) => format!("which files {verb}"),
        _ => format!("what {verb}"),
    };
    Some(match command {
        "grep" => Search::read("grep", args)?.asked(&[], Some("the repository"))?,
        "status" => {
            let given = given(args, "", "sb", "--short --porcelain --branch")?;
            let of = format!("what is not committed{}", of_paths("in", &given.operands));
            Asked::of(Kind::List("uncommitted files"), "Show", of)
        }
        "log" => {
            let more = "--oneline --decorate --no-decorate --reverse --follow --graph --patch \
                        --grep= --since= --until= --author= --all --no-merges";
            let long = [HOW_MUCH, WHICH, LOOKS, more].join(" ");
            let given = given(args, "nSG", "nSGp", &long)?;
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
            for flag in &given.long {
                match flag.split_once('=').unwrap_or((flag, "")) {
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
            match given.has("p") || has(&given, &detail) {
                true => asked.also(", with what changed"),
                false => asked,
            }
        }
        "diff" => {
            let long = [HOW_MUCH, WHICH, LOOKS, "--cached --staged"].join(" ");
            let given = given(args, "U", "pwbUM", &long)?;
            let (spans, commits, paths) = sorted(&given);
            let staged = has(&given, "--cached --staged");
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
            let given = given(args, "", "sp", &long)?;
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
            match given.has("s") || has(&given, "--no-patch") {
                true => show(format!("commit {of}")),
                false => show(changed(&given, &format!("{of} changed")) + &of_paths("in", &paths)),
            }
        }
        "ls-files" => {
            let given = given(args, "", "z", "")?;
            let of = format!("the tracked files{}", of_paths("of", &given.operands));
            Asked::of(Kind::List("files"), "Show", of)
        }
        "fetch" => {
            given(args, "", "qpt", "--quiet --prune --tags --all")?;
            does("Fetch", String::new())
        }
        "pull" => {
            given(args, "", "q", "--quiet --ff-only --rebase")?;
            does("Pull", String::new())
        }
        "push" => {
            let force = "--force --force-with-lease";
            let given = given(args, "", "quf", &format!("--quiet {force}"))?;
            if given.operands.iter().any(|it| it.starts_with([':', '+'])) {
                return None;
            }
            let forced = given.has("f") || has(&given, force);
            does("Push", if forced { "by force" } else { "" }.to_string())
        }
        "add" => {
            let given = given(args, "", "Af", "--all")?;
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
            let given = given(args, "mF", "qmFa", long)?;
            let about = given.value('m').and_then(|message| message.lines().next());
            let about = about.map(|about| format!("“{}”", clipped(about, 90)));
            let paths = (!given.operands.is_empty()).then(|| files(&given.operands));
            let last = has(&given, "--amend").then(|| "to the last commit".to_string());
            let verb = if last.is_some() { "Add" } else { "Commit" };
            let of: Vec<String> = [paths, last, about].into_iter().flatten().collect();
            let mut asked = does(verb, of.join(", "));
            if given.has("a") {
                asked = asked.also(", with every change");
            }
            if has(&given, "--no-verify") {
                asked = asked.also(", without its checks");
            }
            asked
        }
        _ => return None,
    })
}

fn among(flag: &str, flags: &str) -> bool {
    flags.split_whitespace().any(|it| it == flag)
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
