//! `specforge <extension> <command> [args]`: the commands extensions
//! contribute (ADR 0008).
//!
//! Any first argument that is not a built-in command names an extension by
//! its short name (`test` for `@rust/test`); `ext:command` is the
//! same as `ext command`. The project is the one at `--path` (default `.`),
//! and the output the one `--format` asks for (`human`, the default, or
//! `json`): options every extension command has, the host's, which no
//! declared arg may take (ADR 0011). Its extensions declare the commands,
//! and `specforge_ops::extension::command::ExtensionCommand` derives each one's command
//! line (a required arg is positional, in declaration order; any other is a
//! `--option`; every flag is a `--flag`, set or not) and the args its export
//! receives, by the one arg rule MCP also sends them by (ADR 0017). This
//! module renders that derivation as clap's command line, routes the
//! command over the project's environment, compiles the project from that
//! environment, and runs the command through
//! `specforge_ops::authoring::apply::execute`; the export's stdout and stderr are printed
//! as they are, and its exit code is the CLI's. A command that declares `writes` also takes `--dry-run`, and the plan
//! it answers is applied by the host (`plan.rs`, ADR 0289).

use crate::outcome::Exit;
use crate::pick::{FIELDS, PICK, Picked};
use crate::project::ProjectArg;
use crate::terminal::{Stream, Terminal, errln};
use clap::builder::{PossibleValue, PossibleValuesParser};
use clap::parser::ValueSource;
use clap::{Arg, ArgAction, ArgMatches, Command};
use serde_json::{Map, Value};
use specforge_common::ProjectRoot;
use specforge_common::remedy::Declared;
use specforge_ops::extension::command::{
    ArgShape, ArgValue, CommandFormat, DRY_RUN_FLAG as DRY_RUN, DRY_RUN_HELP, ExtensionArg,
    ExtensionCommand, ExtensionCommands, RunError,
};
use specforge_ops::host::Host;
use specforge_ops::view::ProjectView;
use specforge_project::{CompiledProject, Environment};
use specforge_protocol_types::command_args::{ArgError, normalize_arg};
use specforge_protocol_types::{CommandError, CommandOutput};
use std::sync::Arc;

/// The host's own option on every extension command: the output asked for.
const FORMAT: &str = "format";

/// The host's option on every extension command that declares no arg of the name: the host calling it (ADR 0318).
const HOST: &str = "host";

/// The host's option on every extension command that declares no arg of the name: the effects mode of what the command
/// is lent (ADR 0337 D4).
const EFFECTS: &str = "effects";

/// Run the extension command `argv` names (`argv[0]` is the extension).
/// `builtins` are the CLI's own commands, suggested for a name no extension
/// has.
///
/// Only the project's environment (its config and its extensions' declared
/// surfaces) is loaded to route the command; the project is compiled from it
/// (its sources read, its graph built and checked) only once a declared
/// command is matched.
pub fn run(
    argv: &[String],
    builtins: &[String],
    terminal: &Terminal,
    ports: &specforge_effects::Ports,
) -> i32 {
    let Some((first, rest)) = argv.split_first() else {
        return INVALID_INPUT_EXIT;
    };
    // `gsd:health` is `gsd health`.
    let (ext, rest) = match first.split_once(':') {
        Some((ext, command)) => {
            let mut rest = rest.to_vec();
            rest.insert(0, command.to_string());
            (ext.to_string(), rest)
        }
        None => (first.clone(), rest.to_vec()),
    };

    // The host reads `--path` before the first `--` only; after it every word is the command's or prompt's
    // (ADR 0314).
    let before = rest.iter().position(|w| w == "--").unwrap_or(rest.len());
    let root = match ProjectArg::scan(&rest[..before]).root() {
        Ok(root) => root,
        Err(error) => {
            // no command is known yet: the kernel's `--pick` counts
            let format = if asks_for_json(&rest, true) {
                CommandFormat::Json
            } else {
                CommandFormat::Human
            };
            write_refusal(
                terminal,
                format,
                &written(&RunError::NoProject(error), format),
            );
            return Exit::Failed.code();
        }
    };
    let env = Environment::load(
        &root,
        Some(Arc::new(
            specforge_component::ComponentRuntime::with_user_cache(),
        )),
    )
    .with_git(std::sync::Arc::clone(&ports.git));
    run_in(env, &root, &ext, rest, builtins, terminal, ports)
}

