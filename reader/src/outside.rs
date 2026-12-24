//! What a step did that no file here shows: to another machine, a phone, a
//! service, a database, or a process that was running.
//!
//! In the command's own words, and only for what changes something: `kubectl
//! rollout restart` is here and `kubectl get` is not, whichever machine they ran
//! on. A step this has no rule for says nothing.

use crate::checks::says_check;
use crate::shell_files::Step;
use crate::shell_ops::{Op, basename, innermost, resolve};

/// One act: `kubectl rollout restart` on `deployment/health`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Outside {
    pub did: String,
    /// What it was done to, where the command says.
    pub on: Option<String>,
}

/// A commit a step makes on this machine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Commit {
    /// Where, when the text says.
    pub dir: Option<String>,
    /// The first line of its message, when that is in the text.
    pub subject: Option<String>,
}

/// The commit a step makes, if it makes one.
pub fn commit(step: &Step, home: &str) -> Option<Commit> {
    let argv = innermost(&step.argv);
    let mut dir = step.cwd.clone();
    let (mut subject, mut commits) = (None, false);
    let mut words = argv.iter().skip(1).map(String::as_str);
    while let Some(word) = words.next() {
        let message = word.strip_prefix("--message=").or(match word {
            // `-m`, and `m` at the end of other letters: `-qm`.
            "--message" => words.next(),
            _ if commits
                && word.ends_with('m')
                && word.starts_with('-')
                && !word.starts_with("--") =>
            {
                words.next()
            }
            _ => None,
        });
        match word {
            "-C" if !commits => {
                dir = words
                    .next()
                    .and_then(|to| resolve(to, dir.as_deref(), home))
            }
            "-c" if !commits => drop(words.next()),
            "commit" => commits = true,
            _ if !commits && !word.starts_with('-') => return None,
            _ => {}
        }
        // One the shell was to work out is not in the text.
        subject = subject.or(message
            .filter(|message| !message.contains(['$', '`']))
            .and_then(|message| message.lines().next())
            .map(str::to_string));
    }
    let here = step.host.is_none() && basename(argv.first()?) == "git";
    (here && commits).then_some(Commit { dir, subject })
}

/// What a tool other than the shell did outside the files, by its name alone: a
/// connector's tool named for a look did nothing.
pub fn of_tool(name: &str) -> Option<Outside> {
    const LOOKS: &[&str] = &[
        "check", "download", "export", "fetch", "find", "get", "guide", "help", "list", "open",
        "preview", "query", "read", "search", "suggest", "view", "wait",
    ];
    let did = match name {
        "SendMessage" => "sent a message".to_string(),
        "Agent" | "Task" => "started an agent".to_string(),
        "Workflow" => "ran a workflow".to_string(),
        _ => {
            let (server, tool) = name.strip_prefix("mcp__")?.split_once("__")?;
            let words = tool.replace(['_', '-'], " ");
            if LOOKS.contains(&words.split(' ').next()?) {
                return None;
            }
            let server = server.trim_start_matches("claude_ai_").replace('_', " ");
            format!("{server}: {words}")
        }
    };
    Some(Outside { did, on: None })
}

