// The extension load over the runtime port, with the in-process adapter and a
// temp dir: every branch of the load policy, with no wasmtime.

use std::path::Path;
use std::sync::Mutex;

use specforge_common::Diagnostic;
use specforge_extension_sdk::{ContributionsBuilder, ExtensionMeta};
use specforge_installed::testing::install;
use specforge_installed::{Builtins, Installed, LoadProblem, LoadSubject, LockState, hex_sha256};
use specforge_package::PackageName;
use specforge_registry::PlainDisk;
use specforge_wasm::testing::{InProcessRuntime, spelled_module};
use specforge_wasm::{WasmCallResult, WasmRuntime};
use tempfile::TempDir;

pub(crate) fn extension(
    name: &'static str,
) -> impl Fn() -> ContributionsBuilder + Send + Sync + 'static {
    move || ContributionsBuilder::new(ExtensionMeta::new(name, "1.0.0"))
}

/// A runtime serving `@acme/a` and `@acme/b` under their names.
pub(crate) fn runtime() -> InProcessRuntime {
    InProcessRuntime::new()
        .with(extension("@acme/a"))
        .with(extension("@acme/b"))
}

pub(crate) fn entries(entries: &[&str]) -> Vec<String> {
    entries.iter().map(|e| e.to_string()).collect()
}

pub(crate) fn load_with(
    root: &Path,
    entries: &[String],
    runtime: &dyn WasmRuntime,
) -> specforge_installed::Loaded {
    Installed::at(root).load(entries, &Builtins::none(), runtime, &PlainDisk)
}

fn package(name: &str) -> PackageName {
    PackageName::parse(name).unwrap()
}

/// What the load of `root` reported, in `load_diagnostics`' order.
pub(crate) fn reported(root: &Path, loaded: &specforge_installed::Loaded) -> Vec<Diagnostic> {
    Installed::at(root)
        .load_diagnostics(&loaded.enabled)
        .into_iter()
        .map(|(_, diagnostic)| diagnostic.clone())
        .collect()
}

fn codes(root: &Path, loaded: &specforge_installed::Loaded) -> Vec<String> {
    reported(root, loaded).into_iter().map(|d| d.code).collect()
}

#[specforge_test_macros::test(requirement = "FEATURE-028")]
fn an_installed_extension_loads_from_its_pinned_module() {
    let dir = TempDir::new().unwrap();
    install(dir.path(), &runtime(), &["@acme/a"]);

    let loaded = load_with(dir.path(), &entries(&["@acme/a"]), &runtime());

    assert_eq!(
        codes(dir.path(), &loaded),
        Vec::<String>::new(),
        "{:?}",
        reported(dir.path(), &loaded)
    );
    assert_eq!(loaded.declarations.len(), 1);
    assert_eq!(loaded.declarations[0].name(), "@acme/a");
    assert!(loaded.enabled[0].failure.is_none());
}

#[specforge_test_macros::test(requirement = "FEATURE-028")]
fn a_changed_module_is_refused_and_not_loaded() {
    let dir = TempDir::new().unwrap();
    install(dir.path(), &runtime(), &["@acme/a"]);
    let module = Installed::at(dir.path()).module_path(&package("@acme/a"));
    std::fs::write(&module, b"\0asm swapped after install").unwrap();
    let runtime = runtime();

    let loaded = load_with(dir.path(), &entries(&["@acme/a"]), &runtime);

    assert_eq!(
        codes(dir.path(), &loaded),
        ["E070"],
        "{:?}",
        reported(dir.path(), &loaded)
    );
    assert!(loaded.declarations.is_empty());
    let failure = loaded.enabled[0].failure.as_ref().unwrap();
    assert_eq!(
        failure.problem,
        LoadProblem::Changed {
            locked: hex_sha256(&spelled_module("@acme/a", "1.0.0", &[])).to_string(),
            actual: hex_sha256(b"\0asm swapped after install").to_string(),
        }
    );
    assert!(failure.problem.is_module_health());
    assert!(
        failure.diagnostic.message.contains("integrity mismatch"),
        "{:?}",
        failure.diagnostic
    );
    assert!(
        failure
            .diagnostic
            .suggestion
            .as_deref()
            .unwrap()
            .contains("specforge add @acme/a@1.0.0"),
        "the remedy is the command that reinstalls it as its lock entry records it"
    );
}

