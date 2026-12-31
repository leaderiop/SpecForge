//! `specforge prompt <short>.<id> [arguments]`: render an extension's prompt (ADR 0291). The words after the name are
//! the prompt's arguments as its declaration reads them (`specforge_ops::extension::prompt::args`): a required
//! argument is positional, any other is `--<name> <value>`, a bool is `--<name>`. Two boundaries (ADR 0314): the
//! host's own options, `--host`, `--format` and `--path`, stand before the first `--`, which ends them and is
//! removed; everything after it is the prompt's input and can never set a host option. A second `--` is the
//! prompt's own boundary, after which every word is plain text. `specforge <short> <id>` renders the same prompt
//! when no command of the extension has the name ([`crate::extension_command`]).

use crate::extension_command::asks_for_json;
use crate::outcome::{Exit, OutputArg, OutputFormat, Refusal};
use crate::project::ProjectArg;
use crate::terminal::{Stream, Terminal, errln};
use serde_json::json;
use specforge_ops::extension::command::RunError;
use specforge_ops::extension::prompt::{ExtensionPrompts, PromptArgs, RenderError, render};
use specforge_ops::host::Host;
use specforge_ops::view::ProjectView;
use specforge_ops::{OpError, OpErrorKind};
use specforge_project::CompiledProject;
use specforge_protocol_types::{CommandFormat, PromptDescriptor};

/// `specforge prompt`'s command line.
#[derive(clap::Args)]
pub(crate) struct Args {
    /// The prompt: the extension's short name, a dot and the prompt's id (`gsd.plan_phase`)
    name: String,

    /// The prompt's arguments, as `specforge <extension> <command>` takes a command's
    #[arg(allow_hyphen_values = true)]
    arguments: Vec<String>,

    /// The prompt's input after the host's `--`; a second `--` ends the prompt's options too
    #[arg(last = true)]
    text: Vec<String>,

    /// The host to render for: claude-code, codex or cursor
    #[arg(long)]
    host: Option<String>,

    #[command(flatten)]
    project: ProjectArg,

    #[command(flatten)]
    output: OutputArg,
}

impl Args {
    /// The words after the name as the prompt's renderer reads them ([`served`]): clap takes a leading `--` for its
    /// own, so it is put back, and `--host` stands before the first `--`, the host's boundary.
    pub(crate) fn words(&self) -> Vec<String> {
        let mut rest = self.arguments.clone();
        if !self.text.is_empty() {
            rest.push("--".to_string());
            rest.extend(self.text.iter().cloned());
        }
        if let Some(host) = &self.host {
            let before = rest.iter().position(|w| w == "--").unwrap_or(rest.len());
            rest.splice(before..before, ["--host".to_string(), host.clone()]);
        }
        rest
    }

    /// The project: the one a `--path` before the first `--` names, else the leading `--path` clap read. A `--path`
    /// after the `--` is the prompt's, and never moves the project (ADR 0314).
    pub(crate) fn project_of(&self, words: &[String]) -> ProjectArg {
        let before = words.iter().position(|w| w == "--").unwrap_or(words.len());
        let host = &words[..before];
        if host
            .iter()
            .any(|w| w == "--path" || w.starts_with("--path="))
        {
            ProjectArg::scan(host)
        } else {
            self.project.clone()
        }
    }

    pub(crate) fn run(self, terminal: &Terminal, ports: &specforge_effects::Ports) -> Exit {
        let rest = self.words();
        // Asked for before the prompt or among its words: every refusal is in it, the first one too.
        let format = match asks_for_json(&rest, false) {
            true => OutputFormat::Json,
            false => self.output.format,
        };
        let project = match self.project_of(&rest).compile(ports) {
            Ok(project) => project,
            Err(error) if format == OutputFormat::Json => {
                refused(error.as_ref(), terminal);
                return Exit::Failed;
            }
            Err(error) => return Refusal::fixed().report(terminal, &error),
        };
        run_in(&project, &self.name, rest, format, terminal)
    }
}

