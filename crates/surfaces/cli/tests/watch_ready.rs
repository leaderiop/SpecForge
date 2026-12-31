//! `specforge watch`'s ready event names the spec root as the path given names the project, exactly (data, D-26); its
//! human ready line names it as a person reads it, a credential it holds masked.

#![cfg(unix)]

use std::io::{BufRead, BufReader, Read};
use std::process::{Command, Stdio};
use std::sync::mpsc::{RecvTimeoutError, channel};
use std::time::{Duration, Instant};

use specforge_test::prelude::*;

use crate::support::{Cli, TestProject};

/// How long a watch is given to report ready.
const READY: Duration = Duration::from_secs(60);

/// The first line `output` writes that holds `needle`, waited for until `within` has passed: the lines are read on a
/// thread and taken with a deadline, so a child that prints nothing, or never that line, fails when the deadline
/// passes (not at the harness's timeout), and no line without `needle` is ever returned.
fn line_within(
    output: impl Read + Send + 'static,
    needle: &str,
    within: Duration,
) -> Result<String, String> {
    let (lines, read) = channel();
    std::thread::spawn(move || {
        for line in BufReader::new(output).lines().map_while(Result::ok) {
            if lines.send(line).is_err() {
                return;
            }
        }
    });
    let deadline = Instant::now() + within;
    loop {
        match read.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
            Ok(line) if line.contains(needle) => return Ok(line),
            Ok(_) => {}
            Err(RecvTimeoutError::Timeout) => {
                return Err(format!("no line holding {needle:?} within {within:?}"));
            }
            Err(RecvTimeoutError::Disconnected) => {
                return Err(format!("the output ended with no line holding {needle:?}"));
            }
        }
    }
}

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
    let ready = line_within(stdout, "\"event\":\"ready\"", READY)
        .unwrap_or_else(|why| panic!("watch never reported ready: {why}"));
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
    line_within(stdout, needle, READY)
        .unwrap_or_else(|why| panic!("watch never reported ready: {why}"))
}

/// A child that prints nothing fails at the deadline, while it still runs: the wait does not hang on its silence.
#[specforge_test(requirement = "FEATURE-050")]
fn a_silent_child_fails_at_the_deadline() {
    let mut child = Command::new("sleep")
        .arg("30")
        .stdout(Stdio::piped())
        .spawn()
        .expect("sleep runs");
    let stdout = child.stdout.take().expect("stdout piped");
    let started = Instant::now();
    let found = line_within(stdout, "specforge watch:", Duration::from_secs(1));
    let waited = started.elapsed();
    // Ended through its own handle.
    child.kill().ok();
    child.wait().ok();
    assert_eq!(
        found,
        Err("no line holding \"specforge watch:\" within 1s".to_string())
    );
    assert!(waited < Duration::from_secs(10), "waited {waited:?}");
}

/// The human ready line names `specforge.json`'s spec root as a person reads it: a credential it holds (an OpenRouter
/// key naming its directory) is masked. The JSON `ready` event is data, a path a program acts on: it names the
/// directory exactly, the key included (D-16, D-17(1), D-26).
#[specforge_test(requirement = "FEATURE-050")]
fn the_ready_line_masks_a_credential_the_spec_root_holds_and_the_ready_event_names_it_exactly() {
    const KEY: &str = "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";
    let project = TestProject::new().raw_config(format!(r#"{{"spec_root":"{KEY}"}}"#));
    project.write(&format!("{KEY}/a.spec"), "entity one \"One\" {}\n");

    let human = first_line(&project, &["watch"], "specforge watch:");
    assert!(!human.contains("9849dd7b"), "{human}");
    assert!(human.contains("/‹masked› (1 files"), "{human}");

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
    assert!(!ready.contains("‹masked›"), "{ready}");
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
            human.contains(&format!("/s{written}‹masked› (1 files")),
            "{before:?}: {human}"
        );
    }
}
