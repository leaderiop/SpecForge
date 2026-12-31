use std::collections::BTreeSet;
use std::path::Path;

use crate::blob_inputs;
use crate::blob_size;
use crate::change_set::{ChangeSet, Pattern};
use crate::crate_map;
use crate::dogfood;
use crate::judge;
use crate::layers;
use crate::repo::Repo;
use crate::run::{Ctx, Mode};
use crate::size_cap;
use crate::steps;

/// The smallest run that reaches a check. Hook < Quick < Full; Bootstrap is the cold-clone job alone.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Reach {
    Hook,
    Quick,
    Full,
    Bootstrap,
}

/// Which changed paths make a hook or quick run run a check. Full, ci and bootstrap runs ignore triggers.
pub enum Trigger {
    /// Every hook or quick run the check is reached by.
    Always,
    /// A changed path matches one of these patterns.
    Paths(&'static [&'static str]),
    /// The check computes what the change set reaches (packages, guests, blobs or files); the text says what.
    Computed(
        &'static str,
        fn(&Repo, &ChangeSet) -> Result<Selection, String>,
    ),
}

/// What a run asks a check to judge.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Selection {
    Skip,
    Everything,
    /// The packages, guests, blobs or files the change set reaches (sorted, deduplicated).
    Only(Vec<String>),
}

pub struct Check {
    /// Unique, kebab-case; the log is `<target>/gate/<name>.log`.
    pub name: &'static str,
    /// One line: what passing proves.
    pub proves: &'static str,
    pub reach: Reach,
    pub trigger: Trigger,
    /// It compiles the workspace: at most one such check runs at a time.
    pub compiles: bool,
    /// Checks that must have passed first; when one failed or did not run, this one is reported `blocked`.
    pub after: &'static [&'static str],
    /// The command or edit that fixes a failure, printed under it.
    pub fix: &'static str,
    pub run: fn(&Ctx, &Selection) -> Result<(), String>,
}

impl Check {
    /// What `mode` asks of this check: `Skip` when the mode does not reach it or (hook, quick) nothing it
    /// watches changed.
    pub fn selection(
        &self,
        mode: Mode,
        repo: &Repo,
        changes: &ChangeSet,
    ) -> Result<Selection, String> {
        if !self.reached_by(mode) {
            return Ok(Selection::Skip);
        }
        if matches!(mode, Mode::Full | Mode::Ci | Mode::Bootstrap) {
            return Ok(Selection::Everything);
        }
        match &self.trigger {
            Trigger::Always => Ok(Selection::Everything),
            Trigger::Paths(patterns) if changes.matching(patterns).is_empty() => {
                Ok(Selection::Skip)
            }
            Trigger::Paths(_) => Ok(Selection::Everything),
            Trigger::Computed(_, select) => select(repo, changes),
        }
    }

    fn reached_by(&self, mode: Mode) -> bool {
        match mode {
            Mode::Hook => self.reach <= Reach::Hook,
            Mode::Quick => self.reach <= Reach::Quick,
            Mode::Full | Mode::Ci => self.reach <= Reach::Full,
            Mode::Bootstrap => self.reach == Reach::Bootstrap,
        }
    }
}

