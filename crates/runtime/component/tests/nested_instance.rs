//! A third-party component that instantiates a component exported from one of its own nested instances, passing it a
//! resource, loads and answers instead of panicking the host (RUSTSEC-2026-0646). wasmtime 49.0.7 panicked at
//! `wasmtime-environ` `src/component/types.rs:1291:47` ("not a concrete resource table"); 51.0.1 gives the nested
//! instance concrete resource tables. The guest is the fourth component of upstream's
//! `tests/misc_testsuite/component-model/resources-nested-instantiation.wast` ("this historically panicked at runtime
//! in Wasmtime"), wrapped in the `specforge:bridge` world by [`custom_bridge`].
#![allow(
    clippy::unwrap_used,
    reason = "a test's unwrap is its assertion: a None or an Err fails the test"
)]

use specforge_component::ComponentRuntime;
use specforge_component::fixtures::custom_bridge;
use specforge_wasm::runtime::{WasmCallResult, WasmRuntime};

/// The resource, the component `$X` that exports `$D`, and the instance of `$D` built from `$X`'s export.
const OUTSIDE: &str = r#"
  (type $r (resource (rep i32)))
  (core func $new (canon resource.new $r))
  (component $X
    (component $D
      (import "r" (type $r (sub resource)))
      (core module $m (func (export "f") (param i32)))
      (core instance $i (instantiate $m))
      (func (export "f") (param "x" (own $r)) (canon lift (core func $i "f"))))
    (export "d" (component $D)))
  (instance $x (instantiate $X))
  (alias export $x "d" (component $d))
  (instance $d (instantiate $d (with "r" (type $r))))
  (core func $f (canon lower (func $d "f")))
  (core instance $host (export "new" (func $new)) (export "f" (func $f)))
"#;

const HOST: &str = r#"
    (import "host" "new" (func $new (param i32) (result i32)))
    (import "host" "f" (func $f (param i32)))
"#;

#[test]
fn a_component_exported_from_a_nested_instance_gets_concrete_resource_tables() {
    // Each call hands a fresh resource to the nested instance's `f`.
    let bytes = custom_bridge(OUTSIDE, HOST, "(call $f (call $new (i32.const 42)))", "{}");
    let runtime = ComponentRuntime::new();
    runtime
        .load(
            "@probe/nested",
            &bytes,
            specforge_wasm::Provenance::third_party(&bytes),
        )
        .unwrap();
    let answer = runtime.call_export("@probe/nested", "anything", b"");
    match answer {
        WasmCallResult::Ok(bytes) => assert_eq!(bytes, b"{}"),
        WasmCallResult::Trap(trap) => panic!("the call trapped: {} {}", trap.kind, trap.message),
    }
}
