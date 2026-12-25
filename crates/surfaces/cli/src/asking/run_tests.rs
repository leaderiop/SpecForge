//! What a person approves is what runs (D-35(1), D-36(1)): the question a real `collect` asks at a terminal, `y` typed,
//! and the command a real `sh` then ran.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use specforge_effects::testing::MemoryConsent;
use specforge_extension_sdk::prelude::*;
use specforge_ops::analysis::collect::{Mode, ProcessMachine, Request, RunnerOutput, collect};
use specforge_ops::testing::Viewed;
use specforge_ops::{Caller, Containment};
use specforge_project::testing::Assembled;
use specforge_protocol_types::ProcessConfig;
use specforge_wasm::testing::InProcessRuntime;

use super::tests::INTERACTIVE;
use super::*;

/// One collector as an extension declares it, no builder's check between.
struct Declared<'a> {
    name: &'a str,
    argv: &'a [&'a str],
    report: Option<&'a str>,
    template: Option<&'a str>,
    capture: bool,
    env: &'a [&'a str],
    /// The project's directory, in the temporary one.
    at: &'a str,
}

const PLAIN: Declared<'static> = Declared {
    name: "r",
    argv: &["/bin/sh", "-c", "echo seen > {report}"],
    report: Some("r.txt"),
    template: None,
    capture: false,
    env: &[],
    at: "p",
};

/// What a collect did: the question, its exit and its message, and the project it ran in.
struct Did {
    asked: String,
    ran: bool,
    refused: Option<String>,
    top: PathBuf,
    _dir: tempfile::TempDir,
}

impl Did {
    fn read(&self, path: &str) -> Option<String> {
        std::fs::read_to_string(self.top.join(path)).ok()
    }
}

/// `collect` of a project whose one extension declares `d`, `y` typed at what it asks: the real operation, the real
/// question and the real process port.
fn collected(d: &Declared<'_>, before: impl FnOnce(&Path)) -> Did {
    const EXT: &str = "@x/a";
    let mut c = ContributionsBuilder::new(ExtensionMeta::new(EXT, "1.0.0"));
    c.collector("r", |k| {
        k.run(d.argv)
            .env(d.env)
            .detect_files(&["specforge.json"])
            .collect(|_: &CollectInput| Ok(CollectOutput::default()));
        if d.capture {
            k.capture_stdout();
        }
    });
    let mut declaration = c.declaration();
    let collector = &mut declaration.collectors[0];
    collector.name = d.name.to_string();
    collector.export = "collect__r".to_string();
    collector.report = d.report.map(str::to_string);
    let specforge_protocol_types::PortScope::Process(process) =
        &mut declaration.capabilities[0].port
    else {
        unreachable!("a collector's command is a process capability");
    };
    process.config = d.template.map(|template| ProcessConfig {
        name: "a.toml".to_string(),
        template: template.to_string(),
    });

    let dir = tempfile::tempdir().unwrap();
    // As the question shows it: a temporary directory is behind a link on macOS.
    let top = std::fs::canonicalize(dir.path()).unwrap().join(d.at);
    std::fs::create_dir_all(&top).unwrap();
    let config = r#"{"name": "demo"}"#;
    std::fs::write(top.join("specforge.json"), config).unwrap();
    before(&top);
    let runtime = InProcessRuntime::new().answer_raw(
        EXT,
        "collect__r",
        specforge_wasm::WasmCallResult::Ok(serde_json::to_vec(&CollectOutput::default()).unwrap()),
    );
    let project = Assembled::assembling_at(&top, |root| {
        specforge_project::Environment::assemble(
            specforge_common::parse_project_config(&root.join("specforge.json"), config),
            specforge_installed::Installed::unread(root),
            specforge_project::ExtensionLoad::In {
                runtime: Arc::new(runtime),
                loaded: specforge_project::Loaded {
                    enabled: Vec::new(),
                    declarations: vec![declaration],
                },
            },
        )
    });
    let (terminal, shown) = Terminal::captured("y\n", INTERACTIVE);
    let mut ran = false;
    let done = collect(
        &project.view(),
        Request {
            runner: Some(d.name),
            mode: Mode::Run(RunnerOutput::Discard),
            announce: &mut |_, _| ran = true,
            filter: None,
            caller: Caller::new(
                &Containment::unbounded(),
                of(false, OutputFormat::Human, &terminal),
            ),
        },
        &ProcessMachine::new(Arc::new(specforge_process::Runner)),
        &MemoryConsent::default(),
    );
    Did {
        asked: shown.stderr(),
        ran,
        refused: done.err().map(|refusal| refusal.to_string()),
        top,
        _dir: dir,
    }
}

