//! The index of a worktree while this process holds its lock, as git holds it (D-36(7)): `index.lock` is made before the
//! first change, so where it cannot be made nothing has moved. Beside it, in `index.lock.d`, is a copy of the index, which
//! every libgit2 call reads and writes in the index's place; at the end the copy becomes the lock and the lock the index,
//! each in one rename. Dropped before that, or stopped by a signal, the index is as it was and nothing is left. A hook git
//! runs is told another index (`GIT_INDEX_FILE`), which is held the same way, by its own lock.

use std::path::{Path, PathBuf};

use specforge_common::remedy::printable;
use specforge_effects::git::{
    Committed, GitError, GitPlace, HeldIndex, Planned, Recording, Staging,
};
use specforge_effects::leftover::{Leftover, whole};

use crate::racy::{self, Stamp};
use crate::shared::{Shared, shared};
use crate::write::libgit2;
use crate::{Gix, failed};

/// That another git holds the lock at `path`, and what to do about it.
fn taken(path: &Path) -> String {
    format!(
        "{} exists: another git is at work in this repository, or one was stopped in the middle (remove that file once \
         no git runs here)",
        path.display()
    )
}

/// Why the lock at `path` was not made.
pub(crate) fn not_made(what: &str, path: &Path, why: &dyn std::fmt::Display) -> GitError {
    match std::fs::symlink_metadata(path) {
        Ok(_) => failed(what, &taken(path)),
        Err(_) => failed(what, &format!("{} cannot be made: {why}", path.display())),
    }
}

/// That the lock at `path` can be made, for a library that makes it only after it changed something, or not at all.
pub(crate) fn makeable(what: &str, path: &Path) -> Result<(), GitError> {
    whole(|| std::fs::File::create_new(path).map(|_| Leftover::at(path)))
        .map(drop)
        .map_err(|e| not_made(what, path, &e))
}

/// `path` with `ending` after its name.
fn beside(path: &Path, ending: &str) -> PathBuf {
    let mut name = path.as_os_str().to_os_string();
    name.push(ending);
    name.into()
}

/// The held index of `place`, and its repository, whose index is the copy. Dropped in this order: the lock goes last.
pub(crate) struct Held {
    pub(crate) repo: git2::Repository,
    pub(crate) place: GitPlace,
    copy: Copy,
    lock: Leftover,
    index: PathBuf,
    /// When the index was last written; none for a repository that has none yet.
    stamp: Option<Stamp>,
    _shared: Shared,
}

/// The directory beside the lock, and what is in it.
struct Copy {
    index: Leftover,
    /// The lock libgit2, or git in a hook, takes to write the copy.
    _lock: Leftover,
    _dir: Leftover,
}

impl Copy {
    /// The index at `index` copied into a new directory `dir`, for whoever holds its lock: one that is there was left by a
    /// process that was killed.
    fn of(index: &Path, dir: &Path) -> std::io::Result<Self> {
        match std::fs::remove_dir_all(dir) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e),
            _ => {}
        }
        let made = whole(|| std::fs::create_dir(dir).map(|()| Leftover::at(dir)))?;
        let at = dir.join("index");
        let copy = Copy {
            _lock: Leftover::at(&beside(&at, ".lock")),
            index: Leftover::at(&at),
            _dir: made,
        };
        match std::fs::read(index) {
            Ok(bytes) => std::fs::write(&at, bytes)?,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(copy),
            Err(e) => return Err(e),
        }
        // Which entries are racy is judged against when the index was written, not when it was copied.
        if let Some(stamp) = Stamp::of(index) {
            (std::fs::File::options().write(true).open(&at)?).set_modified(stamp.time)?;
        }
        Ok(copy)
    }

    /// The copy as libgit2 opens the repository's own index, by its `core.filemode` and `core.symlinks`: an index opened
    /// by its path alone knows neither. So the directory is a git directory of the repository for as long as it is
    /// opened.
    fn opened(&self, place: &GitPlace, dir: &Path) -> Result<git2::Index, GitError> {
        let read = |e: &dyn std::fmt::Display| failed("read the index", e);
        let [head, common, config] =
            ["HEAD", "commondir", "config.worktree"].map(|name| dir.join(name));
        let listed = [&head, &common, &config].map(|path| Leftover::at(path));
        std::fs::write(&head, "ref: refs/heads/main\n").map_err(|e| read(&e))?;
        std::fs::write(&common, place.common_dir.as_os_str().as_encoded_bytes())
            .map_err(|e| read(&e))?;
        let own = place.git_dir.join("config.worktree");
        if own.is_file() {
            std::fs::copy(&own, &config).map_err(|e| read(&e))?;
        }
        let index = git2::Repository::open_bare(dir)
            .map_err(|e| read(&e))
            .and_then(|repo| named_exactly(&repo, dir))?;
        drop(listed);
        Ok(index)
    }
}

/// The index of `repo`, just opened, by its configuration but `core.ignorecase`: git keeps two entries whose names differ
/// in case, where libgit2 would keep one of them (RR23-09). What says so to libgit2 is a file, `dir` its folder.
pub(crate) fn named_exactly(repo: &git2::Repository, dir: &Path) -> Result<git2::Index, GitError> {
    let read = |e: &dyn std::fmt::Display| failed("read the index", e);
    let own = Leftover::at(&dir.join("specforge-config"));
    std::fs::write(own.path(), "[core]\n\tignorecase = false\n").map_err(|e| read(&e))?;
    repo.config()
        .and_then(|mut config| config.add_file(own.path(), git2::ConfigLevel::App, true))
        .and_then(|()| repo.index())
        .map_err(|e| read(&e))
}

