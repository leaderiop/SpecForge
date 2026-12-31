//! `specforge init --extensions @gsd/core`: the starter `@gsd/core` declares is the file init writes, and the new
//! project checks with no diagnostic of any severity (TEACH-01, ADR 0396).

use super::harness::{Project, project};

/// The template `@gsd/core` declares (`contribute`'s `starter_template`).
const TEMPLATE: &str = include_str!("../../src/starter.spec");

/// The pinned date of the scaffold's commit.
const AT: &str = "2026-12-06T08:00:00Z";

/// An empty directory holding a repository, as `specforge init` meets a new project.
fn fresh() -> Project {
    let p = project("empty");
    std::fs::remove_file(p.root().join("specforge.json")).expect("remove the fixture's manifest");
    std::fs::remove_dir_all(p.root().join("spec")).expect("remove the fixture's spec root");
    p.init_repository();
    p
}

/// `specforge init` with `args` in a fresh directory: the project and the starter it wrote.
fn init(args: &[&str]) -> (Project, String) {
    let p = fresh();
    let mut all = vec!["init"];
    all.extend_from_slice(args);
    let run = p.run(&all);
    assert_eq!(run.code, 0, "init: {}", run.all());
    let starter = p.read("spec/hello.spec");
    (p, starter)
}

/// The template as init writes it for this spec ID and version (already formatted: init formats what it writes).
fn written(spec_id: &str, version: &str) -> String {
    TEMPLATE
        .replace("{project}", spec_id)
        .replace("{version}", version)
}

/// Every diagnostic of `specforge check`, nothing left out, once the scaffold is committed (before the first commit
/// the kernel notes that nothing is judged against history, I204, whatever the project holds).
fn diagnostics(p: &Project) -> Vec<(String, String)> {
    p.git(&["add", "-A"], AT);
    p.git(&["commit", "-q", "-m", "the scaffold"], AT);
    p.checked()
}

/// `@gsd/core`'s `profile` set to `value` in the manifest init wrote, everything else kept.
fn set_profile(p: &Project, value: &str) {
    let mut manifest: serde_json::Value =
        serde_json::from_str(&p.read("specforge.json")).expect("init writes a JSON manifest");
    manifest["settings"]["@gsd/core"]["profile"] = value.into();
    p.write("specforge.json", &manifest.to_string());
}

#[test]
fn init_with_gsd_core_writes_its_starter_and_checks_clean() {
    let (p, starter) = init(&["--name", "demo", "--extensions", "@gsd/core"]);
    assert_eq!(starter, written("demo", "0.1.0"));
    assert!(
        starter.contains("spec \"demo\" {\n  version \"0.1.0\"\n}"),
        "{starter}"
    );
    let projects = starter
        .lines()
        .filter(|l| l.starts_with("project "))
        .count();
    assert_eq!(projects, 1, "{starter}");
    assert_eq!(diagnostics(&p), [], "under the default profile");
    // gsd-compat is the default profile; set explicitly, it reports the same nothing.
    set_profile(&p, "gsd-compat");
    assert_eq!(p.checked(), [], "under gsd-compat");
}

/// init writes the spec ID (the name, each character outside `[A-Za-z0-9_]` an underscore) and the version into
/// `.spec` strings escaped: a quote or a backslash in either never ends a string early.
#[test]
fn a_starter_name_with_a_quote_is_escaped() {
    let (p, starter) = init(&[
        "--name",
        "de\"mo\\x",
        "--version",
        "1.0.0\"\\x",
        "--extensions",
        "@gsd/core",
    ]);
    assert_eq!(starter, written("de_mo_x", "1.0.0\\\"\\\\x"));
    assert_eq!(diagnostics(&p), []);
}

/// init writes the template of the first enabled extension that declares one. `@code/core` declares none, so the
/// `@gsd/core` starter is written whichever of the two comes first.
#[test]
fn the_first_enabled_template_is_written() {
    for order in [["@gsd/core", "@code/core"], ["@code/core", "@gsd/core"]] {
        let (p, starter) = init(&[
            "--name",
            "demo",
            "--extensions",
            order[0],
            "--extensions",
            order[1],
        ]);
        assert_eq!(starter, written("demo", "0.1.0"), "{order:?}");
        assert_eq!(diagnostics(&p), [], "{order:?}");
    }
}
