//! What a write of the port is told, and what it answers.

use std::path::{Path, PathBuf};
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
    /// The commit whose author (name, email and time) this one takes (`git commit -C`).
    pub author_of: Option<Sha>,
}

/// Who wrote a commit, and when as git stores it (`<seconds> <+hhmm>`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Author {
    pub name: String,
    pub email: String,
    pub time: String,
}

/// What a commit records, as git settles it before the hooks of its message run: a hook changes none of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Planned {
    /// What it concludes stays in progress until [`super::Git::pick_end`]: as git, for a cherry-pick's `post-commit`.
    pub unfinished: bool,
    /// The index as a tree. What `pre-commit` staged is in it, what a later hook stages is not.
    pub tree: Sha,
    /// `HEAD`'s commit, and the others of a merge in progress.
    pub parents: Vec<Sha>,
    pub author: Author,
    /// What the reflog calls it, before the message's subject: `commit (merge)`, `revert`, `merge <revision>`.
    pub action: String,
    /// The tree is `HEAD`'s, and nobody allowed an empty commit.
    pub nothing: bool,
}

/// How far a cherry-pick or a revert goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Picking {
    /// Recorded as a commit.
    Recorded,
    /// Applied, for the commit that records it once its hooks ran: what git leaves when one of them refuses.
    Applied,
    /// Left staged on the index as it stands (`--no-commit`).
    Staged,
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
/// `deleted_by_us`, `deleted_by_them`, `added_by_us`, `added_by_them`, `both_deleted`), as `git status` names it.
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
    /// With how it was named, for the branch's reflog.
    MadeAt(&'a Sha, &'a str),
}

/// The index of one worktree while a commit holds its lock ([`Git::hold_index`](super::Git::hold_index)). Dropped, the
/// index is as it was before it was held.
pub trait HeldIndex {
    /// The file the commit is read from: what a hook that runs meanwhile is told to read and to stage into.
    fn file(&self) -> &Path;
    /// Write `staging` into it.
    fn stage(&mut self, staging: &Staging) -> Result<(), GitError>;
    /// The commit is `HEAD`'s files with the ones git tracks at or under `paths` (from the repository's top) as the
    /// worktree has them, in an index of its own: what else is staged stays staged (`git commit -- <paths>`).
    fn only(&mut self, paths: &[String]) -> Result<(), GitError>;
    /// Refused while it holds a conflict, as git refuses a commit before its hooks and its message.
    fn settled(&self) -> Result<(), GitError>;
    /// What a commit of it records, as it is now. Without `recording.author_of` its author is the cherry-picked commit's
    /// when it concludes one, else the identity the configuration names.
    fn planned(&self, recording: &Recording) -> Result<Planned, GitError>;
    /// Record `planned` with `message` (kept byte for byte), committed by the identity the repository's configuration
    /// names, move `HEAD`'s branch to it, and put this index in the index's place. `Err` when `planned` is nothing, or
    /// `HEAD` or the merge in progress is no longer what it was planned on; the index is then as it was.
    fn commit(self: Box<Self>, message: &str, planned: &Planned) -> Result<Committed, GitError>;
}

/// What each folder [`HandedMessage`] makes is named with, before its process and its turn.
const OWN: &str = "specforge-commit-";

/// Whether a process is at work on the commit whose folder is `own`: it holds the lock of the file `held` in it.
fn at_work(own: &Path) -> bool {
    use std::fs::TryLockError;
    match std::fs::File::open(own.join("held")) {
        Ok(held) => matches!(
            held.try_lock(),
            Err(TryLockError::WouldBlock | TryLockError::Error(_))
        ),
        Err(e) => e.kind() != std::io::ErrorKind::NotFound,
    }
}

/// `message` written where git leaves the last one, `COMMIT_EDITMSG` in the git directory `dir`. Every other commit whose
/// hooks run now is told first (`shared` in its folder) that the text there is no longer its own: whether there is one.
/// `own` is the folder of the commit that writes. The folder of a process that was killed is removed.
fn leave_message(dir: &Path, own: &Path, message: &str) -> std::io::Result<bool> {
    let mut others = false;
    for entry in std::fs::read_dir(dir)?.flatten() {
        let path = entry.path();
        if !entry.file_name().to_string_lossy().starts_with(OWN) || own == path {
            continue;
        }
        if at_work(&path) {
            others = true;
            // one that ended meanwhile reads nothing any more
            let _ = std::fs::write(path.join("shared"), "");
        } else {
            let _ = std::fs::remove_dir_all(&path);
        }
    }
    let file = dir.join("COMMIT_EDITMSG");
    match std::fs::write(&file, message) {
        // as git: another user's, in a repository of a group
        Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied => {
            std::fs::remove_file(&file)?;
            std::fs::write(&file, message)?;
        }
        written => written?,
    }
    Ok(others)
}

