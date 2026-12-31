//! A plan carried out: what cannot be done whole is found first, each file written in the git directory; then the files
//! that go, then those that come, and last the index. A failure in the middle puts every file back.

use std::path::Path;

use specforge_common::remedy::printable;
use specforge_effects::git::GitError;

use super::journal::Journal;
use super::made::{Made, One, scratch};
use super::{Files, Labels, Paths, Plan, STAGES, Stands, is_link, stamped};
use crate::failed;

/// A plan that can be carried out: every file it writes is written, elsewhere.
pub(super) struct Ready {
    plan: Plan,
    made: Made,
    /// The sides of its conflicts, as the index has them.
    sides: Vec<git2::IndexEntry>,
}

impl Files<'_> {
    /// `plan` with its files made, and the index in memory as it will be; an error where it cannot all be done. `merged` has
    /// the conflicts of `plan`, and is left with them alone.
    pub(super) fn decided(
        &mut self,
        plan: Plan,
        merged: Option<(&mut git2::Index, &Labels)>,
    ) -> Result<Ready, GitError> {
        let mut land = Paths::new();
        for (path, entry) in &plan.write {
            match is_link(entry) {
                true if self.stands(path)? == Stands::Folder => {}
                _ => _ = land.insert(path.clone()),
            }
        }
        land.extend(plan.conflicts.difference(&plan.links).cloned());
        let (mut kept, mut unseen) = (Paths::new(), Paths::new());
        for path in &land {
            let over = match self.stands(path)? {
                Stands::Nothing | Stands::File => continue,
                Stands::Folder if self.repository_under(&self.at(path)?)? => {
                    kept.insert(path.clone());
                    continue;
                }
                Stands::Folder => path.clone(),
                Stands::Behind(above) => self.path_of(&above),
            };
            if self.unseen(&over, &plan)? {
                unseen.insert(over);
            }
        }
        if !kept.is_empty() {
            return Err(self.refused(
                &kept,
                "a repository of its own is there, where this puts a file: move it away first",
            ));
        }
        if !unseen.is_empty() {
            return Err(self.refused(
                &unseen,
                "something else is there, in a folder that cannot be listed, so no commit and no stash has it: move it away \
                 first, or make the folder one you can list",
            ));
        }
        self.indexed(&plan)?;
        let mut sides = Vec::new();
        if let Some((merged, _)) = &merged {
            sides.extend(merged.iter().filter(|side| side.flags & STAGES != 0));
        }
        let mut made = self.made(&plan, merged)?;
        // as git: the mode of the side that changed it, and ours where both did
        for one in made.files.iter_mut().filter(|one| one.id.is_none()) {
            let mode = |stage: u16| {
                (sides.iter())
                    .find(|side| side.path == one.path && (side.flags & STAGES) >> 12 == stage)
                    .map(|side| side.mode)
            };
            if let (Some(ours), Some(theirs)) = (mode(2), mode(3)) {
                let changed = ours != theirs && mode(1) != Some(ours);
                one.runs = (if changed { ours } else { theirs }) & 0o111 != 0;
            }
        }
        // both sides of a conflict are somewhere, before the file at its path goes
        for path in plan.conflicts.difference(&plan.links) {
            let has = |stage: u16| {
                !plan.settled.contains(&(path.clone(), stage.into()))
                    && (sides.iter())
                        .any(|side| side.path == *path && (side.flags & STAGES) >> 12 == stage)
            };
            let beside = [path, b"~".as_slice()].concat();
            let written = |one: &One| one.path == *path || one.path.starts_with(&beside);
            if made.files.iter().any(written) || !has(2) && !has(3) {
                continue;
            }
            let over = (made.files.iter()).find(|one| one.path.eq_ignore_ascii_case(path));
            match over.filter(|_| !(has(2) && has(3))) {
                None => return Err(self.unwritten(path)),
                Some(over) if !merged_in(&over.at).map_err(|e| failed(&self.what, &e))? => {
                    return Err(self.one_of_two(path, &over.path));
                }
                Some(_) => {}
            }
        }
        // a renamed file is at one name alone, which this disk may take for another's
        for path in plan.edited.keys().filter(|_| self.folds()) {
            let over = |one: &&One| one.path != *path && one.path.eq_ignore_ascii_case(path);
            if let Some(over) = made.files.iter().find(over) {
                return Err(self.one_of_two(path, &over.path));
            }
        }
        // libgit2 names some of a conflict's files by itself, where it sees none of what is on the disk
        let mut taken: Paths = made.files.iter().map(|one| one.path.clone()).collect();
        let made_up = |path: &[u8]| {
            let side = |of: &Vec<u8>| path.strip_prefix(of.as_slice());
            (plan.conflicts.iter().filter_map(side)).any(|side| side.starts_with(b"~"))
        };
        let mut named: Paths = plan.edited.keys().cloned().collect();
        for one in made.files.iter_mut().filter(|one| one.id.is_none()) {
            if !land.contains(&one.path) && made_up(&one.path) {
                taken.remove(&one.path);
                one.path = self.unused(std::mem::take(&mut one.path), &taken)?;
                taken.insert(one.path.clone());
            }
            named.insert(one.path.clone());
        }
        named.retain(|path| !land.contains(path));
        self.free(&named, &plan)?;
        Ok(Ready { plan, made, sides })
    }

    fn one_of_two(&self, path: &[u8], other: &[u8]) -> GitError {
        self.refused(
            &Paths::from([path.to_vec(), other.to_vec()]),
            "in conflict, and one file on this disk, which has room for one of the two: merge them where names that differ in \
             case are two files",
        )
    }

    /// `plan` carried out, decided to the end first, so what is refused moved nothing.
    pub(super) fn done(
        &mut self,
        plan: Plan,
        merged: Option<(&mut git2::Index, &Labels)>,
    ) -> Result<(), GitError> {
        let ready = self.decided(plan, merged)?;
        self.carried(ready)
    }

    /// `ready` carried out. Every file is as it was when it fails.
    pub(super) fn carried(&mut self, ready: Ready) -> Result<(), GitError> {
        let Ready { plan, made, sides } = ready;
        self.undone(made.dir.path(), |files, journal| {
            if let Some(why) = files.off(&plan.loose, journal)? {
                return Err(why);
            }
            files.emptied(&plan.loose, journal)?;
            if let Some(why) = files.off(&plan.gone, journal)? {
                // as git: the file stays, as one the index does not hold
                eprintln!("{}", printable(&why.0));
            }
            // as git, where names that differ in case are one: what `restore` writes comes into the folder it empties, and
            // what another verb writes is under a folder of its own name
            if !plan.restoring {
                files.emptied(&plan.gone, journal)?;
            }
            for path in plan
                .write
                .iter()
                .filter(|(_, entry)| is_link(entry))
                .map(|(path, _)| path)
            {
                if files.stands(path)? != Stands::Folder {
                    files.cleared(path, journal)?;
                    let at = files.at(path)?;
                    (journal.made(&at))
                        .map_err(|e| failed(&format!("make {}", at.display()), &e))?;
                }
            }
            // a conflict libgit2 writes under other names leaves no side at its path, where no mark would say so
            let mut unmarked = plan.conflicts.clone();
            unmarked.retain(|path| {
                files.held.contains_key(path)
                    && !plan.links.contains(path)
                    && !made.files.iter().any(|one| one.path == *path)
            });
            if let Some(why) = files.off(&unmarked, journal)? {
                return Err(why);
            }
            files.emptied(&unmarked, journal)?;
            for one in &made.files {
                files.placed(one, &plan, journal)?;
            }
            if plan.restoring {
                files.emptied(&plan.gone, journal)?;
            }
            let write = |e: git2::Error| failed("write the index", &e);
            for path in &plan.conflicts {
                (files.index.remove_path(gix::path::from_byte_slice(path))).map_err(write)?;
            }
            for side in &sides {
                files.index.add(side).map_err(write)?;
            }
            // whatever the cause: a file that is not there would be a deletion nobody made
            for one in &made.files {
                if files.stands(&one.path)? != Stands::File {
                    let path = String::from_utf8_lossy(&one.path);
                    let why = format!("{} was written and is not there", printable(&path));
                    return Err(failed(&files.what, &why));
                }
            }
            files.saved()
        })
    }

    /// The files of `plan` that go off the disk and out of the index: what says that one stays, when one does.
    pub(super) fn taken_off(&mut self, plan: &Plan) -> Result<Option<GitError>, GitError> {
        let dir = scratch(self.repo).map_err(|e| failed(&self.what, &e))?;
        self.undone(dir.path(), |files, journal| {
            // the files first, as git: one that cannot go before any went leaves everything as it was
            let left = files.off(&plan.gone, journal)?;
            files.emptied(&plan.gone, journal)?;
            files.indexed(plan)?;
            files.saved()?;
            Ok(left)
        })
    }

    /// `change` with a journal kept in `scratch`; when it fails, each of its steps undone.
    fn undone<T>(
        &mut self,
        scratch: &Path,
        change: impl FnOnce(&mut Self, &mut Journal) -> Result<T, GitError>,
    ) -> Result<T, GitError> {
        let mut journal = Journal::of(scratch).map_err(|e| failed(&self.what, &e))?;
        change(self, &mut journal).map_err(|why| journal.back(&why, self.repo.path()))
    }

    /// The index in memory as `plan` has it.
    pub(super) fn indexed(&mut self, plan: &Plan) -> Result<(), GitError> {
        let write = |e: git2::Error| failed("write the index", &e);
        let conflicted = self.unmerged.iter().filter(|p| plan.index.contains_key(*p));
        for path in plan.unindexed.iter().chain(conflicted) {
            (self.index.remove_path(gix::path::from_byte_slice(path))).map_err(write)?;
        }
        for entry in plan.index.values() {
            self.index.add(entry).map_err(write)?;
        }
        Ok(())
    }

    pub(super) fn saved(&mut self) -> Result<(), GitError> {
        crate::racy::write_index(self.repo, &mut self.index)
    }

    /// The files at `paths` off the disk. A repository's folder goes only when it is empty, a file in its place stays, and
    /// nothing behind a link is touched. `Err` when the first cannot go, for nothing has changed then; `Some` for a later one, which stays.
    fn off(&self, paths: &Paths, journal: &mut Journal) -> Result<Option<GitError>, GitError> {
        let (mut any, mut left) = (false, None);
        for path in paths {
            let at = self.at(path)?;
            let link = self.held.get(path).is_some_and(is_link);
            match self.stands(path)? {
                // the entry is a repository's commit, and a file is no part of one: it is the person's, as in git
                Stands::File if link => {}
                Stands::File => match journal.moved(&at) {
                    Ok(()) => any = true,
                    Err(e) => {
                        let why = failed(&format!("remove {}", at.display()), &e);
                        if !any {
                            return Err(why);
                        }
                        left.get_or_insert(why);
                    }
                },
                Stands::Folder if link => {
                    let _ = journal.unmade(&at);
                }
                Stands::Folder | Stands::Nothing | Stands::Behind(_) => {}
            }
        }
        Ok(left)
    }

    /// The folders the files at `paths` left empty off the disk, but the one this runs in: those of a file that was gone
    /// already too, as git. Nothing behind a link is touched.
    fn emptied(&self, paths: &Paths, journal: &mut Journal) -> Result<(), GitError> {
        let here = std::env::current_dir().and_then(std::fs::canonicalize).ok();
        for path in paths {
            if matches!(self.stands(path)?, Stands::Folder | Stands::Behind(_)) {
                continue;
            }
            let mut dir = self.at(path)?;
            while dir.pop()
                && dir != self.top
                && Some(&dir) != here.as_ref()
                && journal.unmade(&dir).is_ok()
            {}
        }
        Ok(())
    }

    /// Nothing at `path` any more, nor above it where a folder goes.
    fn cleared(&self, path: &[u8], journal: &mut Journal) -> Result<(), GitError> {
        let at = match self.stands(path)? {
            Stands::Nothing => return Ok(()),
            Stands::File | Stands::Folder => self.at(path)?,
            Stands::Behind(above) => above,
        };
        (journal.moved(&at)).map_err(|e| failed(&format!("replace {}", at.display()), &e))
    }

    /// `one` in its place. An entry `plan` puts in the index for it takes what the disk then says of its file.
    fn placed(&mut self, one: &One, plan: &Plan, journal: &mut Journal) -> Result<(), GitError> {
        self.cleared(&one.path, journal)?;
        let at = self.at(&one.path)?;
        let meta = (journal.wrote(&one.at, &at, one.runs))
            .map_err(|e| failed(&format!("write {}", at.display()), &e))?;
        let planned = plan.index.get(&one.path);
        if let Some(planned) = planned.filter(|planned| Some(planned.id) == one.id) {
            (self.index.add(&stamped(planned, &meta)))
                .map_err(|e| failed("write the index", &e))?;
        }
        Ok(())
    }
}

