use super::*;
use crate::registry::NO_REGISTRY;

#[specforge_test(requirement = "FEATURE-135")]
fn an_update_of_a_name_the_lock_does_not_hold_is_refused() {
    let dir = enabled_project(vec![entry("@acme/a", "1.0.0", "registry", &[])]);
    let registry = MemoryRegistry::new().serving(old("@acme/a", "1.1.0"));
    let root = specforge_common::ProjectRoot::of(dir.path()).unwrap();
    let named = |name| UpdateRequest {
        name: Some(name),
        ..request(&root, Reach::Major)
    };

    let typo = update(&named("@nope/typo"), &registry, &runtime()).unwrap_err();
    assert_eq!(typo.code, "extension_not_found", "{typo:?}");
    assert_eq!(typo.message, "extension '@nope/typo' is not installed");

    let bad = update(&named("Bad Name"), &registry, &runtime()).unwrap_err();
    assert_eq!(bad.code, "E072", "{bad:?}");

    let builtin = update(&named("@gsd/core"), &registry, &runtime()).unwrap_err();
    assert_eq!(builtin.code, "extension_not_found", "{builtin:?}");
    assert_eq!(builtin.message, "extension '@gsd/core' is not installed");
    assert_eq!(
        builtin.suggestion.as_deref(),
        Some("builtins are part of specforge: update specforge to update them")
    );
    assert!(registry.asked().is_empty(), "no registry is asked");
}

#[test]
fn no_lock_and_no_registry_fail_outright() {
    let empty = tempfile::tempdir().unwrap();
    let error = update(
        &request(
            &specforge_common::ProjectRoot::of(empty.path()).unwrap(),
            Reach::Compatible,
        ),
        &MemoryRegistry::new(),
        &runtime(),
    )
    .unwrap_err();
    assert!(error.is(NO_LOCK), "{error:?}");

    let dir = enabled_project(vec![entry("@sdk/greet", "0.0.9", "registry", &[])]);
    let unconfigured = crate::registry::Unconfigured("update");
    let error = update(
        &request(
            &specforge_common::ProjectRoot::of(dir.path()).unwrap(),
            Reach::Compatible,
        ),
        &unconfigured,
        &runtime(),
    )
    .unwrap_err();
    assert!(error.is(NO_REGISTRY), "{error:?}");
}

#[specforge_test(requirement = "FEATURE-028")]
#[specforge_test(requirement = "FEATURE-070")]
fn an_unusable_config_is_refused_before_the_lock_is_read() {
    use crate::config::testing::{UNUSABLE, files_under};

    for config in UNUSABLE {
        // With a lock and without one: the config is refused first.
        for locked in [true, false] {
            let dir = if locked {
                enabled_project(vec![entry("@sdk/greet", "0.0.9", "registry", &[])])
            } else {
                tempfile::tempdir().unwrap()
            };
            std::fs::write(dir.path().join("specforge.json"), config).unwrap();
            let before = files_under(dir.path());
            let read = specforge_common::read_project_config(dir.path());
            let refused = crate::config::refusal(&read.problems[0]);

            let unconfigured = crate::registry::Unconfigured("update");
            let error = update(
                &request(
                    &specforge_common::ProjectRoot::of(dir.path()).unwrap(),
                    Reach::Compatible,
                ),
                &unconfigured,
                &runtime(),
            )
            .unwrap_err();

            assert_eq!(error, refused, "{config}, locked: {locked}");
            assert_eq!(files_under(dir.path()), before, "{config}");
        }
    }
}

#[specforge_test(requirement = "FEATURE-135")]
fn an_update_over_an_unreadable_lock_is_refused_as_add_refuses_it() {
    use crate::extension::{AddRequest, add};

    let dir = enabled_project(vec![entry("@sdk/greet", "0.0.9", "registry", &[])]);
    std::fs::write(lock_path(dir.path()), "not a lock {{{").unwrap();
    let registry = MemoryRegistry::new().serving(greet_published());
    let root = specforge_common::ProjectRoot::of(dir.path()).unwrap();

    let updated = update(&request(&root, Reach::Major), &registry, &runtime()).unwrap_err();
    let added = add(
        &AddRequest {
            root: &root,
            extensions: vec![dir.path().join("missing.wasm").display().to_string()],
            allow_unsigned: false,
            dry_run: false,
            caller: crate::testing::caller(),
        },
        &registry,
        &runtime(),
    )
    .unwrap_err();

    assert_eq!(updated, added.error);
    assert_eq!(updated.kind, OpErrorKind::SchemaMismatch);
    assert!(registry.asked().is_empty(), "no registry is asked");
    assert_eq!(
        std::fs::read_to_string(lock_path(dir.path())).unwrap(),
        "not a lock {{{"
    );
}

#[specforge_test(requirement = "FEATURE-135")]
fn a_registry_that_cannot_be_opened_refuses_the_update_once() {
    use crate::config::testing::files_under;
    for error in [
        OpError::coded(
            OpErrorKind::SchemaMismatch,
            specforge_common::codes::E067,
            "Failed to parse registry entry at index 0",
        ),
        OpError::coded(
            OpErrorKind::PreconditionFailed,
            specforge_common::codes::R012,
            "invalid credentials file format",
        ),
    ] {
        let dir = enabled_project(vec![
            entry("@acme/a", "1.0.0", "registry", &[]),
            entry("@acme/b", "1.0.0", "registry", &[]),
        ]);
        let registry = MemoryRegistry::new()
            .serving(old("@acme/a", "1.1.0"))
            .refusing_open(error.clone());
        let root = specforge_common::ProjectRoot::of(dir.path()).unwrap();
        let before = files_under(dir.path());

        let refused = update(&request(&root, Reach::Major), &registry, &runtime()).unwrap_err();

        assert_eq!(refused, error);
        assert!(registry.asked().is_empty());
        assert_eq!(files_under(dir.path()), before);
    }
}

