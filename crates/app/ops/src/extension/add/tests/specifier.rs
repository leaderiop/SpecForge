use super::*;
use crate::OpError;

#[specforge_test(requirement = "FEATURE-134")]
fn a_bare_path_is_a_local_source() {
    assert_eq!(parse("ext").unwrap(), Source::Local("ext".into()));
    assert_eq!(
        parse("tools/greet").unwrap(),
        Source::Local("tools/greet".into())
    );
    assert!(matches!(parse("@acme/x").unwrap(), Source::Registry(_)));
    assert_eq!(
        parse("@acme/x.wasm").unwrap(),
        Source::Local("@acme/x.wasm".into())
    );

    let dir = project_with(EMPTY_PROJECT);
    let krate = dir.path().join("ext");
    let release = krate.join("target/wasm32-wasip2/release");
    std::fs::create_dir_all(&release).unwrap();
    std::fs::write(krate.join("Cargo.toml"), "[package]\nname = \"greet\"\n").unwrap();
    std::fs::write(release.join("greet.wasm"), GREET).unwrap();
    let root = specforge_common::ProjectRoot::of(dir.path()).unwrap();
    let request = several(&root, vec!["ext".to_string()], false);

    let added = add(&request, &crate::registry::Unconfigured("add"), &runtime()).unwrap();

    let AddOutcome::Installed { name, origin, .. } = &added.added[0].outcome else {
        panic!("{:?}", added.added[0].outcome);
    };
    assert_eq!(name, "@sdk/greet");
    assert_eq!(
        origin.source(),
        "local:ext/target/wasm32-wasip2/release/greet.wasm"
    );
}

#[test]
fn a_name_file_specifier_is_a_local_path_not_a_builtin() {
    assert_eq!(
        parse("@gsd/core=./a.wasm").unwrap(),
        Source::Local("@gsd/core=./a.wasm".into())
    );
}

/// A registry whose every answer for a name's versions is R008, the registry's own refusal
/// of a request (a 400); everything else is as `Unconfigured`.
struct Refusing;

impl Registry for Refusing {
    fn open(&self) -> Result<(), OpError> {
        Ok(())
    }

    fn versions(&self, _: &PackageName) -> Result<Vec<specforge_package::Version>, OpError> {
        Err(OpError::coded(
            OpErrorKind::InvalidInput,
            codes::R008,
            "the registry refused the request (UNKNOWN): the name is refused",
        ))
    }

    fn fetch(
        &self,
        name: &PackageName,
        version: &specforge_package::Version,
        policy: crate::registry::TrustPolicy<'_>,
    ) -> Result<crate::registry::Package, OpError> {
        crate::registry::Unconfigured("add").fetch(name, version, policy)
    }

    fn published(
        &self,
        name: &PackageName,
        version: &specforge_package::Version,
        policy: crate::registry::TrustPolicy<'_>,
    ) -> Result<crate::registry::Manifest, OpError> {
        crate::registry::Unconfigured("add").published(name, version, policy)
    }

    fn pin(&self, pins: &[crate::registry::KeyPin]) -> Result<(), OpError> {
        crate::registry::Unconfigured("add").pin(pins)
    }

    fn publish(
        &self,
        package: &specforge_package::DeclaredPackage<'_>,
        wasm: &[u8],
    ) -> Result<crate::registry::Published, OpError> {
        crate::registry::Unconfigured("add").publish(package, wasm)
    }

    fn search(
        &self,
        query: &str,
        contributes: Option<specforge_protocol_types::DeclaredCategory>,
    ) -> Result<crate::registry::Searched, OpError> {
        crate::registry::Unconfigured("add").search(query, contributes)
    }
}

