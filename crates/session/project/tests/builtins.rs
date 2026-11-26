//! The host over the builtin extensions: a builtin family loaded together registers its rules
//! cleanly. Each surviving builtin's own behaviour is a submodule (`code_core`).

use specforge_common::Diagnostic;
use specforge_component::builtins::Family;
use specforge_project::testing::TestProject;

mod code_core;

/// The builtin extensions of the set loaded together, as a project enabling that set does (two declarers
/// of one keyword are E026, ADR 0369 D3): their rules register with no W112 or W147, the custom ones'
/// functions answer the load probe, and every rule's target kind and edge type is its extension's or a
/// declared peer's (no W021).
#[specforge_test_macros::test(requirement = "FEATURE-016")]
fn the_builtin_extensions_rules_register_cleanly() {
    let family = Family::Gsd;
    let names: Vec<&str> = family.builtins().map(|builtin| builtin.name).collect();
    let dir = TestProject::new()
        .config(|c| c["name"] = "all".into())
        .enabling(&names);

    let env = specforge_project::Environment::load(&dir.project_root(), Some(dir.runtime()));

    assert_eq!(
        env.registries().declarations().len(),
        names.len(),
        "{family:?}: {names:?}"
    );
    // A floor, the live count rounded down to a multiple of ten (230 when set): a builtin whose
    // rules stop registering drops the set's count under it. The rules are mostly `@gsd/core`'s.
    let floor = 230;
    let registered = env.registries().rules().len();
    assert!(
        registered >= floor,
        "{family:?}: {registered} rules, under the floor of {floor}"
    );
    let unworkable: Vec<&Diagnostic> = env
        .diagnostics()
        .filter(|d| ["W112", "W147", "W021"].contains(&d.code.as_str()))
        .collect();
    assert!(unworkable.is_empty(), "{family:?}: {unworkable:?}");
}
