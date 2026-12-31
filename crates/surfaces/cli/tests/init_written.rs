//! `init` lists every file it wrote, in its text and in its JSON: a local extension's module and the lock included.

use crate::init::scratch;
use crate::support::Cli;
use specforge_test_macros::test as specforge_test;
use std::fs;

use crate::support::written::{changed_since, files_written};

#[specforge_test(requirement = "FEATURE-106")]
fn init_lists_every_file_it_wrote() {
    let dir = scratch();
    let output = Cli::on(&dir)
        .bare_command(&["init", "--name", "listed"])
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    let stdout = String::from_utf8_lossy(&output.stdout);
    let listed: Vec<&str> = stdout
        .lines()
        .skip(1)
        .take_while(|line| line.starts_with("  "))
        .map(str::trim)
        .collect();
    let written = changed_since(dir.root(), &Default::default());
    assert_eq!(written[0], ".gitignore");
    assert_eq!(listed, written, "{stdout}");

    // JSON, with a local extension: its module and the lock too.
    let dir = scratch();
    let blob = scratch();
    let wasm = blob.root().join("greet.wasm");
    fs::write(&wasm, crate::support::registry::greet_wasm()).unwrap();
    let output = Cli::on(&dir)
        .bare_command(&[
            "init",
            "--name",
            "listed",
            "--format",
            "json",
            "--extensions",
        ])
        .arg(&wasm)
        .current_dir(dir.root())
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    let json: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    let written = changed_since(dir.root(), &Default::default());
    assert_eq!(
        written,
        [
            ".gitignore",
            ".specforge/extensions/@sdk/greet/extension.wasm",
            "spec/hello.spec",
            "specforge.json",
            "specforge.lock",
        ]
    );
    assert_eq!(files_written(&json), written);
}
