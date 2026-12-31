//! Whose project an installed hook judges a call by (D-36(6)): a file by the project it is in, a call that names none by
//! the project of its folder, and both by the project whose line runs, so neither a `cd`, a nested project, a linked
//! worktree nor a missing `cwd` opens a guard. Each host's own line is run by a real shell, over `@gsd/core`.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use crate::hook_broken::{HOSTS, lines};
use crate::support::{Cli, TestProject};

const CLEAN: &str =
    "requirement FEATURE-001 \"One\" {\n  category \"c\"\n  text \"t\"\n  tier v1\n}\n";

/// [`CLEAN`] with a computed value written by hand, which the spec guard refuses.
fn by_hand() -> String {
    CLEAN.replace("tier v1\n", "tier v1\n  status complete\n")
}

const SECRET: &str = "gsd.secret_read_guard";
const SPECS: &str = "core.spec_guard";

/// A project with the hooks of every host installed.
struct Wired {
    project: TestProject,
    lines: BTreeMap<&'static str, BTreeMap<String, String>>,
}

/// One call: where the event says it happened, where the hook's process runs, and what the host tells it.
#[derive(Clone)]
struct Call<'a> {
    cwd: Option<&'a Path>,
    process: &'a Path,
    env: &'a [(&'a str, &'a Path)],
}

impl Wired {
    fn new() -> Self {
        let project = TestProject::new()
            .config(|c| c["spec_root"] = "spec".into())
            .enabling(&["@code/core", "@gsd/core"])
            .file("spec/a.spec", CLEAN);
        (Cli::on(&project).run(&["install", "claude-code", "codex", "cursor"])).exits(0);
        let lines = HOSTS.map(|(host, file)| (host, lines(&project, file)));
        Wired {
            project,
            lines: lines.into(),
        }
    }

    /// Its root, no link on the way.
    fn root(&self) -> PathBuf {
        std::fs::canonicalize(self.project.root()).unwrap()
    }

    /// What `host`'s installed `route` answers a `tool` call given `input`: whether it denies, and what it said.
    fn asks(
        &self,
        host: &str,
        route: &str,
        call: &Call<'_>,
        tool: &str,
        input: &Value,
    ) -> (bool, String) {
        let mut event =
            json!({"tool_name": tool, "tool_input": input, "hook_event_name": "PreToolUse"});
        if host == "cursor" {
            event["hook_event_name"] = "preToolUse".into();
            event["workspace_roots"] = call.cwd.map_or(json!([]), |cwd| json!([cwd]));
            if tool == "Bash" {
                event["tool_name"] = "Shell".into();
            }
        } else if let Some(cwd) = call.cwd {
            event["cwd"] = json!(cwd);
        }
        let mut cli = (Cli::on(&self.project).stdin(event.to_string())).in_dir(call.process);
        for (key, value) in call.env {
            cli = cli.env(key, *value);
        }
        let run = cli.line(&self.lines[host][route]);
        assert_eq!(run.code, 0, "{host}: {route}: {}", run.stderr);
        (run.stdout.contains("\"deny\""), run.stdout + &run.stderr)
    }

    /// On every host: the secret guard denies a read of a secret file by the shell and lets another command through, when
    /// `shell`; the spec guard denies a computed value written into `spec` and lets the clean text through.
    fn guards(&self, name: &str, call: &Call<'_>, shell: bool, spec: Option<&Path>) {
        for (host, _) in HOSTS {
            for (command, denies) in [("cat .env", true), ("ls", false)] {
                if shell {
                    let input = json!({ "command": command });
                    let (denied, said) = self.asks(host, SECRET, call, "Bash", &input);
                    assert_eq!(denied, denies, "{name}: {host}: {command}: {said}");
                }
            }
            for (text, denies) in [(by_hand(), true), (CLEAN.to_string(), false)] {
                if let Some(spec) = spec {
                    // A new file has a requirement of its own.
                    let text = match spec.ends_with("new.spec") {
                        true => text.replace("FEATURE-001", "FEATURE-002"),
                        false => text,
                    };
                    let input = json!({"file_path": spec, "content": text});
                    let (denied, said) = self.asks(host, SPECS, call, "Write", &input);
                    assert_eq!(denied, denies, "{name}: {host}: {}: {said}", spec.display());
                }
            }
        }
    }
}

