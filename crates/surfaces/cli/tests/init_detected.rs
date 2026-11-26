//! What `init` adds for the project it finds in the directory (ADR 0349, ADR 0394 D10).

use crate::support::{Cli, TestProject};
use std::fs;

/// An empty directory: no `specforge.json`, the project `init` scaffolds in.
fn scratch() -> TestProject {
    TestProject::new().without_config()
}

/// `init` enables the packs of the project it finds, then the runner packs of its test runners, and nothing
/// else (ADR 0394 D10): the code and Rust packs and `@rust/test` for a Cargo.toml, the code and JavaScript
/// packs for a package.json, `@javascript/vitest` for a vitest config or dependency and no runner without one.
#[test]
fn init_enables_the_packs_of_the_detected_project() {
    // The extensions `init` writes where `file` holds `text`, in the order it writes them.
    let init = |file: &str, text: &str| {
        let dir = scratch();
        if !file.is_empty() {
            fs::write(dir.root().join(file), text).unwrap();
        }
        Cli::on(&dir)
            .bare_command(&["init", "--name", "demo"])
            .assert()
            .success();
        Cli::on(&dir).command(&["check"]).assert().success();
        let content = fs::read_to_string(dir.root().join("specforge.json")).unwrap();
        let json: serde_json::Value = serde_json::from_str(&content).unwrap();
        serde_json::from_value::<Vec<String>>(json["extensions"].clone()).unwrap()
    };
    assert!(init("", "").is_empty());
    let rust = ["@code/core", "@rust/cargo", "@rust/source", "@rust/test"];
    assert_eq!(init("Cargo.toml", ""), rust);
    // `@javascript/vitest` requires the code and JavaScript packs, so the lock plan enables them first.
    let config = ["@code/core", "@javascript/source", "@javascript/vitest"];
    assert_eq!(init("vitest.config.ts", ""), config);
    let vitest = r#"{"devDependencies":{"vitest":"^5.0.0"}}"#;
    let js = ["@code/core", "@javascript/source", "@javascript/vitest"];
    assert_eq!(init("package.json", vitest), js);
    let jest = r#"{"devDependencies":{"jest":"^30.0.0"}}"#;
    assert_eq!(
        init("package.json", jest),
        ["@code/core", "@javascript/source"]
    );
}

/// Two `init` runs in identical directories write the same bytes (ADR 0394 D10); a project of builtins
/// alone writes no lock, in both.
#[test]
fn init_writes_identical_bytes_in_identical_directories() {
    let written = || {
        let dir = scratch();
        fs::write(
            dir.root().join("Cargo.toml"),
            "[package]\nname = \"demo\"\nversion = \"0.1.0\"\n",
        )
        .unwrap();
        Cli::on(&dir)
            .bare_command(&["init", "--name", "demo"])
            .assert()
            .success();
        let read = |file: &str| fs::read(dir.root().join(file)).ok();
        (read("specforge.json"), read("specforge.lock"))
    };
    assert_eq!(written(), written());
}
