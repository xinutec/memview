//! A phrase book: for each command of a program that is known here, the sentence that says
//! what it does, with slots for the words of its own that belong in it.
//!
//! A sentence stands only where it accounts for every word of the command: an option that
//! is not among those of its program, or an operand with no slot, and it is not said.

use super::super::says::Given;
use super::asked::{Asked, Kind, known};
use super::names::{clipped, code, either, one_line};
use crate::shell_ops::machine;

/// A program by its names, the options it takes as [`Given::read`] has them, and what is
/// said of each of its commands, by the words and the options that make it that command:
/// the first that can be said is.
///
/// In a sentence `{1}` is the first operand after the command's own words, `{*}` are those
/// not said yet, `{-n}` and `{--name}` the values of an option, and `{@}` things by their
/// kind and their names. Of a path its last part is said; `{1.}` is what follows the last dot
/// of a word, `{1_}` what a key is called, `{1:}` and `{1/}` what is before its colon
/// or its slash, `{1=}` what follows its `=`, `{1@}` the machine in an address, and what
/// `{~1}` stands for is known and not said. What is in brackets is
/// left out where a slot in it has nothing to say, or is what follows the bar there.
///
/// One that ends in `!` is of something done that no file here shows: there, and where its
/// sentence cannot be said, the command itself is. A `!` alone is of one with options no
/// sentence should pass over. One that ends in `*` shows several things, a line each.
type Entry = (
    &'static str,
    &'static str,
    &'static [(&'static str, &'static str)],
);