/// Every check, in the order a run starts them.
pub static CHECKS: &[Check] = &[
    Check {
        name: "pending-snapshots",
        proves: "no insta `.snap.new` is staged (hook) or tracked",
        reach: Reach::Hook,
        trigger: Trigger::Always,
        compiles: false,
        after: &[],
        fix: "cargo insta review, then unstage the `.snap.new` files",
        run: steps::pending_snapshots,
    },
    Check {
        name: "rustfmt",
        proves: "the workspace, every guest and extension library, the four fixtures (the bridge component included), each example's extension and the @gsd workspace are rustfmt-clean",
        reach: Reach::Hook,
        trigger: Trigger::Paths(&["**/*.rs"]),
        compiles: false,
        after: &[],
        fix: "cargo fmt --all; a guest, fixture, example extension or gsd/: cargo fmt --manifest-path <its Cargo.toml> (gsd/: --all)",
        run: steps::rustfmt,
    },
    Check {
        name: "spec-format",
        proves: "the .spec files of every project and of the @gsd fixtures are formatted",
        reach: Reach::Hook,
        trigger: Trigger::Computed(
            "a .spec file in a project's spec dir or an @gsd fixture; the formatter, parser or grammar",
            spec_files,
        ),
        compiles: false,
        after: &[],
        fix: "cargo run -q -p specforge-cli -- format <the files it names>",
        run: steps::spec_format,
    },
    Check {
        name: "grammar",
        proves: "the committed tree-sitter artifacts are what grammar.js generates",
        reach: Reach::Hook,
        trigger: Trigger::Paths(&[
            "crates/kernel/tree-sitter/grammar.js",
            "crates/kernel/tree-sitter/src/**",
        ]),
        compiles: false,
        after: &[],
        fix: "cd crates/kernel/tree-sitter && tree-sitter generate, then commit src/parser.c, src/grammar.json, src/node-types.json",
        run: steps::grammar,
    },
    Check {
        name: "zero-entity",
        proves: "the core crates name no entity kind of an extension",
        reach: Reach::Hook,
        trigger: Trigger::Paths(&["crates/**/src/**", "scripts/check-zero-entity-core.sh"]),
        compiles: false,
        after: &[],
        fix: "name the kind through the registry, or mark the line `// zero-entity-core: exempt`",
        run: steps::zero_entity,
    },
    Check {
        name: "layers",
        proves: "no crate has a normal or build dependency on a crate in a higher layer (its folder under crates/) or in none, and the LSP links no package registry client (ADR 0010)",
        reach: Reach::Hook,
        trigger: Trigger::Paths(&["Cargo.toml", "crates/**/Cargo.toml", layers::RULE]),
        compiles: false,
        after: &[],
        fix: "make the dependency point down (move what it uses to a lower layer) and put each crate in crates/<layer>/<name>/; an upward edge an ADR accepts is an ALLOWED entry in gate/src/layers.rs; a crate the LSP must not link is reached through the chain the message names: cut that edge",
        run: steps::layers,
    },
    Check {
        name: size_cap::CHECK,
        proves: "no tracked .rs file is over 800 lines but those gate/baseline.json lists, none past its listed size",
        reach: Reach::Hook,
        trigger: Trigger::Paths(&["**/*.rs", "gate/baseline.json"]),
        compiles: false,
        after: &[],
        fix: "split the file along its sections, or put new code and tests in a new module (a listed file may not grow); one that shrank, moved or went: cargo gate baseline --only file-size",
        run: steps::file_size,
    },
    Check {
        name: blob_size::CHECK,
        proves: concat!(
            "every committed .wasm blob (the staged one, at the hook) is at most ",
            blob_size::cap!(),
            " B, or the allowance `gate/src/blob_size.rs` names for it (ADR 0338 D8, ADR 0366 D3)"
        ),
        reach: Reach::Hook,
        trigger: Trigger::Paths(&["**/*.wasm", "gate/src/blob_size.rs"]),
        compiles: false,
        after: &[],
        fix: "shrink the blob: feature-gate or drop a dependency, or move a family to its own extension; the cap is ADR 0338 D8",
        run: steps::blob_size,
    },
    Check {
        name: "crate-map",
        proves: "ARCHITECTURE.md's layer stack and crates/README.md's crate table are what the members' folders and descriptions say; every member has a description and crate docs",
        reach: Reach::Hook,
        trigger: Trigger::Computed(
            "ARCHITECTURE.md, crates/README.md, the root manifest, or a member's manifest or crate root",
            crate_map_sources,
        ),
        compiles: false,
        after: &[],
        fix: "cargo gate crate-map, then stage ARCHITECTURE.md and crates/README.md; a missing description or crate doc: write it in the crate",
        run: steps::crate_map,
    },
    Check {
        name: "links",
        proves: "every spec-link attribute of the repository's tests names a requirement of the spec and carries no verify text (ADR 0374 D4)",
        reach: Reach::Hook,
        trigger: Trigger::Computed(
            "a .spec file; a test file or one with a spec-link attribute",
            link_sources,
        ),
        compiles: false,
        after: &[],
        fix: "cargo run -q -p xtask --bin check-links names each finding (and <target>/gate/links.log holds them): UNKNOWN (no such entity), KIND (not `requirement = \"<id>\"` of a requirement), VERIFY (drop the verify text); fix the attribute or the spec, then re-stage",
        run: steps::links,
    },
    Check {
        name: "doc-links",
        proves: "every relative link in a tracked Markdown file names a tracked file or directory",
        reach: Reach::Hook,
        trigger: Trigger::Always,
        compiles: false,
        after: &[],
        fix: "point the link at the path the file has now, or remove it; after a move, rg -n '<old path>' finds every link to rewrite",
        run: steps::doc_links,
    },
    Check {
        name: "root-layout",
        proves: "the tracked top-level entries are the root list's (gate/src/root_layout.rs)",
        reach: Reach::Hook,
        trigger: Trigger::Always,
        compiles: false,
        after: &[],
        fix: "shipped material goes in an existing folder, planning and experiments in the planning repository; a new top-level entry joins ROOT with its reason and CONTRIBUTING.md#where-things-are",
        run: steps::root_layout,
    },
    Check {
        name: "x3",
        proves: "no tracked text file outside `x3::EXCLUDED` names one of the seven retired extensions as `@specforge/<name>` or `extensions/<name>` (X3 = 0, ADR 0394 D11), and the same count over the tree plus one planted file, served in memory, reads exactly one pair more (its negative control, as ADR 0393 D8's for X2); the hook reads the staged blobs",
        reach: Reach::Hook,
        trigger: Trigger::Always,
        compiles: false,
        after: &[],
        fix: "<target>/gate/x3.log lists each file:line extension: name what replaced it (the builtin or pack ADR 0394 names) or drop the line; a control failure means the count is broken (gate/src/x3.rs); an exclusion is a reviewed EXCLUDED entry with its reason, never a fix",
        run: steps::x3,
    },
    Check {
        name: "builtins",
        proves: "every committed blob was built from the sources it recorded",
        reach: Reach::Quick,
        trigger: Trigger::Computed("a file some blob's inputs.json records", blobs_fed),
        compiles: false,
        after: &[],
        fix: "cargo run -p xtask --bin revendor (docs/agents/revendor.md)",
        run: steps::builtins,
    },
    Check {
        name: "guests",
        proves: "each guest's tests pass under nextest, each run writing its JUnit report under target/nextest/<profile>/junit-guests/ (ADR 0393 D1), and it is clippy-clean for wasm and native, and each example's extension is clippy-clean for wasm",
        reach: Reach::Quick,
        trigger: Trigger::Paths(&[
            "extensions/**",
            "examples/*/extension/**",
            "crates/**",
            "integrations/rust/**",
            "Cargo.toml",
            ".config/nextest-guests.toml",
        ]),
        compiles: false,
        after: &[],
        fix: "read <target>/gate/guests.log",
        run: crate::guests::run,
    },
    Check {
        name: "gsd",
        proves: "the @gsd workspace is clippy-clean for native and wasm, @gsd/core, @gsd/import and @gsd/security build to wasm32-wasip2, and their unit, declaration and black-box tests pass against the specforge built on the first two (ADR 0395)",
        reach: Reach::Quick,
        trigger: Trigger::Paths(crate::gsd::TRIGGER),
        compiles: true,
        after: &["rustfmt"],
        fix: "read <target>/gate/gsd.log; the last `$` line is the failing command, run it in gsd/",
        run: crate::gsd::run,
    },
    Check {
        name: "audit",
        proves: "no lockfile holds an unsound or yanked dependency",
        reach: Reach::Quick,
        trigger: Trigger::Paths(&["**/Cargo.lock"]),
        compiles: false,
        after: &[],
        fix: "cargo update -p <crate> --manifest-path <the lockfile's manifest>, or bump the dependency",
        run: steps::audit,
    },
    Check {
        name: "build",
        proves: "every workspace test binary and the CLI build",
        reach: Reach::Quick,
        trigger: Trigger::Computed(
            "a workspace member, or a file outside it that a member's tests read; the root manifest, lockfile or nextest config",
            packages,
        ),
        compiles: true,
        after: &[],
        fix: "read <target>/gate/build.log",
        run: steps::build,
    },
    Check {
        name: "tests",
        proves: "the workspace tests pass (quick: the changed crates and their dependents)",
        reach: Reach::Quick,
        trigger: Trigger::Computed(
            "a workspace member, or a file outside it that a member's tests read; the root manifest, lockfile or nextest config",
            packages,
        ),
        compiles: false,
        after: &["build"],
        fix: "read <target>/gate/tests.log",
        run: steps::tests,
    },
    Check {
        name: "clippy",
        proves: "the workspace is clippy-clean with warnings denied",
        reach: Reach::Quick,
        trigger: Trigger::Paths(&[
            "crates/**",
            "integrations/rust/**",
            "xtask/**",
            "gate/**",
            "Cargo.toml",
            "Cargo.lock",
            "clippy.toml",
            "gsd/core/src/hooks/secrets/grammar.rs",
            "gsd/core/src/hooks/secrets/wrappers.rs",
        ]),
        compiles: true,
        after: &[],
        fix: "read <target>/gate/clippy.log",
        run: steps::clippy,
    },
    Check {
        name: "doctests",
        proves: "the doctests of the crates that have one pass",
        reach: Reach::Quick,
        trigger: Trigger::Computed(
            "a workspace member that holds a runnable doctest",
            doctest_packages,
        ),
        compiles: false,
        after: &["build"],
        fix: "read <target>/gate/doctests.log",
        run: steps::doctests,
    },
    Check {
        name: "published-schemas",
        proves: "every project's exports validate against the schema `specforge schema --publish` prints for their format",
        reach: Reach::Quick,
        trigger: Trigger::Paths(&[
            "**/*.spec",
            "**/specforge.json",
            "extensions/**",
            "crates/pipeline/emitter/**",
            "crates/pipeline/graph/**",
            "crates/pipeline/registry/**",
            "crates/app/ops/tests/operations/schema.rs",
        ]),
        compiles: false,
        after: &["build"],
        fix: "read <target>/gate/published-schemas.log; fix the writer, the declaration or the project the violation names, never the test",
        run: steps::published_schemas,
    },
    Check {
        name: "specs",
        proves: "every project, as tracked (collected by @rust/cargo and @rust/source first when it loads them), checks with no error and no warning above the baseline",
        reach: Reach::Quick,
        trigger: Trigger::Paths(&[
            "**/*.spec",
            "**/specforge.json",
            "gate/baseline.json",
            "extensions/**",
            "crates/**/src/**",
            "crates/**/Cargo.toml",
        ]),
        compiles: false,
        after: &[],
        fix: "fix the new errors and warnings; a count that fell: cargo gate baseline --only specs, in the same commit",
        run: steps::specs,
    },
    Check {
        name: "unix-tests",
        proves: "no test of the root project is gated on one unix (`cfg(target_os = \"macos\")`, on it or a module around it): `dogfood`, which runs only on main, would read it as missing on the other (ADR 0393 D5)",
        reach: Reach::Quick,
        trigger: Trigger::Paths(&["**/*.rs"]),
        compiles: false,
        after: &[],
        fix: "<target>/gate/unix-tests.log lists each test with its cfg: let it run on every unix, with `cfg!(target_os = ..)` inside where the outcome differs, or gate it on `unix` or `windows`",
        run: steps::unix_tests,
    },
    Check {
        name: "dogfood",
        proves: "the nextest reports of the root tests, every guest and the @gsd workspace, read through @rust/test, prove at least one requirement and fail none (ADR 0374 D5, ADR 0393 D3); X2 is 100% on SpecForge, taskboard, ledger and vault (ADR 0388, ADR 0393 D8)",
        reach: Reach::Full,
        trigger: Trigger::Always,
        compiles: false,
        after: &dogfood::REPORTERS,
        fix: "<target>/gate/dogfood.log names each failed requirement: specforge anchors <id> --path <target>/gate/dogfood lists the tests that name it; run them (cargo nextest run --workspace --profile gate -E 'test(<name>)', a guest's: CARGO_TARGET_DIR=<target>/ext cargo nextest run --manifest-path extensions/<dir>/Cargo.toml --config-file <target>/gate/nextest-guests/<slug>.toml -E 'test(<name>)') and fix the one that fails; none proven: the tests did not run or named none. The log also holds the X2 lines; a failed X2 collect or export names its project and step (its scratch copy is <target>/gate/x2/<project>); a missing id is an item with a test id and no test fact: run its test so a report holds it, or mark it ignored or cfg-excluded so @rust/test reports it skipped. Then cargo gate full --only tests,guests,gsd,dogfood",
        run: dogfood::run,
    },
    Check {
        name: "builtins-verify",
        proves: "a cold clone rebuilds every committed blob to the vendored bytes",
        reach: Reach::Bootstrap,
        trigger: Trigger::Always,
        compiles: false,
        after: &[],
        fix: "install the pinned rustc gate::blob_inputs::BLOB_RUSTC names (docs/agents/revendor.md), then cargo run -p xtask --bin revendor",
        run: steps::builtins_verify,
    },
];

