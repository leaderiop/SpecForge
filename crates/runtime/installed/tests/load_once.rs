// The per-entry extension load: one step for every kind of entry,
// so a problem it finds has one message, a refused entry leaves nothing loaded,
// and a declaration is read once.

use serde_json::json;
use specforge_extension_sdk::{ContributionsBuilder, ExtensionMeta};
use specforge_installed::testing::install_module;
use specforge_installed::{Builtins, Installed, LoadProblem};
use specforge_protocol_types::{DeclaredCategory, PROTOCOL_VERSION};
use specforge_registry::PlainDisk;
use specforge_wasm::testing::InProcessRuntime;
use specforge_wasm::{WasmCallResult, WasmRuntime, WasmTrapInfo};
use tempfile::TempDir;

use crate::load::{entries, extension, file, load_with, reported};

/// `runtime` where each of `names` traps when asked to describe its entities:
/// the handshake is answered, the declaration can't be read. A file entry
/// passes both its key and the name it declares, so the pin holds whichever
/// name the describe is asked under.
fn describe_fails(mut runtime: InProcessRuntime, names: &[&str]) -> InProcessRuntime {
    for name in names {
        runtime = runtime.answer_raw_to(
            name,
            "__describe",
            json!({"category": "entities"}),
            WasmCallResult::Trap(WasmTrapInfo {
                kind: "guest_error".into(),
                message: "no describe".into(),
                export_name: "__describe".into(),
            }),
        );
    }
    runtime
}

#[specforge_test_macros::test(requirement = "FEATURE-028")]
fn a_file_entry_whose_describe_fails_says_its_declaration_cannot_be_read() {
    let dir = TempDir::new().unwrap();
    file(dir.path(), "m.wasm", b"\0asm m");
    let runtime = describe_fails(
        InProcessRuntime::new().binary(b"\0asm m", extension("@acme/m")),
        &["file:m.wasm", "@acme/m"],
    );

    let loaded = load_with(dir.path(), &entries(&["m.wasm"]), &runtime);

    let reports = reported(dir.path(), &loaded);
    assert_eq!(reports.len(), 1, "{reports:?}");
    let failure = loaded.enabled[0].failure.as_ref().unwrap();
    assert!(
        matches!(&failure.problem, LoadProblem::NoDeclaration { reason }
            if reason.starts_with("describe 'entities' failed")),
        "{:?}",
        failure.problem
    );
    let message = &reports[0].message;
    assert!(message.contains("extension entry 'm.wasm'"), "{message}");
    assert!(
        message.contains("has no declaration the host can read: describe 'entities' failed"),
        "{message}"
    );
    assert!(!message.contains("handshake"), "{message}");
}

#[specforge_test_macros::test(requirement = "FEATURE-028")]
fn a_named_entry_whose_declaration_cannot_be_read_is_not_left_loaded() {
    let dir = TempDir::new().unwrap();
    let served = InProcessRuntime::new().binary(b"\0asm a", extension("@acme/a"));
    install_module(dir.path(), &served, "@acme/a", b"\0asm a");
    let builtins = Builtins(&[("@acme/b", &b"\0asm b"[..])]);
    let runtime = describe_fails(
        InProcessRuntime::new()
            .binary(b"\0asm a", extension("@acme/a"))
            .binary(b"\0asm b", extension("@acme/b")),
        &["@acme/a", "@acme/b"],
    );

    let loaded = Installed::at(dir.path()).load(
        &entries(&["@acme/a", "@acme/b"]),
        &builtins,
        &runtime,
        &PlainDisk,
    );

    for entry in &loaded.enabled {
        assert!(
            matches!(
                entry.failure.as_ref().map(|f| &f.problem),
                Some(LoadProblem::NoDeclaration { .. })
            ),
            "{entry:?}"
        );
    }
    assert!(!runtime.unload("@acme/a"));
    assert!(!runtime.unload("@acme/b"));
}

