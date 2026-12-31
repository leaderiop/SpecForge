//! The `gsd` check: the `@gsd` workspace (`gsd/`) lints, builds the wasm of `@gsd/core`, `@gsd/import` and
//! `@gsd/security` from `gsd/`, and passes its tests against `specforge` built on the first two (ADR gsd/0001 D6,
//! ADR gsd/0002, ADR 0395). The workspace patches the in-tree SDK, so a kernel change that breaks an `@gsd` extension
//! fails in the pull request that made it.
//!
//! Who builds what (ADR 0395 D1, amending ADR 0373 D5 and ADR 0391 D12): `@gsd/core` and `@gsd/import` are builtins
//! the CLI embeds, and the suite drives `target/gsd-source/specforge`, the CLI built with the `source-builtins` feature
//! under the `gsd-source` profile on the two components this step builds, so every CLI test sees the commit under test.
//! The blobs vendored into `gsd/core/wasm/` and `gsd/import/wasm/` are what the `builtins` check judges. `@gsd/security`
//! is not vendored: the suite reads the component this step builds through `GSD_SECURITY_WASM`.
//!
//! The suite's nextest run writes its JUnit report to `target/nextest/<profile>/junit-gsd/junit.xml` under the
//! repository root (`gsd/.config/nextest.toml`), which the `dogfood` check reads (ADR 0393 D2); a part of the check
//! moves it to `junit-gsd-<part>/`, the directory CI uploads as that part's artifact (ADR 0396).

use std::path::PathBuf;
use std::process::Command;

use crate::checks::Selection;
use crate::run::Ctx;

/// What can break the workspace: itself, the root manifest and lockfile (a version bump must reach
/// `gsd/core/Cargo.toml`), the root `.cargo/config.toml` (the `gsd-source` profile the suite's binary is built with),
/// every crate and every other builtin's committed blob: the tests run through the `specforge` binary, which is built
/// from all the crates and embeds those blobs, and the SDK is one of the crates. Another builtin's sources are the
/// `builtins` check's: a source change without a re-vendor fails there, so only its blob triggers. The GSD A/B
/// protocol's files too: the suite seeds its tasks with `seed.py` and runs both scripts' self-tests. And the code that
/// splits the check into parts: this file, the partition's reading in `steps.rs` and the CI matrix that sets both, so
/// a change to the split runs it before main does.
pub const TRIGGER: &[&str] = &[
    "gsd/**",
    "evaluation/gsd-ab/**",
    "crates/**",
    "Cargo.toml",
    "Cargo.lock",
    ".cargo/config.toml",
    "extensions/**/*.wasm",
    "gate/src/gsd.rs",
    "gate/src/steps.rs",
    ".github/workflows/ci.yml",
];

