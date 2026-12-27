//! What a run's commands do, in words: each as [`crate::screen`] is given it, by the
//! names bound when it runs.

use super::shown::{Screen, made_up};
use super::{Held, Run, bound_names};
use crate::concept::{self, Wait};
use crate::screen::{self, Phrase, Role, Stage};
use crate::shell::Reached;
use crate::shell_ops::{Op, classify};
use crate::syntax::ast::{
    AndOr, Command, CommandKind, Connector, Item, Pipeline, RedirectOp, RedirectTarget, Segment,
    SegmentKind, Word,
};

impl Run<'_> {
    /// A pipeline in words, by the names bound now, and the machine it runs on where that
    /// is another.
    pub(super) fn in_words(&self, pipeline: &Pipeline) -> (Phrase, Option<String>) {
        let verbatim = || Phrase::verbatim(&self.spelled(pipeline));
        let Some(stages) = self.stages(&pipeline.commands) else {
            let made = pipeline.commands.split_first();
            let told = made.and_then(|(first, rest)| self.made_of(first, self.stages(rest)?));
            return (told.unwrap_or_else(verbatim), None);
        };
        let always = |it: &Screen| it.given == Reached::Always;
        let always = self.screen.as_ref().is_none_or(always);
        match screen::elsewhere(&stages) {
            Some((host, there)) => {
                let told = self.script_of(&there);
                let told = told.unwrap_or_else(|| screen::told(&there, always));
                (told, Some(host))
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
        far.made_of(&group, rest.to_vec())
    }

    /// A command made of others in words: a loop by what it waits for or does with each
    /// of its things, a group by what is in it. `rest` is what it is piped into.
    pub(super) fn made_of(&self, command: &Command, rest: Vec<Stage>) -> Option<Phrase> {
        let mut inside = self.clone();
        match bound_names(command) {
            Some(names) => inside.vars.retain(|name, _| !names.contains(name)),
            None => inside.vars.clear(),
        }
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
        let (items, over) = match &command.kind {
            CommandKind::For(it) if !it.select => {
                let things = it.words.iter().map(|word| self.as_written(word)).collect();
                (&it.body, Some((it.name.as_str(), things)))
            }
            CommandKind::Group(items) | CommandKind::Subshell(items) => (items, None),
            _ => return None,
        };
        let mut does = Vec::new();
        for item in items {
            let Item::List(list) = item else { continue };
            let links = list.rest.iter();
            if list.background || links.clone().any(|link| link.connector == Connector::Or) {
                return None;
            }
            for pipeline in std::iter::once(&list.first).chain(links.map(|link| &link.pipeline)) {
                let Some(stages) = inside.stages(&pipeline.commands) else {
                    let (first, rest) = pipeline.commands.split_first()?;
                    does.push(inside.made_of(first, inside.stages(rest)?)?);
                    continue;
                };
                does.push(match screen::elsewhere(&stages) {
                    Some((host, there)) => {
                        let told = inside.script_of(&there);
                        told.unwrap_or_else(|| screen::within(&there)).on(&host)
                    }
                    None => screen::within(&stages),
                });
            }
            // What runs only if something else worked is not told apart.
            let sure = &does[..does.len() - 1];
            if !list.rest.is_empty() && sure.iter().any(|told| told.role != Role::Place) {
                return None;
            }
        }
        let mut itself = Stage::default();
        self.streams_of(command, &mut itself);
        let mut stages = vec![itself];
        stages.extend(rest);
        screen::together(over, &does, &stages)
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
            CommandKind::For(it) if concept::wait(command).is_none_or(|it| it.is_err()) => {
                it.body.reverse();
            }
            _ => {}
        }
        Some((concept::wait(&plain)?.ok()?, counted))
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
        let held = |it: &Pipeline| {
            let stages = self.stages(&it.commands).filter(|_| !it.negated)?;
            let Some((host, there)) = screen::elsewhere(&stages) else {
                return Some(screen::holds(&stages));
            };
            let held = match there.as_slice() {
                [only] => {
                    let script = only.argv.join(" ");
                    let mut far = self.clone();
                    far.screen = Some(Screen::new(&script));
                    far.checked(&crate::syntax::parse(&script).ok()?.items)?
                }
                there => screen::holds(there),
            };
            Some(format!("{held} on {host}"))
        };
        let pipelines = std::iter::once(first).chain(rest.iter().map(|link| &link.pipeline));
        let held: Option<Vec<String>> = pipelines.map(held).collect();
        Some(held?.join(word))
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
    fn as_written(&self, word: &Word) -> String {
        let text = self.screen.as_ref().map_or("", |screen| &screen.text);
        let part = |segment: &Segment| match &segment.kind {
            SegmentKind::Literal(text) => text.clone(),
            SegmentKind::Parameter(parameter) => match self.parameter(parameter) {
                Some(value) if !made_up(&value) => value,
                _ => segment.span.of(text).to_string(),
            },
            _ => segment.span.of(text).to_string(),
        };
        word.segments.iter().map(part).collect()
    }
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
