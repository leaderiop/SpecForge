//! Extension prompts (ADR 0291): the MCP prompts extensions declare in their surfaces, each a `prompt__<id>` Wasm
//! export. [`ExtensionPrompt`] derives one prompt once for every surface (`specforge.<short>.<id>`, `specforge
//! <short> <cli-name>`); [`ExtensionPrompts`] is the project's, as the registry build routes them and as their
//! `when` settings serve them. [`render`] is the one operation both surfaces run: it reads the typed arguments
//! ([`args`]), evaluates the entry gate in the subject's scope, calls the export and appends the host's message:
//! the prompt's version, a digest of what the export said, its attribution and each step with the state of its gate.

pub mod args;
mod judged;

use serde::Serialize;
use serde_json::Value;
use specforge_common::remedy::Data;
use specforge_package::Sha256;
use specforge_protocol_types::Operation;
use specforge_protocol_types::command_args::option_name;
use specforge_protocol_types::{
    Attribution, PromptArgDescriptor, PromptDescriptor, PromptInput, PromptStep, RawGraph,
};
use specforge_wasm::{CallError, CallFailure, ExtensionCalls, Said};

pub use args::{PromptArgs, words};
pub use judged::JudgedRuleRef;

use super::command::{ExtensionCommand, ExtensionCommands, canonical, today};
use super::gate::{self, Gate, GateState};
use crate::host::Host;
use crate::view::ProjectView;
use crate::{OpError, OpErrorKind};

/// One prompt an extension declares, derived once for every surface.
#[derive(Debug, Clone, PartialEq)]
pub struct ExtensionPrompt {
    extension: String,
    version: String,
    short: String,
    declaration: PromptDescriptor,
}

impl ExtensionPrompt {
    /// The declaring extension's name.
    pub fn extension(&self) -> &str {
        &self.extension
    }

    /// The declaring extension's short name, which routes its prompts.
    pub fn short(&self) -> &str {
        &self.short
    }

    pub fn id(&self) -> &str {
        &self.declaration.id
    }

    pub fn declaration(&self) -> &PromptDescriptor {
        &self.declaration
    }

    /// Its name on the command line: its id, `_` spelled `-`.
    pub fn cli_name(&self) -> String {
        option_name(&self.declaration.id)
    }

    /// Its MCP prompt's name: `specforge.{short}.{id}`.
    pub fn mcp_name(&self) -> String {
        format!("specforge.{}.{}", self.short, self.declaration.id)
    }

    /// Its version as the payload names it: `@ext@version:id`.
    pub fn qualified(&self) -> String {
        format!(
            "{}@{}:{}",
            self.extension, self.version, self.declaration.id
        )
    }
}

/// The project's extension prompts that are served.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ExtensionPrompts {
    prompts: Vec<ExtensionPrompt>,
}

impl ExtensionPrompts {
    /// The prompts `view`'s registry build routes whose `when` setting is not false, in its order.
    pub fn build(view: &ProjectView<'_>) -> Self {
        let served = |extension: &str, when: &[String]| {
            when.iter().all(|setting| {
                let value = view
                    .runtime()
                    .and_then(|r| r.settings_of(extension))
                    .and_then(|s| s.values.get(setting).cloned());
                value != Some(Value::Bool(false))
            })
        };
        ExtensionPrompts {
            prompts: view
                .registries()
                .prompts()
                .iter()
                .filter(|r| served(r.extension(), &r.declaration().when))
                .map(|route| ExtensionPrompt {
                    extension: route.extension().to_string(),
                    version: route.version().to_string(),
                    short: route.short().to_string(),
                    declaration: route.declaration().clone(),
                })
                .collect(),
        }
    }

    pub fn all(&self) -> &[ExtensionPrompt] {
        &self.prompts
    }

    /// The prompt whose MCP name is `name`.
    pub fn by_mcp_name(&self, name: &str) -> Option<&ExtensionPrompt> {
        self.prompts.iter().find(|p| p.mcp_name() == name)
    }

    /// The prompt of the extension with short name `short` that `specforge <short> <cli_name>` names.
    pub fn by_cli_name(&self, short: &str, cli_name: &str) -> Option<&ExtensionPrompt> {
        self.prompts
            .iter()
            .find(|p| p.short == short && p.cli_name() == cli_name)
    }
}

/// One step of a rendered prompt, with its gate evaluated now.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct RenderedStep {
    pub id: String,
    pub title: String,
    /// The agent that does the step, as an installed agent file names it (ADR 0313); none when the step names none or
    /// the registry dropped it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub agent: Option<String>,
    /// The MCP tool a command step runs.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tool: Option<String>,
    /// The same command on the command line.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cli: Option<String>,
    /// The MCP prompt a sub-prompt step renders.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub prompt: Option<String>,
    /// A command step's gate, each code's state now; none for any other step.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gate: Option<Vec<GateState>>,
}

