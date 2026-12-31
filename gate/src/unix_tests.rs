//! `unix-tests`: the tests gated on one unix. `@rust/test` cannot tell Linux from macOS (ADR 0393 D5), so a test
//! compiled out on this unix but not on another reads as missing there, and `dogfood`, which reads X2 on Linux, runs
//! only on main. This finds such a test in the source facts alone, on a pull request. Pure functions the check calls;
//! each is tested on literal input.

use serde_json::Value;

/// One finding: a test item and the `cfg(…)` that gates it on one unix.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Gated {
    pub id: String,
    pub file: String,
    pub cfg: String,
}

/// The tests of `export` (`specforge export --format graph --kinds item`) a `cfg(…)` of theirs, or of a module around
/// them, gates on one unix ([`names_one_unix`]), in the export's order. An error when the export is of another shape:
/// no `nodes` array, or no test under any `cfg(…)`, which would pass every tree.
pub(crate) fn gated(export: &Value) -> Result<Vec<Gated>, String> {
    let nodes = export["nodes"]
        .as_array()
        .ok_or("the export has no `nodes` array: its shape changed")?;
    let mut read = 0;
    let mut found = Vec::new();
    for node in nodes {
        let fields = &node["fields"];
        if node["kind"] != "item" || fields["test_id"].as_str().is_none() {
            continue;
        }
        let cfgs = fields["attrs"].as_array().into_iter().flatten();
        for cfg in cfgs.filter_map(Value::as_str).filter(|a| is_cfg(a)) {
            read += 1;
            if names_one_unix(cfg) {
                let text = |value: &Value| value.as_str().unwrap_or("?").to_string();
                found.push(Gated {
                    id: text(&node["id"]),
                    file: text(&fields["file"]),
                    cfg: cfg.to_string(),
                });
            }
        }
    }
    if read == 0 {
        return Err("the export holds no test under a `cfg(…)`: its shape changed".into());
    }
    Ok(found)
}

fn is_cfg(attr: &str) -> bool {
    attr.strip_prefix("cfg")
        .is_some_and(|rest| rest.trim_start().starts_with('('))
}

/// Whether the predicate names a `target_…` atom two unix hosts can answer differently: any but `target_family`, and
/// but `target_os = "windows"`, which no unix is.
/// shortcut: the atoms are read, not the predicate, so `any(unix, target_os = "linux")` is refused though every unix
/// holds it; evaluate it as extensions/rust/test/src/cfg.rs does when a real test needs that.
fn names_one_unix(cfg: &str) -> bool {
    // Even pieces are outside the string literals, odd ones are their text.
    let pieces: Vec<&str> = cfg.split('"').collect();
    (0..pieces.len()).step_by(2).any(|at| {
        let code = pieces[at];
        let mut atoms = code
            .split(|c: char| !c.is_alphanumeric() && c != '_')
            .filter(|word| word.starts_with("target_") && *word != "target_family")
            .peekable();
        while let Some(atom) = atoms.next() {
            // The value that follows is the last atom's of the piece.
            let windows = atom == "target_os"
                && atoms.peek().is_none()
                && code.trim_end().ends_with('=')
                && pieces.get(at + 1) == Some(&"windows");
            if !windows {
                return true;
            }
        }
        false
    })
}

#[cfg(test)]
mod tests;
