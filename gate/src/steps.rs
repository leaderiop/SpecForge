//! What each check of the list runs. Every function gets the run's [`Ctx`] and the [`Selection`] the list made.

use std::collections::BTreeMap;
use std::path::Path;

use serde_json::Value;

use crate::baseline::{self, Baseline, FileSizes};
use crate::blob_size;
use crate::checks::{self, Selection};
use crate::doc_links;
use crate::judge;
use crate::layers;
use crate::repo::{Repo, outside_workspace_patterns};
use crate::root_layout;
use crate::run::{CARGO_AUDIT, Ctx, Mode, TREE_SITTER};
use crate::size_cap;
use crate::unix_tests;
use crate::x3;

/// Ok when nothing failed; else every failure, one per line.
pub(crate) fn finish(failures: Vec<String>) -> Result<(), String> {
    if failures.is_empty() {
        Ok(())
    } else {
        Err(failures.join("; "))
    }
}

pub fn pending_snapshots(ctx: &Ctx, _: &Selection) -> Result<(), String> {
    let pending: Vec<String> = if ctx.mode == Mode::Hook {
        ctx.changes
            .matching(&["**/*.snap.new"])
            .into_iter()
            .map(String::from)
            .collect()
    } else {
        let (_, listed) = ctx.capture(ctx.cmd("git").args(["ls-files", "*.snap.new"]))?;
        listed.lines().map(String::from).collect()
    };
    if pending.is_empty() {
        Ok(())
    } else {
        Err(format!("pending insta snapshots: {}", pending.join(" ")))
    }
}

pub fn rustfmt(ctx: &Ctx, _: &Selection) -> Result<(), String> {
    let mut failures = Vec::new();
    if let Err(e) = ctx.sh(ctx.cmd("cargo").args(["fmt", "--all", "--", "--check"])) {
        failures.push(format!("rustfmt would change the workspace ({e})"));
    }
    for manifest in outside_workspace(ctx.repo) {
        // `--all` for `gsd/`: a virtual manifest with several members is "Failed to find targets" without it, and
        // a guest or fixture (a member of no workspace of its own) is refused with it; a parity fixture under
        // `gsd/parity/fixtures/` declares its own workspace, so it takes `--all` too.
        let all: &[&str] = if manifest.starts_with("gsd/") {
            &["--all"]
        } else {
            &[]
        };
        if let Err(e) = ctx.sh(ctx.cmd("cargo").arg("fmt").args(all).args([
            "--manifest-path",
            &manifest,
            "--",
            "--check",
        ])) {
            failures.push(format!("rustfmt would change {manifest} ({e})"));
        }
    }
    finish(failures)
}

pub fn spec_format(ctx: &Ctx, selection: &Selection) -> Result<(), String> {
    let specforge = ctx.specforge()?;
    let targets: Vec<String> = match selection {
        Selection::Only(files) => files.clone(),
        _ => ctx.repo.spec_dirs()?,
    };
    ctx.sh(ctx
        .cmd(specforge)
        .args(["format", "--check"])
        .args(&targets))
}

pub fn grammar(ctx: &Ctx, _: &Selection) -> Result<(), String> {
    ctx.tool(&TREE_SITTER)?;
    let crate_dir = ctx.repo.root.join("crates/kernel/tree-sitter");
    let scratch = ctx.repo.target_dir.join("gate/grammar");
    let _ = std::fs::remove_dir_all(&scratch);
    std::fs::create_dir_all(&scratch).map_err(|e| e.to_string())?;
    ctx.sh(ctx
        .cmd("tree-sitter")
        .current_dir(&crate_dir)
        .arg("generate")
        .arg("-o")
        .arg(&scratch))?;
    let stale: Vec<&str> = ["parser.c", "grammar.json", "node-types.json"]
        .into_iter()
        .filter(|file| {
            std::fs::read(scratch.join(file)).ok()
                != std::fs::read(crate_dir.join("src").join(file)).ok()
        })
        .collect();
    if stale.is_empty() {
        Ok(())
    } else {
        Err(format!(
            "grammar.js generates something else than {}",
            stale.join(", ")
        ))
    }
}

