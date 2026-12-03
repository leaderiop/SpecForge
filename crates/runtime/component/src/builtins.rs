#[cfg(feature = "testing")]
use specforge_common::ExtensionEntry;
#[cfg(feature = "testing")]
use specforge_wasm::{LoadError, Provenance, WasmRuntime};

/// One builtin extension: its package name, its crate, the component `build-blobs` vendors into
/// `<crate_dir>/wasm/`, and the vendored bytes this host embeds. Name and crate follow one rule:
/// `extensions/<dir>` is `@specforge/<dir>`, and `extensions/<family>/<pack>` is `@<family>/<pack>`
/// (ADR 0328 D3). Two crates live outside `extensions/` and are named in their rows: `@gsd/core` at
/// `gsd/core` and `@gsd/import` at `gsd/import`, both in the gsd workspace (ADR 0366 D1, ADR 0391 D12).
/// Under the feature `source-builtins` those two rows embed the source-built components their variables name, for the
/// gsd suite's test binary only (ADR 0395).
pub struct Builtin {
    pub name: &'static str,
    /// Its crate, from the repository root: `extensions/<dir>`, `extensions/<family>/<pack>`, or
    /// the path a named row gives (`gsd/core`, `gsd/import`).
    pub crate_dir: &'static str,
    pub artifact: &'static str,
    pub bytes: &'static [u8],
}

/// A named row's bytes: its vendored blob `<path>/wasm/<artifact>`.
#[cfg(not(feature = "source-builtins"))]
macro_rules! at_bytes {
    ($path:literal, $artifact:literal, $env:literal) => {
        include_bytes!(concat!("../../../../", $path, "/wasm/", $artifact))
    };
}

/// A named row's bytes under `source-builtins`: the source-built component at the absolute path its variable holds. An
/// unset variable is a compile error, never a fallback to the vendored blob (ADR 0395).
#[cfg(feature = "source-builtins")]
macro_rules! at_bytes {
    ($path:literal, $artifact:literal, $env:literal) => {
        include_bytes!(env!($env))
    };
}

#[cfg(all(feature = "source-builtins", not(debug_assertions)))]
compile_error!(
    "source-builtins builds the gsd suite's test binary (ADR 0395); a release never carries it"
);

/// The rows by the naming rule, then after a `;` the rows that name their crate's path from the
/// repository root and the variable that holds its source build under `source-builtins`
/// (`"<name>" at "<path>" as "<artifact>" from "<variable>"`, ADR 0366 D1, ADR 0395).
macro_rules! builtins {
    (
        $($name:literal in $dir:literal as $artifact:literal),* $(,)?;
        $($oname:literal at $opath:literal as $oartifact:literal from $oenv:literal),* $(,)?
    ) => {
        /// Every builtin this host embeds, in the order `init` and the listings use.
        pub const BUILTINS: &[Builtin] = &[$(Builtin {
            name: $name,
            crate_dir: concat!("extensions/", $dir),
            artifact: $artifact,
            bytes: include_bytes!(concat!("../../../../extensions/", $dir, "/wasm/", $artifact)),
        },)* $(Builtin {
            name: $oname,
            crate_dir: $opath,
            artifact: $oartifact,
            bytes: at_bytes!($opath, $oartifact, $oenv),
        },)*];
    };
}

