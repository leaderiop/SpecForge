//! An extension's reply as a model reads it (D-29(4), the owner's "Graph ids exact"). The host cannot type a guest's
//! JSON, so each string it holds is prose, through the display door, except a string that is exactly an entity id or
//! a project file path the compiled graph holds: what a later call names (`resolve_edge`'s requirement after
//! `edge_probe` named it), and what the core tools show exact already. An object's key is read as a string is
//! (D-30(2)). The guest is not changed: the host reads its reply. Every other reader reads the reply as the guest wrote
//! it.

use std::collections::{BTreeSet, HashSet};

use serde::ser::{SerializeMap, SerializeSeq};
use serde::{Serialize, Serializer};
use serde_json::Value;
use specforge_common::remedy::Data;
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
    /// it: JSON as [`Reply`] reads its value; any other text exact when it is exactly what the project holds, else
    /// prose.
    pub(crate) fn text(&self, text: String) -> crate::ModelText {
        match serde_json::from_str::<Value>(&text) {
            Ok(value) => {
                let reply = self.reply(value);
                // A reply a model reads as the guest wrote it keeps the guest's text.
                match crate::for_model(&reply) == reply.value {
                    true => crate::ModelText::Made(text),
                    false => crate::ModelText::of(&reply),
                }
            }
            Err(_) if self.holds(&text) => crate::ModelText::Made(text),
            Err(_) => crate::ModelText::Prose(text),
        }
    }

    /// `value`, an extension's JSON, with the strings in it this project holds.
    pub(crate) fn reply(&self, value: Value) -> Reply {
        let mut exact = BTreeSet::new();
        self.collect(&value, &mut exact);
        Reply { value, exact }
    }

    fn collect(&self, value: &Value, exact: &mut BTreeSet<String>) {
        match value {
            Value::String(text) if self.holds(text) => {
                exact.insert(text.clone());
            }
            Value::Array(items) => items.iter().for_each(|item| self.collect(item, exact)),
            Value::Object(members) => members.values().for_each(|item| self.collect(item, exact)),
            _ => {}
        }
    }
}

/// An extension's JSON reply: written as the guest wrote it, each string the project holds ([`Held`]) as
/// [`Data`], so a model reads it exact and every other string masked ([`crate::for_model`]).
#[derive(Debug, Clone)]
pub(crate) struct Reply {
    value: Value,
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

/// A value of a [`Reply`], its strings in `exact` written as [`Data`].
struct Marked<'a> {
    value: &'a Value,
    exact: &'a BTreeSet<String>,
}

impl Serialize for Marked<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let below = |value| Marked {
            value,
            exact: self.exact,
        };
        match self.value {
            Value::String(text) if self.exact.contains(text) => Data(text).serialize(serializer),
            Value::Array(items) => {
                let mut seq = serializer.serialize_seq(Some(items.len()))?;
                for item in items {
                    seq.serialize_element(&below(item))?;
                }
                seq.end()
            }
            Value::Object(members) => {
                let mut map = serializer.serialize_map(Some(members.len()))?;
                for (key, item) in members {
                    map.serialize_entry(key, &below(item))?;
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

    /// A string that is exactly an id or a file the project holds is exact to a model, at any depth; one that only
    /// holds one, and every other, is masked, a key as a value; a program reads the guest's JSON unchanged.
    #[test]
    fn a_model_reads_what_the_graph_holds_exact_and_the_rest_masked() {
        let value = json!({
            "items": [{"requirement_id": ID, "note": format!("see {ID}"), "file": "spec/ASIAPACIFICSALES2024/a.spec"}],
            "title": format!("Bar {KEY}"),
            KEY: [KEY, 3],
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
        assert_eq!(serde_json::to_value(&reply).unwrap(), value);
        // A text: JSON read as its value, a bare id exact, other text prose.
        let text = held()
            .text(json!({"id": ID, "t": KEY}).to_string())
            .written();
        assert_eq!(
            serde_json::from_str::<Value>(&text).unwrap(),
            json!({"id": ID, "t": "‹masked›"})
        );
        assert_eq!(held().text(ID.to_string()).written(), ID);
        assert_eq!(held().text(format!("a {KEY}")).written(), "a ‹masked›");
    }
}
