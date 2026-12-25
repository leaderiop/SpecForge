//! `specforge files` (ADR 0339): the Fs port for people and agents. Its answers are JSON first and pinned, a path is
//! read from the current directory and held to a root of the project, and only the effects ceiling narrows it.

use serde_json::Value;

use crate::support::{Cli, TestProject};

mod links;
mod machine_root;
mod search;

/// A project with a spec file, a source tree, an ignored build directory and the host's own state.
fn project() -> TestProject {
    TestProject::new()
        .config(|config| config["spec_root"] = "spec".into())
        .files(&[
            ("spec/a.spec", "spec a \"A\" {}\n"),
            ("src/main.rs", "fn main() {\n    println!(\"hello\");\n}\n"),
            ("src/lib/util.rs", "pub fn hello() {}\n"),
            ("build/out.txt", "hello\n"),
            (".gitignore", "build/\n"),
            (".specforge/effects/journal/x.json", "{}"),
        ])
}

/// `run`'s JSON with every `modified_ms` and `real` written as a placeholder: they differ from run to run.
fn steady(mut value: Value) -> Value {
    if let Some(entries) = value.get_mut("entries").and_then(Value::as_array_mut) {
        for entry in entries {
            for key in ["modified_ms", "real"] {
                if let Some(field) = entry.get_mut(key)
                    && !field.is_null()
                {
                    *field = Value::String(format!("<{key}>"));
                }
            }
        }
    }
    value
}

#[test]
fn stat_answers_each_path_kind_and_size() {
    let project = project();
    let run = Cli::on(&project).run(&["files", "stat", "src/main.rs", "src", "nosuch.txt"]);
    let run = run.exits(0);
    insta::assert_json_snapshot!("files_stat", steady(run.answer()));
}

/// Outside Windows a `\` is a character of a name, for every file verb.
#[cfg(not(windows))]
#[test]
fn a_path_typed_with_a_backslash_is_the_file_of_that_name() {
    let project = project();
    let root = project.root().to_path_buf();
    std::fs::write(root.join("src\\main.rs"), "by name\n").unwrap();
    let files = |args: &[&str]| {
        let args = [&["files"], args].concat();
        Cli::on(&project).run(&args).exits(0)
    };
    let read = files(&["read", "src\\main.rs"]);
    assert!(read.stdout.contains("by name"), "{}", read.stdout);
    let listed = files(&["list", "--pick", ".entries[].path"]).stdout;
    assert!(
        listed.lines().any(|line| line == "src\\main.rs"),
        "{listed}"
    );
    let found = files(&["search", "by name"]);
    assert!(found.stdout.contains(r"src\\main.rs"), "{}", found.stdout);
    files(&["move", "src\\main.rs", "src\\new.rs"]);
    files(&["remove", "src\\new.rs"]);
    assert!(root.join("src/main.rs").exists() && !root.join("src\\new.rs").exists());
}

#[test]
fn list_honours_gitignore_and_never_lists_the_hosts_state() {
    let project = project();
    let run = Cli::on(&project).run(&["files", "list"]).exits(0);
    insta::assert_json_snapshot!("files_list", run.answer());
    let all = Cli::on(&project)
        .run(&["files", "list", "--no-ignore", "--pick", ".entries[].path"])
        .exits(0);
    assert!(all.stdout.contains("build/out.txt"), "{}", all.stdout);
    assert!(!all.stdout.contains(".specforge"), "{}", all.stdout);
}

#[test]
fn list_filters_by_glob_kind_and_depth() {
    let project = project();
    let picked = Cli::on(&project)
        .run(&[
            "files",
            "list",
            "src",
            "--glob",
            "*.rs",
            "--pick",
            ".entries[].path",
        ])
        .exits(0);
    assert_eq!(picked.stdout, "src/lib/util.rs\nsrc/main.rs\n");
    let dirs = Cli::on(&project)
        .run(&[
            "files",
            "list",
            "--kind",
            "dir",
            "--depth",
            "1",
            "--pick",
            ".entries[].path",
        ])
        .exits(0);
    assert_eq!(dirs.stdout, "spec\nsrc\n");
    let nested = Cli::on(&project)
        .run(&["files", "list", "--glob", "src/**/*.rs", "--pick", ".count"])
        .exits(0);
    assert_eq!(nested.stdout, "2\n");
}

