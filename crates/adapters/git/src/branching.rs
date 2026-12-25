//! The `Git` port's branch, tag, switch and worktree writes (ADR 0339 D5), libgit2's but for a branch's removal, gix's.
//! libgit2 makes a branch or a tag and leaves `packed-refs` alone as git does: gix 0.84 takes its lock to make a ref,
//! and is refused where git is not (D-36(8)).

use std::path::{Path, PathBuf};

use specforge_effects::git::{GitError, GitPlace, Sha, SwitchTo};
use specforge_effects::leftover::whole;

use crate::files::{Files, clone_into, entries, head_commit, tree_of, worktree_at, worktree_gone};
use crate::head::{HeldHead, created, oid};
use crate::held::{makeable, not_made, under};
use crate::shared::shared;
use crate::write::{gix_owned, libgit2, libgit2_read, stored};
use crate::{failed, id};

/// `refs/heads/<name>`, refused when it is no valid branch name.
fn branch_ref(name: &str) -> Result<gix::refs::FullName, GitError> {
    gix::refs::FullName::try_from(format!("refs/heads/{name}"))
        .map_err(|e| failed(&format!("name a branch \"{name}\""), &e))
}

/// Refused when `full` cannot be made: it is there, or a ref on its path is (`a` for `a/b`, and `a/b` for `a`), as git
/// refuses them.
fn free(repo: &git2::Repository, full: &str, what: &str) -> Result<(), GitError> {
    let named = |name: &str| repo.find_reference(name).is_ok();
    if named(full) {
        return Err(GitError(format!("{what} already exists")));
    }
    let above = (full.match_indices('/').skip(2)).map(|(at, _)| full[..at].to_string());
    let below = repo
        .references_glob(&format!("{full}/*"))
        .ok()
        .and_then(|mut found| found.names().next()?.ok().map(str::to_string));
    match above.filter(|name| named(name)).chain(below).next() {
        Some(other) => Err(GitError(format!(
            "{what} cannot be made: {other} is in its way"
        ))),
        None => Ok(()),
    }
}

/// The ref `full`, `what`, made on `to`. Its name is asked before its lock, for what is in its way, and again under it,
/// for one another git made meanwhile.
fn made(place: &GitPlace, full: &str, what: &str, to: &Sha, log: &str) -> Result<(), GitError> {
    let repo = libgit2(place)?;
    free(&repo, full, what)?;
    let mut held = HeldHead::unlocked(&repo, place, &format!("create {what}"))?;
    held.lock(full, &format!("create {what}"))?;
    free(&repo, full, what)?;
    held.make(full, to, log)
}

pub(crate) fn branch_create(
    place: &GitPlace,
    name: &str,
    at: &Sha,
    named: &str,
) -> Result<(), GitError> {
    let full = branch_ref(name)?.to_string();
    made(
        place,
        &full,
        &format!("the branch {name}"),
        at,
        &created(named),
    )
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
    let what = format!("delete the branch {name}");
    // git rewrites `packed-refs` to delete one, or makes its lock at least; gix only where there is such a file
    let [packed, own] = ["packed-refs.lock".into(), format!("refs/heads/{name}.lock")]
        .map(|lock| place.common_dir.join(lock));
    makeable(&what, &packed)?;
    whole(|| reference.delete()).map_err(|e| match own.exists() {
        true => not_made(&what, &own, &e),
        false => failed(&what, &e),
    })?;
    Ok(sha)
}

pub(crate) fn tag(
    place: &GitPlace,
    name: &str,
    at: &Sha,
    message: Option<&str>,
) -> Result<Sha, GitError> {
    let unmade = |e: &dyn std::fmt::Display| failed(&format!("create the tag {name}"), e);
    let full = gix::refs::FullName::try_from(format!("refs/tags/{name}"))
        .map_err(|e| unmade(&e))?
        .to_string();
    let what = format!("the tag {name}");
    // before its object is written
    free(&libgit2(place)?, &full, &what)?;
    let _shared = shared(place)?;
    let tagged = match message {
        Some(message) => {
            let git = gix_owned(place)?;
            let tagger = git
                .committer()
                .ok_or_else(|| {
                    GitError("no identity is configured to tag as (user.name, user.email)".into())
                })?
                .map_err(|e| unmade(&e))?;
            let tag = gix::objs::Tag {
                target: id(at)?,
                target_kind: gix::objs::Kind::Commit,
                name: name.into(),
                tagger: Some(tagger.into()),
                message: message.into(),
                pgp_signature: None,
            };
            stored(place, &tag, &format!("create the tag {name}"))?
        }
        None => at.clone(),
    };
    made(place, &full, &what, &tagged, "tag")?;
    Ok(tagged)
}

pub(crate) fn switch(place: &GitPlace, branch: &str, to: SwitchTo<'_>) -> Result<(), GitError> {
    let what = format!("switch to {branch}");
    // as git: a branch made where HEAD is moves HEAD alone, so another git may hold the index
    if to == SwitchTo::MadeHere {
        return switched(&libgit2(place)?, place, branch, to, &what);
    }
    under(place, &what, |repo| {
        switched(repo, place, branch, to, &what)
    })
}

