//! Each command that prints a diagnostic's message or help, or text a project wrote (a settings key or value, a
//! provider, an `extensions` entry, a file name), prints it escaped: ESC, U+202E and a line feed in it never reach a
//! terminal raw, and never start a line of their own. `printed_text.rs` holds every CLI source to the one helper.

use std::path::Path;

use specforge_git::testing::Repo;

use crate::support::{Cli, TestProject};

/// ESC, U+202E and a line feed that would forge an `error[...]` line, as JSON writes them.
const FORGED: &str = r"\u001b[31mRED\u202e\nerror[E001]: forged";

/// [`FORGED`] as the escape writes it.
const SHOWN: &str = r"\u{1b}[31mRED\u{202e}\nerror[E001]: forged";

/// `out` holds no raw ESC or U+202E, and no line [`FORGED`] started.
fn clean(what: &str, out: &str) {
    assert!(
        !out.contains('\u{1b}') && !out.contains('\u{202e}'),
        "{what}: {out:?}"
    );
    assert!(
        !out.lines()
            .any(|l| l.trim_start().starts_with("error[E001]")),
        "{what}: {out}"
    );
}

/// A project whose specforge.json is `config`, with one well-formed source.
fn project(config: &str) -> TestProject {
    TestProject::new().raw_config(config).file(
        "spec/hello.spec",
        "spec \"hello\" {\n  version \"0.1.0\"\n}\n",
    )
}

/// stdout and stderr of `args` on `project`.
fn run(project: &TestProject, args: &[&str]) -> String {
    let run = Cli::on(project).run(args);
    format!("{}{}", run.stdout, run.stderr)
}

#[specforge_test_macros::test(requirement = "FEATURE-017")]
fn settings_and_providers_print_a_key_a_value_and_a_provider_escaped() {
    let project = project(&format!(
        r#"{{"name": "s", "spec_root": "spec", "extensions": ["@gsd/core"],
  "settings": {{"@acme/k{FORGED}": {{"a": 1}}, "@gsd/core": {{"zz{FORGED}": 1, "external_job.artifact_dir": "v{FORGED}"}}}},
  "providers": [{{"scheme": "g{FORGED}", "alias": "al{FORGED}", "extension": "@gsd/core"}}]}}"#
    ));
    let settings = run(&project, &["settings"]);
    clean("settings", &settings);
    assert!(
        settings.contains(&format!("'@acme/k{SHOWN}'")),
        "{settings}"
    );
    // The value as JSON writes it (ESC and the line feed escaped by JSON), U+202E escaped by the terminal's escape.
    assert!(
        settings.contains(
            r#"external_job.artifact_dir = "v\u001b[31mRED\u{202e}\nerror[E001]: forged""#
        ),
        "{settings}"
    );
    let providers = run(&project, &["providers"]);
    clean("providers", &providers);
    assert!(
        providers.contains(&format!("al{SHOWN} (extension: @gsd/core)")),
        "{providers}"
    );
    assert!(
        providers.contains(&format!("scheme: g{SHOWN}")),
        "{providers}"
    );
}

#[specforge_test_macros::test(requirement = "FEATURE-017")]
fn doctor_and_extensions_name_an_entry_escaped() {
    let project = project(&format!(
        r#"{{"name": "e", "spec_root": "spec", "extensions": ["@gsd/core", "@acme/x{FORGED}"]}}"#
    ));
    for command in ["doctor", "extensions"] {
        let out = run(&project, &[command]);
        clean(command, &out);
        assert!(out.contains(&format!("@acme/x{SHOWN}")), "{command}: {out}");
    }
}

#[specforge_test_macros::test(requirement = "FEATURE-017")]
fn check_and_doctor_print_no_line_a_key_forges() {
    let project = project(&format!(
        r#"{{"name": "c", "spec_root": "spec", "extensions": ["@gsd/core"],
  "settings": {{"@acme/k{FORGED}": {{"a": 1}}, "@gsd/core": {{"zz{FORGED}": 1}}}}}}"#
    ));
    for command in ["check", "doctor", "migrate"] {
        let out = run(&project, &[command]);
        clean(command, &out);
    }
    let check = run(&project, &["check"]);
    assert!(
        check.contains(&format!("'zz{SHOWN}' is not a setting")),
        "{check}"
    );
}

