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
    // One whose file is refused cannot say: its files are held, but for the way out.
    write(&root.join("plain/specforge.json"), "{");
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
