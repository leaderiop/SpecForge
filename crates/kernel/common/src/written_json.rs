//! A JSON text as its maker wrote it (D-32(5), the owner's "Numbers as written"): read into a tree whose numbers keep
//! their own text, so a JSON text or an answer a model reads, written again from its value (D-30(1)), shows
//! `123456789012345678901234567890`, `1.10`, `1e3`, `-0` and `1e999` as they were written, never as an `f64` reads them.
//! An object's members are in key order and a key written twice is its last, as a parsed `Value`'s are.
//!
//! One reader (D-33(2)): what it takes is what serde_json takes, in one pass over the text, each byte read a bounded
//! number of times. Another program's text is read no deeper than serde_json reads one ([`Json::read`]), so none nested
//! deeper exhausts the stack. serde_json's `Value` is not used to read one: it loses a number's text, and it reads an
//! object whose first member is named `$serde_json::private::RawValue` as the JSON its value spells. Where the host
//! needs a `Value` of another program's text, [`ordinary`] reads one without that.

use std::fmt;

use serde::de::{DeserializeSeed, MapAccess, SeqAccess, Visitor};
use serde::ser::{SerializeMap, SerializeSeq};
use serde::{Serialize, Serializer};
use serde_json::value::RawValue;
use serde_json::{Map, Value};

/// How deep serde_json reads arrays and objects inside one another (its recursion limit of 128 refuses the 128th).
const LEVELS: usize = 127;

/// A JSON value, each number as written.
#[derive(Debug, Clone)]
pub enum Json {
    Null,
    Bool(bool),
    /// The number's own text.
    Number(Box<RawValue>),
    String(String),
    Array(Vec<Json>),
    Object(Members),
}

/// An object's members in key order, each key once: one block of memory for the whole object, where a map takes a
/// node of eleven for one member (a text of `{"a":1},` took 88 times its size).
#[derive(Debug, Clone, Default)]
pub struct Members(Vec<(Box<str>, Json)>);

impl Members {
    pub fn iter(&self) -> impl ExactSizeIterator<Item = (&str, &Json)> {
        self.0.iter().map(|(key, item)| (&**key, item))
    }

    pub fn get(&self, key: &str) -> Option<&Json> {
        self.place(key).ok().map(|at| &self.0[at].1)
    }

    fn place(&self, key: &str) -> Result<usize, usize> {
        self.0.binary_search_by(|(other, _)| (**other).cmp(key))
    }

    /// Set `key` to `item`.
    pub fn insert(&mut self, key: &str, item: Json) {
        match self.place(key) {
            Ok(at) => self.0[at].1 = item,
            Err(at) => self.0.insert(at, (key.into(), item)),
        }
    }

    /// `key`'s value, set to `item` when it has none.
    pub fn or_insert(&mut self, key: &str, item: Json) -> &mut Json {
        let at = self.place(key).unwrap_or_else(|at| {
            self.0.insert(at, (key.into(), item));
            at
        });
        &mut self.0[at].1
    }
}

/// Members in any order; a key given twice is its last.
impl<K: Into<Box<str>>> FromIterator<(K, Json)> for Members {
    fn from_iter<I: IntoIterator<Item = (K, Json)>>(members: I) -> Self {
        let mut members: Vec<(Box<str>, Json)> = members
            .into_iter()
            .map(|(k, item)| (k.into(), item))
            .collect();
        members.sort_by(|(a, _), (b, _)| a.cmp(b));
        members.dedup_by(|later, kept| {
            let same = later.0 == kept.0;
            if same {
                std::mem::swap(&mut later.1, &mut kept.1);
            }
            same
        });
        members.shrink_to_fit();
        Members(members)
    }
}

impl Json {
    /// `text`, another program's, as a JSON value; `None` when it is no JSON, or nested deeper than serde_json reads.
    pub fn read(text: &str) -> Option<Json> {
        Parser { text, at: 0 }.whole(LEVELS)
    }

    /// An answer's bytes as a JSON value, or why serde_json refuses them.
    pub fn answered(answer: &[u8]) -> serde_json::Result<Json> {
        match std::str::from_utf8(answer).ok().and_then(Json::read) {
            Some(value) => Ok(value),
            None => Err(serde_json::from_slice::<Value>(answer)
                .err()
                .unwrap_or_else(|| serde::de::Error::custom("no JSON value"))),
        }
    }

