//! The extension surface table: what MCP serves from the served project's
//! extensions (ADR 0017).
//!
//! Built once whenever the project's environment loads, from the
//! extensions' declarations (`RegistryBuild::declarations`), it is the only
//! authority on what MCP lists and dispatches beside the core tables:
//! `tools/list` is [`CORE_TOOLS`](crate::tools::CORE_TOOLS) then
//! [`ExtensionSurfaceTable::tools`], and a `tools/call` naming no core tool
//! is one lookup in it ([`ExtensionSurfaceTable::tool`]); resources alike.
//! Each name is served once, the first in this order: core tools, explicit
//! extension tools in extension load order, then extension commands
//! (`specforge_ops::extension::command::ExtensionCommands`, as the registry build
//! routes them: load then declaration order). A contribution not served under its name is reported with I017
//! saying why, and so is a command the host refuses or shadows.
//!
//! Nothing here knows how a command's schema is derived or how its tool is
//! named: that is `specforge_ops::extension::command::ExtensionCommand`'s. Nothing
//! here calls an extension either: dispatch is `extension_dispatch`'s,
//! over the `WasmRuntime` seam.

use std::borrow::Cow;

use serde_json::Value;
use specforge_common::{Code, Diagnostic, codes};
use specforge_ops::extension::command::{ExtensionCommand, ExtensionCommands};
use specforge_protocol_types::tool_input;
use specforge_registry::RegistryBuild;

use crate::lifecycle::Revision;
use crate::registry::{Listed, ToolDescriptor};
use crate::resource::ResourceSpec;
use crate::tool::{Category, ToolGroup, ToolSpec, WriteHints, read_only_annotations};
use specforge_common::remedy::{Declared, schemas};

/// The code reporting an extension contribution MCP does not serve under
/// its name.
const NOT_SERVED: Code = codes::I017;

/// What MCP serves from the served project's extensions.
#[derive(Debug, Clone, Default)]
pub struct ExtensionSurfaceTable {
    /// In listing order.
    tools: Vec<ToolEntry>,
    /// In listing order: extension load order.
    resources: Vec<ResourceEntry>,
    /// I017 for each contribution not served under its name, saying why.
    diagnostics: Vec<Diagnostic>,
    stats: PromotionStats,
}

/// How the project's commands became tools: the `commands_auto_promoted`
/// event's counts.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PromotionStats {
    /// Commands the extensions declare (shadowed ones included).
    pub declared: usize,
    /// Commands served as tools.
    pub promoted: usize,
    /// Commands not served as tools (I017): a name taken, refused, shadowed.
    pub conflicts: usize,
}

/// One extension tool MCP serves.
#[derive(Debug, Clone, PartialEq)]
pub struct ToolEntry {
    pub name: String,
    /// The contributing extension: the tool's `source`.
    pub extension: String,
    pub description: String,
    /// The group it is listed in: an explicit tool's declared category when
    /// it names one (`core`, `navigation`, `management`), else core; a
    /// command's is core (its own category is a CLI grouping). Never
    /// `mutation`: an extension holds no capability to write.
    pub group: ToolGroup,
    pub kind: ToolKind,
    /// It takes the host's `effects` argument beside its own: its extension declares an http or process capability,
    /// and it declares no argument of the name.
    pub takes_effects: bool,
}

/// What a tool call runs.
#[derive(Clone, PartialEq)]
pub enum ToolKind {
    /// An explicit MCP tool: its `mcp__` export, with the schemas it
    /// declares (its input checked before the export runs, its output
    /// after).
    McpTool {
        export: String,
        input_schema: Declared<Value>,
        output_schema: Option<Declared<Value>>,
    },
    /// An extension command: its `cmd__` export, with the args its
    /// derivation normalizes.
    Command(Box<ExtensionCommand>),
}

impl std::fmt::Debug for ToolKind {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ToolKind::McpTool { export, .. } => write!(f, "McpTool({export})"),
            ToolKind::Command(command) => write!(f, "Command({command:?})"),
        }
    }
}

/// One extension resource MCP serves.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResourceEntry {
    /// The URIs it serves: an RFC 6570 template, or one URI.
    pub uri_template: String,
    pub name: String,
    pub description: Option<String>,
    pub mime_type: String,
    pub extension: String,
    pub export: String,
}

/// A schema an extension declares, as `tools/list` shows it (D-33(1)): the host checks a call by the schema itself, and
/// what a model reads of it, a value it allows, a default, a description, is written through the display door. What
/// names a property stays exact, for a call to name it: a key, an item of `required`, a `$ref`.
fn shown_schema(schema: &Value) -> Value {
    match schema {
        Value::String(text) => specforge_common::remedy::printable(text).to_string().into(),
        Value::Array(items) => items.iter().map(shown_schema).collect(),
        Value::Object(members) => members
            .iter()
            .map(|(key, member)| {
                let names = match key.as_str() {
                    "required" => member.is_array(),
                    "$ref" => member.is_string(),
                    _ => false,
                };
                let shown = match names {
                    true => member.clone(),
                    false => shown_schema(member),
                };
                (key.clone(), shown)
            })
            .collect::<serde_json::Map<_, _>>()
            .into(),
        Value::Null | Value::Bool(_) | Value::Number(_) => schema.clone(),
    }
}

