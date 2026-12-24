//! The usage errors of an extension's command line, as a line and as the error object `--format json` asks for.

use super::{asks_for_json, value_name};
use crate::terminal::{Stream, Terminal};
use serde_json::Value;
use specforge_ops::extension::command::{ArgShape, ExtensionArg, ExtensionCommand};
use specforge_protocol_types::CommandError;
use specforge_protocol_types::command_args::{ArgError, normalize_arg};

/// The exit code of a usage error clap catches, `INVALID_INPUT`'s: the
/// one commands give the usage errors they catch themselves (ADR 0011).
pub(super) const INVALID_INPUT_EXIT: i32 = crate::outcome::Exit::Unjudged.code();

/// A usage error the host finds itself, under `json`: the error object a usage error clap catches is written as.
pub(super) fn refused_in_json(
    message: String,
    suggestion: Option<String>,
    terminal: &Terminal,
) -> i32 {
    let refused = CommandError {
        suggestion,
        ..CommandError::new(
            specforge_protocol_types::command_args::INVALID_INPUT,
            message,
        )
    };
    terminal.json_line(Stream::Err, &crate::shown::refusal(&refused));
    INVALID_INPUT_EXIT
}

/// A usage error of `specforge prompt <words>`, in the format the words ask for: under `json` the refusal an
/// extension's command writes for one.
pub(crate) fn usage_refusal(error: clap::Error, words: &[String], terminal: &Terminal) -> i32 {
    if is_display(&error) || !asks_for_json(words, false) {
        return terminal.clap_error(error);
    }
    let refused = crate::shown::refusal(&usage_error(&error, None));
    terminal.json_line(Stream::Err, &refused);
    INVALID_INPUT_EXIT
}

/// Whether `e` is clap's help or version rather than a usage error.
pub(super) fn is_display(e: &clap::Error) -> bool {
    use clap::error::ErrorKind;
    matches!(
        e.kind(),
        ErrorKind::DisplayHelp
            | ErrorKind::DisplayVersion
            | ErrorKind::DisplayHelpOnMissingArgumentOrSubcommand
    )
}

/// A usage error clap caught on an extension's command line (`command`'s,
/// when the command line named one), as the error object commands write
/// under `json` (`{code, message, suggestion?}`): `INVALID_INPUT`, with the
/// message and suggestion of the one arg rule
/// (`specforge_protocol_types::command_args`), the ones MCP answers for the
/// same mistake; an unknown option is named as typed, with clap's
/// suggestion.
pub(super) fn usage_error(e: &clap::Error, command: Option<&ExtensionCommand>) -> Value {
    use clap::error::{ContextKind, ContextValue, ErrorKind};
    let text = |kind| match e.get(kind) {
        Some(ContextValue::String(s)) => Some(s.clone()),
        Some(ContextValue::Strings(s)) => s.first().cloned(),
        _ => None,
    };
    // The declared arg clap names, and the value it refused.
    let declared = text(ContextKind::InvalidArg).and_then(|shown| {
        let arg = shown_arg(command?, &shown)?;
        command?
            .declaration()
            .args
            .iter()
            .find(|d| d.name == arg.name)
    });
    let refused = match (e.kind(), declared) {
        (ErrorKind::InvalidValue | ErrorKind::ValueValidation, Some(declared)) => {
            let value = Value::String(text(ContextKind::InvalidValue).unwrap_or_default());
            normalize_arg(declared, &value).err()
        }
        (ErrorKind::MissingRequiredArgument, _) => {
            let names = match e.get(ContextKind::InvalidArg) {
                Some(ContextValue::Strings(args)) => args
                    .iter()
                    .map(|a| {
                        command
                            .and_then(|c| shown_arg(c, a))
                            .map_or_else(|| a.clone(), |arg| arg.name.clone())
                    })
                    .collect(),
                _ => Vec::new(),
            };
            Some(ArgError::Missing { names })
        }
        (ErrorKind::UnknownArgument, _) => Some(ArgError::Unknown {
            name: text(ContextKind::InvalidArg).unwrap_or_default(),
            suggestion: text(ContextKind::SuggestedArg),
        }),
        _ => None,
    };
    if let Some(refused) = refused {
        return serde_json::to_value(specforge_ops::extension::command::refused(&refused))
            .expect("a command error serializes to a JSON object");
    }
    let (message, suggestion) = match e.kind() {
        ErrorKind::InvalidSubcommand => (
            format!(
                "unknown command '{}'",
                text(ContextKind::InvalidSubcommand).unwrap_or_default()
            ),
            text(ContextKind::SuggestedSubcommand),
        ),
        _ => {
            let rendered = e.render().to_string();
            let first = rendered.lines().next().unwrap_or_default();
            (
                first.strip_prefix("error: ").unwrap_or(first).to_string(),
                None,
            )
        }
    };
    serde_json::to_value(CommandError {
        suggestion,
        ..CommandError::new(
            specforge_protocol_types::command_args::INVALID_INPUT,
            message,
        )
    })
    .expect("a command error serializes to a JSON object")
}

/// The declared arg clap names `shown` in a usage error: the one
/// [`declared_arg`] renders so (`<MILESTONE>`, `--sort-order <SORT_ORDER>`,
/// `--details`). Matching the rendering, not undoing it, keeps a declared
/// name's case (`sortOrder`) and its hyphens.
pub(super) fn shown_arg<'c>(
    command: &'c ExtensionCommand,
    shown: &str,
) -> Option<&'c ExtensionArg> {
    command.args().iter().find(|arg| {
        let rendered = match &arg.shape {
            ArgShape::Positional { .. } => format!("<{}>", value_name(arg)),
            ArgShape::Option { long } => format!("--{long} <{}>", value_name(arg)),
            ArgShape::Flag { long } => format!("--{long}"),
        };
        rendered == shown
    })
}
