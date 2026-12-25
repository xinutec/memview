//! What a run prints to the terminal, command by command — see [`crate::screen`].

use std::rc::Rc;

use super::{Files, Run, Sight, Why, defined_functions, node, redirect_words};
use crate::screen::{self, Act, Errors, Lines};
use crate::shell::Reached;
use crate::shell_ops::{Op, classify};
use crate::syntax::ast::{
    Command, CommandKind, Item, Parameter, Pipeline, Redirect, RedirectOp, RedirectTarget, Script,
    SegmentKind, Simple, Tilde, Timed, Word,
};

/// The commands whose output has reached the terminal so far. A [`Run`] keeps it
/// when asked, and has none while what is printed goes elsewhere: into a pipe, a
/// file or a word.
#[derive(Clone)]
pub(super) struct Screen {
    acts: Vec<Act>,
    /// The text the tree's spans are of.
    text: Rc<str>,
    host: Option<String>,
    /// What had to hold for what runs now to run, and whether its status is the
    /// call's.
    given: Reached,
    reported: bool,
    /// Something in the background prints while others do.
    jumbled: bool,
}

impl Screen {
    fn new(text: &str) -> Self {
        Self {
            acts: Vec::new(),
            text: text.into(),
            host: None,
            given: Reached::Always,
            reported: true,
            jumbled: false,
        }
    }
}

/// The commands `script` runs whose output reaches the terminal, in the order it
/// does, each with what it can have printed. `text` is what `script` was parsed from.
/// `None` where something in the background prints while others do.
pub fn acts(
    script: &Script,
    text: &str,
    cwd: &str,
    home: &str,
    sight: &dyn Sight,
) -> Option<Vec<Act>> {
    // Sight shows no file that has changed since, so what an unknown program does
    // to one it shows is nothing.
    let mut run = Run::new(cwd, home, sight, true);
    run.functions = defined_functions(&script.items);
    run.screen = Some(Screen::new(text));
    run.items(&script.items);
    let screen = run.screen?;
    (!screen.jumbled).then_some(screen.acts)
}

impl<'a> Run<'a> {
    /// How many commands have reached the terminal, while that is kept.
    pub(super) fn seen(&self) -> Option<usize> {
        Some(self.screen.as_ref()?.acts.len())
    }

    /// Runs what runs only under a condition, or whose status is not the call's.
    pub(super) fn given<T>(
        &mut self,
        condition: Reached,
        reported: bool,
        run: impl FnOnce(&mut Self) -> T,
    ) -> T {
        let Some(screen) = &mut self.screen else {
            return run(self);
        };
        let outer = (screen.given, screen.reported);
        // A chain whose status is thrown away may have stopped anywhere.
        let condition = match condition {
            Reached::OnSuccess if !screen.reported => Reached::Sometimes,
            condition => condition,
        };
        screen.given = outer.0.and(condition);
        screen.reported &= reported;
        let out = run(self);
        if let Some(screen) = &mut self.screen {
            (screen.given, screen.reported) = outer;
        }
        out
    }

    /// Runs what prints elsewhere.
    pub(super) fn off_screen<T>(&mut self, run: impl FnOnce(&mut Self) -> T) -> T {
        let screen = self.screen.take();
        let out = run(self);
        self.screen = screen;
        out
    }

    /// Runs the one command of a pipeline, and lists it, unless what it runs was
    /// listed itself.
    pub(super) fn alone(&mut self, pipeline: &Pipeline, only: &Command) {
        let Some(before) = self.seen() else {
            return self.command(only);
        };
        let (out, _) = streams(&only.redirects);
        let elsewhere = out == To::Nowhere;
        let simple = match &only.kind {
            CommandKind::Simple(simple) => Some(simple),
            _ => None,
        };
        // What it can print, by the names bound when it runs.
        let lines = self.printed_by(pipeline);
        let command = self.spelled(pipeline);
        // Its text is worked out as if it were piped on.
        let (capture, printed) = (
            std::mem::replace(&mut self.capture, true),
            self.printed.take(),
        );
        match elsewhere && simple.is_none() {
            true => self.off_screen(|run| run.command(only)),
            false => self.command(only),
        }
        self.capture = capture;
        let text = std::mem::replace(&mut self.printed, printed);
        let listed = self.seen() > Some(before);
        let itself = match simple {
            _ if listed => false,
            Some(simple) => elsewhere || !self.remote(simple, only),
            // Its output went to a file, and its commands with it.
            None => elsewhere,
        };
        if itself {
            // What goes to the error stream is not worked out.
            let text = text.and_then(Result::ok);
            let text = text.filter(|_| out == To::Output && simple.is_some());
            self.list_act(command, text, lines);
        }
        self.timed(pipeline);
    }

