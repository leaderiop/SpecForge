//! The shipped schema of `specforge.json` declares exactly what the host reads, at every depth (ADR 0230: what it
//! declares is what a snippet may show, `config_schema::declares`). The schema is walked, not listed: every member it
//! declares (a property, an array's item, a map's value, through `$ref` and `oneOf`) changes what the host's readers give
//! when its value changes, and a member it does not declare, planted in any object the schema closes, is never read
//! silently: what the readers keep is unchanged, or a reader refuses it aloud. The readers are the host's own, by the
//! type each reads into: `ProjectConfig` (`parse_project_config`), `ResolvedSettings`, `ResolvedEffects` (effects and
//! roots), `Providers` and `RegistryConfig` (`parse_registries_from_config`). W204, the warning for a member nothing
//! reads, knows what the schema declares (`config_schema::undeclared`): no declared member is W204, and every planted
//! one is W204 alone, at its key (under `effects`, its reader's E109 instead), so the readers, the schema and the
//! warning cannot drift apart.

use serde_json::{Map, Value, json};
use specforge_common::config_schema::{CONFIG_SCHEMA, REFUSED_BY_THEIR_READER};
use std::sync::LazyLock;

static SCHEMA: LazyLock<Value> = LazyLock::new(|| serde_json::from_str(CONFIG_SCHEMA).unwrap());

/// The one member no host code reads: `specforge init` writes it, and an editor reads it to check the file.
const READ_BY_AN_EDITOR: &str = "$schema";

/// A member's path from the file's root: an item is `0`, a map's key the sample.
type Member = Vec<String>;

/// An object the schema closes (`additionalProperties: false`): its path, and the names it declares there.
type Closed = (Member, Vec<String>);

/// What a sample string, a map's sample key and a planted value are written as.
const SAMPLE: &str = "zz-sample";

/// What every reader keeps from `text`, and what each reports about it.
fn reading(text: &str) -> (String, String) {
    let read = specforge_common::parse_project_config(std::path::Path::new("specforge.json"), text);
    // Destructured whole: a field added to the config stops this compiling until the reading holds it.
    let specforge_common::ProjectConfig {
        name,
        version,
        spec_root,
        extensions,
        exclude,
        inference,
        checks,
        facts,
        raw: _,
        text: _,
    } = read.config;
    let specforge_common::InferenceConfig {
        global,
        kinds,
        density_threshold,
    } = inference;
    let kinds: std::collections::BTreeMap<_, _> = kinds.into_iter().collect();
    let (settings, settings_found) =
        specforge_project::ResolvedSettings::resolve(Some(text), &Default::default(), &[]);
    let mut effects = specforge_project::ResolvedEffects::resolve(Some(text), &[]);
    let effects_found = std::mem::take(&mut effects.diagnostics);
    let value: Value = serde_json::from_str(text).unwrap();
    let providers = specforge_project::Providers::register(Some(&value), &[]);
    let provider_list: Vec<_> = providers.iter().collect();
    let provider_found: Vec<_> = providers.diagnostics().collect();
    let (registries, registry_found) =
        specforge_registry_client::registry_config::parse_registries_from_config(text);
    (
        format!(
            "{:?} {kinds:?} {settings:?} {effects:?} {provider_list:?} {registries:?}",
            (
                name,
                version,
                spec_root,
                extensions,
                exclude,
                global,
                density_threshold,
                checks,
                facts
            )
        ),
        format!(
            "{:?} {settings_found:?} {effects_found:?} {provider_found:?} {registry_found:?}",
            read.problems
        ),
    )
}