/// A commit's message in a file of its own, `<git directory>/specforge-commit-<process>-<n>/COMMIT_EDITMSG`, for the
/// hooks that read and edit it, and in git's own `COMMIT_EDITMSG`, which is everybody's: a hook's edit of that one is
/// taken too, unless another commit wrote it meanwhile. Removed when it is dropped.
#[derive(Debug)]
pub struct HandedMessage {
    // dropped in this order: the lock ends before the folder goes
    _held: std::fs::File,
    file: Leftover,
    shared: Leftover,
    _listed: Leftover,
    dir: Leftover,
    /// git's own file, and the text of both when no hook has edited either.
    fixed: PathBuf,
    text: String,
}

impl HandedMessage {
    /// `message` handed over in the git directory `dir`.
    pub fn new(dir: &Path, message: &str) -> std::io::Result<Self> {
        static MADE: AtomicU32 = AtomicU32::new(0);
        loop {
            let n = MADE.fetch_add(1, Ordering::Relaxed);
            let own = dir.join(format!("{OWN}{}-{n}", std::process::id()));
            let made = match whole(|| std::fs::create_dir(&own).map(|()| Leftover::at(&own))) {
                Ok(made) => made,
                // One a process of this id left when it was killed.
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(e),
            };
            // listed before they are made: the directory is this process's own
            let [file, shared, listed] =
                ["COMMIT_EDITMSG", "shared", "held"].map(|name| Leftover::at(&own.join(name)));
            // Another commit takes a folder whose lock nobody holds yet for a killed one's: then this makes another.
            let held = match std::fs::File::create_new(listed.path()) {
                Ok(held) => held,
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
                Err(e) => return Err(e),
            };
            if let Err(std::fs::TryLockError::WouldBlock) = held.try_lock() {
                continue;
            }
            match std::fs::write(file.path(), message) {
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
                written => written?,
            }
            if leave_message(dir, &own, message)? {
                std::fs::write(shared.path(), "")?;
            }
            return Ok(HandedMessage {
                _held: held,
                file,
                shared,
                _listed: listed,
                dir: made,
                fixed: dir.join("COMMIT_EDITMSG"),
                text: message.to_string(),
            });
        }
    }

    pub fn file(&self) -> &Path {
        self.file.path()
    }

    /// The message as the hooks left it, for the next hook in both files: the file they were handed when they edited it,
    /// else git's own when they edited that one. Another commit's text is never taken for it: git's file is not read once
    /// another commit of specforge wrote it, nor unless `alone`, that `HEAD` is where it was when this was made.
    pub fn taken(&mut self, alone: bool) -> Result<&str, GitError> {
        let unread =
            |e: std::io::Error| GitError(format!("git cannot read the message its hook left: {e}"));
        let handed = std::fs::read_to_string(self.file()).map_err(unread)?;
        // read before the question: who writes it says so first
        let fixed = std::fs::read_to_string(&self.fixed);
        let own = alone && !self.shared.path().exists();
        let fixed = match fixed {
            Ok(fixed) => own.then_some(fixed),
            // an edit that is no text is refused, as it is in the file that was handed over
            Err(e) if own && e.kind() == std::io::ErrorKind::InvalidData => return Err(unread(e)),
            Err(_) => None,
        };
        let text = match fixed {
            Some(fixed) if handed == self.text && fixed != self.text => {
                std::fs::write(self.file(), &fixed).map_err(unread)?;
                fixed
            }
            Some(fixed) if fixed != handed => {
                leave_message(
                    self.fixed.parent().unwrap_or(&self.fixed),
                    self.dir.path(),
                    &handed,
                )
                .map_err(unread)?;
                handed
            }
            _ => handed,
        };
        self.text = text;
        Ok(&self.text)
    }
}
