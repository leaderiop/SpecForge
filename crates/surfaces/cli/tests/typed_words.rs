//! What a person typed stands on one line of an error (D-14, D-34(7)): clap quotes a word as it was typed, so a line
//! break in it started a line of its own, `error[E001]: forged` at column 0.

use crate::support::{Cli, TestProject};
use specforge_common::codes;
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

/// An unknown first word is refused in the format asked for: it names no extension, whose command answers so.
#[specforge_test(requirement = "FEATURE-071")]
fn an_unknown_first_word_is_refused_in_json_when_json_is_asked_for() {
    let project = TestProject::new().config(|c| c["name"] = "p".into());
    let cli = Cli::on(&project);
    for (args, tip) in [
        (&["chek", "--format", "json"][..], Some("check")),
        (&["chek", "--format=json"], Some("check")),
        (&["chek:all", "--pick", ".a"], Some("check")),
        (&["nothing-like-it", "x", "--format", "json"], None),
        (&[WORD, "--format", "json"], None),
    ] {
        let run = cli.run(args);
        let refused: serde_json::Value = serde_json::from_str(&run.stderr)
            .unwrap_or_else(|e| panic!("{args:?}: {e}: {}", run.stderr));
        assert_eq!((run.code, run.stdout.as_str()), (2, ""), "{args:?}");
        assert_eq!(refused["code"], "INVALID_INPUT", "{args:?}");
        let message = refused["message"].as_str().unwrap();
        assert!(
            message.starts_with("unrecognized subcommand '"),
            "{message}"
        );
        assert!(
            !message.contains(['\n', '\r', '\u{202e}', '\u{1b}']),
            "{message:?}"
        );
        assert_eq!(
            refused["suggestion"].as_str().map(str::to_string),
            tip.map(|tip| format!("a similar subcommand exists: '{tip}'"))
        );
    }
    // after `--` the words are the command's own: no format is asked for
    for args in [&["chek"][..], &["chek", "--", "--format", "json"]] {
        let human = cli.run(args);
        assert_eq!(human.code, 2);
        assert!(
            human
                .stderr
                .starts_with("error: unrecognized subcommand 'chek'"),
            "{}",
            human.stderr
        );
    }
}

/// Where the project cannot say what its extensions contribute, an unknown word may be one of theirs: the refusal names
/// what keeps it from saying so, for a person and in JSON (D-36(10)). One that can says nothing of it.
#[specforge_test(requirement = "FEATURE-071")]
fn an_unknown_word_in_a_project_that_cannot_say_names_the_cause() {
    let healthy = TestProject::new().config(|c| c["name"] = "p".into());
    let broken = TestProject::new();
    broken.write("specforge.json", "{");
    let failed = TestProject::new().config(|c| {
        c["name"] = "p".into();
        c["extensions"] = serde_json::json!(["@gone/ext"]);
    });
    let none = tempfile::tempdir().unwrap();
    let none = none.path().display().to_string();
    let config = codes::E069.to_string();
    for (project, root, cause) in [
        (&broken, ".", Some(config.as_str())),
        (&failed, ".", Some("the extension '@gone/ext' did not load")),
        (&healthy, none.as_str(), Some("specforge.json is missing")),
        (&healthy, ".", None),
    ] {
        let cli = Cli::on(project);
        for (words, first) in [
            (["gsd", "state"], "unrecognized subcommand 'gsd'"),
            (["prompt", "gsd.plan"], "no prompt 'gsd.plan'"),
        ] {
            let human = cli.bare(&[&words[..], &["--path", root]].concat());
            assert_ne!(human.code, 0, "{words:?}");
            let asked = [&words[..], &["--path", root, "--format", "json"]].concat();
            let json = cli.bare(&asked);
            let refused: serde_json::Value = serde_json::from_str(&json.stderr)
                .unwrap_or_else(|e| panic!("{asked:?}: {e}: {}", json.stderr));
            let message = refused["message"].as_str().unwrap();
            assert_eq!(json.code, human.code, "{asked:?}");
            // `prompt` compiles its project first, which one with no file refuses itself
            if words[0] == "prompt" && root != "." {
                continue;
            }
            for said in [message, human.stderr.as_str()] {
                assert!(said.contains(first), "{asked:?}: {said}");
                match cause {
                    Some(cause) => assert!(said.contains(cause), "{asked:?}: {said}"),
                    None => assert!(!said.contains("cannot say"), "{asked:?}: {said}"),
                }
            }
        }
    }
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
