//! Every string member a declaration holds is a word, a name or a value (D-34(1), the owner's "Exact values, strict
//! names"), and this file's table says which: [`declaration`] fills each member once, a word with a text that starts
//! `w:` (`f:` where a host's front matter holds it), a value with one that starts `v:`, a name with anything else.

use std::collections::BTreeSet;

use serde_json::{Value, json};
use specforge_common::remedy::printable;
use specforge_protocol_types::{ExtensionDeclaration, ProtocolError};
use specforge_wasm::protocol::{load_declaration, written};
use specforge_wasm::testing::InProcessRuntime;

/// What no name may hold, and every value may: a line break, a tab, an ESC, a bidirectional override.
const HOSTILE: &str = "\n\t\u{1b}[31m\u{202e}x";

fn field(members: Value) -> Value {
    json!({
        "name": "a_field", "field_type": "string", "required": false, "description": "w:field", "edge": "touches",
        "target_kind": "widget", "default_value": "v:default", "enum_values": ["v:one", "v:two"], "inverse_of": "touched",
        "normative": false, "exempts_obligations": false, "headline": false, "derived_from": "other", "proof_role": "claim",
        "members": members, "target_kinds": ["widget"], "minimum": 1, "maximum": 2, "writer": "computed",
        "immutable": false, "append_only": false, "checks_while": "a.setting",
        "checks": [{"checker": "text", "args": {"an_arg": "v:arg", "other": {"v:key": ["v:deep"]}}},
                   {"any_of": [{"checker": "path", "args": {"root": "v:root"}}]}],
    })
}

fn credit() -> Value {
    json!({"upstream": "w:u", "path": "w:p", "version": "w:v", "license": "w:l", "copyright": "w:c"})
}

fn inputs() -> Value {
    json!([
        {"input": "files", "name": "a_file", "field": "widget.path", "glob": "*.md", "root": "project", "text": true},
        {"input": "git", "status": true, "when": "a.setting"},
        {"input": "setting", "extension": "@a/b", "name": "a.setting"},
        {"input": "facts", "kinds": ["widget"]},
        {"input": "delta", "kinds": ["widget"]},
    ])
}