/// Whether the file at `at` holds both sides of a conflict, between its marks.
fn merged_in(at: &Path) -> std::io::Result<bool> {
    let text = std::fs::read(at)?;
    Ok((text.split(|byte| *byte == b'\n')).any(|line| line.starts_with(b"<<<<<<<")))
}

/// Which way a file is converted: into the repository or out of it.
#[derive(Clone, Copy)]
pub(crate) enum Way<'c> {
    /// Whatever the configuration says: a driver it does not give is one whose program is not installed, and the raw
    /// file would be recorded in its place.
    In,
    /// By this configuration: a driver it does not give converts nothing, as in git.
    Out(&'c git2::Config),
}

/// Why libgit2 does not convert the file at `path` as git does: a filter driver its attributes name, or an encoding of
/// the worktree's. None when it does, or when there is nothing to convert.
pub(crate) fn converted(
    repo: &git2::Repository,
    path: &Path,
    way: Way<'_>,
) -> Result<Option<String>, GitError> {
    let from = match way {
        Way::In => git2::AttrCheckFlags::FILE_THEN_INDEX,
        Way::Out(_) => git2::AttrCheckFlags::INDEX_THEN_FILE,
    };
    let value = |name: &str| {
        let value = (repo.get_attr_bytes(path, name, from))
            .map_err(|e| failed("read the attributes", &e))?;
        Ok(match git2::AttrValue::from_bytes(value) {
            git2::AttrValue::String(text) => Some(text.to_string()),
            git2::AttrValue::Bytes(text) => Some(String::from_utf8_lossy(text).into_owned()),
            git2::AttrValue::True | git2::AttrValue::False | git2::AttrValue::Unspecified => None,
        })
    };
    if let Some(driver) = value("filter")? {
        let runs = match way {
            Way::In => true,
            Way::Out(config) => ["smudge", "process", "required"].iter().any(|key| {
                let entry = config.get_entry(&format!("filter.{driver}.{key}"));
                entry.is_ok_and(|entry| !entry.value_bytes().is_empty())
            }),
        };
        if runs {
            return Ok(Some(format!(
                "{} names the filter driver `{driver}` in its attributes, which specforge does not run",
                path.display()
            )));
        }
    }
    Ok(value("working-tree-encoding")?
        .filter(|name| !name.eq_ignore_ascii_case("utf-8") && !name.eq_ignore_ascii_case("utf8"))
        .map(|name| {
            format!(
                "{} is kept in the encoding {name} by its attributes, which specforge does not write",
                path.display()
            )
        }))
}
