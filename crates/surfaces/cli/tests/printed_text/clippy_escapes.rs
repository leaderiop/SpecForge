//! No crate escapes text past common's doors by a method Rust has (D-26(2)): `crates/clippy.toml`'s
//! `disallowed-methods` names every escape (`str`, `char`, `u8` and `[u8]`'s `escape_*`, `std::ascii::escape_default`),
//! as a method, a path call or a function value; only common's door functions carry an `#[expect]` of it (the gate's
//! clippy row). An escape no lint names (a `{:?}` of text, serde_json's quoting, a dependency's error text, a guest's
//! message) is no longer looked for here: the mask reads each escape of the forms its reading names as a boundary,
//! so the display door masks a key behind one when the text reaches it (D-27(2), D-28(6)), as common's property test
//! proves for every key shape, every control and bidirectional character and every form it reads
//! (`credential_shape/escaped.rs`).

/// Every escape Rust has, which `crates/clippy.toml` names for every crate under `crates/`.
const ESCAPES: &[&str] = &[
    "str::escape_debug",
    "str::escape_default",
    "str::escape_unicode",
    "char::escape_debug",
    "char::escape_default",
    "char::escape_unicode",
    "u8::escape_ascii",
    "slice::escape_ascii",
    "std::ascii::escape_default",
];

/// Clippy names every escape Rust has for every crate under `crates/` (`crates/clippy.toml`, the nearest one above
/// each), each with a reason that names common's doors, and that file holds the workspace root's settings unchanged
/// (the guests and the tools read the root's).
#[specforge_test_macros::test(requirement = "FEATURE-017")]
fn clippy_names_every_escape_for_every_host_crate_and_keeps_the_root_settings() {
    let root = specforge_repo_root::repo_root();
    let crates = std::fs::read_to_string(root.join("crates/clippy.toml")).unwrap();
    let workspace = std::fs::read_to_string(root.join("clippy.toml")).unwrap();
    let settings = |text: &str| -> Vec<String> {
        text.lines()
            .filter(|line| {
                !line.starts_with(['#', ' ', ']'])
                    && line.contains(" = ")
                    && !line.starts_with("disallowed")
            })
            .map(str::to_string)
            .collect()
    };
    assert!(!settings(&workspace).is_empty(), "{workspace}");
    assert_eq!(settings(&crates), settings(&workspace));
    for escape in ESCAPES {
        let entry = crates
            .lines()
            .find(|line| line.contains(&format!("path = \"{escape}\"")))
            .unwrap_or_else(|| panic!("crates/clippy.toml names no {escape}"));
        assert!(
            entry.contains("specforge_common::remedy::printable")
                && entry.contains("remedy::exact"),
            "{entry}"
        );
    }
}