/// `!GLOB` leaves out a file, or a directory and what it holds, on `list` and `search` alike.
#[test]
fn a_bang_glob_excludes_from_list_and_search() {
    let project = project();
    let listed = Cli::on(&project)
        .run(&[
            "files",
            "list",
            "--kind",
            "file",
            "--glob",
            "!lib",
            "--glob",
            "!*.spec",
            "--glob",
            "!*.json",
            "--pick",
            ".entries[].path",
        ])
        .exits(0);
    assert_eq!(listed.stdout, "src/main.rs\n");
    let searched = Cli::on(&project)
        .run(&[
            "files",
            "search",
            "hello",
            "src",
            "--glob",
            "!main.rs",
            "--pick",
            ".matches[].path",
        ])
        .exits(0);
    assert_eq!(searched.stdout, "src/lib/util.rs\n");
}

/// A bare `!` and an empty glob leave nothing to judge by: an unset shell variable, not a wish to exclude everything.
/// What gitignore's reader takes as no pattern (spaces, a comment, a lone `/`) is refused the same way.
#[test]
fn an_empty_glob_is_refused() {
    let project = project();
    for glob in ["!", "", " ", "! ", "#x", "/", "!/"] {
        for verb in [&["files", "list"][..], &["files", "search", "hello"]] {
            let mut args = verb.to_vec();
            args.extend(["--glob", glob]);
            let run = Cli::on(&project).run(&args).exits(1);
            assert!(
                run.stdout.contains("names nothing"),
                "{args:?}: {}",
                run.stdout
            );
        }
    }
}

#[test]
fn search_answers_each_matching_line() {
    let project = project();
    let run = Cli::on(&project)
        .run(&["files", "search", "hello", "src"])
        .exits(0);
    insta::assert_json_snapshot!("files_search", run.answer());
    let ignored = Cli::on(&project)
        .run(&[
            "files",
            "search",
            "HELLO",
            "-i",
            "--pick",
            ".matches[].path",
        ])
        .exits(0);
    assert!(!ignored.stdout.contains("build/"), "{}", ignored.stdout);
}

#[test]
fn a_path_from_a_subdirectory_is_read_from_there_and_printed_from_there() {
    let project = project();
    let run = Cli::on(&project)
        .in_dir(project.root().join("src"))
        .run(&[
            "files",
            "list",
            ".",
            "--glob",
            "*.rs",
            "--pick",
            ".entries[].path",
        ])
        .exits(0);
    assert_eq!(run.stdout, "lib/util.rs\nmain.rs\n");
}

#[test]
fn a_path_outside_every_root_is_refused_with_the_json_error() {
    let project = project();
    let outside = tempfile::tempdir().unwrap();
    let typed = outside.path().display().to_string();
    let run = Cli::on(&project).run(&["files", "stat", &typed]).exits(1);
    assert_eq!(run.json()["code"], "outside_root", "{}", run.stdout);
    let climbed = Cli::on(&project).run(&["files", "list", ".."]).exits(1);
    assert_eq!(climbed.json()["code"], "outside_root", "{}", climbed.stdout);
}

#[test]
fn the_hosts_own_state_is_withheld() {
    let project = project();
    let run = Cli::on(&project)
        .run(&["files", "stat", ".specforge/effects/journal/x.json"])
        .exits(1);
    assert_eq!(run.json()["code"], "permission_denied", "{}", run.stdout);
}

