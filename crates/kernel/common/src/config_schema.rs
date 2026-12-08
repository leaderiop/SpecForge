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
/// index), and `value`, the JSON text written there, is of a form the schema gives it (its `type`, `const` or
/// `enum`). A member no `properties`, `items` or schema-valued `additionalProperties` reaches is undeclared, and so is
/// everything under it; `oneOf` and `$ref` are followed. `settings` is declared only as objects of objects: what an
/// extension's settings hold is its own declaration's to say.
pub fn declares(path: &[String], value: &str) -> bool {
    let Ok(value) = serde_json::from_str::<Value>(value) else {
        return false;
    };
    let mut nodes = branches(&SCHEMA);
    for segment in path {
        nodes = nodes
            .into_iter()
            .filter_map(|node| child(node, segment))
            .flat_map(branches)
            .collect();
    }
    nodes.into_iter().any(|node| admits(node, &value))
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

    fn at(path: &[&str], value: &str) -> bool {
        let path: Vec<String> = path.iter().map(|s| s.to_string()).collect();
        declares(&path, value)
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
    }
}
