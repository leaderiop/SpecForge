//! `git restore`: the named files, their index entries, or both, back as the index, a commit or a side of a conflict has
//! them. What the person has in them is what they asked to lose; what they did not name stays.

use std::collections::{BTreeMap, BTreeSet};
use std::io::ErrorKind;
use std::path::PathBuf;

use specforge_effects::git::{ConflictSide, GitError, Restoring};

use super::{Entries, Files, Paths, Plan, copied, is_link, read_as, same, skipped};
use crate::comparing::typed;
use crate::failed;
use crate::write::pathspecs;

/// An index's stage of each side of a conflict.
fn stage(side: ConflictSide) -> i32 {
    match side {
        ConflictSide::Ours => 2,
        ConflictSide::Theirs => 3,
    }
}

impl Files<'_> {
    /// The files `specs` name put back as `restoring` asks, `source` the files of the commit they come from. A file the
    /// source lacks goes, as in git; one under `skip-worktree` or outside a sparse checkout stays, only its entry moves.
    pub(crate) fn restored(
        mut self,
        specs: &[String],
        source: Option<&Entries>,
        restoring: &Restoring,
    ) -> Result<(), GitError> {
        let known: Paths = (self.held.iter())
            .filter(|(_, entry)| restoring.staged || !skipped(entry))
            .map(|(path, _)| path)
            .chain(&self.unmerged)
            .chain(source.into_iter().flat_map(Entries::keys))
            .filter(|path| restoring.staged || !self.held.get(*path).is_some_and(skipped))
            .cloned()
            .collect();
        let mut specs = pathspecs(&typed(self.repo, specs))?;
        if let Some(spec) = specs.unmatched(&known) {
            return Err(GitError(format!("{spec} did not match any files")));
        }
        let mut named = known;
        named.retain(|path| specs.matches(path));
        let mut plan = Plan {
            restoring: true,
            ..Plan::default()
        };
        let mut stuck = Paths::new();
        // the files, unless only their entries are asked for
        let files = restoring.worktree || !restoring.staged;
        let changed = match files {
            true => {
                let mut changed = self.changed(Some(&named))?;
                let mut held = named.iter().filter_map(|path| self.held.get(path));
                let misspelt = self.misspelt(&mut held)?;
                changed.extend(misspelt.into_iter().map(|path| (path, true)));
                changed
            }
            false => Default::default(),
        };
        let twins = if files {
            self.twins(&named)
        } else {
            Paths::new()
        };
        for path in named {
            // as git, which looks at each file once those before it are written: of two names of one, the last stands
            let changed = changed.contains_key(&path)
                || twins.contains(&path)
                    && (plan.write.keys()).any(|other| other.eq_ignore_ascii_case(&path));
            let conflicted = self.unmerged.contains(&path);
            let now = self.held.get(&path);
            let Some(source) = source else {
                match (now, restoring.side) {
                    (Some(now), _) if changed => {
                        plan.index.insert(path.clone(), copied(now));
                        plan.write.insert(path, copied(now));
                    }
                    (Some(_), _) => {}
                    (None, Some(side)) => {
                        let at = gix::path::from_byte_slice(&path);
                        match self.index.get_path(at, stage(side)) {
                            Some(entry) => _ = plan.write.insert(path, entry),
                            // as git: the side deleted it
                            None => _ = plan.gone.insert(path),
                        }
                    }
                    (None, None) => _ = stuck.insert(path),
                }
                continue;
            };
            let skip = now.map_or(self.outside(&path), skipped);
            let Some(new) = source.get(&path) else {
                match conflicted {
                    true => _ = stuck.insert(path),
                    false if skip => {}
                    false => {
                        if restoring.staged {
                            plan.unindexed.insert(path.clone());
                        }
                        if files {
                            plan.gone.insert(path);
                        }
                    }
                }
                continue;
            };
            let held = now.filter(|now| same(now, new));
            if restoring.staged && held.is_none() {
                plan.set(&path, new, skip);
            }
            if files && !skip && (held.is_none() || changed) {
                if let Some(now) = held {
                    plan.index.insert(path.clone(), copied(now));
                }
                plan.write.insert(path, copied(new));
            }
        }
        if !stuck.is_empty() {
            return Err(self.refused(
                &stuck,
                "in conflict, and there is no one version of it to put back: take a side of it (specforge git restore \
                 --ours, or specforge git restore --theirs), or resolve it and stage it (specforge git add), or take it \
                 out (specforge git rm)",
            ));
        }
        self.done(plan, None)
    }

    /// Those of `paths` that name one file with another of them, on a disk that takes the two for one.
    fn twins(&self, paths: &Paths) -> Paths {
        let mut of = BTreeMap::<Vec<u8>, Vec<&Vec<u8>>>::new();
        if self.folds() {
            for path in paths {
                of.entry(path.to_ascii_lowercase()).or_default().push(path);
            }
        }
        (of.into_values().filter(|names| names.len() > 1))
            .flatten()
            .cloned()
            .collect()
    }

    /// Those of `paths` the disk has under a name of another case, where it takes the two for one, and git would write
    /// again: it looks at the ones whose file is no longer the one the index read. A folder nobody may list says nothing of it.
    pub(super) fn misspelt(
        &self,
        paths: &mut dyn Iterator<Item = &git2::IndexEntry>,
    ) -> Result<Paths, GitError> {
        let mut out = Paths::new();
        if !self.folds() {
            return Ok(out);
        }
        let mut listed: BTreeMap<PathBuf, Option<BTreeSet<_>>> = BTreeMap::new();
        for entry in paths.filter(|entry| !is_link(entry)) {
            let at = self.at(&entry.path)?;
            let (Some(dir), Some(name)) = (at.parent(), at.file_name()) else {
                continue;
            };
            if !std::fs::symlink_metadata(&at).is_ok_and(|meta| !read_as(entry, &meta)) {
                continue;
            }
            if !listed.contains_key(dir) {
                let names = std::fs::read_dir(dir)
                    .and_then(|dir| dir.map(|entry| Ok(entry?.file_name())).collect());
                let names = match names {
                    Err(e) if e.kind() == ErrorKind::PermissionDenied => None,
                    names => {
                        Some(names.map_err(|e| failed(&format!("read {}", dir.display()), &e))?)
                    }
                };
                listed.insert(dir.to_path_buf(), names);
            }
            if (listed[dir].as_ref()).is_some_and(|names| !names.contains(name)) {
                out.insert(entry.path.clone());
            }
        }
        Ok(out)
    }
}
