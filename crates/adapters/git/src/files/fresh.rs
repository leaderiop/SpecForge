//! The worktrees libgit2 makes whole and removes whole: a clone and a linked worktree, each in a folder that is new or
//! empty, and a linked worktree that goes with its folder. No file of the person's is there to compare with.

use std::path::Path;

use specforge_effects::git::{GitError, GitPlace, Sha};

use super::{Cone, Files, Plan, Way, converted, copied, entries, head_commit, is_link, tree_of};
use crate::failed;
use crate::head::{logged, moving_from, resetting};
use crate::write::libgit2_read;

/// Refused where a file of `commit`, in `place`'s repository, is written through a program or an encoding: libgit2 does
/// neither. The attributes are the commit's own, read as an index's.
fn undriven(
    place: &GitPlace,
    config: Result<git2::Config, git2::Error>,
    commit: Option<&git2::Commit<'_>>,
    what: &str,
) -> Result<(), GitError> {
    let config = config.map_err(|e| failed("read the config", &e))?;
    let repo = libgit2_read(place)?;
    let mut index = tree_of(commit)?;
    (repo.set_index(&mut index)).map_err(|e| failed("read the commit's attributes", &e))?;
    for path in entries(&index).into_keys() {
        let path = gix::path::from_byte_slice(&path);
        if let Some(why) = converted(&repo, path, Way::Fresh(&config))? {
            return Err(failed(what, &format!("{why}: use git for it")));
        }
    }
    Ok(())
}

/// `reference` checked out in a linked worktree at `path`, `record` its name in the repository. As git, one made from a
/// sparse checkout is as sparse.
pub(crate) fn worktree_at(
    repo: &git2::Repository,
    place: &GitPlace,
    record: &str,
    path: &Path,
    reference: &git2::Reference<'_>,
) -> Result<(), GitError> {
    let what = format!("add a worktree at {}", path.display());
    undriven(
        place,
        repo.config(),
        reference.peel_to_commit().ok().as_ref(),
        &what,
    )?;
    let mut options = git2::WorktreeAddOptions::new();
    options.reference(Some(reference));
    (repo.worktree(record, path, Some(&options))).map_err(|e| failed(&what, &e))?;
    let made = git2::Repository::open(path).map_err(|e| failed(&what, &e))?;
    let new = GitPlace {
        toplevel: path.to_path_buf(),
        git_dir: made.path().to_path_buf(),
        common_dir: place.common_dir.clone(),
        shallow: place.shallow,
        index: None,
    };
    // as git, which makes `HEAD` and then resets the files to it
    let at = reference.peel_to_commit().map_err(|e| failed(&what, &e))?;
    let at = Sha::new(at.id().to_string());
    moving_from(&new, Some(&at))?;
    logged(
        &new,
        &[(None, &at, ""), (Some(&at), &at, &resetting("HEAD"))],
    )?;
    Files::of(&made, &new, &what)?.attributed()?;
    if Cone::of(place)?.is_none() {
        return Ok(());
    }
    for name in ["config.worktree", "info/sparse-checkout"] {
        let (from, to) = (place.git_dir.join(name), new.git_dir.join(name));
        if from.is_file() {
            to.parent()
                .map_or(Ok(()), std::fs::create_dir_all)
                .and_then(|()| std::fs::copy(&from, &to))
                .map_err(|e| failed(&what, &e))?;
        }
    }
    Files::of(&made, &new, &what)?.narrowed()
}

impl Files<'_> {
    /// The files libgit2 wrote before the attributes that say how, written again: it goes by name, and reads the
    /// attributes of a folder from the disk.
    fn attributed(mut self) -> Result<(), GitError> {
        const NAME: &[u8] = b".gitattributes";
        let early = |path: &[u8]| {
            let folders = (0..path.len()).filter(|at| *at == 0 || path[at - 1] == b'/');
            (folders.map(|at| [&path[..at], NAME].concat()))
                .any(|attributes| *path <= *attributes && self.held.contains_key(&attributes))
        };
        let mut plan = Plan::default();
        for (path, entry) in &self.held {
            if early(path) && !is_link(entry) {
                plan.write.insert(path.clone(), copied(entry));
                plan.index.insert(path.clone(), copied(entry));
            }
        }
        if plan.write.is_empty() {
            return Ok(());
        }
        self.done(plan, None)
    }

    /// The files a sparse checkout leaves out off a worktree just written, their entries flagged.
    fn narrowed(mut self) -> Result<(), GitError> {
        let mut plan = Plan::default();
        self.narrow(&mut plan)?;
        self.done(plan, None)
    }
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
    let repo = libgit2_read(source)?;
    // the clone has the person's configuration, and none of the source's
    let config = git2::Config::open_default();
    undriven(source, config, head_commit(&repo)?.as_ref(), &what)?;
    let made = git2::build::RepoBuilder::new()
        .clone_local(git2::build::CloneLocal::None)
        .clone(from, into)
        .map_err(|e| failed(&what, &e))?;
    let git_dir = made.path().to_path_buf();
    let new = GitPlace {
        toplevel: into.to_path_buf(),
        common_dir: git_dir.clone(),
        git_dir,
        shallow: false,
        index: None,
    };
    Files::of(&made, &new, &what)?.attributed()
}