fn write(at: &Path, text: &str) {
    std::fs::create_dir_all(at.parent().unwrap()).unwrap();
    std::fs::write(at, text).unwrap();
}

const PLAIN: &str = r#"{"name": "in", "version": "0.1.0", "spec_root": "spec"}"#;

#[specforge_test_macros::test(requirement = "FEATURE-013")]
fn a_folder_change_does_not_open_a_guard() {
    let wired = Wired::new();
    let root = wired.root();
    let spec = root.join("spec/a.spec");
    // Another project under this one, which has no hooks.
    write(&root.join("inner/specforge.json"), PLAIN);
    let inner = root.join("inner");
    let from = |cwd| Call {
        cwd: Some(cwd),
        process: &root,
        env: &[],
    };
    wired.guards("in the project", &from(&root), true, Some(&spec));
    wired.guards("in a nested project", &from(&inner), true, Some(&spec));
    let bare = tempfile::tempdir().unwrap();
    let bare = std::fs::canonicalize(bare.path()).unwrap();
    wired.guards(
        "outside, the process inside",
        &from(&bare),
        true,
        Some(&spec),
    );
    // The host's process followed: a file still says its project, and a host that says where it started, its own.
    let away = Call {
        cwd: Some(&bare),
        process: &bare,
        env: &[],
    };
    wired.guards("outside", &away, false, Some(&spec));
    let env = [("CLAUDE_PROJECT_DIR", root.as_path())];
    let told = Call { env: &env, ..away };
    let ls = |command: &str| json!({ "command": command });
    for host in ["claude-code", "cursor"] {
        let (denied, said) = wired.asks(host, SECRET, &told, "Bash", &ls("cat .env"));
        assert!(denied, "{host}: {said}");
        let (denied, said) = wired.asks(host, SECRET, &told, "Bash", &ls("ls"));
        assert!(!denied, "{host}: {said}");
    }
}

#[specforge_test_macros::test(requirement = "FEATURE-013")]
fn a_call_with_no_folder_is_read_from_the_process_s() {
    let wired = Wired::new();
    let sub = wired.root().join("sub/deep");
    std::fs::create_dir_all(&sub).unwrap();
    let call = Call {
        cwd: None,
        process: &sub,
        env: &[],
    };
    wired.guards("no cwd", &call, true, Some(Path::new("../../spec/a.spec")));
}

#[specforge_test_macros::test(requirement = "FEATURE-013")]
fn a_file_is_judged_by_the_project_it_is_in() {
    let wired = Wired::new();
    let root = wired.root();
    let call = Call {
        cwd: Some(&root),
        process: &root,
        env: &[],
    };
    // A nested project with the same rules, and one that has none of them.
    let config = std::fs::read_to_string(root.join("specforge.json")).unwrap();
    write(&root.join("inner/specforge.json"), &config);
    write(&root.join("inner/spec/a.spec"), CLEAN);
    wired.guards("nested", &call, false, Some(Path::new("inner/spec/a.spec")));
    write(&root.join("plain/specforge.json"), PLAIN);
    let input = json!({"file_path": "plain/spec/a.spec", "content": "x"});
    let (denied, said) = wired.asks("claude-code", SPECS, &call, "Write", &input);
    assert!(!denied, "{said}");
    // One whose file is refused cannot say: guarded there, its files are held, but for the way out.
    write(&root.join("plain/specforge.json"), "{");
    let (denied, said) = wired.asks("claude-code", SPECS, &call, "Write", &input);
    assert!(!denied, "never guarded: {said}");
    let settings = std::fs::read_to_string(root.join(".claude/settings.json")).unwrap();
    write(&root.join("plain/.claude/settings.json"), &settings);
    let (denied, said) = wired.asks("claude-code", SPECS, &call, "Write", &input);
    assert!(denied && said.contains("plain/specforge.json"), "{said}");
    let mend = json!({"file_path": "plain/specforge.json", "content": PLAIN});
    let (denied, said) = wired.asks("claude-code", SPECS, &call, "Write", &mend);
    assert!(!denied, "{said}");
}