#[specforge_test_macros::test(requirement = "FEATURE-134")]
fn an_entry_that_names_no_package_is_e072_and_not_loaded() {
    let dir = TempDir::new().unwrap();
    // A lock cannot name it; even an unreadable lock is not asked about it.
    std::fs::write(dir.path().join("specforge.lock"), "not a lock {{{").unwrap();
    let runtime = Recording {
        inner: runtime(),
        loaded: Mutex::new(Vec::new()),
    };

    let loaded = load_with(
        dir.path(),
        &entries(&["../../../outside1", "@acme/..", "Bad Name"]),
        &runtime,
    );

    assert_eq!(
        codes(dir.path(), &loaded),
        ["E072", "E072", "E072"],
        "{:?}",
        reported(dir.path(), &loaded)
    );
    for (diagnostic, entry) in
        reported(dir.path(), &loaded)
            .iter()
            .zip(["../../../outside1", "@acme/..", "Bad Name"])
    {
        assert!(diagnostic.message.contains(entry), "{diagnostic:?}");
    }
    assert!(loaded.declarations.is_empty());
    assert!(
        runtime.loaded.lock().unwrap().is_empty(),
        "nothing was loaded for a name that is no package"
    );
    assert!(matches!(
        loaded.enabled[0].failure.as_ref().unwrap().problem,
        LoadProblem::NotAPackageName { .. }
    ));
}

#[specforge_test_macros::test(requirement = "FEATURE-028")]
fn an_entry_without_a_lock_entry_is_e028_naming_the_command_that_installs_it() {
    let dir = TempDir::new().unwrap();

    let loaded = load_with(dir.path(), &entries(&["@acme/a"]), &runtime());

    assert_eq!(codes(dir.path(), &loaded), ["E028"]);
    let diagnostic = &reported(dir.path(), &loaded)[0];
    assert!(diagnostic.message.contains("no specforge.lock entry"));
    assert!(
        diagnostic
            .suggestion
            .as_deref()
            .unwrap()
            .contains("specforge add @acme/a")
    );
    assert_eq!(
        loaded.enabled[0].failure.as_ref().unwrap().problem,
        LoadProblem::NotInstalled
    );
}

#[test]
fn a_locked_extension_without_its_module_is_e028_naming_where_it_should_be() {
    let dir = TempDir::new().unwrap();
    install(dir.path(), &runtime(), &["@acme/a"]);
    let module = Installed::at(dir.path()).module_path(&package("@acme/a"));
    std::fs::remove_file(&module).unwrap();

    let loaded = load_with(dir.path(), &entries(&["@acme/a"]), &runtime());

    assert_eq!(codes(dir.path(), &loaded), ["E028"]);
    assert_eq!(
        loaded.enabled[0].failure.as_ref().unwrap().problem,
        LoadProblem::ModuleMissing { path: module }
    );
}

#[specforge_test_macros::test(requirement = "FEATURE-028")]
fn an_unreadable_lock_is_reported_once_before_the_first_entry_it_left_unloaded() {
    let dir = TempDir::new().unwrap();
    install(dir.path(), &runtime(), &["@acme/a", "@acme/b"]);
    std::fs::write(dir.path().join("specforge.lock"), "not a lock {{{").unwrap();

    let loaded = load_with(dir.path(), &entries(&["@acme/a", "@acme/b"]), &runtime());

    let installed = Installed::at(dir.path());
    let reported = installed.load_diagnostics(&loaded.enabled);
    let parts: Vec<_> = reported
        .iter()
        .map(|(s, d)| (*s, d.code.as_str()))
        .collect();
    assert_eq!(
        parts,
        [
            (LoadSubject::Lock, "E033"),
            (LoadSubject::Entry(0), "E028"),
            (LoadSubject::Entry(1), "E028"),
        ]
    );
    assert!(reported[1].1.message.contains("@acme/a"));
    assert!(reported[2].1.message.contains("@acme/b"));
    assert!(
        reported[1]
            .1
            .message
            .contains("specforge.lock can't be read")
    );
    assert!(loaded.declarations.is_empty());
}

