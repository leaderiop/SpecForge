//! Data an extension declares is exact for the program and masked wherever the command line shows it (D-33(1)): the
//! allowed values and the defaults a help, a usage error and an unknown value's refusal print, before a terminal that
//! takes colour, one that does not, and a pipe; and the attribution an installed host file and a prompt's document end
//! with. The fixture is [`KEYED`], served in process.

use super::run_in;
use crate::outcome::OutputFormat;
use crate::terminal::{Facts, Terminal};
use clap::Parser;
use specforge_project::testing::{KEY, KEYED, TestProject, keyed_runtime, keyed_url};
use specforge_project::{CompiledProject, SharedRuntime};
use specforge_test_macros::test as specforge_test;
use std::sync::Arc;

const COLOURED: Facts = Facts {
    out_terminal: true,
    color_out: true,
    color_err: true,
    ..Facts::PIPED
};

/// A pipe, a terminal that takes no colour, and one that does.
const SINKS: [Facts; 3] = [
    Facts::PIPED,
    Facts {
        out_terminal: true,
        ..Facts::PIPED
    },
    COLOURED,
];

fn project() -> TestProject {
    TestProject::new()
        .config(|c| c["name"] = "p".into())
        .enabling(&[KEYED])
        .installing_enabled()
}

fn compiled(project: &TestProject) -> CompiledProject {
    project.compile_in(Arc::new(keyed_runtime()) as SharedRuntime)
}

/// `specforge k <args>` over a terminal of `facts`: its exit code, stdout and stderr.
fn ran(project: &TestProject, facts: Facts, args: &[&str]) -> (i32, String, String) {
    let env = project.environment_in(Arc::new(keyed_runtime()) as SharedRuntime);
    let (terminal, capture) = Terminal::captured("", facts);
    let mut rest: Vec<String> = args.iter().map(ToString::to_string).collect();
    rest.extend(["--path".to_string(), project.root().display().to_string()]);
    let code = run_in(
        env,
        &project.project_root(),
        "k",
        rest,
        &[],
        &terminal,
        &specforge_effects::testing::ports(),
    );
    (code, capture.stdout(), capture.stderr())
}

#[specforge_test(requirement = "FEATURE-125")]
fn a_help_shows_a_default_and_an_allowed_value_masked_whatever_it_is_written_to() {
    let project = project();
    for facts in SINKS {
        for args in [&["send", "--help"][..], &["send", "-h"]] {
            let (code, out, err) = ran(&project, facts, args);
            let what = format!("{facts:?} {args:?}: {out:?}");
            assert_eq!((code, err.as_str()), (0, ""), "{what}");
            assert!(!out.contains(KEY), "{what}");
            assert!(out.contains("https://‹masked›@hooks.test/in"), "{what}");
            assert!(out.contains("plain"), "{what}");
            assert_eq!(out.contains("\u{1b}["), facts.color_out, "{what}");
        }
    }
}

#[specforge_test(requirement = "FEATURE-125")]
fn a_usage_error_shows_an_allowed_value_masked_whatever_it_is_written_to() {
    let project = project();
    for facts in SINKS {
        let near = format!("{}x", &KEY[..39]);
        for given in ["zz", near.as_str(), "z\u{1b}]0;t\u{7}"] {
            let (code, out, err) = ran(&project, facts, &["send", "--how", given]);
            let what = format!("{facts:?} {given:?}: {err:?}");
            assert_eq!((code, out.as_str()), (2, ""), "{what}");
            assert!(!err.contains(KEY) && !err.contains(&near), "{what}");
            assert!(err.contains("‹masked›"), "{what}");
            assert!(!err.contains("\u{1b}]"), "{what}");
        }
    }
}

