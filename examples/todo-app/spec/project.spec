// todo-app: a small task app, specified as @gsd/core requirements. Its Rust tests in tests/ name the requirement
// they prove.

spec "todo-app" {
  version "0.1.0"
}

requirement FEATURE-01 "Task Management" {
  category "Feature"
  tier     v1
  text     """
    Users need to capture, track, and complete their work items.

    Create, complete, and list tasks backed by a durable repository.
  """
}

requirement INVARIANT-02 "Task ID Uniqueness" {
  text     "No two tasks may share the same id."
  category "Invariant"
  tier     v1
}

requirement INVARIANT-01 "Completed Tasks Have a Timestamp" {
  category "Invariant"
  tier     v1
  text     """
    A task with status `done` MUST have a non-null completedAt timestamp.
    A task that is not `done` MUST NOT have a completedAt timestamp.
  """
}

requirement PERFORMANCE-01 "Task creation is fast" {
  category "Performance"
  tier     v1
  text     """
    Creating a task must feel instant on the CLI.

    create_task p99 < 50ms on local SSD
  """
}

requirement TASK-01 "Create a task" {
  category "Tasks"
  tier     v1
  text     """
    Creating a task MUST reject an empty or whitespace-only title with
    InvalidTitleError; a valid title MUST create a new task with status `open`.
  """
}

requirement TASK-02 "Complete a task" {
  category "Tasks"
  tier     v1
  text     """
    Completing an existing task MUST set its status to `done` and emit a
    task_completed event, once per completion.
  """
}

requirement TASK-03 "List open tasks" {
  category "Tasks"
  tier     v1
  text     """
    Listing tasks by a status MUST return only the tasks with that status:
    listing open tasks excludes done tasks.
  """
}