#[test]
fn an_update_of_local_installs_opens_no_registry() {
    let dir = enabled_project(vec![
        entry("@sdk/greet", "0.0.9", "local:greet.wasm", &[]),
        entry("@acme/a", "1.0.0", "registry", &[]),
    ]);
    let registry = MemoryRegistry::new().refusing_open(OpError::coded(
        OpErrorKind::SchemaMismatch,
        specforge_common::codes::E067,
        "Failed to parse registry entry at index 0",
    ));
    let root = specforge_common::ProjectRoot::of(dir.path()).unwrap();

    let local = UpdateRequest {
        name: Some("@sdk/greet"),
        ..request(&root, Reach::Major)
    };
    let outcome = update(&local, &registry, &runtime()).unwrap();
    assert!(matches!(
        outcome.extensions[0].status,
        UpdateStatus::NotFromRegistry { .. }
    ));

    let all = update(&request(&root, Reach::Major), &registry, &runtime()).unwrap_err();
    assert!(all.is(specforge_common::codes::E067), "{all:?}");
}

/// The E028 an update answers for a lock entry under `name`, a name v1.8 retired.
fn retired_refusal(name: &str) -> UpdateStatus {
    let retired = specforge_common::retired::retired_extension(name).unwrap();
    UpdateStatus::Failed(
        OpError::coded(
            OpErrorKind::ExtensionNotFound,
            specforge_common::codes::E028,
            retired.message(),
        )
        .with_suggestion(retired.instead()),
    )
}

#[specforge_test(requirement = "FEATURE-135")]
fn a_retired_lock_entry_is_e028_and_no_registry_is_opened_for_it() {
    // Built from the host list, so no line here spells a retired name (the gate's X3 row).
    let software = specforge_common::retired::RETIRED_EXTENSIONS[0].package();
    let dir = enabled_project(vec![entry(&software, "1.0.0", "registry", &[])]);
    // Opening this registry fails: an update that opens it is refused outright.
    let registry = MemoryRegistry::new()
        .serving(old(&software, "1.1.0"))
        .refusing_open(OpError::coded(
            OpErrorKind::SchemaMismatch,
            specforge_common::codes::E067,
            "Failed to parse registry entry at index 0",
        ));
    let root = specforge_common::ProjectRoot::of(dir.path()).unwrap();
    let lock_before = std::fs::read(lock_path(dir.path())).unwrap();

    let named = UpdateRequest {
        name: Some(&software),
        ..request(&root, Reach::Major)
    };
    for req in [request(&root, Reach::Major), named] {
        let outcome = update(&req, &registry, &runtime()).unwrap();
        assert!(!outcome.applied());
        assert_eq!(
            outcome.extensions,
            [ExtensionUpdate {
                name: software.clone(),
                status: retired_refusal(&software),
            }]
        );
        let UpdateStatus::Failed(error) = &outcome.extensions[0].status else {
            unreachable!()
        };
        assert_eq!(
            error.message,
            format!("extension '{software}' was retired in v1.8 (ADR 0394)")
        );
        assert_eq!(
            error.suggestion.as_deref(),
            Some("enable \"@gsd/core\" instead (its requirements are @gsd/core requirements now)")
        );
    }
    assert!(registry.asked().is_empty(), "{:?}", registry.asked());
    assert_eq!(std::fs::read(lock_path(dir.path())).unwrap(), lock_before);
}

#[specforge_test(requirement = "FEATURE-135")]
fn an_entry_beside_a_retired_one_is_asked_and_the_retired_one_is_not() {
    let vitest = specforge_common::retired::RETIRED_EXTENSIONS[6].package();
    let dir = enabled_project(vec![
        entry(&vitest, "1.0.0", "registry", &[]),
        entry("@sdk/greet", "0.0.9", "registry", &[]),
    ]);
    let registry = MemoryRegistry::new()
        .serving(old(&vitest, "1.1.0"))
        .serving(old("@sdk/greet", "0.0.9"))
        .serving(greet_published());
    let root = specforge_common::ProjectRoot::of(dir.path()).unwrap();
    let lock_before = std::fs::read(lock_path(dir.path())).unwrap();

    let outcome = update(&request(&root, Reach::Major), &registry, &runtime()).unwrap();

    assert_eq!(status_of(&outcome, &vitest), &retired_refusal(&vitest));
    // greet's newer version is fetched and checked as before; the retired entry's failure holds
    // it back, as any failure does.
    assert!(!outcome.applied());
    assert!(matches!(
        status_of(&outcome, "@sdk/greet"),
        UpdateStatus::Updated { to, .. } if to == "0.1.0"
    ));
    let asked: Vec<String> = registry
        .asked()
        .iter()
        .map(|asked| format!("{asked:?}"))
        .collect();
    assert!(
        asked.iter().all(|asked| !asked.contains(&vitest)),
        "{asked:?}"
    );
    assert!(fetched(&registry), "{asked:?}");
    assert_eq!(std::fs::read(lock_path(dir.path())).unwrap(), lock_before);
}