/// [`run`] over the environment that routes the command: `rest` is the command line after the extension's name.
/// A test gives it an environment whose extensions run in process.
pub(crate) fn run_in(
    env: Environment,
    root: &ProjectRoot,
    ext: &str,
    mut rest: Vec<String>,
    builtins: &[String],
    terminal: &Terminal,
    ports: &specforge_effects::Ports,
) -> i32 {
    let routed = ExtensionCommands::build(env.registries());
    let commands: Vec<&ExtensionCommand> = routed.of(ext).collect();
    // A name no command of the extension has, but a prompt does, renders the prompt (ADR 0291).
    let prompted = rest.first().is_some_and(|name| {
        !commands.iter().any(|c| c.cli_name() == *name)
            && env
                .registries()
                .prompts()
                .iter()
                .any(|p| p.short() == ext && p.cli_name() == name)
    });
    if prompted {
        let name = rest.remove(0);
        // a prompt takes no `--pick`
        let format = if asks_for_json(&rest, false) {
            crate::outcome::OutputFormat::Json
        } else {
            crate::outcome::OutputFormat::Human
        };
        let project = CompiledProject::of(env);
        return crate::prompt::served(&project, ext, &name, rest, format, terminal).code();
    }
    if commands.is_empty() {
        errln!(
            terminal,
            "error: unrecognized subcommand '{}': no built-in command, and no extension of the project at {} with that name contributes commands",
            crate::shown::line(ext),
            root.dir().display()
        );
        let mut names: Vec<&str> = builtins.iter().map(String::as_str).collect();
        names.extend(routed.shorts());
        if let Some(close) = specforge_common::find_close_match(ext, names) {
            errln!(terminal);
            errln!(terminal, "  tip: a similar subcommand exists: '{close}'");
        }
        errln!(terminal);
        errln!(terminal, "For more information, try 'specforge --help'.");
        return INVALID_INPUT_EXIT;
    }
    let requested = rest.first().and_then(|requested| {
        commands
            .iter()
            .copied()
            .find(|c| c.cli_name() == *requested)
    });
    if let Some(command) = requested {
        if let Some(why) = command.refusal() {
            errln!(
                terminal,
                "error: {}'s command '{}' cannot run on the command line: {why}",
                command.extension(),
                command.cli_name()
            );
            return INVALID_INPUT_EXIT;
        }
        // A later extension's command of this name is not routed (D13):
        // say which, so its author can tell why it never runs.
        for (shadowed, _) in routed
            .shadowed()
            .filter(|(_, by)| std::ptr::eq(*by, command))
        {
            errln!(
                terminal,
                "note: {}'s command '{}' is not routed: {}'s command of that name came first",
                shadowed.extension(),
                shadowed.cli_name(),
                command.extension()
            );
        }
    }

    // Known before parsing, so a usage error is written in the format asked
    // for wherever `--format` is on the command line, or if parsing stops
    // before reaching it.
    let json = asks_for_json(&rest, requested.is_none_or(kernel_picks));
    rest.insert(0, format!("specforge {ext}"));
    let matches = match command_line(ext, &commands).try_get_matches_from(rest) {
        Ok(matches) => matches,
        Err(e) if json && !is_display(&e) => {
            let refused = crate::shown::refusal(&usage_error(&e, requested));
            terminal.json_line(Stream::Err, &refused);
            return INVALID_INPUT_EXIT;
        }
        Err(e) => return terminal.clap_error(e),
    };
    let Some((name, matches)) = matches.subcommand() else {
        return INVALID_INPUT_EXIT;
    };
    let Some(command) = commands.iter().copied().find(|c| c.cli_name() == name) else {
        return INVALID_INPUT_EXIT;
    };

    let picked = Picked::of_matches(matches, &beside_pick(command));
    let format = format_value(matches);
    if picked.picks()
        && matches.value_source(FORMAT) == Some(ValueSource::CommandLine)
        && format != CommandFormat::Json
    {
        let refused = CommandError::new(
            specforge_protocol_types::command_args::INVALID_INPUT,
            format!(
                "--pick implies --format json: it takes no --format {}",
                format.as_str()
            ),
        );
        terminal.json_line(Stream::Err, &crate::shown::refusal(&refused));
        return INVALID_INPUT_EXIT;
    }
    let format = if picked.picks() {
        CommandFormat::Json
    } else {
        format
    };
    // What the command line set, as clap typed it; the operation normalizes
    // it by the rule MCP's arguments go through.
    let given = arg_values(command, matches);
    // The project, compiled from the environment that routed the command:
    // its sources read, its graph built and checked (ADR 0011, "One
    // operation runs a command").
    let project = CompiledProject::of(env);
    let dry_run = command.writes() && matches.get_flag(DRY_RUN);
    let output_format = match format {
        CommandFormat::Json => crate::outcome::OutputFormat::Json,
        CommandFormat::Human => crate::outcome::OutputFormat::Human,
    };
    let consent = specforge_ops::consent::UserConsent::user(root.dir());
    let outcome = specforge_ops::authoring::apply::execute(
        &ProjectView::of(&project),
        command,
        &given,
        format,
        // A command that declares its own `host` arg is not told the calling host by it.
        matches
            .try_get_one::<String>(HOST)
            .ok()
            .flatten()
            .filter(|_| !command.args().iter().any(|a| a.name == HOST))
            .and_then(|h| Host::from_flag(h)),
        dry_run,
        crate::caller::of(false, output_format, terminal).lending(
            ports,
            &consent,
            lent_mode(command, matches),
        ),
        specforge_ops::authoring::apply::Surface::Cli {
            interactive: terminal.facts().interactive,
        },
    );
    match outcome {
        Ok(run) => plan::ended(run, format, &picked, root.dir(), terminal),
        Err(error) => ended(Err(error), format, terminal),
    }
}

