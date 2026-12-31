// `specforge export` keeps `.specforge/schema-cache.json`: it compares the
// schema it generates against the cache the previous export wrote, warns
// W053 for each breaking change, and after a successful export replaces the
// cache atomically. `check` and `watch` write no cache.

use crate::support::{Cli, TestProject};
use serde_json::{Value, json};
use specforge_ops::testing::specs;
use specforge_test::prelude::*;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Output;
use std::time::{Duration, Instant};

const GSD_ONLY: &str = r#"{"name":"t","version":"0.1.0","spec_root":"spec","extensions":["@specforge/checks","@gsd/core"]}"#;
const GSD_AND_CODE: &str = r#"{"name":"t","version":"0.1.0","spec_root":"spec","extensions":["@specforge/checks","@gsd/core","@code/core"]}"#;

fn roadmap_project() -> TestProject {
    TestProject::new()
        .raw_config(GSD_ONLY)
        .file("spec/main.spec", specs::ROADMAP)
}

/// The JSON a command printed on stdout.
fn json_stdout(output: &Output) -> Value {
    let stdout = String::from_utf8_lossy(&output.stdout);
    serde_json::from_str(&stdout).unwrap_or_else(|e| panic!("invalid JSON: {e}\noutput: {stdout}"))
}

fn cache_path(dir: &TestProject) -> PathBuf {
    dir.root().join(".specforge").join("schema-cache.json")
}

fn export(dir: &TestProject, args: &[&str]) -> Output {
    let mut argv = vec!["export"];
    argv.extend(args);
    Cli::on(dir).command(&argv).output().unwrap()
}

/// Run a successful `specforge export` and return its stderr.
fn export_ok(dir: &TestProject) -> String {
    let output = export(dir, &[]);
    let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
    assert!(output.status.success(), "export failed: {stderr}");
    stderr
}

fn read_cache(dir: &TestProject) -> Value {
    let text = fs::read_to_string(cache_path(dir))
        .unwrap_or_else(|e| panic!("no schema cache at {}: {e}", cache_path(dir).display()));
    serde_json::from_str(&text).unwrap()
}

fn write_cache(dir: &TestProject, cache: &Value) {
    fs::write(
        cache_path(dir),
        serde_json::to_string_pretty(cache).unwrap(),
    )
    .unwrap();
}

/// The schema `specforge schema` generates for the project.
fn generated_schema(dir: &TestProject) -> Value {
    let output = Cli::on(dir).command(&["schema"]).output().unwrap();
    assert!(output.status.success());
    json_stdout(&output)
}

fn kind_mut<'a>(cache: &'a mut Value, name: &str) -> &'a mut Value {
    cache["schema"]["entity_kinds"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|k| k["name"] == name)
        .unwrap_or_else(|| panic!("no kind {name} in the cache"))
}

fn w053_lines(stderr: &str) -> Vec<&str> {
    stderr
        .lines()
        .filter(|l| l.starts_with("warning[W053]"))
        .collect()
}

/// Export once, let `edit` change the cache the export wrote (standing in
/// for the schema an older extension set produced), export again and
/// return the second export's stderr.
fn export_against_edited_cache(edit: impl FnOnce(&mut Value)) -> String {
    let dir = roadmap_project();
    export_ok(&dir);
    let mut cache = read_cache(&dir);
    edit(&mut cache);
    write_cache(&dir, &cache);
    export_ok(&dir)
}

