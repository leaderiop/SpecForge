#![allow(
    clippy::unwrap_used,
    reason = "a test's unwrap is its assertion: a None or an Err fails the test"
)]

use super::*;

/// [`count`] over a literal tree of (path, bytes).
fn count_of(files: &[(&str, &[u8])]) -> Count {
    let tracked: Vec<String> = files.iter().map(|(path, _)| path.to_string()).collect();
    count(&tracked, |path| {
        files
            .iter()
            .find(|(p, _)| *p == path)
            .map(|(_, bytes)| bytes.to_vec())
    })
}

fn removed_by(count: &Count, pattern: &str) -> usize {
    count
        .excluded
        .iter()
        .find(|(p, _)| *p == pattern)
        .map_or(usize::MAX, |(_, files)| *files)
}

#[test]
fn a_name_form_hit_names_its_file_line_and_extension() {
    assert_eq!(
        hits_in("a.md", b"use @specforge/software here\n"),
        vec![Hit {
            file: "a.md".into(),
            line: 1,
            extension: "software",
            form: Form::Name,
        }]
    );
}

#[test]
fn an_excluded_file_counts_for_its_entry_never_for_x3() {
    let count = count_of(&[
        ("README.md", b"@specforge/product\n"),
        ("docs/adr/0001-x.md", b"@specforge/product\n"),
    ]);
    assert_eq!(count.pairs(), vec![("README.md", "product")]);
    assert_eq!(removed_by(&count, "docs/adr/**"), 1);
}

#[test]
fn the_verdict_passes_at_zero_and_names_each_pair_otherwise() {
    assert_eq!(verdict(&count_of(&[("README.md", b"nothing\n")])), Ok(()));
    let err = verdict(&count_of(&[("README.md", b"@specforge/product\n")])).unwrap_err();
    assert!(err.contains("README.md (product)"), "{err}");
}

#[test]
fn the_control_passes_only_on_the_real_pairs_plus_the_planted_one() {
    let real = count_of(&[("a.md", b"@specforge/formal\n")]);
    let planted = count_of(&[
        ("a.md", b"@specforge/formal\n"),
        (CONTROL_FILE, b"@specforge/software\n"),
    ]);
    assert_eq!(
        control_verdict("name form", &planted, &real),
        Ok("negative control passed: name form".into())
    );
    for (case, files) in [
        ("no plant", vec![("a.md", &b"@specforge/formal\n"[..])]),
        (
            "a real pair lost",
            vec![(CONTROL_FILE, &b"@specforge/software\n"[..])],
        ),
        (
            "a pair more",
            vec![
                ("a.md", &b"@specforge/formal\n"[..]),
                (
                    CONTROL_FILE,
                    &b"@specforge/software @specforge/product\n"[..],
                ),
            ],
        ),
    ] {
        let err = control_verdict("name form", &count_of(&files), &real).unwrap_err();
        assert!(
            err.starts_with("negative control failed: name form: the planted tree reads X3 = "),
            "{case}: {err}"
        );
    }
}

/// `read` over a literal tree of (path, bytes).
fn reader<'a>(files: &'a [(&'a str, &'a [u8])]) -> impl Fn(&str) -> Option<Vec<u8>> + 'a {
    move |path| {
        files
            .iter()
            .find(|(p, _)| *p == path)
            .map(|(_, bytes)| bytes.to_vec())
    }
}

fn paths(files: &[(&str, &[u8])]) -> Vec<String> {
    files.iter().map(|(path, _)| path.to_string()).collect()
}

#[test]
fn a_real_hit_is_reported_first_and_the_control_still_passes_each_plant() {
    let files: &[(&str, &[u8])] = &[
        ("README.md", b"# the project\n"),
        ("notes.md", b"one\nsee extensions/formal/\n"),
    ];
    let (log, result) = judge(&paths(files), reader(files));
    assert_eq!(result, Err("X3 = 1: notes.md (formal)".into()));
    assert_eq!(
        log[0],
        "X3 = 1 (1 files; name form 0 pairs, path form adds 1)"
    );
    assert_eq!(log[1], "notes.md:2 formal");
    let passed: Vec<&str> = log
        .iter()
        .filter_map(|line| line.strip_prefix("negative control passed: "))
        .collect();
    assert_eq!(passed, ["name form", "path form", "both forms on one line"]);
}

