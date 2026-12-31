//! `specforge hook`'s exit codes: exit 2 is the hook's own deny, so the binary's refusals are exit 1.

use std::io::Read as _;
use std::time::{Duration, Instant};

use crate::support::{Cli, TestProject};

#[specforge_test_macros::test(requirement = "FEATURE-013")]
fn a_usage_error_under_hook_exits_1() {
    let dir = TestProject::new();
    let run = Cli::on(&dir).run(&[
        "hook",
        "t.x",
        "--host",
        "claude-code",
        "--event",
        "pre_tool",
        "--bogus",
    ]);
    run.exits(1);
}

/// A host that never closes the hook's stdin gets the hook's own failure policy after 3 s (upstream's stdin timer,
/// #5784): the secret guard denies, in Claude Code's protocol a `permissionDecision` on stdout and exit 0.
#[specforge_test_macros::test(requirement = "FEATURE-013")]
fn a_hook_whose_stdin_never_closes_denies_after_its_deadline() {
    let project = TestProject::new().enabling(&["@gsd/core"]);
    let args = [
        "hook",
        "gsd.secret_read_guard",
        "--host",
        "claude-code",
        "--event",
        "pre_tool",
        "--tools",
        "shell",
    ];
    // The warm-up compiles the guard, so the held call below measures only the deadline.
    let event = serde_json::json!({
        "hook_event_name": "PreToolUse",
        "session_id": "s1",
        "cwd": project.root(),
        "tool_name": "Bash",
        "tool_input": {"command": "ls"},
    });
    Cli::on(&project)
        .stdin(event.to_string())
        .bare(&args)
        .exits(0);

    let mut child = Cli::on(&project).start(&args);
    let _held = child.stdin.take().expect("piped stdin");
    let started = Instant::now();
    let status = loop {
        if let Some(status) = child.try_wait().expect("poll the hook") {
            break status;
        }
        if started.elapsed() > Duration::from_secs(10) {
            let _ = child.kill();
            let _ = child.wait();
            panic!("the hook waited on stdin past its deadline");
        }
        std::thread::sleep(Duration::from_millis(100));
    };
    let elapsed = started.elapsed();
    eprintln!("the held call answered after {elapsed:?}");
    let mut stdout = String::new();
    child
        .stdout
        .take()
        .expect("piped stdout")
        .read_to_string(&mut stdout)
        .expect("read stdout");
    assert!(elapsed >= Duration::from_secs(3), "{elapsed:?}: {stdout}");
    assert_eq!(status.code(), Some(0), "{stdout}");
    assert!(
        stdout.contains("\"permissionDecision\":\"deny\""),
        "{stdout}"
    );
    assert!(
        stdout.contains("stdin was not closed within 3 s"),
        "{stdout}"
    );
}