    /// The value a JSON text the host itself wrote holds: as deep as what it wrote it from.
    pub fn written(text: &str) -> Json {
        Parser { text, at: 0 }
            .whole(usize::MAX)
            .expect("the host's own JSON is JSON")
    }

    /// A number as serde_json holds one: the nearest one an `f64` or a 64-bit integer holds.
    pub fn number(&self) -> Option<serde_json::Number> {
        let Json::Number(raw) = self else {
            return None;
        };
        serde_json::from_str(raw.get()).ok().or_else(|| {
            // Past an `f64`: the farthest one on its side of zero.
            let sign = if raw.get().starts_with('-') {
                -1.0
            } else {
                1.0
            };
            serde_json::Number::from_f64(sign * f64::MAX)
        })
    }

    /// Whether it is `value`, a number compared as serde_json holds one.
    pub fn is(&self, value: &Value) -> bool {
        match (self, value) {
            (Json::Null, Value::Null) => true,
            (Json::Bool(one), Value::Bool(other)) => one == other,
            (Json::Number(_), Value::Number(other)) => self.number().as_ref() == Some(other),
            (Json::String(one), Value::String(other)) => one == other,
            (Json::Array(one), Value::Array(other)) => {
                one.len() == other.len() && one.iter().zip(other).all(|(one, other)| one.is(other))
            }
            (Json::Object(one), Value::Object(other)) => {
                one.iter().len() == other.len()
                    && one
                        .iter()
                        .all(|(key, item)| other.get(key).is_some_and(|other| item.is(other)))
            }
            _ => false,
        }
    }

    /// The value as serde_json holds one ([`Self::number`]).
    pub fn to_value(&self) -> Value {
        match self {
            Json::Null => Value::Null,
            Json::Bool(b) => Value::Bool(*b),
            Json::Number(_) => self.number().map_or(Value::Null, Value::Number),
            Json::String(text) => Value::String(text.clone()),
            Json::Array(items) => Value::Array(items.iter().map(Json::to_value).collect()),
            Json::Object(members) => Value::Object(
                members
                    .iter()
                    .map(|(key, item)| (key.to_string(), item.to_value()))
                    .collect(),
            ),
        }
    }

    /// An object's members.
    pub fn members_mut(&mut self) -> Option<&mut Members> {
        match self {
            Json::Object(members) => Some(members),
            _ => None,
        }
    }

    /// Each string the value holds, a value or an object's key, in the order it is written.
    pub fn strings<'j>(&'j self, each: &mut impl FnMut(&'j str)) {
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

/// One pass over a JSON text (RFC 8259, as serde_json reads it).
struct Parser<'t> {
    text: &'t str,
    at: usize,
}

impl Parser<'_> {
    /// The one value the whole text is.
    fn whole(mut self, levels: usize) -> Option<Json> {
        let value = self.value(levels)?;
        self.next().is_none().then_some(value)
    }

    /// The first byte at or after `at` that is no white space; `at` is then its place.
    fn next(&mut self) -> Option<u8> {
        let rest = &self.text.as_bytes()[self.at..];
        let blank = |b: &&u8| matches!(b, b' ' | b'\t' | b'\n' | b'\r');
        self.at += rest.iter().take_while(blank).count();
        self.text.as_bytes().get(self.at).copied()
    }

    /// Step over `byte` when it comes next.
    fn takes(&mut self, byte: u8) -> bool {
        let comes = self.next() == Some(byte);
        self.at += usize::from(comes);
        comes
    }

    fn word(&mut self, word: &str, value: Json) -> Option<Json> {
        self.text[self.at..].starts_with(word).then(|| {
            self.at += word.len();
            value
        })
    }

    /// The value that comes next, holding at most `levels` arrays and objects inside one another.
    fn value(&mut self, levels: usize) -> Option<Json> {
        match self.next()? {
            b'n' => self.word("null", Json::Null),
            b't' => self.word("true", Json::Bool(true)),
            b'f' => self.word("false", Json::Bool(false)),
            b'"' => self.string().map(Json::String),
            b'[' => {
                let levels = levels.checked_sub(1)?;
                self.at += 1;
                let mut items = Vec::new();
                if self.takes(b']') {
                    return Some(Json::Array(items));
                }
                loop {
                    items.push(self.value(levels)?);
                    if self.takes(b']') {
                        items.shrink_to_fit();
                        return Some(Json::Array(items));
                    }
                    if !self.takes(b',') {
                        return None;
                    }
                }
            }
            b'{' => {
                let levels = levels.checked_sub(1)?;
                self.at += 1;
                let mut members = Vec::new();
                if self.takes(b'}') {
                    return Some(Json::Object(Members::default()));
                }
                loop {
                    self.next().filter(|&b| b == b'"')?;
                    let key = self.string()?;
                    if !self.takes(b':') {
                        return None;
                    }
                    members.push((key.into_boxed_str(), self.value(levels)?));
                    if self.takes(b'}') {
                        return Some(Json::Object(members.into_iter().collect()));
                    }
                    if !self.takes(b',') {
                        return None;
                    }
                }
            }
            _ => self.number(),
        }
    }

