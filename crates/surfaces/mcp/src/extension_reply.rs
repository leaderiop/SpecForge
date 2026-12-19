//! An extension's reply as a model reads it (D-29(4), the owner's "Graph ids exact"). The host cannot type a guest's
//! JSON, so each string it holds is prose, through the display door, except a string that is exactly an entity id or
//! a project file path the compiled graph holds: what a later call names (`resolve_edge`'s requirement after
//! `edge_probe` named it), and what the core tools show exact already. An object's key is read as a string value is
//! (D-30(2), the owner's "Keys like values"). A JSON text is written from its parsed value, never as the guest wrote
//! it, so what a model reads is what was checked (D-30(1)). The guest is not changed: the host reads its reply. Every
//! other reader reads the reply as the guest wrote it.

use std::collections::{BTreeSet, HashSet};

use serde::ser::{SerializeMap, SerializeSeq};
use serde::{Serialize, Serializer};
use serde_json::Value;
use specforge_common::remedy::{Data, Door};

use crate::written_json::Json;
use specforge_common::shape::{Definitions, Shape};
use specforge_ops::view::ProjectView;

/// What a project's compiled graph holds that a later call names: its entities' ids and its source files' paths.
pub(crate) struct Held<'a> {
    ids: HashSet<&'a str>,
    files: BTreeSet<&'a str>,
}

impl<'a> Held<'a> {
    /// What `view`'s project holds.
    pub(crate) fn of(view: &ProjectView<'a>) -> Self {
        Held {
            ids: view
                .graph()
                .nodes()
                .into_iter()
                .map(|n| n.id.raw.as_str())
                .collect(),
            files: view.project().source_keys(),
        }
    }

    /// Whether `text` is exactly an entity id or a source file's path the project holds.
    fn holds(&self, text: &str) -> bool {
        self.ids.contains(text) || self.files.contains(text)
    }

    /// A text an extension answered (a resource's content, a prompt's message, a command's output) as a model reads
    /// it: JSON written from its value as [`Reply`] reads it ([`crate::ModelText::parsed`], never the guest's text);
    /// any other text exact when it is exactly what the project holds, else prose.
    pub(crate) fn text(&self, text: String) -> crate::ModelText {
        match crate::ModelText::parsed(&text, |value| self.reply(value)) {
            Some(made) => made,
            None if self.holds(&text) => crate::ModelText::Made(text),
            None => crate::ModelText::Prose(text),
        }
    }

    /// `value`, an extension's JSON (a parsed text, or an answer the runtime decoded), with the strings in it (values
    /// and keys) this project holds.
    pub(crate) fn reply(&self, value: impl Into<Json>) -> Reply {
        let value = value.into();
        let mut exact = BTreeSet::new();
        value.strings(&mut |text| {
            if self.holds(text) {
                exact.insert(text.to_string());
            }
        });
        Reply { value, exact }
    }
}

/// MCP's display door for an extension's prose (D-31): a prompt's message, read whole by the runtime, is written as
/// [`Held::text`] writes a text, so a model reads an id the project holds exact and every key apart.
impl Door for Held<'_> {
    type Written = crate::ModelText;

    fn write(&self, text: &str) -> crate::ModelText {
        self.text(text.to_string())
    }
}

/// An extension's JSON reply: written as the guest wrote it, each string the project holds ([`Held`]), a value or a
/// key, as [`Data`], so a model reads it exact and every other string masked ([`crate::for_model`]).
#[derive(Debug, Clone)]
pub(crate) struct Reply {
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
                let mut map = serializer.serialize_map(Some(members.len()))?;
                for (key, item) in members {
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
        let reply = held().reply(value.clone());
        let model = crate::for_model(&reply);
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
        let text = held()
            .text(json!({"id": ID, "t": KEY, KEY: ID}).to_string())
            .written();
        assert_eq!(
            serde_json::from_str::<Value>(&text).unwrap(),
            json!({"id": ID, "t": "‹masked›", "‹masked›": ID})
        );
        assert_eq!(held().text(ID.to_string()).written(), ID);
        assert_eq!(held().text(format!("a {KEY}")).written(), "a ‹masked›");
    }

    /// A JSON text is written from its parsed value (D-30(1)): a member the text repeats, which the parse drops, holds
    /// a key no model reads, whether an extension answered it ([`Held::text`]) or no type describes it
    /// ([`crate::ModelText::Prose`]), at any depth.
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
            assert_eq!(held().text(text.clone()).written(), kept, "{text}");
            // No project holds the id here: prose, masked.
            let prose = crate::ModelText::Prose(text.clone()).written();
            assert_eq!(prose, kept.replace(ID, "‹masked›"), "{text}");
        }
    }

    /// A JSON text keeps each number's own text (D-32(5)): an extension's resource and a text no type describes alike,
    /// at any depth, as a key's value beside a key the door masks.
    #[test]
    fn a_model_reads_a_json_text_s_numbers_as_written() {
        let text = format!(
            r#"{{"big":123456789012345678901234567890,"f":1.10,"e":1e3,"neg0":-0,"deep":[{{"x":-0.0}},2E-3],"{KEY}":1}}"#
        );
        let kept = r#"{"big":123456789012345678901234567890,"deep":[{"x":-0.0},2E-3],"e":1e3,"f":1.10,"‹masked›":1,"neg0":-0}"#;
        assert_eq!(held().text(text.clone()).written(), kept);
        assert_eq!(crate::ModelText::Prose(text).written(), kept);
    }
}
