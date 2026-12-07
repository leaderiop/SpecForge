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
fn the_control_passes_only_on_the_one_planted_pair() {
    let planted = count_of(&[("README.md", b"@specforge/software\n")]);
    assert_eq!(
        control_verdict("name form", &planted),
        Ok("negative control passed: name form".into())
    );
    for (case, files) in [
        ("no pair", vec![("README.md", &b"nothing\n"[..])]),
        (
            "two pairs",
            vec![("README.md", &b"@specforge/software @specforge/formal\n"[..])],
        ),
        (
            "another file",
            vec![("NOTES.md", &b"@specforge/software\n"[..])],
        ),
    ] {
        let err = control_verdict("name form", &count_of(&files)).unwrap_err();
        assert!(
            err.starts_with("negative control failed: name form: the copy holds X3 = "),
            "{case}: {err}"
        );
    }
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
        ("CHANGELOG.md", "**/CHANGELOG*"),
        ("a/b/CHANGELOG.txt", "**/CHANGELOG*"),
        ("evaluation/gsd-ab/protocol.md", "evaluation/gsd-ab/**"),
        ("gate/src/x3.rs", "gate/src/x3.rs"),
        ("gate/src/x3/tests.rs", "gate/src/x3/tests.rs"),
    ] {
        assert_eq!(excluded_by(path), Some(pattern), "{path}");
    }
    let near = [
        "docs/adrx/a.md",
        "fixtures/old-spec.md",
        "gate/src/x3/other.rs",
        "spec/researchx/a.spec",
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
            "**/CHANGELOG*",
            "evaluation/gsd-ab/**",
            "gate/src/x3.rs",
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
        let bytes = format!("# the project\n{line}\n");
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
            control_verdict(label, &count),
            Ok(format!("negative control passed: {label}"))
        );
    }
}
