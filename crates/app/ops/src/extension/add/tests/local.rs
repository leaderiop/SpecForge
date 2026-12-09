use super::*;

#[specforge_test(requirement = "FEATURE-028")]
#[specforge_test(requirement = "FEATURE-070")]
fn an_unusable_config_is_refused_before_anything_is_installed() {
    use crate::config::testing::{UNUSABLE, files_under};

    for config in UNUSABLE {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("specforge.json"), config).unwrap();
        let before = files_under(dir.path());
        let read = specforge_common::read_project_config(dir.path());
        let refused = crate::config::refusal(&read.problems[0]);

        for source in [
            Source::builtin("@code/core"),
            // A file that is not there: the config is refused first.
            Source::Local(dir.path().join("missing.wasm")),
            Source::Registry(PackageRef::parse("@acme/tool").unwrap()),
        ] {
            for dry_run in [false, true] {
                let request = AddRequest {
                    root: &specforge_common::ProjectRoot::of(dir.path()).unwrap(),
                    extensions: vec![source.clone().into()],
                    allow_unsigned: false,
                    dry_run,
                    caller: crate::testing::caller(),
                };
                let error =
                    add(&request, &crate::registry::Unconfigured("add"), &runtime()).unwrap_err();

                assert_eq!(error.error, refused, "{config}: {source:?}");
                assert_eq!(files_under(dir.path()), before, "{config}: {source:?}");
            }
        }
    }
}

#[specforge_test(requirement = "FEATURE-134")]
fn add_reinstalls_a_binary_that_changed() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join("specforge.json"),
        r#"{"name": "p", "version": "0.1.0", "extensions": []}"#,
    )
    .unwrap();
    let files = tempfile::tempdir().unwrap();
    let greet = files.path().join("greet.wasm");
    std::fs::write(&greet, GREET).unwrap();
    let request = AddRequest {
        root: &specforge_common::ProjectRoot::of(dir.path()).unwrap(),
        extensions: vec![Source::Local(greet).into()],
        allow_unsigned: false,
        dry_run: false,
        caller: crate::testing::caller(),
    };
    let unconfigured = crate::registry::Unconfigured("add");
    add(&request, &unconfigured, &runtime()).unwrap();
    let module = dir
        .path()
        .join(".specforge/extensions/@sdk/greet/extension.wasm");
    let pinned = std::fs::read(&module).unwrap();
    let mut changed = pinned.clone();
    changed.extend_from_slice(b"changed after install");
    std::fs::write(&module, &changed).unwrap();

    let added = add(&request, &unconfigured, &runtime()).unwrap();

    assert!(
        matches!(added.added[0].outcome, AddOutcome::Installed { .. }),
        "{:?}",
        added.added[0].outcome
    );
    assert_eq!(std::fs::read(&module).unwrap(), pinned);
    assert_eq!(added.writes.len(), 1, "only the module differed");

    // Now that it is the pinned binary again, adding it is a no-op.
    let again = add(&request, &unconfigured, &runtime()).unwrap();
    assert!(matches!(
        again.added[0].outcome,
        AddOutcome::AlreadyPresent { .. }
    ));
}

#[test]
fn add_refuses_a_binary_that_claims_a_builtins_name() {
    use crate::config::testing::files_under;
    let dir = project_with(EMPTY_PROJECT);
    let file = tempfile::tempdir().unwrap();
    let wasm = file.path().join("code-core.wasm");
    std::fs::write(&wasm, b"\0asm impostor").unwrap();
    let impostor = runtime().binary(b"\0asm impostor", declaring("@code/core", "9.9.9", &[]));
    let before = files_under(dir.path());

    let error = add(
        &local_request(
            &specforge_common::ProjectRoot::of(dir.path()).unwrap(),
            &wasm,
        ),
        &crate::registry::Unconfigured("add"),
        &impostor,
    )
    .unwrap_err();

    assert_eq!(error.error.code, "extension_conflict");
    assert_eq!(error.error.kind, OpErrorKind::Conflict);
    assert_eq!(
        error.error.message,
        "the extension declares the name of the builtin '@code/core'"
    );
    assert_eq!(
        error.error.suggestion.as_deref(),
        Some("enable the builtin instead: specforge add @code/core")
    );
    assert_eq!(files_under(dir.path()), before);
}