impl Held {
    /// Hold the index of `place` to do `what`.
    pub(crate) fn of(place: &GitPlace, what: &str) -> Result<Self, GitError> {
        let repo = libgit2(place)?;
        let shared = shared(place)?;
        let index = place.index_file();
        let path = beside(&index, ".lock");
        let lock = whole(|| {
            std::fs::File::options()
                .write(true)
                .create_new(true)
                .open(&path)
                .map(|_| Leftover::at(&path))
        })
        .map_err(|e| match e.kind() {
            std::io::ErrorKind::AlreadyExists => {
                failed(what, &format!("the index is locked: {}", taken(&path)))
            }
            _ => failed(
                what,
                &format!("the index cannot be locked: {}: {e}", path.display()),
            ),
        })?;
        let dir = beside(&path, ".d");
        let copy = Copy::of(&index, &dir).map_err(|e| failed("read the index", &e))?;
        repo.set_index(&mut copy.opened(place, &dir)?)
            .map_err(|e| failed("read the index", &e))?;
        Ok(Held {
            repo,
            place: place.clone(),
            copy,
            lock,
            stamp: Stamp::of(&index),
            index,
            _shared: shared,
        })
    }

    /// The held index put in place of the index when anything was written to it, with git's racy-clean rule kept.
    pub(crate) fn install(self) -> Result<(), GitError> {
        if let Some(why) = self.install_with(|index| index.write())? {
            // The operation landed: the port has no channel to a verb's answer, and the person running it reads stderr.
            eprintln!("{}", printable(&why));
        }
        Ok(())
    }

    /// [`Held::install`], the racy-clean fix-up written by `write`: what says that it failed, when it did.
    pub(crate) fn install_with(
        self,
        write: impl FnOnce(&mut git2::Index) -> Result<(), git2::Error>,
    ) -> Result<Option<String>, GitError> {
        let written = |e: std::io::Error| failed("write the index", &e);
        let read = |path: &Path| match std::fs::read(path) {
            Ok(bytes) => Ok(Some(bytes)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(written(e)),
        };
        let held = read(self.copy.index.path())?;
        if held.is_none() || held == read(&self.index)? {
            return Ok(None);
        }
        let unkept = (self.stamp.as_ref()).and_then(|stamp| racy::kept(&self.repo, stamp, write));
        let Held {
            copy, lock, index, ..
        } = self;
        whole(|| {
            std::fs::rename(copy.index.path(), lock.path())?;
            // its directory is the next holder's once the lock is gone
            drop(copy);
            std::fs::rename(lock.path(), &index)?;
            lock.kept();
            Ok(())
        })
        .map_err(written)?;
        Ok(unkept)
    }
}

/// `op` done under the held index of `place`. What it wrote of the index is installed whatever it answers: an operation
/// refused half-way (a merge no identity can record) leaves the files, the index and its state as git does, for the
/// person to end. A stop waits for both: the files or a ref moved without their index is a change nobody made.
pub(crate) fn under<T>(
    place: &GitPlace,
    what: &str,
    op: impl FnOnce(&mut git2::Repository) -> Result<T, GitError>,
) -> Result<T, GitError> {
    let mut held = Held::of(place, what)?;
    whole(|| {
        let done = op(&mut held.repo);
        let installed = held.install();
        let value = done?;
        installed?;
        Ok(value)
    })
}

/// The index the port lends a commit, from before its first change to its end.
pub(crate) struct Lent<'g> {
    pub(crate) port: &'g Gix,
    /// The index of a commit of some paths alone, beside the copy. Dropped first: the copy's directory is its own.
    pub(crate) only: Option<Only>,
    pub(crate) held: Held,
}

pub(crate) struct Only {
    index: Leftover,
    _lock: Leftover,
}

impl HeldIndex for Lent<'_> {
    fn file(&self) -> &Path {
        match &self.only {
            Some(only) => only.index.path(),
            None => self.held.copy.index.path(),
        }
    }

    fn only(&mut self, paths: &[String]) -> Result<(), GitError> {
        crate::write::partial(&self.held.place)?;
        let at = self.held.copy.index.path().with_file_name("next-index");
        let only = Only {
            _lock: Leftover::at(&beside(&at, ".lock")),
            index: Leftover::at(&at),
        };
        crate::staging::only(&self.held.repo, &self.held.place, paths, &at)?;
        self.only = Some(only);
        Ok(())
    }

    fn stage(&mut self, staging: &Staging) -> Result<(), GitError> {
        crate::staging::stage(&self.held.repo, &self.held.place, staging)
    }

    fn settled(&self) -> Result<(), GitError> {
        crate::write::settled(&self.held.repo)
    }

    fn planned(&self, recording: &Recording) -> Result<Planned, GitError> {
        let own = self.only.as_ref().map(|only| only.index.path());
        crate::write::planned(&self.held, own, recording)
    }

    fn commit(self: Box<Self>, message: &str, planned: &Planned) -> Result<Committed, GitError> {
        let Lent { port, only, held } = *self;
        drop(only);
        whole(|| {
            let committed = crate::write::commit(port, &held, message, planned)?;
            held.install().map_err(|why| {
                GitError(format!(
                    "the commit {} is made, but the index was not written after it: {}",
                    committed.sha.as_str(),
                    why.0
                ))
            })?;
            Ok(committed)
        })
    }
}