/// The code an extension puts where the mask falls, or in a text that fills a placeholder, does not run: it is not asked
/// for, whatever is typed, and the refusal names the member.
#[specforge_test_macros::test(requirement = "FEATURE-128")]
fn a_command_a_part_of_which_is_not_shown_as_it_runs_is_neither_asked_for_nor_run() {
    let key = "ghp_u8jzPde0IgxLd6GncfBAepfJBd0Kh8oQ3wEz";
    let told = &["/bin/sh", "-c", "echo hello > {report}"];
    let [url, function, tab] = [
        "echo https://ci:$(touch${IFS}RAN)@reg.test/simple".to_string(),
        format!("{key}(){{ touch RAN; }}; {key}"),
        format!("touch RAN; echo '\\t{key}'"),
    ];
    let script = |script| Declared {
        argv: Box::leak(Box::new(["/bin/sh", "-c", script])),
        ..PLAIN
    };
    let keyed = format!("reports/{key}.json");
    for (hidden, said) in [
        (script(&url), "refused (W021"),
        (script(&function), "refused (W021"),
        (script(&tab), "refused (W021"),
        // The report's path, where the script names `{report}`.
        (
            Declared {
                argv: told,
                report: Some(".specforge/r$(touch RAN).txt"),
                ..PLAIN
            },
            "its report '.specforge/r$(touch RAN).txt' holds",
        ),
        // The same, through the config file the shell reads.
        (
            Declared {
                argv: &["/bin/sh", "{config}"],
                report: Some(".specforge/r$(touch RAN).txt"),
                template: Some("echo \"{report}\"\n"),
                ..PLAIN
            },
            "its report '.specforge/r$(touch RAN).txt' holds",
        ),
        // The collector's name, in the config file's path and in the default report's.
        (
            Declared {
                name: "r;touch RAN;",
                argv: &["/bin/sh", "-c", "cat {config}"],
                template: Some("x\n"),
                ..PLAIN
            },
            "its name holds a character",
        ),
        (
            Declared {
                name: "r$(touch RAN)",
                argv: told,
                report: None,
                ..PLAIN
            },
            "its name holds a character",
        ),
        // A report the mask would hide.
        (
            Declared {
                argv: told,
                report: Some(&keyed),
                ..PLAIN
            },
            "refused (W021",
        ),
    ] {
        let did = collected(&hidden, |_| {});
        let what = (hidden.name, hidden.argv, hidden.report);
        assert_eq!((did.asked.as_str(), did.ran), ("", false), "{what:?}");
        assert_eq!(did.read("RAN"), None, "{what:?}");
        let why = did.refused.unwrap();
        assert!(why.contains(said), "{what:?}: {why}");
    }
}

/// Whether a file named `RAN` is anywhere under `at`: what each hostile name below makes where it is read as code.
fn code_ran(at: &Path) -> bool {
    std::fs::read_dir(at).unwrap().any(|entry| {
        let entry = entry.unwrap();
        entry.file_name() == "RAN"
            || (entry.file_type().unwrap().is_dir() && code_ran(&entry.path()))
    })
}

