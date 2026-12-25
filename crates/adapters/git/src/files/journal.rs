//! What a verb did to the files so far, so that one that fails in the middle is undone: a file that goes is moved into the
//! git directory first, and is deleted there only once the index is written.

use std::fs::Permissions;
use std::io::{ErrorKind, Result};
use std::path::{Path, PathBuf};

use specforge_effects::git::GitError;

enum Step {
    /// Moved out of the worktree, from the first path to the second.
    Moved(PathBuf, PathBuf),
    /// A folder that was empty, removed.
    Unmade(PathBuf, Permissions),
    /// A folder made.
    Made(PathBuf),
    /// A file written where nothing stood.
    Wrote(PathBuf),
}

pub(super) struct Journal {
    /// Where the files that go are kept meanwhile.
    aside: PathBuf,
    steps: Vec<Step>,
}

impl Journal {
    /// Its folder is made in `scratch`, one of the git directory's.
    pub(super) fn of(scratch: &Path) -> Result<Self> {
        let aside = scratch.join("aside");
        std::fs::create_dir(&aside)?;
        Ok(Journal {
            aside,
            steps: Vec::new(),
        })
    }

    /// What is at `at`, a folder with all it holds, off the worktree.
    pub(super) fn moved(&mut self, at: &Path) -> Result<()> {
        let to = self.aside.join(self.steps.len().to_string());
        relocated(at, &to)?;
        self.steps.push(Step::Moved(at.to_path_buf(), to));
        Ok(())
    }

    /// The folder at `at` removed, when it is empty.
    pub(super) fn unmade(&mut self, at: &Path) -> Result<()> {
        let had = std::fs::symlink_metadata(at)?.permissions();
        std::fs::remove_dir(at)?;
        self.steps.push(Step::Unmade(at.to_path_buf(), had));
        Ok(())
    }

    /// The folder at `at` made, with each above it that is missing.
    pub(super) fn made(&mut self, at: &Path) -> Result<()> {
        let missing: Vec<&Path> = (at.ancestors())
            .take_while(|dir| std::fs::symlink_metadata(dir).is_err())
            .collect();
        for dir in missing.into_iter().rev() {
            std::fs::create_dir(dir)?;
            self.steps.push(Step::Made(dir.to_path_buf()));
        }
        Ok(())
    }

    /// The file or the link at `from` written at `to`, where nothing stands, by the umask as git writes it: what is then
    /// at `to`.
    pub(super) fn wrote(
        &mut self,
        from: &Path,
        to: &Path,
        runs: bool,
    ) -> Result<std::fs::Metadata> {
        if let Some(parent) = to.parent() {
            self.made(parent)?;
        }
        if from.is_symlink() {
            linked(&std::fs::read_link(from)?, to)?;
            self.steps.push(Step::Wrote(to.to_path_buf()));
            return std::fs::symlink_metadata(to);
        }
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, if runs { 0o777 } else { 0o666 });
        #[cfg(not(unix))]
        let _ = runs;
        let mut file = options.open(to)?;
        self.steps.push(Step::Wrote(to.to_path_buf()));
        std::io::copy(&mut std::fs::File::open(from)?, &mut file)?;
        file.metadata()
    }

    /// Every step undone, last first, for the failure `why`: what it says to the person. A file that cannot be put back is
    /// kept under `git_dir`, and named with where it is.
    pub(super) fn back(self, why: &GitError, git_dir: &Path) -> GitError {
        let (mut left, mut astray) = (Vec::new(), Vec::new());
        for step in self.steps.into_iter().rev() {
            match step {
                Step::Wrote(at) => {
                    if std::fs::remove_file(&at).is_err() {
                        left.push(at);
                    }
                }
                // one that holds something else by now stays
                Step::Made(at) => _ = std::fs::remove_dir(&at),
                Step::Unmade(at, had) => {
                    if std::fs::create_dir(&at).is_ok() {
                        let _ = std::fs::set_permissions(&at, had);
                    }
                }
                Step::Moved(from, to) => {
                    // never over what somebody put there meanwhile
                    let free = std::fs::symlink_metadata(&from).is_err();
                    if !free || relocated(&to, &from).is_err() {
                        astray.push((from, to));
                    }
                }
            }
        }
        if left.is_empty() && astray.is_empty() {
            return GitError(format!("{why}. Every file is back as it was"));
        }
        let mut said = format!("{why}. Not every file is back as it was");
        for at in left {
            said.push_str(&format!("; {} is the new one", at.display()));
        }
        if !astray.is_empty() {
            let kept = (0u32..)
                .map(|n| git_dir.join(format!("specforge-kept-{n}")))
                .find(|dir| std::fs::symlink_metadata(dir).is_err())
                .filter(|dir| std::fs::rename(&self.aside, dir).is_ok());
            for (from, to) in astray {
                let to = match (&kept, to.file_name()) {
                    (Some(kept), Some(name)) => kept.join(name),
                    _ => to,
                };
                said.push_str(&format!("; {} is now {}", from.display(), to.display()));
            }
            said.push_str(": move each back by hand");
        }
        GitError(said)
    }
}