/// `cargo gate list`: every check, the run it joins, what triggers it and what passing proves.
pub fn render_list() -> String {
    let mut out = String::new();
    out.push_str(&format!(
        "{:<18}{:<11}{}\n",
        "CHECK", "REACH", "TRIGGER (hook, quick)"
    ));
    for check in CHECKS {
        let trigger = match &check.trigger {
            Trigger::Always => "always".to_string(),
            Trigger::Paths(patterns) => patterns.join(", "),
            Trigger::Computed(what, _) => format!("computed: {what}"),
        };
        let reach = format!("{:?}", check.reach).to_lowercase();
        let after = if check.after.is_empty() {
            String::new()
        } else {
            format!(" (after {})", check.after.join(", "))
        };
        let compiles = if check.compiles { " [compiles]" } else { "" };
        out.push_str(&format!(
            "{:<18}{:<11}{trigger}{after}{compiles}\n",
            check.name, reach
        ));
        out.push_str(&format!("{:<29}{}\n", "", check.proves));
    }
    out
}

/// What can change what the crate map shows: its two files, the root manifest (the member list), or a member's
/// manifest (its description) or crate root (its doc).
fn crate_map_sources(repo: &Repo, changes: &ChangeSet) -> Result<Selection, String> {
    let drawn_from = |path: &str| {
        path == crate_map::ARCHITECTURE
            || path == crate_map::CRATES_README
            || path == "Cargo.toml"
            || repo.members.iter().any(|member| {
                crate_map::manifest_of(member) == path
                    || member.roots.iter().any(|root| root == path)
            })
    };
    Ok(if changes.paths().any(drawn_from) {
        Selection::Everything
    } else {
        Selection::Skip
    })
}