/// `node`'s forms: each `$ref` followed and each `oneOf` spread, a `$ref` already on the way (`checkRef` holds itself)
/// not followed again. Each form comes with the definitions followed to reach it.
fn forms(node: &Value, seen: &[String]) -> Vec<(Value, Vec<String>)> {
    if let Some(name) = node
        .get("$ref")
        .and_then(Value::as_str)
        .and_then(|r| r.strip_prefix("#/$defs/"))
    {
        if seen.iter().any(|s| s == name) {
            return Vec::new();
        }
        let seen = [seen, &[name.to_string()]].concat();
        return forms(&SCHEMA["$defs"][name], &seen);
    }
    match node.get("oneOf").and_then(Value::as_array) {
        Some(options) => options.iter().flat_map(|o| forms(o, seen)).collect(),
        None => vec![(node.clone(), seen.to_vec())],
    }
}

/// The schema of `segment` under a form: its named property, else its items (an index), else its schema-valued
/// `additionalProperties` (a map's key).
fn child(form: &Value, segment: &str) -> Option<Value> {
    if let Some(items) = form.get("items") {
        return segment.parse::<usize>().is_ok().then(|| items.clone());
    }
    form.get("properties")
        .and_then(|p| p.get(segment))
        .or_else(|| form.get("additionalProperties").filter(|a| a.is_object()))
        .cloned()
}

/// The values a member of schema `node` may hold, one per form at least: a const, each of an enum, an example, else by
/// type (an object with its required members, and with a sample key when it is open).
fn samples(node: &Value, seen: &[String]) -> Vec<Value> {
    let mut out = Vec::new();
    for (form, seen) in forms(node, seen) {
        if let Some(constant) = form.get("const") {
            out.push(constant.clone());
        } else if let Some(options) = form.get("enum").and_then(Value::as_array) {
            out.extend(options.iter().cloned());
        } else if let Some(example) = form.get("examples").and_then(|e| e.get(0)) {
            out.push(example.clone());
        } else {
            match form.get("type").and_then(Value::as_str) {
                Some("string") => out.push(json!(SAMPLE)),
                Some("integer") => out.push(json!(
                    form.get("minimum").and_then(Value::as_i64).unwrap_or(0) + 2
                )),
                Some("number") => out.push(json!(0.5)),
                Some("boolean") => out.extend([json!(true), json!(false)]),
                Some("array") => out.push(Value::Array(
                    form.get("items")
                        .map(|i| samples(i, &seen))
                        .unwrap_or_default()
                        .into_iter()
                        .take(1)
                        .collect(),
                )),
                _ => {
                    let required = filled(&form, &seen);
                    out.push(Value::Object(required.clone()));
                    if form.get("additionalProperties") != Some(&json!(false)) {
                        let mut open = required;
                        let value = form
                            .get("additionalProperties")
                            .filter(|a| a.is_object())
                            .and_then(|a| samples(a, &seen).into_iter().next())
                            .unwrap_or(json!(SAMPLE));
                        open.insert(SAMPLE.to_string(), value);
                        out.push(Value::Object(open));
                    }
                }
            }
        }
    }
    if out.is_empty() {
        out.push(json!(SAMPLE));
    }
    out
}

/// An object form's required members, each its first sample.
fn filled(form: &Value, seen: &[String]) -> Map<String, Value> {
    form.get("required")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .filter_map(|name| {
            let node = form.get("properties")?.get(name)?;
            Some((name.to_string(), samples(node, seen).into_iter().next()?))
        })
        .collect()
}

/// The document holding `leaf` at `path` (nothing there when `None`), each object on the way holding its required
/// members, built along the forms that reach the path.
fn document(node: &Value, seen: &[String], path: &[String], leaf: Option<&Value>) -> Option<Value> {
    let Some((segment, rest)) = path.split_first() else {
        return leaf.cloned();
    };
    forms(node, seen).into_iter().find_map(|(form, seen)| {
        let below = child(&form, segment)?;
        let inner = document(&below, &seen, rest, leaf);
        if form.get("items").is_some() {
            return Some(Value::Array(inner.into_iter().collect()));
        }
        let mut object = filled(&form, &seen);
        object.remove(segment);
        if let Some(inner) = inner {
            object.insert(segment.clone(), inner);
        }
        Some(Value::Object(object))
    })
}