/// What the host adds after the export's messages (`McpExtensionPromptPayload`).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ExtensionPromptPayload {
    /// `@ext@version:id`.
    pub prompt: Data<String>,
    /// `sha256:` of the export's message texts as the display door writes them ([`Said`]), in order.
    pub digest: Data<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub attribution: Option<Attribution>,
    /// The entity the gates were scoped to, as its full path.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub subject: Option<Data<String>>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub steps: Vec<RenderedStep>,
    /// The judged rules whose judge is this prompt (`prompt:<id>`, ADR 0295).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub judged: Vec<JudgedRuleRef>,
}

/// A rendered prompt: the export's messages, each text prose that every surface writes through its own display door
/// (D-31), and what the host says about them.
#[derive(Debug, Clone, PartialEq)]
pub struct RenderedPrompt {
    pub messages: Vec<Said>,
    pub payload: ExtensionPromptPayload,
}

impl RenderedPrompt {
    /// The prompt as `specforge prompt --format json` writes it: `{messages: [{role, text}], payload}`, each text
    /// through the display door with its lines.
    pub fn document(&self) -> Value {
        let messages: Vec<Value> = self
            .messages
            .iter()
            .map(|message| {
                serde_json::json!({
                    "role": message.role,
                    "text": String::from(message.text.printable_lines()),
                })
            })
            .collect();
        serde_json::json!({
            "messages": messages,
            "payload": self.payload,
        })
    }
}

/// Why a prompt did not render.
#[derive(Debug)]
pub enum RenderError {
    /// An argument is refused (`invalid_input`, `entity_not_found`), or the view has no project on disk
    /// (`no_project`).
    Refused(Box<OpError>),
    /// The entry gate fails (`gate_failed`); the export was not called.
    Gate(Box<OpError>),
    /// The export did not answer a `PromptOutput` (E028).
    Call(CallError),
}

impl From<OpError> for RenderError {
    fn from(error: OpError) -> Self {
        RenderError::Refused(Box::new(error))
    }
}

/// Render `prompt` over the project `view` describes, for `host`, with the arguments `given`. In order: the
/// arguments are read and admitted; when the prompt's optional subject is absent the export is called first, to pick
/// it (ADR 0314); the entry gate is evaluated in the subject's scope (a failing gate is [`RenderError::Gate`], and a
/// given subject's export is not called); the export is called with the typed arguments, the project root, today, the
/// host and, if the prompt reads them, the graph, its extension's state and the served slash commands; the payload
/// is built from the answer.
pub fn render(
    view: &ProjectView<'_>,
    prompt: &ExtensionPrompt,
    given: PromptArgs<'_>,
    host: Option<Host>,
) -> Result<RenderedPrompt, RenderError> {
    let declared = &prompt.declaration;
    let root = view.project_root().map_err(RenderError::from)?;
    let args = args::read(view, &declared.args, declared.subject.as_deref(), given)?;
    let mut subject = declared
        .subject
        .as_ref()
        .and_then(|name| args.get(name))
        .and_then(Value::as_str)
        .map(str::to_string);
    let served = super::inputs::Serve::new(view, &prompt.extension, &declared.inputs);
    let input = PromptInput::<RawGraph> {
        args,
        cwd: canonical(root).display().to_string(),
        today: today(),
        graph: served.graph(),
        host: host.map(|h| h.as_str().to_string()),
        state: served.state(None),
        slash_commands: served.slash_commands(),
    };
    let call = || {
        let Some(runtime) = view.runtime() else {
            return Err(RenderError::Call(CallError::new(
                Operation::Prompt,
                &prompt.extension,
                &declared.export,
                CallFailure::NotLoaded,
            )));
        };
        ExtensionCalls::new(runtime.as_ref())
            .render_prompt(&prompt.extension, &declared.export, &input)
            .map_err(RenderError::Call)
    };
    // An optional subject the caller left out is picked by the export, which is therefore called before the gate
    // (ADR 0314); a given subject is gated first.
    let mut answered = None;
    if subject.is_none()
        && let Some(arg) = declared
            .subject
            .as_ref()
            .and_then(|name| declared.args.iter().find(|a| a.name == *name))
    {
        let output = call()?;
        if let Some(picked) = &output.subject {
            picked_subject(view, arg, picked).map_err(|reason| {
                RenderError::Call(CallError::new(
                    Operation::Prompt,
                    &prompt.extension,
                    &declared.export,
                    CallFailure::Malformed {
                        expected: "PromptOutput",
                        reason,
                    },
                ))
            })?;
            subject = Some(picked.clone());
        }
        answered = Some(output);
    }
    if !declared.gates.is_empty() {
        let states = Gate {
            extension: &prompt.extension,
            codes: &declared.gates,
            subject: subject.as_deref(),
            on: &declared.id,
        }
        .evaluate(view);
        if !gate::passes(&states) {
            return Err(RenderError::Gate(Box::new(gate::refusal(
                &prompt.mcp_name(),
                &states,
            ))));
        }
    }
    let messages = match answered {
        Some(output) => output,
        None => call()?,
    }
    .messages;
    let texts: String = messages
        .iter()
        .map(|m| String::from(m.text.printable_lines()))
        .collect();
    let payload = ExtensionPromptPayload {
        prompt: Data(prompt.qualified()),
        digest: format!("sha256:{}", Sha256::of(texts.as_bytes())).into(),
        attribution: declared.attribution.clone(),
        steps: steps(view, prompt, subject.as_deref(), host),
        judged: judged::of(view, prompt),
        subject: subject.map(Data),
    };
    Ok(RenderedPrompt { messages, payload })
}