#[specforge_test_macros::test(requirement = "FEATURE-013")]
fn a_worktree_with_no_project_file_is_judged_as_its_main_checkout() {
    let wired = Wired::new();
    let root = wired.root();
    let elsewhere = tempfile::tempdir().unwrap();
    let elsewhere = std::fs::canonicalize(elsewhere.path()).unwrap();
    for (name, tree) in [("w", elsewhere.join("w")), ("in", root.join(".wt/in"))] {
        let git = root.join(".git/worktrees").join(name);
        std::fs::create_dir_all(&git).unwrap();
        write(&tree.join(".git"), &format!("gitdir: {}\n", git.display()));
        write(
            &git.join("gitdir"),
            &format!("{}\n", tree.join(".git").display()),
        );
        // The team's host file is checked out, the project's own is not.
        let settings = std::fs::read_to_string(root.join(".claude/settings.json")).unwrap();
        write(&tree.join(".claude/settings.json"), &settings);
        write(
            &tree.join("spec/a.spec"),
            &CLEAN.replace("\"One\"", "\"Theirs\""),
        );
        let call = Call {
            cwd: Some(&tree),
            process: &tree,
            env: &[],
        };
        wired.guards(name, &call, true, Some(Path::new("spec/a.spec")));
        wired.guards(name, &call, false, Some(&tree.join("spec/new.spec")));
        // An edit is read over the worktree's own text.
        let edit = |old: &str| {
            json!({"file_path": "spec/a.spec", "old_string": old,
                   "new_string": format!("{old}\n  status complete")})
        };
        let (denied, said) = wired.asks("claude-code", SPECS, &call, "Edit", &edit("\"Theirs\" {"));
        assert!(denied, "{name}: {said}");
        // The main checkout's file, from the worktree.
        wired.guards(name, &call, false, Some(&root.join("spec/a.spec")));
        // A session of the main checkout that writes in it.
        let call = Call {
            cwd: Some(&root),
            process: &root,
            env: &[],
        };
        wired.guards(name, &call, true, Some(&tree.join("spec/a.spec")));
        // A `.git` that main does not name back is no worktree of it: the folder is judged as any other.
        std::fs::remove_file(git.join("gitdir")).unwrap();
        let (denied, said) = wired.asks(
            "claude-code",
            SECRET,
            &call,
            "Bash",
            &json!({"command": "ls"}),
        );
        assert!(!denied, "{name}: {said}");
    }
}

/// The calls that name `file` and that the hook routed `route` judges, as `host` spells them.
fn naming(host: &str, route: &str, file: &str) -> Vec<(&'static str, Value)> {
    let patch = format!("*** Begin Patch\n*** Add File: {file}\n+x\n*** End Patch\n");
    match (route, host) {
        (SPECS, "codex") => vec![("apply_patch", json!({ "command": patch }))],
        (SPECS, _) => vec![("Write", json!({ "file_path": file, "content": "x" }))],
        // Codex reads a file with its shell, which names none.
        (_, "codex") => Vec::new(),
        _ => vec![
            ("Read", json!({ "file_path": file })),
            ("Grep", json!({ "pattern": "x", "path": file })),
            ("Glob", json!({ "pattern": "*", "path": file })),
        ],
    }
}

