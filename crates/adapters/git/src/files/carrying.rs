//! A plan carried out: what cannot be done whole is found first, then the files that go, then the way cleared, then the
//! files written by libgit2, each by its name, and last the index.

use std::path::Path;

use specforge_effects::git::GitError;
use specforge_effects::leftover::Leftover;

use super::{Files, Labels, Paths, Plan, STAGES, Stands, announced, copied, is_link, unread};
use crate::failed;

impl Files<'_> {
    /// The paths `plan` puts a file at, with the index in memory as it will be; an error where it cannot all be done.
    pub(super) fn decided(&mut self, plan: &Plan) -> Result<Paths, GitError> {
        let mut land = Paths::new();
        for (path, entry) in &plan.write {
            match is_link(entry) {
                true if self.stands(path)? == Stands::Folder => {}
                _ => _ = land.insert(path.clone()),
            }
        }
        land.extend(self.written_conflicts(plan)?);
        let mut kept = Paths::new();
        for path in &land {
            if self.stands(path)? == Stands::Folder && self.repository_under(&self.at(path)?)? {
                kept.insert(path.clone());
            }
        }
        if !kept.is_empty() {
            return Err(self.refused(
                &kept,
                "a repository of its own is there, where this puts a file: move it away first",
            ));
        }
        self.indexed(plan)?;
        self.undriven(&land)?;
        Ok(land)
    }

    /// The conflicts of `plan` whose sides go in a file: one between a repository's commits is written by nobody.
    fn written_conflicts(&self, plan: &Plan) -> Result<Paths, GitError> {
        let mut out = Paths::new();
        for path in &plan.conflicts {
            let link = self.held.get(path).is_some_and(is_link) || plan.links.contains(path);
            if !link && self.stands(path)? != Stands::Folder {
                out.insert(path.clone());
            }
        }
        Ok(out)
    }

    /// `plan` carried out, decided to the end first, so what is refused moved nothing.
    pub(super) fn done(
        &mut self,
        plan: Plan,
        merged: Option<(&mut git2::Index, Option<&Labels>)>,
    ) -> Result<(), GitError> {
        let land = self.decided(&plan)?;
        let conflicts = self.written_conflicts(&plan)?;
        if let Some(why) = self.off(&plan.gone)? {
            // as git: the file stays, as one the index does not hold
            eprintln!("{why}");
        }
        for path in &land {
            self.cleared(path)?;
        }
        let write = |e: git2::Error| failed("write the index", &e);
        let mut source = git2::Index::new().map_err(write)?;
        for (path, entry) in &plan.write {
            if is_link(entry) {
                std::fs::create_dir_all(self.at(path)?).map_err(|e| failed(&self.what, &e))?;
                continue;
            }
            if announced(entry) {
                // git has the empty file built in, so none may be in the store
                self.repo.blob(b"").map_err(write)?;
            }
            source.add(&unread(entry, 0, 0)).map_err(write)?;
        }
        // the attributes first: they say how the others are written
        let (attributes, rest): (Vec<&[u8]>, Vec<&[u8]>) = (plan.write.iter())
            .filter(|(_, entry)| !is_link(entry))
            .map(|(path, _)| path.as_slice())
            .partition(|path| path.ends_with(b".gitattributes"));
        for names in [attributes, rest] {
            self.written(&mut source, &names, None, &plan)?;
        }
        if let Some((merged, labels)) = merged {
            let names: Vec<&[u8]> = conflicts.iter().map(Vec::as_slice).collect();
            self.written(merged, &names, labels, &plan)?;
            for path in &plan.conflicts {
                let at = gix::path::from_byte_slice(path);
                self.index.remove_path(at).map_err(write)?;
            }
            for side in merged.iter().filter(|side| side.flags & STAGES != 0) {
                self.index.add(&side).map_err(write)?;
            }
        }
        self.saved()
    }

    /// Refused where one of `paths` is written through a program its attributes name, or in an encoding of theirs: libgit2
    /// does neither, and what it would write is not the file.
    fn undriven(&self, paths: &Paths) -> Result<(), GitError> {
        let config = (self.repo.config()).map_err(|e| failed("read the config", &e))?;
        for path in paths {
            let path = gix::path::from_byte_slice(path);
            if let Some(why) = converted(self.repo, path, Way::Out(&config))? {
                return Err(failed(&self.what, &format!("{why}: use git for it")));
            }
        }
        Ok(())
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

    /// The files at `paths` off the disk, and the folders that leaves empty but the one this runs in. A repository's folder
    /// goes only when it is empty, and nothing behind a link is touched. `Err` when the first cannot go, for nothing has
    /// changed then; `Some` for a later one, which stays.
    pub(super) fn off(&self, paths: &Paths) -> Result<Option<GitError>, GitError> {
        let here = std::env::current_dir().and_then(std::fs::canonicalize).ok();
        let (mut any, mut left) = (false, None);
        for path in paths {
            let at = self.at(path)?;
            let done = match self.stands(path)? {
                Stands::File => std::fs::remove_file(&at),
                Stands::Folder => {
                    if self.held.get(path).is_some_and(is_link) {
                        let _ = std::fs::remove_dir(&at);
                    }
                    continue;
                }
                Stands::Nothing | Stands::Behind(_) => continue,
            };
            match done {
                Ok(()) => any = true,
                Err(e) => {
                    let why = failed(&format!("remove {}", at.display()), &e);
                    if !any {
                        return Err(why);
                    }
                    left.get_or_insert(why);
                    continue;
                }
            }
            let mut dir = at;
            while dir.pop()
                && dir != self.top
                && Some(&dir) != here.as_ref()
                && std::fs::remove_dir(&dir).is_ok()
            {}
        }
        Ok(left)
    }

    /// Nothing at `path` any more, nor above it where a folder goes.
    fn cleared(&self, path: &[u8]) -> Result<(), GitError> {
        let at = self.at(path)?;
        let (at, gone) = match self.stands(path)? {
            Stands::Nothing => return Ok(()),
            Stands::File => (at.clone(), std::fs::remove_file(&at)),
            Stands::Folder => (at.clone(), std::fs::remove_dir_all(&at)),
            Stands::Behind(above) => {
                let gone = std::fs::remove_file(&above);
                (above, gone)
            }
        };
        gone.map_err(|e| failed(&format!("replace {}", at.display()), &e))
    }

    /// The files `names` as `source` has them, by libgit2, which knows the line ends, the modes and the links of this
    /// disk. Every name is of a path where nothing stands. An entry `plan` puts in the index takes what the disk then says
    /// of its file.
    fn written(
        &mut self,
        source: &mut git2::Index,
        names: &[&[u8]],
        labels: Option<&Labels>,
        plan: &Plan,
    ) -> Result<(), GitError> {
        // no name would be every name
        if names.is_empty() {
            return Ok(());
        }
        let what = self.what.clone();
        let write = |e: git2::Error| failed(&what, &e);
        // libgit2 writes what differs from `HEAD`'s tree, unless the repository has no index yet: then it writes what it
        // is asked. So it gets one of its own, with no file on the disk, and the attributes the checkout is read by.
        let seen = (self.index.path()).map(|index| index.with_file_name("specforge-written"));
        let seen = Leftover::at(&seen.ok_or_else(|| failed(&what, &"the index has no file"))?);
        let mut disk = git2::Index::open(seen.path()).map_err(write)?;
        for entry in self.held.values().chain(plan.index.values()) {
            if entry.path.ends_with(b".gitattributes") && !plan.unindexed.contains(&entry.path) {
                disk.add(entry).map_err(write)?;
            }
        }
        let mut checkout = git2::build::CheckoutBuilder::new();
        checkout
            .force()
            .remove_untracked(false)
            .allow_conflicts(true)
            .disable_pathspec_match(true);
        if let Some(labels) = labels {
            checkout.ancestor_label(&labels.base).map_err(write)?;
            checkout.our_label(&labels.ours).map_err(write)?;
            checkout.their_label(&labels.theirs).map_err(write)?;
        }
        for name in names {
            checkout.path(*name).map_err(write)?;
        }
        self.repo.set_index(&mut disk).map_err(write)?;
        let done = (self.repo).checkout_index(Some(source), Some(&mut checkout));
        self.repo.set_index(&mut self.index).map_err(write)?;
        done.map_err(write)?;
        for name in names {
            let found = disk.get_path(gix::path::from_byte_slice(name), 0);
            if let (Some(planned), Some(found)) = (plan.index.get(*name), found)
                && planned.id == found.id
            {
                let own = copied(planned);
                let entry = git2::IndexEntry {
                    mode: own.mode,
                    flags: own.flags,
                    flags_extended: own.flags_extended,
                    path: own.path,
                    ..found
                };
                self.index.add(&entry).map_err(write)?;
            }
        }
        Ok(())
    }
}

/// Which way a file is converted: into the repository or out of it.
#[derive(Clone, Copy)]
pub(crate) enum Way<'c> {
    /// Whatever the configuration says: a driver it does not give is one whose program is not installed, and the raw
    /// file would be recorded in its place.
    In,
    /// By this configuration: a driver it does not give converts nothing, as in git.
    Out(&'c git2::Config),
    /// The same, where no file stands yet to say more than the index.
    Fresh(&'c git2::Config),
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
        Way::Fresh(_) => git2::AttrCheckFlags::INDEX_ONLY,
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
            Way::Out(config) | Way::Fresh(config) => {
                ["smudge", "process", "required"].iter().any(|key| {
                    let entry = config.get_entry(&format!("filter.{driver}.{key}"));
                    entry.is_ok_and(|entry| !entry.value_bytes().is_empty())
                })
            }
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