/// The `.spec` files a hook or quick run formats: those inside a project's spec directory (the set CI checks), or
/// every project's when the formatter, the parser or the grammar changed.
fn spec_files(repo: &Repo, changes: &ChangeSet) -> Result<Selection, String> {
    // Sources only: a `.spec` fixture under a crate's `tests/` is no project's spec.
    const FORMATTING_CODE: &[&str] = &[
        "crates/pipeline/formatter/src/**",
        "crates/kernel/parser/src/**",
        "crates/kernel/tree-sitter/src/**",
        "crates/kernel/tree-sitter/grammar.js",
    ];
    if !changes.matching(FORMATTING_CODE).is_empty() {
        return Ok(Selection::Everything);
    }
    let dirs = repo.spec_dirs()?;
    let inside = |path: &str| {
        dirs.iter()
            .any(|dir| Pattern(&format!("{dir}/**/*.spec")).matches(path))
    };
    let files: BTreeSet<String> = changes
        .paths()
        .filter(|p| inside(p))
        .map(String::from)
        .collect();
    Ok(only(files))
}

/// A `.spec` file, a Rust file under a `tests/` directory, or a Rust file that holds a spec-link attribute: what can
/// change a test's link to its requirement (ADR 0374 D4).
fn link_sources(repo: &Repo, changes: &ChangeSet) -> Result<Selection, String> {
    let links = changes.paths().any(|path| {
        path.ends_with(".spec")
            || (path.ends_with(".rs")
                && (path.starts_with("tests/")
                    || path.contains("/tests/")
                    || holds_spec_link(&repo.root.join(path))))
    });
    Ok(if links {
        Selection::Everything
    } else {
        Selection::Skip
    })
}

