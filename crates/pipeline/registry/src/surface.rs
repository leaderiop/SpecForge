//! The surfaces registry: routes the commands and refuses an MCP tool or MCP
//! resource whose name an earlier extension registered (first registration
//! wins). What MCP serves is its own surface table's (ADR 0017 D7).

mod contributions;
mod prompt_routes;
pub(crate) mod prompts;
mod routes;

use specforge_common::remedy::schemas;
use specforge_common::{Diagnostic, codes};
use specforge_protocol_types::{ExtensionDeclaration, SurfaceDescriptor};
use std::collections::HashMap;

pub(crate) use contributions::visible_agents;
pub use contributions::{
    Contributed, Refused, claim_host_names, refuse_host_contributions, refuse_slash_commands,
    slash_name,
};
pub use prompt_routes::PromptRoute;
pub use prompts::{Judge, refuse_prompts};
pub use routes::{CommandRoute, CommandRoutes, ShadowedRoute};

/// The protocol's own type: one wire shape (`"string"`, `{"enum":
/// {"values": [..]}}`, ...) for every declared command argument.
pub use specforge_protocol_types::CommandArgType;

/// Refuse each explicit MCP tool of `ext_name` whose `input_schema` or
/// `output_schema` is not a JSON object (E055): it is removed from
/// `surfaces`, so it is neither registered nor listed.
pub fn refuse_malformed_tool_schemas(
    ext_name: &str,
    surfaces: &mut SurfaceDescriptor,
) -> Vec<Diagnostic> {
    let mut diagnostics = Vec::new();
    surfaces.mcp_tools.retain(|tool| {
        let (input, output) = schemas(tool);
        let malformed: Vec<&str> = [
            ("input_schema", Some(&input)),
            ("output_schema", output.as_ref()),
        ]
        .into_iter()
        .filter(|(_, schema)| schema.is_some_and(|s| !s.exact().is_object()))
        .map(|(name, _)| name)
        .collect();
        for name in &malformed {
            diagnostics.push(
                Diagnostic::new(
                    codes::E055,
                    format!(
                        "MCP tool '{}' of extension '{}': {} must be a JSON object; the tool is not registered",
                        tool.name, ext_name, name
                    ),
                )
                .with_suggestion("declare the schema as a JSON Schema object".to_string()),
            );
        }
        malformed.is_empty()
    });
    diagnostics
}

/// Route the commands and check the MCP tools and resources, extension by
/// extension in load order (first registration wins). A command that a
/// command routed under its name shadows, and an MCP tool or resource name
/// an earlier extension registered, is E039.
pub fn register_surface_contributions(
    declarations: &[ExtensionDeclaration],
) -> (CommandRoutes, Vec<Diagnostic>) {
    let mut routes = CommandRoutes::default();
    let mut diagnostics = Vec::new();
    let mut seen_tools: HashMap<String, String> = HashMap::new();
    let mut seen_resources: HashMap<String, String> = HashMap::new();

    for declaration in declarations {
        let ext_name = declaration.name();
        let surfaces = &declaration.surfaces;
        let short = declaration.short();
        if specforge_common::structural::is_core_command(&short)
            && !(surfaces.commands.is_empty() && surfaces.prompts.is_empty())
        {
            diagnostics.push(
                Diagnostic::new(
                    codes::E114,
                    format!(
                        "extension '{ext_name}': its short name '{short}' is a core command's, so `specforge {short}` \
                         routes none of its commands or prompts; MCP still serves its commands as `specforge.{short}.<id>`"
                    ),
                )
                .with_suggestion(
                    "give the extension another short name (ext_short; the SDK's #[extension(short = \"...\")])"
                        .to_string(),
                ),
            );
        }
        for cmd in &surfaces.commands {
            diagnostics.extend(routes.add(declaration, cmd));
        }

        for tool in &surfaces.mcp_tools {
            if let Some(first_ext) = seen_tools.get(&tool.name) {
                diagnostics.push(Diagnostic::new(
                    codes::E039,
                    format!(
                        "duplicate MCP tool name '{}': extension '{}' conflicts with '{}'",
                        tool.name, ext_name, first_ext
                    ),
                ));
            } else {
                seen_tools.insert(tool.name.clone(), ext_name.to_string());
            }
        }

        for resource in &surfaces.mcp_resources {
            if let Some(first_ext) = seen_resources.get(&resource.name) {
                diagnostics.push(Diagnostic::new(
                    codes::E039,
                    format!(
                        "duplicate MCP resource name '{}': extension '{}' conflicts with '{}'",
                        resource.name, ext_name, first_ext
                    ),
                ));
            } else {
                seen_resources.insert(resource.name.clone(), ext_name.to_string());
            }
        }
    }

    // The prompts take the names the commands left (ADR 0291).
    for declaration in declarations {
        for prompt in &declaration.surfaces.prompts {
            diagnostics.extend(routes.add_prompt(declaration, prompt));
        }
    }

    (routes, diagnostics)
}