/// Every member the schema declares, by path (an item is `0`, a map's key the sample), and every object it closes
/// (`additionalProperties: false`) with the names it declares there: the root's first.
fn walk(
    node: &Value,
    seen: &[String],
    path: &[String],
    members: &mut Vec<Member>,
    closed: &mut Vec<Closed>,
) {
    for (form, seen) in forms(node, seen) {
        if form.get("additionalProperties") == Some(&json!(false))
            && form.get("properties").is_some()
        {
            let names = form["properties"]
                .as_object()
                .unwrap()
                .keys()
                .cloned()
                .collect();
            if !closed.iter().any(|(p, _)| p == path) {
                closed.push((path.to_vec(), names));
            }
        }
        let mut children: Vec<(String, Value)> = Vec::new();
        if let Some(properties) = form.get("properties").and_then(Value::as_object) {
            children.extend(properties.iter().map(|(k, v)| (k.clone(), v.clone())));
        }
        if let Some(items) = form.get("items") {
            children.push(("0".to_string(), items.clone()));
        }
        if let Some(map) = form.get("additionalProperties").filter(|a| a.is_object()) {
            children.push((SAMPLE.to_string(), map.clone()));
        }
        for (name, below) in children {
            let at = [path, &[name]].concat();
            if !members.contains(&at) {
                members.push(at.clone());
                walk(&below, &seen, &at, members, closed);
            }
        }
    }
}

fn declared() -> (Vec<Member>, Vec<Closed>) {
    let (mut members, mut closed) = (Vec::new(), Vec::new());
    walk(&SCHEMA, &[], &[], &mut members, &mut closed);
    (members, closed)
}

#[test]
fn every_member_the_schema_declares_at_every_depth_is_read() {
    let (members, _) = declared();
    // A member that holds declared members (an object of properties, a map) is read through them.
    let holds = |path: &Vec<String>| {
        members
            .iter()
            .any(|other| other.len() == path.len() + 1 && other.starts_with(path))
    };
    let unread: Vec<String> = members
        .iter()
        .filter(|path| path.join(".") != READ_BY_AN_EDITOR && !holds(path))
        .filter(|path| {
            // The member absent, then each sample it may hold: a reader that reads it gives two readings at least.
            let values = samples(&leaf_schema(path), &[]);
            let readings: std::collections::BTreeSet<(String, String)> = std::iter::once(None)
                .chain(values.iter().map(Some))
                .filter_map(|leaf| document(&SCHEMA, &[], path, leaf))
                .map(|doc| reading(&doc.to_string()))
                .collect();
            readings.len() < 2
        })
        .map(|path| path.join("."))
        .collect();
    assert!(
        unread.is_empty(),
        "declared, but no reader reads it: {unread:?} ({} members)",
        members.len()
    );
}

/// The schema of the member at `path`, along the first forms that reach it.
fn leaf_schema(path: &[String]) -> Value {
    let mut nodes = vec![(SCHEMA.clone(), Vec::<String>::new())];
    for segment in path {
        nodes = nodes
            .into_iter()
            .flat_map(|(node, seen)| forms(&node, &seen))
            .filter_map(|(form, seen)| Some((child(&form, segment)?, seen)))
            .collect();
    }
    nodes.into_iter().next().map(|(node, _)| node).unwrap()
}

