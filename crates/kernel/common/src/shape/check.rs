//! Where a value breaks a JSON Schema document, for the keywords [`super`] writes.

use serde_json::Value;

use crate::written_json::Json;

/// Where `value` breaks `document`, one message per violation, each naming
/// its path (`$.format`, `$.paths[0]`). Empty when it conforms. `document` is
/// the root a `$ref` resolves against: a same-document JSON Pointer
/// (`#/$defs/Diagnostic`, `#/definitions/X`, `#`) is followed; any other
/// reference (a URI) is never fetched and is a violation, as is one naming
/// nothing or a chain of references that never reaches a schema.
pub fn violations(document: &Value, value: &Value) -> Vec<String> {
    written_violations(document, &value.clone().into())
}

/// [`violations`] of a JSON text as it was read, which no copy is made of: what another program answered may be as
/// large as its limits let it, and a map of its every object is many times larger.
pub fn written_violations(document: &Value, value: &Json) -> Vec<String> {
    let mut found = Vec::new();
    check(document, value, "$", document, 0, &mut found);
    found
}

/// The most references followed at one value before the chain is circular.
const MAX_HOPS: u8 = 32;

fn check(
    schema: &Value,
    value: &Json,
    path: &str,
    root: &Value,
    hops: u8,
    found: &mut Vec<String>,
) {
    if let Some(Value::String(reference)) = schema.get("$ref") {
        match reference
            .strip_prefix('#')
            .and_then(|pointer| root.pointer(pointer))
        {
            _ if hops >= MAX_HOPS => found.push(format!("{path}: circular $ref {reference}")),
            Some(target) => check(target, value, path, root, hops + 1, found),
            None => found.push(format!("{path}: unresolvable $ref {reference}")),
        }
    }
    let types: Vec<&str> = match schema.get("type") {
        Some(Value::String(name)) => vec![name.as_str()],
        Some(Value::Array(names)) => names.iter().filter_map(Value::as_str).collect(),
        _ => Vec::new(),
    };
    if !types.is_empty() && !types.iter().any(|name| is_a(name, value)) {
        found.push(format!(
            "{path}: expected {}, got {}",
            types.join(" or "),
            type_name(value)
        ));
        return;
    }
    for (keyword, exactly_one) in [("oneOf", true), ("anyOf", false)] {
        let Some(Value::Array(branches)) = schema.get(keyword) else {
            continue;
        };
        let matching = branches
            .iter()
            .filter(|branch| {
                let mut branch_found = Vec::new();
                check(branch, value, path, root, hops, &mut branch_found);
                branch_found.is_empty()
            })
            .count();
        let conforms = if exactly_one {
            matching == 1
        } else {
            matching > 0
        };
        if !conforms {
            found.push(format!(
                "{path}: matches {matching} of the {} {keyword} schemas",
                branches.len()
            ));
        }
    }
    if let Some(Value::Array(allowed)) = schema.get("enum")
        && !allowed.iter().any(|one| value.is(one))
    {
        found.push(format!(
            "{path}: {} is not one of {}",
            value.to_value(),
            Value::from(allowed.clone())
        ));
    }
    if let (Json::Array(items), Some(Value::Bool(true))) = (value, schema.get("uniqueItems"))
        && items.iter().enumerate().any(|(i, item)| {
            let item = item.to_value();
            items[..i].iter().any(|earlier| earlier.is(&item))
        })
    {
        found.push(format!("{path}: items are not unique"));
    }
    if let Json::Object(object) = value {
        for name in schema["required"].as_array().into_iter().flatten() {
            if let Some(name) = name.as_str()
                && object.get(name).is_none()
            {
                found.push(format!("{path}: missing required {name}"));
            }
        }
        let properties = schema["properties"].as_object();
        if let Some(properties) = properties {
            for (name, property) in properties {
                if let Some(member) = object.get(name) {
                    check(property, member, &format!("{path}.{name}"), root, 0, found);
                }
            }
        }
        // A key `properties` does not list: refused when the object is
        // closed, checked against the value schema when it is a map.
        match schema.get("additionalProperties") {
            Some(Value::Bool(false)) => {
                for (name, _) in object.iter() {
                    if !properties.is_some_and(|properties| properties.contains_key(name)) {
                        found.push(format!("{path}.{name}: undeclared key"));
                    }
                }
            }
            Some(values @ Value::Object(_)) => {
                for (name, member) in object.iter() {
                    if !properties.is_some_and(|properties| properties.contains_key(name)) {
                        check(values, member, &format!("{path}.{name}"), root, 0, found);
                    }
                }
            }
            _ => {}
        }
    }
    for (keyword, below) in [("minimum", true), ("maximum", false)] {
        if let (Some(bound), Some(number)) =
            (schema.get(keyword).and_then(Value::as_f64), value.number())
            && let Some(number) = number.as_f64()
            && (number < bound) == below
            && number != bound
        {
            let side = if below { "below" } else { "above" };
            let value = value.to_value();
            found.push(format!("{path}: {value} is {side} the {keyword} {bound}"));
        }
    }
    if let (Json::Array(items), Some(item)) = (value, schema.get("items")) {
        for (i, element) in items.iter().enumerate() {
            check(item, element, &format!("{path}[{i}]"), root, 0, found);
        }
    }
}