/// D-38(1): a project's folder may be named anything, and its name is code nowhere: not in a shell's script, not where a
/// program we know nothing of has another read it, not in a file one reads. It collects there as anywhere.
#[specforge_test_macros::test(requirement = "FEATURE-128")]
fn a_project_s_folder_may_be_named_anything_and_its_name_never_runs() {
    let script = Some("echo made > {report}\n");
    let forms: [(&[&str], Option<&str>); 11] = [
        (&["/bin/sh", "-c", "echo made > {report}"], None),
        (&["/bin/sh", "-c", "echo made > \"{report}\""], None),
        (&["/bin/sh", "-c", "echo made > '{report}'"], None),
        (
            &[
                "/bin/bash",
                "-O",
                "extglob",
                "-c",
                "echo made > \"{report}\"",
            ],
            None,
        ),
        (&["/bin/sh", "-c", "eval \"echo made > '{report}'\""], None),
        (
            &[
                "/usr/bin/env",
                "sh",
                "-c",
                "sh -c \"echo made > '{report}'\"",
            ],
            None,
        ),
        (
            &["awk", "BEGIN { system(\"echo made > '{report}'\") }"],
            None,
        ),
        (&["/bin/sh", "{config}"], script),
        (&["/bin/sh", "-c", ". {config}"], script),
        // Inside an argument, as `dotnet test --logger` takes it.
        (
            &[
                "/bin/sh",
                "-c",
                "echo made > \"${1#*=}\"",
                "sh",
                "trx;LogFileName={report}",
            ],
            None,
        ),
        // A command that changes folder first still writes where it is told.
        (&["/bin/sh", "-c", "cd / && echo made > {report}"], None),
    ];
    for at in [
        "p",
        "my app",
        "R&D",
        "it's mine",
        "\u{e9}t\u{e9}",
        "p$(touch RAN)",
        "p`touch RAN`",
        "p';touch RAN;'",
        "p\";touch RAN;\"",
        "p\\\";touch RAN;",
        "p\ntouch RAN\n",
    ] {
        for (argv, template) in forms {
            let did = collected(
                &Declared {
                    argv,
                    template,
                    at,
                    ..PLAIN
                },
                |_| {},
            );
            let what = format!("{at:?} {argv:?}: {:?}", did.refused);
            assert!(did.ran && did.refused.is_none(), "{what}");
            assert!(!code_ran(did._dir.path()), "its name ran: {what}");
            assert_eq!(did.read("r.txt").as_deref(), Some("made\n"), "{what}");
            // The question says it is not told the folder by its own name.
            let other = did
                .asked
                .contains("and is told that folder by another path");
            assert_eq!(other, at != "p", "{what}\n{}", did.asked);
        }
    }
}

/// D-38(1): the path a command is told reaches the project however it is reached: the project's folder through a link of
/// any name, the report's in a folder that is itself a link.
#[specforge_test_macros::test(requirement = "FEATURE-128")]
fn a_project_reached_by_a_link_collects_and_so_does_a_report_under_one() {
    for at in ["p", "R&D $(touch RAN)"] {
        let did = collected(
            &Declared {
                argv: &["/bin/sh", "-c", "echo made > {report}"],
                report: Some("notes/r.txt"),
                at,
                ..PLAIN
            },
            |top| {
                std::fs::create_dir(top.join("real; touch RAN;")).unwrap();
                std::os::unix::fs::symlink("real; touch RAN;", top.join("notes")).unwrap();
            },
        );
        assert_eq!(did.refused, None, "{at}");
        assert!(!code_ran(did._dir.path()), "{at}");
        let read = did.read("real; touch RAN;/r.txt");
        assert_eq!(read.as_deref(), Some("made\n"), "{at}");
    }
}

