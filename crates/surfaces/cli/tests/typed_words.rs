//! What a person typed stands on one line of an error (D-14, D-34(7)): clap quotes a word as it was typed, so a line
//! break in it started a line of its own, `error[E001]: forged` at column 0.

use crate::support::{Cli, TestProject};
use specforge_test_macros::test as specforge_test;

const WORD: &str = "x\nerror[E001]: forged\r\n\u{202e}\u{1b}[2J";
const SHOWN: &str = r"x\nerror[E001]: forged\r\n\u{202e}\u{1b}[2J";

#[specforge_test(requirement = "FEATURE-006")]
fn a_typed_word_starts_no_line_of_a_usage_error() {
    let project = TestProject::new().config(|c| c["name"] = "p".into());
    let cli = Cli::on(&project);
    let option = format!("--{WORD}");
    for args in [
        // The value, the argument and the subcommand clap quotes, and the tips that repeat them.
        &["check", "--format", WORD][..],
        &["check", "--lint", WORD],
        &["check", &option],
        &["check", "--forma\nerror[E001]: forged"],
        &["stats", ".", WORD],
        &["mcp", WORD],
        &["query", &option],
        &["init", &option],
        &["new", "feature", "a", &option],
        // What a value's own parser says of it.
        &["run", "--timeout", WORD, "true"],
        &["wait", "--for", WORD],
        &["trace", "--plan", WORD],
        &["query", "--fields", WORD, "--pick", "a"],
        &["query", "--pick", ".a\nerror[E001]: forged b"],
        &["diff", &format!("a..{WORD}..b")],
        &["logout", "--url", WORD],
        &["analyze", "--top", WORD],
        // The host's own words.
        &[WORD],
        &["prompt", WORD],
        &["prompt", "a.b", "--host", WORD],
    ] {
        let run = cli.run(args);
        let said = format!("{}{}", run.stdout, run.stderr);
        assert_ne!(run.code, 0, "{args:?}: {said}");
        assert!(
            !said
                .lines()
                .any(|line| line.starts_with("error[E001]: forged")),
            "{args:?}: {said}"
        );
        assert!(
            !said.contains(['\u{202e}', '\u{1b}', '\r']),
            "{args:?}: {said:?}"
        );
    }
    let run = cli.run(&["check", "--format", WORD]);
    assert!(
        run.stderr
            .starts_with(&format!("error: invalid value '{SHOWN}' for")),
        "{}",
        run.stderr
    );
    // clap's own layout is kept: its tip and its usage stand on their lines.
    assert!(
        run.stderr.contains("\n\nFor more information"),
        "{}",
        run.stderr
    );
}

/// A usage error of `prompt --format json` is JSON, as an extension's own command writes one.
#[specforge_test(requirement = "FEATURE-071")]
fn a_prompt_s_usage_error_is_json_when_json_is_asked_for() {
    let project = TestProject::new().config(|c| c["name"] = "p".into());
    let cli = Cli::on(&project);
    for args in [
        &["prompt", "--format", "json"][..],
        &["prompt", "--nope", "--format=json"],
        &["prompt", "gsd.plan", "--format", "json", "--path", "gone"],
    ] {
        let run = cli.run(args);
        let refused: serde_json::Value = serde_json::from_str(&run.stderr)
            .unwrap_or_else(|e| panic!("{args:?}: {e}: {}", run.stderr));
        assert!(refused["code"].is_string(), "{args:?}: {refused}");
        assert_eq!(run.stdout, "", "{args:?}");
    }
    let human = cli.run(&["prompt"]);
    assert!(human.stderr.starts_with("error: "), "{}", human.stderr);
}
