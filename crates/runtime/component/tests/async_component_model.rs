//! A third-party component that reaches the async component model is refused at load: wasmtime 51 turns it on by
//! default (its cargo feature `component-model-async`), its support is "very incomplete" in wasmtime's own words, and
//! RUSTSEC-2026-0635 and -0647 lie in it. No builtin uses it; the vendored ones still load (`builtins`). The same
//! bridge without the async built-in loads, so the refusal is the built-in's.
#![allow(
    clippy::unwrap_used,
    reason = "a test's unwrap is its assertion: a None or an Err fails the test"
)]

use specforge_component::ComponentRuntime;
use specforge_component::fixtures::custom_bridge;
use specforge_wasm::runtime::{LoadError, WasmRuntime};

/// A bridge whose core module imports the core function the built-in `canon` defines, as `host` `f` of type `sig`.
fn bridge_with(canon: &str, sig: &str) -> Vec<u8> {
    let outside = format!(
        r#"(type $r (resource (rep i32))) (core func $f (canon {canon})) (core instance $host (export "f" (func $f)))"#
    );
    let host = format!(r#"(import "host" "f" (func $f {sig}))"#);
    custom_bridge(&outside, &host, "", "{}")
}

fn load(bytes: &[u8]) -> Result<(), LoadError> {
    ComponentRuntime::new().load(
        "@probe/async",
        bytes,
        specforge_wasm::Provenance::third_party(bytes),
    )
}

#[test]
fn an_async_component_model_builtin_is_refused_at_load() {
    for canon in ["waitable-set.new", "context.get i32 0"] {
        match load(&bridge_with(canon, "(result i32)")) {
            // the load error carries wasmtime's cause, which names the refused feature
            Err(LoadError::Unloadable(why)) => assert!(
                why.contains("requires the component model async feature"),
                "{canon}: {why}"
            ),
            other => panic!("`{canon}` loaded: {other:?}"),
        }
    }
}

#[test]
fn the_same_bridge_with_a_synchronous_builtin_loads() {
    load(&bridge_with("resource.new $r", "(param i32) (result i32)")).unwrap();
}