#[test]
fn a_ceiling_that_leaves_no_root_for_the_path_refuses() {
    let project = project().config(|config| {
        config["effects"] = serde_json::json!({"fs": {"roots": ["spec"]}});
    });
    let run = Cli::on(&project)
        .run(&["files", "stat", "src/main.rs"])
        .exits(1);
    assert_eq!(run.json()["code"], "E090", "{}", run.stdout);
    // The spec root is still read.
    Cli::on(&project)
        .run(&["files", "stat", "spec/a.spec"])
        .exits(0);
    let off = project_with_fs_off();
    let refused = Cli::on(&off).run(&["files", "list"]).exits(1);
    assert_eq!(refused.json()["code"], "E090", "{}", refused.stdout);
}

fn project_with_fs_off() -> TestProject {
    project().config(|config| {
        config["effects"] = serde_json::json!({"fs": "off"});
    })
}

#[test]
fn pick_takes_no_human_format() {
    let project = project();
    Cli::on(&project)
        .run(&["files", "list", "--format", "human", "--pick", ".count"])
        .exits(2);
}

#[test]
fn the_human_listing_names_each_entry() {
    let project = project();
    let run = Cli::on(&project)
        .run(&["files", "list", "src", "--format", "human"])
        .exits(0);
    assert_eq!(run.stdout, "src/lib/\nsrc/lib/util.rs\nsrc/main.rs\n");
}

/// A link is followed to where it lands: out of every root, or into the host's own state, it is refused, and a
/// listing never descends through one.
#[cfg(unix)]
#[test]
fn a_link_out_of_the_roots_or_into_the_hosts_state_is_refused() {
    let project = project();
    let outside = tempfile::tempdir().unwrap();
    std::fs::write(outside.path().join("secret.txt"), "hello").unwrap();
    std::os::unix::fs::symlink(outside.path(), project.root().join("src/out")).unwrap();
    std::os::unix::fs::symlink(
        project.root().join(".specforge/effects"),
        project.root().join("src/state"),
    )
    .unwrap();
    let out = Cli::on(&project)
        .run(&["files", "stat", "src/out/secret.txt"])
        .exits(1);
    assert_eq!(out.json()["code"], "outside_root", "{}", out.stdout);
    let state = Cli::on(&project)
        .run(&["files", "search", "x", "src/state"])
        .exits(1);
    assert_eq!(
        state.json()["code"],
        "permission_denied",
        "{}",
        state.stdout
    );
    let listed = Cli::on(&project)
        .run(&["files", "search", "hello", "--pick", ".matches[].path"])
        .exits(0);
    assert!(!listed.stdout.contains("secret"), "{}", listed.stdout);
}

#[test]
fn temp_answers_a_new_private_path_under_the_temp_root() {
    let project = project();
    let first = Cli::on(&project)
        .run(&["files", "temp", "--suffix", ".json", "--pick", ".path"])
        .exits(0);
    let second = Cli::on(&project)
        .run(&["files", "temp", "--suffix", ".json", "--pick", ".path"])
        .exits(0);
    let (first, second) = (first.stdout.trim(), second.stdout.trim());
    assert_ne!(first, second);
    let temp = std::fs::canonicalize(project.root().join(".specforge/tmp")).unwrap();
    for made in [first, second] {
        let made = std::path::Path::new(made);
        assert!(made.starts_with(&temp), "{}", made.display());
        assert!(made.to_string_lossy().ends_with(".json"));
        assert!(made.is_file());
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            let mode = std::fs::metadata(made).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o600);
        }
    }
    // What it made is reachable through the temp root, and removable there.
    let name = std::path::Path::new(first)
        .file_name()
        .unwrap()
        .to_string_lossy()
        .into_owned();
    let typed = format!(".specforge/tmp/{name}");
    let stat = Cli::on(&project)
        .run(&["files", "stat", &typed, "--pick", ".entries[0].root"])
        .exits(0);
    assert_eq!(stat.stdout, "temp\n");
    Cli::on(&project).run(&["files", "remove", first]).exits(0);
    assert!(!std::path::Path::new(first).exists());
    // A name part takes no separator.
    Cli::on(&project)
        .run(&["files", "temp", "--prefix", "../x"])
        .exits(1);
}

