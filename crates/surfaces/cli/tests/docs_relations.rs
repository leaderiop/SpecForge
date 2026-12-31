//! The relations the docs state follow the surviving builtins' declarations (ADR 0150): the quick reference
//! generates them from the pinned declarations, and refuses to generate from none.

use std::collections::{BTreeMap, BTreeSet};

use specforge_repo_root::repo_root;

use crate::support::pinned::{Pinned, kind_name, surviving};

const BEGIN: &str = "<!-- relations:begin (generated: SPECFORGE_BLESS=1 cargo nextest run -p specforge-cli -E 'test(the_quick_reference_relations_are_generated)'; never edit by hand) -->";
const END: &str = "<!-- relations:end -->";

/// One field of a builtin kind, as its pinned declaration says it.
struct Field {
    name: String,
    /// `identifier`, `date`, `enum: a, b` or `None` for the types the lists leave bare.
    note: Option<String>,
    required: bool,
    target: Option<String>,
    edge: Option<String>,
    inverse_of: Option<String>,
    derived: bool,
    /// The extension an enhancement field comes from.
    enhanced_by: Option<String>,
}

struct Kind {
    extension: String,
    keyword: String,
    description: String,
    /// Written by a collector from what it observed, never typed in a `.spec` file.
    collected: bool,
    fields: BTreeMap<String, Field>,
}

