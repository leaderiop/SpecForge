#![allow(
    clippy::unwrap_used,
    reason = "a test's unwrap is its assertion: a None or an Err fails the test"
)]

use specforge_component::builtins::Family;
use specforge_component::{ComponentRuntime, builtins};
use specforge_protocol_types::DeclaredCategory;
use specforge_wasm::protocol::load_declaration;
use specforge_wasm::runtime::{WasmCallResult, WasmRuntime};

/// The builtins that call a `specforge:host` port, and the interfaces each imports (the port and its types).
const HOST_IMPORTS: [(&str, &[&str]); 3] = [
    (
        "@rust/source",
        &["specforge:host/syntax@0.1.0", "specforge:host/types@0.1.0"],
    ),
    (
        "@javascript/source",
        &["specforge:host/syntax@0.1.0", "specforge:host/types@0.1.0"],
    ),
    (
        "@gsd/core",
        &[
            "specforge:host/fs@0.1.0",
            "specforge:host/git@0.1.0",
            "specforge:host/types@0.1.0",
        ],
    ),
];

/// The spike's permanent form (ADR 0335 D5): a guest imports only the `specforge:host` interfaces it calls, so a
/// builtin that calls none imports only `wasi:*`. A toolchain that keeps an unused import fails here first.
#[test]
fn every_committed_builtin_imports_only_wasi_and_the_ports_it_calls() {
    let engine = wasmtime::Engine::default();
    for builtin in builtins::BUILTINS {
        let component = wasmtime::component::Component::from_binary(&engine, builtin.bytes)
            .unwrap_or_else(|e| panic!("{} ({}): {e}", builtin.name, builtin.crate_dir));
        let mut foreign: Vec<String> = component
            .component_type()
            .imports(&engine)
            .map(|(name, _)| name.to_string())
            .filter(|name| !name.starts_with("wasi:"))
            .collect();
        foreign.sort();
        let calls = HOST_IMPORTS
            .iter()
            .find(|(name, _)| *name == builtin.name)
            .map_or(&[][..], |(_, ports)| *ports);
        assert_eq!(
            foreign, calls,
            "{} ({}) imports",
            builtin.name, builtin.crate_dir
        );
    }
}

/// This one loads all: it proves every embedded component loads into one runtime. It builds no
/// registry, and E026 is a registry build's, so no two declarers of a keyword meet here (ADR 0369 D3).
#[test]
fn load_all_builtins() {
    let runtime = ComponentRuntime::new();
    builtins::load_builtins(&runtime).expect("failed to load builtins");
}

/// The surviving set loaded into one runtime, outside the extension load.
fn surviving_runtime() -> ComponentRuntime {
    let runtime = ComponentRuntime::new();
    builtins::load_family(&runtime, Family::Gsd).unwrap();
    runtime
}

/// `name`'s `__handshake` answer, read as JSON.
fn handshake(runtime: &ComponentRuntime, name: &str) -> serde_json::Value {
    let result = runtime.call_export(name, "__handshake", &[]);
    let WasmCallResult::Ok(bytes) = result else {
        panic!("{name}: handshake failed: {result:?}");
    };
    serde_json::from_slice(&bytes).unwrap()
}

/// `name`'s `__describe` answer for `category`, read as JSON.
fn describe(runtime: &ComponentRuntime, name: &str, category: &str) -> serde_json::Value {
    let input = serde_json::to_vec(&serde_json::json!({ "category": category })).unwrap();
    let result = runtime.call_export(name, "__describe", &input);
    let WasmCallResult::Ok(bytes) = result else {
        panic!("{name}: describe {category} failed: {result:?}");
    };
    serde_json::from_slice(&bytes).unwrap()
}

#[test]
fn a_builtin_answers_its_handshake() {
    let runtime = surviving_runtime();
    assert_eq!(handshake(&runtime, "@gsd/core")["name"], "@gsd/core");
}

#[test]
fn a_builtin_describes_its_entities() {
    let runtime = surviving_runtime();
    let value = describe(&runtime, "@code/core", "entities");
    assert_eq!(value["category"], "entities");
    assert!(!value["items"].as_array().unwrap().is_empty());
}

#[test]
fn a_builtin_describes_its_edges() {
    let runtime = surviving_runtime();
    let value = describe(&runtime, "@code/core", "edges");
    assert_eq!(value["category"], "edges");
    assert!(!value["items"].as_array().unwrap().is_empty());
}

// Every builtin is SDK-authored: its handshake reports the contract its pinned handshake.json holds.
#[test]
fn a_builtin_handshake_reports_its_sdk_contract() {
    let runtime = surviving_runtime();
    let value = handshake(&runtime, "@gsd/core");
    assert_eq!(value["name"], "@gsd/core");
    assert_eq!(value["version"], "1.1.0");
    let declaration = load_declaration(&runtime, "@gsd/core").unwrap().declaration;
    assert!(declaration.declares(DeclaredCategory::Entities));
    assert!(declaration.declares(DeclaredCategory::ValidationRules));
    let peers = value["peer_dependencies"].as_array().unwrap();
    assert!(
        peers
            .iter()
            .any(|p| p["name"] == "@code/core" && p["optional"] == true),
        "@gsd/core's optional peer @code/core: {peers:?}"
    );
}

// Each handshake's peer dependencies, with their optional flags, and its sandbox policy presence, as the
// pinned handshake.json holds them.
#[test]
fn builtin_handshakes_pin_their_peers_and_sandbox() {
    let runtime = surviving_runtime();

    let expectations = [
        (
            "@gsd/core",
            &[("@code/core", true), ("@specforge/checks", false)][..],
            false,
        ),
        (
            "@rust/test",
            &[("@code/core", false), ("@rust/source", false)][..],
            false,
        ),
        ("@code/core", &[][..], false),
    ];

    for (name, peers, has_sandbox) in expectations {
        let value = handshake(&runtime, name);
        assert_eq!(value["name"], name, "handshake name for {name}");
        let peer_deps = value["peer_dependencies"].as_array().unwrap();
        assert_eq!(
            peer_deps.len(),
            peers.len(),
            "{name}: peer dependency count ({peer_deps:?})"
        );
        for (peer_name, optional) in peers {
            let found = peer_deps
                .iter()
                .find(|p| p["name"] == *peer_name)
                .unwrap_or_else(|| panic!("{name}: missing peer {peer_name}"));
            assert_eq!(found["optional"], *optional, "{name} peer {peer_name}");
        }
        assert_eq!(
            value["sandbox_policy"].is_null(),
            !has_sandbox,
            "{name}: sandbox policy presence"
        );
    }
}

#[specforge_test_macros::test(requirement = "FEATURE-137")]
fn the_probe_imports_the_ports_it_calls_and_builtins_only_theirs() {
    let engine = wasmtime::Engine::default();
    let blob = std::fs::read(specforge_component::committed::PROBE.path()).unwrap();
    let component = wasmtime::component::Component::from_binary(&engine, &blob).unwrap();
    let mut hosts: Vec<String> = component
        .component_type()
        .imports(&engine)
        .map(|(name, _)| name.to_string())
        .filter(|name| !name.starts_with("wasi:"))
        .collect();
    hosts.sort();
    assert_eq!(
        hosts,
        [
            "specforge:host/fs@0.1.0",
            "specforge:host/git@0.1.0",
            "specforge:host/http@0.1.0",
            "specforge:host/process@0.1.0",
            "specforge:host/syntax@0.1.0",
            "specforge:host/types@0.1.0",
        ]
    );
    every_committed_builtin_imports_only_wasi_and_the_ports_it_calls();
}
