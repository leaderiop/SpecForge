use serde::{Deserialize, Serialize};
use specforge_common::remedy::holds_unprintable;
use specforge_common::remedy::printable;
use specforge_common::{Code, Diagnostic, codes};
use specforge_package::Scope;
use specforge_registry_wire::RegistryRoot;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct RegistryConfig {
    pub alias: String,
    /// The registry's root (an http or https URL without the protocol's `/v1`).
    pub url: RegistryRoot,
    #[serde(default)]
    pub scope_filter: Option<Scope>,
    #[serde(default)]
    pub default_registry: bool,
}

/// The token a request to one registry carries, resolved from where the user keeps it
/// ([`crate::CredentialStore::credential`], or `SPECFORGE_REGISTRY_TOKEN` for a publish). The client
/// sends it as `Authorization: Bearer`; it reads no variable or file itself. `Debug` never shows the
/// token.
#[derive(Clone, PartialEq, Eq)]
pub struct RegistryCredential {
    /// The registry root it was kept for (`RegistryConfig::url`); a client sends it nowhere else.
    pub root: RegistryRoot,
    token: String,
}

impl RegistryCredential {
    pub fn new(root: RegistryRoot, token: impl Into<String>) -> Self {
        Self {
            root,
            token: token.into(),
        }
    }

    /// Whether this credential may go with a request to `registry`: only its own root.
    pub fn is_for(&self, registry: &RegistryConfig) -> bool {
        self.root == registry.url
    }

    /// The raw token, for the `Authorization` header only.
    pub fn token(&self) -> &str {
        &self.token
    }
}

impl std::fmt::Debug for RegistryCredential {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RegistryCredential")
            .field("root", &self.root)
            .field("token", &specforge_common::credential_shape::MASK)
            .finish()
    }
}

/// Parses the `"registries"` array from a JSON config string.
///
/// Returns a tuple of (parsed registries, diagnostics).
/// Produces an I003 info diagnostic when no default registry is configured.
/// Produces a W-level diagnostic for duplicate aliases.
/// An entry that can't be read (its `url` isn't a registry root, its `scope_filter` isn't a scope, its `alias`
/// holds a control character) is E067 and is left out;
/// the caller refuses the configuration (`specforge_ops_registry::configured`).
/// An entry's text is quoted printable in every diagnostic (ADR 0245), a credential it holds redacted (a URL's user
/// information, `https://‹masked›@host`) on the raw text first ([`said`], D-19).
pub fn parse_registries_from_config(config_json: &str) -> (Vec<RegistryConfig>, Vec<Diagnostic>) {
    read_registries(config_json)
}

/// A diagnostic whose message quotes `specforge.json`'s registries, built from the raw text and written through the
/// door ([`printable`]).
fn said(code: Code, message: String) -> Diagnostic {
    Diagnostic::new(code, printable(&message))
}

fn read_registries(config_json: &str) -> (Vec<RegistryConfig>, Vec<Diagnostic>) {
    let mut diagnostics = Vec::new();

    let parsed = match specforge_common::written_json::ordinary(config_json.as_bytes()) {
        Ok(v) => v,
        Err(e) => {
            diagnostics.push(
                said(
                    codes::E067,
                    format!("Failed to parse registry config JSON: {e}"),
                )
                .with_suggestion("Ensure the configuration is valid JSON.".to_string()),
            );
            return (Vec::new(), diagnostics);
        }
    };

    let registries_value = match parsed.get("registries") {
        Some(v) => v,
        None => {
            diagnostics.push(
                said(
                    codes::I003,
                    "No registries configured and no default registry set.".to_string(),
                )
                .with_suggestion("Add a \"registries\" array to your configuration.".to_string()),
            );
            return (Vec::new(), diagnostics);
        }
    };

    let registries_array = match registries_value.as_array() {
        Some(arr) => arr,
        None => {
            diagnostics.push(said(
                codes::E067,
                "\"registries\" must be a JSON array.".to_string(),
            ));
            return (Vec::new(), diagnostics);
        }
    };

    let mut registries = Vec::new();
    let mut seen_aliases = std::collections::HashSet::new();

    for (i, entry) in registries_array.iter().enumerate() {
        match read_entry(entry) {
            Ok(reg) => {
                if !seen_aliases.insert(reg.alias.clone()) {
                    diagnostics.push(
                        said(
                            codes::W140,
                            format!("Duplicate registry alias \"{}\" at index {i}.", reg.alias),
                        )
                        .with_suggestion("Use unique aliases for each registry.".to_string()),
                    );
                }
                registries.push(reg);
            }
            Err(why) => {
                diagnostics.push(said(
                    codes::E067,
                    format!("Failed to parse registry entry at index {i}: {why}"),
                ));
            }
        }
    }

    let has_default = registries.iter().any(|r| r.default_registry);
    if registries.is_empty() || !has_default {
        diagnostics.push(
            said(
                codes::I003,
                if registries.is_empty() {
                    "No registries configured and no default registry set.".to_string()
                } else {
                    "No registry is the default: a package no \"scope_filter\" matches has no registry (R-OPS-001)."
                        .to_string()
                },
            )
            .with_suggestion(
                "Set \"default_registry\": true on one of your registries.".to_string(),
            ),
        );
    }

    (registries, diagnostics)
}

/// One `registries` entry read as [`RegistryConfig`] declares it (`alias` and `url` strings, `scope_filter` a scope or
/// null, `default_registry` true or false; other members ignored), or why it can't be: a sentence that names the
/// member and the type it must have, and quotes the entry's raw text only where its parser says what is wrong with it
/// (a root, a scope, an alias holding a control character). The caller writes it through the door. Serde's own error
/// is never quoted: it writes a string with Rust's `{:?}` escapes, so the `n` of a `\n` before a key would join the
/// key before the door reads it.
fn read_entry(entry: &serde_json::Value) -> Result<RegistryConfig, String> {
    use serde_json::Value;
    let Some(members) = entry.as_object() else {
        return Err(format!("it must be an object, not {}", kind(entry)));
    };
    let text = |member: &str, required: bool| -> Result<Option<&str>, String> {
        match members.get(member) {
            Some(Value::String(text)) => Ok(Some(text)),
            None | Some(Value::Null) if !required => Ok(None),
            None => Err(format!("\"{member}\" is missing: it is a string")),
            Some(other) => Err(format!(
                "\"{member}\" must be a string, not {}",
                kind(other)
            )),
        }
    };
    let alias = text("alias", true)?.unwrap_or_default();
    if holds_unprintable(alias) {
        return Err(format!("its alias '{alias}' holds a control character"));
    }
    let url =
        RegistryRoot::parse(text("url", true)?.unwrap_or_default()).map_err(|e| e.to_string())?;
    let scope_filter = text("scope_filter", false)?
        .map(Scope::parse)
        .transpose()
        .map_err(|e| e.to_string())?;
    let default_registry = match members.get("default_registry") {
        None => false,
        Some(Value::Bool(default)) => *default,
        Some(other) => {
            return Err(format!(
                "\"default_registry\" must be true or false, not {}",
                kind(other)
            ));
        }
    };
    Ok(RegistryConfig {
        alias: alias.to_string(),
        url,
        scope_filter,
        default_registry,
    })
}

/// What a JSON value is, as a sentence names it.
pub(crate) fn kind(value: &serde_json::Value) -> &'static str {
    use serde_json::Value;
    match value {
        Value::Null => "null",
        Value::Bool(_) => "true or false",
        Value::Number(_) => "a number",
        Value::String(_) => "a string",
        Value::Array(_) => "an array",
        Value::Object(_) => "an object",
    }
}
