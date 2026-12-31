//! `specforge hook` in a project that cannot say what it declares (D-35(3)): which write is the way out, and what a route
//! no loaded extension declares answers.

use serde_json::{Value, json};
use specforge_common::codes;
use specforge_test_macros::test as specforge_test;

use super::{Hooked, hook, install, project};
use specforge_project::testing::{CORE, TestProject};

const GUARD: [&str; 6] = [
    "--event",
    "pre_tool",
    "--on-failure",
    "deny",
    "--tools",
    "write,edit",
];

/// The guard of writes' answer to a write of `paths`.
fn write(project: &TestProject, paths: &[&str]) -> Hooked {
    let event = json!({"hook_event_name": "PreToolUse", "cwd": project.root(), "tool_name": "Write",
        "tool_input": {"paths": paths, "content": "x"}});
    hook(project, "t.write_guard", "claude-code", &GUARD, &event)
}

fn denies(run: &Hooked) -> bool {
    assert_eq!(run.out.code, 0, "{}", run.out.stderr);
    run.out.stdout.contains("\"deny\"")
}

fn broken() -> TestProject {
    let project = project(json!({}), json!({}));
    assert_eq!(install(&project, &["claude-code"], &[]).code, 0);
    project.write("specforge.json", "{");
    project
}

#[cfg(unix)]
#[specforge_test(requirement = "FEATURE-013")]
fn a_broken_project_lets_through_a_write_of_its_own_file_alone() {
    let project = broken();
    let elsewhere = tempfile::tempdir().unwrap();
    std::fs::create_dir(elsewhere.path().join("in")).unwrap();
    std::fs::create_dir(project.root().join("sub")).unwrap();
    let link = |to: &std::path::Path, name: &str| {
        std::os::unix::fs::symlink(to, project.root().join(name)).unwrap();
    };
    link(&elsewhere.path().join("in"), "out");
    link(std::path::Path::new("specforge.json"), "link.json");
    link(&project.root().join("src.txt"), "other.json");
    let absolute = project.root().join("specforge.json");
    let absolute = absolute.to_str().unwrap();
    for (paths, denied) in [
        (&["specforge.json"][..], false),
        (&[absolute], false),
        (&["sub/../specforge.json"], false),
        (&["link.json"], false),
        (&["specforge.json", "specforge.json"], false),
        // Through a link out of the project, `..` is the directory beside where it lands.
        (&["out/../specforge.json"], true),
        (&["sub/specforge.json"], true),
        (&["other.json"], true),
        (&["specforge.json", "src/a.txt"], true),
        (&["src/a.txt"], true),
        (&[], true),
    ] {
        let run = write(&project, paths);
        assert_eq!(denies(&run), denied, "{paths:?}: {}", run.out.stdout);
        assert!(run.exports.is_empty(), "no extension loaded");
        if denied {
            assert!(
                run.out.stdout.contains(&codes::E069.to_string()),
                "{}",
                run.out.stdout
            );
            assert!(run.out.stdout.contains(absolute), "{}", run.out.stdout);
        }
    }
    // Its own file is a link to another: the write lands there, and is no way out.
    std::fs::remove_file(absolute).unwrap();
    link(&elsewhere.path().join("in/a.json"), "specforge.json");
    assert!(denies(&write(&project, &["specforge.json"])));
}

/// A route no extension declares: in a healthy project no hook is known to object; in one whose extension did not load
/// the installed policy answers.
#[specforge_test(requirement = "FEATURE-013")]
fn an_undeclared_route_answers_by_the_line_only_where_the_project_is_broken() {
    let project = project(json!({}), json!({}));
    let ask = |route: &str, policy: &[&str]| {
        let args = [&["--event", "pre_tool"][..], policy].concat();
        let event = json!({"hook_event_name": "PreToolUse", "cwd": project.root(), "tool_name": "Bash",
            "tool_input": {"command": "ls"}});
        denies(&hook(&project, route, "claude-code", &args, &event))
    };
    let policies = [
        &["--on-failure", "deny"][..],
        &["--on-failure", "allow"],
        &[],
    ];
    assert_eq!(policies.map(|p| ask("t.nobody", p)), [false; 3]);
    project.config_edit(|config| {
        let entries = config["extensions"].as_array_mut().unwrap();
        entries.retain(|entry| entry != CORE);
        entries.push(format!("{CORE}=none.wasm").into());
    });
    assert_eq!(
        policies.map(|p| ask("t.write_guard", p)),
        [true, false, true]
    );
    // A person's commands cannot be told from an agent's: the host's own guard denies.
    assert!(ask("core.human_guard", &["--on-failure", "deny"]));
}

/// A project under another one, its `specforge.json` gone, is not the outer project's: its hooks deny. A linked worktree
/// that never had one is its main checkout's.
#[specforge_test(requirement = "FEATURE-013")]
fn a_missing_file_is_the_outer_project_s_only_in_a_linked_worktree() {
    let project = project(json!({}), json!({}));
    assert_eq!(install(&project, &["claude-code"], &[]).code, 0);
    let settings = std::fs::read(project.root().join(".claude/settings.json")).unwrap();
    let inner = project.root().join("trees/a");
    std::fs::create_dir_all(inner.join(".claude")).unwrap();
    std::fs::write(inner.join(".claude/settings.json"), settings).unwrap();
    let ask = || {
        let event = json!({"hook_event_name": "PreToolUse", "cwd": inner, "tool_name": "Bash",
            "tool_input": {"command": "ls"}});
        let args = ["--event", "pre_tool", "--on-failure", "deny"];
        denies(&hook(&project, "t.nobody", "claude-code", &args, &event))
    };
    assert!(ask());
    let main = project.root().join(".git/worktrees/a");
    std::fs::write(inner.join(".git"), format!("gitdir: {}\n", main.display())).unwrap();
    assert!(ask(), "a `.git` the main checkout does not name back");
    std::fs::create_dir_all(&main).unwrap();
    let back = format!("{}\n", inner.join(".git").display());
    std::fs::write(main.join("gitdir"), back).unwrap();
    assert!(
        !ask(),
        "the main checkout's project loads whole and declares no such route"
    );
}

/// An event that runs after its action is let through by a line without a policy: a deny there stops nothing.
#[specforge_test(requirement = "FEATURE-013")]
fn an_old_line_denies_only_before_an_action() {
    let project = broken();
    let ask = |event: &str, given: Value| {
        denies(&hook(
            &project,
            "t.any",
            "claude-code",
            &["--event", event],
            &given,
        ))
    };
    let tool = |name: &str| json!({"hook_event_name": name, "cwd": project.root(), "tool_name": "Bash", "tool_input": {"command": "ls"}});
    assert!(ask("pre_tool", tool("PreToolUse")));
    assert!(!ask("post_tool", tool("PostToolUse")));
}
