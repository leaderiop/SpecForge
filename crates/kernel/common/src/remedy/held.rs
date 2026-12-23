//! What another program answered as a model reads it (D-29(4), the owner's "Graph ids exact"). The host cannot type a
//! guest's JSON, so each string it holds is prose, through the display door, except a string that is exactly an entity
//! id or a project file path the compiled graph holds: what a later call names, and what the core tools show exact
//! already. An object's key is read as a string value is (D-30(2), the owner's "Keys like values"). A JSON text is
//! written from its value, never as the guest wrote it, so what a model reads is what was checked (D-30(1)), each number
//! as written (D-32(5)). The guest is not changed: the host reads its reply. Every other reader reads it as the guest
//! wrote it.

use std::collections::{BTreeSet, HashSet};

use serde::ser::{SerializeMap, SerializeSeq};
use serde::{Serialize, Serializer};
use serde_json::Value;

use super::{Data, Reader, exact_json, printable_lines};
use crate::shape::{Definitions, Shape};
use crate::written_json::Json;

/// What a project's compiled graph holds that a later call names: its entities' ids and its source files' paths. None
/// by default: every text is then prose.
#[derive(Default)]
pub struct Held<'a> {
    ids: HashSet<&'a str>,
    files: BTreeSet<&'a str>,
}

impl<'a> Held<'a> {
    pub fn new(ids: HashSet<&'a str>, files: BTreeSet<&'a str>) -> Self {
        Held { ids, files }
    }

    /// Whether `text` is exactly an entity id or a source file's path the project holds.
    fn holds(&self, text: &str) -> bool {
        self.ids.contains(text) || self.files.contains(text)
    }

    /// `text` (a resource's content, a prompt's message, a command's output, the host's own prose) as a model reads it:
    /// JSON written from its value as [`Reply`] reads it, never the text itself, so a member the text repeats reaches
    /// no model; any other text exact when it is exactly what the project holds, else through the display door with its
    /// lines ([`printable_lines`]).
    pub fn text(&self, text: &str) -> String {
        if let Some(value) = Json::read(text) {
            let made = Reader::Model.json(&self.reply(value));
            return exact_json(&made.expect("a JSON value is written")).into();
        }
        match self.holds(text) {
            true => exact_json(text).into(),
            false => printable_lines(text).to_string(),
        }
    }

    /// `value`, an extension's JSON (a parsed text, or an answer the runtime decoded), with the strings in it (values
    /// and keys) this project holds.
    pub fn reply(&self, value: Json) -> Reply {
        let mut exact = BTreeSet::new();
        value.strings(&mut |text| {
            if self.holds(text) {
                exact.insert(text.to_string());
            }
        });
        Reply { value, exact }
    }
}

/// An extension's JSON reply: written as the guest wrote it, each string the project holds ([`Held`]), a value or a
/// key, as [`Data`], so a model reads it exact and every other string masked ([`super::for_model`]).
#[derive(Debug, Clone)]
pub struct Reply {
    value: Json,
    exact: BTreeSet<String>,
}

impl Serialize for Reply {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        Marked {
            value: &self.value,
            exact: &self.exact,
        }
        .serialize(serializer)
    }
}

/// An open value, as the guest's schema says it is.
impl Shape for Reply {
    fn body(defs: &mut Definitions) -> Value {
        <Value as Shape>::body(defs)
    }
}

/// A value of a [`Reply`], its strings (values and keys) in `exact` written as [`Data`], its numbers as written.
struct Marked<'a> {
    value: &'a Json,
    exact: &'a BTreeSet<String>,
}

