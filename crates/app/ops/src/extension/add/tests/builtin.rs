use super::*;

fn builtin_request<'a>(
    root: &'a specforge_common::ProjectRoot,
    name: &'static str,
) -> AddRequest<'a> {
    AddRequest {
        root,
        extensions: vec![Source::builtin(name).into()],
        allow_unsigned: false,
        dry_run: false,
        caller: crate::testing::caller(),
    }
}

/// `runtime()`, also serving the builtin `@rust/test` and its required peer chain as their
/// pinned handshakes declare it: `@rust/test` requires `@code/core` and `@rust/source`,
/// `@rust/source` requires `@code/core` and `@rust/cargo`, `@rust/cargo` requires `@code/core`.
fn runtime_with_rust_test() -> InProcessRuntime {
    let runtime = serving_builtin(
        runtime(),
        "@rust/test",
        declaring(
            "@rust/test",
            "1.0.0",
            &[
                ("@code/core", "^1.1", false),
                ("@rust/source", "^1.0", false),
            ],
        ),
    );
    let runtime = serving_builtin(
        runtime,
        "@rust/source",
        declaring(
            "@rust/source",
            "1.0.0",
            &[
                ("@code/core", "^1.1", false),
                ("@rust/cargo", "^1.0", false),
            ],
        ),
    );
    let runtime = serving_builtin(
        runtime,
        "@rust/cargo",
        declaring("@rust/cargo", "1.0.0", &[("@code/core", "^1.1", false)]),
    );
    serving_builtin(runtime, "@code/core", declaring("@code/core", "1.4.0", &[]))
}

#[specforge_test(requirement = "FEATURE-106")]
fn a_builtin_is_enabled_after_its_required_builtin_peers() {
    let dir = project_with(EMPTY_PROJECT);

    let added = add(
        &builtin_request(
            &specforge_common::ProjectRoot::of(dir.path()).unwrap(),
            "@gsd/core",
        ),
        &crate::registry::Unconfigured("add"),
        &runtime_with_gsd_core(),
    )
    .unwrap();

    // `@specforge/checks` sorts after `@gsd/core`: an order by name fails here.
    assert_eq!(
        added.added[0].outcome,
        AddOutcome::Builtin {
            name: "@gsd/core",
            changed: true,
            peers_enabled: vec!["@specforge/checks"],
        }
    );
    assert_eq!(added.writes.named(Some(dir.path())), ["specforge.json"]);
    assert_eq!(
        specforge_common::read_project_config(dir.path())
            .config
            .extensions,
        ["@specforge/checks", "@gsd/core"]
    );
    assert_eq!(added.extensions_enabled, 2);
}

