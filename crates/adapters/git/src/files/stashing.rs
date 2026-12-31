//! `git stash`: what it holds is read here as git reads it, and the worktree is cleaned and the stash applied through the
//! door. libgit2 writes its commits and drops them; its own stash takes a file left out of the worktree for deleted, and
//! follows a link out of it.

use specforge_effects::git::{GitError, GitPlace, Sha};

use super::looking::{LEFT, refuse_other};
use super::{
    ASSUMED, Entries, Files, Labels, Paths, Stands, Way, announced, converted, copied, entries,
    head_commit, is_link, same, skipped, tree_in, tree_of, unmerged, unread,
};
use crate::failed;
use crate::head::HeldHead;
use crate::letters::{own, shown, told};

/// The trees of a stash, as the indexes that write them.
struct Aside {
    /// What is staged.
    staged: git2::Index,
    /// That, with every tracked file as the disk has it.
    files: git2::Index,
    /// The untracked files, when they are asked for and there is one.
    loose: Option<git2::Index>,
}

/// The changes of the index and the worktree set aside, the untracked files too when asked, and the tree as `HEAD` has
/// it; none when there is nothing to set aside. `held` takes the locks git takes once there is something: everything that
/// can refuse the stash is asked before it is recorded, and an untracked file goes only once the stash holds it.
pub(crate) fn push<'r>(
    repo: &git2::Repository,
    place: &GitPlace,
    message: Option<&str>,
    untracked: bool,
    held: impl FnOnce() -> Result<HeldHead<'r>, GitError>,
) -> Result<Option<Sha>, GitError> {
    const WHAT: &str = "stash the changes";
    let at = |e: git2::Error| failed(WHAT, &e);
    let Some(base) = head_commit(repo)? else {
        return Err(failed(
            WHAT,
            &"HEAD has no commit yet, and a stash is made on one: commit first",
        ));
    };
    let head = entries(&tree_of(Some(&base))?);
    let loose = match untracked {
        true => Files::of(repo, place, WHAT)?.untracked()?,
        false => Paths::new(),
    };
    let aside = Files::of(repo, place, WHAT)?.aside(&head, &loose);
    // the index in memory was only a way to read the files
    (repo.index().and_then(|mut index| index.read(true))).map_err(at)?;
    let Some(mut aside) = aside? else {
        return Ok(None);
    };
    let mut back = Files::of(repo, place, WHAT)?;
    let mut plan = back.backwards(&head, true, &loose)?;
    plan.loose = loose;
    if !untracked {
        // git deletes these: nobody asked to lose them, and the stash would not have them
        let over: Paths = (plan.write.keys())
            .filter(|path| !matches!(back.stands(path), Ok(Stands::Nothing | Stands::File)))
            .cloned()
            .collect();
        back.free(&over, &plan)?;
    }
    let ready = back.decided(plan, None)?;

    let held = held()?;
    let named = |e: git2::Error| failed("name who stashes (user.name, user.email)", &e);
    let config = crate::open(place)?;
    let signed = |who: Result<git2::Signature<'static>, git2::Error>| {
        let who = who.map_err(named)?;
        let name = own(&config, who.name_bytes(), "user.name")?;
        let email = own(&config, who.email_bytes(), "user.email")?;
        git2::Signature::new(&name, &email, &who.when()).map_err(named)
    };
    let author = signed(repo.author_from_env())?;
    let committer = signed(repo.committer_from_env())?;
    let record = |index: &mut git2::Index, message: &str, parents: &[&git2::Commit<'_>]| {
        let tree = index
            .write_tree_to(repo)
            .and_then(|tree| repo.find_tree(tree))?;
        let made = repo.commit(None, &author, &committer, message, &tree, parents)?;
        repo.find_commit(made)
    };
    let head_ref = repo.head().map_err(at)?;
    let branch = match head_ref.is_branch() {
        true => shown(head_ref.shorthand_bytes()).into_owned(),
        false => "(no branch)".into(),
    };
    let on = format!(
        "{branch}: {} {}",
        String::from_utf8_lossy(&base.as_object().short_id().map_err(at)?),
        told(&base, base.summary_bytes().unwrap_or_default())
    );
    let staged = record(&mut aside.staged, &format!("index on {on}\n"), &[&base]).map_err(at)?;
    let beside = (aside.loose.as_mut())
        .map(|loose| record(loose, &format!("untracked files on {on}\n"), &[]))
        .transpose()
        .map_err(at)?;
    let message = match message {
        Some(message) => format!("On {branch}: {message}"),
        None => format!("WIP on {on}"),
    };
    let parents: Vec<&git2::Commit<'_>> = [&base, &staged].into_iter().chain(&beside).collect();
    let stash = record(&mut aside.files, &message, &parents).map_err(at)?;
    // as git writes a reflog's: on one line
    let line = message.split_whitespace().collect::<Vec<_>>().join(" ");
    repo.reference_ensure_log("refs/stash")
        .and_then(|()| repo.reference("refs/stash", stash.id(), true, &line))
        .map_err(at)?;

    back.carried(ready).map_err(|why| {
        GitError(format!(
            "{why}. The stash is made all the same and holds the changes: take it off with specforge git stash pop once \
             the files can be written"
        ))
    })?;
    held.stays(Some("HEAD"))?;
    Ok(Some(Sha::new(stash.id().to_string())))
}

