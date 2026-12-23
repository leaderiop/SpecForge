//! What a completion script says of an extension's command line. A user sources the script, and a shell expands a name
//! or an allowed value written in it (bash's `compgen -W` words and `case` patterns, zsh's actions), so `$(…)` in one
//! an extension declares would run. Only a name and a value that every shell reads as the word it is are written.

use clap::builder::{PossibleValuesParser, Resettable, StyledStr};
use clap::{Arg, Command};

/// `line`, an extension's command line, with what a script completes of it: each subcommand, option and allowed value
/// that is a plain word ([`is_word`]), and each help in quotes no shell ends early ([`quoted`]).
pub(super) fn completable(line: &Command) -> Command {
    let mut kept = Command::new(line.get_name().to_string())
        // An extension may declare a command named `help`.
        .disable_help_subcommand(true)
        .args(
            line.get_arguments()
                .filter(|arg| is_word(arg.get_id().as_str()) && arg.get_long().is_none_or(is_word))
                .map(completable_arg),
        )
        .subcommands(
            line.get_subcommands()
                .filter(|sub| is_word(sub.get_name()))
                .map(completable),
        );
    if let Some(about) = line.get_about() {
        kept = kept.about(quoted(about));
    }
    kept
}

fn completable_arg(arg: &Arg) -> Arg {
    let mut kept = arg.clone();
    if let Some(help) = arg.get_help() {
        kept = kept.help(quoted(help));
    }
    let values = arg.get_possible_values();
    if values.iter().any(|value| !is_word(value.get_name())) {
        let words = values.into_iter().filter(|v| is_word(v.get_name()));
        // A script writes no default, and clap wants one among the values.
        kept = kept
            .default_value(Resettable::Reset)
            .value_parser(PossibleValuesParser::new(words));
    }
    kept
}

/// Whether every shell a script is written for reads `text`, unquoted, as the word it is.
pub(super) fn is_word(text: &str) -> bool {
    text.starts_with(|c: char| c.is_alphanumeric() || "-_./@+".contains(c))
        && text
            .chars()
            .all(|c| c.is_alphanumeric() || "-_./@+=:,%".contains(c))
}

/// `help` with each typographic single quote written `'`: PowerShell ends a string at one, and the script's writer
/// doubles only `'`.
fn quoted(help: &StyledStr) -> String {
    help.to_string()
        .replace(['\u{2018}', '\u{2019}', '\u{201A}', '\u{201B}'], "'")
}

#[cfg(test)]
mod tests {
    use clap_complete::Shell;
    use serde_json::{Value, json};
    use specforge_extension_sdk::DeclaredCategory;
    use specforge_extension_sdk::prelude::{ContributionsBuilder, ExtensionMeta};
    use specforge_project::SharedRuntime;
    use specforge_project::testing::TestProject;
    use specforge_test_macros::test as specforge_test;
    use specforge_wasm::testing::InProcessRuntime;
    use std::sync::Arc;

    const HOSTILE: &str = "@t/hostile";
    /// Its short name is a command substitution: E030 says so, and its commands are still routed.
    const MISNAMED: &str = "@t/misnamed";

    fn misnamed() -> ContributionsBuilder {
        let mut c = ContributionsBuilder::new(ExtensionMeta {
            short: Some("x$(touch${IFS}RANshort)".into()),
            ..ExtensionMeta::new(MISNAMED, "1.0.0")
        });
        let say = json!([{"commands": [{"id": "say", "title": "Say", "description": "Say", "export": "cmd__say", "args": []}]}]);
        c.raw_category(DeclaredCategory::Surfaces, say);
        c
    }