/// A committed `.specforge/tmp` link out of the project is refused before anything is made or chmod-ed there: the
/// directory it points at keeps its mode.
#[cfg(unix)]
/// `.` is the temp root itself, and `..` leaves it: neither is a name in it.
#[test]
fn temp_name_refuses_a_dot() {
    let project = project();
    for dir in [&["--dir"][..], &[]] {
        for name in [".", ".."] {
            let mut args = vec!["files", "temp", "--name", name];
            args.extend_from_slice(dir);
            Cli::on(&project).run(&args).exits(1);
        }
    }
}

#[test]
fn temp_never_makes_or_chmods_through_a_link() {
    use std::os::unix::fs::PermissionsExt as _;
    let project = project();
    let outside = tempfile::tempdir().unwrap();
    std::fs::set_permissions(outside.path(), std::fs::Permissions::from_mode(0o755)).unwrap();
    std::os::unix::fs::symlink(outside.path(), project.root().join(".specforge/tmp")).unwrap();
    Cli::on(&project).run(&["files", "temp"]).exits(1);
    let mode = std::fs::metadata(outside.path())
        .unwrap()
        .permissions()
        .mode();
    assert_eq!(mode & 0o777, 0o755);
    assert_eq!(std::fs::read_dir(outside.path()).unwrap().count(), 0);
}

#[test]
fn mkdir_copy_and_move_answer_what_they_changed() {
    let project = project();
    let made = Cli::on(&project)
        .run(&["files", "mkdir", "out/deep/er", "--pick", ".changed[]"])
        .exits(0);
    assert_eq!(made.stdout, "out/deep/er\n");
    let copied = Cli::on(&project)
        .run(&["files", "copy", "src", "out", "--pick", ".changed[]"])
        .exits(0);
    assert_eq!(copied.stdout, "out/src\n");
    assert!(project.root().join("out/src/lib/util.rs").is_file());
    let moved = Cli::on(&project)
        .run(&[
            "files",
            "move",
            "out/src/main.rs",
            "out/deep",
            "--pick",
            ".changed[]",
        ])
        .exits(0);
    assert_eq!(moved.stdout, "out/src/main.rs\nout/deep/main.rs\n");
    assert!(project.root().join("out/deep/main.rs").is_file());
    assert!(!project.root().join("out/src/main.rs").exists());
    // Into itself is refused.
    Cli::on(&project)
        .run(&["files", "copy", "out", "out/deep"])
        .exits(1);
}

#[test]
fn remove_refuses_a_root_a_path_outside_and_the_hosts_state_and_changes_nothing() {
    let project = project();
    let outside = tempfile::tempdir().unwrap();
    std::fs::write(outside.path().join("keep.txt"), "x").unwrap();
    let typed = outside.path().join("keep.txt").display().to_string();
    // The refused path is named last: nothing before it is removed.
    let run = Cli::on(&project)
        .run(&["files", "remove", "src/main.rs", &typed])
        .exits(1);
    assert_eq!(run.json()["code"], "outside_root", "{}", run.stdout);
    assert!(outside.path().join("keep.txt").exists());
    assert!(project.root().join("src/main.rs").exists());
    for root in [".", "spec"] {
        let run = Cli::on(&project)
            .run(&["files", "remove", "--recursive", root])
            .exits(1);
        assert_eq!(
            run.json()["code"],
            "permission_denied",
            "{root}: {}",
            run.stdout
        );
    }
    assert!(project.root().join("spec/a.spec").exists());
    let state = Cli::on(&project)
        .run(&["files", "remove", ".specforge/effects/journal/x.json"])
        .exits(1);
    assert_eq!(
        state.json()["code"],
        "permission_denied",
        "{}",
        state.stdout
    );
    assert!(
        project
            .root()
            .join(".specforge/effects/journal/x.json")
            .exists()
    );
    // A directory needs --recursive.
    Cli::on(&project)
        .run(&["files", "remove", "src/lib"])
        .exits(1);
    Cli::on(&project)
        .run(&["files", "remove", "-r", "src/lib"])
        .exits(0);
    assert!(!project.root().join("src/lib").exists());
}

