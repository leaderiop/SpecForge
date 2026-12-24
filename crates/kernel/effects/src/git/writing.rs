//! What a write of the port is told, and what it answers.

use std::path::Path;
use std::sync::atomic::{AtomicU32, Ordering};

use super::{GitError, Sha};
use crate::leftover::{Leftover, whole};

/// What `git add` stages, or a commit before it records the index: paths from the repository's top.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Staging {
    /// The files at or under each path as the worktree has them, ignore rules kept; a deleted file leaves the index.
    /// A path that matches no file, on disk or in the index, is refused, as `git add` refuses it; so is an ignored
    /// one unless [`Staging::force`].
    pub add: Vec<String>,
    /// Out of the index at or under each path, the files left on disk (`git rm --cached`).
    pub remove: Vec<String>,
    /// Every tracked file as the worktree has it, a deleted one removed; untracked files stay out (`git commit -a`).
    pub all: bool,
    /// Stage an ignored path `add` names too (`git add --force`).
    pub force: bool,
    /// Left out of `add` and `all`: the files at or under each, whatever else names them (`:!path`).
    pub except: Vec<String>,
}

/// Which side of a conflict a file is restored from: the index's stage 2 (`--ours`) or 3 (`--theirs`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConflictSide {
    Ours,
    Theirs,
}

/// What `git restore` puts back, and from where.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Restoring {
    /// The commit the paths come from; the index when none, or `HEAD` for `staged`.
    pub source: Option<Sha>,
    /// The index's entries (`--staged`).
    pub staged: bool,
    /// The files (`--worktree`); with `staged`, both from the source.
    pub worktree: bool,
    /// A conflicted file from that side (`--ours`, `--theirs`).
    pub side: Option<ConflictSide>,
}

/// How `git merge` merges.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Merging {
    /// `Some(true)`: a fast-forward or nothing (`--ff-only`); `Some(false)`: always a merge (`--no-ff`).
    pub fast_forward: Option<bool>,
    /// The merge commit's message.
    pub message: String,
    /// What the person called the commit to merge: a conflict's markers name its side so.
    pub name: String,
    /// Leave the merge staged, unrecorded (`--no-commit`).
    pub no_commit: bool,
    /// Leave the merged tree staged as one change with no second parent (`--squash`).
    pub squash: bool,
}

/// How `git rm` removes: what it may take and whether the files go too.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Removal {
    /// Every file under a directory named (`-r`); without it a directory is refused.
    pub recursive: bool,
    /// The index entries alone, the files left on disk (`--cached`).
    pub cached: bool,
    /// Remove a file whose index or worktree differs from `HEAD` too (`-f`).
    pub force: bool,
    /// A path that matches no entry is passed over, not refused (`--ignore-unmatch`).
    pub ignore_unmatch: bool,
}

/// How a commit records the index.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Recording {
    /// Record even when the tree matches `HEAD`'s (`--allow-empty`).
    pub allow_empty: bool,
    /// Only the index's entries at or under these paths (from the repository's top), over `HEAD`'s tree: the other
    /// staged changes stay staged (`git commit -- <paths>`).
    pub only: Vec<String>,
    /// The commit whose author (name, email and time) this one takes (`git commit -C`).
    pub author_of: Option<Sha>,
}

/// A commit the port recorded.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Committed {
    pub sha: Sha,
    /// The branch it moved; none when `HEAD` was detached.
    pub branch: Option<String>,
    pub parents: Vec<Sha>,
    /// The paths it changed against its first parent, or every path of a root commit, from the top.
    pub files: Vec<String>,
}

/// A path a merge, a cherry-pick, a revert or a stash left in conflict, and how (`both_modified`, `both_added`,
/// `deleted_by_us`, `deleted_by_them`), as `git status` names it.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct GitConflict {
    pub path: String,
    pub kind: String,
}

/// What a merge, a cherry-pick or a revert did: the commit `HEAD` is on after it, or none when it stopped on
/// conflicts, which are left in the index and the files for the user to resolve.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Merged {
    pub sha: Option<Sha>,
    /// `HEAD` moved to the other commit and nothing was recorded.
    pub fast_forward: bool,
    pub conflicts: Vec<GitConflict>,
}

/// How far a reset goes: the ref (`soft`), the index too (`mixed`), the files too (`hard`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ResetMode {
    Soft,
    Mixed,
    Hard,
}

/// The branch a switch goes to: one there is, one made where `HEAD` is, or one made at a commit named for it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SwitchTo<'a> {
    Existing,
    MadeHere,
    MadeAt(&'a Sha),
}

/// The index of one worktree while a commit holds its lock ([`Git::hold_index`](super::Git::hold_index)). Dropped, the
/// index is as it was before it was held.
pub trait HeldIndex {
    /// The file the held index is in: what a hook that runs meanwhile is told to read and to stage into.
    fn file(&self) -> &Path;
    /// Write `staging` into it.
    fn stage(&mut self, staging: &Staging) -> Result<(), GitError>;
    /// Refused while it holds a conflict, as git refuses a commit before its hooks and its message.
    fn settled(&self) -> Result<(), GitError>;
    /// Record it, as a hook may have left it, as [`Git::commit_index`](super::Git::commit_index) says, and put it in the
    /// index's place.
    fn commit(self: Box<Self>, message: &str, recording: &Recording)
    -> Result<Committed, GitError>;
}

/// A commit's message in a file of its own, `<git directory>/specforge-commit-<process>-<n>/COMMIT_EDITMSG`, for the
/// hooks that read and edit it: another commit of the same worktree writes another file, where git's own one is
/// everybody's. Removed when it is dropped.
#[derive(Debug)]
pub struct HandedMessage {
    file: Leftover,
    _dir: Leftover,
}

impl HandedMessage {
    /// `message` handed over in the git directory `dir`.
    pub fn new(dir: &Path, message: &str) -> std::io::Result<Self> {
        static MADE: AtomicU32 = AtomicU32::new(0);
        let made = loop {
            let n = MADE.fetch_add(1, Ordering::Relaxed);
            let own = dir.join(format!("specforge-commit-{}-{n}", std::process::id()));
            let made = whole(|| std::fs::create_dir(&own).map(|()| Leftover::at(&own)));
            match made {
                Ok(made) => break made,
                // One a process of this id left when it was killed.
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
                Err(e) => return Err(e),
            }
        };
        // listed before it is made: the directory is this process's own
        let file = Leftover::at(&made.path().join("COMMIT_EDITMSG"));
        std::fs::write(file.path(), message)?;
        Ok(HandedMessage { file, _dir: made })
    }

    pub fn file(&self) -> &Path {
        self.file.path()
    }

    /// The message as the hooks left it.
    pub fn read(&self) -> Result<String, GitError> {
        std::fs::read_to_string(self.file())
            .map_err(|e| GitError(format!("git cannot read the message its hook left: {e}")))
    }
}