/// `HEAD` on `branch`, made for it unless it exists, once its files are checked out.
fn switched(
    repo: &git2::Repository,
    place: &GitPlace,
    branch: &str,
    to: SwitchTo<'_>,
    what: &str,
) -> Result<(), GitError> {
    // as git: a commit made after it would conclude the merge on the other branch
    if repo.state() != git2::RepositoryState::Clean {
        return Err(failed(
            what,
            &"a merge, a cherry-pick or a revert is in progress: conclude or abort it first",
        ));
    }
    let index = repo.index().map_err(|e| failed("read the index", &e))?;
    if index.has_conflicts() {
        return Err(failed(
            what,
            &"the index holds a conflict: resolve it first",
        ));
    }
    let full = branch_ref(branch)?.to_string();
    let heads = libgit2_read(place)?;
    let head = HeldHead::alone(&heads, place, what)?;
    let made = match to {
        SwitchTo::Existing => None,
        // before the first commit there is no branch to make: `HEAD` names the new one, as git
        SwitchTo::MadeHere => head.at.clone().map(|at| (at, "HEAD")),
        SwitchTo::MadeAt(at, named) => Some((at.clone(), named)),
    };
    let mut making = HeldHead::unlocked(&heads, place, what)?;
    if to != SwitchTo::Existing {
        let new = format!("the branch {branch}");
        free(repo, &full, &new)?;
        making.lock(&full, what)?;
        free(repo, &full, &new)?;
    } else {
        elsewhere(place, branch, what)?;
    }
    if to != SwitchTo::MadeHere {
        let target = match &made {
            Some((at, _)) => repo.find_object(oid(at)?, None),
            None => repo.revparse_single(&full),
        }
        .and_then(|object| object.peel_to_commit())
        .map_err(|e| failed(&format!("find the branch {branch}"), &e))?;
        let from = entries(&tree_of(head_commit(repo)?.as_ref())?);
        Files::of(repo, place, what)?.forward(&from, &mut tree_of(Some(&target))?, None)?;
    }
    // as git, before `HEAD` moves: its reflog then has the one line of the switch
    if let Some((at, named)) = made {
        making.make(&full, &at, &created(named))?;
    }
    head.switch_to(&full)
}

/// Refused when another worktree has `branch` checked out, as git refuses it: a commit in one would move the other's.
fn elsewhere(place: &GitPlace, branch: &str, what: &str) -> Result<(), GitError> {
    let real = |path: &Path| std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let here = real(&place.toplevel);
    let there = crate::refs::worktrees(&gix_owned(place)?)?
        .into_iter()
        .find(|tree| tree.branch.as_deref() == Some(branch) && real(&tree.path) != here);
    match there {
        Some(tree) => Err(failed(
            what,
            &format!("the worktree {} has it checked out", tree.path.display()),
        )),
        None => Ok(()),
    }
}

pub(crate) fn worktree_add(place: &GitPlace, path: &Path, branch: &str) -> Result<(), GitError> {
    let repo = libgit2(place)?;
    let _shared = shared(place)?;
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or_else(|| GitError(format!("{} names no directory", path.display())))?;
    let reference = repo
        .find_reference(&branch_ref(branch)?.to_string())
        .map_err(|e| failed(&format!("find the branch {branch}"), &e))?;
    // as git: the parents are made, and two worktrees of one directory name take two records
    let missing: Vec<&Path> = (path.ancestors().skip(1))
        .take_while(|dir| !dir.exists())
        .collect();
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| failed(&format!("make {}", parent.display()), &e))?;
    }
    let added = unused(place, branch, path)
        .and_then(|()| worktree_at(place, &free_record(place, name), path, &reference));
    if added.is_err() {
        for dir in missing {
            let _ = std::fs::remove_dir(dir);
        }
    }
    added
}

/// Refused when any worktree has `branch` checked out, as git refuses a new one at `path` for it.
fn unused(place: &GitPlace, branch: &str, path: &Path) -> Result<(), GitError> {
    let there = crate::refs::worktrees(&gix_owned(place)?)?;
    match there
        .iter()
        .find(|tree| tree.branch.as_deref() == Some(branch))
    {
        Some(tree) => Err(failed(
            &format!("add a worktree at {}", path.display()),
            &format!(
                "the worktree {} has {branch} checked out",
                tree.path.display()
            ),
        )),
        None => Ok(()),
    }
}

/// The folder of the first of `name`, `name1`, `name2`… no record under `worktrees/` holds, as git numbers them.
fn free_record(place: &GitPlace, name: &str) -> PathBuf {
    let records = place.common_dir.join("worktrees");
    std::iter::once(name.to_string())
        .chain((1u32..).map(|n| format!("{name}{n}")))
        .map(|record| records.join(record))
        .find(|record| record.symlink_metadata().is_err())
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
    worktree_gone(&worktree)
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

/// `source` cloned into the folder `into`, whose parents are made.
pub(crate) fn clone_local(source: &GitPlace, into: &Path) -> Result<(), GitError> {
    if let Some(parent) = into.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| failed(&format!("make {}", parent.display()), &e))?;
    }
    clone_into(source, into)
}

pub(crate) fn worktree_lock(
    place: &GitPlace,
    path: &Path,
    lock: bool,
    reason: Option<&str>,
) -> Result<(), GitError> {
    let repo = libgit2(place)?;
    let _shared = shared(place)?;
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
