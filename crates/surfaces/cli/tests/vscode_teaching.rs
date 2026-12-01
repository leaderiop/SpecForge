//! What the VS Code extension teaches agrees with the declarations and the binary: every kind snippet writes a kind
//! `@gsd/core` declares, with its required fields and its enum choices; every "`x` + Tab" the walkthrough teaches
//! expands a snippet; and every snippet as its defaults expand it, like the walkthrough's spec blocks, checks clean on a
//! `@gsd/core` project.

use crate::support::pinned::{kind_name, surviving};
use crate::support::{Cli, TestProject};
use specforge_repo_root::repo_root;
use std::collections::BTreeSet;

/// The core language's own keywords: a snippet that starts with one writes no declared kind.
const STRUCTURAL: [&str; 4] = ["spec", "use", "ref", "defaults"];

fn read(path: &str) -> String {
    std::fs::read_to_string(repo_root().join(path)).unwrap_or_else(|e| panic!("{path}: {e}"))
}

fn snippets() -> serde_json::Value {
    serde_json::from_str(&read("integrations/vscode/snippets/specforge.json"))
        .expect("valid snippets JSON")
}

/// The kinds `@gsd/core` declares, as its pinned describe answer lists them.
fn gsd_kinds() -> Vec<serde_json::Value> {
    surviving()
        .into_iter()
        .find(|p| p.name == "@gsd/core")
        .expect("@gsd/core is a surviving builtin")
        .items("describe_entities.json")
}

/// A snippet's body as lines (VS Code takes a string or a list of strings).
fn body_lines(snippet: &serde_json::Value) -> Vec<String> {
    match &snippet["body"] {
        serde_json::Value::String(line) => vec![line.clone()],
        body => body
            .as_array()
            .into_iter()
            .flatten()
            .map(|l| l.as_str().expect("a body line").to_string())
            .collect(),
    }
}

/// The choices of a `${n|a,b|}` placeholder, else `None`.
fn choices(value: &str) -> Option<Vec<String>> {
    let inner = value.strip_prefix("${")?.strip_suffix('}')?;
    let list = &inner[inner.find('|')? + 1..inner.rfind('|')?];
    Some(list.split(',').map(str::to_string).collect())
}

/// What is wrong with the kind snippets against `kinds` (a builtin's describe items): a kind it does not declare or
/// that a collector writes, a field it does not declare or that no author writes, a required field left out, a
/// choice list that is not the field's enum, and fewer than four kind snippets or none for milestone, phase and
/// requirement.
fn snippet_problems(snippets: &serde_json::Value, kinds: &[serde_json::Value]) -> Vec<String> {
    if kinds.is_empty() {
        return vec!["no declared kind to check the snippets against".to_string()];
    }
    let mut problems = Vec::new();
    let mut written = BTreeSet::new();
    for (name, snippet) in snippets.as_object().expect("snippets are an object") {
        let lines = body_lines(snippet);
        let Some(keyword) = lines.first().and_then(|l| l.split_whitespace().next()) else {
            problems.push(format!("{name}: an empty body"));
            continue;
        };
        if STRUCTURAL.contains(&keyword) {
            continue;
        }
        let Some(kind) = kinds
            .iter()
            .find(|k| kind_name(k) == keyword && k["writer"] != "collector")
        else {
            problems.push(format!("{name}: `{keyword}` is no kind an author writes"));
            continue;
        };
        written.insert(keyword.to_string());
        let fields = kind["fields"].as_array().cloned().unwrap_or_default();
        let mut set = BTreeSet::new();
        for line in &lines[1..] {
            let line = line.trim();
            if line.is_empty() || line == "}" {
                continue;
            }
            let (field, value) = line.split_once(char::is_whitespace).unwrap_or((line, ""));
            set.insert(field.to_string());
            let Some(declared) = fields.iter().find(|f| f["name"] == field) else {
                problems.push(format!("{name}: `{keyword}` declares no field `{field}`"));
                continue;
            };
            if !declared["writer"].is_null() {
                problems.push(format!("{name}: no author writes `{keyword}.{field}`"));
            }
            if let Some(offered) = choices(value.trim()) {
                let values: Vec<String> = declared["enum_values"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|v| v.as_str().map(str::to_string))
                    .collect();
                if offered != values {
                    problems.push(format!(
                        "{name}: `{field}` offers {offered:?}, the declaration {values:?}"
                    ));
                }
            }
        }
        for field in fields.iter().filter(|f| f["required"] == true) {
            let field = field["name"].as_str().expect("a field name");
            if !set.contains(field) {
                problems.push(format!("{name}: required field `{field}` is missing"));
            }
        }
    }
    if written.len() < 4 {
        problems.push(format!(
            "only {} kind snippet(s): {written:?}",
            written.len()
        ));
    }
    for kind in ["milestone", "phase", "requirement"] {
        if !written.contains(kind) {
            problems.push(format!("no snippet writes a {kind}"));
        }
    }
    problems
}

