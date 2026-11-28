//! The docs' claims about the builtins are derived: the entity-kind count, the inventory's At a glance rows and the
//! edge tables and their headings are recomputed from the surviving builtins' pinned declarations
//! (`support::pinned`), so they cannot rot when a builtin adds a kind or an edge. Each check is a pure function that
//! reports a problem when it has nothing to read, so it cannot pass on an empty declaration set.

use crate::support::pinned::{Pinned, authored_kinds, surviving};
use specforge_repo_root::repo_root;
use std::collections::{BTreeMap, BTreeSet};

fn read(file: &str) -> String {
    std::fs::read_to_string(repo_root().join(file)).unwrap_or_else(|e| panic!("{file}: {e}"))
}

/// Backticked names joined as prose: `a`, `b` and `c`.
fn joined(names: &[&str]) -> String {
    let ticked: Vec<String> = names.iter().map(|n| format!("`{n}`")).collect();
    match ticked.split_last() {
        None => String::new(),
        Some((last, [])) => last.clone(),
        Some((last, rest)) => format!("{} and {last}", rest.join(", ")),
    }
}

/// The entity model states the authored-kind count, the builtins that declare those kinds, and the total with the
/// two structural kinds (`spec`, `ref`).
fn count_problems(set: &[Pinned], doc: &str) -> Vec<String> {
    let count = authored_kinds(set).len();
    if count == 0 {
        return vec!["no builtin of the set declares a kind an author writes".to_string()];
    }
    let declarers: Vec<&str> = set
        .iter()
        .filter(|p| !authored_kinds(std::slice::from_ref(*p)).is_empty())
        .map(|p| p.name)
        .collect();
    [
        format!("{count}, declared by {}", joined(&declarers)),
        format!("= {} entity kinds", 2 + count),
    ]
    .into_iter()
    .filter(|claim| !doc.contains(claim.as_str()))
    .map(|claim| format!("docs/entity-model.md must say '{claim}'"))
    .collect()
}

/// One declared edge type: the builtin that declares it and the kinds it joins (`None` for an end it leaves open).
struct DeclaredEdge {
    builtin: &'static str,
    source: Option<String>,
    target: Option<String>,
}

/// Every edge type `set` declares, by label.
fn declared_edges(set: &[Pinned]) -> BTreeMap<String, DeclaredEdge> {
    let mut edges = BTreeMap::new();
    for pinned in set {
        for item in pinned.items("describe_edges.json") {
            let kind = |key: &str| item[key].as_str().map(str::to_string);
            edges.insert(
                item["label"].as_str().expect("edge label").to_string(),
                DeclaredEdge {
                    builtin: pinned.name,
                    source: kind("source_kind"),
                    target: kind("target_kind"),
                },
            );
        }
    }
    edges
}

const GLANCE: [&str; 4] = ["Extension", "Kinds", "Edge types", "Peers"];

/// The row the pins give `pinned` in the At a glance table.
fn glance_row(pinned: &Pinned, edges: &BTreeMap<String, DeclaredEdge>) -> Vec<String> {
    let authored = authored_kinds(std::slice::from_ref(pinned)).len();
    let collected = pinned
        .items("describe_entities.json")
        .iter()
        .filter(|item| item["writer"] == "collector")
        .count();
    let kinds = match (authored, collected) {
        (a, 0) => a.to_string(),
        (0, c) => format!("{c} (collector-written)"),
        (a, c) => format!("{a} + {c} (collector-written)"),
    };
    let declared = edges.values().filter(|e| e.builtin == pinned.name).count();
    let peers: Vec<String> = pinned.handshake()["peer_dependencies"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|peer| {
            let need = if peer["optional"] == true {
                "optional"
            } else {
                "required"
            };
            format!("`{}` ({need})", peer["name"].as_str().expect("peer name"))
        })
        .collect();
    let peers = if peers.is_empty() {
        "none".to_string()
    } else {
        peers.join(", ")
    };
    vec![
        format!("`{}`", pinned.name),
        kinds,
        declared.to_string(),
        peers,
    ]
}