/// The effects mode of what `command`, as `matches` parsed it, is lent. An arg it declares of the name is its own.
fn lent_mode(command: &ExtensionCommand, matches: &ArgMatches) -> specforge_effects::EffectsMode {
    crate::effects::lent(
        matches
            .try_get_one::<specforge_effects::EffectsMode>(EFFECTS)
            .ok()
            .flatten()
            .filter(|_| !command.args().iter().any(|a| a.name == EFFECTS))
            .copied(),
    )
}

/// What a command's run writes, and the exit code: the output's stdout and
/// stderr as the command printed them and its exit code; a failure written
/// to stderr in the format asked for ([`written`]), exit 2 for args the rule
/// refuses (as clap's usage errors, ADR 0011 B), else 1.
fn ended(
    outcome: Result<CommandOutput, RunError>,
    format: CommandFormat,
    terminal: &Terminal,
) -> i32 {
    match outcome {
        Ok(output) => {
            write_output(terminal, format, &output.stdout);
            terminal.write_document(Stream::Err, &output.stderr);
            output.exit_code
        }
        Err(error) => {
            write_refusal(terminal, format, &written(&error, format));
            match error {
                RunError::Args(_) => Exit::Unjudged.code(),
                RunError::NoProject(_)
                | RunError::Call(_)
                | RunError::Gate(_)
                | RunError::State(_) => Exit::Failed.code(),
            }
        }
    }
}

/// A failed run as the CLI writes it: under `json` the command's error
/// object ([`RunError::to_command_error`]) on one line; under `human` the
/// arg rule's `error: <message>`, the E028 diagnostic's plain rendering, or
/// `error[no_project]: <message>`.
pub(crate) fn written(error: &RunError, format: CommandFormat) -> String {
    match format {
        CommandFormat::Json => match error {
            // The refusal of a gate carries what failed: each gated code and the errors in its scope.
            RunError::Gate(refusal) => crate::shown::refusal_line(&serde_json::json!({
                "code": refusal.code, "message": refusal.message,
                "suggestion": refusal.suggestion, "data": refusal.data(),
            })),
            // What the guest was refused on its way to failing.
            RunError::Call(call) if !call.denials.is_empty() => {
                let mut refused = serde_json::to_value(error.to_command_error())
                    .expect("command error serialization cannot fail");
                refused["data"] = serde_json::json!({ "denials": call.denials });
                crate::shown::refusal_line(&refused)
            }
            _ => crate::shown::refusal_line(&error.to_command_error()),
        },
        CommandFormat::Human => match error {
            RunError::Args(error) => {
                let refused = specforge_ops::extension::command::refused(error).message;
                crate::shown::held(format_args!("error: {refused}\n"))
            }
            RunError::Call(error) => {
                specforge_ops::extension::lend::written(&error.denials)
                    + &call_text(&error.diagnostic())
            }
            RunError::NoProject(error) => {
                crate::shown::held(format_args!("error[{}]: {}\n", error.code, error.message))
            }
            RunError::State(error) => {
                crate::shown::held(format_args!("error[{}]: {}\n", error.code, error.message))
            }
            RunError::Gate(error) => failed_gate(error),
        },
    }
}