/// Every prefix `text` teaches as "`x` + Tab".
fn taught_prefixes(text: &str) -> Vec<String> {
    text.match_indices("` + Tab")
        .filter_map(|(at, _)| {
            let before = &text[..at];
            Some(before[before.rfind('`')? + 1..].to_string())
        })
        .collect()
}

/// Each "`x` + Tab" in `texts` (name, text) whose `x` is no snippet prefix.
fn prefix_problems(texts: &[(String, String)], prefixes: &BTreeSet<String>) -> Vec<String> {
    texts
        .iter()
        .flat_map(|(name, text)| {
            taught_prefixes(text)
                .into_iter()
                .filter(|p| !prefixes.contains(p))
                .map(move |p| format!("{name}: `{p}` + Tab expands no snippet"))
        })
        .collect()
}

fn snippet_prefixes() -> BTreeSet<String> {
    snippets()
        .as_object()
        .expect("snippets are an object")
        .values()
        .flat_map(|s| match &s["prefix"] {
            serde_json::Value::String(p) => vec![p.clone()],
            list => list
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|p| p.as_str().map(str::to_string))
                .collect(),
        })
        .collect()
}

/// The walkthrough's markdown steps, in file order: (path, text).
fn walkthrough_steps() -> Vec<(String, String)> {
    let dir = repo_root().join("integrations/vscode/media/walkthrough");
    let mut steps: Vec<_> = std::fs::read_dir(&dir)
        .expect("the walkthrough media")
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().and_then(|e| e.to_str()) == Some("md"))
        .map(|p| {
            let text = std::fs::read_to_string(&p).expect("read a walkthrough step");
            (
                format!("walkthrough/{}", p.file_name().unwrap().to_string_lossy()),
                text,
            )
        })
        .collect();
    steps.sort();
    steps
}

/// What the walkthrough tells a reader: its markdown steps and each step's description in package.json.
fn walkthrough_texts() -> Vec<(String, String)> {
    let manifest: serde_json::Value =
        serde_json::from_str(&read("integrations/vscode/package.json"))
            .expect("valid package.json");
    let mut texts = walkthrough_steps();
    for walkthrough in manifest["contributes"]["walkthroughs"]
        .as_array()
        .expect("walkthroughs")
    {
        for step in walkthrough["steps"].as_array().expect("steps") {
            let id = step["id"].as_str().expect("a step id");
            let description = step["description"].as_str().expect("a description");
            texts.push((format!("package.json step {id}"), description.to_string()));
        }
    }
    texts
}

/// The body of every ```specforge or ```spec fence in `text`.
fn spec_blocks(text: &str) -> Vec<String> {
    let mut blocks = Vec::new();
    let mut open: Option<Vec<&str>> = None;
    for line in text.lines() {
        match (&mut open, line.trim_end()) {
            (None, "```specforge" | "```spec") => open = Some(Vec::new()),
            (Some(body), "```") => {
                blocks.push(body.join("\n"));
                open = None;
            }
            (Some(body), _) => body.push(line),
            (None, _) => {}
        }
    }
    blocks
}