#[cfg(unix)]
fn linked(target: &Path, at: &Path) -> Result<()> {
    std::os::unix::fs::symlink(target, at)
}

#[cfg(windows)]
fn linked(target: &Path, at: &Path) -> Result<()> {
    match at.parent().is_some_and(|dir| dir.join(target).is_dir()) {
        true => std::os::windows::fs::symlink_dir(target, at),
        false => std::os::windows::fs::symlink_file(target, at),
    }
}

/// What is at `from` moved to `to`, on another disk too: a linked worktree need not be on its repository's. Where it fails,
/// it is at `from`, whole.
fn relocated(from: &Path, to: &Path) -> Result<()> {
    match std::fs::rename(from, to) {
        Err(e) if e.kind() == ErrorKind::CrossesDevices => {}
        done => return done,
    }
    let meta = std::fs::symlink_metadata(from)?;
    if !meta.is_dir() {
        let copied = match meta.is_symlink() {
            true => linked(&std::fs::read_link(from)?, to),
            false => std::fs::copy(from, to).and_then(|_| {
                let time = meta.modified()?;
                std::fs::File::open(to)?.set_modified(time)
            }),
        };
        return copied
            .and_then(|()| std::fs::remove_file(from))
            .inspect_err(|_| _ = std::fs::remove_file(to));
    }
    std::fs::create_dir(to)?;
    let mut done = Vec::new();
    let moved = (|| {
        for entry in std::fs::read_dir(from)? {
            let name = entry?.file_name();
            relocated(&from.join(&name), &to.join(&name))?;
            done.push(name);
        }
        std::fs::set_permissions(to, meta.permissions())?;
        std::fs::remove_dir(from)
    })();
    if moved.is_err() {
        for name in done {
            let _ = relocated(&to.join(&name), &from.join(&name));
        }
        let _ = std::fs::remove_dir(to);
    }
    moved
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "a test's unwrap is its assertion")]

    use super::*;

    #[test]
    fn what_a_journal_did_is_undone_and_what_cannot_be_is_named() {
        let dir = tempfile::tempdir().unwrap();
        let (top, git) = (dir.path().join("top"), dir.path().join("git"));
        for made in [&top.join("old"), &git.join("scratch")] {
            std::fs::create_dir_all(made).unwrap();
        }
        let read = |at: &str| std::fs::read_to_string(top.join(at)).ok();
        std::fs::write(top.join("old/a"), "a\n").unwrap();
        std::fs::write(top.join("b"), "b\n").unwrap();
        std::fs::write(git.join("new"), "new\n").unwrap();
        let mut journal = Journal::of(&git.join("scratch")).unwrap();
        journal.moved(&top.join("old/a")).unwrap();
        journal.unmade(&top.join("old")).unwrap();
        journal.moved(&top.join("b")).unwrap();
        for at in ["b/deep/in", "old"] {
            (journal.wrote(&git.join("new"), &top.join(at), false)).unwrap();
        }
        assert_eq!(read("b/deep/in").as_deref(), Some("new\n"));
        let taken = journal.wrote(&git.join("new"), &top.join("old"), false);
        assert!(taken.is_err(), "never over a file that is there");
        let why = journal.back(&GitError("it failed".into()), &git);
        assert_eq!(why.0, "it failed. Every file is back as it was");
        assert_eq!(read("old/a").as_deref(), Some("a\n"));
        assert_eq!(read("b").as_deref(), Some("b\n"));

        std::fs::remove_dir_all(git.join("scratch/aside")).unwrap();
        let mut journal = Journal::of(&git.join("scratch")).unwrap();
        journal.moved(&top.join("b")).unwrap();
        std::fs::write(top.join("b"), "somebody else's\n").unwrap();
        let why = journal.back(&GitError("it failed".into()), &git);
        let kept = git.join("specforge-kept-0").join("0");
        assert!(why.0.contains(&kept.display().to_string()), "{why}");
        assert_eq!(std::fs::read_to_string(kept).unwrap(), "b\n");
        assert_eq!(read("b").as_deref(), Some("somebody else's\n"));
    }
}