    /// A command, an option, an allowed value and a prompt each shaped as a command substitution, beside plain ones.
    fn hostile() -> ContributionsBuilder {
        let runs = |file: &str| format!("x$(touch${{IFS}}RAN{file})");
        let command = |id: &str, args: Value| json!({"id": id, "title": id, "description": "Send", "export": "cmd__send", "args": args});
        let mut c = ContributionsBuilder::new(ExtensionMeta {
            short: Some("h".into()),
            ..ExtensionMeta::new(HOSTILE, "1.0.0")
        });
        c.raw_category(
            DeclaredCategory::Surfaces,
            json!([{
                "commands": [
                    command("send", json!([
                        {"name": "how", "default_value": "`touch${IFS}RANtick`", "description": "It\u{2019}s $(touch RANhelp)",
                         "arg_type": {"enum": {"values": ["fast", "k=v:1", runs("value"), "`touch${IFS}RANtick`"]}}},
                        {"name": runs("option"), "arg_type": "string"},
                    ])),
                    command(&runs("command"), json!([])),
                    command("help", json!([])),
                ],
                "prompts": [{"id": runs("prompt"), "title": "Say", "description": "Say it", "export": "prompt__say", "args": []}],
            }]),
        );
        c
    }

    fn script(shell: Shell) -> String {
        let runtime = InProcessRuntime::new()
            .with_handler(hostile, |_, _| None)
            .with_handler(misnamed, |_, _| None);
        let project = TestProject::new()
            .config(|c| c["name"] = "p".into())
            .enabling(&[HOSTILE, MISNAMED])
            .installing_enabled();
        let env = project.environment_in(Arc::new(runtime) as SharedRuntime);
        let built_in = clap::Command::new("specforge").subcommand(clap::Command::new("check"));
        let mut cli = super::super::with_commands_of(built_in, &env);
        let mut out = Vec::new();
        clap_complete::generate(shell, &mut cli, "specforge", &mut out);
        String::from_utf8(out).unwrap()
    }

    #[specforge_test(requirement = "FEATURE-125")]
    fn a_completion_script_holds_no_name_or_value_a_shell_would_expand() {
        for shell in [
            Shell::Bash,
            Shell::Zsh,
            Shell::Fish,
            Shell::Elvish,
            Shell::PowerShell,
        ] {
            let script = script(shell);
            // A help is quoted by each script's writer; bash's holds none.
            for file in ["value", "tick", "option", "command", "prompt", "short"] {
                assert!(
                    !script.to_lowercase().contains(&format!("ran{file}")),
                    "{shell}: {file}: {script}"
                );
            }
            assert!(script.contains("how"), "{shell}: {script}");
            assert!(!script.contains('\u{2019}'), "{shell}: {script}");
        }
        assert!(script(Shell::PowerShell).contains("'It''s $(touch RANhelp)'"));
    }

    /// The script sourced and completed with, by a real bash, in a directory it would leave a file in.
    #[cfg(unix)]
    #[specforge_test(requirement = "FEATURE-125")]
    fn a_shell_that_completes_with_the_script_runs_nothing_an_extension_declares() {
        let dir = tempfile::tempdir().unwrap();
        let (work, file) = (dir.path().join("work"), dir.path().join("complete.bash"));
        std::fs::create_dir(&work).unwrap();
        let complete = r#"
for words in "specforge h send --how" "specforge h send" "specforge h"; do
  COMP_WORDS=($words ""); COMP_CWORD=$((${#COMP_WORDS[@]} - 1)); COMPREPLY=()
  _specforge specforge "" "${COMP_WORDS[COMP_CWORD-1]}"
  echo "${COMPREPLY[*]}"
done
"#;
        std::fs::write(&file, script(Shell::Bash) + complete).unwrap();
        let ran = std::process::Command::new("bash")
            .args(["--noprofile", "--norc"])
            .arg(&file)
            .current_dir(&work)
            .output()
            .expect("bash runs");
        let out = String::from_utf8(ran.stdout).unwrap();
        let lines: Vec<&str> = out.lines().collect();
        assert_eq!(lines[0], "fast k=v:1", "{out}");
        assert!(lines[1].contains("--how"), "{out}");
        assert!(lines[2].contains("send"), "{out}");
        let left: Vec<_> = std::fs::read_dir(&work).unwrap().collect();
        assert!(left.is_empty(), "{left:?}");
    }
}
