//! The `Git` port's branch, tag, switch and worktree writes (ADR 0339 D5): a ref is gix's to write, a
//! checkout and a worktree libgit2's.

use std::path::{Path, PathBuf};

use gix::refs::transaction::PreviousValue;
use specforge_effects::git::{GitError, GitPlace, Sha, SwitchTo};

use crate::head::head_of;
use crate::write::{gix_owned, libgit2, owned, safe, unlocked};
use crate::{failed, id};

/// `refs/heads/<name>`, refused when it is no valid branch name.
fn branch_ref(name: &str) -> Result<gix::refs::FullName, GitError> {
    gix::refs::FullName::try_from(format!("refs/heads/{name}"))
        .map_err(|e| failed(&format!("name a branch \"{name}\""), &e))
}

pub(crate) fn branch_create(place: &GitPlace, name: &str, at: &Sha) -> Result<(), GitError> {
    let mut repo = gix_owned(place)?;
    // the reflog line needs a name, and a branch needs no identity: git makes one up too
    repo.committer_or_set_generic_fallback()
        .map_err(|e| failed("read the committer", &e))?;
    let full = branch_ref(name)?;
    // as for a tag: an existing branch is refused even when it names `at` already
    if repo
        .try_find_reference(&full)
        .map_err(|e| failed("read the branches", &e))?
        .is_some()
    {
        return Err(GitError(format!("the branch {name} already exists")));
    }
    repo.reference(
        full,
        id(at)?,
        PreviousValue::MustNotExist,
        format!("branch: Created from {}", at.short()),
    )
    .map_err(|e| failed(&format!("create the branch {name}"), &e))?;
    Ok(())
}

pub(crate) fn branch_delete(place: &GitPlace, name: &str) -> Result<Sha, GitError> {
    let repo = gix_owned(place)?;
    // as git, even with `--force`: a branch a worktree (the main one or a linked one) has checked out stays
    if let Some(there) = crate::refs::worktrees(&repo)?
        .into_iter()
        .find(|worktree| worktree.branch.as_deref() == Some(name))
    {
        return Err(GitError(format!(
            "the branch {name} is checked out in the worktree {}",
            there.path.display()
        )));
    }
    let reference = repo
        .find_reference(&branch_ref(name)?)
        .map_err(|e| failed(&format!("find the branch {name}"), &e))?;
    let sha = reference
        .target()
        .try_id()
        .map(|id| Sha::new(id.to_string()))
        .ok_or_else(|| GitError(format!("the branch {name} names another ref")))?;
    reference
        .delete()
        .map_err(|e| failed(&format!("delete the branch {name}"), &e))?;
    Ok(sha)
}

pub(crate) fn tag(
    place: &GitPlace,
    name: &str,
    at: &Sha,
    message: Option<&str>,
) -> Result<Sha, GitError> {
    let repo = gix_owned(place)?;
    let full = format!("refs/tags/{name}");
    let named = |e: &dyn std::fmt::Display| failed(&format!("create the tag {name}"), e);
    // gix takes an existing ref that already names the commit as written: git refuses any existing tag
    if repo
        .try_find_reference(full.as_str())
        .map_err(|e| named(&e))?
        .is_some()
    {
        return Err(GitError(format!("the tag {name} already exists")));
    }
    let tagged = match message {
        Some(message) => {
            let tagger = repo
                .committer()
                .ok_or_else(|| {
                    GitError("no identity is configured to tag as (user.name, user.email)".into())
                })?
                .map_err(|e| named(&e))?;
            repo.tag(
                name,
                id(at)?,
                gix::objs::Kind::Commit,
                Some(tagger),
                message,
                PreviousValue::MustNotExist,
            )
            .map_err(|e| named(&e))?
            .id()
            .detach()
        }
        None => repo
            .reference(full.as_str(), id(at)?, PreviousValue::MustNotExist, "tag")
            .map_err(|e| named(&e))?
            .id()
            .detach(),
    };
    Ok(Sha::new(tagged.to_string()))
}

