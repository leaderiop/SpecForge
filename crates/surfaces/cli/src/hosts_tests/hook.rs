//! `specforge hook`: filtered before anything is loaded, and answered in each host's own protocol.

use serde_json::json;
use specforge_test_macros::test as specforge_test;

use super::{hook, project};

#[specforge_test(requirement = "FEATURE-013")]
fn a_hook_that_does_not_match_exits_before_loading() {
    let project = project(json!({}), json!({}));
    let read = json!({"hook_event_name": "PreToolUse", "tool_name": "Read", "session_id": "s1",
                      "cwd": project.root(), "tool_input": {"file_path": project.root().join("m.spec")}});
    let run = hook(
        &project,
        "t.write_guard",
        "claude-code",
        &["--event", "pre_tool", "--tools", "write"],
        &read,
    );
    assert_eq!(run.out.code, 0);
    assert!(
        run.exports.is_empty(),
        "no component was loaded: {:?}",
        run.exports
    );
    assert!(run.out.stderr.is_empty(), "{}", run.out.stderr);
}

#[specforge_test(requirement = "FEATURE-013")]
fn a_guard_hook_denies_on_claude_code_codex_and_cursor() {
    let project = project(json!({}), json!({}));
    let file = project.root().join("m.spec");
    let write = |event: &str| {
        json!({"hook_event_name": event, "tool_name": "Write", "session_id": "s1", "cwd": project.root(),
               "tool_input": {"file_path": file, "content": "x"}})
    };
    for (host, event) in [("claude-code", "PreToolUse"), ("codex", "PreToolUse")] {
        let run = hook(
            &project,
            "t.write_guard",
            host,
            &["--event", "pre_tool", "--tools", "write"],
            &write(event),
        );
        assert_eq!(run.out.code, 0, "{host}: {}", run.out.stderr);
        let reply = run.out.json();
        assert_eq!(
            reply["hookSpecificOutput"]["hookEventName"], "PreToolUse",
            "{host}: {reply}"
        );
        assert_eq!(
            reply["hookSpecificOutput"]["permissionDecision"], "deny",
            "{host}: {reply}"
        );
        assert!(
            reply["hookSpecificOutput"]["permissionDecisionReason"]
                .as_str()
                .unwrap()
                .contains("shrink")
        );
    }
    let run = hook(
        &project,
        "t.write_guard",
        "cursor",
        &["--event", "pre_tool", "--tools", "write"],
        &write("preToolUse"),
    );
    let reply = run.out.json();
    assert_eq!(reply["permission"], "deny", "{reply}");
    assert!(
        reply["agent_message"].as_str().unwrap().contains("shrink"),
        "{reply}"
    );
}

#[specforge_test(requirement = "FEATURE-013")]
fn a_hook_that_reads_no_graph_runs_without_a_compile() {
    let project = project(json!({}), json!({}));
    let write = json!({"hook_event_name": "PreToolUse", "tool_name": "Write", "session_id": "s1",
                       "cwd": project.root(),
                       "tool_input": {"file_path": project.root().join("m.spec"), "content": "x"}});
    let run = hook(
        &project,
        "t.write_guard",
        "claude-code",
        &["--event", "pre_tool", "--tools", "write"],
        &write,
    );
    let reply = run.out.json();
    assert_eq!(
        reply["hookSpecificOutput"]["permissionDecision"], "deny",
        "{reply}"
    );
    assert_eq!(run.passes, 0, "the project was compiled: {:?}", run.exports);
    let status = json!({"model": {"display_name": "M"}, "cwd": project.root()});
    let run = hook(
        &project,
        "t.statusline",
        "claude-code",
        &["--event", "statusline"],
        &status,
    );
    assert!(run.passes >= 1, "a graph-reading hook compiles the project");
}