#[test]
fn a_project_that_enables_nothing_installed_does_not_report_its_lock() {
    let dir = TempDir::new().unwrap();
    std::fs::write(dir.path().join("specforge.lock"), "not a lock {{{").unwrap();
    let builtins = Builtins(&[("@acme/a", &b"\0asm builtin a"[..])]);

    let loaded =
        Installed::at(dir.path()).load(&entries(&["@acme/a"]), &builtins, &runtime(), &PlainDisk);

    assert_eq!(
        codes(dir.path(), &loaded),
        Vec::<String>::new(),
        "{:?}",
        reported(dir.path(), &loaded)
    );
    assert_eq!(loaded.declarations.len(), 1);
}

/// A runtime that records the bytes it is asked to load, over the in-process
/// adapter.
struct Recording {
    inner: InProcessRuntime,
    loaded: Mutex<Vec<(String, Vec<u8>)>>,
}

impl WasmRuntime for Recording {
    fn load(
        &self,
        name: &str,
        bytes: &[u8],
        provenance: specforge_wasm::Provenance,
    ) -> Result<(), specforge_wasm::LoadError> {
        self.loaded
            .lock()
            .unwrap()
            .push((name.to_string(), bytes.to_vec()));
        self.inner.load(name, bytes, provenance)
    }
    fn provenance(&self, name: &str) -> Option<specforge_wasm::Provenance> {
        self.inner.provenance(name)
    }
    fn call_with_ports(
        &self,
        name: &str,
        export: &str,
        input: &[u8],
        kind: specforge_protocol_types::Operation,
        lent: Option<specforge_wasm::PortCall>,
    ) -> WasmCallResult {
        self.inner.call_with_ports(name, export, input, kind, lent)
    }
    fn host_imports(&self, name: &str) -> Vec<String> {
        self.inner.host_imports(name)
    }
    fn rename(&self, from: &str, to: &str) -> bool {
        self.inner.rename(from, to)
    }
    fn unload(&self, name: &str) -> bool {
        self.inner.unload(name)
    }
    fn call_export(&self, extension_name: &str, export_name: &str, input: &[u8]) -> WasmCallResult {
        self.inner.call_export(extension_name, export_name, input)
    }
    fn apply_limits(&self, extension_name: &str, limits: specforge_wasm::Limits) {
        self.inner.apply_limits(extension_name, limits)
    }
    fn apply_settings(&self, extension_name: &str, settings: specforge_wasm::ExtensionSettings) {
        self.inner.apply_settings(extension_name, settings)
    }
    fn settings_of(&self, extension_name: &str) -> Option<specforge_wasm::ExtensionSettings> {
        self.inner.settings_of(extension_name)
    }
}

#[specforge_test_macros::test(requirement = "FEATURE-136")]
fn the_bytes_compiled_are_the_bytes_hashed() {
    let dir = TempDir::new().unwrap();
    install(dir.path(), &runtime(), &["@acme/a"]);
    let runtime = Recording {
        inner: runtime(),
        loaded: Mutex::new(Vec::new()),
    };

    let loaded = load_with(dir.path(), &entries(&["@acme/a"]), &runtime);

    assert!(
        reported(dir.path(), &loaded).is_empty(),
        "{:?}",
        reported(dir.path(), &loaded)
    );
    let seen = runtime.loaded.lock().unwrap();
    assert_eq!(seen.len(), 1);
    let module = Installed::at(dir.path()).module_path(&package("@acme/a"));
    assert_eq!(seen[0].1, std::fs::read(module).unwrap());
    let LockState::Read(lock) = Installed::at(dir.path()).lock().clone() else {
        panic!("a lock was written");
    };
    assert_eq!(lock.entries[0].wasm_hash, hex_sha256(&seen[0].1));
}

/// `bytes` written as the `.wasm` file `name` under `dir`.
pub(crate) fn file(dir: &Path, name: &str, bytes: &[u8]) {
    std::fs::write(dir.join(name), bytes).unwrap();
}