/// A local binary whose component declares a name v1.8 retired (ADR 0394), a build from the old tree say, is refused
/// as the name typed is: E028 with what to enable instead, and nothing written, so no later load is E028.
#[specforge_test(requirement = "INVARIANT-067")]
fn add_refuses_a_binary_that_declares_a_retired_name() {
    use crate::config::testing::files_under;
    let retired = &specforge_common::retired::RETIRED_EXTENSIONS[0];
    let dir = project_with(EMPTY_PROJECT);
    let file = tempfile::tempdir().unwrap();
    let wasm = file.path().join("old.wasm");
    std::fs::write(&wasm, b"\0asm old").unwrap();
    let package = retired.package();
    let old = runtime().binary(b"\0asm old", move || {
        use specforge_extension_sdk::{ContributionsBuilder, ExtensionMeta};
        ContributionsBuilder::new(ExtensionMeta::new(&package, "1.0.0"))
    });
    let before = files_under(dir.path());

    let error = add(
        &local_request(
            &specforge_common::ProjectRoot::of(dir.path()).unwrap(),
            &wasm,
        ),
        &crate::registry::Unconfigured("add"),
        &old,
    )
    .unwrap_err();

    assert_eq!(error.error.code.as_ref(), "E028");
    assert_eq!(error.error.kind, OpErrorKind::ExtensionNotFound);
    assert_eq!(error.error.message, retired.message());
    assert_eq!(
        error.error.suggestion.as_deref(),
        Some(retired.instead().as_str())
    );
    assert_eq!(files_under(dir.path()), before);
}

#[specforge_test(requirement = "FEATURE-106")]
fn a_local_path_that_names_nothing_is_e040() {
    use crate::config::testing::files_under;
    let dir = project_with(EMPTY_PROJECT);
    let registry = crate::registry::Unconfigured("add");

    let before = files_under(dir.path());
    let missing = dir.path().join("missing.wasm");
    let error = add(
        &local_request(
            &specforge_common::ProjectRoot::of(dir.path()).unwrap(),
            &missing,
        ),
        &registry,
        &runtime(),
    )
    .unwrap_err();
    assert_eq!(error.error.code, "E040");
    assert_eq!(
        error.error.message,
        format!("no extension binary at {}", missing.display())
    );
    assert_eq!(files_under(dir.path()), before);
    assert_eq!(files_under(dir.path()), before);
}

#[test]
fn an_empty_directory_is_no_extension_crate() {
    use crate::config::testing::files_under;
    let dir = project_with(EMPTY_PROJECT);
    let before = files_under(dir.path());
    let scratch = tempfile::tempdir().unwrap();
    let directory = scratch.path().join("a-directory");
    std::fs::create_dir(&directory).unwrap();

    let error = add(
        &local_request(
            &specforge_common::ProjectRoot::of(dir.path()).unwrap(),
            &directory,
        ),
        &crate::registry::Unconfigured("add"),
        &runtime(),
    )
    .unwrap_err();

    assert_eq!(error.error.code, "E040");
    assert!(
        error.error.message.starts_with("no built component in"),
        "{}",
        error.error.message
    );
    assert_eq!(files_under(dir.path()), before);
}