#[specforge_test_macros::test(requirement = "FEATURE-017")]
fn a_block_setting_s_member_key_forges_no_line_in_any_sink() {
    // A declared block family's written member key reaches E086's help through the form's refusal: every human sink
    // prints it with no raw control character and no line of its own, and JSON carries the same text.
    let project = project(&format!(
        r#"{{"name": "b", "spec_root": "spec", "extensions": ["@gsd/core"],
  "settings": {{"@gsd/core": {{"model_profile_overrides.claude.opus": {{"model": "m", "zz{FORGED}": 1}}}}}}}}"#
    ));
    for command in ["check", "doctor", "settings"] {
        let out = run(&project, &[command]);
        clean(command, &out);
        assert!(out.contains(&format!("'zz{SHOWN}'")), "{command}: {out}");
    }
    let document = Cli::on(&project).document(&["check"]);
    let e086: Vec<&serde_json::Value> = document
        .json
        .as_array()
        .expect("check's JSON is an array")
        .iter()
        .filter(|d| d["code"] == "E086")
        .collect();
    assert!(!e086.is_empty(), "{}", document.json);
    let human = run(&project, &["check"]);
    for d in e086 {
        for field in ["message", "suggestion"] {
            let Some(text) = d[field].as_str() else {
                continue;
            };
            assert!(
                !text.contains(|c: char| c.is_control() || c == '\u{202e}'),
                "{field}: {text:?}"
            );
            assert!(human.contains(text), "{field} {text:?} not in {human}");
        }
    }
}