/// The paths the spec-link attribute goes by (the macro's own `registration`).
const SPEC_LINK_PATHS: [&str; 5] = [
    "spec",
    "specforge_test",
    "specforge_test_macros::test",
    "specforge_test::test",
    "specforge::test",
];

/// Whether the file's text has `#[`, then one of [`SPEC_LINK_PATHS`], then `(` (spaces allowed between them).
fn holds_spec_link(file: &Path) -> bool {
    let Ok(text) = std::fs::read_to_string(file) else {
        return false;
    };
    text.match_indices("#[").any(|(at, open)| {
        let rest = text[at + open.len()..].trim_start();
        SPEC_LINK_PATHS.iter().any(|path| {
            rest.strip_prefix(path)
                .is_some_and(|after| after.trim_start().starts_with('('))
        })
    })
}

/// The committed blobs (crate directories) whose recorded inputs hold a changed path (each blob recorded what it was
/// built from).
fn blobs_fed(repo: &Repo, changes: &ChangeSet) -> Result<Selection, String> {
    Ok(only(
        blob_inputs::fed_by(&repo.root, changes)?
            .into_iter()
            .collect(),
    ))
}

/// Paths that tests of a member read and `member_of` does not map to it, each a file or a `<dir>/**` pattern with the
/// members whose tests read it. Most lie outside every member (`gsd/` is a workspace of its own): a change there is no
/// change to any member. The root spec is read by the corpus (`specforge_parser::testing`), the CLI's self-check and
/// format corpus and the published-schema test, the root's project file by the last three; the frozen pre-swap spec,
/// text only since ADR 0394 D3, by the corpus suites and the scopes and guard tests. `xtask`'s `requirement-links`
/// fixture is `xtask`'s, yet the CLI's proof test and the gate's JUnit merge read it too (ADR 0374 D5). The gate's
/// tests read the workflows, whose jobs' timeouts and build-time budgets they hold (ADR 0375 D3). The example projects are read by the CLI's
/// example goldens, format corpus, typed-edit tests and todo-app proof loop (its `junit.xml` too), the parser's,
/// grammar's and LSP's spec corpora, the ops published-schema and format tests, and the component test that lists the
/// examples' extensions; the Rust integration's spec and manifest, beside its member crates, by the same corpora and
/// the published-schema test. The VS Code extension's sample project is checked by the CLI's example tests.
const READ_FROM_OUTSIDE: &[(&str, &[&str])] = &[
    (".github/workflows/**", &["gate"]),
    (
        "examples/**",
        &[
            "specforge-cli",
            "specforge-component",
            "specforge-lsp",
            "specforge-ops",
            "specforge-parser",
            "tree-sitter-specforge",
        ],
    ),
    (
        "fixtures/old-spec/**",
        &[
            "specforge-formatter",
            "specforge-lsp",
            "specforge-ops",
            "specforge-parser",
            "specforge-project",
            "tree-sitter-specforge",
        ],
    ),
    // the secret guard's grammar, which the commit fact compiles as its own (`#[path]`)
    ("gsd/core/src/hooks/secrets/grammar.rs", &["specforge-ops"]),
    ("gsd/core/src/hooks/secrets/wrappers.rs", &["specforge-ops"]),
    (
        "gsd/core/tests/golden/kinds.json",
        &["specforge-component", "xtask"],
    ),
    (
        "integrations/rust/spec/**",
        &[
            "specforge-cli",
            "specforge-lsp",
            "specforge-ops",
            "specforge-parser",
            "tree-sitter-specforge",
        ],
    ),
    ("integrations/rust/specforge.json", &["specforge-ops"]),
    (
        "integrations/vscode/test/fixtures/sample-project/**",
        &["specforge-cli"],
    ),
    (
        "spec/**",
        &[
            "specforge-cli",
            "specforge-formatter",
            "specforge-ops",
            "specforge-parser",
            "specforge-project",
        ],
    ),
    ("specforge.json", &["specforge-cli", "specforge-ops"]),
    (
        "xtask/tests/fixtures/requirement-links/**",
        &["gate", "specforge-cli"],
    ),
];