builtins! {
    "@code/core" in "code/core" as "specforge_ext_code_core.wasm",
    "@javascript/node-test" in "javascript/node-test" as "specforge_ext_javascript_node_test.wasm",
    "@specforge/checks" in "checks" as "specforge_ext_checks.wasm",
    "@rust/cargo" in "rust/cargo" as "specforge_ext_rust_cargo.wasm",
    "@rust/source" in "rust/source" as "specforge_ext_rust_source.wasm",
    "@rust/test" in "rust/test" as "specforge_ext_rust_test.wasm",
    "@javascript/source" in "javascript/source" as "specforge_ext_javascript_source.wasm",
    "@rust/coverage" in "rust/coverage" as "specforge_ext_rust_coverage.wasm",
    "@rust/lint" in "rust/lint" as "specforge_ext_rust_lint.wasm",
    "@rust/deps" in "rust/deps" as "specforge_ext_rust_deps.wasm",
    "@rust/api" in "rust/api" as "specforge_ext_rust_api.wasm",
    "@rust/proof" in "rust/proof" as "specforge_ext_rust_proof.wasm",
    "@javascript/coverage" in "javascript/coverage" as "specforge_ext_javascript_coverage.wasm",
    "@javascript/lint" in "javascript/lint" as "specforge_ext_javascript_lint.wasm",
    "@javascript/deps" in "javascript/deps" as "specforge_ext_javascript_deps.wasm",
    "@javascript/api" in "javascript/api" as "specforge_ext_javascript_api.wasm",
    "@javascript/vitest" in "javascript/vitest" as "specforge_ext_javascript_vitest.wasm",
    "@javascript/jest" in "javascript/jest" as "specforge_ext_javascript_jest.wasm",
    "@javascript/playwright" in "javascript/playwright" as "specforge_ext_javascript_playwright.wasm";
    "@gsd/core" at "gsd/core" as "gsd_core.wasm" from "SPECFORGE_SOURCE_GSD_CORE_WASM",
    "@gsd/import" at "gsd/import" as "gsd_import.wasm" from "SPECFORGE_SOURCE_GSD_IMPORT_WASM",
}

/// (name, bytes) of every builtin, read from [`BUILTINS`]: what the extension load reads
/// (`specforge_installed::Builtins`).
pub const BUILTIN_EXTENSIONS: &[(&str, &[u8])] = &{
    let mut out: [(&str, &[u8]); BUILTINS.len()] = [("", &[]); BUILTINS.len()];
    let mut i = 0;
    while i < BUILTINS.len() {
        out[i] = (BUILTINS[i].name, BUILTINS[i].bytes);
        i += 1;
    }
    out
};

/// The builtins' candidate vocabulary: each kind keyword they declare with the list of builtins that
/// declare it (a keyword may have several declarers, ADR 0369), and each enhancement field with its
/// one declaring builtin (a field keeps one, ADR 0369 D4), as
/// `specforge_registry::CandidateVocabulary::to_json` writes it. Generated by
/// `cargo run -p xtask --bin revendor` from the pinned declarations (ADR 0122), never edited; the
/// session hands it to the registry build for the checks' suggestions.
pub const BUILTIN_VOCABULARY: &str = include_str!("../data/builtin-vocabulary.json");

/// Test support: puts the builtin Wasm extensions `requested`
/// (`specforge.json` entries, read by [`ExtensionEntry`]: a legacy
/// `name@version` names the builtin too) names into a runtime outside the
/// extension load (`Installed::load`).
///
/// Other entries (installed extensions, `.wasm` files) are skipped.
#[cfg(feature = "testing")]
pub fn load_builtins_for(runtime: &dyn WasmRuntime, requested: &[String]) -> Result<(), LoadError> {
    for (name, wasm_bytes) in BUILTIN_EXTENSIONS {
        if requested
            .iter()
            .any(|entry| ExtensionEntry::parse(entry) == ExtensionEntry::Named(name))
        {
            runtime.load(name, wasm_bytes, Provenance::builtin(wasm_bytes))?;
        }
    }
    Ok(())
}

/// Test support: puts every embedded builtin component into a runtime outside the extension load
/// (`Installed::load`). The builtins are one set that loads into one registry: no two of them declare
/// one kind keyword, which a registry build would report as E026 (ADR 0369 D3, ADR 0394).
#[cfg(feature = "testing")]
pub fn load_builtins(runtime: &dyn WasmRuntime) -> Result<(), LoadError> {
    for (name, wasm_bytes) in BUILTIN_EXTENSIONS {
        runtime.load(name, wasm_bytes, Provenance::builtin(wasm_bytes))?;
    }
    Ok(())
}