fn field(value: &serde_json::Value, enhanced_by: Option<&str>) -> Field {
    let text = |key: &str| value[key].as_str().map(str::to_string);
    let note = match value["field_type"].as_str() {
        Some("identifier") => Some("identifier".to_string()),
        Some("date") => Some("date".to_string()),
        Some("enum") => Some(format!(
            "enum: {}",
            value["enum_values"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|v| v.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        )),
        _ => None,
    };
    let reference = value["field_type"]
        .as_str()
        .is_some_and(|t| t.starts_with("reference"));
    Field {
        name: text("name").expect("field name"),
        note,
        required: value["required"].as_bool().unwrap_or(false),
        target: text("target_kind").filter(|_| reference),
        edge: text("edge"),
        inverse_of: text("inverse_of"),
        derived: value.get("derived_from").is_some_and(|d| !d.is_null()),
        enhanced_by: enhanced_by.map(str::to_string),
    }
}

/// Every kind of `set` (by builtin, then keyword) with its own, shared and enhancement fields.
fn kinds(set: &[Pinned]) -> Vec<Kind> {
    let mut kinds: Vec<Kind> = Vec::new();
    let mut shared = Vec::new();
    for builtin in set {
        shared.extend(builtin.items("describe_shared_fields.json"));
        let mut own: Vec<Kind> = builtin
            .items("describe_entities.json")
            .iter()
            .map(|item| Kind {
                extension: builtin.name.to_string(),
                keyword: kind_name(item).to_string(),
                description: qualified_codes(
                    item["description"].as_str().unwrap_or_default(),
                    builtin.name,
                ),
                collected: item["writer"] == "collector",
                fields: item["fields"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .map(|f| (f["name"].as_str().unwrap().to_string(), field(f, None)))
                    .collect(),
            })
            .collect();
        own.sort_by(|a, b| a.keyword.cmp(&b.keyword));
        kinds.extend(own);
    }
    for builtin in set {
        for item in builtin.items("describe_enhancements.json") {
            let target = item["target_kind"].as_str().expect("enhanced kind");
            let kind = kinds
                .iter_mut()
                .find(|k| k.keyword == target)
                .expect("an enhancement of a builtin kind");
            for f in item["fields"].as_array().into_iter().flatten() {
                let enhanced = (kind.extension != builtin.name).then_some(builtin.name);
                kind.fields
                    .insert(f["name"].as_str().unwrap().to_string(), field(f, enhanced));
            }
        }
    }
    for kind in &mut kinds {
        for f in &shared {
            kind.fields
                .entry(f["name"].as_str().unwrap().to_string())
                .or_insert_with(|| field(f, None));
        }
    }
    kinds
}

/// `text` with each code the core catalog does not know written as the host prints it for `builtin` (`code/W104`,
/// ADR 0286): a builtin's description cites its own local codes bare.
fn qualified_codes(text: &str, builtin: &str) -> String {
    let b = text.as_bytes();
    let word = |i: usize| {
        b.get(i)
            .is_some_and(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'/'))
    };
    let mut out = String::new();
    let mut last = 0;
    for i in 0..b.len() {
        let Some(code) = text.get(i..i + 4) else {
            continue;
        };
        let shaped =
            matches!(b[i], b'E' | b'W' | b'I') && code[1..].bytes().all(|d| d.is_ascii_digit());
        if shaped
            && !(i > 0 && word(i - 1))
            && !word(i + 4)
            && specforge_diagnostics::lookup(code).is_none()
        {
            out += &text[last..i];
            out += &specforge_diagnostics::qualify(builtin, code);
            last = i + 4;
        }
    }
    out + &text[last..]
}

fn listed(field: &Field) -> String {
    match &field.note {
        Some(note) => format!("`{}` ({note})", field.name),
        None => format!("`{}`", field.name),
    }
}

/// The generated block of `docs/quick-reference.md` for `set`: every kind's fields and relations, then the table of
/// owning fields (ADR 0150). The problems when the read is vacuous: an empty set or no kind read.
fn render(set: &[Pinned]) -> Result<String, Vec<String>> {
    let kinds = kinds(set);
    let mut problems = Vec::new();
    if set.is_empty() {
        problems.push("no builtin to read".to_string());
    }
    if kinds.is_empty() {
        problems.push("no kind read".to_string());
    }
    if !problems.is_empty() {
        return Err(problems);
    }
    let mut out = String::new();
    let mut table = String::new();
    let mut written: BTreeSet<&str> = BTreeSet::new();
    for kind in &kinds {
        let plain = |required: bool| -> String {
            kind.fields
                .values()
                .filter(|f| f.name != "title" && f.required == required)
                .map(listed)
                .collect::<Vec<_>>()
                .join(", ")
        };
        let writes: Vec<String> = kind
            .fields
            .values()
            .filter_map(|f| {
                let target = f.target.as_deref()?;
                let edge = f
                    .edge
                    .as_deref()
                    .map(|e| format!(" (`{e}`)"))
                    .unwrap_or_default();
                let mut marks = String::new();
                if let Some(ext) = &f.enhanced_by {
                    marks += &format!(" (from {ext})");
                }
                if f.derived {
                    marks += " (derived)";
                }
                Some(format!("`{}` → {target}{edge}{marks}", f.name))
            })
            .collect();
        let mut other_side = Vec::new();
        for owner in kinds.iter().filter(|o| o.keyword != kind.keyword) {
            for f in owner.fields.values() {
                if f.target.as_deref() == Some(kind.keyword.as_str()) {
                    let mut notes = Vec::new();
                    if let Some(edge) = &f.edge {
                        notes.push(format!("`{edge}`"));
                    }
                    if let Some(read) = &f.inverse_of {
                        notes.push(format!("read here as `{read}`"));
                    }
                    let notes = if notes.is_empty() {
                        String::new()
                    } else {
                        format!(" ({})", notes.join(", "))
                    };
                    other_side.push(format!("{} `{}`{notes}", owner.keyword, f.name));
                }
            }
        }
        let collected = if kind.collected {
            " (collector-written)"
        } else {
            ""
        };
        out += &format!(
            "### {}\n> {} — {}{collected}\n\n",
            kind.keyword, kind.extension, kind.description
        );
        for (label, list) in [("Required", plain(true)), ("Optional", plain(false))] {
            if !list.is_empty() {
                out += &format!("{label}: {list}\n");
            }
        }
        if !writes.is_empty() {
            out += &format!("Writes: {}\n", writes.join(", "));
        }
        if !other_side.is_empty() {
            out += &format!(
                "Written on the other side (derived, never a field here): {}\n",
                other_side.join(", ")
            );
        }
        out += "\n";
        for f in kind.fields.values() {
            if let Some(target) = &f.target {
                let edge = f.edge.as_deref().unwrap_or("");
                let from = f.enhanced_by.as_deref().unwrap_or(&kind.extension);
                table += &format!(
                    "| `{}.{}` | {} | {target} | {} | {from} |\n",
                    kind.keyword,
                    f.name,
                    kind.keyword,
                    if edge.is_empty() {
                        String::new()
                    } else {
                        format!("`{edge}`")
                    },
                );
                written.extend(f.edge.as_deref());
            }
        }
    }
    let unwritten: BTreeSet<String> = set
        .iter()
        .flat_map(|builtin| builtin.items("describe_edges.json"))
        .filter_map(|e| e["label"].as_str().map(str::to_string))
        .filter(|label| !written.contains(label.as_str()))
        .collect();
    out += "### Relations\n\nA relation is written on its owning field only; the other side is derived (ADR 0150).\n\n";
    out += "| Owning field | From | To | Edge type | Extension |\n|---|---|---|---|---|\n";
    out += &table;
    out += &format!(
        "\nEdge types no field writes: {}.\n",
        unwritten
            .iter()
            .map(|e| format!("`{e}`"))
            .collect::<Vec<_>>()
            .join(", ")
    );
    Ok(out)
}

#[test]
fn the_quick_reference_relations_are_generated() {
    let path = repo_root().join("docs/quick-reference.md");
    let text = std::fs::read_to_string(&path).expect("docs/quick-reference.md");
    let (begin, end) = (
        text.find("<!-- relations:begin").expect("the begin marker"),
        text.find(END).expect("the end marker"),
    );
    let body = begin + text[begin..].find('\n').unwrap() + 1;
    let expected =
        render(&surviving()).unwrap_or_else(|problems| panic!("{}", problems.join("\n")));
    if specforge_repo_root::bless() {
        let rewritten = format!("{}{BEGIN}\n{expected}{}", &text[..begin], &text[end..]);
        std::fs::write(&path, rewritten).unwrap();
        return;
    }
    assert!(
        text[body..end] == expected,
        "the generated block of docs/quick-reference.md was edited by hand or is stale: run with SPECFORGE_BLESS=1"
    );
}

/// The hand-written lead-in above the generated block names the builtins that declare kinds in the order the block
/// lists them (the `BUILTINS` order).
#[test]
fn the_quick_reference_lead_in_names_the_builtins_in_the_block_order() {
    let text = std::fs::read_to_string(repo_root().join("docs/quick-reference.md")).unwrap();
    let begin = text.find("<!-- relations:begin").expect("the begin marker");
    let lead_in = &text[text[..begin]
        .rfind("\n---\n")
        .expect("the rule above the lead-in")..begin];
    let mut block: Vec<String> = kinds(&surviving())
        .into_iter()
        .map(|k| k.extension)
        .collect();
    block.dedup();
    let mut named = block.clone();
    named.sort_by_key(|name| {
        lead_in
            .find(&format!("`{name}`"))
            .unwrap_or_else(|| panic!("the lead-in does not name `{name}`"))
    });
    assert_eq!(
        named, block,
        "the lead-in names the builtins out of the block's order"
    );
}

#[test]
fn the_quick_reference_relations_fail_on_an_empty_declaration_set() {
    let problems = render(&[]).expect_err("an empty declaration set generates nothing");
    assert!(!problems.is_empty());
}
