// The todo-app's tests, run against the task model in task.rs. Each names the requirement it proves in
// `spec/project.spec` with `#[specforge_test(requirement = "...")]`.
// `specforge collect --runner rust-source` reads those names,
// `specforge collect --runner rust-test` reads their nextest run, and each
// requirement's computed `proof` answers from both.
//
// Loop: cargo nextest run -> specforge collect -> specforge export
// --kinds requirement -> specforge trace <requirement>.

use crate::task::{InvalidTitleError, Status, Tasks};
use specforge_test::prelude::*;

// -- TASK-01: create a task -------------------------------------------------

#[specforge_test(requirement = "TASK-01")]
fn empty_title_is_rejected() {
    let mut tasks = Tasks::default();
    assert_eq!(tasks.create(""), Err(InvalidTitleError));
    assert_eq!(
        tasks.create("  \t "),
        Err(InvalidTitleError),
        "whitespace only"
    );
    assert!(tasks.with_status(Status::Open).is_empty());
}

#[specforge_test(requirement = "TASK-01")]
fn valid_title_creates_an_open_task() {
    let mut tasks = Tasks::default();
    let id = tasks.create("buy milk").unwrap();
    let task = tasks.get(id).unwrap();
    assert_eq!(task.status, Status::Open);
    assert_eq!(task.title, "buy milk");
}

// -- TASK-02: complete a task -----------------------------------------------

#[specforge_test(requirement = "TASK-02")]
fn completing_a_task_sets_status_to_done() {
    let mut tasks = Tasks::default();
    let id = tasks.create("buy milk").unwrap();
    tasks.complete(id, 1);
    assert_eq!(tasks.get(id).unwrap().status, Status::Done);
}

#[specforge_test(requirement = "TASK-02")]
fn task_completed_event_fires_once_per_completion() {
    let mut tasks = Tasks::default();
    let (a, b) = (tasks.create("a").unwrap(), tasks.create("b").unwrap());
    tasks.complete(a, 1);
    tasks.complete(b, 2);
    assert_eq!(tasks.completed_events, [a, b], "one event per completion");
}

// -- TASK-03: list open tasks -----------------------------------------------

#[specforge_test(requirement = "TASK-03")]
fn listing_open_tasks_excludes_done_tasks() {
    let mut tasks = Tasks::default();
    let ids: Vec<usize> = ["a", "b", "c"].map(|t| tasks.create(t).unwrap()).into();
    tasks.complete(ids[1], 1);
    let open: Vec<usize> = tasks
        .with_status(Status::Open)
        .iter()
        .map(|t| t.id)
        .collect();
    assert_eq!(open, [ids[0], ids[2]]);
}

// -- invariants -------------------------------------------------------------

#[specforge_test(requirement = "INVARIANT-02")]
fn concurrent_task_creation_never_produces_duplicate_ids() {
    let tasks = std::sync::Mutex::new(Tasks::default());
    let ids: Vec<usize> = std::thread::scope(|s| {
        let workers: Vec<_> = (0..4)
            .map(|_| {
                s.spawn(|| {
                    (0..25)
                        .map(|_| tasks.lock().unwrap().create("t").unwrap())
                        .collect::<Vec<_>>()
                })
            })
            .collect();
        workers
            .into_iter()
            .flat_map(|w| w.join().unwrap())
            .collect()
    });
    let unique: std::collections::HashSet<_> = ids.iter().collect();
    assert_eq!((ids.len(), unique.len()), (100, 100), "ids must be unique");
}

#[specforge_test(requirement = "INVARIANT-01")]
fn completing_a_task_sets_completed_at() {
    let mut tasks = Tasks::default();
    let id = tasks.create("buy milk").unwrap();
    assert_eq!(
        tasks.get(id).unwrap().completed_at,
        None,
        "open: no timestamp"
    );
    tasks.complete(id, 42);
    assert_eq!(
        tasks.get(id).unwrap().completed_at,
        Some(42),
        "done: a timestamp"
    );
    tasks.reopen(id);
    let task = tasks.get(id).unwrap();
    assert_eq!(
        (task.status, task.completed_at),
        (Status::Open, None),
        "reopened: none"
    );
}