impl Serialize for Marked<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let below = |value| Marked {
            value,
            exact: self.exact,
        };
        match self.value {
            Json::String(text) if self.exact.contains(text) => Data(text).serialize(serializer),
            Json::Array(items) => {
                let mut seq = serializer.serialize_seq(Some(items.len()))?;
                for item in items {
                    seq.serialize_element(&below(item))?;
                }
                seq.end()
            }
            // A key is read as a string value is (D-30(2)): data when the project holds it, else prose.
            Json::Object(members) => {
                let mut map = serializer.serialize_map(Some(members.iter().len()))?;
                for (key, item) in members.iter() {
                    match self.exact.contains(key) {
                        true => map.serialize_entry(&Data(key), &below(item))?,
                        false => map.serialize_entry(key, &below(item))?,
                    }
                }
                map.end()
            }
            other => other.serialize(serializer),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::remedy::for_model;
    use serde_json::json;

    const KEY: &str = "ghp_u8jzPde0IgxLd6GncfBAepfJBd0Kh8oQ3wEz";
    const ID: &str = "AKIASTORE00000000001";

    fn held() -> Held<'static> {
        Held {
            ids: HashSet::from([ID]),
            files: BTreeSet::from(["spec/ASIAPACIFICSALES2024/a.spec"]),
        }
    }

    /// A string that is exactly an id or a file the project holds is exact to a model, at any depth, as a value or as
    /// a key (D-30(2)); one that only holds one, and every other, is masked; a program reads the guest's JSON
    /// unchanged.
    #[test]
    fn a_model_reads_what_the_graph_holds_exact_and_the_rest_masked() {
        let value = json!({
            "items": [{"requirement_id": ID, "note": format!("see {ID}"), "file": "spec/ASIAPACIFICSALES2024/a.spec"}],
            "title": format!("Bar {KEY}"),
            KEY: [KEY, 3],
            "by_id": {ID: KEY, "spec/ASIAPACIFICSALES2024/a.spec": 1, format!("see {ID}"): 2},
        });
        let reply = held().reply(value.clone().into());
        let model = for_model(&reply).unwrap();
        assert_eq!(model["items"][0]["requirement_id"], ID, "{model}");
        assert_eq!(
            model["items"][0]["file"], "spec/ASIAPACIFICSALES2024/a.spec",
            "{model}"
        );
        assert_eq!(model["items"][0]["note"], "see ‹masked›", "{model}");
        assert_eq!(model["title"], "Bar ‹masked›", "{model}");
        assert_eq!(model["‹masked›"], json!(["‹masked›", 3]), "{model}");
        assert_eq!(
            model["by_id"],
            json!({ID: "‹masked›", "spec/ASIAPACIFICSALES2024/a.spec": 1, "see ‹masked›": 2}),
            "{model}"
        );
        assert_eq!(serde_json::to_value(&reply).unwrap(), value);
        // A text: JSON read as its value, a bare id exact, other text prose.
        let text = held().text(&json!({"id": ID, "t": KEY, KEY: ID}).to_string());
        assert_eq!(
            serde_json::from_str::<Value>(&text).unwrap(),
            json!({"id": ID, "t": "‹masked›", "‹masked›": ID})
        );
        assert_eq!(held().text(ID), ID);
        assert_eq!(held().text(&format!("a {KEY}")), "a ‹masked›");
    }

    /// A JSON text is written from its value (D-30(1)): a member the text repeats, which the reading drops, holds a key
    /// no model reads, whether an extension answered it or no project holds anything of it, at any depth.
    #[test]
    fn a_model_reads_a_json_text_as_its_value_never_as_written() {
        for (text, kept) in [
            (
                format!(r#"{{"title":"Bar {KEY}","title":"Bar"}}"#),
                r#"{"title":"Bar"}"#,
            ),
            (
                format!(r#"{{"items":[{{"note":"see {KEY}","note":"see"}}]}}"#),
                r#"{"items":[{"note":"see"}]}"#,
            ),
            (
                format!(r#"{{ "id" : "{ID}" , "id" : "{ID}" }}"#),
                r#"{"id":"AKIASTORE00000000001"}"#,
            ),
        ] {
            assert_eq!(held().text(&text), kept, "{text}");
            // No project holds the id here: prose, masked.
            assert_eq!(
                Held::default().text(&text),
                kept.replace(ID, "‹masked›"),
                "{text}"
            );
        }
    }

    /// A JSON text keeps each number's own text (D-32(5)) at any depth, beside a key the door masks; one nested deeper
    /// than serde_json reads is prose, whatever its depth (D-33(2)), and its keys are masked as a text's are.
    #[test]
    fn a_model_reads_a_json_text_s_numbers_as_written_and_a_deeper_one_as_prose() {
        let text = format!(
            r#"{{"big":123456789012345678901234567890,"f":1.10,"e":1e3,"neg0":-0,"deep":[{{"x":-0.0}},2E-3],"{KEY}":1}}"#
        );
        let kept = r#"{"big":123456789012345678901234567890,"deep":[{"x":-0.0},2E-3],"e":1e3,"f":1.10,"‹masked›":1,"neg0":-0}"#;
        assert_eq!(held().text(&text), kept);
        assert_eq!(Held::default().text(&text), kept);
        for levels in [129, 100_000] {
            for (open, close) in [("[", "]"), ("{\"a\":", "}")] {
                let (open, close) = (open.repeat(levels), close.repeat(levels));
                let text = format!("{open} \"{KEY}\" {close}");
                assert!(held().text(&text) == format!("{open} \"‹masked›\" {close}"));
            }
        }
    }
}