/// RR22-05: a neighbour or a fixture that cannot say what it declares judges a call only where the hook guards it.
#[specforge_test_macros::test(requirement = "FEATURE-013")]
fn a_broken_project_never_guarded_holds_nobody_s_call() {
    let wired = Wired::new();
    let root = wired.root();
    let beside = tempfile::tempdir().unwrap();
    let beside = std::fs::canonicalize(beside.path()).unwrap();
    let missing =
        r#"{"name": "in", "version": "0.1.0", "spec_root": "spec", "extensions": ["@not/here"]}"#;
    let call = Call {
        cwd: Some(&root),
        process: &root,
        env: &[],
    };
    for (at, config) in [
        (root.join("fixtures/broken"), "{"),
        (root.join("fixtures/unknown"), missing),
        (beside.join("theirs"), "{"),
        (beside.join("other"), missing),
    ] {
        write(&at.join("specforge.json"), config);
        write(&at.join("README.md"), "hello\n");
        let asked = |route: &str, file: &str, denies: Option<&str>| {
            let named = at.join(file).display().to_string();
            for (host, _) in HOSTS {
                for (tool, input) in naming(host, route, &named) {
                    let (denied, said) = wired.asks(host, route, &call, tool, &input);
                    let case = format!("{host}: {route}: {tool} {named}: {said}");
                    assert_eq!(denied, denies.is_some(), "{case}");
                    assert!(denies.is_none_or(|why| said.contains(why)), "{case}");
                }
            }
        };
        asked(SECRET, "README.md", None);
        asked(SPECS, "spec/a.spec", None);
        // The healthy project's guard still judges the file.
        for (host, tool) in [("claude-code", "Read"), ("cursor", "Read")] {
            let input = json!({"file_path": at.join(".env")});
            let (denied, said) = wired.asks(host, SECRET, &call, tool, &input);
            assert!(denied && !said.contains("cannot judge"), "{host}: {said}");
        }
        // From the broken project's own folder, the line is still the healthy one's.
        if at.starts_with(&root) {
            let inside = Call {
                cwd: Some(&at),
                process: &at,
                env: &[],
            };
            let ls = json!({"command": "ls"});
            let (denied, said) = wired.asks("claude-code", SECRET, &inside, "Bash", &ls);
            assert!(!denied, "{said}");
        }
        // Another hook installed there is not this one.
        let theirs = at.join(".cursor/hooks.json");
        write(
            &theirs,
            r#"{"hooks": [{"command": "specforge hook gsd.write_guard --host cursor"}]}"#,
        );
        asked(SECRET, "README.md", None);
        // Guarded there, by any host's file: it holds the calls on its files.
        write(
            &theirs,
            r#"{"hooks": [{"command": "specforge hook gsd.secret_read_guard --host cursor"}]}"#,
        );
        asked(SECRET, "README.md", Some("cannot judge"));
        asked(SPECS, "spec/a.spec", None);
        // A host file that cannot be read may hold any.
        std::fs::remove_file(&theirs).unwrap();
        std::fs::create_dir(&theirs).unwrap();
        asked(SECRET, "README.md", Some("cannot judge"));
        asked(SPECS, "spec/a.spec", Some("cannot judge"));
    }
}

