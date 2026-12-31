//! What a sparse checkout keeps in the worktree. git reads its patterns as ignore rules: the last that names a path, or
//! else the nearest folder above it, says whether it is kept. A cone is written as such patterns too.

use gix::bstr::ByteSlice as _;
use gix::glob::pattern::Case;
use gix::ignore::{Search, search::Ignore};
use specforge_effects::git::{GitError, GitPlace};

use super::{Files, Paths, Plan, SKIP, copied, is_link, skipped};
use crate::{failed, open};

pub(crate) struct Cone {
    kept: Search,
    case: Case,
    /// `sparse.expectFilesOutsideOfPatterns`: a file that is there though it is left out is meant to be.
    expected: bool,
}

impl Cone {
    /// The one of the worktree at `place`; none when it keeps every file.
    pub(crate) fn of(place: &GitPlace) -> Result<Option<Cone>, GitError> {
        let repo = open(place)?;
        let config = repo.config_snapshot();
        let on = |key: &str| config.boolean(key).unwrap_or(false);
        if !on("core.sparseCheckout") {
            return Ok(None);
        }
        let at = place.git_dir.join("info/sparse-checkout");
        let patterns = match std::fs::read(&at) {
            Ok(patterns) => patterns,
            // as git: none is no sparse checkout
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(failed(&format!("read {}", at.display()), &e)),
        };
        let mut kept = Search::default();
        kept.add_patterns_buffer(&patterns, at, None, Ignore::default());
        Ok(Some(Cone {
            kept,
            case: match on("core.ignorecase") {
                true => Case::Fold,
                false => Case::Sensitive,
            },
            expected: on("sparse.expectFilesOutsideOfPatterns"),
        }))
    }

    /// Whether a file it leaves out is expected not to be there.
    pub(crate) fn expects_none(&self) -> bool {
        !self.expected
    }

    /// Whether what is at `path` is kept, a `folder` or a file.
    pub(crate) fn holds(&self, path: &[u8], mut folder: bool) -> bool {
        // no name of a file, though a tree made by hand holds it; gix panics on one
        if path.starts_with(b"/") {
            return false;
        }
        let mut at = path;
        loop {
            let found =
                (self.kept).pattern_matching_relative_path(at.as_bstr(), Some(folder), self.case);
            if let Some(found) = found {
                return !found.pattern.is_negative();
            }
            match at.rfind_byte(b'/') {
                Some(slash) => at = &at[..slash],
                None => return false,
            }
            folder = true;
        }
    }
}

impl Files<'_> {
    /// As git, whenever it moves the files of a sparse checkout: one it leaves out goes off the disk, its entry flagged,
    /// unless the person changed it.
    pub(super) fn narrow(&mut self, plan: &mut Plan) -> Result<(), GitError> {
        if self.cone.is_none() {
            return Ok(());
        }
        let out = |path: &Vec<u8>, entry: &git2::IndexEntry| {
            !skipped(entry) && !is_link(entry) && self.outside(path)
        };
        let there: Paths = (self.held.iter())
            .filter(|(path, entry)| {
                out(path, entry)
                    && ![&plan.unindexed, &plan.conflicts]
                        .iter()
                        .any(|of| of.contains(*path))
                    && !plan.index.contains_key(*path)
            })
            .map(|(path, _)| path.clone())
            .collect();
        let written: Paths = (plan.index.iter())
            .filter(|(path, entry)| out(path, entry))
            .map(|(path, _)| path.clone())
            .collect();
        let edited = self.changed(Some(&there))?;
        for path in there {
            if edited.get(&path) != Some(&true)
                && let Some(mut entry) = self.held.get(&path).map(copied)
            {
                entry.flags_extended |= SKIP;
                plan.index.insert(path.clone(), entry);
                plan.gone.insert(path);
            }
        }
        for path in written {
            if let Some(entry) = plan.write.remove(&path) {
                plan.set(&path, &entry, true);
                plan.gone.insert(path);
            }
        }
        Ok(())
    }
}