#[specforge_test_macros::test(requirement = "FEATURE-028")]
fn a_file_entry_is_handshaken_once() {
    let dir = TempDir::new().unwrap();
    file(dir.path(), "tool.wasm", b"\0asm tool");
    let runtime = InProcessRuntime::new().binary(b"\0asm tool", extension("@acme/tool"));

    let loaded = load_with(dir.path(), &entries(&["tool.wasm"]), &runtime);

    assert!(
        loaded.enabled[0].failure.is_none(),
        "{:?}",
        loaded.enabled[0]
    );
    let handshakes = runtime
        .calls()
        .iter()
        .filter(|call| call.export == "__handshake")
        .count();
    assert_eq!(handshakes, 1);
}

#[specforge_test_macros::test(requirement = "FEATURE-028")]
fn a_file_entry_that_cannot_be_read_says_so() {
    let dir = TempDir::new().unwrap();
    std::fs::create_dir(dir.path().join("d.wasm")).unwrap();

    let loaded = load_with(dir.path(), &entries(&["d.wasm"]), &InProcessRuntime::new());

    let failure = loaded.enabled[0].failure.as_ref().unwrap();
    assert!(
        matches!(failure.problem, LoadProblem::ModuleUnreadable { .. }),
        "{:?}",
        failure.problem
    );
    let message = &failure.diagnostic.message;
    assert!(message.contains("extension entry 'd.wasm'"), "{message}");
    assert!(message.contains("cannot be read"), "{message}");
    assert!(!message.contains("does not exist"), "{message}");
    assert!(
        failure
            .diagnostic
            .suggestion
            .as_deref()
            .unwrap()
            .contains("readable"),
        "{:?}",
        failure.diagnostic
    );
}

#[specforge_test_macros::test(requirement = "FEATURE-028")]
fn a_file_entrys_load_warnings_name_the_extension_it_declares() {
    let dir = TempDir::new().unwrap();
    file(dir.path(), "typo.wasm", b"\0asm typo");
    let typo = || {
        let mut builder = ContributionsBuilder::new(ExtensionMeta::new("@acme/typo", "0.1.0"));
        builder.raw_category(
            DeclaredCategory::Entities,
            json!([{"name": "memo", "testabel": true}]),
        );
        builder
    };
    let runtime = InProcessRuntime::new().binary(b"\0asm typo", typo);

    let loaded = load_with(dir.path(), &entries(&["typo.wasm"]), &runtime);

    assert!(
        loaded.enabled[0].failure.is_none(),
        "{:?}",
        loaded.enabled[0]
    );
    assert_eq!(loaded.enabled[0].name, "@acme/typo");
    let warnings = &loaded.enabled[0].warnings;
    assert_eq!(warnings.len(), 1, "{warnings:?}");
    assert_eq!(warnings[0].code, "W138");
    assert!(
        warnings[0].message.contains("extension '@acme/typo'"),
        "{:?}",
        warnings[0]
    );
}

#[specforge_test_macros::test(requirement = "FEATURE-013")]
fn an_entry_of_a_newer_protocol_minor_is_refused_with_e088() {
    let dir = TempDir::new().unwrap();
    let builtins = Builtins(&[("@acme/new", &b"\0asm new"[..])]);
    let handshake = json!({
        "protocol_version": newer_minor(), "name": "@acme/new", "version": "1.0.0",
        "peer_dependencies": [], "sandbox_policy": null,
    });
    let runtime = InProcessRuntime::new()
        .binary(b"\0asm new", extension("@acme/new"))
        .answer_raw(
            "@acme/new",
            "__handshake",
            WasmCallResult::Ok(serde_json::to_vec(&handshake).unwrap()),
        );

    let loaded =
        Installed::at(dir.path()).load(&entries(&["@acme/new"]), &builtins, &runtime, &PlainDisk);

    let reports = reported(dir.path(), &loaded);
    assert_eq!(reports.len(), 1, "{reports:?}");
    assert_eq!(reports[0].code, "E088");
    assert_eq!(
        reports[0].message,
        format!(
            "extension '@acme/new' speaks extension protocol {}, newer than the {PROTOCOL_VERSION} this \
             specforge speaks, so it is not loaded",
            newer_minor()
        )
    );
    let suggestion = reports[0].suggestion.as_deref().unwrap();
    assert!(suggestion.starts_with("update specforge"), "{suggestion}");
    assert!(!runtime.unload("@acme/new"), "nothing is left loaded");
}