#[test]
fn a_clean_tree_passes_with_one_control_line_per_plant() {
    let files: &[(&str, &[u8])] = &[("README.md", b"# the project")];
    let (log, result) = judge(&paths(files), reader(files));
    assert_eq!(result, Ok(()));
    assert_eq!(
        log[0],
        "X3 = 0 (0 files; name form 0 pairs, path form adds 0)"
    );
    assert_eq!(
        log.iter()
            .filter(|line| line.starts_with("negative control passed: "))
            .count(),
        3
    );
}

#[test]
fn a_count_that_misses_a_form_fails_that_plant() {
    // The control's verdict for each plant, against a count that drops every path-form hit.
    let real = count_of(&[]);
    for (form, plant) in plants() {
        let bytes = format!("{plant}\n");
        let mut planted = count_of(&[(CONTROL_FILE, bytes.as_bytes())]);
        planted.hits.retain(|hit| hit.form == Form::Name);
        let verdict = control_verdict(form, &planted, &real);
        assert_eq!(verdict.is_ok(), form != "path form", "{form}: {verdict:?}");
    }
}

#[test]
fn a_tracked_control_file_is_a_clear_error() {
    let files: &[(&str, &[u8])] = &[(CONTROL_FILE, b"nothing\n")];
    let outcome = control(&paths(files), reader(files), &count_of(files));
    assert_eq!(outcome.len(), 1);
    let err = outcome[0].as_ref().unwrap_err();
    assert!(err.contains(&format!("{CONTROL_FILE} is tracked")), "{err}");
}

/// The (extension, form) of each hit of `bytes` in `a.md`.
fn found(bytes: &[u8]) -> Vec<(&'static str, Form)> {
    hits_in("a.md", bytes)
        .into_iter()
        .map(|hit| (hit.extension, hit.form))
        .collect()
}

#[test]
fn each_form_of_a_retired_name_is_a_hit() {
    assert_eq!(
        found(b"\"@specforge/governance\"\n"),
        vec![("governance", Form::Name)]
    );
    assert_eq!(
        found(b"see extensions/formal/src\n"),
        vec![("formal", Form::Path)]
    );
}

#[test]
fn a_surviving_or_longer_name_is_no_hit() {
    for text in [
        &b"@specforge/checks\n"[..],
        b"@specforge/software-x\n",
        b"extensions/testing_x\n",
        b"extensions/javascript/vitest\n",
    ] {
        assert_eq!(found(text), vec![], "{}", String::from_utf8_lossy(text));
    }
}

#[test]
fn a_name_at_the_line_end_or_before_a_carriage_return_is_a_hit() {
    assert_eq!(
        found(b"loads @specforge/vitest"),
        vec![("vitest", Form::Name)]
    );
    assert_eq!(
        found(b"@specforge/vitest\r\nnext\r\n"),
        vec![("vitest", Form::Name)]
    );
    let hits = hits_in("a.md", b"first\r\nextensions/cargo-test\r\n");
    assert_eq!(
        (hits.len(), hits[0].line, hits[0].extension, hits[0].form),
        (1, 2, "cargo-test", Form::Path)
    );
}

#[test]
fn each_occurrence_is_judged_on_its_own() {
    let count = count_of(&[("a.md", b"@specforge/software@specforge/product\n")]);
    assert_eq!(
        count.pairs(),
        vec![("a.md", "product"), ("a.md", "software")]
    );
}

#[test]
fn two_extensions_are_two_pairs_and_both_forms_of_one_are_one() {
    let two = count_of(&[("a.md", b"@specforge/software and @specforge/formal\n")]);
    assert_eq!(two.pairs(), vec![("a.md", "formal"), ("a.md", "software")]);
    let both = count_of(&[("a.md", b"@specforge/vitest\nextensions/vitest/\n")]);
    assert_eq!(both.pairs(), vec![("a.md", "vitest")]);
    assert_eq!(
        lines(&both)[0],
        "X3 = 1 (1 files; name form 1 pairs, path form adds 0)"
    );
    let path = count_of(&[("a.md", b"extensions/cargo-test\n")]);
    assert_eq!(
        lines(&path)[0],
        "X3 = 1 (1 files; name form 0 pairs, path form adds 1)"
    );
}