/// Whether `path` is the full path of an entity of one of the kinds the subject argument `arg` names.
fn picked_subject(
    view: &ProjectView<'_>,
    arg: &PromptArgDescriptor,
    path: &str,
) -> Result<(), String> {
    let kind = view.graph().node(path).map(|n| n.kind.raw.to_string());
    let kinds: Vec<&str> = arg
        .target_kind
        .iter()
        .flat_map(|k| k.split('|').map(str::trim))
        .collect();
    match kind {
        Some(kind) if kinds.contains(&kind.as_str()) => Ok(()),
        Some(kind) => Err(format!(
            "its subject '{path}' is a {kind}, not a {}",
            kinds.join(" or ")
        )),
        None => Err(format!("its subject '{path}' is no entity of the project")),
    }
}

/// `prompt`'s steps with each command step's gate evaluated now.
fn steps(
    view: &ProjectView<'_>,
    prompt: &ExtensionPrompt,
    subject: Option<&str>,
    host: Option<Host>,
) -> Vec<RenderedStep> {
    let commands = ExtensionCommands::build(view.registries());
    let prompts = ExtensionPrompts::build(view);
    prompt
        .declaration
        .steps
        .iter()
        .map(|step| rendered(view, (&commands, &prompts), prompt, step, (subject, host)))
        .collect()
}

fn rendered(
    view: &ProjectView<'_>,
    (commands, prompts): (&ExtensionCommands, &ExtensionPrompts),
    prompt: &ExtensionPrompt,
    step: &PromptStep,
    (subject, host): (Option<&str>, Option<Host>),
) -> RenderedStep {
    let mut out = RenderedStep {
        id: step.id.clone(),
        title: step.title.clone(),
        // `<peer>:<id>` names an agent of a peer; the installed file carries the bare id.
        agent: step
            .agent
            .as_deref()
            .map(|a| a.split_once(':').map_or(a, |(_, id)| id).to_string()),
        tool: None,
        cli: None,
        prompt: None,
        gate: None,
    };
    // `<peer>:<id>` names a declared peer by name or short name; a bare id is this extension's.
    let Some(named) = step.command.as_deref().or(step.prompt.as_deref()) else {
        return out;
    };
    let (peer, id) = named
        .split_once(':')
        .map_or((None, named), |(p, i)| (Some(p), i));
    let owned = |extension: &str, short: &str| match peer {
        Some(p) => p == extension || p == short,
        None => extension == prompt.extension,
    };
    if step.command.is_some() {
        let found = commands
            .all()
            .iter()
            .find(|c| c.id() == id && owned(c.extension(), c.short()));
        if let Some(command) = found {
            out.tool = Some(command.tool_name());
            // The host's own spelling of the next command, as the trampoline's fallback line asks for it (ADR 0318).
            let name = command.cli_name();
            let mut line = vec!["specforge", command.short(), name.as_str()];
            line.extend(host.iter().flat_map(|h| ["--host", h.as_str()]));
            out.cli = Some(line.join(" "));
            out.gate = Some(command_gate(view, command, subject));
        }
    } else if let Some(sub) = prompts
        .all()
        .iter()
        .find(|p| p.id() == id && owned(p.extension(), p.short()))
    {
        out.prompt = Some(sub.mcp_name());
    }
    out
}

fn command_gate(
    view: &ProjectView<'_>,
    command: &ExtensionCommand,
    subject: Option<&str>,
) -> Vec<GateState> {
    let declared = command.declaration();
    Gate {
        extension: command.extension(),
        codes: &declared.gates,
        subject: subject.filter(|_| declared.subject.is_some()),
        on: command.id(),
    }
    .evaluate(view)
}

/// The refusal of a prompt the project does not serve.
pub fn unknown(name: &str) -> OpError {
    OpError::new(
        OpErrorKind::EntityNotFound,
        "unknown_prompt",
        format!("no prompt '{name}'"),
    )
}
