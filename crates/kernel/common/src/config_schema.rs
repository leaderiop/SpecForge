//! The JSON Schema of `specforge.json` that ships (`schema/specforge.schema.json`): what `specforge schema --config`
//! types the settings of, and what says which members of the file the host declares, so a snippet shows only those
//! ([`declares`]).

use serde_json::Value;
use std::sync::LazyLock;

/// The shipped JSON Schema of `specforge.json`, as text.
pub const CONFIG_SCHEMA: &str = include_str!("../../../../schema/specforge.schema.json");

static SCHEMA: LazyLock<Value> =
    LazyLock::new(|| serde_json::from_str(CONFIG_SCHEMA).expect("the shipped schema is JSON"));

/// Whether the shipped schema declares the member at `path` of a `specforge.json` (an array item's segment is its
/// index) in the form it is written. `written[i]` is the JSON text written at the first `i` segments of `path`
/// (`written[0]` the whole file, the last the member's own value): every one of them must be of a form the schema
/// gives at that depth (its `type`, `const` or `enum`), so a member under an ancestor written in another form (a
/// `providers` written as an object, whose `"0"` is then no item) is undeclared, and so is everything under it. A
/// member no `properties`, `items` or schema-valued `additionalProperties` reaches is undeclared too; `oneOf` and
/// `$ref` are followed. `settings` is declared only as objects of objects: what an extension's settings hold is its
/// own declaration's to say. A `pattern`, `minLength` or `not` is not checked: they say when a value is well formed,
/// which its reader reports (E069, E067), not whether it may be shown; a value whose shape is a credential is masked
/// whatever its member ([`crate::credential_shape`]).
pub fn declares(path: &[String], written: &[&str]) -> bool {
    if written.len() != path.len() + 1 {
        return false;
    }
    let Ok(values) = written
        .iter()
        .map(|text| crate::written_json::ordinary(text.as_bytes()))
        .collect::<Result<Vec<Value>, _>>()
    else {
        return false;
    };
    let mut nodes: Vec<&Value> = branches(&SCHEMA)
        .into_iter()
        .filter(|node| admits(node, &values[0]))
        .collect();
    for (segment, value) in path.iter().zip(&values[1..]) {
        nodes = nodes
            .into_iter()
            .filter_map(|node| child(node, segment))
            .flat_map(branches)
            .filter(|node| admits(node, value))
            .collect();
    }
    !nodes.is_empty()
}

/// The top-level members whose reader refuses every member it does not declare, at any depth, as an error of its own
/// ([`undeclared`] leaves them to it): `effects` (E109), so a ceiling is never wider than written, and never twice
/// reported.
pub const REFUSED_BY_THEIR_READER: &[&str] = &["effects"];

/// A member of `specforge.json` that an object the schema closes (`additionalProperties: false`) does not declare.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Undeclared {
    /// The member's path from the file's root, its own name last (an array item's segment is its index).
    pub path: Vec<String>,
    /// The names the closed object declares, sorted: what a did-you-mean is chosen from.
    pub known: Vec<&'static str>,
}

/// Every member of `config`, the parsed `specforge.json`, that an object the shipped schema closes does not declare,
/// at every depth, parents before their children: the file itself, `inference`, `checks`, `facts`, a provider, a
/// registry, a check object. An object is judged by the closed forms its value admits ([`declares`]' `type`, `const`
/// and `enum`): of several (a check is `{checker, args}` or `{any_of}`), the first whose required members it writes,
/// else all of them. Nothing is reported under an undeclared member, under a value of a form the schema does not give
/// (its reader reports that), or under [`REFUSED_BY_THEIR_READER`].
pub fn undeclared(config: &Value) -> Vec<Undeclared> {
    let mut found = Vec::new();
    walk(&SCHEMA, config, &mut Vec::new(), &mut found);
    let mut once: Vec<Undeclared> = Vec::with_capacity(found.len());
    for member in found {
        if !once.iter().any(|m| m.path == member.path) {
            once.push(member);
        }
    }
    once
}