#[specforge_test(requirement = "FEATURE-013")]
fn an_unreadable_event_applies_the_failure_policy() {
    let project = project(json!({}), json!({}));
    let over = vec![b' '; crate::hook::STDIN_LIMIT as usize + 1];
    let denied = |route: &str, stdin: &[u8]| {
        let run = super::hook_bytes(
            &project,
            route,
            "claude-code",
            &["--event", "pre_tool", "--tools", "write"],
            stdin,
        );
        assert_eq!(run.out.code, 0, "{}", run.out.stderr);
        run.out.stdout.contains("\"deny\"")
    };
    // The spec guard and a hook declared on_failure deny fail closed; a route the project does not declare allows.
    assert!(denied("core.spec_guard", &over));
    assert!(denied("core.spec_guard", b"{ not json"));
    assert!(denied("t.write_guard", &over));
    assert!(!denied("t.nobody", &over));
    // The human guard is a deny-policy route too.
    let run = super::hook_bytes(
        &project,
        "core.human_guard",
        "claude-code",
        &["--event", "pre_tool", "--tools", "shell"],
        &over,
    );
    assert!(run.out.stdout.contains("\"deny\""), "{}", run.out.stdout);
}

/// A thread the OS refuses for the stdin read is an unreadable event, never a panic (exit 101, which a host takes as a
/// non-blocking error and lets the call through): a deny-policy hook denies and names why.
#[specforge_test(requirement = "FEATURE-013")]
fn a_refused_stdin_thread_fails_closed() {
    let stdin = crate::hook::read_stdin(|_| Err(std::io::Error::other("injected: no thread")));
    let why = stdin.clone().expect_err("no thread read stdin");
    assert!(why.contains("injected: no thread"), "{why}");
    let project = project(json!({}), json!({}));
    let run = super::hook_read(
        &project,
        "t.write_guard",
        "claude-code",
        &["--event", "pre_tool", "--tools", "write"],
        stdin,
    );
    assert_eq!(run.out.code, 0, "{}", run.out.stderr);
    assert!(run.out.stdout.contains("\"deny\""), "{}", run.out.stdout);
    assert!(
        run.out.stderr.contains("injected: no thread"),
        "{}",
        run.out.stderr
    );
}

#[cfg(unix)]
#[specforge_test(requirement = "FEATURE-013")]
fn a_hook_is_told_the_real_path_and_toplevel_of_an_outside_path() {
    let project = project(json!({}), json!({}));
    let root = project.root().to_path_buf();
    let other = tempfile::tempdir().unwrap();
    let other_root = std::fs::canonicalize(other.path()).unwrap();
    std::fs::create_dir_all(other_root.join("src")).unwrap();
    specforge_git::testing::Repo::init(&root).commit("init");
    specforge_git::testing::Repo::init(&other_root);
    std::os::unix::fs::symlink(other_root.join("src"), root.join("mainsrc")).unwrap();
    let project = project.with_git(std::sync::Arc::new(specforge_git::Gix::default()));
    let canonical_root = std::fs::canonicalize(&root).unwrap();
    let write = |file: &std::path::Path| {
        json!({"hook_event_name": "PreToolUse", "tool_name": "Write", "session_id": "s1", "cwd": root,
               "tool_input": {"file_path": file, "content": "x"}})
    };
    let run = hook(
        &project,
        "t.write_guard",
        "claude-code",
        &["--event", "pre_tool", "--tools", "write"],
        &write(&root.join("mainsrc/a.ts")),
    );
    let input = run.input.expect("the guard was called");
    let path = &input["paths"][0];
    assert_eq!(path["in_project"], false, "{path}");
    assert_eq!(
        path["path"],
        root.join("mainsrc/a.ts").display().to_string()
    );
    assert_eq!(
        path["real"],
        other_root.join("src/a.ts").display().to_string()
    );
    assert_eq!(path["toplevel"], other_root.display().to_string());
    assert_eq!(
        input["git"]["toplevel"],
        canonical_root.display().to_string()
    );
    assert_eq!(input["git"]["branch"], "main");
    let run = hook(
        &project,
        "t.write_guard",
        "claude-code",
        &["--event", "pre_tool", "--tools", "write"],
        &write(&other_root.join(".git/config")),
    );
    let path = &run.input.unwrap()["paths"][0];
    assert_eq!(path["in_git_dir"], true, "{path}");
}

#[specforge_test(requirement = "FEATURE-013")]
fn a_file_changed_hook_fires_for_its_file_only() {
    let project = project(json!({}), json!({}));
    let args = ["--event", "file_changed", "--paths", "specforge.json"];
    let changed = |file: &str| {
        let event = json!({"hook_event_name": "FileChanged", "cwd": project.root(),
                           "file_path": project.root().join(file), "event": "change"});
        hook(&project, "t.settings_reload", "claude-code", &args, &event)
    };
    let run = changed("specforge.json");
    assert_eq!(run.out.code, 0, "{}", run.out.stderr);
    assert_eq!(
        run.out.json()["hookSpecificOutput"]["additionalContext"],
        "change specforge.json"
    );
    let run = changed("other.json");
    assert_eq!(run.out.stdout, "");
    assert!(run.exports.is_empty(), "{:?}", run.exports);
}