/// The keywords [`violations`] checks, and the annotations it ignores by
/// design (they describe, never constrain).
const CHECKED_KEYWORDS: [&str; 13] = [
    "type",
    "enum",
    "properties",
    "required",
    "additionalProperties",
    "items",
    "oneOf",
    "anyOf",
    "minimum",
    "maximum",
    "uniqueItems",
    "$ref",
    "$defs",
];
const ANNOTATIONS: [&str; 6] = [
    "$schema",
    "$id",
    "title",
    "description",
    "examples",
    "format",
];

/// Every keyword of `document`, with its JSON Pointer, that [`violations`]
/// neither checks nor treats as an annotation: what a document held to this
/// checker must not use. Walks `properties` and `$defs` as maps of schemas,
/// `items` and `additionalProperties` as schemas, `oneOf`/`anyOf` as arrays
/// of schemas; `enum`, `required` and `examples` hold values. Checked:
/// `type`, `enum`, `properties`, `required`, `additionalProperties`,
/// `items`, `oneOf`, `anyOf`, `minimum`, `maximum`, `uniqueItems`, `$ref`, `$defs`; annotations:
/// `$schema`, `$id`, `title`, `description`, `examples`, `format`.
pub fn unchecked_keywords(document: &Value) -> Vec<String> {
    let mut found = Vec::new();
    walk_keywords(document, "", &mut found);
    found
}

fn walk_keywords(schema: &Value, pointer: &str, found: &mut Vec<String>) {
    let Value::Object(object) = schema else {
        return;
    };
    let escape = |name: &str| name.replace('~', "~0").replace('/', "~1");
    for (keyword, value) in object {
        let at = format!("{pointer}/{}", escape(keyword));
        match keyword.as_str() {
            "properties" | "$defs" => {
                for (name, sub) in value.as_object().into_iter().flatten() {
                    walk_keywords(sub, &format!("{at}/{}", escape(name)), found);
                }
            }
            "items" | "additionalProperties" => walk_keywords(value, &at, found),
            "oneOf" | "anyOf" => {
                for (i, sub) in value.as_array().into_iter().flatten().enumerate() {
                    walk_keywords(sub, &format!("{at}/{i}"), found);
                }
            }
            keyword if CHECKED_KEYWORDS.contains(&keyword) || ANNOTATIONS.contains(&keyword) => {}
            _ => found.push(at),
        }
    }
}

/// Whether `value` is of the JSON Schema type `name`; a name the subset
/// does not know accepts anything.
fn is_a(name: &str, value: &Json) -> bool {
    match name {
        "number" => matches!(value, Json::Number(_)),
        "string" | "integer" | "boolean" | "object" | "array" | "null" => type_name(value) == name,
        _ => true,
    }
}