const BOOK: &[Entry] = &[
    // Services and machines.
    (
        "systemctl",
        "qft:p:n: --user --system --no-block --quiet --wait --no-pager --no-legend --all \
         --type= --state= --failed --property= --value --full",
        &[
            ("start", "Start {*}!"),
            ("stop", "Stop {*}!"),
            ("kill", "Stop {*}!"),
            ("restart", "Restart {*}!"),
            ("reload", "Reload {*}!"),
            ("enable", "Enable {*}!"),
            ("disable", "Disable {*}!"),
            ("mask", "Mask {*}!"),
            ("unmask", "Unmask {*}!"),
            ("reset-failed", "Forget that[ {*}| anything] failed!"),
            ("daemon-reload", "Reload the units!"),
            ("reboot", "Restart the machine!"),
            ("poweroff", "Turn off the machine!"),
            ("is-active", "Show whether {1} runs"),
            ("is-active", "Show which of {*} run*"),
            ("is-enabled", "Show whether {*} is enabled"),
            ("is-failed", "Show whether {*} failed"),
            ("is-system-running", "Show how the machine is doing"),
            ("status", "Show how[ {*}| the machine] is doing"),
            ("show", "Show the state of {*}"),
            ("cat", "Read the unit {*}"),
            ("list-timers", "Show the timers[ {*}]*"),
            ("list-units", "Show the units[ {*}]*"),
            ("list-unit-files", "Show the units[ {*}]*"),
            ("--failed", "Show the units that failed*"),
        ],
    ),
    (
        "launchctl",
        "kpwl:o:e:s:c:",
        &[
            ("kickstart -k", "Restart {1.}!"),
            ("kickstart", "Start {1.}!"),
            ("start", "Start {1.}!"),
            ("stop", "Stop {1.}!"),
            ("kill", "Stop {2.}{~1}!"),
            ("enable", "Enable {1.}!"),
            ("disable", "Disable {1.}!"),
            ("bootstrap", "Load {2}{~1}!"),
            ("load", "Load {*}!"),
            ("bootout", "Unload {2}{~1}!"),
            ("bootout", "Unload {1.}!"),
            ("unload", "Unload {*}!"),
            ("remove", "Unload {1.}!"),
            ("submit", "Start {-l}{~*}!"),
            ("print", "Show the state of {1.}"),
            ("list", "Show the[ job {1.}| jobs]*"),
        ],
    ),
    (
        "docker podman",
        "dfqatie:v:p:u:w: --rm --all --force --format= --filter= --name= --entrypoint= --network= \
         --tmpfs= --privileged --init --pull= --platform=",
        &[
            ("start", "Start the container {*}!"),
            ("stop", "Stop the container {*}!"),
            ("kill", "Stop the container {*}!"),
            ("restart", "Restart the container {*}!"),
            ("rm", "Remove the container {*}!"),
            ("push", "Push the image {1}!"),
            ("run", "Start a container of {1}{~*}!"),
            ("compose up", "!"),
            ("compose down", "!"),
            ("volume rm", "!"),
            ("system prune", "!"),
            ("ps", "Show the containers*"),
            ("images", "Show the images*"),
            ("logs", "Show the log of {1}"),
            ("inspect", "Show the state of {*}"),
        ],
    ),
    (
        "kubectl",
        "Aawitn:f:p:c:o:l:k: --from= --wait? --ignore-not-found? --replicas= --command \
         --restart= --type= --image= --rm --from-file= --from-literal= --from-env-file= --force \
         --grace-period= --timeout= --labels= --overwrite --patch-file= --now --cascade= --all \
         --all-namespaces --no-headers --tail= --since= --previous --sort-by= --selector= \
         --image-pull-policy= --field-selector= --show-labels --list",
        &[
            ("rollout restart", "Restart {@}[ with {-l}][ in {-n}]!"),
            ("rollout undo", "Roll back {@}[ in {-n}]!"),
            ("rollout status", "Wait until {@}[ in {-n}] is rolled out"),
            ("apply", "Apply {-f}!"),
            ("apply", "Apply {-k}!"),
            ("replace", "Replace {-f}!"),
            ("create", "Make {-f}!"),
            ("create job", "Start {--from} as the job {1}[ in {-n}]!"),
            ("create secret", "Make the secret {2}{~1}[ in {-n}]!"),
            ("create", "Make {@}[ in {-n}]!"),
            ("delete", "Remove {-f}!"),
            ("delete", "Remove {@}[ with {-l}][ in {-n}]!"),
            ("scale", "Scale {@}[ in {-n}] to {--replicas}!"),
            ("patch", "Change {@}[ in {-n}]!"),
            ("edit", "Change {@}[ in {-n}]!"),
            ("annotate", "Annotate {@}[ in {-n}]{~*}!"),
            ("label", "Label {@}[ in {-n}]{~*}!"),
            ("set image", "Change the image of {@}[ in {-n}]{~*}!"),
            ("set env --list", "Show the environment of {@}[ in {-n}]"),
            ("set env", "Change the environment of {@}[ in {-n}]{~*}!"),
            ("set", "Change {1}!"),
            ("run", "Start a pod {1}[ of {--image}][ in {-n}]{~*}!"),
            ("cp", "Copy {1} into the pod {2:}!"),
            ("cp", "Copy a file of the pod {1:} to {2}"),
            ("cordon", "Close the machine {1}!"),
            ("uncordon", "Open the machine {1}!"),
            ("drain", "Empty the machine {1}!"),
            (
                "logs",
                "Show the log of[ {@}| the pods with {-l}][ in {-n}]",
            ),
            ("describe", "Show the state of {@}[ in {-n}]"),
            ("get -o", "Show {@}[ with {-l}][ in {-n}], {-o=}"),
            ("get", "Show {@}[ with {-l}][ in {-n}]*"),
            ("top", "Show what {1} use[ in {-n}]*"),
            ("diff", "Compare {-f} with what runs"),
        ],
    ),
    (
        "helm",
        "in:f: --install --create-namespace --wait --atomic --version= --values= \
         --set= --repo= --timeout=",
        &[
            ("install", "Install {1}{~2}[ in {-n}]!"),
            ("upgrade", "Upgrade {1}{~2}[ to {--version}][ in {-n}]!"),
            ("uninstall", "Uninstall {1}[ in {-n}]!"),
            ("rollback", "Roll back {1}{~*}[ in {-n}]!"),
            ("list", "Show what is installed[ in {-n}]*"),
        ],
    ),
    (
        "nixos-rebuild",
        "I: --flake= --builders= --fast --upgrade",
        &[
            ("switch", "Apply the system's settings!"),
            ("test", "Try the system's settings!"),
            ("boot", "Apply the system's settings at the next start!"),
            ("build", "Build the system"),
        ],
    ),
    (
        "home-manager",
        "b: --flake= --impure --override-input=",
        &[
            ("switch", "Apply the home settings{~*}!"),
            ("build", "Build the home settings"),
            ("generations", "Show the home settings there were*"),
        ],
    ),
    (
        "tofu terraform",
        "--no-color --auto-approve --input= --compact-warnings --out= --target=",
        &[
            (
                "apply",
                "Apply[ {1}| the infrastructure's settings][ for {--target}]!",
            ),
            ("destroy", "Remove the infrastructure!"),
            ("import", "Take over {1}{~2}!"),
            ("plan", "Show what would change in the infrastructure"),
        ],
    ),
    ("reboot", "f", &[("", "Restart the machine!")]),
    ("bash sh zsh", "n", &[("-n", "Check the syntax of {*}")]),
    (
        "brew",
        "--cask",
        &[
            ("install", "Install {*}!"),
            ("uninstall", "Uninstall {*}!"),
            ("upgrade", "Upgrade {*}!"),
        ],
    ),
    // What builds and checks: their options are long, and the name of a test is last.
    (
        "cargo",
        "qvrp:j:F: --release --all --workspace --locked --offline --no-fail-fast --all-targets \
         --test= --example= --bin= --lib --bins --features= --all-features --manifest-path= \
         --target-dir= --nocapture --test-threads= --exact --package= --success-output= \
         --status-level= --color?",
        &[
            ("test --no-run", "Build the tests[ of {-p,--package}]"),
            (
                "test",
                "Run the tests[ of {-p,--package}][ in {--test}][, only {*}]",
            ),
            (
                "nextest run",
                "Run the tests[ of {-p,--package}][ in {--test}][, only {*}]",
            ),
        ],
    ),
    (
        "gradlew",
        "qP:D: --project-dir= --console= --no-daemon --rerun-tasks --rerun --offline --tests= \
         --stacktrace --info",
        &[(
            "",
            "Run {*}[ in {--project-dir}][, only {--tests}][, with {-P}][, with {-D}]",
        )],
    ),
    // Phones.
    (
        "adb",
        "rtdgs: --user=",
        &[
            ("install", "Install {*}!"),
            ("install-multiple", "Install {*}!"),
            ("uninstall", "Uninstall {1}!"),
            ("connect", "Connect to {1}"),
            ("disconnect", "Disconnect from[ {1}| the phones]"),
            ("wait-for-device", "Wait for the phone"),
            ("devices", "Show the phones*"),
            ("mdns services", "Show the phones on this network*"),
            ("logcat", "Show the log of the phone{~*}"),
        ],
    ),
    (
        "fastboot",
        "s:",
        &[
            ("flash", "Flash {2} to {1}!"),
            ("erase", "Erase {1}!"),
            ("boot", "Start the phone from {1}!"),
            ("reboot", "Restart the phone[ into {1}]!"),
            ("oem unlock", "Unlock the phone!"),
            ("flashing unlock", "Unlock the phone!"),
            ("flashing", "Unlock {1}!"),
            ("devices", "Show the phones*"),
        ],
    ),
    (
        "input",
        "",
        &[
            ("tap", "Tap the screen{~*}!"),
            ("swipe", "Swipe the screen{~*}!"),
            ("text", "Type on the screen{~*}!"),
            ("keyevent", "Press {*_}!"),
        ],
    ),
    (
        "am",
        "SWn:a:d:c:f:t:p:e: --user= --es= --ez= --ei= --el= --eial= --activity-clear-top",
        &[
            ("force-stop", "Stop {1}!"),
            ("kill", "Stop {1}!"),
            ("start", "Open {-n/}{~*}!"),
            ("start", "Open {-d}!"),
            ("start", "Open {-a.}{~*}!"),
            ("start", "Open an app!"),
            ("broadcast", "Tell {-n/}[ {-a.}]{~*}!"),
            ("broadcast", "Tell the apps {-a.}{~*}!"),
        ],
    ),
    ("monkey", "p:c:", &[("", "Open {-p}{~*}!")]),
    (
        "pm",
        "rdgtk --user=",
        &[
            ("grant", "Allow {2.} to {1}!"),
            ("revoke", "Forbid {2.} to {1}!"),
            ("install", "Install {*}!"),
            ("uninstall", "Uninstall {1}!"),
            ("clear", "Clear the data of {1}!"),
            ("enable", "Enable {1}!"),
            ("disable-user", "Disable {1}!"),
            ("list packages", "Show the apps[ {*}]*"),
            ("path", "Show where {1} is"),
        ],
    ),
    (
        "svc",
        "",
        &[
            ("power stayon false", "Let the screen turn off!"),
            ("power stayon", "Keep the screen on{~*}!"),
            ("", "Set {1} to {2}!"),
        ],
    ),
    (
        "settings",
        "",
        &[
            ("put", "Set {2} to {3}{~1}!"),
            ("delete", "Remove the setting {2}{~1}!"),
            ("get", "Show the setting {2}{~1}"),
            ("list", "Show the {1} settings*"),
        ],
    ),
    ("setprop", "", &[("", "Set {1} to {2}!")]),
    ("getprop", "", &[("", "Show[ {1}| the phone's properties]")]),
    (
        "screencap",
        "p",
        &[("", "Photograph the screen[, into {1}]")],
    ),
    (
        "uiautomator",
        "",
        &[("dump", "Read what is on the screen[, into {1}]")],
    ),
    ("dumpsys", "", &[("", "Show the phone's[ {*}] state")]),
    // The person's own.
    (
        "plan-run",
        "--app= --settings= --local-repo= --host-dir= --only= --roll-forward --apply --host= \
         --rev= --also= --fleet --reboot --values= --prod-host= --when-idle --full --simulate \
         --json",
        &[
            ("deploy --apply", "Deploy {--app}!"),
            ("deploy", "Show what a deploy of {--app} would do"),
            (
                "deploy-check --apply --reboot",
                "Deploy {--rev} to[ {--host@}| the fleet], and restart it!",
            ),
            (
                "deploy-check --apply",
                "Deploy {--rev} to[ {--host@}| the fleet]!",
            ),
            (
                "deploy-check",
                "Show what a deploy of {--rev} to[ {--host@}| the fleet] would do",
            ),
            (
                "--apply",
                "Apply the plan {1}[ to {--only}][ on {--host@}]!",
            ),
            (
                "",
                "Show what the plan {1} would do[ to {--only}][ on {--host@}]",
            ),
        ],
    ),
    (
        "task",
        "p:m:d: --url= --session= --json --body= --body-file= --to= --spare= --priority= --rank= \
         --unassessed --blocked-on= --blocks= --unblock --due= --no-due --not-duplicate-of= \
         --no-duplicate-check --no-density-check --check-only --subject= --title= --append= \
         --append-body= --prepend= --replace-body --note= --reason= --message= --status= \
         --project= --repo= --assignee= --assign= --tag= --anyway --all --mine --pile --done \
         --handed-out --previous",
        &[
            ("add", "File a task: “{1}”!"),
            ("add", "File a task: “{--subject,--title}”!"),
            ("edit", "Edit task #{1}{~*}!"),
            ("update", "Edit task #{1}{~*}!"),
            ("done", "Close task #{1}{~*}!"),
            ("close", "Close task #{1}{~*}!"),
            ("drop", "Drop task #{1}!"),
            ("start", "Start task #{1}!"),
            ("reopen", "Reopen task #{1}!"),
            ("undo", "Undo the last edit of task #{1}!"),
            ("move", "Hand task #{1} to {2}!"),
            ("move", "Hand task #{1} to {--to}!"),
            ("show", "Read task #{1}"),
            ("list --mine", "Show the tasks of this session*"),
            ("list", "Show the tasks[ of {--to}]*"),
            ("sessions", "Show who has which tasks*"),
        ],
    ),
    // GitHub.
    (
        "gh",
        "wL:R:t:b:F:f:q:c:d:m: --repo= --limit= --json= --jq= --template= --failed --branch= \
         --workflow= --status= --commit= --title= --body= --body-file= --base= --head= --merge \
         --squash --rebase --delete-branch --comment= --log --log-failed --exit-status --job= \
         --event= --ref= --field= --private --public --source= --remote= --push --description= \
         --interval= --notes= --visibility= --default-branch= --homepage= \
         --accept-visibility-change-consequences",
        &[
            ("issue create", "File an issue[ in {-R,--repo}]!"),
            ("issue comment", "Comment on issue #{1}[ in {-R,--repo}]!"),
            ("issue edit", "Edit issue #{1}[ in {-R,--repo}]!"),
            ("issue close", "Close issue #{1}[ in {-R,--repo}]!"),
            ("pr create", "Open a pull request[ in {-R,--repo}]!"),
            (
                "pr comment",
                "Comment on pull request #{1}[ in {-R,--repo}]!",
            ),
            ("pr edit", "Edit pull request #{1}[ in {-R,--repo}]!"),
            ("pr merge", "Merge pull request #{1}[ in {-R,--repo}]!"),
            ("pr close", "Close pull request #{1}[ in {-R,--repo}]!"),
            (
                "release create",
                "Publish the release {1}{~*}[ in {-R,--repo}]!",
            ),
            ("release delete", "Remove the release {1}[ in {-R,--repo}]!"),
            ("repo create --public", "Make the public repository {1}!"),
            ("repo create --private", "Make the private repository {1}!"),
            ("repo delete", "Remove the repository {1}!"),
            (
                "repo edit --visibility",
                "Make[ {1}| the repository here] {--visibility}!",
            ),
            ("repo edit", "Change the repository[ {1}| here]!"),
            ("run cancel", "Stop the CI run {1}[ in {-R,--repo}]!"),
            ("run rerun", "Rerun the CI run {1}[ in {-R,--repo}]!"),
            ("run rerun", "Rerun a CI run{~*}!"),
            ("workflow run", "Start the workflow {1}[ in {-R,--repo}]!"),
            ("secret set", "Set the secret {1}[ in {-R,--repo}]!"),
            ("run list", "Show the CI runs[ in {-R,--repo}]*"),
            ("run watch", "Wait for the CI run[ {1}][ in {-R,--repo}]"),
            ("run view", "Show the CI run[ {1}][ in {-R,--repo}]"),
            ("pr list", "Show the pull requests[ in {-R,--repo}]*"),
            ("pr view", "Show the pull request[ #{1}][ in {-R,--repo}]"),
            ("issue list", "Show the issues[ in {-R,--repo}]*"),
            ("issue view", "Show issue #{1}[ in {-R,--repo}]"),
            ("repo view", "Show the repository[ {1}]"),
            ("repo list", "Show the repositories*"),
        ],
    ),
];

