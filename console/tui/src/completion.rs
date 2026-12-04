//! What to offer for what is typed: a session's slash commands while the first
//! word is typed, then that command's values. The phone's rules
//! (`console-web/src/app/completion.ts`), written again.

use console::protocol::{Commands, SlashCommand};

/// One row over the message box.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Suggestion {
    /// What the box holds once it is picked; `None` for a row that only says
    /// what to type.
    pub fill: Option<String>,
    pub label: String,
    /// What it takes, in the CLI's notation; empty for nothing.
    pub takes: String,
    pub detail: String,
}

/// What to offer for `text`, from what the session said it can be told.
pub fn suggest(text: &str, from: Option<&Commands>) -> Vec<Suggestion> {
    let mut rows = offered(text, from);
    // Nothing is left to complete in a row that is exactly what is typed.
    rows.retain(|row| row.fill.as_deref() != Some(text));
    rows
}

fn offered(text: &str, from: Option<&Commands>) -> Vec<Suggestion> {
    let (Some(from), Some(rest)) = (from, text.strip_prefix('/')) else {
        return Vec::new();
    };
    if !rest.contains(char::is_whitespace) {
        return commands_for(&rest.to_lowercase(), &from.commands);
    }
    let Some((typed, partial)) = rest.split_once(' ') else {
        return Vec::new();
    };
    if typed.is_empty() || partial.contains(char::is_whitespace) {
        return Vec::new();
    }
    let Some(command) = by_name(&typed.to_lowercase(), &from.commands) else {
        return Vec::new();
    };
    let values = values_of(command, from);
    if values.is_empty() {
        if command.argument_hint.is_empty() {
            return Vec::new();
        }
        return vec![Suggestion {
            fill: None,
            label: command.argument_hint.clone(),
            takes: String::new(),
            detail: command.description.clone(),
        }];
    }
    let wanted = partial.to_lowercase();
    values
        .into_iter()
        .filter(|(label, _)| label.to_lowercase().starts_with(&wanted))
        .map(|(label, detail)| Suggestion {
            fill: Some(format!("/{typed} {label}")),
            label,
            takes: String::new(),
            detail,
        })
        .collect()
}

/// The commands a typed prefix names, by name or alias; a name match first.
fn commands_for(prefix: &str, commands: &[SlashCommand]) -> Vec<Suggestion> {
    let named = |command: &&SlashCommand| command.name.to_lowercase().starts_with(prefix);
    let aliased = |command: &&SlashCommand| {
        !named(command)
            && command
                .aliases
                .iter()
                .any(|alias| alias.to_lowercase().starts_with(prefix))
    };
    commands
        .iter()
        .filter(named)
        .chain(commands.iter().filter(aliased))
        .map(|command| {
            let takes = !command.argument_hint.is_empty();
            Suggestion {
                // A command that takes nothing is complete as picked; one that
                // takes something leaves the cursor where its value goes.
                fill: Some(format!("/{}{}", command.name, if takes { " " } else { "" })),
                label: format!("/{}", command.name),
                takes: command.argument_hint.clone(),
                detail: command.description.clone(),
            }
        })
        .collect()
}

fn by_name<'a>(name: &str, commands: &'a [SlashCommand]) -> Option<&'a SlashCommand> {
    commands
        .iter()
        .find(|command| command.name == name || command.aliases.iter().any(|alias| alias == name))
}

/// What a command takes, when that is a closed set: each value and what it is.
fn values_of(command: &SlashCommand, from: &Commands) -> Vec<(String, String)> {
    match command.name.as_str() {
        "model" => from
            .models
            .iter()
            .map(|model| {
                (
                    model.value.clone(),
                    format!("{} · {}", model.display_name, model.description),
                )
            })
            .collect(),
        "output-style" => from
            .output_styles
            .iter()
            .map(|style| (style.clone(), String::new()))
            .collect(),
        _ => choices_in(&command.argument_hint)
            .into_iter()
            .map(|choice| (choice, String::new()))
            .collect(),
    }
}

/// The choices a hint lists: `<low|high>` and `[on|off]` give theirs, a nested
/// argument keeps only its keyword (`disable [<server>|all]` gives `disable`),
/// and a placeholder (`<tokens>`) is no choice. A hint that lists nothing
/// gives none.
pub fn choices_in(hint: &str) -> Vec<String> {
    let hint = hint.trim();
    let inner = match (hint.chars().next(), hint.chars().last()) {
        (Some('<' | '['), Some('>' | ']')) if hint.len() >= 2 => &hint[1..hint.len() - 1],
        _ => return Vec::new(),
    };
    let mut parts = Vec::new();
    let mut depth = 0i32;
    let mut current = String::new();
    for c in inner.chars() {
        match c {
            '[' | '<' => depth += 1,
            ']' | '>' => depth -= 1,
            _ => {}
        }
        if depth < 0 {
            return Vec::new();
        }
        if c == '|' && depth == 0 {
            parts.push(std::mem::take(&mut current));
        } else {
            current.push(c);
        }
    }
    parts.push(current);
    if parts.len() < 2 {
        return Vec::new();
    }
    parts
        .iter()
        .filter_map(|part| part.split_whitespace().next())
        .filter(|word| !word.starts_with(['<', '[', '(']))
        .map(str::to_string)
        .collect()
}
