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
//! repository root (`gsd/.config/nextest.toml`), which the `dogfood` check reads (ADR 0393 D2).

use std::path::PathBuf;
use std::process::Command;

use crate::checks::Selection;
use crate::run::Ctx;

/// What can break the workspace: itself, the root manifest and lockfile (a version bump must reach
/// `gsd/core/Cargo.toml`), the root `.cargo/config.toml` (the `gsd-source` profile the suite's binary is built with),
/// every crate and every other builtin's committed blob: the tests run through the `specforge` binary, which is built
/// from all the crates and embeds those blobs, and the SDK is one of the crates. Another builtin's sources are the
/// `builtins` check's: a source change without a re-vendor fails there, so only its blob triggers. The GSD A/B
/// protocol's files too: the suite seeds its tasks with `seed.py` and runs both scripts' self-tests.
pub const TRIGGER: &[&str] = &[
    "gsd/**",
    "evaluation/gsd-ab/**",
    "crates/**",
    "Cargo.toml",
    "Cargo.lock",
    ".cargo/config.toml",
    "extensions/**/*.wasm",
];

/// Stops at the first failing step: clippy for native and wasm, the release build of the wasm of `@gsd/core`,
/// `@gsd/import` and `@gsd/security` (one cargo call), `specforge` built on the first two
/// ([`Ctx::specforge_from_source`], ADR 0395), then `cargo nextest run` (every test binary at once; `cargo test` runs
/// them one after another) with `SPECFORGE_BIN` set to that binary and `GSD_SECURITY_WASM` to the third, under the
/// run's nextest profile, after emptying its report directory: the run writes
/// `target/nextest/<profile>/junit-gsd/junit.xml` (ADR 0393 D2). Cargo runs in `gsd/`: it reads `.cargo/config.toml`
/// (the SDK patch) from its working directory, not from `--manifest-path`.
pub fn run(ctx: &Ctx, _: &Selection) -> Result<(), String> {
    let cargo = |args: &[&str]| cargo(ctx, args);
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
    let [core, import, security] = build_gsd_wasm(ctx)?;
    let specforge = ctx.specforge_from_source(&core, &import)?;
    let profile = ctx.mode.nextest_profile();
    crate::dogfood::clear_reports(
        &crate::dogfood::report_dir(&ctx.repo.root, profile).join(crate::dogfood::GSD),
    )?;
    ctx.sh(cargo(&[
        "nextest",
        "run",
        "--locked",
        "--no-fail-fast",
        "--profile",
        profile,
    ])
    .env("SPECFORGE_BIN", specforge)
    .env("GSD_SECURITY_WASM", security))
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
        ] {
            assert_eq!(selection(&[path]), Selection::Everything, "{path}");
        }
        assert_eq!(selection(&["docs/guide.md"]), Selection::Skip);
        assert_eq!(selection(&["evaluation/tasks.json"]), Selection::Skip);
        assert_eq!(
            selection(&["extensions/checks/src/lib.rs"]),
            Selection::Skip,
            "a builtin's sources are the builtins check's"
        );
    }
}