/// Remove `--<name> <value>` or `--<name>=<value>` from `words` before the first `--`, and give the value; `Err`
/// when it has none.
fn take(words: &mut Vec<String>, name: &str) -> Result<Option<String>, String> {
    let flag = format!("--{name}");
    let before = words.iter().position(|w| w == "--").unwrap_or(words.len());
    let Some(at) = words[..before]
        .iter()
        .position(|w| *w == flag || w.starts_with(&format!("{flag}=")))
    else {
        return Ok(None);
    };
    let word = words.remove(at);
    match word.strip_prefix(&format!("{flag}=")) {
        Some(value) => Ok(Some(value.to_string())),
        None if at < words.len() => Ok(Some(words.remove(at))),
        None => Err(format!("{flag} takes a value")),
    }
}

/// `specforge prompt <name> <rest…>` over `project`. `name` is `<short>.<id>`.
pub(crate) fn run_in(
    project: &CompiledProject,
    name: &str,
    rest: Vec<String>,
    format: OutputFormat,
    terminal: &Terminal,
) -> Exit {
    let (short, id) = name.split_once('.').unwrap_or(("", name));
    served(project, short, id, rest, format, terminal)
}

/// The prompt of the extension `short` that `id` names (its id, or its command-line spelling), rendered with the
/// words `rest` and printed.
pub(crate) fn served(
    project: &CompiledProject,
    short: &str,
    id: &str,
    mut rest: Vec<String>,
    mut format: OutputFormat,
    terminal: &Terminal,
) -> Exit {
    let view = ProjectView::of(project);
    let prompts = ExtensionPrompts::build(&view);
    let cli_name = specforge_protocol_types::command_args::option_name(id);
    let Some(prompt) = prompts.by_cli_name(short, &cli_name) else {
        let named = crate::shown::line(&format!("{short}.{id}"));
        let env = project.environment();
        let unsaid = specforge_ops::extension::undeclared(env);
        let message = match unsaid.or_else(|| env.registries().refused_short(short)) {
            Some(why) => format!(
                "no prompt '{named}' in the project, which cannot say every prompt its extensions contribute: {}",
                crate::shown::line(&why)
            ),
            None => format!("no prompt '{named}' in the project"),
        };
        let served: Vec<String> = prompts
            .all()
            .iter()
            .map(|p| format!("{}.{}", p.short(), p.id()))
            .collect();
        if format == OutputFormat::Json || asks_for_json(&rest, false) {
            let kind = OpErrorKind::EntityNotFound;
            let error = OpError::new(kind, "unknown_prompt", message)
                .with_data(&json!({ "prompts": served }));
            refused(&error, terminal);
            return Exit::Unjudged;
        }
        errln!(terminal, "error: {message}");
        if !served.is_empty() {
            errln!(terminal, "  prompts: {}", served.join(", "));
        }
        return Exit::Unjudged;
    };
    // The host's options stand before the first `--`; that `--` is the host's, and ends them (ADR 0314). A second
    // one is the prompt's own, and is left for it.
    let words = rest.clone();
    let mut options = || -> Result<(Option<String>, Option<String>), String> {
        take(&mut rest, "path")?;
        let chosen = take(&mut rest, "format")?;
        Ok((chosen, take(&mut rest, "host")?))
    };
    // `options` takes the format out of the words, and may stop before it.
    let asked = asks_for_json(&words, false);
    let (chosen, host) = match options() {
        Ok(options) => options,
        Err(message) => {
            if asked {
                format = OutputFormat::Json;
            }
            return misused(message, format, terminal);
        }
    };
    match chosen.as_deref() {
        Some("json") => format = OutputFormat::Json,
        Some("human") | None => {}
        Some(other) => {
            let message = format!(
                "unknown format '{}': human or json",
                crate::shown::line(other)
            );
            return misused(message, format, terminal);
        }
    }
    let host = match host {
        Some(flag) => match Host::from_flag(&flag) {
            Some(host) => Some(host),
            None => {
                let message = format!(
                    "unknown host '{}': claude-code, codex or cursor",
                    crate::shown::line(&flag)
                );
                return misused(message, format, terminal);
            }
        },
        None => None,
    };
    if let Some(at) = rest.iter().position(|w| w == "--") {
        rest.remove(at);
    }
    match render(&view, prompt, PromptArgs::Words(&rest), host) {
        Ok(rendered) => {
            match format {
                OutputFormat::Json => terminal.json(&rendered.document()),
                OutputFormat::Human => {
                    // Each message is prose the runtime read whole: through the display door (D-31).
                    for message in &rendered.messages {
                        let text = crate::shown::prose(&message.text);
                        terminal.write_document(Stream::Out, &format!("{text}\n"));
                    }
                    terminal.json(&rendered.payload);
                }
            }
            Exit::Passed
        }
        Err(error) => failed(error, format, terminal),
    }
}