#[cfg(unix)]
#[specforge_test_macros::test(requirement = "FEATURE-017")]
fn format_names_a_file_escaped() {
    // A file's name is the project's (a cloned repository chooses it): format names the file it left unformatted.
    let project = TestProject::new()
        .raw_config(r#"{"name": "f", "spec_root": "spec"}"#)
        .file(
            "spec/a\u{1b}[31mRED\u{202e}.spec",
            "spec \"hello\" {\n  version \"0.1.0\"\n",
        );
    let out = run(&project, &["format"]);
    clean("format", &out);
    assert!(out.contains(r"spec/a\u{1b}[31mRED\u{202e}.spec: "), "{out}");
    // A file it would change is named by `--check`, and by `--diff` in the diff's header: into a pipe data, through the
    // data door, whose escapes each end a token (`\u{a}`, D-26).
    let project = TestProject::new()
        .raw_config(r#"{"name": "f", "spec_root": "spec"}"#)
        .file(
            "spec/b\u{1b}[31mRED\u{202e}\nerror[E001]: forged.spec",
            "spec   \"hello\" {\n  version \"0.1.0\"\n}\n",
        );
    for args in [&["format", "--check"][..], &["format", "--diff"][..]] {
        let out = run(&project, args);
        clean(&args.join(" "), &out);
        assert!(
            out.contains(r"spec/b\u{1b}[31mRED\u{202e}\u{a}error[E001]: forged.spec"),
            "{out}"
        );
    }
}

#[specforge_test_macros::test(requirement = "FEATURE-142")]
fn diff_notes_an_extension_entry_escaped() {
    let project = TestProject::copy_of(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/parity/depends_cycle"),
    );
    let current = project.read("specforge.json");
    let forged = current.replace(
        "\"@gsd/core\"]",
        &format!("\"@gsd/core\",\"@acme/x{FORGED}\"]"),
    );
    assert_ne!(
        forged, current,
        "the committed manifest holds one more entry"
    );
    project.write("specforge.json", &forged);
    let _repo = Repo::init(project.root());
    _repo.commit_all("a forged entry");
    project.write("specforge.json", &current);
    let out = run(&project, &["diff"]);
    clean("diff", &out);
    assert!(
        out.contains("note (from): the extensions at HEAD differ"),
        "{out}"
    );
    assert!(out.contains(&format!("@acme/x{SHOWN}")), "{out}");
}

#[specforge_test_macros::test(requirement = "FEATURE-017")]
fn the_extension_command_names_a_missing_project_escaped() {
    let project = project(r#"{"name": "x", "spec_root": "spec", "extensions": ["@gsd/core"]}"#);
    let missing = project
        .root()
        .join("gone\u{1b}[31mRED\u{202e}\nerror[E001]: forged");
    let run = Cli::on(&project).bare(&["gsd", "state", "--path", missing.to_str().unwrap()]);
    let out = format!("{}{}", run.stdout, run.stderr);
    clean("gsd state", &out);
    assert!(out.contains(&format!("gone{SHOWN}")), "{out}");
}

#[specforge_test_macros::test(requirement = "FEATURE-028")]
fn a_value_shaped_like_a_credential_is_written_masked_in_every_command() {
    // A known issuer's token under a declared setting that is no secret, and a registry URL's and `$schema`'s user
    // information: `settings` lists the value as `‹masked›`, and no snippet, message or help shows any of them.
    let project = project(
        r#"{"$schema": "https://u:LEAK_SCHEMAPASS@schema.example/s.json", "name": "t", "spec_root": "spec",
  "extensions": ["@gsd/core"],
  "registries": [{"alias": "a", "url": "https://bob:LEAK_REGPASS@reg.example"}],
  "effects": {"http": {"hosts": ["u:LEAK_HOSTPW@h.example", 7]}},
  "settings": {"@gsd/core": {"external_job.artifact_dir": "ghp_LEAKTOKENVALUE0123456789abcdefABCDEF",
    "git.base_branch": "https://bob:LEAKPASS@h.example/x"}}}"#,
    );
    let settings = run(&project, &["settings"]);
    assert!(
        settings.contains(r#"external_job.artifact_dir = "‹masked›""#),
        "{settings}"
    );
    // The listing carries the masked value itself: its JSON writes what the human listing does.
    let json: serde_json::Value = serde_json::from_str(
        &Cli::on(&project)
            .run(&["settings", "--format", "json"])
            .stdout,
    )
    .unwrap();
    let values: Vec<&serde_json::Value> = json["extensions"][0]["settings"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| &row["value"])
        .collect();
    assert!(values.contains(&&serde_json::json!("‹masked›")), "{json}");
    assert!(
        values.contains(&&serde_json::json!("https://‹masked›@h.example/x")),
        "{json}"
    );
    for args in [
        &["settings"][..],
        &["settings", "--format", "json"][..],
        &["settings", "--all", "--format", "json"][..],
        &[
            "settings",
            "set",
            "@gsd/core",
            "git.base_branch",
            "xoxs-1234567890-LEAKSLACK",
            "--dry-run",
        ][..],
        &[
            "settings",
            "set",
            "@gsd/core",
            "git.base_branch",
            "xoxs-1234567890-LEAKSLACK",
            "--dry-run",
            "--format",
            "json",
        ][..],
        &["check"][..],
        &["check", "--format", "json"][..],
        &["doctor"][..],
    ] {
        let out = run(&project, args);
        for leak in [
            "LEAK_SCHEMAPASS",
            "LEAK_REGPASS",
            "LEAK_HOSTPW",
            "LEAKTOKENVALUE",
            "LEAKPASS",
            "LEAKSLACK",
        ] {
            assert!(!out.contains(leak), "{args:?}: {leak} in {out}");
        }
    }
}

/// No line of `out` starts at column 0 with what [`FORGED`] planted.
fn no_forged_line(what: &str, out: &str) {
    assert!(
        !out.contains('\u{1b}') && !out.contains('\u{202e}'),
        "{what}: {out:?}"
    );
    assert!(
        !out.lines().any(|l| l.starts_with("error[E001]")),
        "{what}: {out}"
    );
}

#[specforge_test_macros::test(requirement = "FEATURE-017")]
fn doctor_and_extensions_name_a_file_entry_s_path_escaped() {
    // A component-file entry's source column is the path as specforge.json writes it.
    let project = project(
        r#"{"name": "e", "spec_root": "spec", "extensions": ["@gsd/core", "./a\nerror[E001]: forged path\u202e.wasm", "x=./b\u001b[31m\nerror[E001]: forged.wasm"]}"#,
    );
    for command in ["extensions", "doctor"] {
        let out = run(&project, &[command]);
        no_forged_line(command, &out);
        assert!(out.contains("forged path"), "{command}: {out}");
    }
}

#[specforge_test_macros::test(requirement = "FEATURE-017")]
fn every_line_a_command_writes_holds_what_it_interpolates() {
    // A message the CLI prints through its own line (a refusal naming a path) and one through a renderer: neither
    // writes a raw control character or a line of its own, whatever path or text it interpolates.
    let project = project(r#"{"name": "x", "spec_root": "spec", "extensions": ["@gsd/core"]}"#);
    let missing = "gone\u{1b}[31m\u{202e}\nerror[E001]: forged";
    for args in [["query", missing], ["trace", missing], ["format", missing]] {
        let out = run(&project, &args);
        no_forged_line(&args.join(" "), &out);
    }
}

#[specforge_test_macros::test(requirement = "FEATURE-017")]
fn every_json_document_a_command_writes_into_a_pipe_carries_no_raw_control_or_bidi_character() {
    // A source whose file name holds U+202E and a C1 CSI: each JSON document that names the file carries both as JSON
    // escapes and parses to them, so a reader that shows the document to a person acts on neither.
    let file = "spec/a\u{202e}\u{9b}31m.spec";
    let project = TestProject::new()
        .raw_config(r#"{"name": "j", "spec_root": "spec", "extensions": ["@gsd/core"]}"#)
        .file(
            file,
            "decision D-02 \"Bidi\" {\n  text \"t\"\n  settled true\n  origin project\n}\n",
        );
    for (args, names_the_file) in [
        (&["export"][..], true),
        (&["export", "--format", "context"][..], false),
        (&["export", "--format", "brief"][..], false),
        (&["query", "D-02"][..], true),
        (&["query", "D-02", "--pick", ".nodes[0]"][..], true),
        (&["query", "D-02", "--pick", ".nodes"][..], true),
        (&["query", "D-02", "--pick", "."][..], true),
        (&["export", "--pick", ".nodes[0]"][..], true),
        (&["export", "--pick", "."][..], true),
        (&["query", "D-02", "--format", "brief"][..], false),
        (&["schema"][..], false),
        (&["check", "--format", "json"][..], false),
        (&["outline", "--format", "json"][..], false),
        (&["model", "--format", "json"][..], false),
    ] {
        let out = Cli::on(&project).run(args).stdout;
        assert!(!out.contains(['\u{202e}', '\u{9b}']), "{args:?}: {out:?}");
        let document: serde_json::Value =
            serde_json::from_str(&out).unwrap_or_else(|e| panic!("{args:?}: {e}: {out}"));
        if names_the_file {
            assert!(
                out.contains(r"a\u202e\u009b31m.spec") && document.to_string().contains(file),
                "{args:?}: {out}"
            );
        }
    }
}

#[specforge_test_macros::test(requirement = "FEATURE-017")]
fn a_value_shaped_like_a_credential_is_masked_wherever_the_project_wrote_it() {
    // A token as a settings key, as a root, as an `extensions` entry and as a provider, and a URL whose password
    // holds an `@` as an `extensions` entry: no message (E086, E109, E072, W118), snippet, listing or document
    // repeats any of it, in any format.
    let token = "ghp_LEAKKEYTOKEN0123456789abcdefghijklmn";
    let project = project(&format!(
        r#"{{"name": "t", "spec_root": "spec",
  "extensions": ["@gsd/core", "{token}", "https://u:LEAKURLPW1@LEAKURLPW2@h.example/x"],
  "roots": {{"docs": "{token}"}},
  "providers": [{{"scheme": "gh", "alias": "github", "extension": "{token}"}}],
  "settings": {{"@gsd/core": {{"{token}": "a key shaped like a credential"}}}}}}"#
    ));
    for args in [
        &["check"][..],
        &["check", "--format", "json"][..],
        &["doctor"][..],
        &["doctor", "--format", "json"][..],
        &["settings"][..],
        &["settings", "--format", "json"][..],
        &["extensions"][..],
        &["extensions", "--format", "json"][..],
        &["providers"][..],
        &["providers", "--format", "json"][..],
    ] {
        let out = run(&project, args);
        for leak in ["LEAKKEYTOKEN", "LEAKURLPW1", "LEAKURLPW2"] {
            assert!(!out.contains(leak), "{args:?}: {leak} in {out}");
        }
    }
}

/// What only resembles a credential (an image digest, a package specifier, a coverage id, a mail address, a Rust path,
/// words that start like a Slack or an OpenAI token).
const LOOK_ALIKES: [&str; 7] = [
    "cov:js:@acme/core/src/index.ts::add",
    "docker.io/library/nginx:1.25@sha256:abc",
    "npm:lodash@4.17.21",
    "mailto:bob@example.com",
    "std::vec::Vec@1",
    "xoxo-hugs-and-kisses",
    "sk-learn-pipeline-fraud",
];

#[specforge_test_macros::test(requirement = "FEATURE-017")]
fn what_a_spec_file_wrote_is_masked_where_it_holds_a_credential_and_a_look_alike_is_shown_whole_everywhere()
 {
    // A decision's `origin` (E061 quotes it) holding each look-alike, a real token and a URL with a password: every
    // escape masks (D-25), so the token and the password are `‹masked›` in the message and the snippet alike, whoever wrote
    // them, and each look-alike is whole. Each look-alike is a declared setting's value too: `settings` lists it whole.
    let token = "ghp_SPECTOKEN0123456789abcdefghijklmnopq";
    let url = "https://u:SPECPW1@SPECPW2@h.example/x";
    let origins: Vec<&str> = LOOK_ALIKES.iter().copied().chain([token, url]).collect();
    let decisions: String = origins
        .iter()
        .enumerate()
        .map(|(n, origin)| {
            format!(
                "decision D-{:02} \"D\" {{\n  text \"t\"\n  settled true\n  origin \"{origin}\"\n}}\n",
                n + 10
            )
        })
        .collect();
    let project = TestProject::new()
        .raw_config(format!(
            r#"{{"name": "w", "spec_root": "spec", "extensions": ["@gsd/core"],
  "settings": {{"@gsd/core": {{"git.base_branch": "{}", "external_job.artifact_dir": "{}"}}}}}}"#,
            LOOK_ALIKES[1], LOOK_ALIKES[2]
        ))
        .file("spec/d.spec", &decisions);
    for args in [&["check"][..], &["check", "--format", "json"][..]] {
        let out = run(&project, args);
        for origin in LOOK_ALIKES {
            assert!(
                out.contains(origin),
                "{args:?}: {origin} not whole in {out}"
            );
        }
        for leak in ["SPECTOKEN", "SPECPW1", "SPECPW2"] {
            assert!(!out.contains(leak), "{args:?}: {leak} in {out}");
        }
        assert!(
            out.contains("https://‹masked›@h.example/x"),
            "{args:?}: {out}"
        );
    }
    for args in [&["settings"][..], &["settings", "--format", "json"][..]] {
        let out = run(&project, args);
        for value in &LOOK_ALIKES[1..3] {
            assert!(out.contains(value), "{args:?}: {value} not whole in {out}");
        }
    }
}

#[specforge_test_macros::test(requirement = "FEATURE-017")]
fn a_markdown_export_names_a_file_on_its_one_line() {
    // A file name holding a line feed, ESC and U+202E: the export's location line holds it escaped, into a pipe too,
    // through the data door (`\u{a}`, D-26).
    let project = TestProject::new()
        .raw_config(r#"{"name": "m", "spec_root": "spec", "extensions": ["@gsd/core"]}"#)
        .file(
            "spec/a\nerror[E001]: forged\u{1b}[31m\u{202e}.spec",
            "decision D-03 \"Named\" {\n  text \"t\"\n  settled true\n  origin project\n}\n",
        );
    let out = Cli::on(&project)
        .run(&["export", "--format", "markdown"])
        .stdout;
    clean("export --format markdown", &out);
    assert!(
        out.contains(r"`spec/a\u{a}error[E001]: forged\u{1b}[31m\u{202e}.spec:1`"),
        "{out}"
    );
}