pub fn zero_entity(ctx: &Ctx, _: &Selection) -> Result<(), String> {
    ctx.sh(ctx.cmd("bash").arg("scripts/check-zero-entity-core.sh"))
}

/// The layer rule ([`layers::verdict`]) and the crates ADRs keep apart ([`layers::linked_apart`]) over the members
/// `cargo metadata` listed when the run began: the violations first, then the stack and the edge counts.
pub fn layers(ctx: &Ctx, _: &Selection) -> Result<(), String> {
    let verdict = layers::verdict(&ctx.repo.members, layers::ALLOWED);
    let apart = layers::linked_apart(&ctx.repo.members, layers::APART);
    for line in apart
        .iter()
        .chain(&verdict.violations)
        .chain(&verdict.lines)
    {
        ctx.log(line);
    }
    finish(apart.into_iter().chain(verdict.violations).collect())
}

pub fn links(ctx: &Ctx, _: &Selection) -> Result<(), String> {
    ctx.sh(ctx
        .cmd("cargo")
        .args(["run", "-q", "-p", "xtask", "--bin", "check-links"]))
}

pub fn crate_map(ctx: &Ctx, _: &Selection) -> Result<(), String> {
    let problems = crate::crate_map::judge(ctx.repo);
    for problem in &problems {
        ctx.log(problem);
    }
    let Some(first) = problems.first() else {
        return Ok(());
    };
    Err(if problems.len() == 1 {
        first.clone()
    } else {
        format!("{} problems, the first: {first}", problems.len())
    })
}

pub fn doc_links(ctx: &Ctx, _: &Selection) -> Result<(), String> {
    let tracked = tracked_paths(ctx)?;
    let root = &ctx.repo.root;
    let broken = doc_links::broken(&tracked, |path| {
        std::fs::read_to_string(root.join(path)).ok()
    });
    finish(broken.iter().map(ToString::to_string).collect())
}

pub fn root_layout(ctx: &Ctx, _: &Selection) -> Result<(), String> {
    finish(root_layout::disagreements(
        root_layout::ROOT,
        &tracked_paths(ctx)?,
    ))
}

/// X3 (ADR 0394 D11, ADR 0397): [`x3::judge`] over the tracked files, its lines to the log. At hook reach each file
/// is its staged blob, what the commit holds ([`staged_blobs`]); else the checkout's bytes ([`checkout_bytes`]).
/// Either way a symlink is its link text, never followed, as `git grep` reads it.
pub fn x3(ctx: &Ctx, _: &Selection) -> Result<(), String> {
    let (log, result) = if ctx.mode == Mode::Hook {
        let staged = staged_blobs(ctx)?;
        let tracked: Vec<String> = staged.keys().cloned().collect();
        x3::judge(&tracked, |path| staged.get(path).cloned())
    } else {
        let root = &ctx.repo.root;
        x3::judge(&tracked_paths(ctx)?, |path| {
            checkout_bytes(&root.join(path))
        })
    };
    for line in &log {
        ctx.log(line);
    }
    result
}

/// A checkout file's bytes as `git grep` reads a tracked file: a symlink's link text (never followed, so a link out of
/// the tree or to a device is never opened), a regular file's contents, nothing for anything else (a gitlink's
/// directory, a path gone from the checkout).
pub(crate) fn checkout_bytes(path: &Path) -> Option<Vec<u8>> {
    let meta = std::fs::symlink_metadata(path).ok()?;
    if meta.file_type().is_symlink() {
        return std::fs::read_link(path)
            .ok()
            .map(|target| target.into_os_string().into_encoded_bytes());
    }
    if meta.is_file() {
        std::fs::read(path).ok()
    } else {
        None
    }
}