    /// Lists what `time` prints after a pipeline.
    fn timed(&mut self, pipeline: &Pipeline) {
        if let Some(timed) = pipeline.time {
            let lines = Lines::timed(timed == Timed::Posix);
            self.list_act("time".to_string(), None, lines);
        }
    }

    /// Lists a pipeline of several commands, given what its last one printed.
    pub(super) fn piped(&mut self, pipeline: &Pipeline, text: Option<Result<String, Why>>) {
        if self.screen.is_some() {
            let (command, lines) = (self.spelled(pipeline), self.printed_by(pipeline));
            self.list_act(command, text.and_then(Result::ok), lines);
            self.timed(pipeline);
        }
    }

    /// Lists a pipeline that ran only sometimes, or in a way not followed, and runs
    /// `forget` over it.
    pub(super) fn unsure(&mut self, pipeline: &Pipeline, forget: impl FnOnce(&mut Self)) {
        // A compound command's own are listed as they are met.
        let compound = matches!(pipeline.commands.as_slice(), [only] if !matches!(only.kind, CommandKind::Simple(_)));
        if compound || self.screen.is_none() {
            return self.given(Reached::Sometimes, false, forget);
        }
        let (command, lines) = (self.spelled(pipeline), self.printed_by(pipeline));
        self.off_screen(forget);
        self.given(Reached::Sometimes, false, |run| {
            run.list_act(command, None, lines);
            run.timed(pipeline);
        });
    }

    /// Lists the `nix develop` that opened a shell for a script, in front of the
    /// script's own commands, listed since `before`.
    pub(super) fn opened(&mut self, argv: &[String], before: Option<usize>) {
        let script = |word: &String| matches!(word.as_str(), "-c" | "--command" | "--run");
        let opener = &argv[..argv.iter().position(script).unwrap_or_default()];
        if !opener.iter().any(|word| screen::is_nix(word)) {
            return;
        }
        let lines = Lines::none().beside(Errors::nix());
        self.list_act(opener.join(" "), None, lines);
        if let (Some(before), Some(screen)) = (before, &mut self.screen) {
            screen.acts[before..].rotate_right(1);
        }
    }

    /// What was listed since `before` was there for when something failed.
    pub(super) fn fell_back(&mut self, before: Option<usize>) {
        if let (Some(before), Some(screen)) = (before, &mut self.screen) {
            let listed = screen.acts.iter_mut().skip(before);
            listed.for_each(|act| act.fallback = true);
        }
    }

    /// What a compound command not followed listed since `before`, as one: its
    /// commands ran any number of times. A function's body prints where it is called,
    /// not where it is defined.
    pub(super) fn folded(&mut self, before: Option<usize>, command: &Command) {
        let (Some(before), Some(screen)) = (before, &mut self.screen) else {
            return;
        };
        if matches!(command.kind, CommandKind::Simple(_)) {
            return;
        }
        let ran = screen.acts.drain(before.min(screen.acts.len())..);
        let lines = ran.map(|act| act.lines).fold(Lines::none(), Lines::or);
        if !matches!(command.kind, CommandKind::Function(_)) {
            let text = command.span.of(&screen.text).to_string();
            self.list_act(text, None, lines);
        }
    }

    /// Something was run in the background: what it prints may come at any time.
    pub(super) fn left_running(&mut self, before: Option<usize>) {
        if let (Some(before), Some(screen)) = (before, &mut self.screen) {
            let printing = |act: &Act| !act.is_silent() || act.lines.errors.any;
            screen.jumbled |= screen.acts.iter().skip(before).any(printing);
        }
    }

    /// Joins what the two arms of an `if` listed since `before`: one of them ran.
    pub(super) fn either(&mut self, other: Option<Screen>, before: Option<usize>) {
        let (Some(mine), Some(other), Some(before)) = (&mut self.screen, other, before) else {
            return;
        };
        for act in mine.acts.iter_mut().skip(before) {
            act.reached = Reached::Sometimes;
        }
        let theirs = other.acts.into_iter().skip(before).map(|act| Act {
            reached: Reached::Sometimes,
            ..act
        });
        mine.acts.splice(before..before, theirs);
        mine.jumbled |= other.jumbled;
    }

    /// Reads a script in another shell's words: its spans are of its own text.
    pub(super) fn inside<T>(&mut self, script: &str, run: impl FnOnce(&mut Self) -> T) -> T {
        let Some(screen) = &mut self.screen else {
            return run(self);
        };
        let text = std::mem::replace(&mut screen.text, script.into());
        let out = run(self);
        if let Some(screen) = &mut self.screen {
            screen.text = text;
        }
        out
    }