#[specforge_test(requirement = "FEATURE-106")]
fn a_crate_directory_installs_its_built_component() {
    let dir = project_with(EMPTY_PROJECT);
    let scratch = tempfile::tempdir().unwrap();
    let krate = scratch.path().join("greet-ext");
    let release = krate.join("target/wasm32-wasip2/release");
    std::fs::create_dir_all(&release).unwrap();
    std::fs::write(
        krate.join("Cargo.toml"),
        "[package]\nname = \"greet-ext\"\nversion = \"0.1.0\"\n",
    )
    .unwrap();
    let component = release.join("greet_ext.wasm");
    std::fs::write(&component, GREET).unwrap();

    let added = add(
        &local_request(
            &specforge_common::ProjectRoot::of(dir.path()).unwrap(),
            &krate,
        ),
        &crate::registry::Unconfigured("add"),
        &runtime(),
    )
    .unwrap();

    assert!(
        matches!(added.added[0].outcome, AddOutcome::Installed { .. }),
        "{:?}",
        added.added[0].outcome
    );
    let lock = std::fs::read_to_string(dir.path().join("specforge.lock")).unwrap();
    assert!(
        lock.contains("local:")
            && lock.contains("greet-ext/target/wasm32-wasip2/release/greet_ext.wasm\""),
        "{lock}"
    );
}

#[test]
fn a_local_file_that_is_no_extension_is_e028() {
    use crate::config::testing::files_under;
    let dir = project_with(EMPTY_PROJECT);
    let file = tempfile::tempdir().unwrap();
    let wasm = file.path().join("junk.wasm");
    std::fs::write(&wasm, b"not wasm").unwrap();
    let before = files_under(dir.path());

    let error = add(
        &local_request(
            &specforge_common::ProjectRoot::of(dir.path()).unwrap(),
            &wasm,
        ),
        &crate::registry::Unconfigured("add"),
        &InProcessRuntime::new(),
    )
    .unwrap_err();

    assert_eq!(error.error.code, "E028");
    assert!(
        error
            .error
            .message
            .starts_with("not a loadable SpecForge extension:"),
        "{}",
        error.error.message
    );
    assert!(
        error
            .error
            .suggestion
            .as_deref()
            .unwrap()
            .contains("specforge-extension-sdk")
    );
    assert_eq!(files_under(dir.path()), before);
}

#[specforge_test(requirement = "FEATURE-134")]
fn an_unreadable_lock_refuses_before_the_local_file_is_read() {
    let dir = project_with(EMPTY_PROJECT);
    std::fs::write(dir.path().join("specforge.lock"), "not a lock {{{").unwrap();
    let missing = dir.path().join("missing.wasm");

    let error = add(
        &local_request(
            &specforge_common::ProjectRoot::of(dir.path()).unwrap(),
            &missing,
        ),
        &crate::registry::Unconfigured("add"),
        &runtime(),
    )
    .unwrap_err();

    assert_eq!(error.error.code, "E033");
    assert_eq!(
        std::fs::read_to_string(dir.path().join("specforge.lock")).unwrap(),
        "not a lock {{{"
    );
}

#[specforge_test(requirement = "FEATURE-134")]
fn a_candidate_is_read_in_the_runtime_the_caller_passes() {
    let dir = project_with(EMPTY_PROJECT);
    let files = tempfile::tempdir().unwrap();
    let greet = files.path().join("greet.wasm");
    std::fs::write(&greet, GREET).unwrap();
    let runtime = runtime();

    add(
        &local_request(
            &specforge_common::ProjectRoot::of(dir.path()).unwrap(),
            &greet,
        ),
        &crate::registry::Unconfigured("add"),
        &runtime,
    )
    .unwrap();

    let handshakes: Vec<_> = runtime
        .calls()
        .into_iter()
        .filter(|call| call.extension == "__candidate" && call.export == "__handshake")
        .collect();
    assert_eq!(handshakes.len(), 1, "{handshakes:?}");
    assert!(
        !specforge_wasm::WasmRuntime::unload(&runtime, "__candidate"),
        "the candidate is left unloaded"
    );
}

#[test]
fn add_reads_specforge_json_once_before_its_edit() {
    let dir = project_with(
        r#"{"name": "p", "version": "0.1.0", "exclude": ["keep", "drafts"], "extensions": []}"#,
    );
    let files = tempfile::tempdir().unwrap();
    let greet = files.path().join("greet.wasm");
    std::fs::write(&greet, GREET).unwrap();

    let added = add(
        &local_request(
            &specforge_common::ProjectRoot::of(dir.path()).unwrap(),
            &greet,
        ),
        &crate::registry::Unconfigured("add"),
        &runtime(),
    )
    .unwrap();

    assert!(matches!(
        added.added[0].outcome,
        AddOutcome::Installed { .. }
    ));
    assert_eq!(added.extensions_enabled, 1);
    let config: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(dir.path().join("specforge.json")).unwrap())
            .unwrap();
    assert_eq!(config["exclude"], serde_json::json!(["keep", "drafts"]));
    assert_eq!(config["extensions"], serde_json::json!(["@sdk/greet"]));
}

