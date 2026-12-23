//! `specforge settings` and its MCP tool: each loaded extension's settings as the project resolves them (ADR
//! 0288): the value, where it came from, the default, the codes it gates, and each secret's status. Read from the
//! view's environment, never `specforge.json` again.

use crate::view::ProjectView;
use serde::Serialize;
use serde_json::Value;
use specforge_common::credential_shape::redacted_value;
use specforge_common::remedy::Data;
use specforge_common::remedy::Values;
use specforge_common::remedy::printable;
use specforge_common::shape::Shape;
use specforge_common::{DiagnosticList, Severity};
use specforge_project::SettingOrigin;
use specforge_protocol_types::Family;

/// One setting (one key of a family) as both surfaces print it (`McpSettingRow`).
#[derive(Debug, Clone, PartialEq, Serialize, Shape)]
pub struct SettingRow {
    /// The setting's name, a family's key as written (`models.planning`).
    pub name: Data<String>,
    /// The field type, as the declaration spells it.
    pub field_type: Data<String>,
    /// The effective value, a credential's shape masked (`credential_shape::redacted_value`): every surface lists the
    /// same masked text; absent: unset.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value: Option<Value>,
    /// `explicit`, `preset`, `default` or `unset`.
    pub origin: String,
    /// For a preset, the setting and value that selected it (`profile = strict`), masked as `value` is.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub preset: Option<Data<String>>,
    /// The declared default, masked as `value` is.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub default: Option<Value>,
    /// The codes, as they print, this bool setting gates while it is false.
    pub gates: Vec<Data<String>>,
    /// The codes, as they print, this bool setting gates while it is true (ADR 0305).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub gates_when_on: Vec<Data<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}

/// One declared secret: whether its environment variable is set, never its value (`McpSecretRow`).
#[derive(Debug, Clone, PartialEq, Serialize, Shape)]
pub struct SecretRow {
    pub name: Data<String>,
    pub env: Data<String>,
    pub set: bool,
}

/// One extension's settings and secrets (`McpExtensionSettings`).
#[derive(Debug, Clone, PartialEq, Serialize, Shape)]
pub struct ExtensionSettingsRow {
    pub extension: Data<String>,
    pub settings: Vec<SettingRow>,
    pub secrets: Vec<SecretRow>,
}

/// A code a preset raises, and the level it is raised to (`McpRaisedCode`).
#[derive(Debug, Clone, PartialEq, Serialize, Shape)]
pub struct RaisedRow {
    pub code: Data<String>,
    pub severity: Data<String>,
}

/// What `specforge settings --format json` and `specforge.settings` print (`McpSettingsResult`).
#[derive(Debug, Clone, PartialEq, Serialize, Shape)]
pub struct SettingsDocument {
    /// The extensions that declare a setting or a secret, by name.
    pub extensions: Vec<ExtensionSettingsRow>,
    pub count: usize,
    /// The codes reported by no source now, as they print.
    pub gated: Vec<Data<String>>,
    /// The codes the selected presets raise.
    pub raised: Vec<RaisedRow>,
    /// The E086, E087 and W166 `specforge.json` produced.
    pub diagnostics: DiagnosticList,
}

fn origin(origin: &SettingOrigin) -> (&'static str, Option<String>) {
    match origin {
        SettingOrigin::Explicit => ("explicit", None),
        SettingOrigin::Preset { source, value } => {
            ("preset", Some(format!("{source} = {}", printable(value))))
        }
        SettingOrigin::Default => ("default", None),
        SettingOrigin::Unset => ("unset", None),
    }
}

/// The view's settings: those with a value, or every declared one with `all`; `extension` names the one to
/// list. A secret is listed whenever its extension is.
pub fn settings(view: &ProjectView, all: bool, extension: Option<&str>) -> SettingsDocument {
    let resolved = view.env().settings();
    let mut extensions = Vec::new();
    for (name, declared) in view.registries().settings().iter() {
        if extension.is_some_and(|only| only != name) {
            continue;
        }
        let values = resolved.of(name);
        let mut rows = Vec::new();
        for item in &declared.settings {
            let descriptor = &item.descriptor;
            let described = |key: &str, value: Option<Value>, origin_of: &SettingOrigin| {
                let (origin, preset) = origin(origin_of);
                SettingRow {
                    name: specforge_common::remedy::Data(key.to_string()),
                    field_type: specforge_common::remedy::Data(descriptor.field_type.clone()),
                    value: value.as_ref().map(redacted_value),
                    origin: origin.to_string(),
                    preset: preset.map(Data),
                    default: descriptor
                        .declared_default()
                        .map(|d| redacted_value(d.exact())),
                    gates: descriptor
                        .gates
                        .iter()
                        .map(|code| specforge_diagnostics::qualify(name, code))
                        .map(Data)
                        .collect(),
                    gates_when_on: descriptor
                        .gates_when_on
                        .iter()
                        .map(|code| specforge_diagnostics::qualify(name, code))
                        .map(Data)
                        .collect(),
                    description: descriptor.description.clone(),
                }
            };
            if Family::is_family(&descriptor.name) {
                let keys: Vec<_> = values
                    .into_iter()
                    .flat_map(|v| v.family(&descriptor.name))
                    .collect();
                for (key, setting) in &keys {
                    rows.push(described(key, setting.value.clone(), &setting.origin));
                }
                if keys.is_empty() && all {
                    rows.push(described(&descriptor.name, None, &SettingOrigin::Unset));
                }
            } else if let Some(setting) = values
                .and_then(|v| v.get(&descriptor.name))
                .filter(|s| all || s.value.is_some())
            {
                rows.push(described(
                    &descriptor.name,
                    setting.value.clone(),
                    &setting.origin,
                ));
            }
        }
        let secrets: Vec<SecretRow> = declared
            .secrets
            .iter()
            .map(|s| SecretRow {
                name: specforge_common::remedy::Data(s.name.clone()),
                env: specforge_common::remedy::Data(s.env.clone()),
                set: specforge_wasm::ExtensionSettings::secret_is_set(&s.env),
            })
            .collect();
        if !rows.is_empty() || !secrets.is_empty() {
            extensions.push(ExtensionSettingsRow {
                extension: specforge_common::remedy::Data(name.to_string()),
                settings: rows,
                secrets,
            });
        }
    }
    let level = |severity: Severity| match severity {
        Severity::Error => "error",
        Severity::Warning => "warning",
        Severity::Info => "info",
    };
    SettingsDocument {
        count: extensions.iter().map(|e| e.settings.len()).sum(),
        extensions,
        gated: resolved.gated().iter().cloned().map(Data).collect(),
        raised: resolved
            .raises()
            .iter()
            .map(|(code, severity)| RaisedRow {
                code: specforge_common::remedy::Data(code.to_string()),
                severity: specforge_common::remedy::Data(level(severity).to_string()),
            })
            .collect(),
        diagnostics: DiagnosticList::new(
            view.env().settings_diagnostics().to_vec(),
            view.registries().codes(),
        ),
    }
}
