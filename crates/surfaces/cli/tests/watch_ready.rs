//! `specforge watch`'s ready event names the spec root as the path given names the project; its human ready line
//! names it as a person reads it, a credential it holds masked.

#![cfg(unix)]

use std::io::{BufRead, BufReader};
use std::time::{Duration, Instant};

use specforge_test::prelude::*;

use crate::support::{Cli, TestProject};

#[specforge_test(requirement = "FEATURE-050")]
fn the_ready_event_names_the_spec_root_through_the_path_given() {
    let project = TestProject::new().raw_config(r#"{"spec_root":"spec"}"#);
    project.write("spec/a.spec", "entity one \"One\" {}\n");
    let links = tempfile::TempDir::new().unwrap();
    let link = links.path().join("lnk");
    std::os::unix::fs::symlink(project.root(), &link).unwrap();

    let mut child = Cli::on(&project).bare_spawn(
        &["watch", "--format", "json", "--path"]
            .iter()
            .copied()
            .chain([link.to_str().unwrap()])
            .collect::<Vec<_>>(),
    );
    let stdout = child.take_stdout().expect("stdout piped");
    let deadline = Instant::now() + Duration::from_secs(60);
    let mut lines = BufReader::new(stdout).lines().map_while(Result::ok);
    let ready = lines
        .find(|line| line.contains("\"event\":\"ready\"") || Instant::now() > deadline)
        .expect("watch never reported ready");
    let event: serde_json::Value = serde_json::from_str(&ready).unwrap();
    assert_eq!(
        event["spec_root"],
        link.join("spec").to_str().unwrap(),
        "{ready}"
    );
}

/// The first line of `specforge watch <args>` on `project` that holds `needle`; the watch is ended when it is dropped.
fn first_line(project: &TestProject, args: &[&str], needle: &str) -> String {
    let mut child = Cli::on(project).bare_spawn(args);
    let stdout = child.take_stdout().expect("stdout piped");
    let deadline = Instant::now() + Duration::from_secs(60);
    BufReader::new(stdout)
        .lines()
        .map_while(Result::ok)
        .find(|line| line.contains(needle) || Instant::now() > deadline)
        .expect("watch never reported ready")
}

/// The human ready line names `specforge.json`'s spec root as a person reads it: a credential it holds (an OpenRouter
/// key naming its directory) is masked. The JSON `ready` event is data a program acts on: its `spec_root` is the path
/// as written.
#[specforge_test(requirement = "FEATURE-050")]
fn the_ready_line_masks_a_credential_the_spec_root_holds_and_the_event_keeps_it() {
    const KEY: &str = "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";
    let project = TestProject::new().raw_config(format!(r#"{{"spec_root":"{KEY}"}}"#));
    project.write(&format!("{KEY}/a.spec"), "entity one \"One\" {}\n");

    let human = first_line(&project, &["watch"], "specforge watch:");
    assert!(!human.contains("9849dd7b"), "{human}");
    assert!(human.contains("/**** (1 files"), "{human}");

    let ready = first_line(
        &project,
        &["watch", "--format", "json"],
        "\"event\":\"ready\"",
    );
    let event: serde_json::Value = serde_json::from_str(&ready).unwrap();
    assert!(
        event["spec_root"]
            .as_str()
            .is_some_and(|root| root.ends_with(&format!("/{KEY}"))),
        "{ready}"
    );
}

/// The human ready line masks a credential right after an escaped character in the spec root (a line feed, a
/// right-to-left override, ESC): the root is redacted on its raw text, then escaped.
#[specforge_test(requirement = "FEATURE-050")]
fn the_ready_line_masks_a_credential_right_after_an_escaped_character() {
    const KEY: &str = "sk-21f575e1710302d99b29fac9c2b7d266";
    for (before, written) in [
        ("\n", "\\n"),
        ("\u{202e}", "\\u{202e}"),
        ("\u{1b}", "\\u{1b}"),
    ] {
        let root = format!("s{before}{KEY}");
        let config = serde_json::json!({ "spec_root": root }).to_string();
        let project = TestProject::new().raw_config(config);
        project.write(&format!("{root}/a.spec"), "entity one \"One\" {}\n");

        let human = first_line(&project, &["watch"], "specforge watch:");
        assert!(!human.contains("10302d99b29fac9c"), "{before:?}: {human}");
        assert!(
            human.contains(&format!("/s{written}**** (1 files")),
            "{before:?}: {human}"
        );
    }
}