#[test]
fn a_missing_config_is_config_not_found_with_the_hint_to_init() {
    let dir = tempfile::tempdir().unwrap();
    let request = AddRequest {
        root: &specforge_common::ProjectRoot::of(dir.path()).unwrap(),
        extensions: vec![Source::builtin("@code/core").into()],
        allow_unsigned: false,
        dry_run: false,
        caller: crate::testing::caller(),
    };

    let error = add(&request, &crate::registry::Unconfigured("add"), &runtime()).unwrap_err();

    assert_eq!(error.error.code, "config_not_found");
    assert!(error.error.suggestion.unwrap().contains("specforge init"));
    assert!(!dir.path().join("specforge.json").exists());
}

#[cfg(unix)]
#[test]
fn an_add_writes_nothing_outside_its_project_whatever_bound_its_caller_lends() {
    use crate::config::testing::files_under;
    let dir = project_with(EMPTY_PROJECT);
    let (_files, wasm) = greet_file();
    // The lock lives in a sibling directory the project links to.
    let sibling = tempfile::tempdir().unwrap();
    let target = sibling.path().join("specforge.lock");
    std::fs::write(&target, r#"{"lockfile_version": 1, "entries": []}"#).unwrap();
    std::os::unix::fs::symlink(&target, dir.path().join("specforge.lock")).unwrap();
    let (lock_before, files_before) = (std::fs::read(&target).unwrap(), files_under(dir.path()));
    // A bound wider than the project, holding the sibling too.
    let wide = crate::Containment::within(&std::env::temp_dir());

    let error = add(
        &AddRequest {
            caller: crate::testing::bounded(&wide),
            ..local_request(
                &specforge_common::ProjectRoot::of(dir.path()).unwrap(),
                &wasm,
            )
        },
        &crate::registry::Unconfigured("add"),
        &runtime(),
    )
    .unwrap_err();

    assert_eq!(error.error.code, crate::OUTSIDE_ROOT, "{error:?}");
    assert_eq!(std::fs::read(&target).unwrap(), lock_before);
    assert_eq!(files_under(dir.path()), files_before);
}

#[cfg(unix)]
#[specforge_test(requirement = "FEATURE-134")]
fn an_add_whose_installs_are_all_present_writes_no_lock_and_is_not_bounded_by_it() {
    use crate::config::testing::files_under;
    let dir = project_with(EMPTY_PROJECT);
    let (_files, wasm) = greet_file();
    let root = specforge_common::ProjectRoot::of(dir.path()).unwrap();
    let runtime = serving_builtin(
        runtime(),
        "@code/core",
        declaring("@code/core", "1.0.0", &[]),
    );
    // Installed and enabled first, by an unbounded caller.
    add(
        &local_request(&root, &wasm),
        &crate::registry::Unconfigured("add"),
        &runtime,
    )
    .unwrap();
    // Then the lock is moved to a sibling and linked back: reading it is fine, writing it would leave the project.
    let sibling = tempfile::tempdir().unwrap();
    let target = sibling.path().join("specforge.lock");
    std::fs::rename(dir.path().join("specforge.lock"), &target).unwrap();
    std::os::unix::fs::symlink(&target, dir.path().join("specforge.lock")).unwrap();
    let (lock_before, files_before) = (std::fs::read(&target).unwrap(), files_under(dir.path()));
    let wide = crate::Containment::within(&std::env::temp_dir());

    let added = add(
        &AddRequest {
            extensions: vec![
                Source::Local(wasm.clone()).into(),
                Source::builtin("@code/core").into(),
            ],
            caller: crate::testing::bounded(&wide),
            ..local_request(&root, &wasm)
        },
        &crate::registry::Unconfigured("add"),
        &runtime,
    )
    .unwrap();

    assert!(
        matches!(added.added[0].outcome, AddOutcome::AlreadyPresent { .. }),
        "{added:?}"
    );
    assert!(
        matches!(
            added.added[1].outcome,
            AddOutcome::Builtin { changed: true, .. }
        ),
        "{added:?}"
    );
    assert_eq!(added.writes.named(Some(dir.path())), ["specforge.json"]);
    assert_eq!(std::fs::read(&target).unwrap(), lock_before);
    // Only specforge.json changed in the project.
    let after = files_under(dir.path());
    assert_eq!(after.len(), files_before.len());
    assert!(after.iter().all(|(path, bytes)| {
        path.ends_with("specforge.json") || files_before.get(path) == Some(bytes)
    }));
}

#[cfg(unix)]
#[specforge_test(requirement = "FEATURE-134")]
fn a_local_path_the_lock_cannot_record_is_refused_before_anything_is_written() {
    use crate::config::testing::files_under;

    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join("specforge.json"),
        r#"{"name": "p", "version": "0.1.0", "extensions": []}"#,
    )
    .unwrap();
    let files = tempfile::tempdir().unwrap();
    let greet = files.path().join("a\nb.wasm");
    std::fs::write(&greet, GREET).unwrap();
    let before = files_under(dir.path());

    for dry_run in [false, true] {
        let request = AddRequest {
            root: &specforge_common::ProjectRoot::of(dir.path()).unwrap(),
            extensions: vec![Source::Local(greet.clone()).into()],
            allow_unsigned: false,
            dry_run,
            caller: crate::testing::caller(),
        };

        let error = add(&request, &crate::registry::Unconfigured("add"), &runtime()).unwrap_err();

        assert_eq!(error.error.code, "E054", "dry run {dry_run}: {error:?}");
        assert_eq!(files_under(dir.path()), before, "dry run {dry_run}");
    }
}