/// What a command printed on stdout: under `json` its JSON document, through the JSON door; under `human` a document.
pub(crate) fn write_output(terminal: &Terminal, format: CommandFormat, stdout: &str) {
    match format {
        CommandFormat::Json => terminal.write_json_text(Stream::Out, stdout),
        CommandFormat::Human => terminal.write_document(Stream::Out, stdout),
    }
}

/// A refusal on stderr: one line of JSON text under `json` (its control characters JSON escapes), a document a person
/// reads under `human`.
pub(crate) fn write_refusal(terminal: &Terminal, format: CommandFormat, text: &str) {
    match format {
        CommandFormat::Json => terminal.write_json_text(Stream::Err, text),
        CommandFormat::Human => terminal.write_document(Stream::Err, text),
    }
}

/// A failed call (E028) as the CLI writes it: the diagnostic, plain.
pub(crate) fn call_text(diagnostic: &specforge_common::Diagnostic) -> String {
    format!("{}\n", specforge_common::render_plain(diagnostic))
}

/// A refused gate on stderr: the refusal, then each failing diagnostic as `check` prints one without a snippet.
pub(crate) fn failed_gate(refusal: &specforge_ops::OpError) -> String {
    let mut text = crate::shown::held(format_args!(
        "error[{}]: {}\n",
        refusal.code, refusal.message
    ));
    let failing: Vec<specforge_common::Diagnostic> = refusal
        .data()
        .and_then(|data| data.get("failing"))
        .and_then(|failing| serde_json::from_value(failing.clone()).ok())
        .unwrap_or_default();
    for diagnostic in &failing {
        // Rendered as `check` renders it: a message's later lines already indented under it.
        text.push_str(&specforge_common::render_plain(diagnostic));
        text.push('\n');
    }
    if let Some(help) = &refusal.suggestion {
        text.push_str(&crate::shown::held(format_args!("  = help: {help}\n")));
    }
    text
}

/// `cli` with a subcommand per extension of the project at `root` that
/// contributes commands, as `specforge <ext>` routes them: what
/// `shell`'s completions are generated from, each allowed value as that shell
/// spells it ([`completions::completable`]). An extension whose short name is a
/// built-in command's is left out (the built-in wins), and so is any
/// command the host refuses.
pub fn with_extension_commands(
    cli: Command,
    root: &ProjectRoot,
    shell: clap_complete::Shell,
) -> Command {
    let env = Environment::load(
        root,
        Some(Arc::new(
            specforge_component::ComponentRuntime::with_user_cache(),
        )),
    );
    with_commands_of(cli, &env, shell)
}

/// [`with_extension_commands`] over the environment that routes them: a subcommand per extension that contributes
/// commands or prompts, each prompt a subcommand of its extension's.
pub(crate) fn with_commands_of(
    mut cli: Command,
    env: &Environment,
    shell: clap_complete::Shell,
) -> Command {
    let routed = ExtensionCommands::build(env.registries());
    let prompts = env.registries().prompts();
    let mut shorts = routed.shorts();
    for prompt in prompts {
        if !shorts.contains(&prompt.short()) {
            shorts.push(prompt.short());
        }
    }
    for ext in shorts {
        if cli.find_subcommand(ext).is_none() {
            let commands: Vec<&ExtensionCommand> = routed.of(ext).collect();
            let about = format!("{ext} extension commands");
            let mut line = command_line(ext, &commands).about(about);
            for route in prompts.iter().filter(|p| p.short() == ext) {
                line = line.subcommand(crate::prompt::subcommand(
                    route.cli_name(),
                    route.declaration(),
                ));
            }
            cli = cli.subcommand(completions::completable(&line, shell));
        }
    }
    cli
}

/// The exit code of a usage error clap catches, `INVALID_INPUT`'s: the
/// one commands give the usage errors they catch themselves (ADR 0011).
const INVALID_INPUT_EXIT: i32 = crate::outcome::Exit::Unjudged.code();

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