impl ToolEntry {
    /// The tool as `tools/list` describes it.
    pub fn descriptor(&self, revision: Revision) -> ToolDescriptor<'_> {
        let mut input_schema = match &self.kind {
            ToolKind::McpTool { input_schema, .. } => shown_schema(input_schema.exact()),
            ToolKind::Command(command) => shown_schema(&command.input_schema()),
        };
        if self.takes_effects {
            input_schema["properties"][crate::extension_dispatch::EFFECTS] =
                crate::extension_dispatch::effects_schema();
        }
        let writes = self.writes();
        ToolDescriptor {
            name: self.name.clone(),
            description: self.description.clone(),
            input_schema,
            output_schema: self
                .output_schema()
                .filter(|_| revision.sends_structured_content())
                .map(shown_schema)
                .map(Cow::Owned),
            category: Category::from(self.group),
            source: self.extension.clone(),
            annotations: if writes {
                WriteHints {
                    destructive: false,
                    idempotent: false,
                    open_world: false,
                }
                .annotations()
            } else {
                read_only_annotations()
            },
        }
    }

    /// Whether it is a writing command's tool: a mutation (ADR 0289).
    pub(crate) fn writes(&self) -> bool {
        matches!(&self.kind, ToolKind::Command(command) if command.writes())
    }

    /// The schema its structured output conforms to: an explicit tool's
    /// declared one; a command declares none, but a writing one's is its mutation reply's.
    pub fn output_schema(&self) -> Option<&Value> {
        match &self.kind {
            ToolKind::McpTool { output_schema, .. } => output_schema.as_ref().map(Declared::exact),
            ToolKind::Command(command) if command.writes() => {
                Some(crate::extension_dispatch::writing::output_schema())
            }
            ToolKind::Command(_) => None,
        }
    }
}

impl ResourceEntry {
    /// The resource as `resources/list` (or `resources/templates/list`)
    /// describes it.
    pub fn descriptor(&self) -> Listed {
        Listed::of(
            &self.uri_template,
            &self.name,
            self.description.as_deref(),
            &self.mime_type,
        )
    }

    /// Whether its template names `uri`, by the one rule core resources
    /// follow too ([`crate::uri_template::names`]), whatever the scheme.
    pub fn names(&self, uri: &str) -> bool {
        crate::uri_template::names(&self.uri_template, uri)
    }
}

/// Whether `declaration` can ask for what an effects mode decides: an http or process capability.
fn effectful(declaration: &specforge_protocol_types::ExtensionDeclaration) -> bool {
    declaration.sound_capabilities().iter().any(|capability| {
        matches!(
            capability.port,
            specforge_protocol_types::PortScope::Http(_)
                | specforge_protocol_types::PortScope::Process(_)
        )
    })
}