fn names_in(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

// --- The cache is written by export ---

#[specforge_test(requirement = "FEATURE-048")]
fn first_export_creates_the_schema_cache() {
    let dir = roadmap_project();
    assert!(!cache_path(&dir).exists());

    let stderr = export_ok(&dir);

    let cache = read_cache(&dir);
    // The cache holds the schema the export generated, with its hash.
    assert_eq!(cache["schema"], generated_schema(&dir));
    let hash = cache["content_hash"].as_str().unwrap();
    assert_eq!(hash.len(), 64, "a sha256 hex digest: {hash}");
    // No previous schema: nothing is breaking and nothing is reported.
    assert!(!stderr.contains("W053"), "{stderr}");
    assert!(!stderr.contains("I016"), "{stderr}");
}

#[specforge_test(requirement = "FEATURE-048")]
fn first_export_of_a_project_reports_nothing() {
    // Every kind and edge type is new against no previous schema; none of
    // that is breaking, and a project never exported gets no I016.
    let dir = roadmap_project();
    let stderr = export_ok(&dir);
    assert!(w053_lines(&stderr).is_empty(), "{stderr}");
    assert!(!stderr.contains("I016"), "{stderr}");
}

#[specforge_test(requirement = "FEATURE-048")]
fn export_without_a_cache_emits_no_diagnostic() {
    let dir = roadmap_project();
    let stderr = export_ok(&dir);
    assert_eq!(stderr, "", "a first export writes nothing to stderr");
}

#[test]
fn an_unchanged_schema_reports_nothing_on_the_next_export() {
    let dir = roadmap_project();
    export_ok(&dir);
    let first = fs::read_to_string(cache_path(&dir)).unwrap();

    let stderr = export_ok(&dir);

    assert_eq!(stderr, "", "an unchanged schema reports nothing");
    assert_eq!(fs::read_to_string(cache_path(&dir)).unwrap(), first);
}

#[test]
fn every_export_format_updates_the_cache() {
    for args in [
        &["--format=brief"][..],
        &["--format=context"],
        &["--format=dot"],
        &["--no-schema"],
    ] {
        let dir = roadmap_project();
        let output = export(&dir, args);
        assert!(output.status.success(), "{args:?}");
        assert_eq!(
            read_cache(&dir)["schema"],
            generated_schema(&dir),
            "{args:?} must persist the generated schema"
        );
    }
}

#[test]
fn schema_version_negotiation_does_not_change_the_cached_schema() {
    // --schema-version admits a reader's version and relabels nothing: the
    // embedded schema is the one the cache keeps.
    let dir = roadmap_project();
    let output = export(&dir, &["--schema-version", "1.0.0"]);
    assert!(output.status.success());
    assert_eq!(read_cache(&dir)["schema"], generated_schema(&dir));
    assert_eq!(
        exported_version(&output),
        read_cache(&dir)["schema"]["schema_version"]
    );
}

#[test]
fn a_failed_export_leaves_the_cache_alone() {
    let dir = roadmap_project();
    let output = export(&dir, &["--scope", "no_such_entity"]);
    assert!(!output.status.success());
    assert!(
        !cache_path(&dir).exists(),
        "no cache without a successful export"
    );

    // With a cache from an earlier export, a failed one doesn't replace it.
    export_ok(&dir);
    let mut cache = read_cache(&dir);
    cache["schema"]["entity_kinds"]
        .as_array_mut()
        .unwrap()
        .push(json!({"name": "legacy", "source_extension": "x", "testable": false, "fields": []}));
    write_cache(&dir, &cache);
    let output = export(&dir, &["--scope", "no_such_entity"]);
    assert!(!output.status.success());
    assert_eq!(read_cache(&dir), cache);
}

#[specforge_test(requirement = "FEATURE-048")]
fn export_replaces_the_cache_atomically() {
    let dir = roadmap_project();
    export_ok(&dir);
    let mut stale = read_cache(&dir);
    stale["schema"]["entity_kinds"]
        .as_array_mut()
        .unwrap()
        .push(json!({"name": "legacy", "source_extension": "x", "testable": false, "fields": []}));
    write_cache(&dir, &stale);
    let stale_text = fs::read_to_string(cache_path(&dir)).unwrap();

    // A hard link shares the cache file's inode. Rewriting the file in
    // place would change what the link reads; a rename puts a new inode at
    // the path and leaves the link on the old, complete content.
    let cache_dir = dir.root().join(".specforge");
    let link = cache_dir.join("previous-cache.json");
    fs::hard_link(cache_path(&dir), &link).unwrap();

    export_ok(&dir);

    assert_eq!(fs::read_to_string(&link).unwrap(), stale_text);
    assert_eq!(read_cache(&dir)["schema"], generated_schema(&dir));
    // The temp file was renamed away: no leftover beside the cache.
    assert_eq!(
        names_in(&cache_dir),
        vec!["previous-cache.json", "schema-cache.json"]
    );
}

// --- The cache feeds breaking-change detection ---

#[specforge_test(requirement = "FEATURE-048")]
fn removing_an_extension_warns_on_the_next_export() {
    let dir = TestProject::new()
        .raw_config(GSD_AND_CODE)
        .file("spec/main.spec", specs::ROADMAP);
    assert_eq!(export_ok(&dir), "");
    assert_eq!(
        kind_mut(&mut read_cache(&dir), "item")["source_extension"],
        "@code/core"
    );

    // The upgrade drops @code/core: its kinds leave the schema.
    fs::write(dir.root().join("specforge.json"), GSD_ONLY).unwrap();
    let stderr = export_ok(&dir);

    let warnings = w053_lines(&stderr);
    assert!(
        warnings
            .iter()
            .any(|l| l.contains("entity kind `item` was removed")),
        "{stderr}"
    );
    // The export still went out, and the cache now holds the new schema,
    // so the same schema warns no more.
    assert_eq!(read_cache(&dir)["schema"], generated_schema(&dir));
    assert_eq!(export_ok(&dir), "");
}

#[specforge_test(requirement = "FEATURE-048")]
fn the_previous_schema_comes_from_the_cache_file() {
    let stderr =
        export_against_edited_cache(|cache| {
            cache["schema"]["entity_kinds"].as_array_mut().unwrap().push(
            json!({"name": "legacy", "source_extension": "x", "testable": false, "fields": []}),
        );
        });
    assert_eq!(
        w053_lines(&stderr),
        vec![
            "warning[W053]: breaking schema change since the last export: entity kind `legacy` was removed"
        ],
        "{stderr}"
    );
}

#[specforge_test(requirement = "FEATURE-048")]
fn a_removed_kind_warns() {
    let stderr =
        export_against_edited_cache(|cache| {
            cache["schema"]["entity_kinds"].as_array_mut().unwrap().push(
            json!({"name": "legacy", "source_extension": "x", "testable": false, "fields": []}),
        );
        });
    assert!(
        stderr.contains("entity kind `legacy` was removed"),
        "{stderr}"
    );
}

#[specforge_test(requirement = "FEATURE-048")]
fn a_removed_field_warns() {
    let stderr = export_against_edited_cache(|cache| {
        kind_mut(cache, "requirement")["fields"]
            .as_array_mut()
            .unwrap()
            .push(json!({
                "name": "legacy_note",
                "field_type": "string",
                "required": false,
                "source_extension": "@gsd/core"
            }));
    });
    assert_eq!(
        w053_lines(&stderr),
        vec![
            "warning[W053]: breaking schema change since the last export: field `legacy_note` was removed from `requirement`"
        ],
        "{stderr}"
    );
}

#[specforge_test(requirement = "FEATURE-048")]
fn a_new_required_field_warns() {
    // The previous schema had no `text` on requirement; it is required now.
    let stderr = export_against_edited_cache(|cache| {
        let fields = kind_mut(cache, "requirement")["fields"]
            .as_array_mut()
            .unwrap();
        let before = fields.len();
        fields.retain(|f| !(f["name"] == "text" && f["required"] == true));
        assert_eq!(fields.len(), before - 1, "requirement.text is required");
    });
    assert_eq!(
        w053_lines(&stderr),
        vec![
            "warning[W053]: breaking schema change since the last export: required field `text` was added to `requirement`"
        ],
        "{stderr}"
    );
}

#[specforge_test(requirement = "FEATURE-048")]
fn a_new_optional_field_is_silent() {
    let stderr = export_against_edited_cache(|cache| {
        let fields = kind_mut(cache, "requirement")["fields"]
            .as_array_mut()
            .unwrap();
        let optional = fields
            .iter()
            .position(|f| f["required"] == false)
            .expect("requirement has an optional field");
        fields.remove(optional);
    });
    assert_eq!(stderr, "", "an added optional field is not breaking");
}

#[specforge_test(requirement = "FEATURE-048")]
fn a_new_kind_is_silent() {
    let stderr = export_against_edited_cache(|cache| {
        cache["schema"]["entity_kinds"]
            .as_array_mut()
            .unwrap()
            .retain(|k| k["name"] != "pitfall");
    });
    assert_eq!(stderr, "", "an added kind is not breaking");
}

#[specforge_test(requirement = "FEATURE-048")]
fn a_removed_edge_type_warns() {
    let stderr = export_against_edited_cache(|cache| {
        cache["schema"]["edge_types"]
            .as_array_mut()
            .unwrap()
            .push(json!({"label": "legacy_edge", "source_extension": "x"}));
    });
    assert_eq!(
        w053_lines(&stderr),
        vec![
            "warning[W053]: breaking schema change since the last export: edge type `legacy_edge` was removed"
        ],
        "{stderr}"
    );
}

#[specforge_test(requirement = "FEATURE-048")]
fn a_new_edge_type_is_silent() {
    let stderr = export_against_edited_cache(|cache| {
        let edges = cache["schema"]["edge_types"].as_array_mut().unwrap();
        assert!(!edges.is_empty(), "@gsd/core registers edge types");
        edges.remove(0);
    });
    assert_eq!(stderr, "", "an added edge type is not breaking");
}

// --- Read-only commands leave the cache alone ---

#[test]
fn check_writes_no_schema_cache() {
    let dir = roadmap_project();
    let output = Cli::on(&dir).command(&["check"]).output().unwrap();
    assert!(output.status.success());
    assert!(!cache_path(&dir).exists(), "check must not write the cache");

    // Nor does it touch a cache an export wrote.
    export_ok(&dir);
    let mut cache = read_cache(&dir);
    kind_mut(&mut cache, "requirement")["fields"]
        .as_array_mut()
        .unwrap()
        .push(json!({"name": "legacy_note", "field_type": "string", "required": false, "source_extension": "x"}));
    write_cache(&dir, &cache);
    let output = Cli::on(&dir).command(&["check"]).output().unwrap();
    assert!(output.status.success());
    assert_eq!(read_cache(&dir), cache);
}

#[test]
fn watch_writes_no_schema_cache() {
    use std::io::{BufRead, BufReader};

    let dir = roadmap_project();
    let mut child = Cli::on(&dir).spawn(&["watch", "--format", "json"]);
    let stdout = child.take_stdout().unwrap();
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        for line in BufReader::new(stdout).lines().map_while(Result::ok) {
            if tx.send(line).is_err() {
                return;
            }
        }
    });
    let wait_for = |needle: &str| {
        let deadline = Instant::now() + Duration::from_secs(60);
        while Instant::now() < deadline {
            if let Ok(line) = rx.recv_timeout(Duration::from_secs(1))
                && line.contains(needle)
            {
                return true;
            }
        }
        false
    };

    let ready = wait_for("\"event\":\"ready\"");
    std::thread::sleep(Duration::from_millis(300));
    fs::write(
        dir.root().join("spec").join("main.spec"),
        format!(
            "{}\nrequirement EXTRA-01 \"Extra\" {{\n  text \"x\"\n  category \"Core\"\n  tier v2\n}}\n",
            specs::ROADMAP
        ),
    )
    .unwrap();
    let rebuilt = wait_for("\"event\":\"rebuilt\"");
    drop(child);

    assert!(ready, "watch never reported ready");
    assert!(rebuilt, "watch never rebuilt");
    assert!(!cache_path(&dir).exists(), "watch must not write the cache");
}

