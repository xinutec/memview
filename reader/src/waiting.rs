//! A loop that does nothing but wait: what it checks before each pause, and when it
//! ends. Read off the tree, since the reader unrolls a loop into its steps, and by then
//! it is gone.

use crate::syntax::ast::{
    AndOr, Command, CommandKind, Connector, ForLoop, Item, Pipeline, Script, Span, Word,
};
use crate::syntax::print::{print, print_word};

/// A loop that only waits.
pub(crate) struct Wait {
    /// The check before each pause.
    pub probe: Vec<Item>,
    /// Whether it ends when that passes, or when it fails.
    pub until: bool,
    /// How many checks there are at most.
    pub bound: Option<u32>,
}

/// `command` as a wait: `until CHECK; do sleep N; done`, or a `for` that counts its tries.
/// `None` for any other command, and for a loop that does more or steps through its input.
pub(crate) fn wait(command: &Command) -> Option<Wait> {
    if !command.redirects.is_empty() {
        return None;
    }
    match &command.kind {
        CommandKind::While(it) if !reads_input(&it.condition) => match it.body.as_slice() {
            [only] if is_pause(only) => Some(Wait {
                probe: it.condition.clone(),
                until: it.until,
                bound: None,
            }),
            _ => None,
        },
        CommandKind::For(it) if !it.select => gives_up(it, counted(&it.words)?),
        _ => None,
    }
}

/// How many times a `for` runs, when its list is a counted range the text spells:
/// `$(seq 1 N)`, `$(seq N)`, `{1..N}`.
fn counted(words: &[Word]) -> Option<u32> {
    let [word] = words else {
        return None;
    };
    let printed = print_word(word, false);
    let within = |open: &str, close| printed.strip_prefix(open)?.strip_suffix(close);
    within("$(seq 1 ", ')')
        .or_else(|| within("$(seq ", ')'))
        .or_else(|| within("{1..", '}'))?
        .parse()
        .ok()
}

/// `CHECK && break; sleep S`, or the same with `if CHECK; then break; fi`: a wait of at
/// most `bound` checks. The counter goes unused, and the check comes before the pause.
fn gives_up(it: &ForLoop, bound: u32) -> Option<Wait> {
    let [check, pause] = it.body.as_slice() else {
        return None;
    };
    let (probe, until) = breaks_on(check).filter(|_| is_pause(pause))?;
    let printed = print(&Script {
        items: probe.clone(),
        span: Span { start: 0, end: 0 },
    });
    let counts = [format!("${}", it.name), format!("${{{}", it.name)];
    (!counts.iter().any(|name| printed.contains(name))).then_some(Wait {
        probe,
        until,
        bound: Some(bound),
    })
}

/// The check a loop breaks on, and whether it breaks when that passes. `! CHECK` flips
/// the sense only of a check of one pipeline: in `! a && b` the `!` is `a`'s alone.
fn breaks_on(item: &Item) -> Option<(Vec<Item>, bool)> {
    let Item::List(list) = item else {
        return None;
    };
    if list.background {
        return None;
    }
    let sense = |mut probe: AndOr| {
        let until = !(probe.first.negated && probe.rest.is_empty());
        probe.first.negated &= until;
        (vec![Item::List(probe)], until)
    };
    // `CHECK && break`, and `CHECK || break` for a check of one pipeline.
    if let Some((last, before)) = list.rest.split_last() {
        let mut probe = AndOr {
            rest: before.to_vec(),
            ..list.clone()
        };
        let fails = last.connector == Connector::Or;
        if !is_break(&last.pipeline) || fails && !before.is_empty() {
            return None;
        }
        probe.first.negated ^= fails;
        return Some(sense(probe));
    }
    // `if CHECK; then break; fi`
    let [command] = list.first.commands.as_slice() else {
        return None;
    };
    let CommandKind::If(branch) = &command.kind else {
        return None;
    };
    let ([says @ .., Item::List(then)], [Item::List(check)]) =
        (branch.then.as_slice(), branch.condition.as_slice())
    else {
        return None;
    };
    let plain = says.iter().all(only_says)
        && branch.otherwise.is_none()
        && !list.first.negated
        && command.redirects.is_empty();
    (plain && then.rest.is_empty() && is_break(&then.first)).then(|| sense(check.clone()))
}

/// A pipeline of one plain command: its words, as printed.
fn words(pipeline: &Pipeline) -> Option<Vec<String>> {
    let [only] = pipeline.commands.as_slice() else {
        return None;
    };
    let CommandKind::Simple(simple) = &only.kind else {
        return None;
    };
    let plain = !pipeline.negated
        && pipeline.time.is_none()
        && only.redirects.is_empty()
        && simple.assignments.is_empty();
    plain.then(|| {
        simple
            .words
            .iter()
            .map(|word| print_word(word, true))
            .collect()
    })
}

/// Whether an item is an `echo` that prints what is in the script.
fn only_says(item: &Item) -> bool {
    let Item::List(list) = item else {
        return false;
    };
    let says = words(&list.first).is_some_and(|it| it.first().is_some_and(|it| it == "echo"));
    says && list.rest.is_empty() && !list.background
}

fn is_break(pipeline: &Pipeline) -> bool {
    words(pipeline).is_some_and(|it| it == ["break"])
}

/// `sleep X` and nothing else: by its name or its path, or behind `command`.
pub(crate) fn is_pause(item: &Item) -> bool {
    let Item::List(list) = item else {
        return false;
    };
    let Some(words) = words(&list.first).filter(|_| list.rest.is_empty() && !list.background)
    else {
        return false;
    };
    let own = match words.as_slice() {
        [command, own @ ..] if command == "command" => own,
        own => own,
    };
    matches!(own, [sleep, _] if matches!(sleep.as_str(), "sleep" | "/bin/sleep" | "/usr/bin/sleep"))
}

/// `while read line`: its first command takes a line of input each time, so it steps
/// through what it is given.
fn reads_input(condition: &[Item]) -> bool {
    let Some(Item::List(list)) = condition.first() else {
        return false;
    };
    list.first.commands.first().is_some_and(|command| {
        matches!(&command.kind, CommandKind::Simple(simple)
            if simple.words.first().is_some_and(|head| print_word(head, true) == "read"))
    })
}