pub(crate) fn switch(place: &GitPlace, branch: &str, to: SwitchTo<'_>) -> Result<(), GitError> {
    let repo = libgit2(place)?;
    let what = format!("switch to {branch}");
    // as git: a commit made after it would conclude the merge on the other branch
    if repo.state() != git2::RepositoryState::Clean {
        return Err(failed(
            &what,
            &"a merge, a cherry-pick or a revert is in progress: conclude or abort it first",
        ));
    }
    // as git: a branch made where HEAD is moves HEAD alone, so another git may hold the index
    if to != SwitchTo::MadeHere {
        unlocked(place, &what)?;
    }
    let index = repo.index().map_err(|e| failed("read the index", &e))?;
    if index.has_conflicts() {
        return Err(failed(
            &what,
            &"the index holds a conflict: resolve it first",
        ));
    }
    let made = match to {
        SwitchTo::Existing => None,
        SwitchTo::MadeHere => {
            Some(head_of(&repo).ok_or_else(|| GitError("HEAD has no commit yet".into()))?)
        }
        SwitchTo::MadeAt(at) => Some(at.clone()),
    };
    if let Some(at) = &made {
        branch_create(place, branch, at)?;
    }
    let moved = moved_to(&repo, branch, &what, to != SwitchTo::MadeHere);
    if moved.is_err() && made.is_some() {
        // nothing moved: the branch made for it goes too
        let _ = branch_delete(place, branch);
    }
    moved
}

/// `HEAD` on `branch`, whose files are checked out first when `checkout`.
fn moved_to(
    repo: &git2::Repository,
    branch: &str,
    what: &str,
    checkout: bool,
) -> Result<(), GitError> {
    let full = branch_ref(branch)?.to_string();
    if checkout {
        let target = repo
            .revparse_single(&full)
            .and_then(|object| object.peel(git2::ObjectType::Commit))
            .map_err(|e| failed(&format!("find the branch {branch}"), &e))?;
        repo.checkout_tree(&target, Some(&mut safe()))
            .map_err(|e| failed(what, &e))?;
    }
    repo.set_head(&full)
        .map_err(|e| failed(&format!("move HEAD to {branch}"), &e))
}

pub(crate) fn worktree_add(place: &GitPlace, path: &Path, branch: &str) -> Result<(), GitError> {
    let repo = libgit2(place)?;
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or_else(|| GitError(format!("{} names no directory", path.display())))?;
    let reference = repo
        .find_reference(&branch_ref(branch)?.to_string())
        .map_err(|e| failed(&format!("find the branch {branch}"), &e))?;
    let mut options = git2::WorktreeAddOptions::new();
    options.reference(Some(&reference));
    // as git: the parents are made, and two worktrees of one directory name take two records
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| failed(&format!("make {}", parent.display()), &e))?;
    }
    repo.worktree(&free_record(place, name), path, Some(&options))
        .map_err(|e| failed(&format!("add a worktree at {}", path.display()), &e))?;
    Ok(())
}

/// The first of `name`, `name1`, `name2`… no record under `worktrees/` holds, as git numbers them.
fn free_record(place: &GitPlace, name: &str) -> String {
    let records = place.common_dir.join("worktrees");
    std::iter::once(name.to_string())
        .chain((1u32..).map(|n| format!("{name}{n}")))
        .find(|record| records.join(record).symlink_metadata().is_err())
        .expect("the numbers do not run out")
}

/// The linked worktree whose top is `path`.
fn linked(repo: &git2::Repository, path: &Path) -> Result<git2::Worktree, GitError> {
    let names = repo
        .worktrees()
        .map_err(|e| failed("list the worktrees", &e))?;
    let wanted = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    for name in names.iter().flatten() {
        let Ok(worktree) = repo.find_worktree(name) else {
            continue;
        };
        let at = std::fs::canonicalize(worktree.path())
            .unwrap_or_else(|_| worktree.path().to_path_buf());
        if at == wanted {
            return Ok(worktree);
        }
    }
    Err(GitError(format!(
        "{} is no linked worktree of this repository",
        path.display()
    )))
}

