//! Who a command can ask (ADR 0110): the terminal answers a publisher key change (`add`, `update`), a
//! collector's command (`collect`), and an extension's capability or a root outside the project (ADR 0335 D2.4)
//! when someone can answer.

use crate::outcome::OutputFormat;
use crate::shown;
use crate::terminal::{Facts, Terminal};
use specforge_effects::scope;
use specforge_ops::asking::{Asker, Asking, ExpectedFrom, Question};

/// Who a command can ask: `--yes` answers everything; a human-format command whose stdin is a terminal asks
/// it; under `--format json`, or with nobody at stdin, nobody can be asked.
pub(crate) fn of<'t>(yes: bool, format: OutputFormat, terminal: &'t Terminal) -> Asking<'t> {
    let answers = can_answer(format, terminal.facts());
    Asking::of(yes, answers.then_some(terminal as &dyn Asker))
}

/// Whether someone can answer a command of `format` run under `facts`: human output, and a terminal at stdin.
pub(crate) fn can_answer(format: OutputFormat, facts: Facts) -> bool {
    format == OutputFormat::Human && facts.interactive
}

impl Asker for Terminal {
    fn answer(&self, question: &Question<'_>) -> bool {
        match question {
            Question::KeyChange { .. } => self.ask(&key_change(question)),
            Question::Capability { .. } | Question::Root { .. } => self.ask(&approval(question)),
        }
    }
}

/// The key-change question as the terminal shows it (today's bytes).
fn key_change(question: &Question<'_>) -> String {
    let Question::KeyChange {
        package,
        expected,
        offered,
        from,
    } = question
    else {
        return String::new();
    };
    let [package, expected, offered] = [package, expected, offered].map(|text| shown::line(text));
    match from {
        ExpectedFrom::UserPin => format!(
            "KEY CHANGE for '{package}': pinned '{expected}' but new package is signed '{offered}'\ntrust the new key and re-pin? [y/N] "
        ),
        ExpectedFrom::Lock => format!(
            "KEY CHANGE for '{package}': specforge.lock records '{expected}' but new package is signed '{offered}'\ntrust the new key and pin it? [y/N] "
        ),
    }
}