/// Every stage-0 index entry's blob by path: `git ls-files -s -z` for each entry's mode and id, then one
/// `git cat-file --batch` for their bytes. A gitlink (mode 160000) holds no blob of this repository and is left out; a
/// symlink's blob is its link text already. The index is the one git names (`GIT_INDEX_FILE` in a hook included).
fn staged_blobs(ctx: &Ctx) -> Result<BTreeMap<String, Vec<u8>>, String> {
    let (ok, listed) = ctx.capture(ctx.cmd("git").args(["ls-files", "-s", "-z"]))?;
    if !ok {
        return Err("`git ls-files -s` failed".into());
    }
    let mut entries: Vec<(String, String)> = Vec::new();
    for entry in listed.split('\0').filter(|entry| !entry.is_empty()) {
        // `<mode> <id> <stage>\t<path>`
        let parsed = entry.split_once('\t').and_then(|(meta, path)| {
            let mut meta = meta.split(' ');
            Some((meta.next()?, meta.next()?, meta.next()?, path))
        });
        let Some((mode, id, stage, path)) = parsed else {
            return Err(format!("`git ls-files -s`: unreadable entry {entry:?}"));
        };
        if mode != "160000" && stage == "0" {
            entries.push((path.to_string(), id.to_string()));
        }
    }
    ctx.log(&format!("$ git cat-file --batch ({} blobs)", entries.len()));
    let mut child = ctx
        .cmd("git")
        .args(["cat-file", "--batch"])
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .spawn()
        .map_err(|e| format!("`git cat-file --batch`: {e}"))?;
    let ids: String = entries.iter().map(|(_, id)| format!("{id}\n")).collect();
    let Some(mut stdin) = child.stdin.take() else {
        return Err("`git cat-file --batch`: no stdin".into());
    };
    // A thread feeds the ids while this one drains the blobs, so neither pipe fills and blocks the other.
    let feeder = std::thread::spawn(move || std::io::Write::write_all(&mut stdin, ids.as_bytes()));
    let output = child
        .wait_with_output()
        .map_err(|e| format!("`git cat-file --batch`: {e}"))?;
    let fed = feeder.join();
    if !output.status.success() || !matches!(fed, Ok(Ok(()))) {
        return Err(format!("`git cat-file --batch` {}", output.status));
    }
    // Each reply: `<id> <type> <size>\n<bytes>\n`, or `<id> missing\n`, in the order asked.
    let mut out = &output.stdout[..];
    let mut blobs = BTreeMap::new();
    for (path, id) in entries {
        let unreadable = || format!("`git cat-file --batch`: unreadable reply for {path} ({id})");
        let end = out
            .iter()
            .position(|b| *b == b'\n')
            .ok_or_else(unreadable)?;
        let header = String::from_utf8_lossy(&out[..end]).into_owned();
        out = &out[end + 1..];
        let mut fields = header.split(' ').skip(1);
        let kind = fields.next().ok_or_else(unreadable)?;
        if kind == "missing" {
            continue;
        }
        let size: usize = fields
            .next()
            .and_then(|size| size.parse().ok())
            .ok_or_else(unreadable)?;
        let (bytes, rest) = out.split_at_checked(size).ok_or_else(unreadable)?;
        if kind == "blob" {
            blobs.insert(path.clone(), bytes.to_vec());
        }
        out = rest.strip_prefix(b"\n").ok_or_else(unreadable)?;
    }
    Ok(blobs)
}

/// `git ls-files -z`: every tracked path, repo-relative.
pub(crate) fn tracked_paths(ctx: &Ctx) -> Result<Vec<String>, String> {
    let (ok, listed) = ctx.capture(ctx.cmd("git").args(["ls-files", "-z"]))?;
    if !ok {
        return Err("`git ls-files` failed".into());
    }
    Ok(listed
        .split('\0')
        .filter(|p| !p.is_empty())
        .map(String::from)
        .collect())
}

