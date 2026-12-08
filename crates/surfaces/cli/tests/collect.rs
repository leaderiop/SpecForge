use crate::support::{Cli, TestProject};
use assert_cmd::Command;
use predicates::prelude::*;
use specforge_test_macros::test as specforge_test;
use std::path::Path;
use tempfile::TempDir;

/// An empty directory: no `specforge.json`.
fn scratch() -> TestProject {
    TestProject::new().without_config()
}

/// A project and the fake tools on its `PATH`, each leaving a marker so tests can tell whether it ran. The
/// consent store is the project's own HOME. The flow itself is tested in process (`specforge-ops`, `collect::*`);
/// these tests are the CLI's wiring.
struct Fixture {
    project: TestProject,
    /// The directory holding the fake tools, beside the project.
    tools: TempDir,
}

impl Fixture {
    /// A Rust project collected by `@rust/test` with its real peers, a fake `cargo-nextest` on `PATH` that writes
    /// the JUnit report the run's config file names: one passing case, `demo#tests::accepts`, which the source marks
    /// with the requirement `login`.
    fn rust() -> Self {
        let project = TestProject::new()
            .raw_config(
                r#"{"name":"demo","version":"0.1.0","extensions":["@specforge/checks","@gsd/core","@code/core","@rust/cargo","@rust/source","@rust/test"]}"#,
            )
            .file(
                "main.spec",
                concat!(
                    "requirement login \"Login\" {\n  text \"Users can log in\"\n  category \"c\"\n  tier v1\n}\n\n",
                    "milestone v1.0 \"One\" {\n}\n\n",
                    "phase 01 \"Login\" {\n  milestone v1.0\n  slug \"login\"\n  goal \"Login works\"\n",
                    "  requirements [login]\n  success_criteria [\"Valid credentials pass\", \"Bad ones fail\"]\n}\n",
                ),
            )
            .file(
                "Cargo.toml",
                "[package]\nname = \"demo\"\nversion = \"0.1.0\"\nedition = \"2021\"\n",
            )
            .file(
                "src/lib.rs",
                "#[cfg(test)]\nmod tests {\n    use specforge_test::prelude::*;\n\n    #[specforge_test(requirement = \"login\")]\n    fn accepts() {}\n}\n",
            );

        let tools = TempDir::new().unwrap();
        let bin = tools.path().join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        let nextest = bin.join("cargo-nextest");
        std::fs::write(
            &nextest,
            r#"#!/bin/sh
touch "$(dirname "$0")/ran"
for a; do case "$a" in specforge:*) config="${a#specforge:}";; esac; done
report=$(sed -n 's/^path = "\(.*\)"$/\1/p' "$config")
printf '<testsuites><testsuite name="demo" tests="1"><testcase name="tests::accepts" classname="demo"/></testsuite></testsuites>' > "$report"
"#,
        )
        .unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&nextest, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        Fixture { project, tools }
    }

    fn root(&self) -> &Path {
        self.project.root()
    }

    fn ran(&self) -> bool {
        self.tools.path().join("bin/ran").exists()
    }

    /// `specforge <args>` in the fixture's environment, with stdin closed.
    fn cmd(&self, args: &[&str]) -> Command {
        let path = format!(
            "{}:{}",
            self.tools.path().join("bin").display(),
            std::env::var("PATH").unwrap_or_default()
        );
        let mut cmd = Cli::on(&self.project).env("PATH", path).command(args);
        cmd.write_stdin("");
        cmd
    }
}

#[test]
fn test_collect_help_exits_0() {
    Cli::on(&scratch())
        .bare_command(&["collect", "--help"])
        .assert()
        .success()
        .stdout(predicate::str::contains("--no-run"))
        .stdout(predicate::str::contains("--yes"));
}

#[test]
fn test_collect_in_empty_dir_exits_1() {
    let dir = scratch();
    Cli::on(&dir)
        .command(&["collect"])
        .assert()
        .failure()
        .stderr(predicate::str::contains("no specforge project at"));
}