/// RR23-07: a guard in the person's own settings guards too: in the project's local ones that project, in the home's
/// every one. Each file a host runs hooks from is asked, where the host reads it.
#[specforge_test_macros::test(requirement = "FEATURE-013")]
fn a_guard_in_the_person_s_own_settings_guards_a_broken_project() {
    let wired = Wired::new();
    let root = wired.root();
    let beside = tempfile::tempdir().unwrap();
    let beside = std::fs::canonicalize(beside.path()).unwrap();
    let (broken, other) = (beside.join("broken"), beside.join("other"));
    for at in [&broken, &other] {
        write(&at.join("specforge.json"), "{");
    }
    // What a write of `at`'s spec answers in a session of the healthy project.
    let denies = |at: &Path, env: &[(&str, &Path)]| {
        let call = Call {
            cwd: Some(&root),
            process: &root,
            env,
        };
        let input = json!({"file_path": at.join("spec/a.spec"), "content": by_hand()});
        let (denied, said) = wired.asks("claude-code", SPECS, &call, "Write", &input);
        assert_eq!(denied, said.contains("cannot judge"), "{said}");
        denied
    };
    let line = |route: &str| format!("\"command\": \"specforge hook {route} --host x\"");
    let (guard, another) = (line(SPECS), line("gsd.write_guard"));
    assert!(!denies(&broken, &[]), "no guard is installed anywhere");

    let local = broken.join(".claude/settings.local.json");
    write(&local, &another);
    assert!(!denies(&broken, &[]), "another hook's line is not this one");
    write(&local, &guard);
    assert!(denies(&broken, &[]), "the project's local settings");
    assert!(!denies(&other, &[]), "guard no other project");
    std::fs::remove_file(&local).unwrap();
    std::fs::create_dir(&local).unwrap();
    assert!(denies(&broken, &[]), "local settings that cannot be read");
    std::fs::remove_dir(&local).unwrap();
    write(&broken.join(".codex/config.toml"), &guard);
    assert!(denies(&broken, &[]), "Codex reads hooks in its config too");
    std::fs::remove_file(broken.join(".codex/config.toml")).unwrap();

    let (home, moved) = (wired.project.home().to_path_buf(), beside.join("moved"));
    for (file, moved_by) in [
        (".claude/settings.json", Some("CLAUDE_CONFIG_DIR")),
        (".codex/hooks.json", Some("CODEX_HOME")),
        (".codex/config.toml", Some("CODEX_HOME")),
        (".cursor/hooks.json", None),
    ] {
        let at = home.join(file);
        write(&at, &another);
        assert!(!denies(&broken, &[]), "{file}: another hook");
        write(&at, &guard);
        for project in [&broken, &other] {
            assert!(denies(project, &[]), "{file}: every project");
        }
        if let Some(var) = moved_by {
            // The host reads them where its variable says, and nowhere else.
            let env: [(&str, &Path); 1] = [(var, &moved)];
            assert!(!denies(&broken, &env), "{file}: {var} names another folder");
            let there = moved.join(at.file_name().unwrap());
            write(&there, &guard);
            assert!(denies(&broken, &env), "{file}: {var}");
            std::fs::remove_file(&there).unwrap();
        }
        std::fs::remove_file(&at).unwrap();
        std::fs::create_dir(&at).unwrap();
        assert!(denies(&other, &[]), "{file} cannot be read");
        std::fs::remove_dir(&at).unwrap();
    }
    assert!(!denies(&broken, &[]), "no guard is left");
    // A healthy project's own answers are what they were.
    write(&home.join(".claude/settings.json"), &guard);
    let call = Call {
        cwd: Some(&root),
        process: &root,
        env: &[],
    };
    wired.guards("home", &call, true, Some(&root.join("spec/a.spec")));
}