pub fn builtins(ctx: &Ctx, selection: &Selection) -> Result<(), String> {
    if let Selection::Only(fed) = selection {
        ctx.log(&format!("# fed by this change: {}", fed.join(", ")));
    }
    ctx.sh(ctx.cmd("cargo").args([
        "run",
        "-q",
        "-p",
        "xtask",
        "--bin",
        "build-blobs",
        "--",
        "--check",
    ]))
}

pub fn audit(ctx: &Ctx, _: &Selection) -> Result<(), String> {
    ctx.tool(&CARGO_AUDIT)?;
    let (_, listed) = ctx.capture(ctx.cmd("git").args(["ls-files", "*Cargo.lock"]))?;
    let mut failures = Vec::new();
    for lock in listed.lines() {
        if let Err(e) = ctx.sh(ctx
            .cmd("cargo")
            .args(["audit", "--deny", "unsound", "--deny", "yanked", "-f", lock]))
        {
            failures.push(format!("{lock}: {e}"));
        }
    }
    finish(failures)
}

pub fn build(ctx: &Ctx, _: &Selection) -> Result<(), String> {
    // CI builds once and hands the test runners a nextest archive (`GATE_TEST_ARCHIVE`) instead of a rebuild each.
    if let Ok(archive) = std::env::var("GATE_TEST_ARCHIVE") {
        return ctx.sh(ctx.cmd("cargo").args([
            "nextest",
            "archive",
            "--workspace",
            "--cargo-quiet",
            "--archive-file",
            &archive,
        ]));
    }
    compile_tests(ctx)
}

/// Compile every test of the workspace without running one: the test build `tests` and any check that runs tests
/// later find fresh.
pub(crate) fn compile_tests(ctx: &Ctx) -> Result<(), String> {
    ctx.sh(ctx
        .cmd("cargo")
        .args(["nextest", "run", "--workspace", "--no-run", "--cargo-quiet"]))
}

pub fn tests(ctx: &Ctx, selection: &Selection) -> Result<(), String> {
    let mut cmd = ctx.cmd("cargo");
    cmd.args(["nextest", "run", "--profile", ctx.mode.nextest_profile()]);
    // The archive `build` made, when there is one: its binaries run without compiling. It unpacks over the
    // repository, so the `env!("CARGO_BIN_EXE_…")` paths the tests were compiled with point at its binaries.
    match std::env::var("GATE_TEST_ARCHIVE") {
        Ok(archive) if ctx.repo.root.join(&archive).is_file() => {
            cmd.args(["--archive-file", &archive])
                .arg("--workspace-remap")
                .arg(&ctx.repo.root)
                .arg("--extract-to")
                .arg(&ctx.repo.root)
                .arg("--extract-overwrite");
        }
        _ => {
            cmd.arg("--workspace");
        }
    }
    cmd.args(partition_args(test_partition().as_deref()));
    if let Selection::Only(packages) = selection {
        // Only the changed crates and their dependents run; the workspace is built whole (same features).
        let filter: Vec<String> = packages.iter().map(|p| format!("rdeps(={p})")).collect();
        cmd.args(["-E", &filter.join(" | ")]);
    }
    ctx.sh(&mut cmd)
}

/// `GATE_TEST_PARTITION`, the one read of it that `tests` and `gsd` share: CI spreads a check's tests over several
/// runners with it, `2/4` running nextest's second quarter.
pub(crate) fn test_partition() -> Option<String> {
    std::env::var("GATE_TEST_PARTITION").ok()
}

/// nextest's arguments for the partition `k/n` (`--partition count:k/n`); none for no partition or an empty one: CI
/// exports the variable from every entry of a job's matrix, and an entry that names no partition exports it empty.
pub(crate) fn partition_args(partition: Option<&str>) -> Vec<String> {
    match partition {
        Some(part) if !part.is_empty() => {
            vec!["--partition".to_string(), format!("count:{part}")]
        }
        _ => Vec::new(),
    }
}