/// Stops at the first failing step: clippy for native and wasm, the release build of the wasm of `@gsd/core`,
/// `@gsd/import` and `@gsd/security` (one cargo call), `specforge` built on the first two
/// ([`Ctx::specforge_from_source`], ADR 0395), then `cargo nextest run` (every test binary at once; `cargo test` runs
/// them one after another) with `SPECFORGE_BIN` set to that binary and `GSD_SECURITY_WASM` to the third, under the
/// run's nextest profile, after emptying its report directory: the run writes
/// `target/nextest/<profile>/junit-gsd/junit.xml` (ADR 0393 D2), which a part then moves to its own directory
/// ([`Steps::report`]), locally as on CI, so `dogfood` reads a part's report as one part of the set. Cargo runs in `gsd/`: it reads `.cargo/config.toml`
/// (the SDK patch) from its working directory, not from `--manifest-path`.
///
/// CI runs the check in parts, one runner each (ADR 0396, after its phase's D-26): `GATE_GSD_PART=native` runs both
/// clippy runs and every test binary but the `cli` ones, with no wasm, no `specforge` and neither variable;
/// `GATE_GSD_PART=cli` builds the wasm and `specforge` and runs only the `cli` binaries, the only ones that read them,
/// in the nextest partition `GATE_TEST_PARTITION` names. Unset or empty, the check runs whole ([`steps`]). A partition
/// on the whole check or `native` is an error: it would run a share of the suite and pass on the rest unrun.
pub fn run(ctx: &Ctx, _: &Selection) -> Result<(), String> {
    let steps = steps(
        std::env::var(PART).ok().as_deref(),
        crate::steps::test_partition().as_deref(),
    )?;
    let cargo = |args: &[&str]| cargo(ctx, args);
    if steps.lint {
        ctx.sh(&mut cargo(&[
            "clippy",
            "--locked",
            "--all-targets",
            "--",
            "-D",
            "warnings",
        ]))?;
        ctx.sh(&mut cargo(&[
            "clippy",
            "--locked",
            "--target",
            "wasm32-wasip2",
            "--lib",
            "--",
            "-D",
            "warnings",
        ]))?;
    }
    let built = if steps.cli {
        let [core, import, security] = build_gsd_wasm(ctx)?;
        Some((ctx.specforge_from_source(&core, &import)?, security))
    } else {
        None
    };
    let profile = ctx.mode.nextest_profile();
    let reports = crate::dogfood::report_dir(&ctx.repo.root, profile);
    let (written, report) = (
        reports.join(crate::dogfood::GSD),
        reports.join(&steps.report),
    );
    crate::dogfood::clear_reports(&written)?;
    crate::dogfood::clear_reports(&report)?;
    let mut nextest = cargo(&[
        "nextest",
        "run",
        "--locked",
        "--no-fail-fast",
        "--profile",
        profile,
    ]);
    nextest.args(&steps.nextest);
    match built {
        Some((specforge, security)) => nextest
            .env("SPECFORGE_BIN", specforge)
            .env("GSD_SECURITY_WASM", security),
        // A value from the caller's shell would hand a native test a binary this run did not build.
        None => nextest
            .env_remove("SPECFORGE_BIN")
            .env_remove("GSD_SECURITY_WASM"),
    };
    let ran = ctx.sh(&mut nextest);
    // nextest's profile writes `junit-gsd/`; a part's report moves to its own directory, failed run or not.
    if written != report && written.exists() {
        std::fs::rename(&written, &report)
            .map_err(|e| format!("moving {} to {}: {e}", written.display(), report.display()))?;
    }
    ran
}

/// The variable naming the part of the check a run runs.
pub(crate) const PART: &str = "GATE_GSD_PART";

/// What one run of the check does: its part's steps and nextest arguments.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Steps {
    /// Both clippy runs, native and wasm32.
    pub lint: bool,
    /// The three wasm, `specforge` built on the first two, and `SPECFORGE_BIN` and `GSD_SECURITY_WASM` for the tests.
    pub cli: bool,
    /// nextest's arguments after the profile: the part's filterset, then the partition.
    pub nextest: Vec<String>,
    /// The directory under the report dir the part's JUnit report ends in: [`crate::dogfood::GSD`] for the whole
    /// check, a part's `junit-gsd-<part>` as CI names its artifact, so a local part is never read as the whole set.
    pub report: String,
}

/// The steps of the part `part` (`GATE_GSD_PART`) under the partition `partition` (`GATE_TEST_PARTITION`): no part
/// or an empty one is the whole check, `native` and `cli` are its halves, any other part is an error naming them. Only
/// `cli` takes a partition; with another part a non-empty one is an error naming that part.
pub(crate) fn steps(part: Option<&str>, partition: Option<&str>) -> Result<Steps, String> {
    let part = part.unwrap_or_default();
    if let Some(partition) = partition.filter(|partition| !partition.is_empty())
        && part != "cli"
    {
        let named = match part {
            "" => "the whole check".to_string(),
            part => format!("`{part}`"),
        };
        return Err(format!(
            "GATE_TEST_PARTITION `{partition}` partitions the cli binaries alone, but {PART} runs {named}: set {PART}=`cli`, or unset the partition"
        ));
    }
    let (lint, cli, filter) = match part {
        "" => (true, true, None),
        "native" => (true, false, Some("not binary(=cli)")),
        "cli" => (false, true, Some("binary(=cli)")),
        other => {
            return Err(format!(
                "{PART} `{other}` names no part of the gsd check: `native` or `cli` (unset runs both)"
            ));
        }
    };
    let mut nextest: Vec<String> = filter
        .into_iter()
        .flat_map(|filter| ["-E".to_string(), filter.to_string()])
        .collect();
    nextest.extend(crate::steps::partition_args(partition));
    let gsd = crate::dogfood::GSD;
    let report = match (part, partition.filter(|partition| !partition.is_empty())) {
        ("", _) => gsd.to_string(),
        // `k/n` runs the k-th share: CI's artifact `junit-gsd-cli-<k>`.
        ("cli", Some(partition)) => format!(
            "{gsd}-cli-{}",
            partition.split_once('/').map_or(partition, |(k, _)| k)
        ),
        (part, _) => format!("{gsd}-{part}"),
    };
    Ok(Steps {
        lint,
        cli,
        nextest,
        report,
    })
}