#[test]
fn test_collect_json_format_in_empty_dir() {
    let dir = scratch();
    Cli::on(&dir)
        .command(&["collect", "--format", "json"])
        .assert()
        .failure()
        .stdout(predicate::str::contains("\"error\""));
}

#[specforge_test(requirement = "FEATURE-128")]
fn unapproved_command_without_a_terminal_is_refused() {
    let fx = Fixture::rust();
    fx.cmd(&["collect"])
        .assert()
        .failure()
        .stderr(predicate::str::contains("error[E059]"))
        .stderr(predicate::str::contains(
            "cargo-nextest nextest run --workspace",
        ));
    assert!(!fx.ran(), "the command must not run without approval");
    assert!(!fx.root().join("specforge-report.json").exists());
}

#[cfg(unix)]
#[specforge_test(requirement = "FEATURE-128")]
fn yes_runs_the_declared_command() {
    let fx = Fixture::rust();
    fx.cmd(&["collect", "--yes"])
        .assert()
        .success()
        .stderr(predicate::str::contains(
            "running rust-test (@rust/test): cargo-nextest nextest run --workspace --no-tests=warn",
        ))
        // A runner that merged no test results says what it stored, never zero test counts.
        .stdout(predicate::str::contains(
            "rust-test: 2 fact(s) stored, no test results (1 report file(s) read)\n",
        ))
        .stdout(predicate::str::contains("  facts:").not())
        .stdout(predicate::str::contains("0 entities").not())
        // Nothing was merged, so no report was written: `report unchanged` is what the disk says.
        .stdout(predicate::str::contains("report unchanged"));
    assert!(fx.ran());
    assert!(!fx.root().join("specforge-report.json").exists());
    // The recorded case is the requirement's test: its anchor is the test fact the run answered.
    let anchors = Cli::on(&fx.project).run(&["anchors", "login"]);
    assert_eq!(
        (anchors.code, anchors.stdout.as_str()),
        (
            0,
            "src/lib.rs:6-6  test rust:demo#tests::accepts  via test.names\n\
             src/lib.rs:6-6  function rust:demo::tests::accepts  via item.names\n"
        ),
        "{}",
        anchors.stderr
    );
}

/// The JSON of the same facts-only run carries what the text says: the facts and the files, and no test counts.
#[cfg(unix)]
#[specforge_test(requirement = "FEATURE-128")]
fn a_facts_only_runner_says_the_same_in_json_and_text() {
    let fx = Fixture::rust();
    let out = fx
        .cmd(&["collect", "--yes", "--format", "json"])
        .assert()
        .success()
        .get_output()
        .stdout
        .clone();
    let document: serde_json::Value = serde_json::from_slice(&out).unwrap();
    let runner = document["runners"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["name"] == "rust-test")
        .unwrap_or_else(|| panic!("no rust-test runner: {document}"));
    assert_eq!(
        (runner["facts"].as_u64(), runner["files"].as_u64()),
        (Some(2), Some(1)),
        "{runner}"
    );
    for key in [
        "tests",
        "entities",
        "passed",
        "failed",
        "skipped",
        "by_convention",
    ] {
        assert!(runner.get(key).is_none(), "{key} in {runner}");
    }
    assert!(document["report"].is_null(), "{document}");
    assert!(!fx.root().join("specforge-report.json").exists());
}

/// A dry run stores no fact: the text says the facts were collected and none stored, the JSON says it was a dry run,
/// and no anchor reads a stored fact.
#[cfg(unix)]
#[specforge_test(requirement = "FEATURE-128")]
fn a_dry_run_says_its_facts_were_not_stored() {
    let fx = Fixture::rust();
    fx.cmd(&["collect", "--yes", "--dry-run"])
        .assert()
        .success()
        .stdout(predicate::str::contains(
            "rust-test: 2 fact(s) collected, none stored (dry run), no test results (1 report file(s) read)\n",
        ))
        .stdout(predicate::str::contains("fact(s) stored").not());
    let out = fx
        .cmd(&["collect", "--yes", "--dry-run", "--format", "json"])
        .assert()
        .success()
        .get_output()
        .stdout
        .clone();
    let document: serde_json::Value = serde_json::from_slice(&out).unwrap();
    assert_eq!(document["dry_run"], true, "{document}");
    let runner = document["runners"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["name"] == "rust-test")
        .unwrap_or_else(|| panic!("no rust-test runner: {document}"));
    assert_eq!(runner["facts"].as_u64(), Some(2), "{runner}");
    let anchors = Cli::on(&fx.project).run(&["anchors", "login"]);
    assert!(!anchors.stdout.contains("rust:demo"), "{}", anchors.stdout);
}