#[test]
fn a_file_entry_loads_under_the_name_it_declares() {
    let dir = TempDir::new().unwrap();
    file(dir.path(), "tool.wasm", b"\0asm tool");
    let runtime = InProcessRuntime::new().binary(b"\0asm tool", extension("@acme/tool"));

    let loaded = load_with(dir.path(), &entries(&["tool.wasm"]), &runtime);

    assert!(
        reported(dir.path(), &loaded).is_empty(),
        "{:?}",
        reported(dir.path(), &loaded)
    );
    assert_eq!(loaded.enabled[0].name, "@acme/tool");
    assert_eq!(loaded.enabled[0].file(), Some("tool.wasm"));
    assert_eq!(loaded.declarations[0].name(), "@acme/tool");
    // It answers under the name it declares, not under the entry.
    assert!(matches!(
        runtime.call_export("@acme/tool", "__handshake", b"{}"),
        WasmCallResult::Ok(_)
    ));
    assert!(matches!(
        runtime.call_export("tool.wasm", "__handshake", b"{}"),
        WasmCallResult::Trap(_)
    ));
    assert!(matches!(
        runtime.call_export("file:tool.wasm", "__handshake", b"{}"),
        WasmCallResult::Trap(_)
    ));
}

#[specforge_test_macros::test(requirement = "FEATURE-028")]
fn a_file_entry_that_cannot_load_is_e028_naming_it() {
    let dir = TempDir::new().unwrap();
    install(dir.path(), &runtime(), &["@acme/a"]);
    file(dir.path(), "plain.wasm", b"not a component");
    file(dir.path(), "tool.wasm", b"\0asm tool");
    file(dir.path(), "again.wasm", b"\0asm again");
    let runtime = runtime()
        .binary(b"\0asm tool", extension("@acme/tool"))
        .binary(b"\0asm again", extension("@acme/a"));
    let all = entries(&[
        "missing.wasm",
        "plain.wasm",
        "@acme/other=tool.wasm",
        "again.wasm",
        "@acme/a",
    ]);

    let loaded = load_with(dir.path(), &all, &runtime);

    assert_eq!(
        codes(dir.path(), &loaded),
        ["E028"; 4],
        "{:?}",
        reported(dir.path(), &loaded)
    );
    let problems: Vec<&LoadProblem> = loaded
        .enabled
        .iter()
        .filter_map(|e| e.failure.as_ref().map(|f| &f.problem))
        .collect();
    assert!(matches!(problems[0], LoadProblem::FileMissing { .. }));
    assert!(matches!(problems[1], LoadProblem::NotAComponent { .. }));
    assert!(matches!(
        problems[2],
        LoadProblem::NotTheNameWritten { declared, written }
            if declared == "@acme/tool" && written == "@acme/other"
    ));
    assert!(matches!(
        problems[3],
        LoadProblem::AlreadyLoaded { declared } if declared == "@acme/a"
    ));
    for (diagnostic, entry) in reported(dir.path(), &loaded).iter().zip([
        "missing.wasm",
        "plain.wasm",
        "@acme/other=tool.wasm",
        "again.wasm",
    ]) {
        assert!(
            diagnostic
                .message
                .contains(&format!("extension entry '{entry}'")),
            "{diagnostic:?}"
        );
    }
    // What was refused is not loaded, and the named entry is.
    assert_eq!(loaded.declarations.len(), 1);
    assert!(!runtime.unload("file:tool.wasm"));
    assert!(!runtime.unload("file:again.wasm"));
}

#[specforge_test_macros::test(requirement = "FEATURE-028")]
fn declarations_come_in_entry_order_once_per_extension() {
    let dir = TempDir::new().unwrap();
    install(dir.path(), &runtime(), &["@acme/a", "@acme/b"]);
    file(dir.path(), "tool.wasm", b"\0asm tool");
    let runtime = runtime().binary(b"\0asm tool", extension("@acme/tool"));
    // `@acme/b` first, the file entry between, and `@acme/a` twice (the
    // second spelled as older `specforge add`s wrote it).
    let all = entries(&["@acme/b", "tool.wasm", "@acme/a", "@acme/a@1.0.0"]);

    let loaded = load_with(dir.path(), &all, &runtime);

    let names: Vec<&str> = loaded.declarations.iter().map(|d| d.name()).collect();
    assert_eq!(names, ["@acme/b", "@acme/tool", "@acme/a"]);
    assert!(
        reported(dir.path(), &loaded).is_empty(),
        "{:?}",
        reported(dir.path(), &loaded)
    );
    assert_eq!(loaded.enabled.len(), 4);
    assert!(loaded.enabled.iter().all(|e| e.failure.is_none()));
}