fn type_name(value: &Json) -> &'static str {
    match value {
        Json::Null => "null",
        Json::Bool(_) => "boolean",
        Json::Number(_) if value.number().is_some_and(|n| n.is_f64()) => "number",
        Json::Number(_) => "integer",
        Json::String(_) => "string",
        Json::Array(_) => "array",
        Json::Object(_) => "object",
    }
}

#[cfg(test)]
mod tests {
    use super::violations;
    use serde_json::json;

    #[test]
    fn a_ref_is_resolved_within_the_document() {
        let schema = json!({"$defs": {"A": {"type": "string"}}, "$ref": "#/$defs/A"});
        assert_eq!(
            violations(&schema, &json!(1)),
            ["$: expected string, got integer"]
        );
        assert!(violations(&schema, &json!("x")).is_empty());
    }

    #[test]
    fn a_nested_ref_and_its_siblings_are_checked() {
        let schema = json!({
            "$defs": {
                "A": {"type": "object", "properties": {"b": {"$ref": "#/$defs/B"}}, "additionalProperties": false},
                "B": {"type": "string"}
            },
            "$ref": "#/$defs/A"
        });
        assert_eq!(
            violations(&schema, &json!({"b": 1})),
            ["$.b: expected string, got integer"]
        );
        assert_eq!(
            violations(&schema, &json!({"c": 1})),
            ["$.c: undeclared key"]
        );
        let sibling =
            json!({"$defs": {"A": {"type": "object"}}, "$ref": "#/$defs/A", "required": ["x"]});
        assert_eq!(violations(&sibling, &json!({})), ["$: missing required x"]);
    }

    #[test]
    fn an_unresolvable_ref_is_a_violation() {
        let schema = json!({"$ref": "#/$defs/Nope"});
        assert_eq!(
            violations(&schema, &json!(1)),
            ["$: unresolvable $ref #/$defs/Nope"]
        );
    }

    #[test]
    fn an_external_ref_is_never_fetched() {
        let schema = json!({"$ref": "https://example.com/s.json"});
        assert_eq!(
            violations(&schema, &json!(1)),
            ["$: unresolvable $ref https://example.com/s.json"]
        );
    }

    #[test]
    fn a_circular_ref_is_a_violation() {
        let schema = json!({"$defs": {"A": {"$ref": "#/$defs/A"}}, "$ref": "#/$defs/A"});
        let found = violations(&schema, &json!(1));
        assert_eq!(found.len(), 1);
        assert!(found[0].contains("circular $ref"), "{found:?}");
    }

    #[test]
    fn draft_07_definitions_resolve() {
        let schema = json!({"definitions": {"X": {"type": "string"}}, "$ref": "#/definitions/X"});
        assert_eq!(
            violations(&schema, &json!(1)),
            ["$: expected string, got integer"]
        );
        let root = json!({"type": "object", "properties": {"a": {"$ref": "#"}}, "additionalProperties": false});
        assert!(violations(&root, &json!({"a": {"a": {}}})).is_empty());
    }

    #[test]
    fn one_of_needs_exactly_one_branch_and_any_of_at_least_one() {
        let branch = |key: &str| json!({"type": "object", "required": [key]});
        let one_of = json!({"type": "object", "oneOf": [branch("a"), branch("b")]});
        assert!(violations(&one_of, &json!({"a": 1})).is_empty());
        assert_eq!(
            violations(&one_of, &json!({"c": 1})),
            ["$: matches 0 of the 2 oneOf schemas"]
        );
        assert_eq!(
            violations(&one_of, &json!({"a": 1, "b": 2})),
            ["$: matches 2 of the 2 oneOf schemas"]
        );
        let any_of = json!({"anyOf": [branch("a"), branch("b")]});
        assert!(violations(&any_of, &json!({"a": 1, "b": 2})).is_empty());
        assert_eq!(
            violations(&any_of, &json!({})),
            ["$: matches 0 of the 2 anyOf schemas"]
        );
    }
}