/// Build `@gsd/core`, `@gsd/import` and `@gsd/security` for `wasm32-wasip2` in release, in one cargo call: the first
/// two for the source-built `specforge` (ADR 0395), the third for `GSD_SECURITY_WASM` (it is not vendored, ADR 0373
/// D5). Answers their absolute paths in that order (`env!` reads a path from the build's directory, so it must be
/// absolute); a path that does not resolve is a build that failed.
fn build_gsd_wasm(ctx: &Ctx) -> Result<[PathBuf; 3], String> {
    ctx.sh(&mut cargo(
        ctx,
        &[
            "build",
            "--locked",
            "-p",
            "gsd-core",
            "-p",
            "gsd-import",
            "-p",
            "gsd-security",
            "--release",
            "--target",
            "wasm32-wasip2",
        ],
    ))?;
    let release = target(ctx).join("wasm32-wasip2/release");
    let built = |artifact: &str| {
        let path = release.join(artifact);
        std::fs::canonicalize(&path).map_err(|e| format!("{}: {e}", path.display()))
    };
    Ok([
        built("gsd_core.wasm")?,
        built("gsd_import.wasm")?,
        built("gsd_security.wasm")?,
    ])
}

/// `<target_dir>/gsd`: the workspace's own target directory.
fn target(ctx: &Ctx) -> PathBuf {
    ctx.repo.target_dir.join("gsd")
}

/// Cargo in `gsd/`, on the workspace's target directory.
fn cargo(ctx: &Ctx, args: &[&str]) -> Command {
    let mut cmd = ctx.cmd("cargo");
    // An incremental guest is another blob than CI's, and the suite's work budget was calibrated on CI's.
    cmd.current_dir(ctx.repo.root.join("gsd"))
        .env("CARGO_TARGET_DIR", target(ctx))
        .env_remove("CARGO_INCREMENTAL")
        .args(args);
    cmd
}

#[cfg(test)]
mod tests {
    use super::{Steps, steps};
    use crate::change_set::ChangeSet;
    use crate::checks::{CHECKS, Selection};
    use crate::repo::this_repo;
    use crate::run::Mode;

    fn selection(paths: &[&str]) -> Selection {
        let check = CHECKS
            .iter()
            .find(|c| c.name == "gsd")
            .expect("the list has a gsd check");
        check
            .selection(
                Mode::Quick,
                &this_repo(),
                &ChangeSet::of(paths.iter().copied()),
            )
            .expect("a path trigger cannot fail")
    }

    #[test]
    fn the_gsd_check_triggers_on_what_the_binary_is_built_from_and_on_gsd() {
        for path in [
            "gsd/core/src/lib.rs",
            "crates/runtime/extension-sdk/src/lib.rs",
            "crates/leaf/protocol-types/src/calls.rs",
            "crates/pipeline/formatter/src/lib.rs",
            "crates/session/src/lib.rs",
            "crates/runtime/component/src/lib.rs",
            "crates/app/ops/src/lib.rs",
            "crates/surfaces/cli/src/main.rs",
            "Cargo.toml",
            ".cargo/config.toml",
            "extensions/checks/wasm/specforge_ext_checks.wasm",
            "extensions/code/core/wasm/x.wasm",
            "evaluation/gsd-ab/tasks.json",
            "evaluation/gsd-ab/seed.py",
            "gate/src/gsd.rs",
            "gate/src/steps.rs",
            ".github/workflows/ci.yml",
        ] {
            assert_eq!(selection(&[path]), Selection::Everything, "{path}");
        }
        assert_eq!(selection(&["docs/guide.md"]), Selection::Skip);
        assert_eq!(selection(&["gate/src/x2.rs"]), Selection::Skip);
        assert_eq!(selection(&[".github/workflows/perf.yml"]), Selection::Skip);
        assert_eq!(selection(&["evaluation/tasks.json"]), Selection::Skip);
        assert_eq!(
            selection(&["extensions/checks/src/lib.rs"]),
            Selection::Skip,
            "a builtin's sources are the builtins check's"
        );
    }