/// A declaration that sets every member there is.
fn declaration() -> Value {
    let ports = [
        json!({"port": "http", "schemes": ["https"], "methods": ["GET"], "hosts": {"list": ["a.test"]},
               "secret_header": {"header": "Authorization", "secret": "a_token", "scheme": "Bearer"}, "max_bytes": 1}),
        json!({"port": "fs", "roots": ["project"], "ops": ["read"]}),
        json!({"port": "git", "ops": ["read"]}),
        json!({"port": "process", "argv": ["v:sh", "v:-c"], "deadline_ms": 1, "env": ["AN_ENV"], "filter": ["v:-E"],
               "config": {"name": "a.toml", "template": "v:template"}}),
    ];
    let capabilities: Vec<Value> = ports
        .into_iter()
        .map(|mut port| {
            let members = port.as_object_mut().unwrap();
            members.insert("name".into(), "a_capability".into());
            members.insert("why".into(), "w:why".into());
            members.insert("call_kinds".into(), json!(["command"]));
            port
        })
        .collect();
    json!({
        "handshake": {
            "protocol_version": "1.0.0", "name": "@a/b", "version": "1.0.0", "sandbox_policy": {"network_access": false},
            "peer_dependencies": [{"name": "@a/peer", "version": "1.0.0", "optional": true}],
            "starter_template": "v:starter", "migration_hook": "migrate__a", "theme_color": "#123456", "ext_short": "b",
            "description": "w:extension", "keywords": ["w:keyword"], "providers": false,
        },
        "entities": [{
            "name": "widget", "keyword": "widget", "description": "w:kind", "fields": [field(json!([field(json!([]))]))],
            "testable": false, "singleton": false, "supports_verify": false, "incremental": false,
            "has_body_parser": false, "open_fields": false, "semantic_token": "class", "lsp_icon": "Class",
            "dot_shape": "box", "dot_color": "#111111", "dot_fillcolor": "#222222", "verify_kinds": ["unit"],
            "inference_guide": "w:guide", "contract_target": false, "declares_types": false, "lifecycle_field": "w:status",
            "scoped_by": "scope", "append_only": false, "never_inferred": false, "writer": "human", "schemes": ["gh"],
            "result": "outcome", "complete_when": {"field": "outcome", "values": ["v:done"]},
        }],
        "edges": [{
            "label": "touches", "description": "w:edge", "source_kind": "widget", "target_kind": "widget",
            "edge_style": "bold", "edge_color": "#333333", "edge_arrowhead": "vee",
        }],
        "shared_fields": [field(json!([]))],
        "enhancements": [{"target_kind": "widget", "fields": [field(json!([]))], "verify_kinds": ["unit"]}],
        "validation_rules": [{
            "code": "W900", "severity": "warning", "message_template": "w:message", "check": "field_constraint",
            "target_kind": "widget", "edge_type": "touches", "field": "outcome", "wasm_function": "validate__a",
            "constraint": {"kind": "one_of", "pattern": "v:^a$", "values": ["v:allowed"]}, "target_extension": "@a/peer",
            "judged": {"judge": "a_judge", "outcomes": ["good"], "passing": ["good"], "values": ["one"],
                "outcome_fields": ["outcome"], "targets": [{"kind": "widget", "unless_set": ["outcome"],
                    "inputs": [{"name": "an_input", "selector": "self"}], "judged_while": "a.setting"}]},
        }],
        "surfaces": {
            "commands": [{
                "id": "run", "title": "f:title", "description": "f:description", "category": "a_group",
                "export": "cmd__run", "writes": false, "human": false, "imports": false, "gates": ["W900"],
                "subject": "what", "inputs": inputs(),
                "args": [{"name": "what", "arg_type": {"enum": {"values": ["v:one"]}}, "required": false,
                    "default_value": "v:one", "description": "w:arg", "minimum": 1}],
            }],
            "mcp_tools": [{
                "name": "a_tool", "description": "w:tool", "category": "a_group", "export": "mcp__a",
                "input_schema": {"v:member": "v:text"}, "output_schema": {"v:member": ["v:text"]},
            }],
            "mcp_resources": [{
                "uri_template": "specforge://b/{id}", "name": "w:resource", "description": "w:resource",
                "export": "res__a", "mime_type": "w:text/plain",
            }],
            "prompts": [{
                "id": "plan", "title": "f:title", "description": "f:description", "export": "prompt__plan",
                "gates": ["W900"], "subject": "what", "inputs": inputs(), "when": "a.setting", "attribution": credit(),
                "args": [{"name": "what", "field_type": "string", "enum_values": ["v:one"], "target_kind": "widget",
                    "minimum": 1, "maximum": 2, "required": false, "default": {"v:key": "v:default"},
                    "description": "w:arg", "rest": false}],
                "steps": [{"id": "one", "title": "w:step", "command": "run", "agent": "helper", "prompt": "plan"}],
            }],
            "agents": [{
                "id": "helper", "description": "f:agent", "tools": ["read"], "model": "tier:high", "effort": "high",
                "color": "red", "variants": ["short"], "variant_setting": "a.setting", "when": "a.setting",
                "attribution": credit(),
            }],
            "skills": [{
                "id": "a-skill", "description": "f:skill", "tools": ["mcp:a/*"], "argument_hint": "f:hint",
                "when": "a.setting", "attribution": credit(),
            }],
            "slash_commands": [{
                "prompt": "plan", "command": "run", "argument_hint": "f:hint", "tools": ["read"], "effort": "high",
                "when": "a.setting", "attribution": credit(),
            }],
            "hooks": [{
                "id": "guard", "description": "w:hook", "event": "pre_tool", "tools": ["write"], "paths": ["*.md"],
                "timeout_ms": 1, "on_failure": "allow", "writes": false, "when": "a.setting", "hosts": ["codex"],
                "inputs": inputs(), "export": "hook__guard",
            }],
        },
        "collectors": [{
            "name": "a_collector", "input_formats": ["w:junit"], "export": "collect__a", "capability": "a_capability",
            "report": "out/{name}.xml", "capture": "stdout", "writes": false, "inputs": inputs(),
            "answers": ["tests"], "install": "w:install", "requires": ["cargo"],
            "auto_detect": {"file_patterns": ["*.toml"], "env_vars": ["AN_ENV"], "repository": false},
        }],
        "passes": [{
            "name": "audit", "after": "resolve", "before": "emit", "phase": "check", "baseline": ["widget"],
            "computes": ["widget.total"], "reports": ["W900"], "inputs": inputs(),
        }],
        "feature_flags": [{"name": "a_flag", "description": "w:flag", "default_enabled": false}],
        "codes": [{
            "code": "W900", "title": "w:code", "explanation": "w:code", "docs": "w:docs", "machine": false,
            "reported_while": "a.setting", "settled_later": false, "facts": ["widget"],
        }],
        "settings": [
            {"kind": "setting", "name": "a.setting", "keys": [["one"]], "field_type": "string",
             "enum_values": ["v:one"], "minimum": 1, "maximum": 2, "members": [field(json!([]))],
             "default": ["v:default", {"v:key": "v:default"}], "description": "w:setting", "gates": ["W900"],
             "gates_when_on": ["W900"]},
            {"kind": "preset", "source": "profile", "values": {
                "v:picked": {"settings": {"a.setting": {"v:key": "v:preset"}}, "severities": {"W900": "error"}}}},
            {"kind": "secret", "name": "a_token", "env": "A_TOKEN", "description": "w:secret"},
        ],
        "routes": [{
            "name": "a_route", "description": "w:route", "start": "widget", "default": false,
            "annotations": [{"field": "outcome", "of": "widget", "judgement": "W900", "absent": "w:none"}],
            "steps": [{"name": "a_step", "from": "widget", "via": "touches", "label": "w:step",
                "annotations": [{"field": "outcome", "of": "widget", "judgement": "W900", "absent": "w:none"}]}],
        }],
        "capabilities": capabilities,
        "checkers": [{
            "name": "a_checker", "applies_to": ["string"], "args": [field(json!([]))], "scopes": ["a_capability"],
            "codes": ["W900"], "value": "text", "root_arg": "root", "when": "a.setting", "description": "w:checker",
        }],
        "contexts": [{
            "name": "a_pack", "description": "w:pack", "subject": "widget", "agent": "helper", "budget": 1,
            "sections": [{"name": "a_section", "selector": "self", "tier": "core"}], "settings": ["a.setting"],
            "records": [{"field": "outcome", "subject": "widget", "suggestion": "w:suggestion"}], "stale": "W900",
        }],
    })
}