/// The words that make a program's command change what it reaches. Any other it is
/// given is a look, or a change to files.
const ACTS: &[(&str, &[&str])] = &[
    ("git", &["push"]),
    (
        "kubectl",
        &[
            "annotate",
            "apply",
            "cordon",
            "cp",
            "create",
            "delete",
            "drain",
            "edit",
            "label",
            "patch",
            "replace",
            "rollout restart",
            "rollout undo",
            "run",
            "scale",
            "set",
            "uncordon",
        ],
    ),
    ("helm", &["install", "rollback", "uninstall", "upgrade"]),
    ("docker", CONTAINER),
    ("podman", CONTAINER),
    (
        "adb",
        &[
            "install",
            "install-multiple",
            "push",
            "reboot",
            "shell am broadcast",
            "shell am force-stop",
            "shell am start",
            "shell am startservice",
            "shell input",
            "shell monkey",
            "shell pm clear",
            "shell pm disable-user",
            "shell pm enable",
            "shell pm grant",
            "shell pm install",
            "shell pm revoke",
            "shell pm uninstall",
            "shell reboot",
            "shell rm",
            "shell setprop",
            "shell settings delete",
            "shell settings put",
            "shell svc",
            "uninstall",
        ],
    ),
    (
        "fastboot",
        &["boot", "erase", "flash", "flashing", "oem", "reboot"],
    ),
    (
        "gh",
        &[
            "issue close",
            "issue comment",
            "issue create",
            "issue edit",
            "pr close",
            "pr comment",
            "pr create",
            "pr edit",
            "pr merge",
            "release create",
            "release delete",
            "repo create",
            "repo delete",
            "repo edit",
            "run cancel",
            "run rerun",
            "secret set",
            "workflow run",
        ],
    ),
    (
        "launchctl",
        &[
            "bootout",
            "bootstrap",
            "disable",
            "enable",
            "kickstart",
            "kill",
            "load",
            "remove",
            "start",
            "stop",
            "submit",
            "unload",
        ],
    ),
    (
        "systemctl",
        &[
            "daemon-reload",
            "disable",
            "enable",
            "kill",
            "mask",
            "reboot",
            "reload",
            "reset-failed",
            "restart",
            "start",
            "stop",
            "unmask",
        ],
    ),
    ("nixos-rebuild", &["boot", "switch", "test"]),
    ("home-manager", &["switch"]),
    ("tofu", &["apply", "destroy", "import"]),
    ("terraform", &["apply", "destroy", "import"]),
    ("brew", &["install", "uninstall", "upgrade"]),
    ("cargo", &["publish"]),
    ("agent-console", &["sudo"]),
    (
        "task",
        &[
            "add", "close", "done", "drop", "edit", "move", "reopen", "start", "undo", "update",
        ],
    ),
];

const CONTAINER: &[&str] = &[
    "compose down",
    "compose up",
    "kill",
    "push",
    "restart",
    "rm",
    "run",
    "start",
    "stop",
];

/// Flags of these programs whose value would be read as one of their words.
const VALUED: &[&str] = &[
    "-C",
    "-H",
    "-R",
    "-c",
    "-f",
    "-l",
    "-n",
    "-s",
    "-u",
    "--after",
    "--body",
    "--context",
    "--kubeconfig",
    "--namespace",
    "--prepend",
    "--priority",
    "--project",
    "--repo",
    "--subject",
    "--to",
];

/// Words in a script's own name that say what running it does.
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

/// What a step did outside the files, in the order the command says it.
pub fn of(step: &Step) -> Vec<Outside> {
    if matches!(
        step.op,
        Some(Op::Nested { .. } | Op::Remote { .. } | Op::RemoteRun { .. })
    ) {
        return Vec::new();
    }
    let act = |did: String, on: Option<String>| Outside { did, on };
    if let Some(host) = &step.host {
        let changed: Vec<Outside> = step
            .away
            .iter()
            .filter(|used| used.write && !passing(&used.path))
            .map(|used| act(format!("changed files on {host}"), Some(used.path.clone())))
            .collect();
        if !changed.is_empty() {
            return changed;
        }
    }
    if let Some(Op::Sql { source, .. }) = &step.op {
        return crate::sql::read(source)
            .writes
            .into_keys()
            .map(|table| act("changed a database".to_string(), Some(table)))
            .collect();
    }
    acted(&step.argv).into_iter().collect()
}

