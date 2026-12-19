//! A JSON text as its maker wrote it (D-32(5), the owner's "Numbers as written"): parsed into a tree whose numbers
//! keep their own text (serde_json's `RawValue`), so a JSON text a model reads, written again from its parsed value
//! (D-30(1)), shows `123456789012345678901234567890`, `1.10`, `1e3` and `-0` as they were written, never as an `f64`
//! reads them. An object's members are in key order and a key written twice is its last, as a parsed `Value`'s are.

use std::collections::BTreeMap;

use serde::ser::{SerializeMap, SerializeSeq};
use serde::{Serialize, Serializer};
use serde_json::Value;
use serde_json::value::RawValue;

/// A JSON value, each number as written.
#[derive(Debug, Clone)]
pub(crate) enum Json {
    Null,
    Bool(bool),
    /// The number's own text.
    Number(Box<RawValue>),
    String(String),
    Array(Vec<Json>),
    Object(BTreeMap<String, Json>),
}

impl Json {
    /// `text` as a JSON value, `None` when it is no JSON.
    pub(crate) fn parse(text: &str) -> Option<Json> {
        let raw: Box<RawValue> = serde_json::from_str(text).ok()?;
        Json::of(&raw).ok()
    }

    /// The value `raw` holds, each level read from its own text.
    fn of(raw: &RawValue) -> serde_json::Result<Json> {
        let text = raw.get();
        Ok(match text.as_bytes().first() {
            Some(b'{') => Json::Object(
                serde_json::from_str::<BTreeMap<String, Box<RawValue>>>(text)?
                    .into_iter()
                    .map(|(key, item)| Ok((key, Json::of(&item)?)))
                    .collect::<serde_json::Result<_>>()?,
            ),
            Some(b'[') => Json::Array(
                serde_json::from_str::<Vec<Box<RawValue>>>(text)?
                    .iter()
                    .map(|item| Json::of(item))
                    .collect::<serde_json::Result<_>>()?,
            ),
            Some(b'"') => Json::String(serde_json::from_str(text)?),
            Some(b't' | b'f') => Json::Bool(serde_json::from_str(text)?),
            Some(b'n') => Json::Null,
            _ => Json::Number(raw.to_owned()),
        })
    }

    /// Each string the value holds, a value or an object's key, in the order it is written.
    pub(crate) fn strings(&self, each: &mut impl FnMut(&str)) {
        match self {
            Json::String(text) => each(text),
            Json::Array(items) => items.iter().for_each(|item| item.strings(each)),
            Json::Object(members) => members.iter().for_each(|(key, item)| {
                each(key);
                item.strings(each)
            }),
            Json::Null | Json::Bool(_) | Json::Number(_) => {}
        }
    }
}

/// A value already parsed (an extension's answer the runtime decoded): its numbers as that value writes them.
impl From<Value> for Json {
    fn from(value: Value) -> Self {
        match value {
            Value::Null => Json::Null,
            Value::Bool(b) => Json::Bool(b),
            Value::Number(n) => {
                Json::Number(RawValue::from_string(n.to_string()).expect("a number's text is JSON"))
            }
            Value::String(text) => Json::String(text),
            Value::Array(items) => Json::Array(items.into_iter().map(Json::from).collect()),
            Value::Object(members) => Json::Object(
                members
                    .into_iter()
                    .map(|(key, item)| (key, Json::from(item)))
                    .collect(),
            ),
        }
    }
}

/// Written as parsed: a number as its own text (a raw value, which a document for a model keeps exact).
impl Serialize for Json {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            Json::Null => serializer.serialize_unit(),
            Json::Bool(b) => serializer.serialize_bool(*b),
            Json::Number(raw) => raw.serialize(serializer),
            Json::String(text) => serializer.serialize_str(text),
            Json::Array(items) => {
                let mut seq = serializer.serialize_seq(Some(items.len()))?;
                for item in items {
                    seq.serialize_element(item)?;
                }
                seq.end()
            }
            Json::Object(members) => {
                let mut map = serializer.serialize_map(Some(members.len()))?;
                for (key, item) in members {
                    map.serialize_entry(key, item)?;
                }
                map.end()
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The review's four numbers, written back as written (red: `1.2345678901234568e+29`, `1.1`, `1000.0`, `-0.0`).
    #[test]
    fn a_number_is_written_as_it_was_written() {
        let text =
            r#"{"big":123456789012345678901234567890,"e":1e3,"f":1.10,"neg0":-0,"n":[-0.0,2E-3]}"#;
        let json = Json::parse(text).unwrap();
        assert_eq!(
            specforge_common::remedy::Reader::Model.json(&json).unwrap(),
            r#"{"big":123456789012345678901234567890,"e":1e3,"f":1.10,"n":[-0.0,2E-3],"neg0":-0}"#
        );
    }

    /// Members as a parsed `Value` holds them: in key order, a key written twice its last.
    #[test]
    fn members_are_in_key_order_and_the_last_of_a_key_wins() {
        let json = Json::parse(r#" {"b":1,"a":{"x":true,"x":null},"b":"two"} "#).unwrap();
        assert_eq!(
            serde_json::to_string(&json).unwrap(),
            r#"{"a":{"x":null},"b":"two"}"#
        );
        assert!(Json::parse("{").is_none() && Json::parse("").is_none());
    }
}
