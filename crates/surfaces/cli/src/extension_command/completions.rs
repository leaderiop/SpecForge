//! What a completion script says of an extension's command line. A user sources the script, and a shell reads what is
//! written in it as code: bash's `compgen -W` words, zsh's actions and fish's `-a` words are expanded a second time.
//! The registry lets only names onto a command line, so what is left are the allowed values, which are data: each is
//! spelled as the shell reads that value back, and left out only where the shell cannot hold it as a word.

use clap::builder::{PossibleValuesParser, Resettable, StyledStr};
use clap::{Arg, Command};
use clap_complete::Shell;

use crate::shown::is_control;

/// `line`, an extension's command line, with what `shell`'s script completes of it: each subcommand and option, each
/// allowed value as `shell` spells it ([`spelled`]), and each help in quotes the script does not end early
/// ([`quoted`]).
pub(super) fn completable(line: &Command, shell: Shell) -> Command {
    let mut kept = Command::new(line.get_name().to_string())
        // An extension may declare a command named `help`.
        .disable_help_subcommand(true)
        .args(line.get_arguments().map(|arg| completable_arg(arg, shell)))
        .subcommands(line.get_subcommands().map(|sub| completable(sub, shell)));
    if let Some(about) = line.get_about() {
        kept = kept.about(quoted(about));
    }
    kept
}

fn completable_arg(arg: &Arg, shell: Shell) -> Arg {
    let mut kept = arg.clone();
    if let Some(help) = arg.get_help() {
        let mut help = quoted(help);
        if shell == Shell::Zsh && arg.is_positional() {
            // clap escapes a positional's `:` and not its `\`, so `\:` would end the message and start an action.
            help = help.replace('\\', "\\\\");
        }
        kept = kept.help(help);
    }
    let values = arg.get_possible_values();
    let words: Vec<Option<String>> = values
        .iter()
        .map(|value| spelled(value.get_name(), shell))
        .collect();
    if values
        .iter()
        .zip(&words)
        .any(|(value, word)| word.as_deref() != Some(value.get_name()))
    {
        // A script writes no default, and clap wants one among the values.
        kept = kept
            .default_value(Resettable::Reset)
            .value_parser(PossibleValuesParser::new(words.into_iter().flatten()));
    }
    kept
}

/// `value` as clap writes it into `shell`'s script, so that the shell completes `value`; `None` when it cannot.
fn spelled(value: &str, shell: Shell) -> Option<String> {
    if value.contains('\0') {
        return None; // No argument of a program holds one.
    }
    match shell {
        // bash splits the words, expands them and puts one on the line as it is: only what needs no quote there.
        Shell::Bash => {
            let plain = value.starts_with(|c: char| c.is_alphanumeric() || "-_./@+".contains(c))
                && value
                    .chars()
                    .all(|c| c.is_alphanumeric() || "-_./@+=:,%".contains(c));
            plain.then(|| value.to_string())
        }
        Shell::Zsh => Some(zsh_word(value)),
        Shell::Fish => fish_word(value),
        // Elvish's and PowerShell's scripts complete no value.
        _ => Some(value.to_string()),
    }
}

/// `value` in the action of an `_arguments` spec, itself in single quotes: `_arguments` ends an action at a bare `:`
/// and evaluates the rest as words. clap writes a value with no help as it is given.
fn zsh_word(value: &str) -> String {
    const QUOTE: &str = "'\\''";
    if value.is_empty() {
        return QUOTE.repeat(2);
    }
    let spelled = |c: char| match c {
        c if is_control(c) => {
            let bytes = c.to_string();
            let bytes: String = bytes.bytes().map(|b| format!("\\x{b:02x}")).collect();
            format!("${QUOTE}{bytes}{QUOTE}")
        }
        '\'' => format!("\\{QUOTE}"),
        c if c.is_alphanumeric() || !c.is_ascii() || "-_./@+,%".contains(c) => c.to_string(),
        c => format!("\\{c}"),
    };
    value.chars().map(spelled).collect()
}

/// `value` in the double-quoted `-a` words of `complete`, which fish evaluates once more: every character it could
/// read as its own is written by its code. clap doubles a `\` for the quotes and escapes a `,`. A tab starts a
/// word's description, and fish drops an empty one.
fn fish_word(value: &str) -> Option<String> {
    if value.is_empty() || value.contains('\t') {
        return None;
    }
    let spelled = |c: char| match u32::from(c) {
        _ if c.is_alphanumeric() || "-_./@+=:,".contains(c) => c.to_string(),
        code @ 0..=0x7F => format!("\\x{code:02x}"),
        code if is_control(c) => format!("\\U{code:08x}"),
        _ => c.to_string(),
    };
    Some(value.chars().map(spelled).collect())
}

/// `help` with each typographic single quote written `'`: PowerShell ends a string at one, and the script's writer
/// doubles only `'`.
fn quoted(help: &StyledStr) -> String {
    help.to_string()
        .replace(['\u{2018}', '\u{2019}', '\u{201A}', '\u{201B}'], "'")
}

#[cfg(test)]
mod tests;