// --- The export carries the computed schema version ---

fn version(major: u64, minor: u64, patch: u64) -> Value {
    json!({"major": major, "minor": minor, "patch": patch})
}

/// The schema version a `specforge export` embeds, from its stdout.
fn exported_version(output: &Output) -> Value {
    assert!(
        output.status.success(),
        "export failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let export = json_stdout(output);
    let embedded = export["schema"]["schema_version"].clone();
    assert_eq!(
        export["schema_version"],
        format!(
            "{}.{}.{}",
            embedded["major"], embedded["minor"], embedded["patch"]
        ),
        "the envelope names the embedded schema's version"
    );
    embedded
}

/// Export once, let `edit` change the cache the export wrote, export again
/// and return the project, the version the second export embedded and the
/// one it cached.
fn version_after_edited_cache(edit: impl FnOnce(&mut Value)) -> (TestProject, Value, Value) {
    let dir = roadmap_project();
    export_ok(&dir);
    let mut cache = read_cache(&dir);
    edit(&mut cache);
    write_cache(&dir, &cache);
    let embedded = exported_version(&export(&dir, &[]));
    let cached = read_cache(&dir)["schema"]["schema_version"].clone();
    (dir, embedded, cached)
}

fn add_legacy_kind(cache: &mut Value) {
    cache["schema"]["entity_kinds"]
        .as_array_mut()
        .unwrap()
        .push(json!({"name": "legacy", "source_extension": "x", "testable": false, "fields": []}));
}

#[specforge_test(requirement = "FEATURE-048")]
fn a_first_export_is_schema_version_1_0_0() {
    let dir = roadmap_project();
    assert_eq!(exported_version(&export(&dir, &[])), version(1, 0, 0));
    assert_eq!(
        read_cache(&dir)["schema"]["schema_version"],
        version(1, 0, 0)
    );
}

#[specforge_test(requirement = "FEATURE-048")]
fn a_removed_kind_bumps_the_exported_major_version() {
    let (_dir, embedded, cached) = version_after_edited_cache(|cache| {
        cache["schema"]["schema_version"] = version(1, 2, 3);
        add_legacy_kind(cache);
    });
    assert_eq!(embedded, version(2, 0, 0));
    // The cache keeps the bumped version, so the next export builds on it.
    assert_eq!(cached, version(2, 0, 0));
}

#[specforge_test(requirement = "FEATURE-048")]
fn a_new_kind_bumps_the_exported_minor_version() {
    let (_dir, embedded, cached) = version_after_edited_cache(|cache| {
        cache["schema"]["schema_version"] = version(1, 2, 3);
        cache["schema"]["entity_kinds"]
            .as_array_mut()
            .unwrap()
            .retain(|k| k["name"] != "pitfall");
    });
    assert_eq!(embedded, version(1, 3, 0));
    assert_eq!(cached, version(1, 3, 0));
}

#[specforge_test(requirement = "FEATURE-048")]
fn an_unchanged_schema_keeps_the_exported_version() {
    let (_dir, embedded, cached) = version_after_edited_cache(|cache| {
        cache["schema"]["schema_version"] = version(3, 1, 4);
    });
    assert_eq!(embedded, version(3, 1, 4));
    assert_eq!(cached, version(3, 1, 4));
}

#[test]
fn the_schema_command_reports_the_version_export_embeds() {
    let (dir, embedded, _) = version_after_edited_cache(|cache| {
        cache["schema"]["schema_version"] = version(1, 2, 3);
        add_legacy_kind(cache);
    });
    assert_eq!(generated_schema(&dir)["schema_version"], embedded);
    // `schema` only reads the cache.
    assert_eq!(generated_schema(&dir)["schema_version"], embedded);
}

// --- One schema version names one document ---

fn field_mut<'a>(cache: &'a mut Value, kind: &str, field: &str) -> &'a mut Value {
    kind_mut(cache, kind)["fields"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|f| f["name"] == field)
        .unwrap_or_else(|| panic!("no field {kind}.{field} in the cache"))
}

