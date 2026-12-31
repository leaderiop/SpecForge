//! `specforge.json` as the editor shows it (ADR 0288): its `settings` completed, hovered and checked as they are
//! typed. Everything is read from the unsaved buffer against what the loaded extensions declare, with the same
//! resolution the environment runs on the saved file ([`ResolvedSettings::resolve`]); a save reloads the
//! environment, and the buffer is checked again against it. The file is never compiled as a source.

use serde_json::Value;
use specforge_common::credential_shape::redacted_value;
use specforge_common::json_span;
use specforge_common::remedy::{Values, printable};
use specforge_project::{ResolvedSettings, SettingOrigin};
use specforge_protocol_types::Family;
use tower_lsp::lsp_types::{
    CompletionItem, CompletionItemKind, CompletionResponse, Diagnostic, Documentation, Hover,
    HoverContents, MarkupContent, MarkupKind, Position, Range, Url,
};

use crate::{LspState, display};

/// The served project's own `specforge.json`.
pub fn config_path(state: &LspState) -> std::path::PathBuf {
    state.environment().root().join("specforge.json")
}

/// Whether `uri` names the served project's own `specforge.json`. A nested project's file of the same name is a
/// source of nothing here: it is not this project's config and its extensions are not this project's.
pub fn is_config(state: &LspState, uri: &Url) -> bool {
    let (path, own) = (crate::uri::path_of(uri), config_path(state));
    path == own || matches!((path.canonicalize(), own.canonicalize()), (Ok(a), Ok(b)) if a == b)
}

/// Whether `diagnostic` is a finding about `specforge.json` as typed: a member nothing reads (W204) or a settings
/// finding, published by [`diagnostics`] at its key in the file, the one publisher, never with the project's
/// diagnostics (which cannot place a span in that file).
pub fn is_finding(diagnostic: &specforge_common::Diagnostic) -> bool {
    use specforge_common::codes;
    [codes::W204, codes::E086, codes::E087, codes::W166]
        .iter()
        .any(|code| diagnostic.is(*code))
        && diagnostic
            .span
            .as_ref()
            .is_some_and(|s| s.file.as_str() == "specforge.json")
}

fn resolve(state: &LspState, text: &str) -> (ResolvedSettings, Vec<specforge_common::Diagnostic>) {
    ResolvedSettings::resolve(
        Some(text),
        state.registries().settings(),
        state.environment().enabled(),
    )
}

/// The W204, E086, E087 and W166 `specforge.json` has now, as the client receives them: of the open buffer, else of
/// the file on disk. W204 is the reader's own ([`specforge_common::unread_members`]), as the project's load reports
/// it.
pub fn diagnostics(state: &LspState, uri: &Url) -> Vec<Diagnostic> {
    let text = match state.document(uri) {
        Some(document) => document.text().to_string(),
        None => match std::fs::read_to_string(crate::uri::path_of(uri)) {
            Ok(text) => text,
            Err(_) => return Vec::new(),
        },
    };
    let lines = crate::LineIndex::new(&text);
    let codes = state.registries().codes();
    let unread = specforge_common::written_json::ordinary(text.as_bytes())
        .map(|config| specforge_common::unread_members(&text, &config))
        .unwrap_or_default();
    unread
        .iter()
        .chain(&resolve(state, &text).1)
        .map(|found| {
            crate::publish::diagnostic_to_lsp(found, codes, |span| Some(lines.range(span)))
        })
        .collect()
}

/// The word a type's value is started from: its default, else a placeholder of its type.
fn starter(descriptor: &specforge_protocol_types::SettingDescriptor) -> Value {
    if let Some(default) = descriptor.declared_default() {
        return default.into_exact();
    }
    match descriptor.field_type.as_str() {
        "bool" => Value::Bool(false),
        "integer" => Value::from(
            descriptor
                .minimum
                .as_ref()
                .and_then(serde_json::Number::as_i64)
                .unwrap_or(0),
        ),
        "number" => Value::Number(descriptor.minimum.clone().unwrap_or_else(|| 0.into())),
        "enum" => (descriptor.allowed().into_iter().next())
            .map_or(Value::from(""), |v| Value::from(v.into_exact())),
        "string_list" | "enum_list" | "block_list" => Value::Array(Vec::new()),
        "block" => Value::Object(Default::default()),
        _ => Value::from(""),
    }
}