/// A host's settings name a hook elsewhere than where they run it: a person's allowed commands are kept in the same file,
/// and so is a note. Only a line the host runs guards a project, or tells that a folder is one.
#[specforge_test_macros::test(requirement = "FEATURE-013")]
fn a_hook_that_settings_only_name_guards_nothing() {
    let wired = Wired::new();
    let root = wired.root();
    let beside = tempfile::tempdir().unwrap();
    let beside = std::fs::canonicalize(beside.path()).unwrap();
    let run = "specforge hook core.spec_guard --host claude-code --event pre_tool";
    let secret = "specforge hook gsd.secret_read_guard --host claude-code --event pre_tool";
    let named = json!({"permissions": {"allow": [format!("Bash({run}:*)"), format!("Bash({secret})")]},
        "env": {"NOTE": run}, "hooks": {"PreToolUse": [{"matcher": run, "hooks": [{"command": "ls", "if": secret}]}]}});
    let runs = json!({"hooks": {"PreToolUse": [{"matcher": "Write",
        "hooks": [{"type": "command", "command": run}, {"type": "command", "command": secret}]}]}});
    let broken = beside.join("broken");
    write(&broken.join("specforge.json"), "{");
    // No project at all, and none of ours: a person let the agent run a hook by hand there once.
    let plain = beside.join("plain");
    write(&plain.join("README.md"), "hello\n");
    let local = ".claude/settings.local.json";
    let denies = |cwd: &Path, tool: &str, input: Value| {
        let call = Call {
            cwd: Some(cwd),
            process: cwd,
            env: &[],
        };
        let route = if tool == "Bash" { SECRET } else { SPECS };
        wired.asks("claude-code", route, &call, tool, &input).0
    };
    let a_write = || json!({"file_path": broken.join("spec/a.spec"), "content": by_hand()});
    let a_read = || json!({"command": "ls"});
    // what a handler tells a person or a model, and one that starts no program
    let told = json!({"hooks": {"description": run, "PreToolUse": [{"hooks": [
        {"type": "command", "command": "ls", "statusMessage": run, "env": {"command": run}},
        {"type": "prompt", "prompt": secret, "command": run}]}]}});
    for text in [
        named.to_string(),
        told.to_string(),
        format!("\u{feff}{named}"),
        named.to_string().replace(' ', "\\u0020"),
    ] {
        for at in [
            broken.join(local),
            wired.project.home().join(local.replace(".local", "")),
        ] {
            write(&at, &text);
            assert!(
                !denies(&root, "Write", a_write()),
                "{}: {text}",
                at.display()
            );
            std::fs::remove_file(&at).unwrap();
        }
        write(&plain.join(local), &text);
        assert!(!denies(&plain, "Bash", a_read()), "{text}");
    }
    // The same line where the host runs it, however JSON spells it; and a file that is no JSON, read as text.
    for text in [
        runs.to_string(),
        format!("\u{feff}{runs}"),
        runs.to_string().replace(' ', "\\u0020"),
        format!("// mine\n{runs}"),
        json!({"hooks": {"PreToolUse": [{"hooks": [{"command": "sh", "args": ["-c", run]}]}]}})
            .to_string(),
        json!({"hooks": {"PreToolUse": [{"hooks": [{"command": ["sh", "-c", run]}]}]}}).to_string(),
    ] {
        write(&broken.join(local), &text);
        assert!(denies(&root, "Write", a_write()), "{text}");
    }
}

/// The person's own settings guard every project and are no project's: the folder above them, whatever link it is
/// reached through, is not a project that lost its `specforge.json`.
#[cfg(unix)]
#[specforge_test_macros::test(requirement = "FEATURE-013")]
fn the_person_s_own_settings_make_no_project_of_the_folder_above_them() {
    let wired = Wired::new();
    let at = tempfile::tempdir().unwrap();
    let at = std::fs::canonicalize(at.path()).unwrap();
    let (home, link, work) = (at.join("home"), at.join("me"), at.join("work"));
    let guard = format!("{{\"hooks\": [{{\"command\": \"specforge hook {SPECS} --host x\"}}]}}");
    for folder in [&home, &work] {
        write(&folder.join(".claude/settings.json"), &guard);
        write(&folder.join("notes/README.md"), "hello\n");
        write(&folder.join("broken/specforge.json"), "{");
    }
    std::os::unix::fs::symlink(&home, &link).unwrap();
    let moved = work.join(".claude");
    let envs: [(&Path, &[(&str, &Path)]); 3] = [
        (&home, &[("HOME", &home)]),
        (&home, &[("HOME", &link)]),
        (&work, &[("HOME", &link), ("CLAUDE_CONFIG_DIR", &moved)]),
    ];
    for (folder, env) in envs {
        for (name, denies) in [("notes", false), ("broken", true)] {
            let cwd = folder.join(name);
            let call = Call {
                cwd: Some(&cwd),
                process: &cwd,
                env,
            };
            let input = json!({"file_path": cwd.join("spec/a.spec"), "content": by_hand()});
            let (denied, said) = wired.asks("claude-code", SPECS, &call, "Write", &input);
            assert_eq!(denied, denies, "{env:?}: {name}: {said}");
        }
    }
}

