//! A third-party component that reaches a WebAssembly proposal no builtin uses is refused at load, with the
//! validator's word for it in the error (its cause chain is kept). wasmtime 51 turns on the async component model and
//! most of Wasm 3.0 by default (threads, gc, exceptions, tail calls, typed function references, multi-memory, 64-bit
//! tables and memories, relaxed SIMD, extended constants) and wide arithmetic; none of the vendored builtins uses one,
//! and each is code a guest could reach that no builtin tests (RUSTSEC-2026-0635 and -0647 lay in the async one). The
//! Wasm 2.0 features the builtins are compiled with stay on. The same bridge without the plant loads, so each refusal
//! is its proposal's; the vendored builtins still load (`builtins`).
#![allow(
    clippy::unwrap_used,
    reason = "a test's unwrap is its assertion: a None or an Err fails the test"
)]

use specforge_component::ComponentRuntime;
use specforge_component::fixtures::custom_bridge;
use specforge_wasm::runtime::{LoadError, WasmRuntime};

fn load(bytes: &[u8]) -> Result<(), LoadError> {
    ComponentRuntime::new().load(
        "@probe/proposal",
        bytes,
        specforge_wasm::Provenance::third_party(bytes),
    )
}

/// A bridge whose core module carries `decl` (declarations) and runs `body` in its `call`.
fn planted(decl: &str, body: &str) -> Vec<u8> {
    custom_bridge("", decl, body, "{}")
}

/// Each proposal's plant, as `(the proposal, the word its refusal carries, declarations, body)`.
const PLANTS: &[(&str, &str, &str, &str)] = &[
    (
        "threads",
        "threads support is not enabled",
        "",
        "(drop (i32.atomic.load (i32.const 0)))",
    ),
    ("gc", "without the gc feature", "(type (struct))", ""),
    ("exceptions", "exceptions proposal not enabled", "(tag)", ""),
    (
        "function references",
        "function references required",
        "(type $ft (func)) (func (param (ref $ft)))",
        "",
    ),
    (
        "tail calls",
        "tail calls support is not enabled",
        "(func $tc (return_call $tc))",
        "",
    ),
    ("multi-memory", "multiple memories", "(memory 1)", ""),
    (
        "memory64",
        "memory64 must be enabled",
        "(table i64 1 funcref)",
        "",
    ),
    (
        "relaxed SIMD",
        "relaxed SIMD support is not enabled",
        "(func (result v128) (i8x16.relaxed_swizzle (v128.const i64x2 0 0) (v128.const i64x2 0 0)))",
        "",
    ),
    (
        "extended constants",
        "non-constant operator: i32.add",
        "(global i32 (i32.add (i32.const 1) (i32.const 2)))",
        "",
    ),
    (
        "wide arithmetic",
        "wide arithmetic support is not enabled",
        "(func (param i64 i64 i64 i64) (result i64 i64) (i64.add128 (local.get 0) (local.get 1) (local.get 2) (local.get 3)))",
        "",
    ),
    (
        "stack switching",
        "stack switching is disabled",
        "(type $f (func)) (type (cont $f))",
        "",
    ),
];

#[test]
fn a_proposal_no_builtin_uses_is_refused_at_load() {
    for (proposal, word, decl, body) in PLANTS {
        match load(&planted(decl, body)) {
            Err(LoadError::Unloadable(why)) => {
                assert!(why.contains(word), "{proposal}: {why}")
            }
            other => panic!("{proposal} loaded: {other:?}"),
        }
    }
}

#[test]
fn the_bridge_without_a_plant_loads() {
    load(&planted("", "")).unwrap();
}