/// The exports of this repository, its examples and five fixtures against their published schemas
/// (`schema.rs`, `specforge-ops`'s `published` tests): the one test module whose names carry the claim.
pub fn published_schemas(ctx: &Ctx, _: &Selection) -> Result<(), String> {
    // Full and ci (no `--since`, so no change set) run the whole workspace under `tests`, these two tests included.
    if matches!(ctx.mode, Mode::Full | Mode::Ci) && ctx.changes.is_empty() {
        ctx.log("covered by `tests` in this mode");
        return Ok(());
    }
    ctx.sh(ctx.cmd("cargo").args([
        "nextest",
        "run",
        "-p",
        "specforge-ops",
        "--profile",
        ctx.mode.nextest_profile(),
        "-E",
        "test(/project_check_admits|repository_and_its_example/)",
    ]))
}

pub fn clippy(ctx: &Ctx, _: &Selection) -> Result<(), String> {
    ctx.sh(ctx.cmd("cargo").args([
        "clippy",
        "-q",
        "--workspace",
        "--all-targets",
        "--",
        "-D",
        "warnings",
    ]))
}

pub fn doctests(ctx: &Ctx, selection: &Selection) -> Result<(), String> {
    let packages = match selection {
        Selection::Only(names) => names.clone(),
        _ => checks::doctest_members(ctx.repo),
    };
    if packages.is_empty() {
        return Ok(());
    }
    let mut cmd = ctx.cmd("cargo");
    cmd.args(["test", "-q", "--doc"]);
    for package in &packages {
        cmd.args(["-p", package]);
    }
    ctx.sh(&mut cmd)
}

pub fn file_size(ctx: &Ctx, _: &Selection) -> Result<(), String> {
    let listed = Baseline::read(&ctx.repo.root)?.file_size;
    let verdict = size_cap::verdict(&file_sizes(ctx)?, &listed);
    for line in &verdict.lines {
        ctx.log(line);
    }
    if verdict.problems.is_empty() {
        Ok(())
    } else {
        Err(verdict.problems.join("; "))
    }
}

pub fn blob_size(ctx: &Ctx, _: &Selection) -> Result<(), String> {
    let source = if ctx.mode == Mode::Hook {
        blob_size::Source::Staged
    } else {
        blob_size::Source::Working
    };
    let found = blob_size::measure(&ctx.repo.root, &tracked_paths(ctx)?, source);
    ctx.log(&format!("{} blobs, cap {} B", found.len(), blob_size::CAP));
    finish(blob_size::verdict(&found))
}

pub fn specs(ctx: &Ctx, _: &Selection) -> Result<(), String> {
    let found = project_diagnostics(ctx)?;
    let verdict = judge::spec_verdict(&found, &Baseline::read(&ctx.repo.root)?.specs, false);
    for line in &verdict.lines {
        ctx.log(line);
    }
    if verdict.failed {
        Err(first_problem(&verdict.lines))
    } else {
        Ok(())
    }
}

/// The root project's tests gated on one unix ([`unix_tests::gated`]), read from the facts `@rust/source` collects in a
/// copy of the tracked tree, the facts `dogfood` reads X2 from: each finding is logged, and any fails the check.
pub fn unix_tests(ctx: &Ctx, _: &Selection) -> Result<(), String> {
    let specforge = ctx.specforge()?;
    let tree = ctx.repo.target_dir.join("gate/unix-tests");
    crate::checked_tree::copy_tracked(&ctx.repo.root, &tracked_paths(ctx)?, &tree)?;
    collect_rust(ctx, specforge, ".", &tree)?;
    let out = ctx.answer(ctx.cmd(specforge).args([
        "export",
        "--path",
        &tree.to_string_lossy(),
        "--format",
        "graph",
        "--kinds",
        "item",
    ]))?;
    let export = serde_json::from_str(&out)
        .map_err(|e| format!("`specforge export` printed no JSON ({e})"))?;
    let found = unix_tests::gated(&export)?;
    let lines: Vec<String> = found
        .iter()
        .map(|gated| format!("{}: {} is gated by `{}`", gated.file, gated.id, gated.cfg))
        .collect();
    for line in &lines {
        ctx.log(line);
    }
    match lines.first() {
        None => Ok(()),
        Some(first) => Err(format!(
            "{} test(s) gated on one unix: {first}",
            lines.len()
        )),
    }
}