/// Whether `args` ask for `--format json` (`--format json` or
/// `--format=json`) or, when `picks` (the kernel adds `--pick`), name `--pick`; read before the command line is
/// parsed.
pub(crate) fn asks_for_json(args: &[String], picks: bool) -> bool {
    let flag = format!("--{FORMAT}");
    let pick = format!("--{PICK}");
    let json = CommandFormat::Json.as_str();
    let mut args = args.iter().take_while(|a| *a != "--");
    while let Some(arg) = args.next() {
        if picks && (*arg == pick || arg.starts_with(&format!("{pick}="))) {
            return true;
        }
        if *arg == flag {
            if args.next().is_some_and(|v| v == json) {
                return true;
            }
        } else if arg.strip_prefix(&format!("{flag}=")) == Some(json) {
            return true;
        }
    }
    false
}

/// Whether the host gives `command` its `--pick`: it declares no arg of the name.
fn kernel_picks(command: &ExtensionCommand) -> bool {
    !command.args().iter().any(|a| a.name == PICK)
}

/// What the host gives `command` beside its `--pick`: `--fields` (ADR 0325 D7) and the shapes (D8), each it declares
/// no arg of the name.
fn beside_pick(command: &ExtensionCommand) -> Vec<&'static str> {
    if !kernel_picks(command) {
        return Vec::new();
    }
    std::iter::once(FIELDS)
        .chain(crate::pick::SHAPES)
        .filter(|shape| !command.args().iter().any(|a| a.name == *shape))
        .collect()
}

/// Whether `e` is clap's help or version rather than a usage error.
fn is_display(e: &clap::Error) -> bool {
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
fn usage_error(e: &clap::Error, command: Option<&ExtensionCommand>) -> Value {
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

/// The value name clap shows for `arg` (`<SORT_ORDER>`'s `SORT_ORDER`): its
/// declared name upper-cased.
fn value_name(arg: &ExtensionArg) -> String {
    arg.name.to_uppercase()
}

/// The declared arg clap names `shown` in a usage error: the one
/// [`declared_arg`] renders so (`<MILESTONE>`, `--sort-order <SORT_ORDER>`,
/// `--details`). Matching the rendering, not undoing it, keeps a declared
/// name's case (`sortOrder`) and its hyphens.
fn shown_arg<'c>(command: &'c ExtensionCommand, shown: &str) -> Option<&'c ExtensionArg> {
    command.args().iter().find(|arg| {
        let rendered = match &arg.shape {
            ArgShape::Positional { .. } => format!("<{}>", value_name(arg)),
            ArgShape::Option { long } => format!("--{long} <{}>", value_name(arg)),
            ArgShape::Flag { long } => format!("--{long}"),
        };
        rendered == shown
    })
}

/// `specforge <ext>`'s command line: one subcommand per command the host
/// does not refuse.
fn command_line(ext: &str, commands: &[&ExtensionCommand]) -> Command {
    let mut cli = Command::new(ext.to_string())
        .bin_name(format!("specforge {ext}"))
        .subcommand_required(true)
        // An extension may declare a command named `help`: clap's own `help` subcommand would be a duplicate.
        .disable_help_subcommand(true)
        .arg_required_else_help(true);
    for command in commands.iter().filter(|c| c.refusal().is_none()) {
        let mut sub = Command::new(command.cli_name()).about(command.summary().to_string());
        if !command.description().is_empty() {
            sub = sub.long_about(command.description().to_string());
        }
        for arg in command.args() {
            sub = sub.arg(declared_arg(arg));
        }
        // The derive numbered `--path` 0 in its own command; here it comes
        // after the declared options, as the host's own.
        let after_declared = sub.get_arguments().filter(|a| !a.is_positional()).count();
        sub = sub
            .arg(ProjectArg::arg().display_order(after_declared))
            .arg(
                Arg::new(FORMAT)
                    .long(FORMAT)
                    .value_name("FORMAT")
                    .value_parser(PossibleValuesParser::new(
                        CommandFormat::ALL.map(CommandFormat::as_str),
                    ))
                    .default_value(CommandFormat::Human.as_str())
                    .help("Output format"),
            );
        if !command.args().iter().any(|a| a.name == HOST) {
            sub = sub.arg(
                Arg::new(HOST)
                    .long(HOST)
                    .value_name("HOST")
                    .value_parser(PossibleValuesParser::new(Host::ALL.map(Host::as_str)))
                    .help("The host calling the command: claude-code, codex or cursor"),
            );
        }
        if !command.args().iter().any(|a| a.name == EFFECTS) {
            sub = sub.arg(
                Arg::new(EFFECTS)
                    .long(EFFECTS)
                    .value_name("MODE")
                    .value_parser(clap::value_parser!(specforge_effects::EffectsMode))
                    .help("Whether an http or process effect the command asks for is performed, reused or replayed: online unless given"),
            );
        }
        if kernel_picks(command) {
            sub = sub
                .args(Picked::host_args(&beside_pick(command)))
                .mut_arg(PICK, |arg| arg.long_help(crate::pick::COMMAND_LONG_HELP));
        }
        if command.writes() {
            sub = sub.arg(
                Arg::new(DRY_RUN)
                    .long(DRY_RUN)
                    .action(ArgAction::SetTrue)
                    .help(DRY_RUN_HELP),
            );
        }
        cli = cli.subcommand(sub);
    }
    cli
}