/// `error` on stderr, as `--format json` writes a prompt's refusal: `{code, message, suggestion, data}` on one line.
fn refused(error: &OpError, terminal: &Terminal) {
    let refused = crate::shown::refusal(&json!({
        "code": error.code, "message": error.message, "suggestion": error.suggestion, "data": error.data(),
    }));
    terminal.json_line(Stream::Err, &refused);
}

/// One of the host's own options that does not read, in the format asked for: exit 2.
fn misused(message: String, format: OutputFormat, terminal: &Terminal) -> Exit {
    match format {
        OutputFormat::Json => {
            refused(
                &OpError::new(OpErrorKind::InvalidInput, "invalid_input", message),
                terminal,
            );
        }
        OutputFormat::Human => errln!(terminal, "error: {message}"),
    }
    Exit::Unjudged
}

/// A prompt that did not render, on stderr in the format asked for, and the exit code: 2 for an argument the
/// declaration refuses, as the arg rule of a command, else 1.
fn failed(error: RenderError, format: OutputFormat, terminal: &Terminal) -> Exit {
    let (error, exit) = match error {
        RenderError::Refused(e) => {
            let usage = matches!(
                e.kind,
                OpErrorKind::InvalidInput | OpErrorKind::EntityNotFound
            );
            (e, if usage { Exit::Unjudged } else { Exit::Failed })
        }
        RenderError::Gate(e) => (e, Exit::Failed),
        // An export that did not answer, as a command's is written.
        RenderError::Call(call) => {
            let format = match format {
                OutputFormat::Json => CommandFormat::Json,
                OutputFormat::Human => CommandFormat::Human,
            };
            let text = crate::extension_command::written(&RunError::Call(call), format);
            crate::extension_command::write_refusal(terminal, format, &text);
            return Exit::Failed;
        }
    };
    match format {
        OutputFormat::Json => refused(&error, terminal),
        OutputFormat::Human => {
            let text = crate::extension_command::failed_gate(&error);
            terminal.write_document(Stream::Err, &format!("{}\n", text.trim_end()));
        }
    }
    exit
}

/// The prompt `declared`, routed as `cli_name`, as a subcommand of its extension's command line: what completions and `--help` list. Its arguments are
/// the declaration's, each as a command's would be (a required one positional, a bool a flag, any other an option),
/// then the host's own `--host`, `--path` and `--format`. An option of the prompt's own with one of these names is not
/// listed: before the first `--` the name is the host's, and nothing completes what stands after it (ADR 0314).
pub(crate) fn subcommand(cli_name: &str, declared: &PromptDescriptor) -> clap::Command {
    use clap::{Arg, ArgAction};
    use specforge_protocol_types::command_args::option_name;
    let mut sub = clap::Command::new(cli_name.to_string())
        .about(format!("{} (prompt)", declared.title))
        .long_about(declared.description.clone());
    for arg in &declared.args {
        let hosts = ["host", ProjectArg::NAME, OutputArg::NAME].contains(&&*option_name(&arg.name));
        if hosts && (arg.field_type == "bool" || !arg.required) {
            continue;
        }
        // clap knows an argument by its id: a positional one of a host option's name is another.
        let id = match hosts {
            true => format!("{}_argument", arg.name),
            false => arg.name.clone(),
        };
        let mut clap_arg = Arg::new(id);
        clap_arg = if arg.field_type == "bool" {
            clap_arg
                .long(option_name(&arg.name))
                .action(ArgAction::SetTrue)
        } else if arg.required {
            clap_arg.value_name(arg.name.to_uppercase()).required(true)
        } else {
            clap_arg
                .long(option_name(&arg.name))
                .value_name(arg.name.to_uppercase())
        };
        if let Some(help) = &arg.description {
            clap_arg = clap_arg.help(help.clone());
        }
        sub = sub.arg(clap_arg);
    }
    sub.arg(
        Arg::new("host")
            .long("host")
            .value_name("HOST")
            .help("The host to render for: claude-code, codex or cursor"),
    )
    .arg(ProjectArg::arg())
    .arg(OutputArg::arg())
}