#[specforge_test_macros::test(requirement = "FEATURE-028")]
fn a_module_declaring_another_extension_is_e070() {
    let dir = TempDir::new().unwrap();
    // The lock names @acme/a; the module installed there is @acme/b's.
    let b_binary = b"\0asm the binary of b";
    let runtime = InProcessRuntime::new().binary(b_binary, extension("@acme/b"));
    specforge_installed::testing::install_module(dir.path(), &runtime, "@acme/a", b_binary);

    let loaded = load_with(dir.path(), &entries(&["@acme/a"]), &runtime);

    assert_eq!(
        codes(dir.path(), &loaded),
        ["E070"],
        "{:?}",
        reported(dir.path(), &loaded)
    );
    assert_eq!(
        loaded.enabled[0].failure.as_ref().unwrap().problem,
        LoadProblem::NotItsLockEntry {
            declared: "@acme/b".to_string()
        }
    );
    assert!(loaded.declarations.is_empty());
    assert!(
        reported(dir.path(), &loaded)[0]
            .message
            .contains("declares '@acme/b', not the extension its lock entry names"),
        "{:?}",
        reported(dir.path(), &loaded)[0]
    );
    // What was refused is not left loaded.
    assert!(!runtime.unload("@acme/a"));
}

/// What each retired extension's help names in its place (ADR 0394's fates), by its bare name.
const FATES: [(&str, Option<&str>); 7] = [
    ("software", Some("@gsd/core")),
    ("governance", Some("@gsd/core")),
    ("formal", None),
    ("product", Some("@gsd/core")),
    ("testing", None),
    ("cargo-test", Some("@rust/test")),
    ("vitest", Some("@javascript/vitest")),
];

#[specforge_test_macros::test(requirement = "FEATURE-028")]
fn a_retired_extension_is_e028_naming_its_replacement() {
    use specforge_common::retired::RETIRED_EXTENSIONS;
    let add = ["specforge", "add"].join(" ");
    let retired: Vec<String> = RETIRED_EXTENSIONS.iter().map(|r| r.package()).collect();
    // No lock, a lock that holds another extension, a lock entry under a retired name, an unreadable lock: the
    // answer is the same, decided before the lock is asked.
    for lock in ["none", "read", "retired entry", "unreadable"] {
        let dir = TempDir::new().unwrap();
        match lock {
            "read" => install(dir.path(), &runtime(), &["@acme/a"]),
            "retired entry" => install(dir.path(), &runtime(), &[retired[0].as_str()]),
            "unreadable" => {
                std::fs::write(dir.path().join("specforge.lock"), "not a lock {{{").unwrap()
            }
            _ => {}
        }

        let loaded = load_with(dir.path(), &retired, &runtime());

        let reported = reported(dir.path(), &loaded);
        assert_eq!(reported.len(), 7, "{lock}: {reported:#?}");
        for ((diagnostic, (name, replacement)), enabled) in
            reported.iter().zip(FATES).zip(&loaded.enabled)
        {
            let package = retired
                .iter()
                .find(|p| p.ends_with(&format!("/{name}")))
                .unwrap();
            assert_eq!(diagnostic.code, "E028", "{lock}: {diagnostic:?}");
            assert_eq!(
                diagnostic.message,
                format!("extension '{package}' was retired in v1.8 (ADR 0394)"),
                "{lock}"
            );
            let help = diagnostic.suggestion.as_deref().unwrap();
            assert!(
                help.starts_with(&format!(
                    "edit specforge.json: remove \"{package}\" from \"extensions\""
                )),
                "{lock}: {help}"
            );
            match replacement {
                Some(replacement) => assert!(
                    help.contains(&format!(
                        "add \"{replacement}\" there if it is not there yet"
                    )),
                    "{lock}: {help}"
                ),
                None => assert!(!help.contains(" add "), "{lock}: {help}"),
            }
            assert!(!help.contains(&add), "{lock}: {help}");
            assert!(
                matches!(
                    enabled.failure.as_ref().unwrap().problem,
                    LoadProblem::Retired(_)
                ),
                "{lock}"
            );
        }
    }

    // A name that was never retired keeps its remedy.
    let dir = TempDir::new().unwrap();
    let loaded = load_with(dir.path(), &entries(&["@acme/zz"]), &runtime());
    let help = reported(dir.path(), &loaded)[0].suggestion.clone().unwrap();
    assert!(help.contains(&format!("{add} @acme/zz")), "{help}");

    // A version written after the name is still the retired extension; a near name is none, and has its own outcome:
    // not installed, or (another case) no package name (E072).
    let software = &retired[0];
    for entry in [
        format!("{software}@1.0"),
        format!("{software}x"),
        software.replace("@specforge/", "@other/"),
        software.replace("@specforge/", "@SpecForge/"),
    ] {
        let dir = TempDir::new().unwrap();
        let loaded = load_with(dir.path(), &entries(&[entry.as_str()]), &runtime());
        let problem = &loaded.enabled[0].failure.as_ref().unwrap().problem;
        let diagnostic = &reported(dir.path(), &loaded)[0];
        match entry.as_str() {
            suffixed if suffixed.ends_with("@1.0") => {
                assert!(
                    matches!(problem, LoadProblem::Retired(_)),
                    "{entry}: {problem:?}"
                );
                assert_eq!(diagnostic.message, RETIRED_EXTENSIONS[0].message());
            }
            cased if cased.starts_with("@SpecForge/") => assert!(
                matches!(problem, LoadProblem::NotAPackageName { .. }),
                "{entry}: {problem:?}"
            ),
            _ => assert_eq!(problem, &LoadProblem::NotInstalled, "{entry}"),
        }
        if !entry.ends_with("@1.0") {
            assert!(!diagnostic.message.contains("retired"), "{diagnostic:?}");
        }
    }
}