/// The minor after the host's protocol: what a guest built with the next SDK speaks.
fn newer_minor() -> String {
    let mut parts = PROTOCOL_VERSION.split('.');
    let major = parts.next().unwrap();
    let minor: u64 = parts.next().unwrap().parse().unwrap();
    format!("{major}.{}.0", minor + 1)
}

/// An entry `@acme/major` whose handshake speaks `protocol`, loaded alone: what was reported, and the runtime.
fn load_speaking(protocol: &str) -> (Vec<specforge_common::Diagnostic>, InProcessRuntime) {
    let dir = TempDir::new().unwrap();
    let builtins = Builtins(&[("@acme/major", &b"\0asm major"[..])]);
    let handshake = json!({
        "protocol_version": protocol, "name": "@acme/major", "version": "1.0.0",
        "peer_dependencies": [], "sandbox_policy": null,
    });
    let runtime = InProcessRuntime::new()
        .binary(b"\0asm major", extension("@acme/major"))
        .answer_raw(
            "@acme/major",
            "__handshake",
            WasmCallResult::Ok(serde_json::to_vec(&handshake).unwrap()),
        );
    let loaded =
        Installed::at(dir.path()).load(&entries(&["@acme/major"]), &builtins, &runtime, &PlainDisk);
    (reported(dir.path(), &loaded), runtime)
}

#[specforge_test_macros::test(requirement = "FEATURE-013")]
fn an_entry_of_a_newer_protocol_major_is_refused_with_e088() {
    use specforge_protocol_types::PROTOCOL_VERSION;
    let major: u64 = PROTOCOL_VERSION.split('.').next().unwrap().parse().unwrap();

    let (reports, runtime) = load_speaking(&format!("{}.0.0", major + 1));

    assert_eq!(reports.len(), 1, "{reports:?}");
    assert_eq!(reports[0].code, "E088");
    assert!(
        reports[0]
            .message
            .contains(&format!("newer than the {PROTOCOL_VERSION}")),
        "{:?}",
        reports[0]
    );
    assert!(!runtime.unload("@acme/major"), "nothing is left loaded");
}

#[specforge_test_macros::test(requirement = "FEATURE-013")]
fn an_entry_of_an_older_protocol_major_is_refused_with_e088() {
    let (reports, runtime) = load_speaking("0.9.0");

    assert_eq!(reports.len(), 1, "{reports:?}");
    assert_eq!(reports[0].code, "E088");
    assert!(
        reports[0].message.contains("older than"),
        "{:?}",
        reports[0]
    );
    let suggestion = reports[0].suggestion.as_deref().unwrap();
    assert!(
        suggestion.starts_with("install a version of the extension built for protocol"),
        "{suggestion}"
    );
    assert!(!runtime.unload("@acme/major"), "nothing is left loaded");
    // The guest every builtin was before protocol 2.0.0 (ADR 0337) is older too.
    let (reports, _) = load_speaking("1.15.0");
    assert_eq!(reports[0].code, "E088");
    assert!(
        reports[0].message.contains("older than"),
        "{:?}",
        reports[0]
    );
}

/// An entry `@acme/importing` whose load the runtime refuses with `error`: what was reported, and the runtime.
fn load_refused(
    error: specforge_wasm::LoadError,
) -> (Vec<specforge_common::Diagnostic>, InProcessRuntime) {
    let dir = TempDir::new().unwrap();
    let builtins = Builtins(&[("@acme/importing", &b"\0asm importing"[..])]);
    let runtime = InProcessRuntime::new().refusing(b"\0asm importing", error);
    let loaded = Installed::at(dir.path()).load(
        &entries(&["@acme/importing"]),
        &builtins,
        &runtime,
        &PlainDisk,
    );
    (reported(dir.path(), &loaded), runtime)
}

