//! The JSON every output writes for a field value (ADR 0064): [`write`] and its schema [`FieldJson`].

use std::collections::{BTreeMap, BTreeSet};

use serde::{Serialize, Serializer};
use serde_json::{Map, Value, json};
use specforge_common::remedy::data;
use specforge_common::shape::{Definitions, Shape};
use specforge_parser::{FieldMap, FieldValue};
use specforge_protocol_types::FieldType;

use super::FieldForm;

/// A field value as every output writes it: the Graph Protocol's field
/// value. Made by [`write`]. Its shape (named `FieldJson`) is the schema
/// of every value `write` can produce, declared or not: a string, a
/// number (an integer or an exact decimal, ADR 0361), a boolean, an array of strings, numbers, booleans and objects, or
/// an object whose values are `FieldJson`.
///
/// It knows the entity ids it holds (D-32(3)): each text the graph reads as a reference (a `reference`, each item of a
/// `reference_list`, a typed block's reference member, a list item the graph links) and the project holds
/// ([`crate::Graph::names`], D-33(4)) is written as data, so a model reads the id a later call names exact, as it reads
/// a node's own `id`; every other string is the field's prose, a sentence or a URL written in a reference field too. A
/// program reads the same JSON either way. Two values are equal when their JSON is.
#[derive(Debug, Clone)]
pub struct FieldJson {
    value: Value,
    ids: BTreeSet<String>,
}

impl FieldJson {
    /// A value read alone, naming no entity.
    pub(crate) fn of(value: Value) -> Self {
        Self {
            value,
            ids: BTreeSet::new(),
        }
    }

    /// A value `form` admitted ([`FieldForm::admit_json`]): each string its form makes a reference names an entity.
    pub(crate) fn admitted(value: Value, form: &FieldForm) -> Self {
        let mut ids = BTreeSet::new();
        references(form, &value, &mut ids);
        Self { value, ids }
    }

    /// This value, `ids` the entity ids the graph reads in it.
    pub(crate) fn naming(mut self, ids: impl IntoIterator<Item = String>) -> Self {
        self.ids.extend(ids);
        self
    }

    /// This value, only the ids `held` says the project holds its own (D-33(4)).
    pub(crate) fn holding(mut self, held: impl Fn(&str) -> bool) -> Self {
        self.ids.retain(|id| held(id));
        self
    }

    /// The JSON.
    pub fn as_value(&self) -> &Value {
        &self.value
    }

    /// Set the value at `path` below this field's own (see [`set_path`]): the ids `value` names are this field's too.
    pub fn set_path(&mut self, path: &str, value: &FieldJson) {
        set_path(&mut self.value, path, &value.value);
        self.ids.extend(value.ids.iter().cloned());
    }
}

impl PartialEq for FieldJson {
    fn eq(&self, other: &Self) -> bool {
        self.value == other.value
    }
}

impl From<FieldJson> for Value {
    fn from(written: FieldJson) -> Self {
        written.value
    }
}

impl Serialize for FieldJson {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        Marked {
            value: &self.value,
            ids: &self.ids,
        }
        .serialize(serializer)
    }
}

/// `value`, each string in `ids` written as data.
struct Marked<'v> {
    value: &'v Value,
    ids: &'v BTreeSet<String>,
}

impl Serialize for Marked<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let marked = |value| Marked {
            value,
            ids: self.ids,
        };
        match self.value {
            _ if self.ids.is_empty() => self.value.serialize(serializer),
            Value::String(text) if self.ids.contains(text) => data(text.as_str(), serializer),
            Value::Array(items) => serializer.collect_seq(items.iter().map(marked)),
            Value::Object(members) => {
                serializer.collect_map(members.iter().map(|(key, value)| (key, marked(value))))
            }
            other => other.serialize(serializer),
        }
    }
}

/// Each string of `value` that `form` makes a reference into `ids`: a `reference`, each item of a `reference_list`,
/// and each reference member of a typed block or block list, at any depth.
fn references(form: &FieldForm, value: &Value, ids: &mut BTreeSet<String>) {
    let member = |key: &str| form.members().and_then(|members| members.get(key));
    match (form.field_type(), value) {
        (FieldType::Reference, Value::String(id)) => {
            ids.insert(id.clone());
        }
        (FieldType::ReferenceList, Value::Array(items)) => {
            ids.extend(items.iter().filter_map(Value::as_str).map(str::to_string));
        }
        (FieldType::Block, Value::Object(entries)) => {
            for (key, value) in entries {
                if let Some(form) = member(key) {
                    references(form, value, ids);
                }
            }
        }
        (FieldType::BlockList, Value::Array(items)) => {
            for (key, value) in items.iter().filter_map(Value::as_object).flatten() {
                if let Some(form) = member(key) {
                    references(form, value, ids);
                }
            }
        }
        _ => {}
    }
}

