//! A JSON Schema an extension declares, as a list shows it to a model (D-34(6)). The host checks a call by the schema as
//! it was declared; what is shown of it is read by position, never by what a member is called at some depth:
//!
//! - what names a property is exact, for a call to name it: a key of `properties` and its like, an item of `required`
//!   and `dependentRequired`, every value `propertyNames` allows, a reference into the document (`#…`) and the anchor it
//!   finds. A reference to another document is a URL no one follows, so it is prose (D-35(11));
//! - a value it allows or fills (`enum`, `const`, `default`, `examples`) is a value, its keys included, and goes through
//!   the display door. Two values the door writes alike are numbered as a map's keys are ([`super::model::keys`]), each
//!   by one name wherever the schema holds it: an `enum` keeps as many members as it had, and a default is one of them.
//!   A value shown so cannot be sent, and the refusal says so (D-35(12), [`crate::credential_shape::not_sent`]);
//! - anything else (a description, a keyword this list does not know) is prose, through the display door.

use std::borrow::Cow;
use std::collections::{HashMap, HashSet};

use serde_json::{Map, Value};

use super::model::keys::{Keys, named};
use super::{hold_printable, printable};

/// `schema` as a list shows it.
pub fn shown_schema(schema: &Value) -> Value {
    let mut values = Vec::new();
    collect(schema, &mut values);
    let mut seen = HashSet::new();
    values.retain(|text| seen.insert(*text));
    let keys: Keys = values.iter().map(|text| Some(shown(text))).collect();
    let shown = Shown {
        values: values.into_iter().zip(named(keys)).collect(),
    };
    shown.schema(schema, false)
}

/// `text` as it is, and as the display door writes it.
fn shown(text: &str) -> (String, String) {
    (text.to_string(), printable(text).into())
}

/// What a keyword's member is.
enum Member {
    /// A schema, or a list of them.
    Schema,
    /// A schema of property names.
    Names,
    /// Schemas by the property (or the definition) that each is for.
    ByName,
    /// Names of properties, or a reference into the document: exact.
    Named,
    Value,
    Prose,
}

fn member(keyword: &str, held: &Value) -> Member {
    match keyword {
        "$ref" | "$dynamicRef" | "$recursiveRef"
            if !held
                .as_str()
                .is_some_and(|reference| reference.starts_with('#')) =>
        {
            Member::Prose
        }
        "properties" | "patternProperties" | "$defs" | "definitions" | "dependentSchemas"
        | "dependencies" => Member::ByName,
        "propertyNames" => Member::Names,
        "required" | "dependentRequired" | "$ref" | "$dynamicRef" | "$recursiveRef" | "$anchor"
        | "$dynamicAnchor" => Member::Named,
        "enum" | "const" | "default" | "examples" => Member::Value,
        "items"
        | "prefixItems"
        | "additionalItems"
        | "additionalProperties"
        | "unevaluatedItems"
        | "unevaluatedProperties"
        | "contains"
        | "contentSchema"
        | "allOf"
        | "anyOf"
        | "oneOf"
        | "not"
        | "if"
        | "then"
        | "else" => Member::Schema,
        _ => Member::Prose,
    }
}

/// Each text of `schema` that [`shown_schema`] shows exact, for a call to use it: the name of a property or a
/// definition, a reference. A loader admits none that holds a control character.
pub fn schema_names(schema: &Value) -> Vec<&str> {
    let mut found = Vec::new();
    collect_names(schema, false, &mut found);
    found
}

/// `names` when what `schema` allows is a property's name.
fn collect_names<'s>(schema: &'s Value, names: bool, found: &mut Vec<&'s str>) {
    fn texts<'s>(held: &'s Value, found: &mut Vec<&'s str>) {
        match held {
            Value::String(text) => found.push(text),
            Value::Array(items) => items.iter().for_each(|item| texts(item, found)),
            Value::Object(lists) => lists.iter().for_each(|(name, held)| {
                found.push(name);
                texts(held, found);
            }),
            Value::Null | Value::Bool(_) | Value::Number(_) => {}
        }
    }
    match schema {
        Value::Array(schemas) => {
            (schemas.iter()).for_each(|schema| collect_names(schema, names, found));
        }
        Value::Object(members) => {
            for (keyword, held) in members {
                match (member(keyword, held), held) {
                    (Member::Named, held) => texts(held, found),
                    (Member::Value, held) if names => texts(held, found),
                    (Member::Prose, held) if names && keyword == "pattern" => texts(held, found),
                    (Member::Schema, held) => collect_names(held, names, found),
                    (Member::Names, held) => collect_names(held, true, found),
                    (Member::ByName, Value::Object(schemas)) => {
                        for (name, held) in schemas {
                            found.push(name);
                            match held {
                                Value::Array(_) => texts(held, found),
                                held => collect_names(held, false, found),
                            }
                        }
                    }
                    (Member::ByName | Member::Value | Member::Prose, _) => {}
                }
            }
        }
        Value::Null | Value::Bool(_) | Value::Number(_) | Value::String(_) => {}
    }
}