#[test]
fn a_nul_in_the_first_8000_bytes_skips_the_file() {
    let with_nul_at = |at: usize| {
        let mut bytes = vec![b' '; BINARY_PROBE + 10];
        bytes[at] = 0;
        bytes.extend_from_slice(b"\n@specforge/formal\n");
        bytes
    };
    assert_eq!(found(&with_nul_at(BINARY_PROBE - 1)), vec![]);
    assert_eq!(
        found(&with_nul_at(BINARY_PROBE)),
        vec![("formal", Form::Name)]
    );
}

#[test]
fn each_exclusion_removes_its_paths_and_no_near_path() {
    for (path, pattern) in [
        ("docs/adr/0001-x.md", "docs/adr/**"),
        ("docs/research/a.md", "docs/research/**"),
        ("spec/research/a.spec", "spec/research/**"),
        ("fixtures/old-spec/a/b.spec", "fixtures/old-spec/**"),
        ("CHANGELOG.md", "**/CHANGELOG*/**"),
        ("a/b/CHANGELOG.txt", "**/CHANGELOG*/**"),
        ("a/CHANGELOG.d/x.md", "**/CHANGELOG*/**"),
        ("evaluation/gsd-ab/protocol.md", "evaluation/gsd-ab/**"),
        ("gate/src/x3/tests.rs", "gate/src/x3/tests.rs"),
    ] {
        assert_eq!(excluded_by(path), Some(pattern), "{path}");
    }
    // A near path of each entry, and the check's own source, which spells no old name and is not excluded.
    let near = [
        "docs/adrx/a.md",
        "docs/researchx/a.md",
        "spec/researchx/a.spec",
        "fixtures/old-spec.md",
        "xCHANGELOG.md",
        "a/xCHANGELOG.md",
        "evaluation/gsd-abx/a.md",
        "gate/src/x3/tests.rsx",
        "gate/src/x3/other.rs",
        "gate/src/x3.rs",
    ];
    let files: Vec<(&str, &[u8])> = near
        .iter()
        .map(|path| (*path, &b"@specforge/testing\n"[..]))
        .collect();
    let count = count_of(&files);
    let mut want: Vec<(&str, &str)> = near.iter().map(|path| (*path, "testing")).collect();
    want.sort_unstable();
    assert_eq!(count.pairs(), want);
    assert!(count.excluded.iter().all(|(_, files)| *files == 0));
}

#[test]
fn the_exclusion_list_is_pinned() {
    let patterns: Vec<&str> = EXCLUDED.iter().map(|(pattern, _)| *pattern).collect();
    assert_eq!(
        patterns,
        [
            "docs/adr/**",
            "docs/research/**",
            "spec/research/**",
            "fixtures/old-spec/**",
            "**/CHANGELOG*/**",
            "evaluation/gsd-ab/**",
            "gate/src/x3/tests.rs",
        ]
    );
    assert!(EXCLUDED.iter().all(|(_, reason)| !reason.is_empty()));
    assert_eq!(excluded_by(CONTROL_FILE), None);
}

#[test]
fn the_retired_list_is_the_seven_of_adr_0394() {
    assert_eq!(
        RETIRED,
        [
            "software",
            "governance",
            "formal",
            "product",
            "testing",
            "cargo-test",
            "vitest",
        ]
    );
}

#[test]
fn the_log_names_the_count_each_hit_and_what_each_exclusion_removes() {
    let count = count_of(&[
        ("a.md", b"@specforge/software\n@specforge/formal\n"),
        ("b.md", b"x extensions/product/\n"),
        ("docs/adr/0001-x.md", b"@specforge/product\n"),
        ("spec/research/a.spec", b"extensions/vitest\n"),
        ("spec/research/b.spec", b"@specforge/vitest\n"),
    ]);
    let mut want = vec![
        "X3 = 3 (2 files; name form 2 pairs, path form adds 1)".to_string(),
        "a.md:1 software".into(),
        "a.md:2 formal".into(),
        "b.md:1 product".into(),
    ];
    for (pattern, reason) in EXCLUDED {
        let files = match *pattern {
            "docs/adr/**" => 1,
            "spec/research/**" => 2,
            _ => 0,
        };
        want.push(format!(
            "excluded {pattern}: {files} file(s) with a hit ({reason})"
        ));
    }
    assert_eq!(lines(&count), want);
}