pub fn builtins_verify(ctx: &Ctx, _: &Selection) -> Result<(), String> {
    ctx.sh(ctx.cmd("cargo").args([
        "run",
        "-q",
        "-p",
        "xtask",
        "--bin",
        "build-blobs",
        "--",
        "--verify",
    ]))
}

/// `cargo gate baseline`: lower the section of `gate/baseline.json` that `only` names (every section when `None`) to
/// what its check finds today; never raises an entry. A moved file carries its `file-size` entry when git sees the
/// move from `since` (`HEAD` when `None`) to the working tree. Writes nothing when a section refuses.
pub fn write_baseline(
    ctx: &Ctx,
    only: Option<&str>,
    since: Option<&str>,
) -> Result<Vec<String>, String> {
    let mut baseline = Baseline::read(&ctx.repo.root)?;
    let (mut lines, mut refused) = (Vec::new(), false);
    if crate::run::named(only, size_cap::CHECK) {
        let renames = renames_since(ctx, since.unwrap_or("HEAD"))?;
        let lowered = size_cap::lower(&file_sizes(ctx)?, &baseline.file_size, &renames);
        lines.extend(lowered.lines);
        match lowered.new_baseline {
            Some(section) => baseline.file_size = section,
            None => refused = true,
        }
    }
    if crate::run::named(only, "specs") {
        let found = project_diagnostics(ctx)?;
        let verdict = judge::spec_verdict(&found, &baseline.specs, true);
        lines.extend(verdict.lines);
        match verdict.new_baseline {
            Some(section) if !verdict.failed => baseline.specs = section,
            _ => refused = true,
        }
    }
    if refused {
        return Err(lines.join("\n"));
    }
    baseline.write(&ctx.repo.root)?;
    lines.push(format!("wrote {}", baseline::PATH));
    Ok(lines)
}

/// Every tracked `.rs` file (`git ls-files`) and its lines in the working tree.
fn file_sizes(ctx: &Ctx) -> Result<FileSizes, String> {
    let (listed, out) = ctx.capture(ctx.cmd("git").args(["ls-files", "-z", "--", "*.rs"]))?;
    if !listed {
        return Err("`git ls-files` failed".into());
    }
    Ok(size_cap::measure(
        &ctx.repo.root,
        out.split('\0').filter(|path| !path.is_empty()),
    ))
}

/// The renames git sees from `since` to the working tree, staged ones included.
fn renames_since(ctx: &Ctx, since: &str) -> Result<Vec<(String, String)>, String> {
    let (ok, out) =
        ctx.capture(
            ctx.cmd("git")
                .args(["diff", "-M", "--name-status", "-z", since, "--"]),
        )?;
    if !ok {
        return Err(format!(
            "`git diff -M {since}` failed: is `{since}` a revision?"
        ));
    }
    Ok(size_cap::renames(&out))
}

fn first_problem(lines: &[String]) -> String {
    lines
        .iter()
        .find(|l| l.starts_with("  "))
        .or(lines.first())
        .map_or_else(String::new, |l| l.trim().to_string())
}