/// D-38(5): local settings that hold a guard say whose line runs and that a folder is a project, as the shared ones do.
#[specforge_test_macros::test(requirement = "FEATURE-013")]
fn a_project_guarded_by_its_local_settings_alone_is_found_by_them() {
    let wired = Wired::new();
    let root = wired.root();
    let shared = root.join(".claude/settings.json");
    std::fs::rename(&shared, root.join(".claude/settings.local.json")).unwrap();
    let elsewhere = tempfile::tempdir().unwrap();
    let elsewhere = std::fs::canonicalize(elsewhere.path()).unwrap();
    // No host variable: the hook's process stayed in the project, the event's folder left it.
    let call = Call {
        cwd: Some(&elsewhere),
        process: &root,
        env: &[],
    };
    let input = json!({"command": "cat .env"});
    let (denied, said) = wired.asks("claude-code", SECRET, &call, "Bash", &input);
    assert!(denied, "{said}");
    // Its `specforge.json` and install's record are gone: the line in the local settings is what tells it.
    std::fs::remove_file(root.join("specforge.json")).unwrap();
    std::fs::remove_dir_all(root.join(".specforge")).unwrap();
    let call = Call {
        cwd: Some(&root),
        ..call
    };
    let (denied, said) = wired.asks("claude-code", SECRET, &call, "Bash", &input);
    assert!(denied && said.contains("specforge.json"), "{said}");
}

/// RR22-06: from a worktree judged as its main checkout, each file is judged on its own text.
#[specforge_test_macros::test(requirement = "FEATURE-013")]
fn a_guard_reads_the_file_the_call_names() {
    let wired = Wired::new();
    let root = wired.root();
    let tree = root.join(".wt/in");
    let git = root.join(".git/worktrees/in");
    write(&tree.join(".git"), &format!("gitdir: {}\n", git.display()));
    write(
        &git.join("gitdir"),
        &format!("{}\n", tree.join(".git").display()),
    );
    write(
        &tree.join("spec/a.spec"),
        &CLEAN.replace("tier v1", "tier v2"),
    );
    let main = root.join("spec/a.spec").display().to_string();
    let own = tree.join("spec/a.spec").display().to_string();
    let patch = |files: &[(&str, &str, &str)]| {
        let sections = files.iter().map(|(file, old, new)| {
            format!("*** Update File: {file}\n@@\n-  {old}\n+  {old}\n+  {new}\n")
        });
        let sections: String = sections.collect();
        format!("*** Begin Patch\n{sections}*** End Patch\n")
    };
    let hand = "status complete";
    let fine = "// a note";
    for from in [&tree, &root] {
        let call = Call {
            cwd: Some(from),
            process: from,
            env: &[],
        };
        for (file, tier) in [(&main, "tier v1"), (&own, "tier v2")] {
            for (added, denies) in [(hand, true), (fine, false)] {
                let edit = json!({"file_path": file, "old_string": tier,
                                  "new_string": format!("{tier}\n  {added}")});
                for host in ["claude-code", "cursor"] {
                    let (denied, said) = wired.asks(host, SPECS, &call, "Edit", &edit);
                    assert_eq!(denied, denies, "{host}: {file}: {added}: {said}");
                }
                let patch = json!({ "command": patch(&[(file, tier, added)]) });
                let (denied, said) = wired.asks("codex", SPECS, &call, "apply_patch", &patch);
                assert_eq!(denied, denies, "{file}: {added}: {said}");
            }
        }
        for (one, two, denies) in [(hand, fine, true), (fine, hand, true), (fine, fine, false)] {
            let both = patch(&[(&main, "tier v1", one), (&own, "tier v2", two)]);
            let (denied, said) = wired.asks(
                "codex",
                SPECS,
                &call,
                "apply_patch",
                &json!({ "command": both }),
            );
            assert_eq!(denied, denies, "{one}, {two}: {said}");
        }
    }
}
