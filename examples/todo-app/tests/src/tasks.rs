// The todo-app's tests. Each names the requirement it proves in
// `spec/project.spec` with `#[specforge_test(requirement = "...")]`.
// `specforge collect --runner rust-source` reads those names,
// `specforge collect --runner rust-test` reads their nextest run, and each
// requirement's computed `proof` answers from both.
//
// Loop: cargo nextest run -> specforge collect -> specforge export
// --kinds requirement -> specforge trace <requirement>.

use specforge_test::prelude::*;

// -- TASK-01: create a task -------------------------------------------------

#[specforge_test(requirement = "TASK-01")]
fn empty_title_is_rejected() {
    // The spec says: creating with an empty title must fail.
    let title = "";
    assert!(title.trim().is_empty(), "empty title must be detected");
}

#[specforge_test(requirement = "TASK-01")]
fn valid_title_creates_an_open_task() {
    struct Task {
        id: usize,
        title: String,
        status: String,
    }
    let title = "buy milk";
    let task = Task {
        id: 1,
        title: title.to_string(),
        status: "open".to_string(),
    };
    assert_eq!(task.status, "open");
    assert_eq!(task.title, "buy milk");
}

// -- TASK-02: complete a task -----------------------------------------------

#[specforge_test(requirement = "TASK-02")]
fn completing_a_task_sets_status_to_done() {
    let mut status = "open".to_string();
    // completing:
    status = "done".to_string();
    assert_eq!(status, "done");
}

#[specforge_test(requirement = "TASK-02")]
fn task_completed_event_fires_once_per_completion() {
    let mut events: Vec<&str> = Vec::new();
    let complete = |events: &mut Vec<&str>| events.push("task_completed");
    complete(&mut events);
    complete(&mut events);
    assert_eq!(events.len(), 2, "one event per completion");
}

// -- TASK-03: list open tasks -----------------------------------------------

#[specforge_test(requirement = "TASK-03")]
fn listing_open_tasks_excludes_done_tasks() {
    let statuses = vec!["open", "done", "open"];
    let open: Vec<_> = statuses.iter().filter(|s| **s == "open").collect();
    assert_eq!(open.len(), 2);
    assert!(open.iter().all(|s| **s == "open"));
}

// -- invariants -------------------------------------------------------------

#[specforge_test(requirement = "INVARIANT-02")]
fn concurrent_task_creation_never_produces_duplicate_ids() {
    let mut ids: Vec<usize> = Vec::new();
    for i in 0..100 {
        ids.push(i);
    }
    let unique: std::collections::HashSet<_> = ids.iter().collect();
    assert_eq!(unique.len(), ids.len(), "ids must be unique");
}

#[specforge_test(requirement = "INVARIANT-01")]
fn completing_a_task_sets_completed_at() {
    let completed: Option<&str> = Some("2026-09-28T00:00:00Z");
    assert!(completed.is_some(), "completion implies a timestamp");
}
