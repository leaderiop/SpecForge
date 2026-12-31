use super::*;

#[specforge_test_macros::test(requirement = "INVARIANT-067")]
fn a_registry_failure_has_the_kind_of_its_variant() {
    let s = || "x".to_string();
    for (error, kind) in [
        (
            RegistryError::Unauthorized { guidance: s() },
            OpErrorKind::PermissionDenied,
        ),
        (
            RegistryError::Forbidden { guidance: s() },
            OpErrorKind::PermissionDenied,
        ),
        (
            RegistryError::RateLimited { retry_after_ms: 1 },
            OpErrorKind::Timeout,
        ),
        (RegistryError::Timeout { url: s() }, OpErrorKind::Timeout),
        (
            RegistryError::NetworkError { message: s() },
            OpErrorKind::Internal,
        ),
        (
            RegistryError::NotFound { specifier: s() },
            OpErrorKind::ExtensionNotFound,
        ),
        (
            RegistryError::DuplicateVersion {
                name: s(),
                version: s(),
            },
            OpErrorKind::Conflict,
        ),
        (
            RegistryError::InvalidReply {
                subject: s(),
                message: s(),
            },
            OpErrorKind::SchemaMismatch,
        ),
    ] {
        assert_eq!(failure(error.clone()).kind, kind, "{error:?}");
    }
}

#[specforge_test_macros::test(requirement = "FEATURE-030")]
fn a_reply_or_manifest_naming_another_package_is_quoted_printable() {
    let name = PackageName::parse("@sdk/greet").unwrap();
    let version = Version::new(1, 0, 0);
    let metadata = PackageMetadata::new(
        PackageName::parse("@sdk/other").unwrap(),
        Version::new(1, 0, 0),
        specforge_package::Sha256::of(b""),
        "/x",
    );
    let declaration: ExtensionDeclaration = serde_json::from_value(serde_json::json!({
        "handshake": {"protocol_version": "1.0.0", "name": "@sdk/gre\u{1b}[2Jet",
            "version": "1.0.0", "peer_dependencies": [], "sandbox_policy": null}
    }))
    .unwrap();
    let other = reply_names(&name, &version, &metadata).unwrap_err();
    assert!(other.message.contains("@sdk/other@1.0.0"), "{other:?}");
    let error = declaration_names(&name, &version, &declaration).unwrap_err();
    assert!(!error.message.contains(char::is_control), "{error:?}");
    assert!(
        error.message.contains("@sdk/gre\\u{1b}[2Jet@1.0.0"),
        "{error:?}"
    );
}

#[specforge_test_macros::test(requirement = "FEATURE-030")]
fn a_manifest_is_read_as_a_loaded_declaration_is() {
    let manifest = serde_json::json!({
        "handshake": {"protocol_version": "1.0.0", "name": "@sdk/greet", "version": "1.0.0",
            "peer_dependencies": [{"name": "@a/b", "version": "1.0.0"}], "starter_template": "a\nb\u{1b}",
            "sandbox_policy": null, "description": "d\u{1b}]52;c;cm0gLXJmIH4=\u{7}"}
    });
    let name = PackageName::parse("@sdk/greet").unwrap();
    let declaration =
        read_declaration(&name, &Version::new(1, 0, 0), &manifest.to_string()).unwrap();
    let description = declaration.handshake.description.as_deref().unwrap();
    assert!(!description.contains(char::is_control), "{description:?}");
    assert_eq!(
        specforge_common::remedy::starter(&declaration.handshake).map(|s| s.into_exact()),
        Some("a\nb\u{1b}".to_string()),
        "a value is exact"
    );
    for hostile in [
        serde_json::json!([{"name": "@a/b\u{1b}", "version": "1.0.0"}]),
        serde_json::json!([{"name": "@a/b", "version": "1.0.0",
            "x": {"$serde_json::private::RawValue": "1"}}]),
    ] {
        let mut manifest = manifest.clone();
        manifest["handshake"]["peer_dependencies"] = hostile;
        let error = read_declaration(&name, &Version::new(1, 0, 0), &manifest.to_string())
            .expect_err("a name that is none, and serde_json's private one");
        assert!(error.is(UNREADABLE_MANIFEST), "{error:?}");
        assert_eq!(printable(&error.message), error.message.as_str());
    }
}

#[test]
fn an_unconfigured_project_fails_each_call_with_e063_before_any_request() {
    let dir = tempfile::tempdir().unwrap();
    let registry = ConfiguredRegistry::for_project(
        &specforge_common::ProjectRoot::of(dir.path()).unwrap(),
        "update",
        &specforge_effects::testing::ports(),
    );
    assert!(registry.reported().is_empty());
    let sdk = PackageName::parse("@sdk/greet").unwrap();
    let error = registry.versions(&sdk).unwrap_err();
    assert!(error.is(specforge_ops::registry::NO_REGISTRY), "{error:?}");
    assert!(error.message.contains("`update`"), "{error:?}");
    let error = registry
        .fetch(
            &sdk,
            &Version::new(0, 1, 0),
            TrustPolicy::new(false, specforge_ops::asking::Asking::Nobody),
        )
        .unwrap_err();
    assert!(error.is(specforge_ops::registry::NO_REGISTRY), "{error:?}");
    assert!(registry.reported().is_empty());
}

#[specforge_test_macros::test(requirement = "INVARIANT-067")]
fn a_registry_reply_that_is_no_wire_type_is_a_schema_mismatch() {
    // The reply is the registry's fault, not a value the caller gave: no argument is about
    // it. The registry's own refusal of a request (a 400) is the caller's.
    let invalid = failure(RegistryError::InvalidReply {
        subject: "x".to_string(),
        message: "x".to_string(),
    });
    assert_eq!(invalid.kind, OpErrorKind::SchemaMismatch);
    assert!(!invalid.kind.rejects_a_value());
    assert!(OpErrorKind::InvalidInput.rejects_a_value());
}