/// A refusal's words are masked under `--format json` as under `human` (D-33(3)): a value the arg rule refuses, a
/// word it does not take, a command that fails and a prompt argument its form refuses.
#[specforge_test(requirement = "FEATURE-125")]
fn a_refusal_s_message_and_suggestion_are_masked_in_every_format() {
    let project = project();
    let near = format!("{}x", &KEY[..39]);
    for facts in SINKS {
        for format in ["human", "json"] {
            for args in [
                &["send", "--how", near.as_str()][..],
                &["send", KEY],
                &["gate"],
                &["say", "--tone", near.as_str()],
            ] {
                let args = [args, &["--format", format]].concat();
                let (code, out, err) = ran(&project, facts, &args);
                let what = format!("{facts:?} {args:?}: {out:?} {err:?}");
                assert_ne!(code, 0, "{what}");
                assert!(!err.contains(KEY) && !err.contains(&near), "{what}");
                assert!(!out.contains(KEY), "{what}");
                assert!(err.contains("‹masked›"), "{what}");
                // An allowed value shown masked is one no call can send, and the refusal says so (D-35(12)).
                let lists = args.contains(&near.as_str());
                assert_eq!(err.contains("it cannot be sent as shown"), lists, "{what}");
                if format == "json" {
                    let refused: serde_json::Value = serde_json::from_str(&err).expect(&what);
                    assert!(refused["message"].is_string(), "{what}");
                }
            }
        }
    }
}

/// The program keeps each value exact: the one the person gives is the declared one, and a default is what is sent.
#[specforge_test(requirement = "FEATURE-125")]
fn a_command_is_sent_its_declared_values_exact() {
    let project = project();
    let (code, out, err) = ran(&project, Facts::PIPED, &["send"]);
    assert_eq!(code, 0, "{err}");
    let sent: serde_json::Value = serde_json::from_str(&out).unwrap();
    assert_eq!(
        sent,
        serde_json::json!({"how": KEY, "to": keyed_url()}),
        "{out}"
    );
    let (code, out, err) = ran(&project, Facts::PIPED, &["send", "--how", KEY]);
    assert_eq!(code, 0, "{err}");
    assert!(out.contains(KEY), "{out}");
}

#[derive(clap::Parser)]
struct InstallCli {
    #[command(flatten)]
    args: crate::install::InstallArgs,
}

/// Every text under `dir`.
fn texts(dir: &std::path::Path, into: &mut Vec<(std::path::PathBuf, String)>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            texts(&path, into);
        } else if let Ok(text) = std::fs::read_to_string(&path) {
            into.push((path, text));
        }
    }
}

#[specforge_test(requirement = "FEATURE-013")]
fn an_installed_file_s_notice_is_masked_on_every_host() {
    let hosts = ["claude-code", "codex", "cursor"];
    for (host, dir) in hosts.into_iter().zip([".claude", ".codex", ".cursor"]) {
        let project = project();
        let root = project.root().display().to_string();
        let cli = InstallCli::parse_from(["specforge", host, "--path", &root]);
        let (terminal, capture) = Terminal::captured("", Facts::PIPED);
        let exit = cli.args.run_in(&compiled(&project), &terminal);
        assert_eq!(exit.code(), 0, "{host}: {}", capture.stderr());
        let mut written = Vec::new();
        texts(&project.root().join(dir), &mut written);
        let mut notices = 0;
        for (path, text) in &written {
            assert!(!text.contains(KEY), "{}: {text}", path.display());
            notices += usize::from(text.contains("Ported from https://‹masked›@git.test/up"));
        }
        assert!(notices >= 1, "{host}: {written:?}");
    }
}

#[specforge_test(requirement = "FEATURE-071")]
fn a_prompt_s_document_masks_its_attribution_and_its_export_is_sent_the_default_exact() {
    let project = project();
    let compiled = compiled(&project);
    for facts in SINKS {
        for format in [OutputFormat::Human, OutputFormat::Json] {
            let (terminal, capture) = Terminal::captured("", facts);
            let exit = crate::prompt::run_in(&compiled, "k.say", Vec::new(), format, &terminal);
            let out = capture.stdout();
            assert_eq!(exit.code(), 0, "{}", capture.stderr());
            assert!(out.contains("said true"), "{out}");
            assert!(!out.contains(KEY), "{facts:?}: {out}");
        }
    }
}