    /// The string whose opening quote is at `at`, its escapes and its characters read by serde_json.
    fn string(&mut self) -> Option<String> {
        let start = self.at;
        let bytes = self.text.as_bytes();
        let mut end = start + 1;
        while *bytes.get(end)? != b'"' {
            end += if bytes[end] == b'\\' { 2 } else { 1 };
        }
        self.at = end + 1;
        serde_json::from_str(&self.text[start..self.at]).ok()
    }

    /// The number at `at`: every character one is written with, when serde_json reads them as one.
    fn number(&mut self) -> Option<Json> {
        let rest = &self.text[self.at..];
        let written = |c: char| c.is_ascii_digit() || matches!(c, '-' | '+' | '.' | 'e' | 'E');
        let end = rest.find(|c| !written(c)).unwrap_or(rest.len());
        self.at += end;
        RawValue::from_string(rest[..end].to_string())
            .ok()
            .map(Json::Number)
    }
}

/// The name serde_json reads an object as a raw value by, when it is its first member.
const RAW: &str = "$serde_json::private::RawValue";

/// `text`, what an extension declares, as descriptors are read from it: [`ordinary`], and refused when an object holds
/// serde_json's private name for a raw value, since a descriptor read from that object would hold the value its text
/// spells and not what the extension wrote.
pub fn declared(text: &[u8]) -> serde_json::Result<Value> {
    fn imitates(value: &Value) -> bool {
        match value {
            Value::Object(members) => members.contains_key(RAW) || members.values().any(imitates),
            Value::Array(items) => items.iter().any(imitates),
            Value::Null | Value::Bool(_) | Value::Number(_) | Value::String(_) => false,
        }
    }
    let value = ordinary(text)?;
    if imitates(&value) {
        return Err(serde::de::Error::custom(format!(
            "it declares a member named '{RAW}', which serde_json keeps for itself"
        )));
    }
    Ok(value)
}

/// `text`, another program's, as the value serde_json reads and with the errors it gives, but for one object: one whose
/// first member is serde_json's private name for a raw value is that object, as it is written (D-34(12)).
pub fn ordinary(text: &[u8]) -> serde_json::Result<Value> {
    let mut reader = serde_json::Deserializer::from_slice(text);
    let value = Ordinary.deserialize(&mut reader)?;
    reader.end()?;
    Ok(value)
}

/// A member of a stored record that holds another program's value, read back as [`ordinary`] read it (`null`: none).
pub fn ordinary_member<'de, D: serde::Deserializer<'de>>(
    reader: D,
) -> Result<Option<Value>, D::Error> {
    let value = Ordinary.deserialize(reader)?;
    Ok(Some(value).filter(|value| !value.is_null()))
}

/// The members of a document that its type does not name, each read as [`ordinary`] reads it.
pub fn ordinary_members<'de, D: serde::Deserializer<'de>>(
    reader: D,
) -> Result<Map<String, Value>, D::Error> {
    match reader.deserialize_map(Ordinary)? {
        Value::Object(members) => Ok(members),
        _ => Ok(Map::new()),
    }
}

struct Ordinary;

impl<'de> DeserializeSeed<'de> for Ordinary {
    type Value = Value;

    fn deserialize<D: serde::Deserializer<'de>>(self, reader: D) -> Result<Value, D::Error> {
        reader.deserialize_any(self)
    }
}

