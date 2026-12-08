//! The seven starter extensions v1.8 retired (ADR 0394), end to end: a project that still names one is told so,
//! with the one specforge.json edit and what replaces it, by every load (`check`, `doctor`, the MCP server's
//! validate); `add` and `init` refuse the name with the same message; and no help sends it to the add command. The
//! scoped names are built at run time from the host list, never spelled here.

use serde_json::{Value, json};
use specforge_common::retired::{RETIRED_EXTENSIONS, RetiredExtension};

use crate::support::pairing::{mcp_responses, served};
use crate::support::{Cli, TestProject};

/// The add command, built so no line of this file spells it.
fn add_command() -> String {
    ["specforge", "add"].join(" ")
}

/// A project whose specforge.json enables `extensions`, and nothing else.
fn enabling(extensions: &[String]) -> TestProject {
    TestProject::new().config(|config| config["extensions"] = json!(extensions))
}

fn packages() -> Vec<String> {
    RETIRED_EXTENSIONS
        .iter()
        .map(RetiredExtension::package)
        .collect()
}

#[specforge_test_macros::test(requirement = "FEATURE-028")]
fn check_and_doctor_say_a_retired_extension_was_retired() {
    let project = enabling(&packages());
    let cli = Cli::on(&project);

    let check = cli.run(&["check"]);
    assert_ne!(check.code, 0, "{}{}", check.stdout, check.stderr);
    let said = format!("{}{}", check.stdout, check.stderr);
    for retired in RETIRED_EXTENSIONS {
        assert!(
            said.contains(&retired.message()),
            "{}: {said}",
            retired.name
        );
        assert!(
            said.contains(&retired.edit(&retired.package())),
            "{}: {said}",
            retired.name
        );
    }
    assert!(!said.contains(&add_command()), "{said}");

    let doctor = cli.run(&["doctor"]);
    let said = format!("{}{}", doctor.stdout, doctor.stderr);
    for retired in RETIRED_EXTENSIONS {
        assert!(
            said.contains(&retired.message()),
            "{}: {said}",
            retired.name
        );
    }
    assert!(!said.contains(&add_command()), "{said}");
}

#[specforge_test_macros::test(requirement = "FEATURE-028")]
fn mcp_validate_reports_a_retired_extension() {
    let mut tmp = served(enabling(&packages()));
    let calls = [json!({"name": "specforge.validate", "arguments": {}})];
    let response = mcp_responses(&mut tmp, &calls).remove(0);
    let text = response["result"]["content"][0]["text"]
        .as_str()
        .unwrap_or_else(|| panic!("validate returned no text: {response}"));
    let diagnostics: Value = serde_json::from_str(text).unwrap();
    let e028: Vec<&Value> = diagnostics
        .as_array()
        .unwrap_or_else(|| panic!("{diagnostics}"))
        .iter()
        .filter(|d| d["code"] == "E028")
        .collect();
    let messages: Vec<&str> = e028
        .iter()
        .map(|d| d["message"].as_str().unwrap())
        .collect();
    let expected: Vec<String> = RETIRED_EXTENSIONS
        .iter()
        .map(RetiredExtension::message)
        .collect();
    assert_eq!(messages, expected, "{diagnostics}");
    assert!(!text.contains(&add_command()), "{text}");
}