/// A link is removed or moved itself, never what it points at.
#[cfg(unix)]
#[test]
fn removing_a_link_leaves_its_target() {
    let project = project();
    std::os::unix::fs::symlink(
        project.root().join("src/main.rs"),
        project.root().join("src/link.rs"),
    )
    .unwrap();
    Cli::on(&project)
        .run(&["files", "remove", "src/link.rs"])
        .exits(0);
    assert!(project.root().join("src/main.rs").is_file());
    assert!(std::fs::symlink_metadata(project.root().join("src/link.rs")).is_err());
}

#[test]
fn digest_is_the_sha256_of_a_file_and_of_text() {
    let project = project();
    let run = Cli::on(&project)
        .run(&["files", "digest", "build/out.txt", "--text", "hello\n"])
        .exits(0);
    insta::assert_json_snapshot!("files_digest", run.answer());
    let digests = &run.json()["digests"];
    assert_eq!(digests[0]["sha256"], digests[1]["sha256"]);
    Cli::on(&project).run(&["files", "digest", "src"]).exits(1);
    Cli::on(&project)
        .run(&["files", "digest", ".specforge/effects/journal/x.json"])
        .exits(1);
}

#[test]
fn a_ceiling_without_write_refuses_every_change() {
    let project = project().config(|config| {
        config["effects"] = serde_json::json!({"fs": {"ops": ["stat", "read", "walk"]}});
    });
    let run = Cli::on(&project).run(&["files", "mkdir", "out"]).exits(1);
    assert_eq!(run.json()["code"], "E090", "{}", run.stdout);
    let run = Cli::on(&project).run(&["files", "temp"]).exits(1);
    assert_eq!(run.json()["code"], "E090", "{}", run.stdout);
    assert!(!project.root().join("out").exists());
    assert!(!project.root().join(".specforge/tmp").exists());
}

/// A shell reads what `--pick` prints: a refusal leaves stdout empty and says why on stderr.
#[test]
fn a_refusal_under_pick_writes_nothing_to_stdout() {
    let project = project();
    let run = Cli::on(&project)
        .run(&["files", "list", "nosuch", "--pick", ".entries[0].path"])
        .exits(1);
    assert_eq!(run.stdout, "");
    assert!(run.stderr.contains("file_not_found"), "{}", run.stderr);
}

#[test]
fn remove_force_skips_a_missing_path() {
    let project = project();
    Cli::on(&project)
        .run(&["files", "remove", "nosuch.txt"])
        .exits(1);
    let run = Cli::on(&project)
        .run(&[
            "files",
            "remove",
            "--force",
            "nosuch.txt",
            "build/out.txt",
            "--pick",
            ".changed[]",
        ])
        .exits(0);
    assert_eq!(run.stdout, "build/out.txt\n");
}

/// fs reads and writes are local: performed in every effects mode, `replay` included, and never journaled (ADR 0337
/// D3, D4), so the answer says it was performed now, with no record.
#[test]
fn files_takes_every_effects_mode_and_performs_the_read_in_each() {
    let project = project();
    for mode in ["online", "auto", "cached", "replay"] {
        let read = Cli::on(&project)
            .run(&["files", "stat", "src/main.rs", "--effects", mode])
            .exits(0)
            .json();
        assert_eq!(read["entries"][0]["kind"], "file", "{mode}: {read}");
        assert_eq!(
            (&read["effect"]["digest"], &read["effect"]["from_journal"]),
            (&Value::Null, &Value::Bool(false)),
            "{mode}"
        );
    }
    let written = Cli::on(&project)
        .run(&["files", "mkdir", "made", "--effects", "replay"])
        .exits(0)
        .answer();
    assert_eq!(
        written["changed"].as_array().map(Vec::len),
        Some(1),
        "{written}"
    );
    assert!(project.root().join("made").is_dir());
    let journal = std::fs::read_dir(project.root().join(".specforge/effects/journal")).unwrap();
    assert_eq!(
        journal.count(),
        1,
        "a local effect writes no record: only the fixture's is there"
    );
}

