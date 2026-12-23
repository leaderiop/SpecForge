//! What a registry serves as an extension's manifest is read as a loaded declaration is (D-34(1)): a value stays as it was
//! declared, a name that holds a control character is refused with a coded error, and no manifest a registry can send
//! stops `add` or `update` with a panic.

use crate::support::registry::{Package, greet_wasm, greet_with, project_on};
use crate::support::{Cli, Run};
use serde_json::{Value, json};
use specforge_registry_server::testing::LocalRegistry;
use specforge_test_macros::test as specforge_test;

/// Store greet's `version` with `category` in its manifest.
fn store(registry: &LocalRegistry, version: &str, category: Option<(&str, Value)>) {
    let package = Package::new("@sdk/greet", version, greet_wasm());
    let mut manifest: Value = serde_json::from_str(&package.manifest()).unwrap();
    manifest["handshake"]["version"] = version.into();
    if let Some((category, value)) = category {
        match category {
            "peer_dependencies" => manifest["handshake"][category] = value,
            category => manifest[category] = value,
        }
    }
    let metadata = specforge_registry_client::testing::package(
        "@sdk/greet",
        version,
        &package.wasm,
        &manifest.to_string(),
        None,
    );
    registry.store(&metadata, &package.wasm);
}

/// `run` ended by itself, and wrote no raw control or bidirectional character.
fn held(what: &str, run: &Run) -> String {
    let said = format!("{}{}", run.stdout, run.stderr);
    assert!(
        run.code == 0 || run.code == 1,
        "{what}: {} {said}",
        run.code
    );
    assert!(
        !said.contains(['\u{1b}', '\u{202e}', '\u{1}']) && !said.contains("panicked"),
        "{what}: {said:?}"
    );
    said
}

#[specforge_test(requirement = "FEATURE-030")]
fn a_registry_s_manifest_never_stops_add_or_update_with_a_panic() {
    const RAW: &str = "$serde_json::private::RawValue";
    let setting = |default: Value| {
        (
            "settings",
            json!([{"kind": "setting", "name": "odd", "field_type": "block", "default": default}]),
        )
    };
    let named = |name: &str| {
        (
            "peer_dependencies",
            json!([{"name": name, "version": "1.0.0"}]),
        )
    };
    for (what, hostile, refused) in [
        (
            "a private key beside a control",
            setting(json!({"\u{1}": 1, RAW: "x"})),
            true,
        ),
        (
            "a private key",
            setting(json!({RAW: "{\"a\\u001b\":1}"})),
            true,
        ),
        (
            "a peer that is no name",
            named("@a/b\u{1b}]0;x\u{202e}"),
            true,
        ),
        (
            "a default of two lines",
            setting(json!("one\ntwo\u{1b}")),
            false,
        ),
    ] {
        let registry = LocalRegistry::start();
        store(&registry, "0.1.0", None);
        let project = project_on(&registry);
        let cli = Cli::on(&project);
        let added = cli.run(&["add", "@sdk/greet@0.1.0", "--allow-unsigned"]);
        assert_eq!(added.code, 0, "{}{}", added.stdout, added.stderr);

        store(&registry, "0.2.0", Some(hostile));
        let lock = std::fs::read(project.root().join("specforge.lock")).unwrap();
        for args in [
            &["update", "--major", "--allow-unsigned", "--format", "json"][..],
            &["add", "@sdk/greet@0.2.0", "--allow-unsigned"],
        ] {
            let run = cli.run(args);
            let said = held(&format!("{what} {args:?}"), &run);
            assert_eq!(run.code, 1, "{what} {args:?}: {said}");
            // A value is no fault of the manifest: what follows is the binary, which is still 0.1.0.
            let why = match refused {
                true => "R-OPS-004",
                false => "declares itself @sdk/greet@0.1.0",
            };
            assert!(said.contains(why), "{what} {args:?}: {said}");
        }
        assert_eq!(
            std::fs::read(project.root().join("specforge.lock")).unwrap(),
            lock,
            "{what}"
        );
    }
}

/// `publish` reads the declaration out of the binary: one whose name holds a line break is refused before a request.
#[specforge_test(requirement = "FEATURE-030")]
fn publish_refuses_a_binary_whose_name_member_holds_a_line_break() {
    let registry = LocalRegistry::start();
    let project = project_on(&registry);
    let binary = greet_with(&[("greet-report.txt", "greet\n\u{1b}eport.txt")]);
    project.write("greet.wasm", binary);
    let run = Cli::on(&project)
        .env("SPECFORGE_REGISTRY_TOKEN", registry.token())
        .run(&["publish", "greet.wasm", "--format", "json"]);
    let said = held("publish", &run);
    assert_eq!(run.code, 1, "{said}");
    assert_eq!(run.json()["code"], "E028", "{said}");
    assert!(
        said.contains("collector 'greet-test': its report"),
        "{said}"
    );
    assert_eq!(registry.requests(), Vec::<String>::new());
}