    /// A script run on another machine, whose files nobody here sees: its commands
    /// are listed as they are there. `false` for any other command.
    fn remote(&mut self, simple: &Simple, command: &Command) -> bool {
        static NOTHING: Files = Files::new();
        let argv: Option<Vec<String>> = simple.words.iter().map(|w| self.literal(w)).collect();
        let Some(argv) = argv else { return false };
        let bodies = command
            .redirects
            .iter()
            .filter_map(|redirect| match &redirect.target {
                RedirectTarget::Here(heredoc) => Some(heredoc.body.clone()),
                _ => None,
            });
        let bodies: Vec<String> = bodies.collect();
        let Op::Remote { host, script } = classify(&argv, &bodies, self.cwd.as_deref(), self.home)
        else {
            return false;
        };
        let (Ok(tree), Some(screen)) = (crate::syntax::parse(&script), &self.screen) else {
            return false;
        };
        let mut far = Run::new("", "~", &NOTHING, true);
        far.cwd = None;
        far.functions = defined_functions(&tree.items);
        far.screen = Some(Screen {
            host: Some(host.clone()),
            // It ran only if the machine was reached.
            given: screen.given.and(Reached::OnSuccess),
            reported: screen.reported,
            ..Screen::new(&script)
        });
        far.items(&tree.items);
        let Some(far) = far.screen else { return false };
        let connecting = Lines::none().beside(Errors::of("ssh|Warning"));
        self.list_act(format!("ssh {host}"), None, connecting);
        if let Some(screen) = &mut self.screen {
            screen.acts.extend(far.acts);
            screen.jumbled |= far.jumbled;
        }
        true
    }

    fn list_act(&mut self, command: String, text: Option<String>, lines: Lines) {
        // One that prints nothing may still say what is wrong.
        let text = text.filter(|text| !lines.is_silent() && !made_up(text));
        if let Some(screen) = &mut self.screen {
            screen.acts.push(Act {
                command,
                host: screen.host.clone(),
                text,
                lines,
                reached: screen.given,
                fallback: false,
            });
        }
    }

    /// A pipeline as it runs: as written, each name whose value is known replaced
    /// by it.
    fn spelled(&self, pipeline: &Pipeline) -> String {
        let Some(screen) = &self.screen else {
            return String::new();
        };
        let mut known: Vec<(usize, usize, String)> = Vec::new();
        for command in &pipeline.commands {
            let CommandKind::Simple(simple) = &command.kind else {
                continue;
            };
            let assigned = simple.assignments.iter().map(|it| &it.value);
            let words = assigned
                .chain(&simple.words)
                .chain(redirect_words(&command.redirects));
            for segment in words.flat_map(|word| &word.segments) {
                if let SegmentKind::Parameter(parameter) = &segment.kind
                    && let Some(value) = self.parameter(parameter)
                    && !made_up(&value)
                {
                    known.push((segment.span.start, segment.span.end, value));
                }
            }
        }
        let (start, end) = (pipeline.span.start, pipeline.span.end);
        let mut out = String::new();
        let mut at = start;
        for (from, to, value) in known {
            if from < at || to > end {
                continue;
            }
            out.push_str(screen.text.get(at..from).unwrap_or_default());
            out.push_str(&value);
            at = to;
        }
        out.push_str(screen.text.get(at..end).unwrap_or_default());
        out.trim().to_string()
    }

    /// What a pipeline can print on the terminal: its last command's lines, and what
    /// any of them says is wrong.
    fn printed_by(&self, pipeline: &Pipeline) -> Lines {
        let mut fed: Option<Lines> = None;
        let mut wrong = Errors::default();
        for command in &pipeline.commands {
            let mut own = self.said_by(command, fed.as_ref());
            let (out, err) = streams(&command.redirects);
            let errors = std::mem::take(&mut own.errors);
            fed = Some(match (out, err) {
                (To::Output, To::Output) => own.beside(errors.clone()).merged(),
                (To::Output, _) => own,
                // Past the rest of the pipe, among what is wrong.
                (To::Terminal, _) if pipeline.commands.len() == 1 => own,
                (To::Terminal, _) => {
                    wrong.any = true;
                    Lines::none()
                }
                (To::Nowhere, _) => Lines::none(),
            });
            if err == To::Terminal {
                wrong = wrong.and(errors);
            }
        }
        fed.unwrap_or_else(Lines::none).beside(wrong)
    }