#[test]
fn snippets_write_the_kinds_gsd_core_declares() {
    let problems = snippet_problems(&snippets(), &gsd_kinds());
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

#[test]
fn snippet_check_fails_on_an_empty_declaration_set() {
    assert!(!snippet_problems(&snippets(), &[]).is_empty());
}

#[test]
fn snippet_check_catches_a_missing_required_field() {
    let mut planted = snippets();
    let body = planted["Requirement"]["body"]
        .as_array_mut()
        .expect("the requirement snippet's body");
    body.retain(|line| !line.as_str().unwrap().trim_start().starts_with("category"));
    let problems = snippet_problems(&planted, &gsd_kinds());
    assert!(
        problems.iter().any(|p| p.contains("`category` is missing")),
        "{problems:?}"
    );
}

#[test]
fn every_prefix_the_walkthrough_teaches_is_a_snippet_prefix() {
    let texts = walkthrough_texts();
    let taught: usize = texts.iter().map(|(_, t)| taught_prefixes(t).len()).sum();
    assert!(taught >= 4, "the walkthrough teaches {taught} prefix(es)");
    let problems = prefix_problems(&texts, &snippet_prefixes());
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

#[test]
fn a_taught_prefix_without_a_snippet_is_caught() {
    let texts = vec![(
        "planted".to_string(),
        "Type `zzz` + Tab for nothing.".to_string(),
    )];
    assert_eq!(prefix_problems(&texts, &snippet_prefixes()).len(), 1);
}

/// Every spec block of the walkthrough, written together into one file of a fresh `@gsd/core` project, checks with
/// no error.
#[test]
fn walkthrough_spec_blocks_check_clean_on_a_gsd_project() {
    let blocks: Vec<String> = walkthrough_steps()
        .iter()
        .flat_map(|(_, text)| spec_blocks(text))
        .collect();
    assert!(
        blocks.len() >= 2,
        "the walkthrough shows {} spec block(s)",
        blocks.len()
    );
    let project = TestProject::new()
        .enabling(&["@specforge/checks", "@gsd/core"])
        .file("spec/walkthrough.spec", blocks.join("\n\n") + "\n");
    let check = Cli::on(&project).document(&["check"]);
    let errors: Vec<_> = check
        .json
        .as_array()
        .expect("check lists its diagnostics")
        .iter()
        .filter(|d| d["severity"] == "Error")
        .collect();
    assert!(errors.is_empty(), "{errors:#?}");
    assert_eq!(check.code, 0, "{}", check.stderr);
}

/// `body` as VS Code inserts it when the user takes every default: `${n:default}` gives its default, `${n|a,b|}` its
/// first choice and `${TM_FILENAME_BASE}` the file's base name `base`.
fn expand(body: &str, base: &str) -> String {
    let mut text = body.replace("${TM_FILENAME_BASE}", base);
    // The last `${` opens a placeholder with none inside it, so nested defaults expand from the inside out.
    while let Some(start) = text.rfind("${") {
        let end = start + text[start..].find('}').expect("a closed placeholder");
        let inner = &text[start + 2..end];
        let rest = inner.trim_start_matches(|c: char| c.is_ascii_digit());
        let value = match rest.chars().next() {
            Some(':') => rest[1..].to_string(),
            Some('|') => rest[1..]
                .split([',', '|'])
                .next()
                .unwrap_or_default()
                .to_string(),
            _ => panic!("`${{{inner}}}` is no tab stop with a default"),
        };
        text.replace_range(start..=end, &value);
    }
    text
}

/// The errors `check` reports when every snippet of `snippets`, expanded with its defaults, is written into one file
/// of a fresh `@gsd/core` project. A `use` is not standalone: the two `use` snippets import `entity_id` from
/// `path/to/module`, so the project holds that module too, under the spec root `init` writes.
fn expanded_snippet_errors(snippets: &serde_json::Value) -> Vec<serde_json::Value> {
    let expanded: Vec<String> = snippets
        .as_object()
        .expect("snippets are an object")
        .values()
        .map(|s| expand(&body_lines(s).join("\n"), "snippets"))
        .collect();
    let project = TestProject::new()
        .enabling(&["@specforge/checks", "@gsd/core"])
        .config(|c| c["spec_root"] = "spec".into())
        .file("spec/snippets.spec", expanded.join("\n\n") + "\n")
        .file(
            "spec/path/to/module.spec",
            "milestone entity_id \"Imported\" {\n  goal \"What the use snippets import\"\n}\n",
        );
    let check = Cli::on(&project).document(&["check"]);
    check
        .json
        .as_array()
        .expect("check lists its diagnostics")
        .iter()
        .filter(|d| d["severity"] == "Error")
        .cloned()
        .collect()
}

#[test]
fn expand_takes_each_default_and_each_first_choice() {
    assert_eq!(
        expand(
            "spec \"${1:${TM_FILENAME_BASE}}\" ${2|v1,v2|} ${3:a}.${4:b}",
            "f"
        ),
        "spec \"f\" v1 a.b"
    );
}

/// Every snippet, expanded as a user who takes every default gets it, checks with no error.
#[test]
fn every_snippet_expanded_with_its_defaults_checks_clean() {
    let snippets = snippets();
    let count = snippets.as_object().expect("snippets are an object").len();
    assert!(count >= 8, "only {count} snippet(s)");
    let errors = expanded_snippet_errors(&snippets);
    assert!(errors.is_empty(), "{errors:#?}");
}

#[test]
fn a_snippet_that_does_not_parse_is_caught() {
    let mut planted = snippets();
    planted.as_object_mut().expect("snippets are an object").insert(
        "Planted".to_string(),
        serde_json::json!({"prefix": ["zzz"], "body": ["ref ${1:ref_id} \"${2:Title}\" {", "}"]}),
    );
    let errors = expanded_snippet_errors(&planted);
    assert!(errors.iter().any(|d| d["code"] == "E001"), "{errors:#?}");
}