/// `files read`: the text, its bytes and its lines (a last line with no newline counts); past 1 MiB, `truncated`.
#[test]
fn read_answers_text_bytes_and_lines() {
    let project = project().files(&[("notes/no-newline.txt", "one\ntwo")]);
    let run = Cli::on(&project)
        .run(&["files", "read", "src/main.rs"])
        .exits(0);
    insta::assert_json_snapshot!("files_read", run.answer());
    let lines = Cli::on(&project)
        .run(&["files", "read", "notes/no-newline.txt", "--pick", ".lines"])
        .exits(0);
    assert_eq!(lines.stdout, "2\n");
    let human = Cli::on(&project)
        .run(&["files", "read", "notes/no-newline.txt", "--format", "human"])
        .exits(0);
    assert_eq!(human.stdout, "one\ntwo");
    let big = "a\n".repeat(512 * 1024 + 1);
    let project = project.files(&[("notes/big.txt", big.as_str())]);
    let read = Cli::on(&project)
        .run(&["files", "read", "notes/big.txt"])
        .exits(0)
        .json();
    assert_eq!(
        (&read["truncated"], &read["bytes"], &read["lines"]),
        (
            &Value::Bool(true),
            &Value::from(1024 * 1024),
            &Value::from(512 * 1024)
        ),
        "{}",
        read["path"]
    );
}

/// `files read --format human` is the file's bytes exactly, as `cat` gives them (a CRLF line break and a tab kept),
/// or a refusal with its reason and no output: never a cut copy past 1 MiB, never U+FFFD for bytes that are not
/// UTF-8, never an escape for a character a terminal acts on, with exit 0.
#[test]
fn a_human_read_is_the_files_bytes_or_a_refusal() {
    let project = project().files(&[("notes/crlf.txt", "a\r\n\tb\r\n")]);
    let exact = Cli::on(&project)
        .run(&["files", "read", "notes/crlf.txt", "--format", "human"])
        .exits(0);
    assert_eq!(exact.stdout, "a\r\n\tb\r\n");
    let big = "a\n".repeat(512 * 1024 + 1);
    let project = project.files(&[("notes/big.txt", big.as_str())]);
    std::fs::write(project.root().join("notes/latin1.txt"), b"caf\xe9\n").unwrap();
    std::fs::write(project.root().join("notes/escape.txt"), b"a\x1b[2Jb\n").unwrap();
    for (file, why) in [
        ("notes/big.txt", "larger than one read"),
        ("notes/latin1.txt", "not UTF-8"),
        ("notes/escape.txt", "the human form escapes"),
    ] {
        let refused = Cli::on(&project)
            .run(&["files", "read", file, "--format", "human"])
            .exits(1);
        assert_eq!(refused.stdout, "", "{file}");
        assert!(
            refused.stderr.contains(why) && refused.stderr.contains("JSON answer"),
            "{file}: {}",
            refused.stderr
        );
        // The JSON answer still reads it, and says what it is.
        Cli::on(&project).run(&["files", "read", file]).exits(0);
    }
}

#[test]
fn read_refuses_a_directory_and_a_missing_file() {
    let project = project().files(&[(".env", "TOKEN=x\n")]);
    let dir = Cli::on(&project).run(&["files", "read", "src"]).exits(1);
    assert_eq!(dir.json()["code"], "invalid_input", "{}", dir.stdout);
    let missing = Cli::on(&project)
        .run(&["files", "read", "nosuch.txt", "--pick", ".text"])
        .exits(1);
    assert_eq!(missing.stdout, "");
    assert!(
        missing.stderr.contains("file_not_found"),
        "{}",
        missing.stderr
    );
    let secret = Cli::on(&project).run(&["files", "read", ".env"]).exits(1);
    assert_eq!(
        secret.json()["code"],
        "permission_denied",
        "{}",
        secret.stdout
    );
}