/// Each stash and its label, the last one first: libgit2's own list ends the process at a label that is not UTF-8.
pub(crate) fn stashed(repo: &git2::Repository) -> Result<Vec<(git2::Oid, Vec<u8>)>, git2::Error> {
    if repo.find_reference("refs/stash").is_err() {
        return Ok(Vec::new());
    }
    let log = repo.reflog("refs/stash")?;
    let entry = |entry: git2::ReflogEntry<'_>| {
        let label = entry.message_bytes().unwrap_or_default();
        (entry.id_new(), label.to_vec())
    };
    Ok(log.iter().map(entry).collect())
}

/// The stash at `at` applied onto the index and the files, and dropped, as git: what it changes comes back unstaged, a
/// file it adds staged. Where it conflicts, the conflict is left in the files and the stash stays.
pub(crate) fn pop(
    repo: &mut git2::Repository,
    place: &GitPlace,
    at: usize,
) -> Result<(), GitError> {
    let what = format!("apply stash@{{{at}}}");
    let failing = |e: git2::Error| failed(&what, &e);
    let Some((oid, _)) = stashed(repo).map_err(failing)?.into_iter().nth(at) else {
        return Err(failed(&what, &"there is no such stash"));
    };
    let conflicts = {
        let repo = &*repo;
        let stash = repo.find_commit(oid).map_err(failing)?;
        let base = stash
            .parent(0)
            .and_then(|base| base.tree())
            .map_err(failing)?;
        let mut index = repo.index().map_err(failing)?;
        if index.has_conflicts() {
            return Err(failed(
                &what,
                &"the index holds a conflict: resolve it first",
            ));
        }
        let ours = crate::write::written_tree(repo, &mut index)?;
        drop(index);
        let ours = repo.find_tree(ours).map_err(failing)?;
        let mut merged = repo
            .merge_trees(&base, &ours, &stash.tree().map_err(failing)?, None)
            .map_err(failing)?;
        let loose = match stash.parent(2) {
            Ok(loose) => entries(&tree_of(Some(&loose))?),
            Err(_) => Entries::new(),
        };
        let labels = Labels {
            base: "Stash base".into(),
            ours: "Updated upstream".into(),
            theirs: "Stashed changes".into(),
            other: entries(&tree_of(Some(&stash))?),
            before: entries(&tree_in(&base)?),
        };
        let from = entries(&tree_in(&ours)?);
        Files::of(repo, place, &what)?.applied(&from, &mut merged, &labels, loose)?;
        unmerged(&repo.index().map_err(failing)?)
    };
    if !conflicts.is_empty() {
        return Err(failed(
            &what,
            &format!(
                "{} conflicts with it: the conflict is in the files and the index, as git leaves it, and the stash is \
                 kept: resolve it and stage the files, or put them back with specforge git reset --hard HEAD",
                super::named(&conflicts)
            ),
        ));
    }
    repo.stash_drop(at).map_err(failing)
}