/// The inventory's At a glance table holds exactly one row per builtin of the set, each as the pins give it, and
/// no row for a builtin outside the set.
fn glance_problems(set: &[Pinned], page: &str) -> Vec<String> {
    let mut problems = Vec::new();
    if set.is_empty() {
        problems.push("no builtin to hold the At a glance table to".to_string());
    }
    let Some(heading) = page.lines().position(|l| l == "## At a glance") else {
        problems.push("docs/extension-inventory.md has no `## At a glance` section".to_string());
        return problems;
    };
    let Some((_, _, rows)) = tables(page)
        .into_iter()
        .find(|(line, header, _)| *line > heading && header.iter().map(String::as_str).eq(GLANCE))
    else {
        problems.push(format!(
            "`## At a glance` has no table headed {}",
            GLANCE.join(" | ")
        ));
        return problems;
    };
    let edges = declared_edges(set);
    for pinned in set {
        let expected = glance_row(pinned, &edges);
        let found: Vec<&Row> = rows
            .iter()
            .filter(|(_, row)| row[0] == expected[0])
            .collect();
        match found.as_slice() {
            [(line, row)] if *row != expected => problems.push(format!(
                "docs/extension-inventory.md:{line}: the row says {row:?}, the pins say {expected:?}"
            )),
            [_] => {}
            _ => problems.push(format!(
                "At a glance has {} rows for {}, not one",
                found.len(),
                expected[0]
            )),
        }
    }
    for (line, row) in &rows {
        if !set.iter().any(|p| row[0] == format!("`{}`", p.name)) {
            problems.push(format!(
                "docs/extension-inventory.md:{line}: {} is no surviving builtin",
                row[0]
            ));
        }
    }
    problems
}

/// The backticked tokens of a markdown cell.
fn backticked(cell: &str) -> Vec<&str> {
    cell.split('`').skip(1).step_by(2).collect()
}

/// A cell that names exactly one kind (`` `requirement` ``, `phase (gsd)`, `[item](x.md)`); `None` for `a/b`, `any`
/// and prose.
fn single_kind(cell: &str) -> Option<String> {
    let cell = cell.trim();
    let cell = match cell.strip_prefix('[') {
        Some(link) => link.split(']').next()?,
        None => cell,
    };
    let cell = cell.trim_matches('`');
    let word = cell.split(" (").next()?;
    (!word.is_empty()
        && word
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '-')
        && word != "any")
        .then(|| word.to_string())
}

/// A markdown table row: its line number and cells.
type Row = (usize, Vec<String>);

/// The markdown tables of `text`: (line of the header, header cells, rows).
fn tables(text: &str) -> Vec<(usize, Vec<String>, Vec<Row>)> {
    let cells = |line: &str| -> Vec<String> {
        line.trim()
            .trim_matches('|')
            .split('|')
            .map(|cell| cell.trim().to_string())
            .collect()
    };
    let lines: Vec<&str> = text.lines().collect();
    let mut found = Vec::new();
    let mut at = 0;
    while at < lines.len() {
        let is_table = lines[at].trim_start().starts_with('|')
            && lines
                .get(at + 1)
                .is_some_and(|next| next.trim_start().starts_with("|-") || next.contains("---"));
        if !is_table {
            at += 1;
            continue;
        }
        let header = cells(lines[at]);
        let mut rows = Vec::new();
        let mut row = at + 2;
        while row < lines.len() && lines[row].trim_start().starts_with('|') {
            rows.push((row + 1, cells(lines[row])));
            row += 1;
        }
        found.push((at + 1, header, rows));
        at = row;
    }
    found
}