/// The keys of a phone that go by a number.
const KEYS: &[(&str, &str)] = &[
    ("3", "HOME"),
    ("4", "BACK"),
    ("26", "POWER"),
    ("66", "ENTER"),
    ("67", "DEL"),
    ("111", "ESCAPE"),
    ("187", "APP_SWITCH"),
    ("223", "SLEEP"),
    ("224", "WAKEUP"),
    ("279", "PASTE"),
];

/// `KEYCODE_HOME` and `3` are both the home key.
fn key(word: &str) -> &str {
    let numbered = || KEYS.iter().find(|(number, _)| *number == word);
    match word.split_once('_') {
        Some((_, name)) => name,
        None => numbered().map_or(word, |(_, name)| name),
    }
}

/// What a command does, as the book has it; or, of something done that no file here shows,
/// that it is run, as `itself`, where the book cannot say it.
pub(super) fn said(
    program: &str,
    args: &[String],
    itself: impl FnOnce() -> String,
) -> Option<Asked> {
    let of = |(names, ..): &&Entry| names.split(' ').any(|name| name == program);
    let (_, options, commands) = BOOK.iter().find(of)?;
    // Some take a word after one dash: `-no-color`.
    let words = |arg: &String| {
        let name = arg.split('=').next().unwrap_or(arg);
        let long = |end| options.contains(&format!("-{name}{end}"));
        name.starts_with('-') && !name.starts_with("--") && (long(' ') || long('='))
    };
    let args = args.iter().filter(|arg| *arg != "--");
    let args: Vec<String> = args
        .map(|arg| match words(arg) {
            true => format!("-{arg}"),
            false => arg.clone(),
        })
        .collect();
    let given = Given::read(&args, options);
    let mut fit = commands
        .iter()
        .filter(|(command, _)| begins(&given, command))
        .peekable();
    let acts = fit.peek()?.1.ends_with('!');
    let told = match known(&given, options) {
        true => fit.find_map(|(command, sentence)| fill(&given, command, sentence)),
        false => None,
    };
    told.or_else(|| acts.then(|| Asked::of(Kind::Act, "Run", code(&itself()))))
}

