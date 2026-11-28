//! A broad todo app typed by `@test/vocabulary` and `@test/testing`: behaviors with defaults, block fields and verify
//! lines, events, invariants (one an expression), a port with methods, types (one a union, the rest bodies with
//! annotated members), a decision, a failure mode and a feature, over eight files. The typed-edit replay and the
//! "every block" tests run on it as well as on `examples/todo-app`, which holds two kinds.

use crate::vocabulary::{TESTING, testing};
use specforge_project::testing::TestProject;

const FILES: [(&str, &str); 8] = [
    (
        "spec/main.spec",
        "spec \"todo-app\" {\n  version \"0.1.0\"\n}\n",
    ),
    (
        "spec/behaviors/task.spec",
        r#"use "events/task"
use "features/task_management"
use "invariants/task"
use "ports/task_repository"
use "types/task"

defaults behavior {
  ports    [TaskRepository]
  features [task_management]
}

behavior create_task "Create a Task" {
  category   command
  invariants [task_id_uniqueness]
  types      [Task, CreateTaskCommand, InvalidTitleError]
  produces   [task_created]
  requires {
    title_given "A title is given"
  }
  contract   """
    When a CreateTaskCommand is received, the system MUST reject an empty or
    whitespace-only title with InvalidTitleError, otherwise it MUST persist a
    new Task with status `open` and a unique id, then emit a task_created event.
  """
  verify unit "empty title is rejected"
  verify unit "valid title creates an open task"
  verify integration "created task is retrievable by id"
}

behavior complete_task "Complete a Task" {
  category   command
  invariants [completed_implies_timestamp]
  types      [Task, CompleteTaskCommand, TaskNotFoundError]
  produces   [task_completed]
  ensures {
    stamped "The task carries its completion time"
  }
  contract   """
    When a CompleteTaskCommand is received for an existing task, the system MUST
    set the task status to `done` and emit a task_completed event.
  """
  verify unit "completing an unknown task returns TaskNotFoundError"
  verify integration "task_completed event fires once per completion"
}

behavior list_tasks "List Tasks by Status" {
  category query
  types    [Task, TaskStatus]
  contract "When given a TaskStatus filter, the system MUST return all tasks with that status."
  verify unit "listing open tasks excludes done tasks"
}
"#,
    ),
    (
        "spec/events/task.spec",
        r#"use "types/task"

event task_created "Task Created" {
  payload  TaskCreatedPayload
  category domain
}

event task_completed "Task Completed" {
  payload  TaskCompletedPayload
  category domain
}
"#,
    ),
    (
        "spec/features/task_management.spec",
        "feature task_management \"Task Management\" {\n  \
         problem \"Users need to capture, track, and complete their work items.\"\n}\n",
    ),
    (
        "spec/governance/decisions.spec",
        r#"use "invariants/task"

decision sqlite_storage "SQLite for local storage" {
  status       accepted
  context      """
    The todo CLI is single-user and local-first. We need durable storage
    without running a server.
  """
  decision     "Use an embedded SQLite database file in the user's config directory."
  consequences [
    "Zero-config persistence",
    "No concurrent multi-writer support",
  ]
}

failure_mode lost_task "Task acknowledged but not persisted" {
  invariant task_id_uniqueness
  severity  high
  cause     "Process killed between in-memory insert and disk flush"
  effect    "User believes a task was saved but it disappears on restart"
  rpn       40
  verify unit "a killed write loses no acknowledged task"
}
"#,
    ),
    (
        "spec/invariants/task.spec",
        r#"invariant task_id_uniqueness "Task ID Uniqueness" {
  guarantee "No two tasks may share the same id."
  risk      medium
}

invariant completed_implies_timestamp "Completed Tasks Have a Timestamp" {
  guarantee """
    A task with status `done` MUST have a non-null completedAt timestamp.
  """
  expression "status == done implies completedAt != null"
  risk       low
}
"#,
    ),
    (
        "spec/ports/task_repository.spec",
        r#"use "types/task"

port TaskRepository "Persistence boundary for tasks" {
  direction outbound
  method create(cmd: CreateTaskCommand) -> Result<Task, InvalidTitleError>
  method complete(cmd: CompleteTaskCommand) -> Result<Task, TaskNotFoundError>
  method list(status: TaskStatus) -> Task[]
  verify integration "TaskRepository contract is satisfied by the SQLite adapter"
}
"#,
    ),
    (
        "spec/types/task.spec",
        r#"type Task "A unit of work the user wants to track" {
  id          string    @readonly @unique
  title       string
  description string    @optional
  status      TaskStatus
  completedAt timestamp @optional
  verify unit "completedAt is set exactly when status is done"
}

type TaskStatus "The states a task can be in." = open | in_progress | done

type CreateTaskCommand "Command payload for creating a task." {
  title string
  verify unit "rejects a blank title"
}

type CompleteTaskCommand "Command payload for completing a task." {
  taskId string
}

type TaskNotFoundError "Error returned when a task id does not resolve." {
  _tag   "TaskNotFoundError" @literal
  taskId string
}

type InvalidTitleError "Error returned when a title fails validation." {
  _tag   "InvalidTitleError" @literal
  reason string
}

type TaskCreatedPayload "Event payload carried when a task is created." {
  taskId string @readonly
  title  string
}

type TaskCompletedPayload "Event payload carried when a task is completed." {
  taskId      string @readonly
  completedAt timestamp
}
"#,
    ),
];

/// The typed todo app, served [`testing`]; it compiles with no error or warning.
pub fn typed_todo() -> TestProject {
    let project = TestProject::new()
        .enabling(TESTING)
        .config(|c| c["spec_root"] = "spec".into())
        .files(&FILES)
        .serving(testing());
    let loud: Vec<_> = project
        .compile()
        .diagnostics()
        .into_iter()
        .filter(|d| d.severity != specforge_common::Severity::Info)
        .collect();
    assert!(loud.is_empty(), "the typed todo app is clean: {loud:?}");
    project
}

/// `examples/todo-app`, read where it lives: seven requirements and a decision on `@gsd/core`.
pub fn todo_example() -> TestProject {
    TestProject::copy_of(specforge_repo_root::repo_root().join("examples/todo-app"))
}
