//! No build turns on `source-builtins` but the gate's `gsd` row (ADR 0395): the feature embeds the source-built
//! `@gsd/core` and `@gsd/import`, needs the two source-wasm variables, and must never reach CI's other jobs, a task or a
//! release. A build with every feature turns it on too. Every tracked file is read (`git ls-files`), so a workflow,
//! script, config or manifest added anywhere is watched, not a list of folders.

use std::path::Path;
use std::process::Command;

use specforge_repo_root::repo_root;

/// The every-feature flag and the feature, each built from two halves so this file never matches itself.
const EVERY_FEATURE: &str = concat!("--all", "-features");
const FEATURE: &str = concat!("source", "-builtins");

/// The tracked files whose every-feature flag builds no crate of this repository: the argv the `@rust/deps` pack
/// hands cargo-cyclonedx for a user's project, the pack's declaration fixture, and the parity recording that runs it.
const NOT_OURS: [&str; 3] = [
    "extensions/rust/deps/",
    "crates/runtime/component/tests/declarations/rust_deps/",
    "gsd/parity/record-reports.sh",
];

/// The files that name the feature as a command line turns it on (`<crate>/source-builtins`): the gate's one build,
/// and the harness's how-to that spells that build out for a person.
const BUILDS: [&str; 2] = ["gate/src/run.rs", "gsd/core/tests/cli/harness.rs"];

/// This file: its doc comments name the pattern the guard looks for, so the walk skips it, and only it.
const OWN_SOURCE: &str = "gate/src/ci_workflow/tests/features.rs";

/// Each `path:line` of a file tracked under `root` that is no prose (`.md`) nor `OWN_SOURCE` and turns the feature on: the every-feature
/// flag (but in `NOT_OURS`), a manifest line naming the feature that is not its own declaration (a `default` list, a
/// dependency's `features`), or `<crate>/source-builtins` outside a manifest and `BUILDS`.
fn feature_switches(root: &Path) -> Vec<String> {
    let listed = Command::new("git")
        .arg("-C")
        .arg(root)
        .args(["ls-files", "-z"])
        .output()
        .expect("git runs");
    assert!(
        listed.status.success(),
        "git ls-files in {}",
        root.display()
    );
    let paths = String::from_utf8(listed.stdout).expect("utf-8 paths");
    let mut found = Vec::new();
    for path in paths
        .split('\0')
        .filter(|p| !p.is_empty() && !p.ends_with(".md") && *p != OWN_SOURCE)
    {
        // a file that is no text (a blob, an image) holds no command line
        let Ok(text) = std::fs::read_to_string(root.join(path)) else {
            continue;
        };
        let manifest = path == "Cargo.toml" || path.ends_with("/Cargo.toml");
        for (i, line) in text.lines().enumerate() {
            let words = line.trim_start();
            let every =
                line.contains(EVERY_FEATURE) && !NOT_OURS.iter().any(|p| path.starts_with(p));
            let switched = manifest
                && !words.starts_with('#')
                && line.contains(FEATURE)
                && !words.starts_with(&format!("{FEATURE} ="));
            let qualified =
                !manifest && line.contains(&format!("/{FEATURE}")) && !BUILDS.contains(&path);
            if every || switched || qualified {
                found.push(format!("{path}:{}", i + 1));
            }
        }
    }
    found
}

/// The guard finds each way a planted tree turns the feature on, and none in this repository.
#[test]
fn no_build_turns_on_source_builtins() {
    let planted = tempfile::tempdir().unwrap();
    let root = planted.path();
    let files = [
        (
            "xtask/src/main.rs",
            format!("fn main() {{}}\n// cargo build {EVERY_FEATURE}\n"),
        ),
        (
            "scripts/t.sh",
            format!("cargo test --features specforge-cli/{FEATURE}\n"),
        ),
        (
            "crates/a/Cargo.toml",
            format!("[features]\n# {FEATURE}\n{FEATURE} = []\ndefault = [\"{FEATURE}\"]\n"),
        ),
        (
            "crates/b/Cargo.toml",
            format!("[dependencies]\na = {{ path = \"../a\", features = [\"{FEATURE}\"] }}\n"),
        ),
        (".config/x.toml", format!("args = [\"{EVERY_FEATURE}\"]\n")),
        ("docs/build.md", format!("cargo build {EVERY_FEATURE}\n")),
        (
            "extensions/rust/deps/src/lib.rs",
            format!("// {EVERY_FEATURE}\n"),
        ),
        ("gate/src/run.rs", format!("\"specforge-cli/{FEATURE}\",\n")),
        (
            OWN_SOURCE,
            format!("// cargo build {EVERY_FEATURE} -F a/{FEATURE}\n"),
        ),
        (
            "gate/src/ci_workflow/tests/features.rs.orig",
            format!("// cargo build {EVERY_FEATURE}\n"),
        ),
        (
            "gate/src/ci_workflow/tests/feature.rs",
            format!("// -F a/{FEATURE}\n"),
        ),
        ("untracked.sh", format!("cargo build {EVERY_FEATURE}\n")),
    ];
    for (path, text) in &files {
        let at = root.join(path);
        std::fs::create_dir_all(at.parent().unwrap()).unwrap();
        std::fs::write(at, text).unwrap();
    }
    let git = |args: &[&str]| {
        let status = Command::new("git")
            .arg("-C")
            .arg(root)
            .args(args)
            .status()
            .unwrap();
        assert!(status.success(), "git {args:?}");
    };
    git(&["init", "-q"]);
    let tracked: Vec<&str> = files
        .iter()
        .map(|(p, _)| *p)
        .filter(|p| *p != "untracked.sh")
        .collect();
    git(&[&["add", "--"][..], &tracked].concat());
    assert_eq!(
        feature_switches(root),
        [
            ".config/x.toml:1",
            "crates/a/Cargo.toml:4",
            "crates/b/Cargo.toml:2",
            "gate/src/ci_workflow/tests/feature.rs:1",
            "gate/src/ci_workflow/tests/features.rs.orig:1",
            "scripts/t.sh:1",
            "xtask/src/main.rs:2"
        ]
    );
    assert_eq!(feature_switches(repo_root()), Vec::<String>::new());
}