/// Each string of `value`, a key that is no member of the protocol's too: its path, and whether it is a key.
fn strings(value: &Value, at: &str, found: &mut Vec<(String, bool)>) {
    match value {
        Value::String(_) => found.push((at.to_string(), false)),
        Value::Array(items) => {
            for (index, item) in items.iter().enumerate() {
                strings(item, &format!("{at}/{index}"), found);
            }
        }
        Value::Object(members) => {
            for (key, item) in members {
                let path = format!("{at}/{}", key.replace('/', "~1"));
                if key.starts_with("v:") {
                    found.push((path.clone(), true));
                }
                strings(item, &path, found);
            }
        }
        _ => {}
    }
}

/// `whole` with [`HOSTILE`] after the string at `path`, or after the key `path` ends in; and that string.
fn with(whole: &Value, path: &str, key: bool) -> (Value, String) {
    let mut changed = whole.clone();
    if key {
        let (parent, name) = path.rsplit_once('/').unwrap();
        let members = changed
            .pointer_mut(parent)
            .unwrap()
            .as_object_mut()
            .unwrap();
        let held = members.remove(name).unwrap();
        members.insert(format!("{name}{HOSTILE}"), held);
        return (changed, name.to_string());
    }
    let place = changed.pointer_mut(path).unwrap();
    let text = place.as_str().unwrap().to_string();
    *place = format!("{text}{HOSTILE}").into();
    (changed, text)
}

fn read(value: &Value) -> Result<Value, String> {
    let declared: ExtensionDeclaration =
        serde_json::from_value(value.clone()).map_err(|e| e.to_string())?;
    written(declared)
        .map(|declared| serde_json::to_value(declared).unwrap())
        .map_err(|e| e.to_string())
}

/// Whether `path` is an allowed value or a default of an entity's field, which a person writes in a `.spec` file: not a
/// setting's, which `specforge.json` holds, nor an argument's.
fn written_in_a_spec_file(path: &str) -> bool {
    let of_a_field = ["/entities/", "/shared_fields/", "/enhancements/"];
    of_a_field.iter().any(|at| path.starts_with(at))
        && (path.ends_with("/default_value") || path.contains("/enum_values/"))
}