fn walk(node: &'static Value, value: &Value, path: &mut Vec<String>, found: &mut Vec<Undeclared>) {
    let mut forms: Vec<&'static Value> = branches(node)
        .into_iter()
        .filter(|form| admits(form, value))
        .collect();
    let children: Vec<(String, &Value)> = match value {
        Value::Object(members) => {
            let closed: Vec<&'static Value> = forms
                .iter()
                .copied()
                .filter(|form| {
                    form.get("additionalProperties") == Some(&Value::Bool(false))
                        && form.get("properties").is_some_and(Value::is_object)
                })
                .collect();
            if !closed.is_empty() {
                let required = |form: &Value| {
                    form.get("required")
                        .and_then(Value::as_array)
                        .into_iter()
                        .flatten()
                        .filter_map(Value::as_str)
                        .all(|name| members.contains_key(name))
                };
                forms = match closed.iter().copied().find(|form| required(form)) {
                    Some(form) => vec![form],
                    None => closed,
                };
                let known: Vec<&'static str> = forms
                    .iter()
                    .filter_map(|form| form.get("properties").and_then(Value::as_object))
                    .flat_map(|properties| properties.keys().map(String::as_str))
                    .fold(Vec::new(), |mut known, name| {
                        if !known.contains(&name) {
                            known.push(name);
                        }
                        known
                    });
                for name in members
                    .keys()
                    .filter(|name| !known.contains(&name.as_str()))
                {
                    let mut at = path.clone();
                    at.push(name.clone());
                    found.push(Undeclared {
                        path: at,
                        known: known.clone(),
                    });
                }
            }
            members
                .iter()
                .filter(|(name, _)| {
                    !(path.is_empty() && REFUSED_BY_THEIR_READER.contains(&name.as_str()))
                })
                .map(|(name, value)| (name.clone(), value))
                .collect()
        }
        Value::Array(items) => items
            .iter()
            .enumerate()
            .map(|(index, item)| (index.to_string(), item))
            .collect(),
        _ => return,
    };
    for (segment, below) in children {
        let nodes: Vec<&'static Value> = forms
            .iter()
            .filter_map(|form| child(form, &segment))
            .collect();
        path.push(segment);
        for node in nodes {
            walk(node, below, path, found);
        }
        path.pop();
    }
}

/// `node` with each `$ref` followed and each `oneOf` spread into its branches.
fn branches(node: &Value) -> Vec<&Value> {
    if let Some(name) = node
        .get("$ref")
        .and_then(Value::as_str)
        .and_then(|r| r.strip_prefix("#/$defs/"))
    {
        return SCHEMA["$defs"].get(name).map(branches).unwrap_or_default();
    }
    match node.get("oneOf").and_then(Value::as_array) {
        Some(options) => options.iter().flat_map(branches).collect(),
        None => vec![node],
    }
}

/// The schema of `segment` under `node`: an array's `items`, else an object's named property, else its
/// `additionalProperties` when that is a schema (`true` and absence declare no member).
fn child<'a>(node: &'a Value, segment: &str) -> Option<&'a Value> {
    if let Some(items) = node.get("items") {
        return segment.parse::<usize>().is_ok().then_some(items);
    }
    node.get("properties")
        .and_then(|properties| properties.get(segment))
        .or_else(|| node.get("additionalProperties").filter(|a| a.is_object()))
}