/// Whether a command has these words first, and these options.
fn begins(given: &Given, command: &str) -> bool {
    let (options, words): (Vec<&str>, Vec<&str>) = command
        .split_whitespace()
        .partition(|word| word.starts_with('-'));
    given.operands.starts_with(&words) && options.iter().all(|option| given.has(option))
}

fn fill(given: &Given, command: &str, sentence: &'static str) -> Option<Asked> {
    let own = command.split_whitespace().filter(|it| !it.starts_with('-'));
    let mut slots = Slots {
        given,
        left: given.operands[own.count()..]
            .iter()
            .copied()
            .map(Some)
            .collect(),
        said: Vec::new(),
    };
    let (sentence, kind) = match (sentence.strip_suffix('!'), sentence.strip_suffix('*')) {
        (Some(sentence), _) => (sentence, Kind::Act),
        (_, Some(sentence)) => (sentence, Kind::List("")),
        _ if sentence.starts_with("Read ") => (sentence, Kind::Read),
        _ if sentence.starts_with("Show ") => (sentence, Kind::Show),
        _ => (sentence, Kind::Do),
    };
    let verb = sentence.find(|c: char| !c.is_alphabetic());
    let (verb, of) = sentence.split_at(verb.unwrap_or(sentence.len()));
    let of = slots.filled(of).filter(|_| !verb.is_empty())?;
    slots
        .left
        .iter()
        .all(Option::is_none)
        .then(|| Asked::of(kind, verb, of.trim_start()))
}