/// A credential right after an escaped character in an entry of `extensions` is masked in what the load reports
/// (D-19(2)): the entry is redacted on its raw text, then escaped. A file entry's name holding a DeepSeek key after a
/// line feed, a right-to-left override and ESC (E028), an entry that is no package name holding one (E072), and a file
/// entry whose component declares no package name, named by the entry (E072).
#[specforge_test_macros::test(requirement = "FEATURE-028")]
fn a_credential_right_after_an_escaped_character_in_an_entry_is_masked() {
    const KEY: &str = "sk-21f575e1710302d99b29fac9c2b7d266";
    for (before, written) in [
        ("\n", r"\n"),
        ("\u{202e}", r"\u{202e}"),
        ("\u{1b}", r"\u{1b}"),
    ] {
        let dir = TempDir::new().unwrap();
        let all = entries(&[
            &format!("n{before}{KEY}=missing.wasm"),
            &format!("@acme/x{before}{KEY}"),
        ]);

        let loaded = load_with(dir.path(), &all, &runtime());

        let all_reported = reported(dir.path(), &loaded);
        let mut codes: Vec<&str> = all_reported.iter().map(|d| d.code.as_str()).collect();
        codes.sort_unstable();
        assert_eq!(codes, ["E028", "E072"], "{all_reported:?}");
        for diagnostic in &all_reported {
            for text in [
                Some(diagnostic.message.as_str()),
                diagnostic.suggestion.as_deref(),
            ]
            .into_iter()
            .flatten()
            {
                assert!(!text.contains("10302d99b29fac9c"), "{before:?}: {text}");
            }
        }
        let e028 = all_reported.iter().find(|d| d.code == "E028").unwrap();
        assert!(
            e028.message.starts_with(&format!(
                "extension entry 'n{written}‹masked›=missing.wasm' in specforge.json"
            )),
            "{}",
            e028.message.as_str()
        );

        let dir = TempDir::new().unwrap();
        let entry = format!("k{before}{KEY}.wasm");
        file(dir.path(), &entry, b"\0asm entry");
        let runtime = InProcessRuntime::new().binary(b"\0asm entry", extension("Bad"));

        let loaded = load_with(dir.path(), &entries(&[&entry]), &runtime);

        let reports = reported(dir.path(), &loaded);
        assert_eq!(reports.len(), 1, "{reports:?}");
        assert_eq!(reports[0].code, "E072");
        assert!(
            reports[0].message.starts_with(&format!(
                "extension entry 'k{written}‹masked›.wasm' in specforge.json: 'Bad' is not a package name"
            )),
            "{}",
            reports[0].message.as_str()
        );
    }
}