/// Each string that is a value of `schema`, the ones an object's `enum` lists before its others.
fn collect<'s>(schema: &'s Value, found: &mut Vec<&'s str>) {
    fn strings<'s>(value: &'s Value, found: &mut Vec<&'s str>) {
        match value {
            Value::String(text) => found.push(text),
            Value::Array(items) => items.iter().for_each(|item| strings(item, found)),
            Value::Object(members) => members.values().for_each(|item| strings(item, found)),
            Value::Null | Value::Bool(_) | Value::Number(_) => {}
        }
    }
    match schema {
        Value::Array(schemas) => schemas.iter().for_each(|schema| collect(schema, found)),
        Value::Object(members) => {
            if let Some(listed) = members.get("enum") {
                strings(listed, found);
            }
            for (keyword, held) in members {
                match (member(keyword, held), held) {
                    (Member::Value, held) => strings(held, found),
                    (Member::Schema, held) => collect(held, found),
                    (Member::ByName, Value::Object(schemas)) => {
                        schemas.values().for_each(|schema| collect(schema, found));
                    }
                    (Member::ByName | Member::Names | Member::Named | Member::Prose, _) => {}
                }
            }
        }
        Value::Null | Value::Bool(_) | Value::Number(_) | Value::String(_) => {}
    }
}

struct Shown<'s> {
    /// Each string value of the schema, by the name it is shown by.
    values: HashMap<&'s str, Option<String>>,
}

impl Shown<'_> {
    /// A schema, or a list of them; `names` when what it allows is a property's name.
    fn schema(&self, schema: &Value, names: bool) -> Value {
        match schema {
            Value::Array(schemas) => schemas.iter().map(|one| self.schema(one, names)).collect(),
            Value::Object(members) => keyed(members, |keyword, held| match member(keyword, held) {
                Member::Value if names => held.clone(),
                Member::Value => self.value(held),
                Member::Prose if names && keyword == "pattern" => held.clone(),
                Member::Prose => prose(held),
                Member::Schema => self.schema(held, names),
                Member::Names => self.schema(held, true),
                Member::Named => exact_names(held),
                Member::ByName => match held {
                    Value::Object(schemas) => schemas
                        .iter()
                        .map(|(name, held)| {
                            let held = match held {
                                // A draft-07 `dependencies` names properties, or gives a schema.
                                Value::Array(_) => exact_names(held),
                                held => self.schema(held, false),
                            };
                            (name.clone(), held)
                        })
                        .collect::<Map<_, _>>()
                        .into(),
                    held => prose(held),
                },
            }),
            other => prose(other),
        }
    }

    fn value(&self, value: &Value) -> Value {
        match value {
            Value::String(text) => match self.values.get(text.as_str()) {
                Some(Some(name)) => name.clone().into(),
                _ => prose(value),
            },
            Value::Array(items) => items.iter().map(|item| self.value(item)).collect(),
            Value::Object(members) => keyed(members, |_, held| self.value(held)),
            Value::Null | Value::Bool(_) | Value::Number(_) => value.clone(),
        }
    }
}

/// `members` with each key as the display door writes it, two it writes alike numbered, and each member by `held`.
fn keyed(members: &Map<String, Value>, held: impl Fn(&str, &Value) -> Value) -> Value {
    let keys: Keys = members.keys().map(|key| Some(shown(key))).collect();
    members
        .iter()
        .zip(named(keys))
        .map(|((key, item), name)| (name.unwrap_or_default(), held(key, item)))
        .collect::<Map<_, _>>()
        .into()
}

/// Names of properties: a text, a list of them, or a list for each of some.
fn exact_names(held: &Value) -> Value {
    match held {
        Value::Array(items) if !items.iter().all(Value::is_string) => prose(held),
        Value::Object(lists) => lists
            .iter()
            .map(|(name, held)| (name.clone(), exact_names(held)))
            .collect::<Map<_, _>>()
            .into(),
        held => held.clone(),
    }
}