#[specforge_test_macros::test(requirement = "FEATURE-028")]
fn a_value_is_exact_a_name_holds_no_control_character_and_a_word_is_printable() {
    let whole = declaration();
    read(&whole).expect("the declaration is one");
    let mut found = Vec::new();
    strings(&whole, "", &mut found);
    let (mut values, mut held, mut words, mut names) = (0, 0, 0, 0);
    let mut wrong = Vec::new();
    for (path, key) in &found {
        let (changed, text) = with(&whole, path, *key);
        let hostile = format!("{text}{HOSTILE}");
        let answer = read(&changed);
        let expected = match text.split_once(':').map(|(kind, _)| kind) {
            // An allowed value or a default of an entity's field: the value a `.spec` file cannot hold is refused.
            Some("v") if written_in_a_spec_file(path) => {
                held += 1;
                let member = if path.contains("/enum_values/") {
                    "enum_values"
                } else {
                    "default_value"
                };
                let named = |why: &String| {
                    why.contains(&format!("field 'a_field': its {member} '"))
                        || why.contains(&format!("member 'a_field': its {member} '"))
                };
                if !answer.as_ref().is_err_and(named) {
                    wrong.push(format!(
                        "{path}: a value no .spec file can hold is not refused: {answer:?}"
                    ));
                }
                continue;
            }
            Some("v") => {
                values += 1;
                let raw: ExtensionDeclaration = serde_json::from_value(changed).unwrap();
                if answer != Ok(serde_json::to_value(raw).unwrap()) {
                    wrong.push(format!("{path}: a value that is not exact"));
                }
                continue;
            }
            Some("w") => printable(&hostile).to_string(),
            Some("f") => printable(&hostile.replacen("\n\t", " ", 1)).to_string(),
            _ => {
                names += 1;
                // An event the host does not know is `unknown`, and a settings item of no known form is kept as an
                // item nothing acts on, printable: neither is the name that was written.
                let unread = answer.as_ref().is_ok_and(|read| {
                    let held = read.pointer(path).and_then(Value::as_str);
                    held == Some("unknown")
                        || ["setting", "preset", "secret", "error"].contains(&text.as_str())
                            && held == Some(&String::from(printable(&hostile)))
                });
                if answer.is_ok() && !unread {
                    wrong.push(format!("{path}: a name that is accepted"));
                }
                continue;
            }
        };
        words += 1;
        match answer {
            Ok(read) if read.pointer(path).and_then(Value::as_str) == Some(&expected) => {}
            other => wrong.push(format!(
                "{path}: a word that is not `{expected}`: {other:?}"
            )),
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
    eprintln!("{values} values, {held} of a .spec file, {words} words, {names} names");
    assert!(values > 40 && held == 12 && words > 40 && names > 150);
}

/// [`declaration`] sets every member the loader takes apart: each of its patterns' names is a key here.
#[test]
fn every_member_the_loader_reads_is_in_the_table() {
    fn keys(value: &Value, found: &mut BTreeSet<String>) {
        match value {
            Value::Array(items) => items.iter().for_each(|item| keys(item, found)),
            Value::Object(members) => {
                for (key, item) in members {
                    found.insert(key.clone());
                    keys(item, found);
                }
            }
            _ => {}
        }
    }
    let mut set = BTreeSet::new();
    keys(&declaration(), &mut set);
    let mut read = 0;
    for source in [
        include_str!("../src/protocol/words.rs"),
        include_str!("../src/protocol/words/surfaces.rs"),
    ] {
        let mut within = false;
        for line in source.lines().map(str::trim) {
            if line.contains("Descriptor {") && line.starts_with("let ") {
                within = true;
            } else if line.starts_with('}') {
                within = false;
            } else if within && let Some(member) = line.strip_suffix(',') {
                read += 1;
                assert!(set.contains(member), "no `{member}` in the table");
            }
        }
    }
    assert!(read > 150, "{read}");
}

/// What the loader says of a name that is none: the category it is in, the item, the member and the character's
/// spelling, itself printable.
#[specforge_test_macros::test(requirement = "FEATURE-028")]
fn a_name_that_is_none_is_refused_by_its_item_and_its_member() {
    let refused = |path: &str| {
        let (changed, _) = with(&declaration(), path, false);
        let said = read(&changed).unwrap_err();
        assert_eq!(printable(&said), said.as_str());
        said
    };
    for (path, parts) in [
        ("/handshake/ext_short", ["ext_short", "b\\n\\t\\u{1b}[31m"]),
        ("/entities/0/keyword", ["kind 'widget'", "its keyword"]),
        (
            "/entities/0/fields/0/checks/0/checker",
            ["field 'a_field'", "its checker"],
        ),
        (
            "/surfaces/commands/0/args/0/name",
            ["command 'run': argument 'what\\n", "its name"],
        ),
        (
            "/surfaces/hooks/0/paths/0",
            ["hook 'guard'", "its paths '*.md\\n"],
        ),
        (
            "/capabilities/3/config/name",
            ["capability 'a_capability'", "its name 'a.toml\\n"],
        ),
    ] {
        let said = refused(path);
        assert!(
            parts.iter().all(|part| said.contains(part)),
            "{path}: {said}"
        );
    }
}

/// Every declaration this repository ships and pins (its extensions, the SDK's examples, the examples' own) is read
/// with nothing refused and nothing changed: its values, its names and its words are what they were.
#[specforge_test_macros::test(requirement = "FEATURE-028")]
fn every_pinned_declaration_is_read_as_it_was_written() {
    let pinned =
        specforge_repo_root::repo_root().join("crates/runtime/component/tests/declarations");
    let mut read_whole = 0;
    for dir in std::fs::read_dir(pinned).unwrap() {
        let dir = dir.unwrap().path();
        let json = |file: &std::path::Path| -> Value {
            serde_json::from_str(&std::fs::read_to_string(file).unwrap()).unwrap()
        };
        let mut whole = json!({ "handshake": json(&dir.join("handshake.json")) });
        for file in std::fs::read_dir(&dir).unwrap() {
            let mut answer = json(&file.unwrap().path());
            if let Some(category) = answer["category"].as_str().map(str::to_string) {
                let items = answer["items"].take();
                whole[&category] = match category.as_str() {
                    "surfaces" => items[0].clone(),
                    _ => items,
                };
            }
        }
        if whole["surfaces"].is_null() {
            whole["surfaces"] = json!({});
        }
        let raw: ExtensionDeclaration = serde_json::from_value(whole.clone()).unwrap();
        assert_eq!(
            read(&whole),
            Ok(serde_json::to_value(raw).unwrap()),
            "{}",
            dir.display()
        );
        read_whole += 1;
    }
    assert!(read_whole > 20, "{read_whole}");
}

/// serde_json's own private name for a raw value stands for no object an extension declares: it would read as the JSON
/// its text spells, a value nothing here looked at. Before, one such default ended the loader with a panic.
#[specforge_test_macros::test(requirement = "FEATURE-028")]
fn a_declared_value_that_imitates_a_raw_value_is_refused() {
    const RAW: &str = "$serde_json::private::RawValue";
    for imitated in [
        // Escaped, its first key moved after the private one: the panic.
        json!({ "\u{1}": 1, RAW: "x" }),
        json!({ RAW: "1" }),
        json!({ RAW: "{\"a\\u001b\":1}" }),
        json!({ RAW: "not json" }),
        json!({ "a": [{ RAW: 1 }] }),
    ] {
        let runtime = InProcessRuntime::new()
            .with(|| {
                specforge_extension_sdk::prelude::ContributionsBuilder::new(
                    specforge_extension_sdk::prelude::ExtensionMeta::new("@a/b", "1.0.0"),
                )
            })
            .answer_raw_to(
                "@a/b",
                "__describe",
                json!({ "category": "settings" }),
                specforge_wasm::WasmCallResult::Ok(
                    serde_json::to_vec(&json!({ "category": "settings", "items": [
                        { "kind": "setting", "name": "a", "field_type": "string", "default": imitated }
                    ] }))
                    .unwrap(),
                ),
            );
        let error = load_declaration(&runtime, "@a/b").unwrap_err();
        assert!(
            matches!(&error, ProtocolError::DescribeFailed { category, .. } if category == "settings"),
            "{error}"
        );
    }
}

/// What names a property in a tool's schema is a name: a list shows it exact, for a call to use. The rest of the schema
/// is a value.
#[specforge_test_macros::test(requirement = "FEATURE-028")]
fn a_property_s_name_in_a_tool_s_schema_holds_no_control_character() {
    let odd = "a\nb";
    let tool = |member: &str, schema: Value| {
        let mut whole = declaration();
        whole["surfaces"]["mcp_tools"][0][member] = schema;
        read(&whole)
    };
    for member in ["input_schema", "output_schema"] {
        for schema in [
            json!({"properties": {odd: true}}),
            json!({"items": [{"not": {"required": [odd]}}]}),
            json!({"dependentRequired": {"a": [odd]}}),
            json!({"dependentRequired": {odd: []}}),
            json!({"dependencies": {"a": [odd]}}),
            json!({"propertyNames": {"anyOf": [{"enum": [odd]}]}}),
            json!({"$defs": {"a": {"$ref": "#a\nb"}}}),
        ] {
            let refused = tool(member, schema.clone()).expect_err(&schema.to_string());
            assert!(
                refused.contains("tool 'a_tool'")
                    && refused.contains(member)
                    && refused.contains(r"a\nb'"),
                "{schema}: {refused}"
            );
        }
        let value = json!({"properties": {"a": {"enum": [odd, {odd: 1}], "default": odd, "description": odd}},
                           "default": {"required": [odd]},
                           // A reference to another document is a URL no call names (D-35(11)).
                           "$defs": {"b": {"$ref": "https://h.test/a\nb"}}});
        let kept = tool(member, value.clone()).unwrap();
        assert_eq!(kept["surfaces"]["mcp_tools"][0][member], value);
    }
}