/// A command's own words, for the slots of a sentence.
struct Slots<'a> {
    given: &'a Given<'a>,
    /// Its operands, but for those a slot has taken.
    left: Vec<Option<&'a str>>,
    said: Vec<String>,
}

impl Slots<'_> {
    fn filled(&mut self, sentence: &str) -> Option<String> {
        let mut out = String::new();
        let mut rest = sentence;
        while let Some(at) = rest.find(['{', '[']) {
            out += &rest[..at];
            let (slot, after) = match rest[at..].strip_prefix('{') {
                Some(slot) => (true, slot.split_once('}')?),
                None => (false, rest[at + 1..].split_once(']')?),
            };
            let (inner, next) = after;
            rest = next;
            out += &match (slot, inner.split_once('|')) {
                (true, _) => self.slot(inner, &out)?,
                (false, Some((part, other))) => self.filled(part).or_else(|| self.filled(other))?,
                (false, None) => self.filled(inner).unwrap_or_default(),
            };
        }
        Some(out + rest)
    }

    /// What a slot stands for, after the words `before` it: what is quoted, a number and a
    /// place are plain, any other is a name.
    fn slot(&mut self, slot: &str, before: &str) -> Option<String> {
        let (silent, slot) = match slot.strip_prefix('~') {
            Some(slot) => (true, slot),
            None => (false, slot),
        };
        let part = slot
            .chars()
            .last()
            .filter(|last| "._:/=@".contains(*last) && slot != "@");
        let slot = part.map_or(slot, |part| slot.trim_end_matches(part));
        let words: Vec<&str> = match slot {
            "@" => return self.things(),
            "*" => self.left.iter_mut().filter_map(Option::take).collect(),
            _ if slot.starts_with('-') => slot
                .split(',')
                .flat_map(|option| self.given.values(option))
                .collect(),
            _ => {
                let at = slot.parse::<usize>().ok()?.checked_sub(1)?;
                self.left.get_mut(at)?.take().into_iter().collect()
            }
        };
        if silent {
            return Some(String::new());
        }
        let quoted = before.ends_with('“');
        let plain = quoted || [" on ", " in ", "#"].iter().any(|it| before.ends_with(it));
        let mut names: Vec<String> = Vec::new();
        for word in words {
            let path = word.trim_end_matches('/');
            let last = |path: &str| path.rsplit('/').next().unwrap_or(path).to_string();
            let name = match part {
                _ if quoted => word.to_string(),
                Some('.') => path.rsplit(['/', '.']).next()?.to_string(),
                Some('_') => key(word).to_string(),
                Some('/') => word.split('/').next()?.to_string(),
                Some('=') => word.split_once('=')?.1.to_string(),
                Some('@') => machine(word),
                Some(_) => last(path.split_once(':')?.0),
                None if word.contains("://") => word.to_string(),
                None => last(path),
            };
            let given = quoted || part == Some('=');
            if name.is_empty() || name.contains(['`', '(', ')']) && !given {
                return None;
            }
            names.push(name);
        }
        // An option that says again what was said is not one to say.
        if names.is_empty() || slot.starts_with('-') && self.said.contains(&names[0]) {
            return None;
        }
        self.said.extend(names.iter().cloned());
        let shown = |name: &String| match plain {
            _ if name == "-" => "what it is given".to_string(),
            true => clipped(&one_line(name), 90),
            false => code(&clipped(&one_line(name), 60)),
        };
        Some(match quoted {
            true => shown(&names.join(" ")),
            false => either(&names.iter().map(shown).collect::<Vec<_>>(), "and"),
        })
    }

    /// Things by their kind and their names, `deploy/health` or `job x y`. What runs is
    /// known by its name alone.
    fn things(&mut self) -> Option<String> {
        const RUNS: &[&str] = &["deploy", "deployment", "deployments", "statefulset", "sts"];
        let left = self.left.iter_mut();
        // `a=b` is what one of them is given.
        let left = left.take_while(|word| word.is_some_and(|word| !word.contains('=')));
        let words: Vec<&str> = left.filter_map(Option::take).collect();
        // A name has more in it than letters: `logs health-5d4f`.
        let is_name = |word: &str| word.contains(|c: char| "-$".contains(c) || c.is_ascii_digit());
        let mut kind = "";
        let mut named: Vec<(&str, &str)> = Vec::new();
        for (at, word) in words.iter().enumerate() {
            match word.split_once('/') {
                Some((of, name)) => named.push((of, name)),
                None if at == 0 && !is_name(word) => kind = word,
                None => named.push((kind, word)),
            }
        }
        let noun = |kind: &str| match kind.split('.').next().unwrap_or(kind) {
            "ns" => "the namespace ".to_string(),
            "po" => "the pod ".to_string(),
            "svc" => "the service ".to_string(),
            "cm" => "the configmap ".to_string(),
            "cj" => "the cronjob ".to_string(),
            kind if kind.is_empty() || RUNS.contains(&kind) => String::new(),
            kind => format!("the {kind} "),
        };
        if named.iter().any(|(_, name)| name.contains(['`', '(', ')'])) {
            return None;
        }
        let Some((first, _)) = named.first() else {
            return (!kind.is_empty()).then(|| format!("the {kind}"));
        };
        self.said
            .extend(named.iter().map(|(_, name)| name.to_string()));
        let names: Vec<String> = named.iter().map(|(_, name)| code(name)).collect();
        Some(noun(first) + &either(&names, "and"))
    }
}
