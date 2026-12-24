//! `HEAD` and what moves the branch it is on: a commit, a fast-forward, a soft reset.

use specforge_effects::git::{GitError, GitPlace, Sha};

use crate::{failed, open};

/// `HEAD`'s commit, when it has one.
pub(crate) fn head_of(repo: &git2::Repository) -> Option<Sha> {
    repo.head()
        .ok()
        .and_then(|head| head.target())
        .map(|oid| Sha::new(oid.to_string()))
}

pub(crate) fn oid(sha: &Sha) -> Result<git2::Oid, GitError> {
    git2::Oid::from_str(sha.as_str()).map_err(|e| failed("read a commit id", &e))
}

/// Move `HEAD`'s branch, or a detached `HEAD` itself, from `from` (`None`: no commit yet) to `to`, once `between` ran,
/// with `log` in the reflog of each: the ref is locked and checked to still hold `from` first, so no other git moves it
/// meanwhile, and a failure of `between` leaves it as it was. libgit2's transaction and not gix's, which never returns
/// (gix-ref 0.64) when another git holds the lock of the branch `HEAD` leads to.
pub(crate) fn move_head(
    repo: &git2::Repository,
    place: &GitPlace,
    from: Option<&Sha>,
    to: &Sha,
    log: &str,
    between: impl FnOnce() -> Result<(), GitError>,
) -> Result<(), GitError> {
    let mut name = "HEAD".to_string();
    // as deep as git follows one
    for _ in 0..5 {
        let next = repo
            .find_reference(&name)
            .ok()
            .and_then(|at| at.symbolic_target().ok().flatten().map(str::to_string));
        match next {
            Some(next) => name = next,
            None => break,
        }
    }
    let mut moving = repo.transaction().map_err(|e| failed("lock HEAD", &e))?;
    // both, as git: `HEAD` stays on the branch while it moves
    let branch = (name != "HEAD").then_some(name.as_str());
    for locked in std::iter::once("HEAD").chain(branch) {
        moving
            .lock_ref(locked)
            .map_err(|e| failed(&format!("lock {locked}"), &e))?;
    }
    let held = repo.refname_to_id(&name).ok();
    if held != from.map(oid).transpose()? {
        return Err(GitError(format!("{name} moved meanwhile: run it again")));
    }
    between()?;
    let git = open(place)?;
    let committer = match git.committer() {
        Some(who) => {
            let who = who.map_err(|e| failed("read the committer", &e))?;
            let time = who.time().map_err(|e| failed("read the committer", &e))?;
            let time = git2::Time::new(time.seconds, time.offset / 60);
            let name = who.name.to_string();
            git2::Signature::new(&name, &who.email.to_string(), &time).ok()
        }
        None => None,
    };
    moving
        .set_target(&name, oid(to)?, committer.as_ref(), log)
        .and_then(|()| moving.commit())
        .map_err(|e| failed(&format!("move {name}"), &e))
}