impl<'de> Visitor<'de> for Ordinary {
    type Value = Value;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("any valid JSON value")
    }

    fn visit_unit<E>(self) -> Result<Value, E> {
        Ok(Value::Null)
    }

    fn visit_bool<E>(self, b: bool) -> Result<Value, E> {
        Ok(b.into())
    }

    fn visit_i64<E>(self, n: i64) -> Result<Value, E> {
        Ok(n.into())
    }

    fn visit_u64<E>(self, n: u64) -> Result<Value, E> {
        Ok(n.into())
    }

    fn visit_f64<E>(self, n: f64) -> Result<Value, E> {
        Ok(n.into())
    }

    fn visit_str<E>(self, text: &str) -> Result<Value, E> {
        Ok(text.into())
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Value, A::Error> {
        let mut items = Vec::new();
        while let Some(item) = seq.next_element_seed(Ordinary)? {
            items.push(item);
        }
        Ok(Value::Array(items))
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Value, A::Error> {
        let mut members = Map::new();
        while let Some(key) = map.next_key()? {
            members.insert(key, map.next_value_seed(Ordinary)?);
        }
        Ok(Value::Object(members))
    }
}

/// A value the host made: its numbers as that value writes them.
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

/// Written as read: a number as its own text (a raw value, which a document for a model keeps exact).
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
                let mut map = serializer.serialize_map(Some(members.iter().len()))?;
                for (key, item) in members.iter() {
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
    use crate::remedy::Reader;

    /// The review's numbers, written back as written (red: `1.2345678901234568e+29`, `1.1`, `1000.0`, `-0.0`), those
    /// past an `f64` and a `u64` too.
    #[test]
    fn a_number_is_written_as_it_was_written() {
        let text = r#"{"big":123456789012345678901234567890,"e":1e3,"f":1.10,"n":[-0.0,2E-3,1e999,-1e-999,18446744073709551616],"neg0":-0}"#;
        let json = Json::read(text).unwrap();
        assert_eq!(Reader::Model.json(&json).unwrap(), text);
        assert_eq!(serde_json::to_string(&json).unwrap(), text);
        // What judges it reads the nearest number.
        let judged = json.to_value();
        assert_eq!(judged["n"][2], f64::MAX);
        assert_eq!(judged["f"], 1.1);
        assert_eq!(judged["neg0"], serde_json::from_str::<Value>("-0").unwrap());
    }

    /// Members as a parsed `Value` holds them: in key order, a key written twice its last.
    #[test]
    fn members_are_in_key_order_and_the_last_of_a_key_wins() {
        let json = Json::read(r#" {"b":1,"a":{"x":true,"x":null},"b":"two"} "#).unwrap();
        assert_eq!(
            serde_json::to_string(&json).unwrap(),
            r#"{"a":{"x":null},"b":"two"}"#
        );
    }

    /// It takes what serde_json takes and refuses what it refuses, the deepest nesting it reads and the first it does
    /// not among them, and reads the same value.
    #[test]
    fn what_serde_json_reads_is_what_is_read() {
        let nested = |open: &str, close: &str, levels: usize| {
            format!("{}1{}", open.repeat(levels), close.repeat(levels))
        };
        let mut texts: Vec<String> = [
            "",
            " ",
            "{",
            "}",
            "[",
            "]",
            "[1,]",
            "[,1]",
            "[1 2]",
            "{\"a\"}",
            "{\"a\":}",
            "{\"a\":1,}",
            "{a:1}",
            "{1:1}",
            "{\"a\" 1}",
            "nul",
            "nulll",
            "null",
            "true false",
            "true1",
            "1true",
            "TRUE",
            "\"",
            "\"a",
            "\"\\\"",
            "\"\\",
            "\"\\x\"",
            "\"\\ud800\"",
            "\"\\ud83d\\ude00\"",
            "\"a\nb\"",
            "\"é\\\\\"",
            "\"\\é\"",
            "01",
            "1.",
            ".5",
            "-",
            "+1",
            "1e",
            "1e+",
            "1-2",
            "--1",
            "1.2.3",
            "-01",
            "0x1",
            "NaN",
            "Infinity",
            "[]",
            "{}",
            "[[]]",
            " [ 1 , { \"a\" : [ ] } ] ",
            "\u{feff}1",
            "1\u{a0}",
            "\"\u{1b}\"",
            "1\u{c}",
            "[1]x",
            "0",
            "-0.0e-0",
        ]
        .map(String::from)
        .to_vec();
        for levels in [1, 126, 127, 128, 129, 10_000] {
            texts.push(nested("[", "]", levels));
            texts.push(nested("{\"a\":", "}", levels));
            texts.push(nested("[{\"a\":", "}]", levels / 2 + 1));
            texts.push("[".repeat(levels));
        }
        for text in &texts {
            let theirs = serde_json::from_str::<Value>(text);
            let ours = Json::read(text);
            let shown = &text[..text.len().min(40)];
            assert_eq!(
                ours.map(|v| v.to_value()),
                theirs.as_ref().ok().cloned(),
                "{shown:?}"
            );
            assert_eq!(
                Json::answered(text.as_bytes()).err().map(|e| e.to_string()),
                theirs.err().map(|e| e.to_string()),
                "{shown:?}"
            );
        }
        assert!(Json::answered(b"\"\xff\"").is_err());
        // The host's own document has no limit but its own.
        let deep = nested("[", "]", 300);
        assert_eq!(serde_json::to_string(&Json::written(&deep)).unwrap(), deep);
    }

    /// An object that imitates serde_json's private key for a raw value is an ordinary object (D-33(2)): serde_json
    /// reads it as the JSON its string spells.
    #[test]
    fn serde_json_s_private_key_is_an_ordinary_key() {
        let text = r#"{"$serde_json::private::RawValue":"{\"a\":1}"}"#;
        let json = Json::read(text).unwrap();
        assert_eq!(serde_json::to_string(&json).unwrap(), text);
        assert_eq!(Reader::Model.json(&json).unwrap(), text);
        assert_eq!(
            serde_json::from_str::<Value>(text).unwrap(),
            serde_json::json!({"a": 1})
        );
    }

    /// [`ordinary`] is serde_json's reading of every text but the one its private key starts, at any depth.
    #[test]
    fn an_ordinary_reading_differs_by_the_private_key_alone() {
        const KEY: &str = "$serde_json::private::RawValue";
        for text in [
            r#"{"b":[1,-2,1.5,1e3,18446744073709551615,null,true,"x\u0041"],"a":{"a":1,"a":2}}"#,
            "1e999",
            "[1,]",
            "{\"a\":1} x",
            "\"\\ud800\"",
            "",
            &"[".repeat(200),
        ] {
            let theirs = serde_json::from_str::<Value>(text);
            let ours = ordinary(text.as_bytes());
            assert_eq!(ours.as_ref().ok(), theirs.as_ref().ok(), "{text}");
            assert_eq!(
                ours.err().map(|e| e.to_string()),
                theirs.err().map(|e| e.to_string())
            );
        }
        for text in [
            format!(r#"[{{"{KEY}":"{{\"a\":1}}"}}]"#),
            format!(r#"{{"{KEY}":"not json","b":1}}"#),
            format!(r#"{{"{KEY}":7}}"#),
        ] {
            let read = ordinary(text.as_bytes()).unwrap();
            assert_eq!(serde_json::to_string(&read).unwrap(), text);
        }
    }

    /// A document whose type holds another program's values reads each of them as [`ordinary`] does, a member it names
    /// and the members it does not.
    #[test]
    fn a_document_s_own_type_holds_an_ordinary_value() {
        #[derive(serde::Deserialize)]
        struct Document {
            #[serde(default, deserialize_with = "ordinary_member")]
            answer: Option<Value>,
            #[serde(flatten, deserialize_with = "ordinary_members")]
            rest: Map<String, Value>,
        }
        const KEY: &str = "$serde_json::private::RawValue";
        let spelled = serde_json::json!({ KEY: r#"{"a":1}"# });
        let text = serde_json::json!({"answer": spelled, "other": spelled, "n": 1}).to_string();
        let read: Document = serde_json::from_str(&text).unwrap();
        assert_eq!(read.answer.as_ref(), Some(&spelled));
        assert_eq!(
            Value::Object(read.rest),
            serde_json::json!({"other": spelled, "n": 1})
        );
        let read: Document = serde_json::from_str(r#"{"answer":null}"#).unwrap();
        assert_eq!((read.answer, read.rest.len()), (None, 0));
    }

    /// Reading is linear in the text (before, each level was read again from its own text): a text nested as deep as
    /// one is read costs what a flat one of the same length does, by a fixed factor.
    #[test]
    fn a_nested_text_costs_what_a_flat_one_does() {
        let padding = format!("\"{}\"", "x".repeat(1 << 20));
        let flat = format!("[{padding}]");
        let deep = format!("{}{padding}{}", "[".repeat(LEVELS), "]".repeat(LEVELS));
        let cost = |text: &str| {
            (0..5)
                .map(|_| {
                    let started = std::time::Instant::now();
                    assert!(Json::read(text).is_some());
                    started.elapsed()
                })
                .min()
                .unwrap()
        };
        let (flat, deep) = (cost(&flat), cost(&deep));
        let bound = (flat * 8).max(std::time::Duration::from_millis(40));
        assert!(deep <= bound, "flat {flat:?}, deep {deep:?}");
    }
}