/// The docs name the edge types the set declares, in the direction it declares them: a cell in an `Edge` column is a
/// declared label, an entity page's outgoing and incoming rows match the label's kinds, `Creates `X` edges` names a
/// declared label, a `### <builtin> Edges (N)` heading names a builtin of the set and counts its declared labels, and
/// the entity model has that heading for every builtin that declares an edge.
fn edge_problems(set: &[Pinned], files: &[(String, String)]) -> Vec<String> {
    let edges = declared_edges(set);
    let mut problems = Vec::new();
    if edges.is_empty() {
        problems.push("no builtin of the set declares an edge type".to_string());
    }
    let mut headed = BTreeSet::new();
    for (file, text) in files {
        let page_kind = file
            .strip_prefix("docs/entities/")
            .map(|page| page.trim_end_matches(".md").replace('-', "_"));

        for (_, header, rows) in tables(text) {
            let column = |name: &str| header.iter().position(|h| h == name);
            let Some(edge_col) = header.iter().position(|h| h.contains("Edge")) else {
                continue;
            };
            for (line, row) in rows {
                let Some(cell) = row.get(edge_col) else {
                    continue;
                };
                for label in backticked(cell) {
                    let Some(edge) = edges.get(label) else {
                        problems.push(format!("{file}:{line}: `{label}` is no declared edge type"));
                        continue;
                    };
                    // (direction, the other end's kind) as the row states it.
                    let stated = if let (Some(dir), Some(entity)) =
                        (column("Direction"), column("Entity"))
                    {
                        row.get(dir)
                            .zip(row.get(entity))
                            .map(|(d, e)| (d.as_str() == "outgoing", single_kind(e)))
                    } else if let Some(to) = column("To").filter(|_| page_kind.is_some()) {
                        row.get(to).map(|e| (true, single_kind(e)))
                    } else if let Some(from) = column("From").filter(|_| page_kind.is_some()) {
                        row.get(from).map(|e| (false, single_kind(e)))
                    } else {
                        None
                    };
                    let (Some(page), Some((outgoing, other))) = (&page_kind, stated) else {
                        // A table of a builtin's edges: both ends are columns.
                        let (from, to) = (
                            column("From").or(column("Source")),
                            column("To").or(column("Target")),
                        );
                        if let (Some(from), Some(to)) = (from, to)
                            && let (Some(f), Some(t)) = (
                                row.get(from).and_then(|c| single_kind(c)),
                                row.get(to).and_then(|c| single_kind(c)),
                            )
                            && let (Some(source), Some(target)) = (&edge.source, &edge.target)
                            && (&f, &t) != (source, target)
                        {
                            problems.push(format!(
                                "{file}:{line}: `{label}` joins {source} -> {target}, the row says {f} -> {t}"
                            ));
                        }
                        continue;
                    };
                    let (Some(source), Some(target), Some(other)) =
                        (&edge.source, &edge.target, other)
                    else {
                        continue;
                    };
                    let (here, there) = if outgoing {
                        (source, target)
                    } else {
                        (target, source)
                    };
                    if here != page || *there != other {
                        problems.push(format!(
                            "{file}:{line}: `{label}` is {source} -> {target}; the {} row of `{page}` says the other end is `{other}`",
                            if outgoing { "outgoing" } else { "incoming" }
                        ));
                    }
                }
            }
        }

        for (index, line) in text.lines().enumerate() {
            let mut rest = line;
            while let Some(at) = rest.find("Creates `") {
                rest = &rest[at + "Creates `".len()..];
                let label = rest.split('`').next().unwrap_or_default();
                if !edges.contains_key(label) {
                    problems.push(format!(
                        "{file}:{}: `Creates `{label}` edges` names no declared edge type",
                        index + 1
                    ));
                }
            }
            if let Some(heading) = line.strip_prefix("### ")
                && let Some((builtin, count)) = heading.split_once(" Edges (")
                && builtin.starts_with('@')
                && let Ok(count) = count.trim_end_matches(')').parse::<usize>()
            {
                if !set.iter().any(|p| p.name == builtin) {
                    problems.push(format!(
                        "{file}:{}: {builtin} is no builtin of the set",
                        index + 1
                    ));
                    continue;
                }
                let declared = edges.values().filter(|e| e.builtin == builtin).count();
                if declared != count {
                    problems.push(format!(
                        "{file}:{}: {builtin} declares {declared} edge types, the heading says {count}",
                        index + 1
                    ));
                }
                if file == "docs/entity-model.md" {
                    headed.insert(builtin.to_string());
                }
            }
        }
    }
    for pinned in set {
        if edges.values().any(|e| e.builtin == pinned.name) && !headed.contains(pinned.name) {
            problems.push(format!(
                "docs/entity-model.md has no `### {} Edges (N)` heading",
                pinned.name
            ));
        }
    }
    problems
}

/// The files that name edge types: the entity model, the inventory and every entity page.
fn edge_docs() -> Vec<(String, String)> {
    let mut files = vec![
        "docs/entity-model.md".to_string(),
        "docs/extension-inventory.md".to_string(),
    ];
    for entry in std::fs::read_dir(repo_root().join("docs/entities")).expect("docs/entities") {
        let path = entry.unwrap().path();
        if path.extension().is_some_and(|e| e == "md") {
            files.push(format!(
                "docs/entities/{}",
                path.file_name().unwrap().to_string_lossy()
            ));
        }
    }
    files
        .into_iter()
        .map(|file| {
            let text = read(&file);
            (file, text)
        })
        .collect()
}

#[test]
fn entity_model_doc_count_matches_the_surviving_builtins() {
    let problems = count_problems(&surviving(), &read("docs/entity-model.md"));
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

#[test]
fn entity_model_doc_count_fails_on_an_empty_declaration_set() {
    let doc = read("docs/entity-model.md");
    assert!(!count_problems(&[], &doc).is_empty());
    let collectors: Vec<Pinned> = surviving()
        .into_iter()
        .filter(|p| p.name == "@code/core")
        .collect();
    assert!(!count_problems(&collectors, &doc).is_empty());
}

#[test]
fn the_inventory_glance_table_matches_the_pins() {
    let problems = glance_problems(&surviving(), &read("docs/extension-inventory.md"));
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

#[test]
fn the_inventory_glance_table_fails_on_an_empty_declaration_set() {
    assert!(!glance_problems(&[], &read("docs/extension-inventory.md")).is_empty());
}

#[test]
fn the_entity_docs_name_declared_edge_types() {
    let problems = edge_problems(&surviving(), &edge_docs());
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

#[test]
fn the_entity_docs_edge_check_fails_on_an_empty_declaration_set() {
    assert!(!edge_problems(&[], &edge_docs()).is_empty());
}
