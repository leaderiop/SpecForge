//! What the hooks `specforge install` wrote answer when the project cannot say what it declares (D-35(3)): each host's
//! own line, run by a real shell, over the binary under test and `@gsd/core`.

use std::collections::BTreeMap;

use serde_json::{Value, json};

use crate::support::{Cli, TestProject};

pub(crate) const HOSTS: [(&str, &str); 3] = [
    ("claude-code", ".claude/settings.json"),
    ("codex", ".codex/hooks.json"),
    ("cursor", ".cursor/hooks.json"),
];

/// The hooks installed for `host`, each line by its route.
pub(crate) fn lines(project: &TestProject, file: &str) -> BTreeMap<String, String> {
    fn walk(value: &Value, found: &mut BTreeMap<String, String>) {
        match value {
            Value::Object(members) => {
                if let Some(line) = members.get("command").and_then(Value::as_str)
                    && let Some((_, after)) = line.rsplit_once("specforge hook ")
                {
                    let route = after.split(' ').next().unwrap();
                    found.insert(route.to_string(), line.to_string());
                }
                members.values().for_each(|value| walk(value, found));
            }
            Value::Array(items) => items.iter().for_each(|item| walk(item, found)),
            _ => {}
        }
    }
    let mut found = BTreeMap::new();
    walk(
        &serde_json::from_str(&project.read(file)).unwrap(),
        &mut found,
    );
    found
}

/// What the installed `line` answers `host`'s event for a `tool` given `input`: why it denies, or none.
fn denied(
    project: &TestProject,
    host: &str,
    line: &str,
    tool: &str,
    input: &Value,
) -> Option<String> {
    let cwd = project.root();
    let event = if host == "cursor" {
        let tool = if tool == "Bash" { "Shell" } else { tool };
        json!({"hook_event_name": "preToolUse", "tool_name": tool, "tool_input": input, "workspace_roots": [cwd]})
    } else {
        json!({"hook_event_name": "PreToolUse", "tool_name": tool, "tool_input": input, "cwd": cwd})
    };
    let run = Cli::on(project).stdin(event.to_string()).line(line);
    assert_eq!(run.code, 0, "{host}: {line}: {}", run.stderr);
    run.stdout
        .contains("\"deny\"")
        .then_some(run.stdout.clone() + &run.stderr)
}

type Breaks = fn(&TestProject);

/// Each way a project cannot say what it declares, and what the reason names.
const BROKEN: [(&str, &str, Breaks); 4] = [
    ("missing", "specforge.json is missing", |project| {
        std::fs::remove_file(project.root().join("specforge.json")).unwrap();
    }),
    ("no JSON", "E069", |project| {
        project.write("specforge.json", "{");
    }),
    ("a refused member", "E069", |project| {
        project.config_edit(|config| config["spec_root"] = 7.into());
    }),
    ("an extension not there", "E028", |project| {
        project.config_edit(|config| config["extensions"] = json!(["@gsd/core=none.wasm"]));
    }),
];

#[specforge_test_macros::test(requirement = "FEATURE-013")]
fn an_installed_hook_that_denies_on_failure_denies_where_the_project_is_broken() {
    let shell = json!({"command": "ls"});
    let read = json!({"file_path": "README.md"});
    let configured = json!({"file_path": "specforge.json", "content": "{}"});
    let spec = json!({"file_path": "spec/a.spec", "content": "x"});
    let answers = |state: &str, why: Option<&str>, breaks: Breaks| {
        let project = TestProject::new()
            .enabling(&["@gsd/core"])
            .file("README.md", "hello\n");
        let installed = Cli::on(&project).run(&["install", "claude-code", "codex", "cursor"]);
        installed.exits(0);
        let hosts = HOSTS.map(|(host, file)| (host, lines(&project, file)));
        breaks(&project);
        for (host, lines) in hosts {
            // A line written before the policy was in it (D-35(3)): it denies too.
            let old = |line: &str| {
                line.replace(" --on-failure deny", "")
                    .replace(" --on-failure allow", "")
            };
            let secret = &lines["gsd.secret_read_guard"];
            assert!(secret.contains(" --on-failure deny"), "{secret}");
            for line in [secret.clone(), old(secret)] {
                // Codex reads a file with its shell: it has no read tool.
                let tools = [("Bash", &shell), ("Read", &read)];
                for (tool, input) in tools.into_iter().take(if host == "codex" { 1 } else { 2 }) {
                    let said = denied(&project, host, &line, tool, input);
                    assert_eq!(said.is_some(), why.is_some(), "{state}: {host}: {line}");
                    if let (Some(said), Some(why)) = (said, why) {
                        assert!(said.contains(why), "{state}: {host}: {said}");
                        assert!(said.contains("a write of "), "{state}: {host}: {said}");
                    }
                }
            }
            // The host's guard of the specs, and the way out.
            let guard = &lines["core.spec_guard"];
            let said = denied(&project, host, guard, "Write", &spec);
            assert_eq!(said.is_some(), why.is_some(), "{state}: {host}");
            assert_eq!(denied(&project, host, guard, "Write", &configured), None);
            // A hook that allows on failure allows.
            let guard = &lines["gsd.write_guard"];
            assert!(guard.contains(" --on-failure allow"), "{guard}");
            assert_eq!(denied(&project, host, guard, "Write", &spec), None);
        }
    };
    answers("healthy", None, |_| {});
    for (state, why, breaks) in BROKEN {
        answers(state, Some(why), breaks);
    }
}

/// One extension's failure is not another's: a guard whose own extension loaded judges, and the host's guard, which
/// reads what every extension declares, denies.
#[specforge_test_macros::test(requirement = "FEATURE-013")]
fn a_guard_whose_extension_loaded_judges_beside_one_that_did_not() {
    let project = TestProject::new()
        .enabling(&["@gsd/core"])
        .file(".env", "KEY=1\n");
    Cli::on(&project).run(&["install", "claude-code"]).exits(0);
    let lines = lines(&project, ".claude/settings.json");
    project.config_edit(|config| {
        config["extensions"] = json!(["@gsd/core", "@t/gone=none.wasm"]);
    });
    let asked = |route: &str, tool: &str, input: Value| {
        denied(&project, "claude-code", &lines[route], tool, &input)
    };
    let secret = "gsd.secret_read_guard";
    assert_eq!(asked(secret, "Bash", json!({"command": "ls"})), None);
    let said = asked(secret, "Read", json!({"file_path": ".env"})).expect("a secret file");
    assert!(!said.contains("did not load"), "{said}");
    let spec = json!({"file_path": "spec/a.spec", "content": "x"});
    let said = asked("core.spec_guard", "Write", spec).expect("the spec guard");
    assert!(
        said.contains("the extension '@t/gone' did not load"),
        "{said}"
    );
}

/// Outside a project a hook is a no-op, whatever its policy: no `specforge.json` above it, and nothing installed.
#[specforge_test_macros::test(requirement = "FEATURE-013")]
fn an_installed_line_outside_a_project_allows() {
    let project = TestProject::new().enabling(&["@gsd/core"]);
    Cli::on(&project).run(&["install", "claude-code"]).exits(0);
    let line = &lines(&project, ".claude/settings.json")["gsd.secret_read_guard"];
    let bare = TestProject::new().without_config();
    let shell = json!({"command": "cat .env"});
    assert_eq!(denied(&bare, "claude-code", line, "Bash", &shell), None);
}