/// `value` as `specforge.json` holds it: JSON, each control and bidirectional character an escape (D-35(7)).
fn json(value: &Value) -> String {
    let text = specforge_common::remedy::json_document(value, false);
    text.expect("a JSON value serializes").into()
}

/// Every key a family can be written as, when each `*` lists its keys; none when one takes any segment.
fn closed_keys(descriptor: &specforge_protocol_types::SettingDescriptor) -> Vec<String> {
    let mut keys = vec![String::new()];
    let mut star = 0;
    for (n, segment) in descriptor.name.split('.').enumerate() {
        let options: Vec<String> = if segment == "*" {
            let Some(listed) = descriptor.keys.get(star).filter(|k| !k.is_empty()) else {
                return Vec::new();
            };
            star += 1;
            listed.clone()
        } else {
            vec![segment.to_string()]
        };
        keys = keys
            .iter()
            .flat_map(|prefix| {
                options.iter().map(move |option| {
                    if n == 0 {
                        option.clone()
                    } else {
                        format!("{prefix}.{option}")
                    }
                })
            })
            .collect();
    }
    keys
}

/// An item shown as `label` and written as `insert`, or as the label is: said either way, since an editor given no text
/// writes the label it is shown, which the answer's door masks and escapes.
fn item(
    label: String,
    kind: CompletionItemKind,
    detail: Option<String>,
    documentation: Option<String>,
    insert: Option<String>,
) -> CompletionItem {
    CompletionItem {
        insert_text: Some(insert.unwrap_or_else(|| label.clone())),
        label,
        kind: Some(kind),
        detail,
        documentation: documentation.map(Documentation::String),
        ..CompletionItem::default()
    }
}

/// What the cursor at `position` of the open buffer `uri` can write: the extensions with settings under
/// `settings`; under an extension the settings not yet written (each with its default) and a family's closed keys;
/// at a value its enum words or `true` and `false`.
pub fn completion(state: &LspState, uri: &Url, position: Position) -> Option<CompletionResponse> {
    let document = state.document(uri)?;
    let offset = document.index().offset(position)?;
    let text = document.text();
    let index = json_span::index(text);
    let at = index.path_at(offset)?;
    let registry = state.registries().settings();
    let path: Vec<&str> = at.path.iter().map(String::as_str).collect();
    let mut items = Vec::new();
    match path.as_slice() {
        ["settings"] => {
            for (name, declared) in registry.iter() {
                if !declared.settings.is_empty() {
                    items.push(item(
                        format!("\"{name}\""),
                        CompletionItemKind::MODULE,
                        Some("extension".into()),
                        None,
                        Some(format!("\"{name}\": {{}}")),
                    ));
                }
            }
        }
        ["settings", extension] | ["settings", extension, _]
            if at.key.as_ref().is_some_and(|k| k.contains(&offset)) || path.len() == 2 =>
        {
            let declared = registry.of(extension)?;
            let written: Vec<&str> = index
                .children(&["settings", extension])
                .iter()
                .filter_map(|c| c.path.last().map(String::as_str))
                .collect();
            for setting in &declared.settings {
                let descriptor = &setting.descriptor;
                let keys = if Family::is_family(&descriptor.name) {
                    closed_keys(descriptor)
                } else {
                    vec![descriptor.name.clone()]
                };
                for key in keys {
                    if written.contains(&key.as_str()) {
                        continue;
                    }
                    let value = json(&starter(descriptor));
                    items.push(item(
                        key.clone(),
                        CompletionItemKind::PROPERTY,
                        Some(descriptor.field_type.clone()),
                        descriptor.description.clone(),
                        Some(format!("\"{key}\": {value}")),
                    ));
                }
            }
        }
        ["settings", extension, name] => {
            let setting = registry.of(extension)?.find(name)?;
            let descriptor = &setting.descriptor;
            match descriptor.field_type.as_str() {
                "bool" => {
                    for word in ["true", "false"] {
                        items.push(item(
                            word.into(),
                            CompletionItemKind::VALUE,
                            Some("bool".into()),
                            None,
                            None,
                        ));
                    }
                }
                "enum" => {
                    for word in descriptor.allowed() {
                        items.push(item(
                            json(&Value::from(word.into_exact())),
                            CompletionItemKind::ENUM_MEMBER,
                            Some("enum".into()),
                            None,
                            None,
                        ));
                    }
                }
                _ => {}
            }
        }
        _ => {}
    }
    Some(CompletionResponse::Array(items))
}

