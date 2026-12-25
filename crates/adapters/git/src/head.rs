//! `HEAD` and what moves the branch it is on: a commit, a fast-forward, a reset, a switch.

use specforge_effects::git::{GitError, GitPlace, Sha};
use specforge_effects::leftover::{Leftover, whole};

use crate::held::not_made;
use crate::shared::{Shared, shared};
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

/// Who `place`'s configuration names as the committer, for a reflog line; none when it names nobody.
fn committer(place: &GitPlace) -> Result<Option<git2::Signature<'static>>, GitError> {
    let git = open(place)?;
    let Some(who) = git.committer() else {
        return Ok(None);
    };
    let who = who.map_err(|e| failed("read the committer", &e))?;
    let time = who.time().map_err(|e| failed("read the committer", &e))?;
    let time = git2::Time::new(time.seconds, time.offset / 60);
    let name = who.name.to_string();
    Ok(git2::Signature::new(&name, &who.email.to_string(), &time).ok())
}

/// `HEAD` held: locked, and the branch it is on too when that moves, from before the first change to the end, so no
/// other git moves either meanwhile and one that holds a lock is found first (D-36(8)). Dropped, both are as they were.
/// libgit2's transaction and not gix's, which never returns (gix-ref 0.64) when another git holds the lock of the branch
/// `HEAD` leads to.
pub(crate) struct HeldHead<'r> {
    place: &'r GitPlace,
    moving: git2::Transaction<'r>,
    /// The locks it holds, for a signal to remove.
    locks: Vec<Leftover>,
    /// The last ref `HEAD` leads to; `HEAD` itself when it is detached.
    name: String,
    /// The commit it names; none before the first.
    pub(crate) at: Option<Sha>,
    who: Option<git2::Signature<'static>>,
    _shared: Shared,
}

impl<'r> HeldHead<'r> {
    /// `HEAD` and its branch held, to do `what`. `repo` is a handle of its own: the transaction borrows it.
    pub(crate) fn of(
        repo: &'r git2::Repository,
        place: &'r GitPlace,
        what: &str,
    ) -> Result<Self, GitError> {
        let mut held = Self::alone(repo, place, what)?;
        if held.name != "HEAD" {
            let branch = held.name.clone();
            held.lock(&branch, what)?;
            held.read(repo);
        }
        Ok(held)
    }

    /// Nothing held yet: what a new branch or tag starts from.
    pub(crate) fn unlocked(
        repo: &'r git2::Repository,
        place: &'r GitPlace,
        what: &str,
    ) -> Result<Self, GitError> {
        Ok(HeldHead {
            place,
            moving: repo.transaction().map_err(|e| failed(what, &e))?,
            locks: Vec::new(),
            name: String::new(),
            at: None,
            who: committer(place)?,
            _shared: shared(place)?,
        })
    }

    /// `HEAD` alone held: what a switch moves.
    pub(crate) fn alone(
        repo: &'r git2::Repository,
        place: &'r GitPlace,
        what: &str,
    ) -> Result<Self, GitError> {
        let mut held = Self::unlocked(repo, place, what)?;
        held.lock("HEAD", what)?;
        held.read(repo);
        Ok(held)
    }

    fn read(&mut self, repo: &git2::Repository) {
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
        self.at = (repo.refname_to_id(&name).ok()).map(|oid| Sha::new(oid.to_string()));
        self.name = name;
    }

    /// The ref `name` held too.
    pub(crate) fn lock(&mut self, name: &str, what: &str) -> Result<(), GitError> {
        let dir = match name {
            "HEAD" => &self.place.git_dir,
            _ => &self.place.common_dir,
        };
        let path = dir.join(format!("{name}.lock"));
        whole(|| {
            self.moving
                .lock_ref(name)
                .map_err(|e| not_made(what, &path, &e))?;
            self.locks.push(Leftover::listed(&path));
            Ok(())
        })
    }

    /// What was set written, and every lock gone.
    fn done(self, what: &str) -> Result<(), GitError> {
        let HeldHead { moving, locks, .. } = self;
        whole(|| {
            let done = moving.commit();
            drop(locks);
            done
        })
        .map_err(|e| failed(what, &e))
    }

    /// The branch, or a detached `HEAD` itself, on `to`, with `log` in the reflog of each.
    pub(crate) fn move_to(mut self, to: &Sha, log: &str) -> Result<(), GitError> {
        let name = std::mem::take(&mut self.name);
        self.make(&name, to, log)
    }

    /// The ref `name`, [`HeldHead::lock`]ed, on `to`.
    pub(crate) fn make(mut self, name: &str, to: &Sha, log: &str) -> Result<(), GitError> {
        let what = format!("move {name}");
        self.moving
            .set_target(name, oid(to)?, self.who.as_ref(), log)
            .map_err(|e| failed(&what, &e))?;
        self.done(&what)
    }

    /// `HEAD` on the ref `full`, [`HeldHead::lock`]ed and put on `made` first when it is made for this.
    pub(crate) fn switch_to(mut self, full: &str, made: Option<&Sha>) -> Result<(), GitError> {
        let short = |name: &str| name.trim_start_matches("refs/heads/").to_string();
        let from = match (self.name.as_str(), &self.at) {
            ("HEAD", Some(at)) => at.as_str().to_string(),
            (name, _) => short(name),
        };
        let to = short(full);
        let who = self.who.as_ref();
        let moving = &mut self.moving;
        made.map_or(Ok(()), |at| {
            let log = format!("branch: Created from {}", at.short());
            moving.set_target(full, git2::Oid::from_str(at.as_str())?, who, &log)
        })
        .and_then(|()| {
            let log = format!("checkout: moving from {from} to {to}");
            moving.set_symbolic_target("HEAD", full, who, &log)
        })
        .map_err(|e| failed(&format!("move HEAD to {to}"), &e))?;
        self.done(&format!("move HEAD to {to}"))
    }
}