/// The members holding a changed path, and the members that read a changed file outside the workspace
/// ([`READ_FROM_OUTSIDE`]); a change to the root manifest, the lockfile or nextest's config reaches every member.
fn packages(repo: &Repo, changes: &ChangeSet) -> Result<Selection, String> {
    let reached = member_packages(repo, changes)?;
    let readers: BTreeSet<String> = READ_FROM_OUTSIDE
        .iter()
        .filter(|(file, _)| !changes.matching(&[file]).is_empty())
        .flat_map(|(_, members)| members.iter().map(|m| m.to_string()))
        .collect();
    Ok(match reached {
        Selection::Only(names) => only(names.into_iter().chain(readers).collect()),
        Selection::Skip => only(readers),
        Selection::Everything => Selection::Everything,
    })
}

/// The members holding a changed path; a change to the root manifest, the lockfile or nextest's config reaches every
/// member.
fn member_packages(repo: &Repo, changes: &ChangeSet) -> Result<Selection, String> {
    if !changes
        .matching(&["Cargo.toml", "Cargo.lock", ".config/nextest.toml"])
        .is_empty()
    {
        return Ok(Selection::Everything);
    }
    let names: BTreeSet<String> = changes
        .paths()
        .filter_map(|p| repo.member_of(p))
        .map(|m| m.name.clone())
        .collect();
    Ok(only(names))
}

