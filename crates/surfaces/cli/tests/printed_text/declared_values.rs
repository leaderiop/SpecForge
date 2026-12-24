//! The members of the protocol's descriptors that hold a value (D-34(1)) are read through
//! `specforge_common::remedy::Values`, `schemas` and `starter`, whose type names a door wherever one is shown: a host
//! crate that reads one by its field holds a plain string, which a `format!` would show raw. The protocol's own types
//! cannot hold the type (a guest is built from them), so this scan stands for it.

use std::collections::BTreeMap;

use specforge_repo_root::repo_root;

use super::lexed::{Lexed, test_only};
use super::sources;

const MEMBERS: &[&str] = &[
    "default_value",
    "enum_values",
    "starter_template",
    "input_schema",
    "output_schema",
];

/// What a guest is built from (the protocol, the SDK, the checks' kit), and the one place that reads the fields.
const OUTSIDE: &[&str] = &[
    "leaf/protocol-types/",
    "leaf/checks-kit/",
    "runtime/extension-sdk",
    "runtime/checks-kit/",
    "kernel/common/src/remedy/declared.rs",
];

/// Each file that names such a member of a type of its own, or writes one, how many times, and why it shows none raw.
const OWN: &[(&str, usize, &str)] = &[
    (
        "app/ops/src/schema_version/mod.rs",
        2,
        "a kept schema's own field, compared and never shown",
    ),
    (
        "pipeline/emitter/src/model/build.rs",
        2,
        "the emitter's SchemaField, a `Data` member",
    ),
    (
        "pipeline/emitter/src/model/dbml.rs",
        1,
        "the emitter's ModelField, quoted by `dbml_name`",
    ),
    (
        "pipeline/emitter/src/model/mermaid.rs",
        1,
        "the emitter's ModelField, quoted by `escape_mermaid`",
    ),
    (
        "pipeline/emitter/src/schema.rs",
        1,
        "the emitter's SchemaField, a `Data` member",
    ),
    (
        "pipeline/graph/src/field_form.rs",
        11,
        "FieldForm's own values, `Declared`",
    ),
    (
        "pipeline/registry/src/registries/field.rs",
        1,
        "a default an enum does not take is dropped",
    ),
    (
        "pipeline/registry/src/registries/settings.rs",
        1,
        "a setting's checked values are written back",
    ),
];

/// Each read of a member in `source`, by its offset: `.default_value` and no call, a clap argument's method being one.
fn reads(source: &str) -> usize {
    let code = Lexed::of(source).production();
    let ident = |c: char| c.is_alphanumeric() || c == '_';
    MEMBERS
        .iter()
        .flat_map(|member| code.match_indices(member))
        .filter(|(at, member)| {
            let after = &code[at + member.len()..];
            code[..*at].trim_end().ends_with('.') && !after.starts_with(|c| ident(c) || c == '(')
        })
        .count()
}

#[specforge_test_macros::test(requirement = "FEATURE-028")]
fn a_host_crate_reads_a_declared_value_through_its_type() {
    let crates = repo_root().join("crates");
    let mut files = Vec::new();
    sources(&crates, &mut files);
    let texts: BTreeMap<String, String> = files
        .iter()
        .map(|file| {
            let name = file
                .strip_prefix(&crates)
                .unwrap()
                .to_string_lossy()
                .replace('\\', "/");
            (name, std::fs::read_to_string(file).unwrap())
        })
        .filter(|(name, _)| name.contains("/src/") && !OUTSIDE.iter().any(|o| name.starts_with(o)))
        .collect();
    assert!(texts.len() > 300, "{}", texts.len());
    let tests = test_only(&texts);
    let found: BTreeMap<&str, usize> = texts
        .iter()
        .filter(|(name, _)| !tests.contains(*name))
        .map(|(name, text)| (name.as_str(), reads(text)))
        .filter(|(_, count)| *count > 0)
        .collect();
    let own: BTreeMap<&str, usize> = OWN.iter().map(|(name, count, _)| (*name, *count)).collect();
    assert_eq!(
        found, own,
        "read a declared value through `specforge_common::remedy::Values`, or name the file's own type in OWN"
    );
}

/// What a capability grants is asked of `specforge_effects::sound_capabilities`, which refuses one a mask would hide a part
/// of (D-35(1)): the protocol's method of that name knows no mask, so only the one function reads past it.
#[specforge_test_macros::test(requirement = "FEATURE-128")]
fn a_host_crate_asks_effects_which_capabilities_are_served() {
    let crates = repo_root().join("crates");
    let mut files = Vec::new();
    sources(&crates, &mut files);
    let mut asking: Vec<String> = files
        .iter()
        .filter(|file| {
            let code = std::fs::read_to_string(file).unwrap();
            let code = Lexed::of(&code).production();
            let code = code.replace("specforge_effects::capability_problems(", "");
            [".sound_capabilities(", "capability_problems("]
                .iter()
                .any(|asked| code.contains(asked))
        })
        .map(|file| file.strip_prefix(&crates).unwrap())
        .map(|name| name.to_string_lossy().replace('\\', "/"))
        .filter(|name| name.contains("/src/") && !name.ends_with("/tests.rs"))
        .filter(|name| !name.starts_with("leaf/protocol-types/"))
        .collect();
    asking.sort();
    assert_eq!(
        asking,
        // The one place that adds the mask's refusals to the protocol's.
        ["kernel/effects/src/capabilities.rs"],
        "ask `specforge_effects::sound_capabilities(declaration)`"
    );
}

#[test]
fn the_scan_finds_a_field_and_no_method() {
    assert_eq!(
        reads(
            "fn a(d: &D) -> String { format!(\"{}\", d.default_value) }\nfn b(a: Arg) { a.default_value(\"x\"); }"
        ),
        1
    );
    assert_eq!(
        reads(
            "fn a(d: &D) { d\n    .enum_values\n    .len(); } // d.input_schema\n#[cfg(test)]\nmod t { fn a(d: &D) { d.enum_values; } }"
        ),
        1
    );
}