#[test]
fn the_verdict_names_ten_pairs_and_how_many_more() {
    let names: Vec<String> = (0..12).map(|n| format!("f{n:02}.md")).collect();
    let files: Vec<(&str, &[u8])> = names
        .iter()
        .map(|name| (name.as_str(), &b"@specforge/software\n"[..]))
        .collect();
    let named: Vec<String> = names[..PAIRS_NAMED]
        .iter()
        .map(|name| format!("{name} (software)"))
        .collect();
    assert_eq!(
        verdict(&count_of(&files)),
        Err(format!(
            "X3 = 12: {}, and 2 more (the log lists all)",
            named.join(", ")
        ))
    );
}

#[test]
fn each_plant_is_one_pair_in_the_control_file() {
    let plants = plants();
    let labels: Vec<&str> = plants.iter().map(|(label, _)| *label).collect();
    assert_eq!(labels, ["name form", "path form", "both forms on one line"]);
    for (label, line) in &plants {
        let bytes = format!("{line}\n");
        let count = count_of(&[(CONTROL_FILE, bytes.as_bytes())]);
        assert_eq!(count.pairs(), vec![(CONTROL_FILE, RETIRED[0])], "{label}");
        let forms: BTreeSet<Form> = count.hits.iter().map(|hit| hit.form).collect();
        let want = match *label {
            "name form" => BTreeSet::from([Form::Name]),
            "path form" => BTreeSet::from([Form::Path]),
            _ => BTreeSet::from([Form::Name, Form::Path]),
        };
        assert_eq!(forms, want, "{label}");
        let p = usize::from(forms.contains(&Form::Name));
        assert_eq!(
            lines(&count)[0],
            format!(
                "X3 = 1 (1 files; name form {p} pairs, path form adds {})",
                1 - p
            ),
            "{label}"
        );
        assert_eq!(
            control_verdict(label, &count, &count_of(&[])),
            Ok(format!("negative control passed: {label}"))
        );
    }
}

// The row's run function (`steps::x3`) over a real repository in a temp dir: what it reads in each mode, and that it
// writes nothing but its log.

/// `git <args>` in `root`, with no repository of a caller's environment (a hook's `GIT_DIR` or `GIT_INDEX_FILE`).
fn git_in(root: &std::path::Path, args: &[&str]) {
    let status = std::process::Command::new("git")
        .args(args)
        .current_dir(root)
        .env_remove("GIT_DIR")
        .env_remove("GIT_INDEX_FILE")
        .env_remove("GIT_WORK_TREE")
        .status()
        .unwrap();
    assert!(status.success(), "git {args:?}");
}

/// A repository in a temp dir holding `files`, each written and staged; its target dir is `<root>/target`, unmade.
fn staged_tree(files: &[(&str, &[u8])]) -> (tempfile::TempDir, crate::repo::Repo) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("repo");
    std::fs::create_dir(&root).unwrap();
    git_in(&root, &["init", "-q"]);
    for (path, bytes) in files {
        std::fs::write(root.join(path), bytes).unwrap();
    }
    git_in(&root, &["add", "-A"]);
    let repo = crate::repo::Repo {
        target_dir: root.join("target"),
        members: vec![],
        root,
    };
    (dir, repo)
}

/// `steps::x3` in `mode` over `repo`: its result and its log, the log kept outside the repository.
fn run_row(
    dir: &tempfile::TempDir,
    repo: &crate::repo::Repo,
    mode: crate::run::Mode,
) -> (Result<(), String>, String) {
    let (specforge, changes) = (
        std::sync::OnceLock::new(),
        crate::change_set::ChangeSet::default(),
    );
    let log = dir.path().join("x3.log");
    let mut ctx = crate::run::Ctx::for_tests(repo, &changes, &specforge, &log);
    ctx.mode = mode;
    let result = crate::steps::x3(&ctx, &crate::checks::Selection::Everything);
    (result, std::fs::read_to_string(&log).unwrap())
}