    /// What one command prints, and how it says what is wrong.
    fn said_by(&self, command: &Command, fed: Option<&Lines>) -> Lines {
        let unknown = Lines::any().beside(Errors::default().or_any());
        let CommandKind::Simple(simple) = &command.kind else {
            return unknown;
        };
        if let Some(embedded) = crate::syntax::embed::python_of(command)
            && let crate::syntax::embed::Program::Text { source, .. } = embedded.program
            && screen::python_is_silent(&source)
        {
            return Lines::none().beside(Errors::of("python3?").or_any());
        }
        let words: Vec<screen::Word> = simple.words.iter().map(|word| self.word(word)).collect();
        let name = words.first().and_then(|word| word.value.as_deref());
        if name.is_some_and(|name| self.functions.contains(name)) {
            return unknown;
        }
        let reads = command.redirects.iter().any(|redirect| {
            use RedirectOp::{Here, HereDash, HereString, Read};
            matches!(redirect.op, Read | Here | HereDash | HereString)
        });
        let anything = Lines::any();
        let lines = screen::says(&words, if reads { Some(&anything) } else { fed });
        let assigned = simple.assignments.iter().map(|it| &it.value);
        let inside = assigned.chain(&simple.words).map(|word| self.said_in(word));
        lines.beside(inside.fold(Errors::default(), Errors::and))
    }

    /// What the commands a word runs say is wrong.
    fn said_in(&self, word: &Word) -> Errors {
        let mut out = Errors::default();
        for segment in &word.segments {
            let SegmentKind::Substitution(substitution) = &segment.kind else {
                continue;
            };
            for item in &substitution.items {
                let Item::List(list) = item else { continue };
                let rest = list.rest.iter().map(|link| &link.pipeline);
                for pipeline in std::iter::once(&list.first).chain(rest) {
                    out = out.and(self.printed_by(pipeline).errors);
                }
            }
        }
        out
    }

    /// A word's value, and what it looks like where that is not known.
    fn word(&self, word: &Word) -> screen::Word {
        let mut like = String::new();
        let mut open = false;
        for segment in &word.segments {
            let known = match &segment.kind {
                SegmentKind::Literal(text) => Some(text.clone()),
                SegmentKind::Tilde(Tilde::Home) => Some(self.home.to_string()),
                SegmentKind::Parameter(parameter) => {
                    let value = self.parameter(parameter);
                    open = value.is_none() && !is_a_line(parameter);
                    value
                }
                SegmentKind::Substitution(substitution) => {
                    let text = self.substituted.get(&node(substitution));
                    let text = text.and_then(|text| text.as_ref().ok());
                    let line = text.map(|text| text.trim_end_matches('\n'));
                    let line = line.filter(|line| !line.contains('\n'));
                    // Unquoted, the shell puts spaces for its line breaks.
                    open = line.is_none() && substitution.quoted;
                    line.map(str::to_string)
                }
                _ => None,
            };
            match known.filter(|known| !made_up(known)) {
                Some(known) => like.push_str(&regex::escape(&known)),
                None => like.push_str(screen::ANYTHING),
            }
            if open {
                break;
            }
        }
        screen::Word {
            value: self.literal(word),
            like,
            open,
        }
    }
}

/// Whether a text has a path in it that only this run knows, as `mktemp`'s.
fn made_up(text: &str) -> bool {
    text.contains('\0')
}

/// Whether a name whose value is not known gives no more than a line: a status or a
/// count, or any that the shell splits.
fn is_a_line(parameter: &Parameter) -> bool {
    let special = |c: char| !c.is_alphabetic() && c != '@' && c != '*';
    parameter.name.chars().all(special) || !parameter.quoted
}

/// Where one of a command's two streams goes.
#[derive(Clone, Copy, PartialEq, Eq)]
enum To {
    /// To the terminal whatever pipe it is in, as errors do unless they are sent on.
    Terminal,
    /// Where the command's place puts its output.
    Output,
    Nowhere,
}

/// Where a command's output goes, and its errors: each redirect in turn, `2>&1`
/// after `> f` into the file and before it not.
fn streams(redirects: &[Redirect]) -> (To, To) {
    let (mut out, mut err) = (To::Output, To::Terminal);
    for redirect in redirects {
        match (redirect.op, redirect.fd, &redirect.target) {
            (RedirectOp::Both | RedirectOp::BothAppend | RedirectOp::BothWord, ..) => {
                (out, err) = (To::Nowhere, To::Nowhere);
            }
            (RedirectOp::DupOut, Some(2), RedirectTarget::Fd(1)) => err = out,
            (RedirectOp::DupOut, Some(1), RedirectTarget::Fd(2)) => out = err,
            (_, Some(1), RedirectTarget::File(_)) => out = To::Nowhere,
            (_, Some(2), _) => err = To::Nowhere,
            _ => {}
        }
    }
    (out, err)
}