    fn args(args: &[&str]) -> Vec<String> {
        args.iter().map(|arg| arg.to_string()).collect()
    }

    /// No part, or an empty one as CI exports for a matrix entry that names none, runs every step and every test.
    #[test]
    fn no_gsd_part_runs_every_step() {
        let everything = Steps {
            lint: true,
            cli: true,
            nextest: Vec::new(),
            report: "junit-gsd".to_string(),
        };
        assert_eq!(steps(None, None), Ok(everything));
        assert_eq!(
            steps(Some(""), Some("")),
            steps(None, None),
            "empty is none"
        );
    }

    /// `native` lints and runs every test binary but the `cli` ones, which alone read the source-built `specforge`
    /// and `@gsd/security`: no wasm, no `specforge`, no variable for them.
    #[test]
    fn the_native_gsd_part_lints_and_runs_all_but_the_cli_binaries() {
        let native = Steps {
            lint: true,
            cli: false,
            nextest: args(&["-E", "not binary(=cli)"]),
            report: "junit-gsd-native".to_string(),
        };
        assert_eq!(steps(Some("native"), None), Ok(native));
    }

    /// `cli` builds the wasm and `specforge` and runs only the `cli` binaries, in the partition given.
    #[test]
    fn the_cli_gsd_part_builds_specforge_and_runs_the_cli_binaries_of_its_partition() {
        let cli = |nextest: &[&str], report: &str| Steps {
            lint: false,
            cli: true,
            nextest: args(nextest),
            report: report.to_string(),
        };
        assert_eq!(
            steps(Some("cli"), None),
            Ok(cli(&["-E", "binary(=cli)"], "junit-gsd-cli"))
        );
        assert_eq!(steps(Some("cli"), Some("")), steps(Some("cli"), None));
        assert_eq!(
            steps(Some("cli"), Some("2/2")),
            Ok(cli(
                &["-E", "binary(=cli)", "--partition", "count:2/2"],
                "junit-gsd-cli-2"
            ))
        );
    }

    /// A partition is the cli binaries': on the whole check or `native` it would run a share of the suite and pass on
    /// the rest unrun, so it is an error naming the part; an empty one, as CI exports, is none.
    #[test]
    fn a_partition_outside_the_cli_gsd_part_is_an_error_naming_the_part() {
        for (part, named) in [
            (None, "the whole check"),
            (Some(""), "the whole check"),
            (Some("native"), "`native`"),
        ] {
            let refused = steps(part, Some("1/4")).unwrap_err();
            assert!(
                refused.contains("GATE_TEST_PARTITION `1/4`")
                    && refused.contains(named)
                    && refused.contains("`cli`"),
                "{part:?}: {refused}"
            );
        }
        assert!(steps(Some("native"), Some("")).is_ok());
    }

    /// Each part writes its report where CI uploads it from, the artifacts `dogfood` requires once any part's is there
    /// (`GSD_PARTS`); the whole check keeps `junit-gsd`, so a local part run is never read as the whole gsd set.
    #[test]
    fn each_gsd_part_writes_its_report_under_its_own_directory() {
        let report = |part, partition| steps(part, partition).unwrap().report;
        assert_eq!(report(None, None), crate::dogfood::GSD);
        assert_eq!(
            [
                report(Some("native"), None),
                report(Some("cli"), Some("1/3")),
                report(Some("cli"), Some("2/3")),
                report(Some("cli"), Some("3/3")),
            ],
            crate::dogfood::GSD_PARTS
        );
        assert_eq!(report(Some("cli"), None), "junit-gsd-cli");
    }

    /// A part the check does not know is an error naming the parts it knows, never a run of no test.
    #[test]
    fn an_unknown_gsd_part_is_an_error_naming_the_parts() {
        let refused = steps(Some("wasm"), None).unwrap_err();
        assert!(
            refused.contains("GATE_GSD_PART `wasm`")
                && refused.contains("`native`")
                && refused.contains("`cli`"),
            "{refused}"
        );
    }
}