/// `add` of a local file whose bytes spell `version` and `peers`, dry run or not: `code`, nothing written.
fn refused_before_anything_is_written(
    code: &str,
    version: &str,
    peers: &[specforge_protocol_types::PeerDependency],
) {
    use crate::config::testing::files_under;

    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join("specforge.json"),
        r#"{"name": "p", "version": "0.1.0", "extensions": []}"#,
    )
    .unwrap();
    let files = tempfile::tempdir().unwrap();
    let wasm = files.path().join("greet.wasm");
    std::fs::write(
        &wasm,
        specforge_wasm::testing::spelled_module("@sdk/greet", version, peers),
    )
    .unwrap();
    let before = files_under(dir.path());

    for dry_run in [false, true] {
        let request = AddRequest {
            root: &specforge_common::ProjectRoot::of(dir.path()).unwrap(),
            extensions: vec![Source::Local(wasm.clone()).into()],
            allow_unsigned: false,
            dry_run,
            caller: crate::testing::caller(),
        };

        let error = add(&request, &crate::registry::Unconfigured("add"), &runtime()).unwrap_err();

        assert_eq!(error.error.code, code, "dry run {dry_run}: {error:?}");
        assert_eq!(files_under(dir.path()), before, "dry run {dry_run}");
    }
}

#[specforge_test(requirement = "FEATURE-134")]
fn a_local_file_declaring_a_version_that_is_no_semver_version_is_refused_before_anything_is_written()
 {
    refused_before_anything_is_written("E072", "0.1.x", &[]);
}

#[specforge_test(requirement = "FEATURE-134")]
fn a_local_file_declaring_a_peer_with_a_control_character_is_refused_before_anything_is_written() {
    let peer = specforge_protocol_types::PeerDependency {
        name: "@x/y\u{1b}[2J".to_string(),
        version: "^1".to_string(),
        optional: false,
    };
    refused_before_anything_is_written("E027", "0.1.0", &[peer]);
}