pub(crate) fn worktree_remove(place: &GitPlace, path: &Path) -> Result<(), GitError> {
    let repo = libgit2(place)?;
    let worktree = linked(&repo, path)?;
    let mut options = git2::WorktreePruneOptions::new();
    options.valid(true).working_tree(true);
    worktree
        .prune(Some(&mut options))
        .map_err(|e| failed(&format!("remove the worktree at {}", path.display()), &e))
}

/// `git init`: `dir` made a repository by gix, `HEAD` on `main` whatever a config's `init.defaultBranch` says, unless
/// it holds one already.
pub(crate) fn init(dir: &Path) -> Result<bool, GitError> {
    if std::fs::symlink_metadata(dir.join(".git")).is_ok() {
        return Ok(false);
    }
    // isolated: no system or global config, whose init.defaultBranch (Git for Windows sets master) gix would follow;
    // the branch is gix's own default, main
    gix::ThreadSafeRepository::init_opts(
        dir,
        gix::create::Kind::WithWorktree,
        gix::create::Options::default(),
        gix::open::Options::isolated(),
    )
    .map_err(|e| failed(&format!("make {} a repository", dir.display()), &e))?;
    Ok(true)
}

/// libgit2 clones a path in process, where gix's file transport spawns `git`. Its local transport packs what `HEAD` and
/// the refs reach, so a planted link under the source's `objects/` is not followed and no file gets a second name, as
/// `git clone --no-local`.
pub(crate) fn clone_local(source: &GitPlace, into: &Path) -> Result<(), GitError> {
    owned(source)?;
    let from = source
        .toplevel
        .to_str()
        .ok_or_else(|| GitError(format!("{} is not UTF-8", source.toplevel.display())))?;
    if let Some(parent) = into.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| failed(&format!("make {}", parent.display()), &e))?;
    }
    git2::build::RepoBuilder::new()
        .clone_local(git2::build::CloneLocal::None)
        .clone(from, into)
        .map_err(|e| failed(&format!("clone {from} to {}", into.display()), &e))?;
    Ok(())
}

pub(crate) fn worktree_lock(
    place: &GitPlace,
    path: &Path,
    lock: bool,
    reason: Option<&str>,
) -> Result<(), GitError> {
    let repo = libgit2(place)?;
    let worktree = linked(&repo, path)?;
    let at = |e: git2::Error| failed(&format!("read the worktree at {}", path.display()), &e);
    let locked = !matches!(
        worktree.is_locked().map_err(at)?,
        git2::WorktreeLockStatus::Unlocked
    );
    match (lock, locked) {
        (true, true) => Err(GitError(format!("{} is already locked", path.display()))),
        (false, false) => Err(GitError(format!("{} is not locked", path.display()))),
        (true, false) => worktree.lock(reason).map_err(at),
        (false, true) => worktree.unlock().map_err(at),
    }
}

pub(crate) fn worktree_prune(place: &GitPlace) -> Result<Vec<PathBuf>, GitError> {
    let repo = libgit2(place)?;
    let names = repo
        .worktrees()
        .map_err(|e| failed("list the worktrees", &e))?;
    let mut pruned = Vec::new();
    for name in names.iter().flatten() {
        let Ok(worktree) = repo.find_worktree(name) else {
            continue;
        };
        // prunable: its directory is gone and it is not locked
        if worktree.is_prunable(None).unwrap_or(false) {
            let at = worktree.path().to_path_buf();
            worktree
                .prune(None)
                .map_err(|e| failed(&format!("prune the worktree {name}"), &e))?;
            pruned.push(at);
        }
    }
    Ok(pruned)
}