#[test]
fn collect_takes_an_effects_mode() {
    let fixture = Fixture::rust();
    fixture
        .cmd(&["collect", "--yes", "--effects", "cached"])
        .assert()
        .success();
    assert!(fixture.ran());
    fixture
        .cmd(&["collect", "--effects", "sometimes"])
        .assert()
        .failure()
        .stderr(predicate::str::contains("sometimes"));
}

#[test]
fn collect_help_names_the_filter() {
    Cli::on(&scratch())
        .bare_command(&["collect", "--help"])
        .assert()
        .success()
        .stdout(predicate::str::contains("--filter <TEXT>"))
        .stdout(predicate::str::contains("a nextest filterset"));
}

/// `@rust/test` declares a filter, so the refusals left are about the run: three collectors apply and none is named,
/// a text its command would read as an option, a collect that runs nothing. (A runner declaring no filter is refused in
/// ops, `collect::filter`.)
#[test]
fn a_filter_the_run_cannot_take_is_refused_before_it_runs() {
    let fx = Fixture::rust();
    for (args, why) in [
        (
            &["--yes", "--filter", "api"][..],
            "rust-cargo, rust-source, rust-test apply here",
        ),
        (
            &["--yes", "--runner", "rust-test", "--filter", "-x"],
            "starts with '-'",
        ),
        (
            &["--no-run", "--filter", "api"],
            "reads a report without running",
        ),
    ] {
        fx.cmd(&[&["collect"][..], args].concat())
            .assert()
            .failure()
            .stderr(predicate::str::contains("error[E058]"))
            .stderr(predicate::str::contains(why));
    }
    assert!(!fx.ran(), "nothing runs");
    assert!(!fx.root().join("specforge-report.json").exists());
}

#[cfg(unix)]
#[test]
fn collect_filter_reaches_the_runner() {
    let project = TestProject::new()
        .raw_config(
            r#"{"name":"demo","version":"0.1.0","extensions":["@code/core","@rust/cargo","@rust/source","@rust/test"]}"#,
        )
        .file(
            "Cargo.toml",
            "[package]\nname = \"demo\"\nversion = \"0.1.0\"\nedition = \"2021\"\n",
        )
        .file("src/lib.rs", "");
    let tools = TempDir::new().unwrap();
    let nextest = tools.path().join("cargo-nextest");
    // Records its arguments, then writes an empty JUnit report where the config file says.
    std::fs::write(
        &nextest,
        r#"#!/bin/sh
printf '%s\n' "$@" > "$(dirname "$0")/argv"
for a; do case "$a" in specforge:*) config="${a#specforge:}";; esac; done
report=$(sed -n 's/^path = "\(.*\)"$/\1/p' "$config")
printf '<testsuites><testsuite name="demo" tests="0"></testsuite></testsuites>' > "$report"
"#,
    )
    .unwrap();
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(&nextest, std::fs::Permissions::from_mode(0o755)).unwrap();
    let path = format!(
        "{}:{}",
        tools.path().display(),
        std::env::var("PATH").unwrap_or_default()
    );

    Cli::on(&project)
        .env("PATH", path)
        .command(&[
            "collect",
            "--runner",
            "rust-test",
            "--yes",
            "--effects",
            "online",
            "--filter",
            "binary_id(=demo) & test(=adds)",
        ])
        .write_stdin("")
        .assert()
        .success();

    let argv = std::fs::read_to_string(tools.path().join("argv")).unwrap();
    let argv: Vec<&str> = argv.lines().collect();
    assert_eq!(
        argv[argv.len() - 2..],
        ["-E", "binary_id(=demo) & test(=adds)"],
        "{argv:?}"
    );
}