/// A capability or outside-root question as the terminal shows it (ADR 0335 D2.4): of a command, the extension, the
/// project and the command, then the environment and the filter it is given and the config file it reads, each of its
/// lines indented (ADR 0348 D3), each member by the one writer of a declared command (`specforge_effects::scope`,
/// D-35(5)). Every field is an extension's or a project's text, shown printable (ADR 0244): none can erase the line a
/// person is approving; and no part of a capability is hidden by the mask, or it is not served (D-35(1)).
fn approval(question: &Question<'_>) -> String {
    match question {
        Question::Capability {
            extension,
            project,
            command: Some(process),
            ..
        } => {
            let given: String = [scope::environment(process), scope::filter(process)]
                .into_iter()
                .flatten()
                .map(|given| format!("and {}\n", shown::line(&given)))
                .collect();
            let config = process.config.as_ref().map_or(String::new(), |config| {
                let file: String = scope::template_lines(&config.template)
                    .lines()
                    .map(|line| format!("{}\n", shown::line(line)))
                    .collect();
                format!(
                    "and writes {}, which it reads as {{config}}:\n{file}",
                    shown::line(&scope::word(&config.name)),
                )
            });
            format!(
                "{} wants to run this command in {}:\n  {}\n{given}{config}Allow it for this project? [y/N] ",
                shown::line(extension),
                shown::line(project),
                shown::line(&scope::argv_line(&process.argv))
            )
        }
        Question::Capability {
            extension,
            scope,
            summary,
            why,
            project,
            command: None,
            ..
        } => {
            let [extension, scope, summary, why, project] =
                [extension, scope, summary, why, project].map(|text| shown::line(text));
            format!(
                "{extension} asks for '{scope}': {summary}\n  why: {why}\nAllow it for {project}? [y/N] "
            )
        }
        Question::Root {
            name,
            target,
            project,
        } => {
            let target = scope::word(target);
            let [name, target, project] = [name, target.as_str(), project].map(shown::line);
            format!(
                "root '{name}' lies outside the project, at {target}\nAllow extensions to read it for {project}? [y/N] "
            )
        }
        _ => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::terminal::Facts;
    use specforge_protocol_types::{ProcessConfig, ProcessScope};

    const INTERACTIVE: Facts = Facts {
        color_out: false,
        color_err: false,
        out_terminal: true,
        interactive: true,
        ci: false,
    };

    /// The process scope of `argv`.
    fn command(argv: &[&str]) -> ProcessScope {
        ProcessScope {
            argv: argv.iter().map(|arg| arg.to_string()).collect(),
            ..ProcessScope::default()
        }
    }

    fn change(from: ExpectedFrom) -> Question<'static> {
        Question::KeyChange {
            package: "@x/a",
            expected: "k1",
            offered: "k2",
            from,
        }
    }

    #[specforge_test_macros::test(requirement = "FEATURE-030")]
    fn a_key_change_is_asked_of_the_terminal() {
        let (terminal, capture) = Terminal::captured("y\n", INTERACTIVE);
        assert!((&terminal as &dyn Asker).answer(&change(ExpectedFrom::UserPin)));
        assert_eq!(
            capture.stderr(),
            "KEY CHANGE for '@x/a': pinned 'k1' but new package is signed 'k2'\ntrust the new key and re-pin? [y/N] "
        );

        let (terminal, capture) = Terminal::captured("y\n", INTERACTIVE);
        assert!((&terminal as &dyn Asker).answer(&change(ExpectedFrom::Lock)));
        assert_eq!(
            capture.stderr(),
            "KEY CHANGE for '@x/a': specforge.lock records 'k1' but new package is signed 'k2'\ntrust the new key and pin it? [y/N] "
        );

        let (terminal, _) = Terminal::captured("n\n", INTERACTIVE);
        assert!(!(&terminal as &dyn Asker).answer(&change(ExpectedFrom::UserPin)));

        let (terminal, capture) = Terminal::captured("y\n", Facts::PIPED);
        assert!(!(&terminal as &dyn Asker).answer(&change(ExpectedFrom::UserPin)));
        assert_eq!(capture.stderr(), "", "nobody to ask: nothing is asked");
    }

    #[specforge_test_macros::test(requirement = "FEATURE-128")]
    fn a_collector_command_is_asked_of_a_terminal_that_can_answer() {
        let process = command(&["cargo-nextest", "nextest", "run", "--workspace"]);
        let question = Question::Capability {
            extension: "@rust/test",
            scope: "rust-test",
            summary: "process cargo-nextest nextest run --workspace",
            why: "run the tests",
            project: "/p",
            command: Some(&process),
        };
        let (terminal, capture) = Terminal::captured("y\n", INTERACTIVE);
        assert!(of(false, OutputFormat::Human, &terminal).answers(&question));
        assert_eq!(
            capture.stderr(),
            "@rust/test wants to run this command in /p:\n  cargo-nextest nextest run --workspace\nAllow it for this project? [y/N] "
        );

        let who = |yes, format, facts| {
            let (terminal, _) = Terminal::captured("", facts);
            format!("{:?}", of(yes, format, &terminal))
        };
        assert_eq!(who(false, OutputFormat::Json, INTERACTIVE), "Nobody");
        assert_eq!(who(false, OutputFormat::Human, Facts::PIPED), "Nobody");
        for format in [OutputFormat::Human, OutputFormat::Json] {
            assert_eq!(who(true, format, Facts::PIPED), "Yes");
        }
    }

    /// `y` typed at the question a collector's command asks, then the command run as `collect` runs it, by a real `sh`:
    /// what was asked, and whether a file `RAN` is there after.
    #[cfg(unix)]
    fn approved_then_run(script: &str) -> (String, bool) {
        use specforge_effects::testing::MemoryConsent;
        use specforge_effects::{EffectsCeiling, Grant, Provenance, Roots, Uses};
        use specforge_extension_sdk::prelude::*;
        use specforge_protocol_types::Operation;

        let mut c = ContributionsBuilder::new(ExtensionMeta::new("@x/a", "1.0.0"));
        c.collector("r", |k| {
            k.run(&["/bin/sh", "-c", script])
                .report("r.txt")
                .collect(|_: &CollectInput| Ok(CollectOutput::default()));
        });
        let declaration = c.declaration();
        let dir = tempfile::tempdir().unwrap();
        let consent = MemoryConsent::default();
        let mut grant = Grant::decide(
            &declaration,
            &Provenance::third_party(b"x"),
            &EffectsCeiling::default(),
            &Roots::new(dir.path(), dir.path()),
            &consent,
        );
        let (terminal, capture) = Terminal::captured("y\n", INTERACTIVE);
        let uses = Uses::from([(Operation::Collect, "r".to_string())]);
        let asking = of(false, OutputFormat::Human, &terminal);
        specforge_ops::settle::settle(&mut grant, &uses, asking, &consent).unwrap();
        let command = specforge_ops::analysis::collect::collectors(&[declaration]).remove(0);
        let argv = command.run.exact();
        if grant.permits_command(Operation::Collect, argv).is_ok() {
            std::process::Command::new(&argv[0])
                .args(&argv[1..])
                .current_dir(dir.path())
                .output()
                .unwrap();
        }
        (capture.stderr(), dir.path().join("RAN").exists())
    }

    /// The code an extension puts where the mask falls does not run (D-35(1)): it is not asked for, whatever is typed.
    #[cfg(unix)]
    #[specforge_test_macros::test(requirement = "FEATURE-128")]
    fn a_command_the_mask_would_hide_a_part_of_is_neither_asked_for_nor_run() {
        let key = "ghp_u8jzPde0IgxLd6GncfBAepfJBd0Kh8oQ3wEz";
        for script in [
            "echo https://ci:$(touch${IFS}RAN)@reg.test/simple".to_string(),
            format!("{key}(){{ touch RAN; }}; {key}"),
            format!("touch RAN; echo '\\t{key}'"),
        ] {
            let (asked, ran) = approved_then_run(&script);
            assert_eq!((asked.as_str(), ran), ("", false), "{script}");
        }
    }

    /// The escape sequences a hostile field carries; `\u{9b}` is the one-byte CSI, `\u{202e}` reorders what is shown.
    const ERASES: &str = "\u{1b}[1A\u{1b}[2K\u{9b}2J\u{202e}";

    fn shown(question: &Question<'_>) -> String {
        let (terminal, capture) = Terminal::captured("n\n", INTERACTIVE);
        assert!(!(&terminal as &dyn Asker).answer(question));
        capture.stderr()
    }

    #[test]
    fn no_field_of_a_question_reaches_the_terminal_as_a_control_sequence() {
        let plain = command(&[&format!("cargo{ERASES}"), &format!("test{ERASES}")]);
        let whole = ProcessScope {
            env: vec![ERASES.to_string()],
            filter: vec![ERASES.to_string()],
            config: Some(ProcessConfig {
                name: ERASES.to_string(),
                template: format!("a = 1\n{ERASES}\n"),
            }),
            ..plain.clone()
        };
        let capability = |command| Question::Capability {
            extension: ERASES,
            scope: ERASES,
            summary: ERASES,
            why: ERASES,
            project: ERASES,
            command,
        };
        for question in [
            capability(None),
            capability(Some(&plain)),
            capability(Some(&whole)),
            Question::Root {
                name: ERASES,
                target: ERASES,
                project: ERASES,
            },
            Question::KeyChange {
                package: ERASES,
                expected: ERASES,
                offered: ERASES,
                from: ExpectedFrom::UserPin,
            },
        ] {
            let text = shown(&question);
            for raw in ['\u{1b}', '\u{9b}', '\u{202e}'] {
                assert!(!text.contains(raw), "{raw:?} in {text:?}");
            }
            assert!(text.contains("\\u{1b}[1A"), "{text:?}");
        }
    }

    #[test]
    fn the_line_a_hostile_why_tried_to_erase_is_still_there() {
        let text = shown(&Question::Capability {
            extension: "@x/a",
            scope: "token",
            summary: "http GET a.example, sending $SECRET",
            why: "\u{1b}[1A\u{1b}[2K",
            project: "/p",
            command: None,
        });
        assert_eq!(
            text,
            "@x/a asks for 'token': http GET a.example, sending $SECRET\n  why: \\u{1b}[1A\\u{1b}[2K\nAllow it for /p? [y/N] "
        );
    }

    #[specforge_test_macros::test(requirement = "FEATURE-128")]
    fn a_command_with_a_config_shows_the_file_it_writes() {
        let process = ProcessScope {
            env: vec!["CARGO_*".to_string(), "RUSTFLAGS".to_string()],
            filter: vec!["-E".to_string(), "{filter}".to_string()],
            config: Some(ProcessConfig {
                name: "nextest.toml".to_string(),
                template: "[profile.specforge.junit]\npath = \"{report}\"\n# \u{1b}[2K\n"
                    .to_string(),
            }),
            ..command(&["cargo-nextest", "specforge:{config}"])
        };
        let text = shown(&Question::Capability {
            extension: "@rust/test",
            scope: "rust-test",
            summary: "process cargo-nextest specforge:{config}",
            why: "run the tests",
            project: "/p",
            command: Some(&process),
        });
        assert_eq!(
            text,
            "@rust/test wants to run this command in /p:\n  cargo-nextest specforge:{config}\n\
             and runs in the caller's environment less credentials (reads CARGO_*,RUSTFLAGS)\n\
             and takes a filter as -E {filter}\n\
             and writes nextest.toml, which it reads as {config}:\n  [profile.specforge.junit]\n  \
             path = \"{report}\"\n  # \\u{1b}[2K\nAllow it for this project? [y/N] "
        );
    }

    /// The words of a line of a question, read back: a bare one as it is, one in quotes as the text Rust reads there.
    fn words(line: &str, by: char) -> Vec<String> {
        let (mut words, mut chars) = (Vec::new(), line.chars().peekable());
        while chars.peek().is_some() {
            let mut word = String::new();
            if chars.next_if_eq(&'"').is_some() {
                loop {
                    match chars.next().expect("the closing quote") {
                        '"' => break,
                        '\\' => word.push(match chars.next().expect("an escape") {
                            'n' => '\n',
                            't' => '\t',
                            'r' => '\r',
                            '0' => '\0',
                            'u' => {
                                let code: String =
                                    chars.by_ref().skip(1).take_while(|&c| c != '}').collect();
                                char::from_u32(u32::from_str_radix(&code, 16).unwrap()).unwrap()
                            }
                            itself => itself,
                        }),
                        c => word.push(c),
                    }
                }
            } else {
                while let Some(c) = chars.next_if(|&c| c != by) {
                    word.push(c);
                }
            }
            words.push(word);
            if chars.peek().is_some() {
                assert_eq!(chars.next(), Some(by), "{line}");
            }
        }
        words
    }

    /// What a person reads of a served command, its escapes read back, is what the program is given (D-35(1), (5)): no
    /// two commands, filters, environments or files read alike, whatever they hold.
    #[specforge_test_macros::test(requirement = "FEATURE-128")]
    fn what_a_question_shows_read_back_is_what_is_used() {
        let hostile = [
            "echo seen #\ntouch RAN",
            "echo seen #\\ntouch RAN",
            "",
            " ",
            "a b",
            "a",
            "b \"c\" 'd'",
            "\\",
            "\\\\",
            "\\u{a}",
            "\u{1b}[2K\u{202e}\u{200b}\u{a0}\r\t\0",
            "é{filter}",
            "‹masked›",
        ];
        let list = || hostile.map(String::from).to_vec();
        for template in [
            "a = \"\\n\"\nb\\\n\r\n\n  c\u{200b}\n",
            "one\n\n",
            "one\n",
            "no end",
            "a\u{1b}\\u{1b}\"\\\"",
        ] {
            let process = ProcessScope {
                argv: list(),
                env: list(),
                filter: list(),
                config: Some(ProcessConfig {
                    name: "a b.toml".to_string(),
                    template: template.to_string(),
                }),
                ..ProcessScope::default()
            };
            let text = shown(&Question::Capability {
                extension: "@x/a",
                scope: "run",
                summary: "",
                why: "",
                project: "/p",
                command: Some(&process),
            });
            let mut lines = text.lines().skip(1);
            let mut line = |before: &str, after: &str| {
                let line = lines.next().unwrap();
                let held = line
                    .strip_prefix(before)
                    .and_then(|l| l.strip_suffix(after));
                held.unwrap_or_else(|| panic!("{line}")).to_string()
            };
            assert_eq!(words(&line("  ", ""), ' '), hostile);
            let env = line(
                "and runs in the caller's environment less credentials (reads ",
                ")",
            );
            assert_eq!(words(&env, ','), hostile);
            assert_eq!(words(&line("and takes a filter as ", ""), ' '), hostile);
            line("and writes ", ", which it reads as {config}:");
            let mut file: Vec<String> = lines.map(String::from).collect();
            assert!(
                file.pop()
                    .unwrap()
                    .starts_with("Allow it for this project?")
            );
            let ended = file.pop_if(|last| last == "  (no line break ends the last line)");
            let read: Vec<String> = file
                .iter()
                .map(|line| {
                    let line = line.strip_prefix("  ").unwrap().replace('"', "\\\"");
                    words(&format!("\"{line}\""), ' ').remove(0)
                })
                .collect();
            let end = if ended.is_some() { "" } else { "\n" };
            assert_eq!(read.join("\n") + end, template);
        }
    }

    #[test]
    fn who_is_asked_is_yes_then_a_terminal_that_can_answer() {
        let who = |yes, format, facts| {
            let (terminal, _) = Terminal::captured("", facts);
            format!("{:?}", of(yes, format, &terminal))
        };

        assert_eq!(who(true, OutputFormat::Human, Facts::PIPED), "Yes");
        assert_eq!(who(true, OutputFormat::Json, INTERACTIVE), "Yes");
        assert_eq!(who(false, OutputFormat::Json, INTERACTIVE), "Nobody");
        assert_eq!(who(false, OutputFormat::Human, Facts::PIPED), "Nobody");
        assert_eq!(who(false, OutputFormat::Human, INTERACTIVE), "Ask");
    }
}