/// The edit each help names, followed as written: the retired entries out and their replacements in leave only the
/// replacements' peers missing, which check then names (E027, no E028), a peer's own peers once it is in; with the
/// peers it named in, check is clean, and they are the ones `add` enables beside the replacements.
#[specforge_test_macros::test(requirement = "FEATURE-028")]
fn the_edit_and_the_peers_check_then_names_leave_check_clean() {
    let mut replacements: Vec<&str> = RETIRED_EXTENSIONS
        .iter()
        .filter_map(|retired| retired.replaced_by)
        .collect();
    replacements.dedup();
    // The builtins the replacements require, as `add` enables them.
    let peers_of = TestProject::new();
    let added = Cli::on(&peers_of).run(&[&["add"], replacements.as_slice()].concat());
    assert_eq!(added.code, 0, "{}{}", added.stdout, added.stderr);
    let config: Value =
        serde_json::from_slice(&std::fs::read(peers_of.root().join("specforge.json")).unwrap())
            .unwrap();
    let peers: Vec<String> = config["extensions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|entry| entry.as_str().unwrap().to_string())
        .filter(|entry| !replacements.contains(&entry.as_str()))
        .collect();
    assert!(!peers.is_empty(), "{config}");

    // A project naming the seven fails check, each retired entry E028.
    let project = enabling(&packages());
    let cli = Cli::on(&project);
    let check = cli.run(&["check"]);
    assert_ne!(check.code, 0, "{}{}", check.stdout, check.stderr);

    // The edit each help names: the retired entry removed, its replacement added if it is not there yet; then each
    // peer check names (E027), until it names none. No retired extension is named on the way.
    let mut edited: Vec<String> = replacements.iter().map(|r| r.to_string()).collect();
    let mut clean = false;
    for _ in 0..=peers.len() {
        let config = json!({"name": "t", "version": "0.1.0", "extensions": edited});
        std::fs::write(project.root().join("specforge.json"), config.to_string()).unwrap();
        let check = cli.run(&["check"]);
        let said = format!("{}{}", check.stdout, check.stderr);
        assert!(!said.contains("E028"), "{edited:?}: {said}");
        let mut named: Vec<String> = said
            .split("requires peer dependency '")
            .skip(1)
            .filter_map(|rest| rest.split_once('\'').map(|(peer, _)| peer.to_string()))
            .filter(|peer| !edited.contains(peer))
            .collect();
        named.sort();
        named.dedup();
        if named.is_empty() {
            assert_eq!(check.code, 0, "{edited:?}: {said}");
            clean = true;
            break;
        }
        edited.extend(named);
    }
    assert!(clean, "{edited:?}");
    let mut needed = edited[replacements.len()..].to_vec();
    needed.sort();
    let mut peers = peers;
    peers.sort();
    assert_eq!(needed, peers);

    // `remove` takes a retired entry out, and check is clean again.
    let formal = RETIRED_EXTENSIONS[2].package();
    let project = enabling(std::slice::from_ref(&formal));
    let cli = Cli::on(&project);
    let removed = cli.run(&["remove", &formal]);
    assert_eq!(removed.code, 0, "{}{}", removed.stdout, removed.stderr);
    let check = cli.run(&["check"]);
    assert_eq!(check.code, 0, "{}{}", check.stdout, check.stderr);
}

#[specforge_test_macros::test(requirement = "FEATURE-028")]
#[specforge_test_macros::test(requirement = "INVARIANT-067")]
fn add_and_init_refuse_a_retired_extension_with_the_same_message() {
    for retired in RETIRED_EXTENSIONS {
        let package = retired.package();
        let project = TestProject::new();
        let added = Cli::on(&project).run(&["add", &package]);
        let init_dir = TestProject::new().without_config();
        let init = Cli::on(&init_dir).bare(&["init", "--name", "p", "--extensions", &package]);
        for (verb, run) in [("add", &added), ("init", &init)] {
            let said = format!("{}{}", run.stdout, run.stderr);
            assert_ne!(run.code, 0, "{verb} {package}: {said}");
            assert!(said.contains("E028"), "{verb} {package}: {said}");
            assert!(
                said.contains(&retired.message()),
                "{verb} {package}: {said}"
            );
            assert!(
                said.contains(&retired.instead()),
                "{verb} {package}: {said}"
            );
            assert!(!said.contains("E063"), "{verb} {package}: {said}");
            assert!(!said.contains(&add_command()), "{verb} {package}: {said}");
        }
    }
}

/// `update` answers a lock entry under a retired name with the same E028 and help, in text and JSON, before any
/// registry is asked: this project configures none, which an update that asked one would refuse (E063).
#[specforge_test_macros::test(requirement = "FEATURE-135")]
fn update_answers_a_retired_lock_entry_without_a_registry() {
    let project = TestProject::new();
    let entries: Vec<Value> = packages()
        .iter()
        .map(|package| {
            json!({"name": package, "version": "1.0.0", "source": "registry", "wasm_hash": "0".repeat(64)})
        })
        .collect();
    let lock = json!({"lockfile_version": 1, "entries": entries});
    project.write("specforge.lock", lock.to_string());
    let cli = Cli::on(&project);

    let text = cli.run(&["update"]);
    let said = format!("{}{}", text.stdout, text.stderr);
    assert_ne!(text.code, 0, "{said}");
    assert!(!said.contains("E063"), "{said}");
    for retired in RETIRED_EXTENSIONS {
        let package = retired.package();
        assert!(
            said.contains(&format!("error[E028]: {package}: {}", retired.message())),
            "{said}"
        );
        assert!(
            said.contains(&format!("  hint: {}", retired.instead())),
            "{said}"
        );
    }
    assert!(!said.contains(&add_command()), "{said}");

    let named = cli.run(&[
        "update",
        &RETIRED_EXTENSIONS[0].package(),
        "--format",
        "json",
    ]);
    assert_ne!(named.code, 0, "{}{}", named.stdout, named.stderr);
    let document: Value = serde_json::from_str(&named.stdout).unwrap();
    assert_eq!(
        document["extensions"],
        json!([{
            "status": "failed",
            "name": RETIRED_EXTENSIONS[0].package(),
            "code": "E028",
            "message": RETIRED_EXTENSIONS[0].message(),
            "suggestion": RETIRED_EXTENSIONS[0].instead(),
        }]),
        "{document}"
    );
}

/// No builtin is retired, which keeps the remedy sites that name only builtins from naming a retired one; every
/// replacement is a builtin, so the edit the help names can always be made.
#[specforge_test_macros::test(requirement = "FEATURE-028")]
fn the_builtins_hold_every_replacement_and_no_retired_name() {
    let builtins: Vec<&str> = specforge_project::builtins().names().collect();
    for retired in RETIRED_EXTENSIONS {
        assert!(
            !builtins.contains(&retired.package().as_str()),
            "{builtins:?}"
        );
        if let Some(replacement) = retired.replaced_by {
            assert!(
                builtins.contains(&replacement),
                "{replacement}: {builtins:?}"
            );
        }
    }
}
