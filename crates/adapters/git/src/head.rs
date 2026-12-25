//! `HEAD` and what moves the branch it is on: a commit, a fast-forward, a reset, a switch.

use std::io::Write;

use specforge_effects::git::{GitError, GitPlace, Sha};
use specforge_effects::leftover::{Leftover, whole};

use crate::held::not_made;
use crate::letters::{own, shown};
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
    // only a label of a ref's log: a commit by this name is refused where it cannot be read
    let told = |bytes| own(&git, bytes, "a name").unwrap_or_else(|_| shown(bytes, None).into());
    Ok(git2::Signature::new(&told(who.name), &told(who.email), &time).ok())
}

/// `ORIG_HEAD`: where `HEAD` was before a merge or a reset, for the person and for a `post-merge` hook.
pub(crate) fn moving_from(place: &GitPlace, head: Option<&Sha>) -> Result<(), GitError> {
    let Some(head) = head else { return Ok(()) };
    std::fs::write(
        place.git_dir.join("ORIG_HEAD"),
        format!("{}\n", head.as_str()),
    )
    .map_err(|e| failed("write ORIG_HEAD", &e))
}

/// Lines of the reflog of `place`'s `HEAD`: from where, to where, and what is said. libgit2 writes one where a ref moves;
/// git also does for a reset to where `HEAD` is, and for a worktree it makes.
pub(crate) fn logged(
    place: &GitPlace,
    lines: &[(Option<&Sha>, &Sha, &str)],
) -> Result<(), GitError> {
    let path = place.git_dir.join("logs/HEAD");
    let config = open(place)?;
    let kept = config.config_snapshot().boolean("core.logAllRefUpdates") != Some(false);
    if !kept && !path.exists() {
        return Ok(());
    }
    let who = match committer(place)? {
        Some(who) => {
            let (when, zone) = (who.when().seconds(), who.when().offset_minutes());
            format!(
                "{} <{}> {when} {}{:02}{:02}",
                String::from_utf8_lossy(who.name_bytes()),
                String::from_utf8_lossy(who.email_bytes()),
                if zone < 0 { '-' } else { '+' },
                zone.abs() / 60,
                zone.abs() % 60
            )
        }
        // as libgit2 names nobody
        None => format!("unknown <unknown> {} +0000", now()),
    };
    let none = "0".repeat(40);
    let text: String = (lines.iter())
        .map(|(from, to, said)| {
            let from = from.map_or(none.as_str(), Sha::as_str);
            // a line of it is one line
            let said = said.split_whitespace().collect::<Vec<_>>().join(" ");
            let tab = if said.is_empty() { "" } else { "\t" };
            format!("{from} {} {who}{tab}{said}\n", to.as_str())
        })
        .collect();
    std::fs::create_dir_all(place.git_dir.join("logs"))
        .and_then(|()| {
            (std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(&path))?
            .write_all(text.as_bytes())
        })
        .map_err(|e| failed("write HEAD's reflog", &e))
}

fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| since.as_secs())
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

    /// The branch, or a detached `HEAD` itself, on `to`, with `log` in the reflog of each. As git, one that is there
    /// already gets a line in `HEAD`'s alone.
    pub(crate) fn move_to(mut self, to: &Sha, log: &str) -> Result<(), GitError> {
        if self.at.as_ref() == Some(to) {
            return logged(self.place, &[(Some(to), to, log)]);
        }
        let name = std::mem::take(&mut self.name);
        self.make(&name, to, log)
    }

    /// `HEAD` where it is, as git ends a stash and an abort: with a reset, to what it calls `named`.
    pub(crate) fn stays(self, named: Option<&str>) -> Result<(), GitError> {
        let Some(at) = self.at.clone() else {
            return Ok(());
        };
        moving_from(self.place, Some(&at))?;
        self.move_to(&at, &resetting(named.unwrap_or(at.as_str())))
    }

    /// The ref `name`, [`HeldHead::lock`]ed, on `to`.
    pub(crate) fn make(mut self, name: &str, to: &Sha, log: &str) -> Result<(), GitError> {
        let what = format!("move {name}");
        self.moving
            .set_target(name, oid(to)?, self.who.as_ref(), log)
            .map_err(|e| failed(&what, &e))?;
        self.done(&what)
    }

    /// `HEAD` on the ref `full`.
    pub(crate) fn switch_to(mut self, full: &str) -> Result<(), GitError> {
        let short = |name: &str| name.trim_start_matches("refs/heads/").to_string();
        let from = match (self.name.as_str(), &self.at) {
            ("HEAD", Some(at)) => at.as_str().to_string(),
            (name, _) => short(name),
        };
        let to = short(full);
        let what = format!("move HEAD to {to}");
        // what `git switch -` reads
        let log = format!("checkout: moving from {from} to {to}");
        self.moving
            .set_symbolic_target("HEAD", full, self.who.as_ref(), &log)
            .map_err(|e| failed(&what, &e))?;
        self.done(&what)
    }
}

/// What git's reflog says of a reset to what a person calls `named`.
pub(crate) fn resetting(named: &str) -> String {
    format!("reset: moving to {named}")
}

/// What it says of a branch made at what a person calls `named`.
pub(crate) fn created(named: &str) -> String {
    format!("branch: Created from {named}")
}