#[specforge_test(requirement = "INVARIANT-067")]
fn every_refusal_of_a_specifier_is_about_the_extensions() {
    let about = Some(AddField::Extensions);
    // Reading the specifiers.
    let dir = project_with(EMPTY_PROJECT);
    let root = specforge_common::ProjectRoot::of(dir.path()).unwrap();
    let files = tempfile::tempdir().unwrap();
    let refused = |specifier: &str, registry: &dyn Registry, runtime: &InProcessRuntime| {
        let extensions = vec![specifier.to_string()];
        let error = add(&several(&root, extensions, false), registry, runtime).unwrap_err();
        (
            error.error.code.to_string(),
            error.error.kind,
            error.subject,
        )
    };
    let unconfigured = crate::registry::Unconfigured("add");

    // Reading the specifiers.
    let (code, _, subject) = refused("@a/b@!!", &unconfigured, &runtime());
    assert_eq!((code.as_str(), subject), ("R-RES-003", about));
    let (code, _, subject) = refused("", &unconfigured, &runtime());
    assert_eq!((code.as_str(), subject), ("E054", about));
    let error = add(
        &several(&root, Vec::new(), false),
        &unconfigured,
        &runtime(),
    )
    .unwrap_err();
    assert_eq!(
        (
            error.error.code.as_ref(),
            error.subject,
            error.error.message.as_str()
        ),
        ("E054", about, "no extension specifier")
    );

    let (code, kind, subject) = refused("git+https://example.com/x", &unconfigured, &runtime());
    assert_eq!(
        (code.as_str(), kind, subject),
        ("E064", OpErrorKind::InvalidInput, about)
    );

    let not_wasm = files.path().join("notwasm.txt");
    std::fs::write(&not_wasm, "not wasm").unwrap();
    let (code, _, subject) = refused(not_wasm.to_str().unwrap(), &unconfigured, &runtime());
    assert_eq!((code.as_str(), subject), ("E028", about));

    let bad_name = files.path().join("bad.wasm");
    std::fs::write(&bad_name, b"\0asm bad name").unwrap();
    let impostor = runtime().binary(b"\0asm bad name", declaring("Bad Name", "1.0.0", &[]));
    let (code, _, subject) = refused(bad_name.to_str().unwrap(), &unconfigured, &impostor);
    assert_eq!((code.as_str(), subject), ("E072", about));

    // The registry.
    let registry = MemoryRegistry::new().serving(Published::new(greet(), declaration_of(&greet())));
    let (code, _, subject) = refused("@sdk/greet@^9", &registry, &runtime());
    assert_eq!((code.as_str(), subject), ("R-RES-004", about));
    let (code, _, subject) = refused("@sdk/greet", &Refusing, &runtime());
    assert_eq!((code.as_str(), subject), ("R008", about));
    let (code, kind, subject) = refused("@sdk/greet", &MemoryRegistry::new(), &runtime());
    assert_eq!(
        (code.as_str(), kind, subject),
        ("R-RES-001", OpErrorKind::ExtensionNotFound, about)
    );

    // A retired extension is refused before any registry is asked.
    let retired = specforge_common::retired::RETIRED_EXTENSIONS[0].package();
    let (code, kind, subject) = refused(&retired, &unconfigured, &runtime());
    assert_eq!(
        (code.as_str(), kind, subject),
        ("E028", OpErrorKind::ExtensionNotFound, about)
    );

    // No registry is configured: a refusal of the project, about no field.
    let (code, kind, subject) = refused("@sdk/greet", &unconfigured, &runtime());
    assert_eq!(
        (code.as_str(), kind, subject),
        ("E063", OpErrorKind::PreconditionFailed, None)
    );
}

/// Each of the seven v1.8 retired (ADR 0394), typed as a specifier, is E028 about the extensions argument: its
/// message and what to enable instead, before any registry is asked (none is configured).
#[specforge_test(requirement = "INVARIANT-067")]
fn a_retired_extension_is_refused_before_any_registry() {
    let dir = project_with(EMPTY_PROJECT);
    let root = specforge_common::ProjectRoot::of(dir.path()).unwrap();
    for retired in specforge_common::retired::RETIRED_EXTENSIONS {
        let request = several(&root, vec![retired.package()], false);
        let error = add(&request, &crate::registry::Unconfigured("add"), &runtime()).unwrap_err();
        assert_eq!(
            error.subject,
            Some(AddField::Extensions),
            "{}",
            retired.name
        );
        assert_eq!(error.error.kind, OpErrorKind::ExtensionNotFound);
        assert_eq!(error.error.code.as_ref(), "E028");
        assert_eq!(error.error.message, retired.message());
        assert_eq!(
            error.error.suggestion.as_deref(),
            Some(retired.instead().as_str())
        );
    }

    // A version after the name is still the retired extension; a near name is none, and reaches its own outcome: no
    // registry configured (E063), or no package name (E054).
    let software = specforge_common::retired::RETIRED_EXTENSIONS[0];
    let package = software.package();
    for (specifier, code) in [
        (format!("{package}@1.0"), "E028"),
        (format!("{package}x"), "E063"),
        (package.replace("@specforge/", "@other/"), "E063"),
        (package.replace("@specforge/", "@SpecForge/"), "E054"),
    ] {
        let request = several(&root, vec![specifier.clone()], false);
        let error = add(&request, &crate::registry::Unconfigured("add"), &runtime()).unwrap_err();
        assert_eq!(error.error.code.as_ref(), code, "{specifier}: {error:?}");
        assert_eq!(
            error.error.message == software.message(),
            code == "E028",
            "{specifier}: {error:?}"
        );
    }
}