#[test]
fn a_member_the_schema_does_not_declare_is_never_read_silently() {
    let (members, closed) = declared();
    // Every name the schema gives anywhere, so a reader taking a member at another depth is found, and one it gives
    // nowhere.
    let mut names: Vec<String> = members.iter().filter_map(|p| p.last().cloned()).collect();
    names.sort();
    names.dedup();
    names.push("zz-undeclared".to_string());
    let planted = [
        json!(SAMPLE),
        json!(3),
        json!(0.5),
        json!(true),
        json!([]),
        json!({}),
        json!([SAMPLE]),
        json!({SAMPLE: SAMPLE}),
    ];
    let mut silent = Vec::new();
    let mut unwarned = Vec::new();
    for (path, declared_here) in &closed {
        // `effects` refuses each member it does not declare itself, as an error (E109): no W204 says it twice.
        let refused_by_its_reader = path
            .first()
            .is_some_and(|top| REFUSED_BY_THEIR_READER.contains(&top.as_str()));
        let base = match path.is_empty() {
            true => Value::Object(Map::new()),
            false => {
                let node = leaf_schema(path);
                let object = samples(&node, &[])
                    .into_iter()
                    .find(Value::is_object)
                    .unwrap();
                document(&SCHEMA, &[], path, Some(&object)).unwrap()
            }
        };
        let (data, reported) = reading(&base.to_string());
        assert_eq!(unread(&base.to_string()), Vec::<Member>::new(), "{base}");
        for name in names.iter().filter(|n| !declared_here.contains(n)) {
            for value in &planted {
                let mut doc = base.clone();
                let mut at = &mut doc;
                for segment in path {
                    at = match at {
                        Value::Array(items) => &mut items[0],
                        other => &mut other[segment.as_str()],
                    };
                }
                at.as_object_mut()
                    .unwrap()
                    .insert(name.clone(), value.clone());
                let text = doc.to_string();
                let (planted_data, planted_reported) = reading(&text);
                if planted_data != data && planted_reported == reported {
                    silent.push(format!("{}.{name} = {value}", path.join(".")));
                }
                // The warning's known set is the schema's: the planted member, and it alone, is W204 at its key;
                // under `effects`, E109 says it and W204 does not.
                let warned = unread(&text);
                let planted_at = [path.as_slice(), std::slice::from_ref(name)].concat();
                let expected = match refused_by_its_reader {
                    true => Vec::new(),
                    false => vec![planted_at],
                };
                if warned != expected || (refused_by_its_reader && planted_reported == reported) {
                    unwarned.push(format!("{}.{name} = {value}: {warned:?}", path.join(".")));
                }
            }
        }
    }
    assert!(
        silent.is_empty(),
        "read, but the schema does not declare it: {silent:?}"
    );
    assert!(
        unwarned.is_empty(),
        "undeclared, but no W204 (or E109 under effects) names it alone: {unwarned:?}"
    );
}

/// The members W204 names in `text`, by path, each found at the key its span points at.
fn unread(text: &str) -> Vec<Member> {
    let read = specforge_common::parse_project_config(std::path::Path::new("specforge.json"), text);
    let index = specforge_common::json_span::index(text);
    let value: Value = serde_json::from_str(text).unwrap();
    let members: Vec<Member> = specforge_common::config_schema::undeclared(&value)
        .into_iter()
        .map(|member| member.path)
        .collect();
    assert_eq!(read.unread.len(), members.len(), "{text}");
    assert!(
        read.unread
            .iter()
            .all(|d| d.is(specforge_common::codes::W204))
    );
    for member in &members {
        let path: Vec<&str> = member.iter().map(String::as_str).collect();
        let key = index.locate(&path).and_then(|m| m.key.clone()).unwrap();
        let at = specforge_common::json_span::span(text, specforge_common::PROJECT_FILE, key);
        assert!(
            read.unread.iter().any(|d| d.span.as_ref() == Some(&at)),
            "{member:?} in {text}"
        );
    }
    members
}

#[test]
fn no_member_the_schema_declares_at_any_depth_is_w204() {
    // What every reader reads (the schema, as the tests above prove) is what W204 knows: a sample of each declared
    // member, at every depth and in every form, is no W204.
    let (members, _) = declared();
    let mut warned = Vec::new();
    for path in &members {
        for leaf in samples(&leaf_schema(path), &[]) {
            let Some(doc) = document(&SCHEMA, &[], path, Some(&leaf)) else {
                continue;
            };
            let found = unread(&doc.to_string());
            if !found.is_empty() {
                warned.push(format!("{} = {leaf}: {found:?}", path.join(".")));
            }
        }
    }
    assert!(warned.is_empty(), "declared, but W204 names it: {warned:?}");
}