/// The setting under the cursor of the open buffer `uri`: its type, effective value and where it came from, its
/// default, and the codes it gates with whether they are reported now.
pub fn hover(state: &LspState, uri: &Url, position: Position) -> Option<Hover> {
    let document = state.document(uri)?;
    let offset = document.index().offset(position)?;
    let text = document.text();
    let located = json_span::path_at(text, offset)?;
    let key = located.key.as_ref()?;
    if !key.contains(&offset) && !(key.start..=key.end).contains(&offset) {
        return None;
    }
    let (resolved, _) = resolve(state, text);
    let path: Vec<&str> = located.path.iter().map(String::as_str).collect();
    let body = match path.as_slice() {
        ["settings", extension, name] => {
            let declared = state.registries().settings().of(extension)?.find(name)?;
            let setting = resolved.of(extension)?.get(name)?;
            // Every text it quotes is held in its markup: a value in a code span, a name and a guest's description
            // as markdown text (`crate::display`).
            let mut lines = vec![format!(
                "**{}** {}",
                display::text(name),
                display::code(&declared.descriptor.field_type)
            )];
            if let Some(description) = &declared.descriptor.description {
                lines.push(display::prose(description));
            }
            // A value echoed in a hover is masked as the settings listing masks it (`redacted_value`).
            let value = setting.value.as_ref().map_or_else(
                || "unset".to_string(),
                |value| redacted_value(value).to_string(),
            );
            let origin = match &setting.origin {
                SettingOrigin::Explicit => "written in specforge.json".to_string(),
                SettingOrigin::Preset { source, value } => {
                    format!(
                        "preset by {} = {}",
                        display::text(source),
                        display::code_of(printable(value))
                    )
                }
                SettingOrigin::Default => "the default".to_string(),
                SettingOrigin::Unset => "nothing sets it".to_string(),
            };
            lines.push(format!("value: {} ({origin})", display::code(&value)));
            if let Some(default) = declared.descriptor.declared_default() {
                lines.push(format!(
                    "default: {}",
                    display::code(&redacted_value(default.exact()).to_string())
                ));
            }
            let descriptor = &declared.descriptor;
            for (code, when) in descriptor.gates.iter().map(|c| (c, "gates")).chain(
                descriptor
                    .gates_when_on
                    .iter()
                    .map(|c| (c, "gates while on")),
            ) {
                let qualified = specforge_diagnostics::qualify(extension, code);
                let state = if resolved.gated().contains(&qualified) {
                    "not reported now"
                } else {
                    "reported"
                };
                lines.push(format!("{when} {}: {state}", display::code(&qualified)));
            }
            lines.join("\n\n")
        }
        ["settings", extension] => {
            let declared = state.registries().settings().of(extension)?;
            format!(
                "**{}**: {} setting(s), {} secret(s)",
                display::text(extension),
                declared.settings.len(),
                declared.secrets.len()
            )
        }
        _ => return None,
    };
    let range = Range::new(
        document.index().position(key.start),
        document.index().position(key.end),
    );
    Some(Hover {
        contents: HoverContents::Markup(MarkupContent {
            kind: MarkupKind::Markdown,
            value: body,
        }),
        range: Some(range),
    })
}
