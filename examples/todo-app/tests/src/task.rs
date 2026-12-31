// The todo-app's task model, kept tiny: what the tests in tasks.rs call, so each can fail.

/// A title that is empty or only whitespace.
#[derive(Debug, PartialEq, Eq)]
pub struct InvalidTitleError;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    Open,
    Done,
}

#[derive(Debug)]
pub struct Task {
    pub id: usize,
    pub title: String,
    pub status: Status,
    /// Set when the task is completed, cleared when it is reopened (INVARIANT-01).
    pub completed_at: Option<u64>,
}

/// The tasks, and the `task_completed` events emitted so far (the completed task's id).
#[derive(Default)]
pub struct Tasks {
    tasks: Vec<Task>,
    pub completed_events: Vec<usize>,
}

impl Tasks {
    /// A new open task, or `InvalidTitleError` for an empty or whitespace-only title.
    pub fn create(&mut self, title: &str) -> Result<usize, InvalidTitleError> {
        if title.trim().is_empty() {
            return Err(InvalidTitleError);
        }
        let id = self.tasks.len() + 1;
        self.tasks.push(Task {
            id,
            title: title.to_string(),
            status: Status::Open,
            completed_at: None,
        });
        Ok(id)
    }

    pub fn get(&self, id: usize) -> Option<&Task> {
        self.tasks.iter().find(|t| t.id == id)
    }

    /// Mark the task done at `now` and emit one `task_completed` event.
    pub fn complete(&mut self, id: usize, now: u64) {
        let task = self.tasks.iter_mut().find(|t| t.id == id).expect("a task");
        task.status = Status::Done;
        task.completed_at = Some(now);
        self.completed_events.push(id);
    }

    /// Mark the task open again.
    pub fn reopen(&mut self, id: usize) {
        let task = self.tasks.iter_mut().find(|t| t.id == id).expect("a task");
        task.status = Status::Open;
        task.completed_at = None;
    }

    pub fn with_status(&self, status: Status) -> Vec<&Task> {
        self.tasks.iter().filter(|t| t.status == status).collect()
    }
}