impl Shape for FieldJson {
    const NAME: Option<&'static str> = Some("FieldJson");

    fn body(defs: &mut Definitions) -> Value {
        let this = defs.reference::<FieldJson>("FieldJson");
        json!({"anyOf": [
            {"type": "string"},
            {"type": "number"},
            {"type": "boolean"},
            {"type": "array", "items": {"anyOf": [
                {"type": "string"},
                {"type": "number"},
                {"type": "boolean"},
                {"type": "object", "additionalProperties": this},
            ]}},
            {"type": "object", "additionalProperties": this},
        ]})
    }
}

/// `value` as every output writes it, whatever its field declares: text (a
/// string, an identifier, a date) as a string; a type union as its members
/// joined by `" | "`; an expression group as its conjuncts, each in its
/// display form, joined by `"\n"` (the string form the prove pass reads, one
/// comparison per line, ADR 0009); an integer, a number (its exact decimal,
/// [`specforge_protocol_types::Decimal::to_json`], ADR 0361) and a
/// boolean as JSON scalars;
/// a list or variant list as an array of its items' text; a block
/// as an object of its entries, each written by this function. Never the
/// parser's tree, never a position. The field text of the same value
/// (`specforge_registry::snapshot::field_text`) joins an expression group with `", "`.
pub fn write(value: &FieldValue) -> FieldJson {
    FieldJson::of(match value {
        FieldValue::String(s) | FieldValue::Identifier(s) | FieldValue::Date(s) => {
            Value::String(s.clone())
        }
        FieldValue::TypeUnion(types) => Value::String(
            types
                .iter()
                .map(|m| m.text.as_str())
                .collect::<Vec<_>>()
                .join(" | "),
        ),
        FieldValue::Expression(conjuncts) => Value::String(
            conjuncts
                .iter()
                .map(|e| e.to_string())
                .collect::<Vec<_>>()
                .join("\n"),
        ),
        FieldValue::Integer(n) => Value::Number((*n).into()),
        FieldValue::Number(d) => Value::Number(d.to_json()),
        FieldValue::Boolean(b) => Value::Bool(*b),
        FieldValue::List(items) => Value::Array(
            items
                .iter()
                .map(|item| Value::String(item.text.clone()))
                .collect(),
        ),
        FieldValue::VariantList(items) => Value::Array(
            items
                .iter()
                .map(|m| Value::String(m.text.clone()))
                .collect(),
        ),
        FieldValue::Blocks(items) => Value::Array(
            items
                .iter()
                .map(|item| {
                    Value::Object(
                        write_fields(&item.fields)
                            .into_iter()
                            .map(|(key, written)| (key, written.value))
                            .collect::<Map<_, _>>(),
                    )
                })
                .collect(),
        ),
        FieldValue::Block(inner) => Value::Object(
            write_fields(inner)
                .into_iter()
                .map(|(key, written)| (key, written.value))
                .collect::<Map<_, _>>(),
        ),
    })
}

/// Every field of `fields` written by [`write`], keyed by name: a key written twice is its first
/// entry, the parse rule (ADR 0215 D5).
pub(crate) fn write_fields(fields: &FieldMap) -> BTreeMap<String, FieldJson> {
    let mut out = BTreeMap::new();
    for entry in fields.entries() {
        out.entry(entry.key.to_string())
            .or_insert_with(|| write(&entry.value));
    }
    out
}

/// Set the value at `path` (`[0].status`, `.phase`: below the field's own name) inside `into`, when the item it
/// names is there (ADR 0287).
pub fn set_path(into: &mut Value, path: &str, value: &Value) {
    let (item, key, rest) = match path.strip_prefix('[') {
        Some(tail) => match tail.split_once(']') {
            Some((index, rest)) => (Some(index.parse().unwrap_or(usize::MAX)), "", rest),
            None => return,
        },
        None => {
            let tail = path.strip_prefix('.').unwrap_or(path);
            let end = tail.find(['.', '[']).unwrap_or(tail.len());
            (None, &tail[..end], &tail[end..])
        }
    };
    let next = match (item, &mut *into) {
        (Some(i), Value::Array(items)) => items.get_mut(i),
        (None, Value::Object(entries)) if rest.is_empty() => {
            entries.insert(key.to_string(), value.clone());
            return;
        }
        (None, Value::Object(entries)) => entries.get_mut(key),
        _ => None,
    };
    if let Some(next) = next {
        if rest.is_empty() {
            *next = value.clone();
        } else {
            set_path(next, rest, value);
        }
    }
}