#[specforge_test(requirement = "FEATURE-013")]
fn an_unknown_event_exits_1() {
    let project = project(json!({}), json!({}));
    for (host, event) in [("claude-code", "nope"), ("nope", "pre_tool")] {
        let run = hook(
            &project,
            "t.write_guard",
            host,
            &["--event", event],
            &json!({}),
        );
        assert_eq!(run.out.code, 1, "{host} {event}");
        assert!(
            run.out.stderr.contains("unknown host"),
            "{}",
            run.out.stderr
        );
    }
}

#[specforge_test(requirement = "FEATURE-013")]
fn a_writing_hook_is_answered_over_a_compiled_project() {
    let project = project(json!({}), json!({}));
    let write = json!({"hook_event_name": "PostToolUse", "tool_name": "Write", "session_id": "s1",
                       "cwd": project.root(),
                       "tool_input": {"file_path": project.root().join("m.spec"), "content": "x"}});
    let run = hook(
        &project,
        "t.record_hook",
        "claude-code",
        &["--event", "post_tool", "--tools", "write", "--paths", "**"],
        &write,
    );
    assert_eq!(run.out.code, 0, "{}", run.out.stderr);
    assert!(
        run.passes >= 1,
        "a writing hook compiles: {:?}",
        run.exports
    );
    assert!(
        run.exports.iter().any(|e| e == "hook__record_hook"),
        "{:?}",
        run.exports
    );
}

#[specforge_test(requirement = "FEATURE-013")]
fn the_spec_guard_compiles_before_it_judges() {
    let project = project(json!({}), json!({}));
    let write = json!({"hook_event_name": "PreToolUse", "tool_name": "Write", "session_id": "s1",
        "cwd": project.root(),
        "tool_input": {"file_path": project.root().join("o.spec"),
                       "content": "override O1 \"Waive\" {\n  by \"agent\"\n  phase 03\n}\n"}});
    let run = hook(
        &project,
        "core.spec_guard",
        "claude-code",
        &[
            "--event",
            "pre_tool",
            "--tools",
            "write,edit",
            "--paths",
            "**/*.spec",
        ],
        &write,
    );
    assert!(
        run.passes >= 1,
        "the spec guard compiles: {:?}",
        run.exports
    );
    let reply = run.out.json();
    assert_eq!(
        reply["hookSpecificOutput"]["permissionDecision"], "deny",
        "{reply}"
    );
    assert!(reply.to_string().contains("written by a human"), "{reply}");
}

/// The gsd docs that say how long `specforge hook` waits for its host to close stdin say `STDIN_DEADLINE`: the
/// tracked release's backlog (the release `@gsd/core`'s manifest tracks) and ADR 0395 D5, read when the test runs.
#[specforge_test(requirement = "FEATURE-013")]
fn the_gsd_docs_state_the_stdin_deadline() {
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../../..");
    let read = |path: &str| {
        let path = format!("{root}/{path}");
        let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path}: {e}"));
        text.split_whitespace().collect::<Vec<_>>().join(" ")
    };
    let manifest = read("gsd/core/Cargo.toml");
    let version = manifest
        .split_once("tracks = \"gsd-core@")
        .and_then(|(_, rest)| rest.split('"').next())
        .expect("the release @gsd/core tracks");
    let adr = std::fs::read_dir(format!("{root}/docs/adr"))
        .expect("docs/adr")
        .filter_map(Result::ok)
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .find(|n| n.starts_with("0395-"))
        .expect("ADR 0395");
    let secs = crate::hook::STDIN_DEADLINE.as_secs();
    for (doc, stated) in [
        (
            format!("gsd/parity/backlog/v{version}.md"),
            format!("answers its failure policy after {secs} s"),
        ),
        (
            format!("docs/adr/{adr}"),
            format!("waits {secs} s, upstream's stdin timer"),
        ),
    ] {
        assert!(
            read(&doc).contains(&stated),
            "{doc} does not state \"{stated}\""
        );
    }
}