impl Files<'_> {
    /// The untracked files, but a repository of its own.
    fn untracked(&self) -> Result<Paths, GitError> {
        let mut out = Paths::new();
        for path in self.loose(false, &Default::default())? {
            if self.stands(&path)? == Stands::File {
                out.insert(path);
            }
        }
        Ok(out)
    }

    /// What a stash of the index, the files and `loose` holds, `head` the files it is made on; none when nothing of them
    /// changed. The index in memory is not the one to write after it.
    fn aside(mut self, head: &Entries, loose: &Paths) -> Result<Option<Aside>, GitError> {
        if !self.unmerged.is_empty() {
            return Err(self.refused(&self.unmerged, "in conflict: resolve it first"));
        }
        let mut changed = self.changed(None)?;
        // a file in the place of a repository is the person's, and goes with the rest; as in git, it is no change by itself
        let mut instead = Paths::new();
        for (path, now) in self.held.iter().filter(|(_, now)| is_link(now)) {
            let file = changed.remove(path).is_some() && self.stands(path)? == Stands::File;
            if file && !skipped(now) && now.flags & ASSUMED == 0 {
                instead.insert(path.clone());
            }
        }
        // as git, which looks at no file of a flagged entry, nor at a submodule's folder
        let mut work: Paths = (changed.into_keys())
            .filter(|path| {
                (self.held.get(path)).is_none_or(|now| !skipped(now) && now.flags & ASSUMED == 0)
            })
            .collect();
        let own = |entry: &&git2::IndexEntry| !is_link(entry) && !announced(entry);
        let staged = (head.keys().chain(self.held.keys())).any(|path| {
            let (was, now) = (head.get(path).filter(own), self.held.get(path).filter(own));
            !super::alike(was, now)
        });
        if work.is_empty() && !staged && loose.is_empty() {
            return Ok(None);
        }
        work.append(&mut instead);
        let mut later = Paths::new();
        for (path, _) in self.held.iter().filter(|(_, entry)| announced(entry)) {
            if self.stands(path)? != Stands::Nothing {
                later.insert(path.clone());
            }
        }
        if !later.is_empty() {
            return Err(self.refused(
                &later,
                "only announced (git add -N), so a stash would not hold it: stage it first (specforge git add)",
            ));
        }
        // a file taken out of the index is still the person's
        for path in head.keys().filter(|path| !self.held.contains_key(*path)) {
            if self.stands(path)? == Stands::File {
                work.insert(path.clone());
            }
        }
        let write = |e: git2::Error| failed("read the files", &e);
        let mut aside = Aside {
            staged: git2::Index::new().map_err(write)?,
            files: git2::Index::new().map_err(write)?,
            loose: None,
        };
        for entry in self.held.values().filter(|entry| !announced(entry)) {
            let entry = unread(entry, 0, 0);
            aside.staged.add(&entry).map_err(write)?;
            aside.files.add(&entry).map_err(write)?;
        }
        for path in &work {
            match self.stands(path)? {
                Stands::File => {
                    let entry = self.read(path)?;
                    aside.files.add(&entry).map_err(write)?;
                }
                Stands::Behind(above) if above.is_symlink() => {
                    let one = Paths::from([path.clone()]);
                    return Err(self.refused(&one, "beyond a symbolic link: it is not set aside"));
                }
                // as git: what is staged of a new file is in the stash though the file is gone
                _ if !head.contains_key(path) => {}
                _ => (aside.files.remove_path(gix::path::from_byte_slice(path))).map_err(write)?,
            }
        }
        if !loose.is_empty() {
            let mut beside = git2::Index::new().map_err(write)?;
            for path in loose {
                beside.add(&self.read(path)?).map_err(write)?;
            }
            aside.loose = Some(beside);
        }
        Ok(Some(aside))
    }

    /// The file at `path` in the repository's store, and its entry.
    fn read(&mut self, path: &[u8]) -> Result<git2::IndexEntry, GitError> {
        let at = gix::path::from_byte_slice(path);
        refuse_other(self.top, at)?;
        if let Some(why) = converted(self.repo, at, Way::In)? {
            return Err(failed(&self.what, &format!("{why}: use git for it")));
        }
        let read = |e: git2::Error| failed(&format!("read {}", at.display()), &e);
        self.index.add_path(at).map_err(read)?;
        let entry = (self.index.get_path(at, 0))
            .ok_or_else(|| read(git2::Error::from_str("it is gone")))?;
        let mut entry = unread(&entry, 0, 0);
        entry.path = path.to_vec();
        Ok(entry)
    }

    /// A stash applied onto `from`, the index's files: `to` is what the two make, `loose` the untracked files it holds.
    /// As git, only a file it adds is staged, unless something conflicts.
    fn applied(
        mut self,
        from: &Entries,
        to: &mut git2::Index,
        labels: &Labels,
        loose: Entries,
    ) -> Result<(), GitError> {
        let mut plan = self.ahead(from, to, Some(labels))?;
        if plan.conflicts.is_empty() {
            for (path, was) in self.held.iter().filter(|(_, was)| !announced(was)) {
                plan.unindexed.remove(path);
                let Some(new) = plan.index.get(path).filter(|new| !same(new, was)) else {
                    continue;
                };
                // left out of the worktree: its change is nowhere but in the file
                if skipped(new) && !plan.write.contains_key(path) {
                    let new = copied(new);
                    plan.write.insert(path.clone(), new);
                }
                plan.set(path, was, skipped(was));
            }
        }
        let mut taken = Paths::new();
        for (path, entry) in loose.into_iter().filter(|(_, entry)| !is_link(entry)) {
            // git's stash has a file taken out of the index twice
            if plan.write.get(&path).is_some_and(|new| same(new, &entry)) {
                continue;
            }
            taken.extend(self.taken(&path, &plan)?);
            plan.write.insert(path, entry);
        }
        if !taken.is_empty() {
            return Err(self.refused(&taken, LEFT));
        }
        self.done(plan, Some((to, labels)))
    }

    /// What will stand where an untracked file at `path` goes, once `plan` is done.
    fn taken(&self, path: &[u8], plan: &super::Plan) -> Result<Option<Vec<u8>>, GitError> {
        let goes = plan.write.contains_key(path)
            || plan.edited.contains_key(path)
            || plan.conflicts.contains(path);
        let at = match self.stands(path)? {
            _ if goes => path.to_vec(),
            Stands::Nothing => return Ok(None),
            Stands::File => path.to_vec(),
            Stands::Behind(above) => self.path_of(&above),
            Stands::Folder => return self.untracked_under(path, plan),
        };
        Ok((!plan.gone.contains(&at)).then_some(at))
    }
}