#[test]
fn the_row_reports_a_real_hit_by_file_and_line_and_writes_nothing_but_its_log() {
    use crate::run::Mode;
    let readme: &[u8] = b"# the project\n";
    let (dir, repo) = staged_tree(&[
        ("README.md", readme),
        ("notes.md", b"one\n@specforge/formal\n"),
    ]);
    for mode in [Mode::Hook, Mode::Quick] {
        let (result, log) = run_row(&dir, &repo, mode);
        assert_eq!(
            result,
            Err("X3 = 1: notes.md (formal)".into()),
            "{mode:?}\n{log}"
        );
        assert!(log.lines().any(|line| line == "notes.md:2 formal"), "{log}");
        for form in ["name form", "path form", "both forms on one line"] {
            let line = format!("negative control passed: {form}");
            assert!(log.lines().any(|l| l == line), "{mode:?}: {line}\n{log}");
        }
    }
    assert!(
        !repo.target_dir.exists(),
        "the row made {}",
        repo.target_dir.display()
    );
    assert_eq!(std::fs::read(repo.root.join("README.md")).unwrap(), readme);
    assert!(!repo.root.join(CONTROL_FILE).exists());
}

#[test]
fn at_hook_reach_the_row_reads_the_staged_bytes_and_elsewhere_the_checkout() {
    use crate::run::Mode;
    let (dir, repo) = staged_tree(&[("a.md", b"clean\n"), ("b.md", b"@specforge/product\n")]);
    // The working tree now says the opposite of the index: a.md gains a hit, b.md loses its own.
    std::fs::write(repo.root.join("a.md"), b"@specforge/vitest\n").unwrap();
    std::fs::write(repo.root.join("b.md"), b"clean\n").unwrap();
    let (hook, log) = run_row(&dir, &repo, Mode::Hook);
    assert_eq!(hook, Err("X3 = 1: b.md (product)".into()), "{log}");
    let (quick, log) = run_row(&dir, &repo, Mode::Quick);
    assert_eq!(quick, Err("X3 = 1: a.md (vitest)".into()), "{log}");
}

#[cfg(unix)]
#[test]
fn a_symlink_is_read_as_its_link_text_and_never_followed() {
    use crate::run::Mode;
    let (dir, repo) = staged_tree(&[("README.md", b"# the project\n")]);
    let outside = dir.path().join("outside.md");
    std::fs::write(&outside, b"@specforge/governance\n").unwrap();
    let links = [
        ("named", std::path::PathBuf::from("extensions/software")),
        ("zero", std::path::PathBuf::from("/dev/zero")),
        ("out", outside),
    ];
    for (link, target) in &links {
        std::os::unix::fs::symlink(target, repo.root.join(link)).unwrap();
    }
    git_in(&repo.root, &["add", "-A"]);
    for mode in [Mode::Hook, Mode::Quick] {
        // A followed `zero` would never return; a followed `out` would count governance.
        let (result, log) = run_row(&dir, &repo, mode);
        assert_eq!(
            result,
            Err("X3 = 1: named (software)".into()),
            "{mode:?}\n{log}"
        );
        assert!(log.lines().any(|line| line == "named:1 software"), "{log}");
    }
}

/// The host's list of the seven (`specforge_common::retired::RETIRED_EXTENSIONS`) names the same extensions, in the
/// same order, under the scope X3 counts: the gate has no host dependency (ADR 0375), so it reads the host file's
/// `name` fields, wherever a line puts them, and its `SCOPE` const.
#[test]
fn the_retired_list_is_the_hosts() {
    let path = specforge_repo_root::repo_root().join("crates/kernel/common/src/retired.rs");
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    const FIELD: &str = "name: \"";
    let names: Vec<&str> = text
        .match_indices(FIELD)
        // A whole field name: `rename: "` is none.
        .filter(|(at, _)| !text[..*at].ends_with(|c: char| c.is_alphanumeric() || c == '_'))
        .filter_map(|(at, _)| text[at + FIELD.len()..].split_once('"'))
        .map(|(name, _)| name)
        .collect();
    assert_eq!(names, RETIRED, "{}", path.display());
    let scope = format!("const SCOPE: &str = \"{NAME_FORM}\";");
    assert!(text.contains(&scope), "{}: no `{scope}`", path.display());
}