/// Whether `value` is of the form `node` gives: its `const`, one of its `enum`, of its `type`; any value when it says
/// none of them.
fn admits(node: &Value, value: &Value) -> bool {
    if let Some(constant) = node.get("const") {
        return constant == value;
    }
    if let Some(options) = node.get("enum").and_then(Value::as_array) {
        return options.contains(value);
    }
    let is = |name: &str| match name {
        "object" => value.is_object(),
        "array" => value.is_array(),
        "string" => value.is_string(),
        "boolean" => value.is_boolean(),
        "integer" => value.is_i64() || value.is_u64(),
        "number" => value.is_number(),
        "null" => value.is_null(),
        _ => false,
    };
    match node.get("type") {
        Some(Value::String(name)) => is(name),
        Some(Value::Array(names)) => names.iter().filter_map(Value::as_str).any(is),
        _ => true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Whether `value` is declared at `path` of the smallest document that holds it there: an object for each name,
    /// an array for each index (the items before it `null`).
    fn at(path: &[&str], value: &str) -> bool {
        let owned: Vec<String> = path.iter().map(|s| s.to_string()).collect();
        let mut written = vec![value.to_string()];
        match serde_json::from_str::<Value>(value) {
            Ok(mut node) => {
                for segment in path.iter().rev() {
                    node = match segment.parse::<usize>() {
                        Ok(index) => Value::Array(
                            std::iter::repeat_n(Value::Null, index)
                                .chain([node])
                                .collect(),
                        ),
                        Err(_) => {
                            Value::Object(serde_json::Map::from_iter([(segment.to_string(), node)]))
                        }
                    };
                    written.push(node.to_string());
                }
            }
            Err(_) => written.extend(path.iter().map(|_| "{}".to_string())),
        }
        written.reverse();
        let written: Vec<&str> = written.iter().map(String::as_str).collect();
        declares(&owned, &written)
    }

    #[test]
    fn a_member_the_schema_declares_is_declared_in_its_form() {
        assert!(at(&[], "{}"));
        assert!(at(&["name"], "\"p\""));
        assert!(at(&["extensions"], "[\"@gsd/core\"]"));
        assert!(at(&["extensions", "0"], "\"@gsd/core\""));
        assert!(at(&["providers", "0", "scheme"], "\"gh\""));
        assert!(at(&["providers", "0", "settings"], "{}"));
        assert!(at(&["facts", "retain"], "8"));
        assert!(at(&["effects", "http"], "\"off\""));
        assert!(at(&["effects", "http", "hosts", "0"], "\"a.example\""));
        assert!(at(&["checks", "fields", "spec.version"], "[\"file\"]"));
        assert!(at(&["settings", "@gsd/core"], "{}"));
    }

    #[test]
    fn an_undeclared_member_or_a_value_of_another_form_is_not() {
        // A member nothing declares, at the top or in a provider.
        assert!(!at(&["vault"], "{}"));
        assert!(!at(&["vault", "gh"], "\"x\""));
        assert!(!at(&["providers", "0", "options"], "{}"));
        // A provider's settings are its extension's, passed through: no member of them is declared.
        assert!(!at(&["providers", "0", "settings", "pat"], "\"x\""));
        // `providers` is an array: an object there is no form of it, and nothing under it is declared.
        assert!(!at(&["providers"], "{}"));
        assert!(!at(&["providers", "settings"], "{}"));
        assert!(!at(&["name"], "{\"gh\": \"x\"}"));
        assert!(!at(&["settings"], "\"x\""));
        assert!(!at(&["settings", "@gsd/core"], "\"x\""));
        assert!(!at(&["effects", "http"], "\"on\""));
        assert!(!at(&["name"], "not json"));
        // An index under an ancestor written as an object is no item: what `providers` written as `{"0": ...}`
        // holds is declared nowhere, whoever asks.
        let path: Vec<String> = ["providers", "0", "scheme"].map(String::from).to_vec();
        assert!(!declares(
            &path,
            &[
                r#"{"providers": {"0": {"scheme": "x"}}}"#,
                r#"{"0": {"scheme": "x"}}"#,
                r#"{"scheme": "x"}"#,
                r#""x""#,
            ]
        ));
        assert!(!declares(&path, &[r#""x""#]), "a chain of the wrong length");
    }
}