/// `held` through the display door.
fn prose(held: &Value) -> Value {
    let mut held = Cow::Borrowed(held);
    if held.is_string() || held.is_array() || held.is_object() {
        hold_printable(held.to_mut());
    }
    held.into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// Two key-shaped texts a declaration may hold, and a third that names a property.
    const ONE: &str = "ghp_u8jzPde0IgxLd6GncfBAepfJBd0Kh8oQ3wEz";
    const TWO: &str = "ghp_NAMEDvUCsMehGAkWvj7FAc9QeWJKY40uvSw5";
    const NAME: &str = "ghp_PROPEvUCsMehGAkWvj7FAc9QeWJKY40uvSw5";

    /// A value is one wherever a property's name could stand: `default` holds keywords and names of its own.
    #[test]
    fn everything_under_a_value_is_a_value() {
        for keyword in ["default", "const", "examples", "enum"] {
            let value =
                json!([{ONE: 1, "required": [TWO], "properties": {TWO: 1}, "$ref": ONE}, "a\nb"]);
            let shown = shown_schema(&json!({"properties": {"p": {keyword: value}}}));
            let text = shown.to_string();
            assert!(!text.contains(ONE) && !text.contains(TWO), "{text}");
            assert!(text.contains(r#""a\\nb""#), "{text}");
        }
    }

    #[test]
    fn a_property_s_name_is_exact_wherever_the_schema_names_one() {
        let names = json!({
            "properties": {NAME: {"type": "string"}},
            "patternProperties": {NAME: true},
            "required": [NAME],
            "dependentRequired": {NAME: [NAME]},
            "dependentSchemas": {NAME: {"required": [NAME]}},
            "dependencies": {NAME: [NAME], "b": {"required": [NAME]}},
            "propertyNames": {"anyOf": [{"enum": [NAME]}, {"const": NAME}, {"pattern": NAME}]},
            "$defs": {NAME: {"$anchor": NAME}},
            "allOf": [{"$ref": format!("#/$defs/{NAME}")}],
        });
        assert_eq!(shown_schema(&names), names);
        let found = schema_names(&names);
        assert_eq!(found.iter().filter(|name| name.contains(NAME)).count(), 16);
        // A reference to another document is a URL: no call names it (D-35(11)).
        for keyword in ["$ref", "$dynamicRef", "$recursiveRef"] {
            let away = json!({"properties": {"p": {keyword: format!("https://ci:{NAME}@h.test/s.json#/a\n")}}});
            assert_eq!(
                shown_schema(&away),
                json!({"properties": {"p": {keyword: "https://‹masked›@h.test/s.json#/a\\n"}}})
            );
            assert_eq!(schema_names(&away), ["p"]);
        }
        // What says something of a name is prose.
        assert_eq!(
            shown_schema(&json!({"propertyNames": {"description": NAME}})),
            json!({"propertyNames": {"description": "‹masked›"}})
        );
    }

    /// Alike values are numbered, each by one name in the whole schema.
    #[test]
    fn values_written_alike_are_numbered_and_a_default_is_one_of_them() {
        let schema = json!({
            "enum": [ONE, "plain", TWO, {"a": TWO}, {"a": ONE}],
            "default": TWO,
            "description": TWO,
        });
        assert_eq!(
            shown_schema(&schema),
            json!({
                "enum": ["‹masked›", "plain", "‹masked› (2)", {"a": "‹masked› (2)"}, {"a": "‹masked›"}],
                "default": "‹masked› (2)",
                "description": "‹masked›",
            })
        );
        // A value the author wrote so is its own.
        assert_eq!(
            shown_schema(&json!({"enum": [ONE, "‹masked›", TWO]})),
            json!({"enum": ["‹masked› (2)", "‹masked›", "‹masked› (3)"]})
        );
    }

    /// Every keyword but those that hold a schema or a name is prose, one no draft defines too.
    #[test]
    fn a_keyword_the_list_does_not_know_is_prose() {
        let schema = json!({"x-note": {"required": [ONE]}, "title": "a\u{1b}\nb", ONE: 1, TWO: 2});
        assert_eq!(
            shown_schema(&schema),
            json!({
                "x-note": {"required": ["‹masked›"]}, "title": "a\\u{1b}\\nb", "‹masked›": 2, "‹masked› (2)": 1,
            })
        );
    }

    #[test]
    fn a_schema_with_nothing_to_hide_is_itself() {
        let schema = json!({
            "type": "object", "required": ["a"], "additionalProperties": false, "minimum": 1.5, "properties":
            {"a": {"type": ["string", "null"], "enum": ["x", null, 1, true], "items": [{"not": {}}, true]}},
        });
        assert_eq!(shown_schema(&schema), schema);
    }
}
