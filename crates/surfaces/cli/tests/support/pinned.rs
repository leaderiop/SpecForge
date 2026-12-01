//! The pinned declarations of the surviving builtins, read the way the docs checks need them. The name source is
//! `Family::Gsd` while the retired builtins still ship; once they are gone it becomes `BUILTINS`, here and nowhere
//! else (ADR 0394).

use std::collections::BTreeSet;
use std::path::PathBuf;

use specforge_component::builtins::Family;
use specforge_component::committed::key_of;
use specforge_repo_root::repo_root;

/// One surviving builtin and the directory of its pinned describe answers (ADR 0328 D4).
pub struct Pinned {
    pub name: &'static str,
    dir: PathBuf,
}

/// Every surviving builtin, in `Family::Gsd` order.
pub fn surviving() -> Vec<Pinned> {
    let root = repo_root().join("crates/runtime/component/tests/declarations");
    Family::Gsd
        .names()
        .iter()
        .map(|&name| Pinned {
            name,
            dir: root.join(key_of(name)),
        })
        .collect()
}

impl Pinned {
    /// The items of the pinned describe answer `file`. Every pinned declaration holds every category's file with an
    /// `items` array, so a missing file or a missing `items` key (a renamed one) panics instead of reading as no
    /// declaration.
    pub fn items(&self, file: &str) -> Vec<serde_json::Value> {
        self.read(file)["items"]
            .as_array()
            .unwrap_or_else(|| panic!("{}: no `items` array", self.dir.join(file).display()))
            .clone()
    }

    /// The pinned handshake: name, version, peers.
    pub fn handshake(&self) -> serde_json::Value {
        self.read("handshake.json")
    }

    fn read(&self, file: &str) -> serde_json::Value {
        let path = self.dir.join(file);
        let raw =
            std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        serde_json::from_str(&raw).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
    }
}

/// The kinds of `set` an author writes in a `.spec` file: every kind but the facts a collector writes.
pub fn authored_kinds(set: &[Pinned]) -> BTreeSet<String> {
    set.iter()
        .flat_map(|p| p.items("describe_entities.json"))
        .filter(|item| item["writer"] != "collector")
        .map(|item| kind_name(&item).to_string())
        .collect()
}

/// The name a kind is written with: its keyword, else its name (a kind without a keyword is typed by its name).
pub fn kind_name(item: &serde_json::Value) -> &str {
    item["keyword"]
        .as_str()
        .or_else(|| item["name"].as_str())
        .expect("a kind has a keyword or a name")
}