#[specforge_test_macros::test(requirement = "FEATURE-136")]
fn an_entry_importing_a_host_port_this_specforge_lacks_is_refused_with_e088() {
    use specforge_protocol_types::PROTOCOL_VERSION;
    let port = "specforge:host/http@9.9.0".to_string();

    let (reports, runtime) = load_refused(specforge_wasm::LoadError::UnknownPorts(vec![port]));

    assert_eq!(reports.len(), 1, "{reports:?}");
    assert_eq!(reports[0].code, "E088");
    assert_eq!(
        reports[0].message,
        format!(
            "extension '@acme/importing' imports the host port specforge:host/http@9.9.0, which this specforge \
             (extension protocol {PROTOCOL_VERSION}) does not provide, so it is not loaded"
        )
    );
    let suggestion = reports[0].suggestion.as_deref().unwrap();
    assert!(suggestion.starts_with("update specforge"), "{suggestion}");
    assert!(!runtime.unload("@acme/importing"), "nothing is left loaded");
}

#[specforge_test_macros::test(requirement = "FEATURE-136")]
fn an_entry_importing_a_foreign_interface_is_e028_naming_it() {
    let interface = "acme:x/y@1.0.0".to_string();

    let (reports, _) = load_refused(specforge_wasm::LoadError::ForeignImports(vec![interface]));

    assert_eq!(reports.len(), 1, "{reports:?}");
    assert_eq!(reports[0].code, "E028");
    assert_eq!(
        reports[0].message,
        "extension '@acme/importing' imports acme:x/y@1.0.0, which is neither WASI nor a specforge host port, \
         so no specforge loads it"
    );
}

#[specforge_test_macros::test(requirement = "FEATURE-137")]
fn an_unbacked_import_is_e089() {
    const BYTES: &[u8] = b"\0asm importing";
    let dir = TempDir::new().unwrap();
    let builtins = Builtins(&[("@acme/importing", BYTES)]);
    let runtime = InProcessRuntime::new()
        .binary(BYTES, || {
            ContributionsBuilder::new(ExtensionMeta::new("@acme/importing", "0.1.0"))
        })
        .importing("@acme/importing", &["specforge:host/http@0.1.0"]);

    let loaded = Installed::at(dir.path()).load(
        &entries(&["@acme/importing"]),
        &builtins,
        &runtime,
        &PlainDisk,
    );
    let reports = reported(dir.path(), &loaded);

    assert_eq!(reports.len(), 1, "{reports:?}");
    assert_eq!(reports[0].code, "E089");
    assert!(
        reports[0].message.contains("'@acme/importing'"),
        "{:?}",
        reports[0]
    );
    assert!(
        reports[0].message.contains("specforge:host/http@0.1.0"),
        "{:?}",
        reports[0]
    );
    assert!(!runtime.unload("@acme/importing"), "nothing is left loaded");
}

// A file entry the runtime refuses quotes what the component imports (E088, E028): text the component wrote, each
// on one line, escaped.
#[specforge_test_macros::test(requirement = "FEATURE-136")]
fn a_file_entry_s_refusal_quotes_what_the_component_imports_on_one_line() {
    let forged = "\u{1b}[31m\u{202e}\nerror[E001]: forged";
    for (error, code) in [
        (
            specforge_wasm::LoadError::UnknownPorts(vec![format!(
                "specforge:host/x{forged}@9.9.0"
            )]),
            "E088",
        ),
        (
            specforge_wasm::LoadError::ForeignImports(vec![format!("acme:evil/x{forged}")]),
            "E028",
        ),
    ] {
        let dir = TempDir::new().unwrap();
        file(dir.path(), "u.wasm", b"\0asm importing");
        let runtime = InProcessRuntime::new().refusing(b"\0asm importing", error);
        let loaded = load_with(dir.path(), &entries(&["u.wasm"]), &runtime);
        let reports = reported(dir.path(), &loaded);
        assert_eq!(reports.len(), 1, "{reports:?}");
        assert_eq!(reports[0].code, code, "{reports:?}");
        for text in [
            Some(reports[0].message.as_str()),
            reports[0].suggestion.as_deref(),
        ]
        .into_iter()
        .flatten()
        {
            assert!(!text.contains(char::is_control), "{code}: {text:?}");
            assert!(!text.contains('\u{202e}'), "{code}: {text:?}");
        }
        assert!(
            reports[0]
                .message
                .contains(r"x\u{1b}[31m\u{202e}\nerror[E001]: forged"),
            "{code}: {}",
            reports[0].message
        );
        assert!(
            reports[0].message.contains("extension entry 'u.wasm'"),
            "{code}: {}",
            reports[0].message
        );
    }
}
