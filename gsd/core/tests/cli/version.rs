//! `specforge gsd version-at-least`: the answer ultraplan's runtime gate reads from `claude --version`'s text.

use serde_json::json;

use super::commands_support::*;
use super::harness::project;

#[test]
fn version_at_least_answers_from_the_first_version_in_a_text() {
    let p = project("empty");
    let check = |text: &str, min: &str| {
        json(&gsd(
            &p,
            "version-at-least",
            &["--version", text, "--min", min, "--format", "json"],
        ))
    };
    assert_eq!(
        check("2.1.337 (Claude Code)", "2.1.91"),
        json!({"found": "2.1.337", "minimum": "2.1.91", "at_least": true})
    );
    assert_eq!(check("2.1.91", "2.1.91")["at_least"], true);
    assert_eq!(check("2.1.9 (Claude Code)", "2.1.91")["at_least"], false);
    // what `specforge run --pick .stdout` prints for a program that is not installed: nothing
    assert_eq!(
        check("", "2.1.91"),
        json!({"found": null, "minimum": "2.1.91", "at_least": false})
    );
    // the gate reads one word
    let picked = gsd(
        &p,
        "version-at-least",
        &[
            "--version",
            "2.1.337 (Claude Code)",
            "--min",
            "2.1.91",
            "--pick",
            ".at_least",
        ],
    );
    assert_eq!(
        (picked.code, picked.stdout.trim()),
        (0, "true"),
        "{}",
        picked.all()
    );
    let refused_min = gsd(
        &p,
        "version-at-least",
        &["--version", "2.1.3", "--min", "2.1"],
    );
    refused(&refused_min, "invalid_input", &["`2.1`", "x.y.z"]);
}