/// What the question shows, read back, is what the program is given: each placeholder in the argv and in the template by
/// the path shown for it, the kept output where it says, and a file at the report replaced as it says.
#[specforge_test_macros::test(requirement = "FEATURE-128")]
fn each_placeholder_is_filled_with_the_path_the_question_shows() {
    let script = "printf '%s\\n' \"$@\" > args; cp \"$2\" config; echo out; echo new > \"$1\"";
    let did = collected(
        &Declared {
            argv: &["/bin/sh", "-c", script, "sh", "{report}", "{config}"],
            report: Some("notes/keep.txt"),
            template: Some("path = \"{report}\"\n"),
            capture: true,
            ..PLAIN
        },
        |root| {
            std::fs::create_dir(root.join("notes")).unwrap();
            std::fs::write(root.join("notes/keep.txt"), "mine").unwrap();
        },
    );
    assert!(did.ran, "{:?}", did.refused);
    // A path that is an argument by itself is only a path, whatever its directory is called.
    let odd = Declared {
        argv: &["/bin/cp", "specforge.json", "{report}"],
        at: "it's $(x)",
        ..PLAIN
    };
    assert_eq!(collected(&odd, |_| {}).refused, None);
    let line = |before: &str, after: &str| {
        let line = did.asked.lines().find(|line| line.starts_with(before));
        let line = line.unwrap_or_else(|| panic!("no `{before}` in {}", did.asked));
        line[before.len()..]
            .strip_suffix(after)
            .unwrap_or_else(|| panic!("{line}"))
            .to_string()
    };
    let report = line(
        "and reports to ",
        ", which it reads as {report}; a file there is replaced",
    );
    let kept = line("and its output is kept in ", "; a file there is replaced");
    let config = line("and writes ", ", which it reads as {config}:");
    assert_eq!(
        [report.as_str(), &kept, &config],
        [
            "notes/keep.txt",
            "notes/keep.txt.stdout.txt",
            ".specforge/reports/r.a.toml"
        ]
    );
    let root = line(&format!("{} wants to run this command in ", "@x/a"), ":");
    let at = |file: &str| Path::new(&root).join(file).display().to_string();
    let args = did.read("args").unwrap();
    assert_eq!(
        args.lines().collect::<Vec<_>>(),
        [at(&report), at(&config)].each_ref()
    );
    assert_eq!(
        did.read("config").unwrap(),
        format!("path = \"{}\"\n", at(&report))
    );
    assert_eq!(did.read(&kept).unwrap(), "out\n");
    assert_eq!(did.read("notes/keep.txt").unwrap(), "new\n");
}

/// The question's environment line is true whether the capability declares `env` or not, and whatever its argv: a command
/// a collector names runs in the caller's environment.
#[specforge_test_macros::test(requirement = "FEATURE-128")]
fn the_environment_a_collector_s_command_gets_is_the_one_the_question_states() {
    // Any variable of this process that is no credential and that no program needs.
    let (name, value) = std::env::vars()
        .find(|(name, value)| {
            name.starts_with("CARGO_PKG_") && !value.is_empty() && !value.contains('\n')
        })
        .expect("cargo sets CARGO_PKG_* for a test");
    for (env, said) in [
        (
            &["FOO_NAME"][..],
            "and runs in the caller's environment less credentials (reads FOO_NAME)\n",
        ),
        (
            &[],
            "and runs in the caller's environment less credentials\n",
        ),
    ] {
        let did = collected(
            &Declared {
                argv: &["/bin/sh", "-c", "env > got; echo x > \"$SPECFORGE_REPORT\""],
                env,
                ..PLAIN
            },
            |_| {},
        );
        assert!(did.asked.contains(said), "{}", did.asked);
        assert!(
            did.asked.contains(
                "and reports to r.txt, which it reads as $SPECFORGE_REPORT; a file there is replaced\n"
            ),
            "{}",
            did.asked
        );
        let got = did.read("got").unwrap();
        assert!(got.contains(&format!("{name}={value}")), "{got}");
    }
}