/// `member_packages`, narrowed to the members whose sources hold a runnable doctest.
fn doctest_packages(repo: &Repo, changes: &ChangeSet) -> Result<Selection, String> {
    let reached = member_packages(repo, changes)?;
    let Selection::Only(names) = reached else {
        return Ok(reached);
    };
    let with_doctest: BTreeSet<String> = names
        .into_iter()
        .filter(|name| {
            repo.members
                .iter()
                .any(|m| &m.name == name && member_has_doctest(repo, &m.dir))
        })
        .collect();
    Ok(only(with_doctest))
}

/// Every member whose sources hold a runnable doctest.
pub(crate) fn doctest_members(repo: &Repo) -> Vec<String> {
    repo.members
        .iter()
        .filter(|m| member_has_doctest(repo, &m.dir))
        .map(|m| m.name.clone())
        .collect()
}

/// Whether the crate at `dir` (from the repository root) holds a runnable doctest in its `src/`.
pub(crate) fn member_has_doctest(repo: &Repo, dir: &str) -> bool {
    let mut sources = Vec::new();
    collect_rust_sources(&repo.root.join(dir).join("src"), &mut sources);
    judge::has_runnable_doctest(
        &sources.iter().map(String::as_str).collect::<Vec<_>>(),
        host_triple(),
    )
}

/// The target triple of the host the doctests run on, as `rustc -vV` names it (`$RUSTC` when set): rustdoc leaves a
/// block an `ignore-<target>` names untested where the triple holds `<target>`. `None` when rustc cannot say; the
/// judge then counts such a block as run.
fn host_triple() -> Option<&'static str> {
    static HOST: std::sync::OnceLock<Option<String>> = std::sync::OnceLock::new();
    HOST.get_or_init(|| {
        let rustc = std::env::var_os("RUSTC").unwrap_or_else(|| "rustc".into());
        let out = std::process::Command::new(rustc).arg("-vV").output().ok()?;
        String::from_utf8(out.stdout)
            .ok()?
            .lines()
            .find_map(|line| line.strip_prefix("host: ").map(str::to_string))
    })
    .as_deref()
}

fn collect_rust_sources(dir: &Path, out: &mut Vec<String>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_rust_sources(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.extend(std::fs::read_to_string(&path));
        }
    }
}

fn only(set: BTreeSet<String>) -> Selection {
    if set.is_empty() {
        Selection::Skip
    } else {
        Selection::Only(set.into_iter().collect())
    }
}

#[cfg(test)]
mod tests;