/// A path `files temp` answered reads back through the temp root.
#[test]
fn read_of_a_temp_file_works() {
    let project = project();
    let made = Cli::on(&project)
        .run(&["files", "temp", "--pick", ".path"])
        .exits(0);
    let made = made.stdout.trim().to_string();
    std::fs::write(&made, "kept\n").unwrap();
    let read = Cli::on(&project)
        .run(&["files", "read", &made, "--pick", ".text"])
        .exits(0);
    // The text, then the newline `--pick` ends each value with: `$(…)` drops both, as it would `cat`'s.
    assert_eq!(read.stdout, "kept\n\n");
}

/// `list --lines`: each file's lines and their total; without it the answer is unchanged.
#[test]
fn list_lines_counts_each_file_and_the_total() {
    let project = project().files(&[("src/tail.rs", "a\nb")]);
    let run = Cli::on(&project)
        .run(&["files", "list", "src", "--lines"])
        .exits(0);
    insta::assert_json_snapshot!("files_list_lines", run.answer());
    let total = Cli::on(&project)
        .run(&[
            "files", "list", "src", "--kind", "file", "--glob", "*.rs", "--lines", "--pick",
            ".lines",
        ])
        .exits(0);
    assert_eq!(total.stdout, "6\n");
    let human = Cli::on(&project)
        .run(&["files", "list", "src/lib", "--lines", "--format", "human"])
        .exits(0);
    assert_eq!(human.stdout, "src/lib/util.rs  1\n1 lines\n");
}

/// `temp --name`: one path in the temp root, the same every call, its contents kept; a file or with `--dir` a
/// directory.
#[test]
fn temp_name_is_the_same_path_every_call() {
    let project = project();
    let path = |args: &[&str]| {
        let mut all = vec!["files", "temp"];
        all.extend_from_slice(args);
        all.extend_from_slice(&["--pick", ".path"]);
        Cli::on(&project)
            .run(&all)
            .exits(0)
            .stdout
            .trim()
            .to_string()
    };
    let first = path(&["--name", "ledger"]);
    assert!(first.ends_with("/.specforge/tmp/ledger"), "{first}");
    std::fs::write(&first, "kept\n").unwrap();
    assert_eq!(path(&["--name", "ledger"]), first);
    assert_eq!(std::fs::read_to_string(&first).unwrap(), "kept\n");
    let dir = path(&["--dir", "--name", "gsd-handoff"]);
    std::fs::write(std::path::Path::new(&dir).join("wave-failures"), ".\n").unwrap();
    assert_eq!(path(&["--dir", "--name", "gsd-handoff"]), dir);
    assert!(std::path::Path::new(&dir).join("wave-failures").is_file());
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        let mode = std::fs::metadata(&dir).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o700);
    }
}

#[test]
fn temp_name_refuses_the_other_kind_a_link_and_a_separator() {
    let project = project();
    Cli::on(&project)
        .run(&["files", "temp", "--name", "plain"])
        .exits(0);
    let other = Cli::on(&project)
        .run(&["files", "temp", "--dir", "--name", "plain"])
        .exits(1);
    assert_eq!(other.json()["code"], "invalid_input", "{}", other.stdout);
    for name in ["a/b", "..", ""] {
        Cli::on(&project)
            .run(&["files", "temp", "--name", name])
            .exits(1);
    }
    Cli::on(&project)
        .run(&["files", "temp", "--name", "x", "--prefix", "p"])
        .exits(2);
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(
            project.root().join("src/main.rs"),
            project.root().join(".specforge/tmp/linked"),
        )
        .unwrap();
        let link = Cli::on(&project)
            .run(&["files", "temp", "--name", "linked"])
            .exits(1);
        assert_eq!(link.json()["code"], "invalid_input", "{}", link.stdout);
    }
}