/// A path nobody keeps: where a script leaves what it needs for a moment, on a
/// machine or a phone.
fn passing(path: &str) -> bool {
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

/// What one command's words did.
fn acted(argv: &[String]) -> Option<Outside> {
    let argv = innermost(argv);
    let program = basename(argv.first()?);
    let words = operands(program, argv);
    let has = |flag: &str| argv.iter().any(|word| word == flag);
    if has("--help") {
        return None;
    }
    if let Some((_, acts)) = ACTS.iter().find(|(name, _)| *name == program) {
        let said = words.join(" ");
        let act = acts.iter().find(|act| {
            said.strip_prefix(**act)
                .is_some_and(|rest| rest.is_empty() || rest.starts_with(' '))
        })?;
        let rest = said[act.len()..].trim_start();
        // The operands after the act's own words.
        let after = || {
            let mut left = act.len();
            words.iter().copied().skip_while(move |word| {
                let own = left > 0;
                left = left.saturating_sub(word.len() + 1);
                own
            })
        };
        let on = match program {
            "adb" if *act == "shell input" => String::new(),
            "adb"
                if *act == "shell rm"
                    && rest
                        .split(' ')
                        .all(|word| word.starts_with('-') || passing(word)) =>
            {
                return None;
            }
            // The rest of a phone's command is one act: `am start org.example/.Main`.
            "adb" => rest.to_string(),
            // A kind and a name, or both in one word.
            "kubectl" => match after().next() {
                Some(kind) if !kind.contains('/') => after().take(2).collect::<Vec<_>>().join(" "),
                one => one.unwrap_or_default().to_string(),
            },
            // Where it went is git's to say; what follows is a remote's name.
            "git" => {
                return Some(Outside {
                    did: "pushed".to_string(),
                    on: None,
                });
            }
            _ => after().next().unwrap_or_default().to_string(),
        };
        return Some(Outside {
            did: format!("{program} {act}"),
            on: short(&on),
        });
    }
    match program {
        "kill" | "pkill" | "killall" if !has("-0") => Some(Outside {
            did: "stopped a process".to_string(),
            on: None,
        }),
        "scp" | "rsync" => {
            let (host, path) = words.last()?.split_once(':')?;
            let host = host.rsplit('@').next().unwrap_or(host);
            (!host.contains('/') && !path.starts_with("//") && !passing(path)).then(|| Outside {
                did: format!("copied to {}", host.split('.').next().unwrap_or(host)),
                on: short(path),
            })
        }
        "curl" => sent(argv),
        "pnpm" | "npm" | "yarn" => {
            let script = words.iter().position(|word| *word != "run")?;
            (words[script] != "install" && deploys(words[script])).then(|| Outside {
                did: format!("{program} {}", words[..=script].join(" ")),
                on: None,
            })
        }
        _ => {
            let ran = argv[0].contains('/') || program.contains('.');
            // `--apply` is how a tool that only plans is told to act; nix's is a
            // function to apply.
            let applies = has("--apply") && program != "nix";
            (applies || ran && deploys(program)).then(|| Outside {
                did: format!("ran {program}"),
                on: short(words.first().copied().unwrap_or_default()),
            })
        }
    }
}

/// A command's words after its name, without its flags. What `adb shell` is given
/// has flags of its own, and is kept whole.
fn operands<'a>(program: &str, argv: &'a [String]) -> Vec<&'a str> {
    let mut out: Vec<&str> = Vec::new();
    let mut words = argv.iter().skip(1).map(String::as_str);
    while let Some(word) = words.next() {
        let own = program != "adb" || out.is_empty();
        if own && VALUED.contains(&word) {
            words.next();
        } else if !word.starts_with('-') {
            out.push(word);
        }
    }
    out
}

/// Whether a script's own name says it puts something in place, and is not one
/// that checks it.
fn deploys(name: &str) -> bool {
    !says_check(name)
        && name
            .split(|c: char| !c.is_ascii_alphanumeric())
            .any(|word| DEPLOYS.contains(&word))
}

/// What a `curl` that sends something sent, and where.
fn sent(argv: &[String]) -> Option<Outside> {
    let after = |flags: &[&str]| {
        argv.iter()
            .position(|word| flags.contains(&word.as_str()))
            .and_then(|at| argv.get(at + 1))
    };
    let data = argv.iter().any(|word| {
        [
            "-d",
            "--data",
            "--json",
            "-F",
            "--form",
            "-T",
            "--upload-file",
        ]
        .iter()
        .any(|flag| word == flag || word.starts_with(&format!("{flag}-")))
    });
    let method = match after(&["-X", "--request"]) {
        Some(method) => method.as_str(),
        None if data && !argv.iter().any(|word| word == "-G" || word == "--get") => "POST",
        None => return None,
    };
    if matches!(method, "GET" | "HEAD" | "OPTIONS") {
        return None;
    }
    let url = argv
        .iter()
        .find(|word| word.starts_with("http://") || word.starts_with("https://"))?
        .split_once("://")?
        .1;
    Some(Outside {
        did: method.to_string(),
        on: short(url.split('?').next().unwrap_or(url)),
    })
}

/// What an act was on, no longer than a phone's line or two holds.
fn short(words: &str) -> Option<String> {
    const MOST: usize = 80;
    if words.is_empty() {
        return None;
    }
    Some(match words.char_indices().nth(MOST) {
        Some((at, _)) => format!("{}…", &words[..at]),
        None => words.to_string(),
    })
}