impl ExtensionSurfaceTable {
    /// The table of `registries`' declarations, beside `core_tools` and
    /// `core_resources`: explicit tools by extension load order, then
    /// commands; a name a core tool or an earlier entry has is not served,
    /// nor is a resource whose URIs a core resource or an earlier one
    /// serves; each with an I017 saying why.
    pub fn build(
        registries: &RegistryBuild,
        core_tools: &[&dyn ToolSpec],
        core_resources: &[&dyn ResourceSpec],
    ) -> Self {
        let mut table = ExtensionSurfaceTable::default();
        for declaration in registries.declarations() {
            let extension = declaration.name();
            let effectful = effectful(declaration);
            for tool in &declaration.surfaces.mcp_tools {
                let (input_schema, output_schema) = schemas(tool);
                let refused = table.tool_name_taken(&tool.name, core_tools).or_else(|| {
                    tool_input::refusal(input_schema.exact())
                        .map(|refusal| format!("the host refuses it: {refusal}"))
                });
                if let Some(why) = refused {
                    table.not_served(format!(
                        "MCP tool '{}' of '{extension}' not served: {why}",
                        tool.name
                    ));
                    continue;
                }
                let takes_effects = effectful
                    && input_schema.exact()["properties"]
                        .get(crate::extension_dispatch::EFFECTS)
                        .is_none();
                table.tools.push(ToolEntry {
                    name: tool.name.clone(),
                    extension: extension.to_string(),
                    description: tool.description.clone(),
                    group: tool
                        .category
                        .as_deref()
                        .and_then(ToolGroup::parse)
                        .unwrap_or(ToolGroup::Core),
                    kind: ToolKind::McpTool {
                        export: tool.export.clone(),
                        input_schema,
                        output_schema,
                    },
                    takes_effects,
                });
            }
            for resource in &declaration.surfaces.mcp_resources {
                let entry = ResourceEntry {
                    uri_template: resource.uri_template.clone(),
                    name: resource.name.clone(),
                    description: resource.description.clone(),
                    mime_type: resource.mime_type.clone(),
                    extension: extension.to_string(),
                    export: resource.export.clone(),
                };
                let probe = crate::uri_template::probe(&entry.uri_template);
                let shadow = core_resources
                    .iter()
                    .find(|core| core.names(&probe))
                    .map(|core| format!("the core resource '{}' serves its URIs", core.uri()))
                    .or_else(|| {
                        table
                            .resources
                            .iter()
                            .find(|earlier| earlier.names(&probe))
                            .map(|earlier| {
                                format!(
                                    "'{}' of '{}' serves its URIs",
                                    earlier.name, earlier.extension
                                )
                            })
                    });
                match shadow {
                    Some(why) => table.not_served(format!(
                        "MCP resource '{}' ({}) of '{extension}' not served: {why}",
                        entry.name, entry.uri_template
                    )),
                    None => table.resources.push(entry),
                }
            }
        }
        let commands = ExtensionCommands::build(registries);
        table.stats.declared = commands.all().len() + commands.shadowed().count();
        for command in commands.all() {
            let name = command.tool_name();
            let why = match command.refusal() {
                Some(refusal) => Some(format!("the host refuses it: {refusal}")),
                None => table.command_name_taken(&name, core_tools),
            };
            if let Some(why) = why {
                table.not_served(format!(
                    "command '{}' not auto-promoted: {why}",
                    command.id()
                ));
                table.stats.conflicts += 1;
                continue;
            }
            let effectful = registries
                .declarations()
                .iter()
                .any(|d| d.name() == command.extension() && effectful(d));
            table.tools.push(ToolEntry {
                name,
                extension: command.extension().to_string(),
                description: command.description().to_string(),
                group: ToolGroup::Core,
                kind: ToolKind::Command(Box::new(command.clone())),
                takes_effects: effectful
                    && !command
                        .args()
                        .iter()
                        .any(|arg| arg.name == crate::extension_dispatch::EFFECTS),
            });
            table.stats.promoted += 1;
        }
        for (shadowed, winner) in commands.shadowed() {
            table.not_served(format!(
                "command '{}' of '{}' not auto-promoted: '{}' routes a command of that name first",
                shadowed.id(),
                shadowed.extension(),
                winner.extension()
            ));
            table.stats.conflicts += 1;
        }
        table
    }

    /// The table of a server serving no extension.
    pub fn empty() -> Self {
        ExtensionSurfaceTable::default()
    }

    /// The extension tools, in listing order.
    pub fn tools(&self) -> &[ToolEntry] {
        &self.tools
    }

    /// The extension resources, in listing order.
    pub fn resources(&self) -> &[ResourceEntry] {
        &self.resources
    }

    /// The extension tool named `name`.
    pub fn tool(&self, name: &str) -> Option<&ToolEntry> {
        self.tools.iter().find(|tool| tool.name == name)
    }

    /// The first extension resource whose template names `uri` (core
    /// resources are matched before, by the caller).
    pub fn resource(&self, uri: &str) -> Option<&ResourceEntry> {
        self.resources.iter().find(|resource| resource.names(uri))
    }

    /// I017 for each contribution not served under its name.
    pub fn diagnostics(&self) -> &[Diagnostic] {
        &self.diagnostics
    }

    /// How the project's commands became tools.
    pub fn stats(&self) -> PromotionStats {
        self.stats
    }

    /// Why an explicit tool named `name` is not served: a core tool or an
    /// earlier extension tool has the name.
    fn tool_name_taken(&self, name: &str, core_tools: &[&dyn ToolSpec]) -> Option<String> {
        if core_tools.iter().any(|core| core.name() == name) {
            return Some("a core tool has that name".to_string());
        }
        self.tool(name)
            .map(|earlier| format!("'{}' serves a tool of that name", earlier.extension))
    }

    /// Why a command whose tool would be `name` is not served: the name is
    /// a core tool's, or an explicit tool's.
    fn command_name_taken(&self, name: &str, core_tools: &[&dyn ToolSpec]) -> Option<String> {
        if core_tools.iter().any(|core| core.name() == name) {
            return Some(format!("core tool '{name}' already exists"));
        }
        self.tool(name)
            .map(|_| format!("explicit MCP tool '{name}' already exists"))
    }

    fn not_served(&mut self, message: String) {
        self.diagnostics.push(Diagnostic::new(NOT_SERVED, message));
    }
}