/// An arg as clap takes it, from its derived shape: a positional, a
/// `--option <VALUE>` or a `--flag`; an integer at least its minimum (a
/// negative one given as a value, not taken for an option), one of its
/// values; its default shown and filled.
///
/// clap lays a value out in its help as it is, so one that holds a line break would start a line of its own (D-14):
/// such a value is parsed and filled all the same, and the arg's help names it escaped.
fn declared_arg(declared: &ExtensionArg) -> Arg {
    let forges = |text: &str| text.contains(crate::shown::is_control);
    let mut notes = Vec::new();
    let mut arg = Arg::new(declared.name.clone());
    arg = match &declared.shape {
        ArgShape::Positional { .. } => arg.value_name(value_name(declared)).required(true),
        ArgShape::Option { long } => arg.long(long.clone()).value_name(value_name(declared)),
        ArgShape::Flag { long } => arg.long(long.clone()).action(ArgAction::SetTrue),
    };
    if let Some(help) = &declared.description {
        arg = arg.help(help.clone());
    }
    arg = match &declared.value {
        ArgValue::Integer { minimum } => {
            let integer = clap::value_parser!(i64);
            let arg = arg.allow_negative_numbers(true);
            match minimum {
                Some(minimum) => arg.value_parser(integer.range(*minimum..)),
                None => arg.value_parser(integer),
            }
        }
        ArgValue::OneOf(values) => {
            let laid_out = |value: &Declared| {
                PossibleValue::new(value.exact().clone()).hide(forges(value.exact()))
            };
            notes.extend(
                values
                    .iter()
                    .filter(|v| forges(v.exact()))
                    .map(|v| format!("[also: {}]", crate::shown::line(v.exact()))),
            );
            arg.value_parser(PossibleValuesParser::new(values.iter().map(laid_out)))
        }
        ArgValue::Text | ArgValue::Path | ArgValue::Flag => arg,
    };
    if let Some(default) = &declared.default {
        let shown = match default.exact() {
            Value::String(s) => s.clone(),
            // The value the command gets when none is given: data, exact (D-26).
            other => String::from(
                specforge_common::remedy::json_document(other, false)
                    .expect("a JSON value serializes"),
            ),
        };
        if forges(&shown) {
            notes.push(format!("[default: {}]", crate::shown::line(&shown)));
        }
        arg = arg.hide_default_value(forges(&shown)).default_value(shown);
    }
    if !notes.is_empty() {
        let help = declared.description.iter().chain(&notes);
        arg = arg.help(help.map(String::as_str).collect::<Vec<_>>().join(" "));
    }
    arg
}

/// The host's `--format` the command line set (or defaulted).
fn format_value(matches: &ArgMatches) -> CommandFormat {
    matches
        .get_one::<String>(FORMAT)
        .and_then(|f| CommandFormat::parse(f))
        .unwrap_or_default()
}

/// The args the user set on the command line, typed as clap parsed them;
/// never a default (the rule fills those) nor the host's own options.
fn arg_values(command: &ExtensionCommand, matches: &ArgMatches) -> Map<String, Value> {
    let mut args = Map::new();
    for arg in command.args() {
        if matches.value_source(&arg.name) != Some(ValueSource::CommandLine) {
            continue;
        }
        let value = match arg.value {
            ArgValue::Flag => Some(Value::Bool(matches.get_flag(&arg.name))),
            ArgValue::Integer { .. } => matches.get_one::<i64>(&arg.name).map(|n| Value::from(*n)),
            _ => matches
                .get_one::<String>(&arg.name)
                .map(|s| Value::from(s.as_str())),
        };
        if let Some(value) = value {
            args.insert(arg.name.clone(), value);
        }
    }
    args
}

mod completions;
#[cfg(test)]
mod keyed;
mod plan;
#[cfg(test)]
mod prompts;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod writes;