fn edge_mut<'a>(cache: &'a mut Value, label: &str) -> &'a mut Value {
    cache["schema"]["edge_types"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|e| e["label"] == label)
        .unwrap_or_else(|| panic!("no edge type {label} in the cache"))
}

fn export_version_string(output: &Output) -> String {
    assert!(
        output.status.success(),
        "export failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    json_stdout(output)["schema_version"]
        .as_str()
        .unwrap()
        .to_owned()
}

#[specforge_test(requirement = "FEATURE-048")]
fn a_changed_required_flag_bumps_the_major_version_and_warns() {
    let dir = roadmap_project();
    export_ok(&dir);
    let mut cache = read_cache(&dir);
    field_mut(&mut cache, "requirement", "text")["required"] = json!(false);
    write_cache(&dir, &cache);

    let output = export(&dir, &[]);
    let stderr = String::from_utf8_lossy(&output.stderr).into_owned();

    assert_eq!(exported_version(&output), version(2, 0, 0));
    assert_eq!(
        read_cache(&dir)["schema"]["schema_version"],
        version(2, 0, 0)
    );
    assert_eq!(
        w053_lines(&stderr),
        vec![
            "warning[W053]: breaking schema change since the last export: the required flag of field `text` of `requirement` changed from false to true"
        ],
        "{stderr}"
    );
}

#[specforge_test(requirement = "FEATURE-048")]
fn an_edge_type_that_loses_a_target_kind_bumps_the_major_version() {
    let dir = roadmap_project();
    export_ok(&dir);
    let mut cache = read_cache(&dir);
    edge_mut(&mut cache, "ArtifactPlan")["target_kinds"] = json!(["phase", "plan"]);
    write_cache(&dir, &cache);

    let output = export(&dir, &[]);
    let stderr = String::from_utf8_lossy(&output.stderr).into_owned();

    assert_eq!(exported_version(&output), version(2, 0, 0));
    assert_eq!(
        w053_lines(&stderr),
        vec![
            "warning[W053]: breaking schema change since the last export: the target kinds of edge type `ArtifactPlan` lost `phase`"
        ],
        "{stderr}"
    );
}

#[specforge_test(requirement = "FEATURE-048")]
fn an_extension_version_change_bumps_the_patch_version() {
    let dir = roadmap_project();
    export_ok(&dir);
    let mut cache = read_cache(&dir);
    cache["schema"]["extensions"][0]["version"] = json!("0.9.0");
    write_cache(&dir, &cache);

    let output = export(&dir, &[]);

    assert_eq!(exported_version(&output), version(1, 0, 1));
    assert_eq!(String::from_utf8_lossy(&output.stderr), "");
}

#[specforge_test(requirement = "FEATURE-048")]
fn a_requested_version_does_not_relabel_the_export() {
    let dir = roadmap_project();
    export_ok(&dir);
    let mut cache = read_cache(&dir);
    cache["schema"]["entity_kinds"]
        .as_array_mut()
        .unwrap()
        .retain(|k| k["name"] != "pitfall");
    write_cache(&dir, &cache);
    assert_eq!(export_version_string(&export(&dir, &[])), "1.1.0");

    let scoped = export(&dir, &["--scope", "PARSE-01", "--schema-version", "1.0.0"]);

    assert!(scoped.status.success(), "{scoped:?}");
    let document = json_stdout(&scoped);
    assert_eq!(document["schema_version"], "1.1.0");
    assert!(
        document["schema_ref"]["url"]
            .as_str()
            .unwrap()
            .ends_with("graph-protocol-v1.1.0.json"),
        "{}",
        document["schema_ref"]
    );
    assert_eq!(
        document["schema_ref"]["content_hash"],
        read_cache(&dir)["content_hash"]
    );
}

#[specforge_test(requirement = "FEATURE-048")]
fn an_unreadable_cache_restarts_the_version_with_i016() {
    let dir = roadmap_project();
    export_ok(&dir);
    fs::write(cache_path(&dir), r#"{"schema": {"#).unwrap();

    let output = export(&dir, &[]);
    let stderr = String::from_utf8_lossy(&output.stderr).into_owned();

    assert_eq!(exported_version(&output), version(1, 0, 0));
    let lines: Vec<&str> = stderr
        .lines()
        .filter(|l| l.starts_with("info[I016]: the schema cache "))
        .collect();
    assert_eq!(lines.len(), 1, "{stderr}");
    assert!(lines[0].contains("could not be read"), "{stderr}");
    assert!(lines[0].contains("starts again at 1.0.0"), "{stderr}");
    // The export recorded a new cache.
    assert_eq!(
        read_cache(&dir)["schema"]["schema_version"],
        version(1, 0, 0)
    );
}

#[specforge_test(requirement = "FEATURE-048")]
fn an_unchanged_schema_keeps_its_version_and_its_hash() {
    let dir = roadmap_project();
    export_ok(&dir);
    let first = read_cache(&dir);

    let stderr = export_ok(&dir);

    let second = read_cache(&dir);
    assert_eq!(first["content_hash"], second["content_hash"]);
    assert_eq!(
        first["schema"]["schema_version"],
        second["schema"]["schema_version"]
    );
    assert_eq!(stderr, "");
}