/// `specforge check --path <project> --format json --effects cached` for every project of a copy of the tracked tree
/// ([`crate::checked_tree`]): each one's diagnostics, keyed by the project's root in the repository. The gate never
/// reaches the network (ADR 0337 D7), and no fact store, ledger or journal of this machine is in the copy. A project
/// that loads `@rust/cargo` and `@rust/source` is collected by both in the copy first ([`collect_rust`]), so a
/// reference to a fact is judged as a user's would be (ADR 0374 D6).
fn project_diagnostics(ctx: &Ctx) -> Result<BTreeMap<String, Vec<Value>>, String> {
    let specforge = ctx.specforge()?;
    // The tracked tree alone: a local collect's fact stores, its ledger or an effects journal moves no count.
    let tree = ctx.repo.target_dir.join("gate/specs");
    crate::checked_tree::copy_tracked(&ctx.repo.root, &tracked_paths(ctx)?, &tree)?;
    let mut found = BTreeMap::new();
    for project in ctx.repo.projects()? {
        collect_rust(ctx, specforge, &project.root, &tree.join(&project.root))?;
        let (_, out) = ctx.capture(ctx.cmd(specforge).args([
            "check",
            "--path",
            &tree.join(&project.root).to_string_lossy(),
            "--format",
            "json",
            "--effects",
            "cached",
        ]))?;
        let diagnostics: Value = serde_json::from_str(&out).map_err(|e| {
            format!(
                "{}: `specforge check` printed no JSON ({e}): {out}",
                project.root
            )
        })?;
        let diagnostics = diagnostics
            .as_array()
            .cloned()
            .ok_or_else(|| format!("{}: `specforge check` printed no list", project.root))?;
        found.insert(project.root, diagnostics);
    }
    Ok(found)
}

/// The packs whose collect `specs` runs before a project's check, in order: a project whose manifest loads both.
const RUST_PACKS: [(&str, &str); 2] = [
    ("@rust/cargo", "rust-cargo"),
    ("@rust/source", "rust-source"),
];

/// `specforge collect --path <copy> --runner <runner> --yes --effects online --format json` for each of
/// [`RUST_PACKS`] when the copy's `specforge.json` loads both (they read the project's files; no command runs). A
/// failed collect is an error naming the project, the runner and the reason it printed ([`Ctx::answer`]).
fn collect_rust(ctx: &Ctx, specforge: &Path, project: &str, copy: &Path) -> Result<(), String> {
    let manifest = copy.join("specforge.json");
    let text =
        std::fs::read_to_string(&manifest).map_err(|e| format!("{}: {e}", manifest.display()))?;
    let json: Value =
        serde_json::from_str(&text).map_err(|e| format!("{}: {e}", manifest.display()))?;
    let loads = |name: &str| {
        json["extensions"]
            .as_array()
            .is_some_and(|list| list.iter().any(|e| e == name))
    };
    if !RUST_PACKS.iter().all(|(pack, _)| loads(pack)) {
        return Ok(());
    }
    for (_, runner) in RUST_PACKS {
        ctx.answer(ctx.cmd(specforge).args([
            "collect",
            "--path",
            &copy.to_string_lossy(),
            "--runner",
            runner,
            "--yes",
            "--effects",
            "online",
            "--format",
            "json",
        ]))
        .map_err(|e| format!("{project}: collecting with {runner}: {e}"))?;
    }
    Ok(())
}

/// The manifests outside the workspace (`outside_workspace_patterns`): the guests and extension libraries, the
/// fixtures, the example projects' extensions and the `@gsd` workspace.
pub(crate) fn outside_workspace(repo: &Repo) -> Vec<String> {
    outside_workspace_patterns()
        .iter()
        .flat_map(|pattern| crate::repo::expand(&repo.root, pattern))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::partition_args;

    /// A partition `k/n` is nextest's count partition; an empty one, as CI exports for a matrix entry that names none,
    /// is no partition, never `--partition count:`.
    #[test]
    fn an_empty_test_partition_adds_no_partition() {
        assert_eq!(partition_args(Some("2/4")), ["--partition", "count:2/4"]);
        assert_eq!(partition_args(None), Vec::<String>::new());
        assert_eq!(partition_args(Some("")), Vec::<String>::new());
    }
}
