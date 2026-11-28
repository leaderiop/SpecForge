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

/// A Rust project collected by `@specforge/cargo-test`, a fake `cargo` on
/// `PATH` that writes a report the way `specforge-test` does (and leaves a
/// marker so tests can tell whether it ran). The consent store is the project's own HOME.
/// The flow itself is tested in process (`specforge-ops`, `collect::*`); these tests are the CLI's wiring.
struct Fixture {
    project: TestProject,
    /// The directory holding the fake `cargo`, beside the project.
    tools: TempDir,
}

impl Fixture {
    fn new() -> Self {
        let project = TestProject::new()
            .raw_config(
                r#"{"name":"demo","version":"0.1.0","extensions":["@specforge/software","@specforge/testing","@specforge/cargo-test"]}"#,
            )
            .file(
                "app.spec",
                "behavior login \"Login\" {\n  verify unit \"accepts valid credentials\"\n}\n",
            )
            .file("Cargo.toml", "");

        let tools = TempDir::new().unwrap();
        let bin = tools.path().join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        let cargo = bin.join("cargo");
        std::fs::write(
            &cargo,
            r#"#!/bin/sh
touch "$(dirname "$0")/ran"
mkdir -p "$SPECFORGE_REPORT"
cat > "$SPECFORGE_REPORT/demo.json" <<'EOF'
{"entries":[{"entity_id":"login","test_name":"accepts","verify":"accepts valid credentials","status":"passed"}]}
EOF
exit 0
"#,
        )
        .unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&cargo, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        Fixture { project, tools }
    }

    /// A Rust project collected by `@rust/test` with its real peers, a fake `cargo-nextest` on `PATH` that writes
    /// the JUnit report the run's config file names: one passing case, `demo#tests::accepts`, which the source marks
    /// with the requirement `login`. It leaves the same marker as `new`.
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
        .stdout(predicate::str::contains(
            "rust-test: 0 entities, 0 passed, 0 failed, 0 skipped (1 report file(s))\n  facts: 2 stored",
        ));
    assert!(fx.ran());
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

#[specforge_test(requirement = "FEATURE-128")]
fn collect_then_analyze_scores_the_recorded_tests() {
    let fx = Fixture::new();
    // No process: collect reads the report it is given, and analyze reads what collect wrote.
    let report = fx.tools.path().join("report.json");
    std::fs::write(
        &report,
        r#"{"entries":[{"entity_id":"login","test_name":"accepts","verify":"accepts valid credentials","status":"passed"}]}"#,
    )
    .unwrap();
    fx.cmd(&[
        "collect",
        "--runner",
        "cargo-test",
        &format!("--report={}", report.display()),
    ])
    .assert()
    .success();
    let out = Cli::on(&fx.project)
        .command(&["analyze", "@specforge/testing:coverage", "--format", "json"])
        .assert()
        .success()
        .get_output()
        .stdout
        .clone();
    let text = String::from_utf8(out).unwrap();
    assert!(
        text.contains(r#""entities_proven": 1"#) || text.contains(r#""entities_proven":1"#),
        "analyze should read specforge-report.json by default: {text}"
    );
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
