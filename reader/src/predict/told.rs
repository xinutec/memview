//! What a run's commands do, in words: each as [`crate::screen`] is given it, by the
//! names bound when it runs.

use super::shown::{Screen, made_up};
use super::{Bound, Held, Run, bound_names};
use crate::screen::{self, Over, Phrase, Role, Stage, There};
use crate::shell::Reached;
use crate::shell_ops::{Op, classify};
use crate::syntax::ast::{
    AndOr, Command, CommandKind, Conditional, Connector, Item, Pipeline, RedirectOp,
    RedirectTarget, Segment, SegmentKind, Word,
};
use crate::waiting::{Wait, is_pause, wait};

impl Run<'_> {
    /// A pipeline in words, by the names bound now, and the machine it runs on where that
    /// is another.
    pub(super) fn in_words(&self, pipeline: &Pipeline) -> (Phrase, Option<String>) {
        let verbatim = || Phrase::verbatim(&self.spelled(pipeline));
        let Some(stages) = self.stages(&pipeline.commands) else {
            let told = self.made(&pipeline.commands, false);
            return (told.unwrap_or_else(verbatim), None);
        };
        let always = |it: &Screen| it.given == Reached::Always;
        let always = self.screen.as_ref().is_none_or(always);
        match screen::elsewhere(&stages) {
            Some((there, stages)) => {
                let told = self.script_of(&stages);
                let told = told.unwrap_or_else(|| screen::told(&stages, always));
                match there {
                    There::On(host) => (told, Some(host)),
                    there => (told.there(&there), None),
                }
            }
            None => (screen::told(&stages, always), None),
        }
    }

    /// A pipeline that begins with a script in words, as a group. `None` where the first
    /// command is one.
    fn script_of(&self, stages: &[Stage]) -> Option<Phrase> {
        let (first, rest) = stages.split_first()?;
        let [script] = first.argv.as_slice() else {
            return None;
        };
        let tree = crate::syntax::parse(script).ok()?;
        let group = Command {
            kind: CommandKind::Group(tree.items),
            redirects: Vec::new(),
            span: tree.span,
        };
        let mut far = self.clone();
        far.screen = Some(Screen::new(script));
        far.made_of(&group, rest.to_vec(), false)
    }

    /// A command made of others in words: a loop by what it waits for or does with each
    /// of its things, a group by what is in it. `rest` is what it is piped into.
    pub(super) fn made_of(
        &self,
        command: &Command,
        rest: Vec<Stage>,
        checked: bool,
    ) -> Option<Phrase> {
        let inside = self.bound_in(command);
        if let (Some((mut wait, counted)), true) = (inside.waits(command), rest.is_empty()) {
            // `until ! x` is `while x`.
            if let [Item::List(AndOr { first, rest, .. })] = wait.probe.as_mut_slice()
                && rest.is_empty()
                && first.negated
            {
                first.negated = false;
                wait.until = !wait.until;
            }
            return Some(Phrase::waiting(
                &inside.checked(&wait.probe)?,
                &wait,
                counted,
            ));
        }
        let mut itself = Stage::default();
        self.streams_of(command, &mut itself);
        let over = |name, things, lines| {
            let of = Over {
                name,
                things,
                lines,
            };
            Some(of)
        };
        let (does, over) = match &command.kind {
            CommandKind::For(it) if !it.select => {
                let things = it.words.iter().map(|word| self.as_written(word)).collect();
                (
                    inside.steps(&it.body, false)?,
                    over(&it.name, things, false),
                )
            }
            CommandKind::While(it) if !it.until => {
                let (name, things) = (reads(&it.condition)?, std::mem::take(&mut itself.from));
                let things = Some(things).filter(|things| !things.is_empty())?;
                (inside.steps(&it.body, false)?, over(name, things, true))
            }
            CommandKind::Group(items) | CommandKind::Subshell(items) => {
                (inside.steps(items, checked)?, None)
            }
            CommandKind::If(it) => (vec![inside.either_of(it)?], None),
            _ => return None,
        };
        let mut stages = vec![itself];
        stages.extend(rest);
        screen::together(over, &does, &stages)
    }

    /// Each of these commands in words, with what it runs only on. What an `echo` says is
    /// told where these are `checked` whether they run.
    fn steps(&self, items: &[Item], checked: bool) -> Option<Vec<Phrase>> {
        let mut does: Vec<Phrase> = Vec::new();
        for (at, item) in items.iter().enumerate() {
            let Item::List(list) = item else { continue };
            if list.background {
                return None;
            }
            // `CHECK || continue`: the rest runs only where it passes.
            if let [link] = list.rest.as_slice()
                && self.checks(&list.first)
                && self.is(&link.pipeline, &["continue", "exit", "return"])
            {
                let or = link.connector == Connector::Or;
                let held = self.runs_where(&list.first, or)?;
                let rest = self.steps(&items[at + 1..], true)?;
                let rest = screen::together(None, &rest, &[Stage::default()])?;
                does.push(rest.provided(&held));
                return Some(does);
            }
            does.extend(self.chain(list, checked)?);
        }
        Some(does)
    }

    /// What `a && b || c` does: all of it one step where it hangs on a check.
    fn chain(&self, list: &AndOr, checked: bool) -> Option<Vec<Phrase>> {
        let is_place = |told: &Phrase| told.role == Role::Place;
        let mut held: Option<String> = None;
        let (mut places, mut ran): (Vec<Phrase>, Vec<Phrase>) = Default::default();
        let mut other: Option<Phrase> = None;
        let links = list.rest.iter();
        let links = links.map(|link| (link.connector == Connector::Or, &link.pipeline));
        let all = std::iter::once((false, &list.first)).chain(links);
        for (nth, (or, pipeline)) in all.enumerate() {
            if let Some(next) = list.rest.get(nth)
                && self.checks(pipeline)
            {
                let next = next.connector == Connector::Or;
                let found = self.runs_where(pipeline, !next)?;
                if ran.iter().all(is_place) {
                    places.append(&mut ran);
                }
                held = Some(match held {
                    _ if !ran.is_empty() || or => return None,
                    Some(_) if next => return None,
                    Some(before) => format!("{before} and {found}"),
                    None => found,
                });
                continue;
            }
            let told = self.step(pipeline, checked || held.is_some())?;
            match (told.words.is_empty(), or && !ran.is_empty()) {
                (true, _) => {}
                // `cd a || exit`
                (_, true) if ran.iter().all(is_place) => {}
                _ if other.is_some() => return None,
                (_, true) => other = Some(told),
                (_, false) => ran.push(told),
            }
        }
        if let Some(held) = held.filter(|_| !ran.is_empty()) {
            // Where the rest runs is not told apart.
            if ran.iter().any(is_place) {
                return None;
            }
            ran = vec![screen::together(None, &ran, &[Stage::default()])?.provided(&held)];
        }
        if let Some(other) = other {
            let last = ran.pop()?;
            ran.push(last.or_else(&other));
        }
        Some([places, ran].concat())
    }

    /// One pipeline of a group in words, wherever it runs.
    fn step(&self, pipeline: &Pipeline, checked: bool) -> Option<Phrase> {
        let Some(stages) = self.stages(&pipeline.commands) else {
            return self.made(&pipeline.commands, checked);
        };
        if self.is(pipeline, &["exit", "return", "break"]) {
            return Some(Phrase::new(Role::Does, "Stop"));
        }
        if self.is(pipeline, &["continue"]) {
            return Some(Phrase::new(Role::Does, "Go on to the next"));
        }
        let Some((there, stages)) = screen::elsewhere(&stages) else {
            return Some(screen::within(&stages, checked));
        };
        let told = self.script_of(&stages);
        let told = told.unwrap_or_else(|| screen::within(&stages, checked));
        Some(told.there(&there))
    }

    /// A pipeline with a command in it that is made of others: that first, or a loop over
    /// the lines that others print.
    fn made(&self, commands: &[Command], checked: bool) -> Option<Phrase> {
        let simple = |it: &Command| matches!(it.kind, CommandKind::Simple(_));
        let at = commands.iter().position(|it| !simple(it))?;
        let rest = self.stages(&commands[at + 1..])?;
        let (command, before) = (&commands[at], self.stages(&commands[..at])?);
        if before.is_empty() {
            return self.made_of(command, rest, checked);
        }
        let CommandKind::While(it) = &command.kind else {
            return None;
        };
        let over = Over {
            name: reads(&it.condition).filter(|_| !it.until)?,
            things: vec![screen::whole(&before)],
            lines: true,
        };
        let does = self.bound_in(command).steps(&it.body, false)?;
        let mut itself = Stage::default();
        self.streams_of(command, &mut itself);
        let stages = [&[itself], rest.as_slice()].concat();
        screen::together(Some(over), &does, &stages)
    }

    /// This run in a command made of others, which binds names of its own.
    fn bound_in(&self, command: &Command) -> Self {
        let mut inside = self.clone();
        match bound_names(command) {
            Some(names) => inside.vars.retain(|name, _| !names.contains(name)),
            None => inside.vars.clear(),
        }
        inside
    }

    /// `if`, by what its check finds and what each arm does.
    fn either_of(&self, it: &Conditional) -> Option<Phrase> {
        let arm =
            |items: &[Item]| screen::together(None, &self.steps(items, true)?, &[Stage::default()]);
        let [Item::List(AndOr { first, rest, .. })] = it.condition.as_slice() else {
            return None;
        };
        let held = match rest.is_empty() {
            true => self.runs_where(first, true)?,
            false => self.checked(&it.condition)?,
        };
        let told = arm(&it.then)?.provided(&held);
        Some(match &it.otherwise {
            Some(items) => told.or_else(&arm(items)?),
            None => told,
        })
    }

    /// What a check has found where what comes after it runs, `passes` where that is on its
    /// passing.
    fn runs_where(&self, it: &Pipeline, passes: bool) -> Option<String> {
        self.held(it, passes != it.negated)
    }

    /// Whether a pipeline is one of these commands alone.
    fn is(&self, it: &Pipeline, names: &[&str]) -> bool {
        let stages = self.stages(&it.commands).unwrap_or_default();
        let [Stage { argv, .. }] = stages.as_slice() else {
            return false;
        };
        argv.first()
            .is_some_and(|name| names.contains(&name.as_str()))
    }

    /// The wait a loop is, but for a pause that comes first, and whether it also ends by
    /// a count of its own.
    fn waits(&self, command: &Command) -> Option<(Wait, bool)> {
        let mut plain = command.clone();
        let mut counted = false;
        match &mut plain.kind {
            CommandKind::While(it) => {
                if let [Item::List(list)] = it.condition.as_mut_slice()
                    && let Some(last) = list.rest.last()
                    && (last.connector == Connector::Or) == it.until
                    && self
                        .stages(&last.pipeline.commands)
                        .is_some_and(|it| screen::counts(&it))
                {
                    list.rest.pop();
                    counted = true;
                }
                it.body.retain(|item| !binds(item));
            }
            CommandKind::For(it) if wait(command).is_none() => {
                it.body.retain(|item| !binds(item));
                if it.body.first().is_some_and(is_pause) {
                    it.body.reverse();
                }
            }
            _ => {}
        }
        Some((wait(&plain)?, counted))
    }

    /// What a check finds when it passes.
    fn checked(&self, probe: &[Item]) -> Option<String> {
        let [Item::List(AndOr { first, rest, .. })] = probe else {
            return None;
        };
        let any = |it: Connector| rest.iter().any(|link| link.connector == it);
        let word = match (any(Connector::And), any(Connector::Or)) {
            (true, true) => return None,
            (_, true) => " or ",
            _ => " and ",
        };
        let held = |it: &Pipeline| self.held(it, !it.negated);
        let pipelines = std::iter::once(first).chain(rest.iter().map(|link| &link.pipeline));
        let held: Option<Vec<String>> = pipelines.map(held).collect();
        Some(held?.join(word))
    }

    /// What a pipeline finds when it `passes`, or when it does not, whatever a `!` makes of
    /// it.
    fn held(&self, it: &Pipeline, passes: bool) -> Option<String> {
        let stages = self.stages(&it.commands)?;
        let Some((there, stages)) = screen::elsewhere(&stages) else {
            return Some(screen::holds(&stages, passes));
        };
        let held = match stages.as_slice() {
            [only] => {
                let (far, items) = self.far(only)?;
                match items.as_slice() {
                    [Item::List(AndOr { first, rest, .. })] if rest.is_empty() => {
                        far.held(first, passes != first.negated)?
                    }
                    _ if passes => far.checked(&items)?,
                    _ => return None,
                }
            }
            stages => screen::holds(stages, passes),
        };
        Some(match there {
            There::On(host) => format!("{held} on {host}"),
            _ => held,
        })
    }

    /// Whether a pipeline only checks something, here or in another shell.
    fn checks(&self, it: &Pipeline) -> bool {
        let Some(stages) = self.stages(&it.commands) else {
            return false;
        };
        let Some((_, there)) = screen::elsewhere(&stages) else {
            return screen::checks(&stages);
        };
        let [only] = there.as_slice() else {
            return false;
        };
        self.far(only).is_some_and(|(far, items)| {
            items.iter().all(|item| match item {
                Item::List(AndOr { first, rest, .. }) => {
                    far.checks(first) && rest.iter().all(|link| far.checks(&link.pipeline))
                }
                _ => false,
            })
        })
    }

    /// A script that another shell is given, and this run as it is there.
    fn far(&self, given: &Stage) -> Option<(Self, Vec<Item>)> {
        let script = given.argv.join(" ");
        let items = crate::syntax::parse(&script).ok()?.items;
        let mut far = self.clone();
        far.screen = Some(Screen::new(&script));
        Some((far, items))
    }

    /// `None` where one of the commands is made of others.
    pub(super) fn stages(&self, commands: &[Command]) -> Option<Vec<Stage>> {
        commands.iter().map(|command| self.stage(command)).collect()
    }

    /// `None` for a command that is made of others.
    fn stage(&self, command: &Command) -> Option<Stage> {
        let CommandKind::Simple(simple) = &command.kind else {
            return None;
        };
        let (words, spelled): (Vec<Word>, Vec<String>) = self.split(simple).into_iter().unzip();
        let mut stage = Stage {
            argv: words.iter().map(|word| self.as_written(word)).collect(),
            words: spelled,
            known: words.iter().all(|word| self.literal(word).is_some()),
            ..Stage::default()
        };
        // A program goes by its name, where that is known and the rest of its path is not.
        if let ([program, ..], [spelled, ..]) = (stage.argv.as_slice(), stage.words.as_mut_slice())
            && program.starts_with("$…")
        {
            spelled.clone_from(program);
        }
        self.streams_of(command, &mut stage);
        // A script that the call wrote is a program in it.
        if let Op::Run { script } = classify(&stage.argv, &[], self.cwd.as_deref(), self.home) {
            stage.script = self.resolve(&script).filter(|it| self.order.contains(it));
            let text = stage.script.as_ref().and_then(|it| self.now.get(it));
            if let Some(Held::Text(text)) = text {
                stage.text = Some(text.clone());
            }
        }
        Some(stage)
    }

    /// Where the lines of a command come from and go, by its redirects.
    fn streams_of(&self, command: &Command, stage: &mut Stage) {
        for redirect in &command.redirects {
            match (redirect.op, &redirect.target) {
                (_, RedirectTarget::Here(heredoc)) => stage.text = Some(heredoc.body.clone()),
                (RedirectOp::HereString, RedirectTarget::File(word)) => {
                    stage.text = Some(self.as_written(word));
                }
                (RedirectOp::Read, RedirectTarget::File(word)) => {
                    stage.from.push(self.as_written(word));
                }
                (op, RedirectTarget::File(word)) if redirect.fd != Some(2) => {
                    let file = self.as_written(word);
                    let added = matches!(op, RedirectOp::Append | RedirectOp::BothAppend);
                    stage.to = Some((file, added)).filter(|(file, _)| file != "/dev/null");
                }
                _ => {}
            }
        }
    }

    /// A word as it is in the script, without its quotes, each name whose value is
    /// known replaced by it.
    pub(super) fn as_written(&self, word: &Word) -> String {
        let text = self.screen.as_ref().map_or("", |screen| &screen.text);
        let part = |segment: &Segment| match &segment.kind {
            SegmentKind::Literal(text) => text.clone(),
            SegmentKind::Parameter(parameter) => match self.parameter(parameter) {
                Some(value) if !made_up(&value) => value,
                _ => match self.vars.get(&parameter.name) {
                    Some(Bound::Ending(end)) if parameter.op.is_none() => format!("$…{end}"),
                    _ => segment.span.of(text).to_string(),
                },
            },
            _ => segment.span.of(text).to_string(),
        };
        word.segments.iter().map(part).collect()
    }
}

/// The name a `while read` gives each line.
fn reads(condition: &[Item]) -> Option<&str> {
    let [Item::List(AndOr { first, rest, .. })] = condition else {
        return None;
    };
    let ([only], []) = (first.commands.as_slice(), rest.as_slice()) else {
        return None;
    };
    let CommandKind::Simple(simple) = &only.kind else {
        return None;
    };
    let words = simple
        .words
        .iter()
        .map(|word| match word.segments.as_slice() {
            [
                Segment {
                    kind: SegmentKind::Literal(text),
                    ..
                },
            ] => text.as_str(),
            _ => "",
        });
    let mut words = words.filter(|word| !word.starts_with('-'));
    words.next().filter(|word| *word == "read")?;
    words.next().filter(|name| !name.is_empty())
}

/// Whether an item does nothing but bind names.
fn binds(item: &Item) -> bool {
    let Item::List(list) = item else { return true };
    let alone = list.rest.is_empty() && !list.background;
    alone
        && list
            .first
            .commands
            .iter()
            .all(|command| matches!(&command.kind, CommandKind::Simple(it) if it.words.is_empty()))
}