#[test]
fn extensions_enabled_counts_the_string_entries_after_the_add() {
    let dir =
        project_with(r#"{"name":"p","version":"0.1.0","extensions":[1,"@specforge/checks"]}"#);
    let registry = crate::registry::Unconfigured("add");
    let project = specforge_common::ProjectRoot::of(dir.path()).unwrap();
    let request = builtin_request(&project, "@gsd/core");
    // `@gsd/core` as its pinned handshake declares it: `@specforge/checks` required (already
    // enabled here), `@code/core` optional (absent, and not enabled by the add).
    let runtime = serving_builtin(
        serving_builtin(
            runtime(),
            "@gsd/core",
            declaring(
                "@gsd/core",
                "1.1.0",
                &[
                    ("@code/core", "^1.0", true),
                    ("@specforge/checks", "^1.0", false),
                ],
            ),
        ),
        "@specforge/checks",
        declaring("@specforge/checks", "1.0.0", &[]),
    );

    let added = add(&request, &registry, &runtime).unwrap();
    assert_eq!(
        added.added[0].outcome,
        AddOutcome::Builtin {
            name: "@gsd/core",
            changed: true,
            peers_enabled: vec![],
        }
    );
    assert_eq!(added.extensions_enabled, 2);

    let again = add(&request, &registry, &runtime).unwrap();
    assert!(matches!(
        again.added[0].outcome,
        AddOutcome::Builtin { changed: false, .. }
    ));
    assert!(again.writes.is_empty());
    assert_eq!(again.extensions_enabled, 2);
}

#[specforge_test(requirement = "FEATURE-106")]
fn a_builtin_whose_declaration_cannot_be_read_is_refused() {
    use crate::config::testing::files_under;
    let dir = project_with(EMPTY_PROJECT);
    let before = files_under(dir.path());

    let error = add(
        &builtin_request(
            &specforge_common::ProjectRoot::of(dir.path()).unwrap(),
            "@rust/test",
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
            .starts_with("the builtin '@rust/test' does not load: "),
        "{}",
        error.error.message
    );
    assert_eq!(files_under(dir.path()), before);
}

#[specforge_test(requirement = "FEATURE-106")]
fn add_enables_what_a_required_builtin_requires_too() {
    let dir = project_with(EMPTY_PROJECT);
    let registry = crate::registry::Unconfigured("add");

    // `@rust/source` requires `@rust/cargo`, which requires `@code/core`: the walk is transitive.
    // (This chain's order is also its order by name; the test above pins the order.)
    let added = add(
        &builtin_request(
            &specforge_common::ProjectRoot::of(dir.path()).unwrap(),
            "@rust/source",
        ),
        &registry,
        &runtime_with_rust_test(),
    )
    .unwrap();

    assert_eq!(
        added.added[0].outcome,
        AddOutcome::Builtin {
            name: "@rust/source",
            changed: true,
            peers_enabled: vec!["@code/core", "@rust/cargo"],
        }
    );
    assert_eq!(
        specforge_common::read_project_config(dir.path())
            .config
            .extensions,
        ["@code/core", "@rust/cargo", "@rust/source"]
    );
    assert_eq!(added.writes.named(Some(dir.path())), ["specforge.json"]);

    // A cycle among required builtins stops the walk: the registry build
    // reports it, and the add succeeds. (No surviving builtin pair is a
    // cycle, so the two declare one.)
    let cyclic_dir = project_with(EMPTY_PROJECT);
    let cycle = serving_builtin(
        serving_builtin(
            runtime(),
            "@rust/cargo",
            declaring("@rust/cargo", "1.0.0", &[("@code/core", "^1.1", false)]),
        ),
        "@code/core",
        declaring("@code/core", "1.4.0", &[("@rust/cargo", "^1.0", false)]),
    );
    let added = add(
        &builtin_request(
            &specforge_common::ProjectRoot::of(cyclic_dir.path()).unwrap(),
            "@rust/cargo",
        ),
        &registry,
        &cycle,
    )
    .unwrap();
    assert!(matches!(
        added.added[0].outcome,
        AddOutcome::Builtin { changed: true, .. }
    ));
}

#[specforge_test(requirement = "FEATURE-106")]
fn a_required_builtin_peer_the_embedded_one_does_not_satisfy_is_refused() {
    use crate::config::testing::files_under;
    let dir = project_with(EMPTY_PROJECT);
    let before = files_under(dir.path());
    // `@rust/cargo` wants `@code/core` ^2.0 (a requirement its pinned handshake does not
    // state); the `@code/core` this specforge embeds is 1.4.0.
    let runtime = serving_builtin(
        serving_builtin(
            runtime(),
            "@rust/cargo",
            declaring("@rust/cargo", "1.0.0", &[("@code/core", "^2.0", false)]),
        ),
        "@code/core",
        declaring("@code/core", "1.4.0", &[]),
    );

    let error = add(
        &builtin_request(
            &specforge_common::ProjectRoot::of(dir.path()).unwrap(),
            "@rust/cargo",
        ),
        &crate::registry::Unconfigured("add"),
        &runtime,
    )
    .unwrap_err();

    assert_eq!(error.error.code, "E027");
    assert_eq!(
        error.error.message,
        "extension '@rust/cargo' requires peer dependency '@code/core' ^2.0 but version 1.4.0 is installed"
    );
    assert_eq!(
        error.error.suggestion.as_deref(),
        Some("this specforge build's builtin extensions disagree: reinstall specforge")
    );
    assert_eq!(files_under(dir.path()), before);
}

#[cfg(unix)]
#[specforge_test(requirement = "FEATURE-134")]
fn a_failed_builtin_edit_enables_no_peer() {
    use std::os::unix::fs::PermissionsExt;
    let dir = project_with(EMPTY_PROJECT);
    let config = dir.path().join("specforge.json");
    std::fs::set_permissions(&config, std::fs::Permissions::from_mode(0o444)).unwrap();
    let before = std::fs::read(&config).unwrap();

    let error = add(
        &builtin_request(
            &specforge_common::ProjectRoot::of(dir.path()).unwrap(),
            "@rust/test",
        ),
        &crate::registry::Unconfigured("add"),
        &runtime_with_rust_test(),
    )
    .unwrap_err();
    std::fs::set_permissions(&config, std::fs::Permissions::from_mode(0o644)).unwrap();

    assert_eq!(error.error.code, crate::FILE_UNWRITABLE, "{error:?}");
    assert!(error.error.writes.is_empty());
    assert_eq!(std::fs::read(&config).unwrap(), before);
}

#[specforge_test(requirement = "FEATURE-106")]
fn a_builtin_asked_at_a_version_this_specforge_does_not_embed_is_refused() {
    use crate::config::testing::files_under;
    let dir = project_with(EMPTY_PROJECT);
    let root = specforge_common::ProjectRoot::of(dir.path()).unwrap();
    let registry = crate::registry::Unconfigured("add");
    let runtime = runtime_with_rust_test();
    let before = files_under(dir.path());

    for (specifier, code) in [
        ("@rust/test@9.0.0", "R-RES-004"),
        ("@rust/test@^2", "R-RES-004"),
        ("@rust/test@banana", "R-RES-003"),
        ("@rust/test@", "E054"),
    ] {
        let refused = add(
            &several(&root, vec![specifier.into()], false),
            &registry,
            &runtime,
        )
        .unwrap_err();
        assert_eq!(refused.error.code, code, "{specifier}: {:?}", refused.error);
        if code == "R-RES-004" {
            assert!(
                refused.error.message.contains("Available: 1.0.0"),
                "{}",
                refused.error.message
            );
        }
        assert_eq!(files_under(dir.path()), before, "{specifier}");
    }

    let dry = add(
        &several(&root, vec!["@rust/test@9.0.0".into()], true),
        &registry,
        &runtime,
    )
    .unwrap_err();
    assert_eq!(dry.error.code, "R-RES-004");

    for specifier in ["@rust/test@^1", "@rust/test@1.0.0", "@rust/test@latest"] {
        let added = add(
            &several(&root, vec![specifier.into()], false),
            &registry,
            &runtime,
        )
        .unwrap_or_else(|e| panic!("{specifier}: {:?}", e.error));
        assert!(
            matches!(added.added[0].outcome, AddOutcome::Builtin { .. }),
            "{specifier}"
        );
    }
}
