//! A worktree that is new: a clone's, and a linked one, each in a folder that is not there yet or is empty. The repository
//! is made first and holds no file, and the files come through the door like any others. What refuses one of them leaves
//! nothing of the two.

use std::path::{Path, PathBuf};

use specforge_effects::git::{GitError, GitPlace, Sha};
use specforge_effects::leftover::{Leftover, whole};

use super::{Files, entries, head_commit, tree_of};
use crate::failed;
use crate::head::{logged, moving_from, resetting};
use crate::held::named_exactly;
use crate::write::libgit2_read;

/// The files of `HEAD` in the worktree at `place`, which has none, and its index.
fn filled(place: &GitPlace, what: &str) -> Result<(), GitError> {
    let open =
        || git2::Repository::open(&place.toplevel).map_err(|e| failed("open the repository", &e));
    let repo = open()?;
    let mut index = named_exactly(&open()?, &place.git_dir)?;
    (repo.set_index(&mut index)).map_err(|e| failed("read the index", &e))?;
    let goal = entries(&tree_of(head_commit(&repo)?.as_ref())?);
    Files::of(&repo, place, what)?.back(&goal, true)
}

/// `path` made a folder, whether it was not one yet; one that is there is empty.
fn folder(path: &Path, what: &str) -> Result<bool, GitError> {
    match std::fs::create_dir(path) {
        Ok(()) => Ok(true),
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
            let mut held = std::fs::read_dir(path).map_err(|e| failed(what, &e))?;
            match held.next() {
                None => Ok(false),
                Some(_) => Err(failed(what, &"it holds files already")),
            }
        }
        Err(e) => Err(failed(what, &e)),
    }
}

/// The branch `branch` checked out in a linked worktree at `path`, `record` its folder in the repository. As git, one made
/// from a sparse checkout is as sparse.
pub(crate) fn worktree_at(
    place: &GitPlace,
    record: &Path,
    path: &Path,
    branch: &git2::Reference<'_>,
) -> Result<(), GitError> {
    let what = format!("add a worktree at {}", path.display());
    let at = |e: std::io::Error| failed(&what, &e);
    // as git, which makes `HEAD` and then resets the files to it
    let commit = branch.peel_to_commit().map_err(|e| failed(&what, &e))?;
    let commit = Sha::new(commit.id().to_string());
    let made = whole(|| {
        let new = folder(path, &what)?;
        let mut made = vec![Leftover::at(&path.join(".git"))];
        made.extend(new.then(|| Leftover::at(path)));
        std::fs::create_dir_all(record.join("refs")).map_err(at)?;
        made.push(Leftover::at(record));
        Ok(made)
    })?;
    let real = |path: &Path| std::fs::canonicalize(path).map_err(at);
    let (path, record) = (real(path)?, real(record)?);
    let named = |path: &Path| {
        gix::path::to_unix_separators_on_windows(gix::path::into_bstr(path)).into_owned()
    };
    for (file, text) in [
        (
            record.join("HEAD"),
            [b"ref: ", branch.name_bytes()].concat(),
        ),
        (record.join("commondir"), b"../..".to_vec()),
        (record.join("gitdir"), named(&path.join(".git")).into()),
        (
            path.join(".git"),
            [b"gitdir: ", named(&record).as_slice()].concat(),
        ),
    ] {
        std::fs::write(file, [text.as_slice(), b"\n"].concat()).map_err(at)?;
    }
    for name in ["config.worktree", "info/sparse-checkout"] {
        let (from, to) = (place.git_dir.join(name), record.join(name));
        if from.is_file() {
            to.parent()
                .map_or(Ok(()), std::fs::create_dir_all)
                .and_then(|()| std::fs::copy(&from, &to))
                .map_err(at)?;
        }
    }
    let new = GitPlace {
        toplevel: path,
        git_dir: record,
        common_dir: place.common_dir.clone(),
        shallow: place.shallow,
        index: None,
        typed: None,
    };
    moving_from(&new, Some(&commit))?;
    logged(
        &new,
        &[
            (None, &commit, ""),
            (Some(&commit), &commit, &resetting("HEAD")),
        ],
    )?;
    filled(&new, &what)?;
    made.into_iter().for_each(Leftover::kept);
    Ok(())
}

/// The folder of a linked worktree, and its record.
pub(crate) fn worktree_gone(worktree: &git2::Worktree) -> Result<(), git2::Error> {
    let mut options = git2::WorktreePruneOptions::new();
    options.valid(true).working_tree(true);
    worktree.prune(Some(&mut options))
}

/// `source` cloned into the folder `into`. libgit2 clones a path in process, where gix's file transport spawns `git`. Its
/// local transport packs what `HEAD` and the refs reach, so a planted link under the source's `objects/` is not followed
/// and no file gets a second name, as `git clone --no-local`.
pub(crate) fn clone_into(source: &GitPlace, into: &Path) -> Result<(), GitError> {
    let from = source
        .toplevel
        .to_str()
        .ok_or_else(|| GitError(format!("{} is not UTF-8", source.toplevel.display())))?;
    let what = format!("clone {from} to {}", into.display());
    libgit2_read(source)?;
    let new = folder(into, &what)?;
    let mut none = git2::build::CheckoutBuilder::new();
    none.dry_run();
    let git_dir: PathBuf = git2::build::RepoBuilder::new()
        .clone_local(git2::build::CloneLocal::None)
        .with_checkout(none)
        .clone(from, into)
        .map(|made| made.path().to_path_buf())
        .map_err(|e| {
            if new {
                let _ = std::fs::remove_dir(into);
            }
            failed(&what, &e)
        })?;
    let mut made = vec![Leftover::at(&git_dir)];
    made.extend(new.then(|| Leftover::at(into)));
    let place = GitPlace {
        toplevel: into.to_path_buf(),
        common_dir: git_dir.clone(),
        git_dir,
        shallow: false,
        index: None,
        typed: None,
    };
    filled(&place, &what)?;
    made.into_iter().for_each(Leftover::kept);
    Ok(())
}
