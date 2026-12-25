//! Two things that cannot stand at one path, as a merge of git's leaves them (`merge-ort.c`): the file takes a name of its
//! own, `<path>~<side>`, in the index and on the disk, so that each side is somewhere and the conflict is one to resolve.

use std::collections::BTreeMap;

use specforge_effects::git::GitError;

use super::{Entries, Files, Labels, Paths, Plan, STAGES, is_link, unread};
use crate::failed;

const TYPE: u32 = 0o170_000;
const FILE: u32 = 0o100_000;

/// The stages of an index: the common ancestor's, ours and theirs.
const BASE: i32 = 1;
const OURS: i32 = 2;
const THEIRS: i32 = 3;

/// The flags of an entry at `stage`.
fn staged_as(stage: i32) -> u16 {
    u16::try_from(stage).unwrap_or_default() << 12
}

/// The name `path` takes for the side `label` names: one no path of `taken` has, as git numbers them.
fn renamed(path: &[u8], label: &str, taken: &Paths) -> Vec<u8> {
    let name = [path, b"~", label.replace('/', "_").as_bytes()].concat();
    let numbered = (0u32..).map(|n| [name.as_slice(), format!("_{n}").as_bytes()].concat());
    (std::iter::once(name.clone()).chain(numbered))
        .find(|name| !taken.contains(name))
        .expect("the numbers do not run out")
}

impl Files<'_> {
    /// The name `side` gave the file `path` of `before`, where a merge of libgit2's says it renamed it.
    fn new_name(
        &self,
        before: &Entries,
        side: &Entries,
        path: &[u8],
    ) -> Result<Option<Vec<u8>>, GitError> {
        let failing = |e: git2::Error| failed(&self.what, &e);
        let index = |entries: &Entries| {
            let mut index = git2::Index::new()?;
            for entry in entries.values() {
                index.add(&unread(entry, 0, 0))?;
            }
            Ok(index)
        };
        let (old, new) = (
            index(before).map_err(failing)?,
            index(side).map_err(failing)?,
        );
        let mut diff = (self.repo.diff_index_to_index(&old, &new, None)).map_err(failing)?;
        diff.find_similar(Some(git2::DiffFindOptions::new().renames(true)))
            .map_err(failing)?;
        let name = (diff.deltas())
            .find(|delta| {
                delta.status() == git2::Delta::Renamed
                    && delta.old_file().path_bytes() == Some(path)
            })
            .and_then(|delta| delta.new_file().path_bytes().map(<[u8]>::to_vec));
        Ok(name)
    }

    /// `to`, what a merge makes of `from` (ours), with a file beside the folder, or beside what is no file, that has its
    /// path. libgit2 leaves the two at one path, and a file and a folder in one index where a name sorts between them.
    pub(super) fn parted(
        &self,
        from: &Entries,
        to: &mut git2::Index,
        labels: &Labels,
        plan: &mut Plan,
    ) -> Result<(), GitError> {
        let mut at: BTreeMap<Vec<u8>, BTreeMap<i32, git2::IndexEntry>> = BTreeMap::new();
        let mut taken: Paths = (from.keys().chain(labels.other.keys()))
            .chain(labels.before.keys())
            .cloned()
            .collect();
        for entry in to.iter() {
            let stage = i32::from((entry.flags & STAGES) >> 12);
            at.entry(entry.path.clone())
                .or_default()
                .insert(stage, entry);
        }
        taken.extend(at.keys().cloned());
        let mut folders = Paths::new();
        for path in &taken {
            let slashes = (path.iter().enumerate()).filter(|(_, byte)| **byte == b'/');
            folders.extend(slashes.map(|(at, _)| path[..at].to_vec()));
        }
        taken.extend(folders);
        let below = |path: &[u8]| {
            let under = [path, b"/"].concat();
            // what the ancestor alone has stands nowhere
            (at.range(under.clone()..)
                .take_while(|(next, _)| next.starts_with(&under)))
            .any(|(_, sides)| sides.keys().any(|stage| *stage != BASE))
        };
        let failing = |e: git2::Error| failed(&self.what, &e);
        let mut moves: Vec<(Vec<u8>, i32, Vec<i32>)> = Vec::new();
        let mut renamed_away = Vec::new();
        for (path, sides) in &at {
            let kind = |stage: i32| sides.get(&stage).map(|entry| entry.mode & TYPE);
            if below(path) {
                let side = match kind(0) {
                    Some(_) if from.contains_key(path) => OURS,
                    Some(_) => THEIRS,
                    None if kind(OURS).is_some() => OURS,
                    None => THEIRS,
                };
                let its = (path.clone(), side, sides.keys().copied().collect());
                let (other, stage) = match side {
                    OURS => (&labels.other, THEIRS),
                    _ => (from, OURS),
                };
                // the other side renamed it: libgit2 merges the two edits under the new name, and nothing stands here
                let merged = kind(BASE).is_some()
                    && (self.new_name(&labels.before, other, path)?)
                        .and_then(|name| at.get(&name))
                        .is_some_and(|sides| sides.contains_key(&stage));
                match merged {
                    true => renamed_away.push(its),
                    false => moves.push(its),
                }
                continue;
            }
            let (Some(ours), Some(theirs)) = (kind(OURS), kind(THEIRS)) else {
                continue;
            };
            if ours == theirs {
                continue;
            }
            // the one that is a plain file moves, and both where neither is
            let moving: &[i32] = match (ours, theirs) {
                (FILE, _) => &[OURS],
                (_, FILE) => &[THEIRS],
                _ => &[OURS, THEIRS],
            };
            let base = kind(BASE);
            for side in moving {
                let mut stages = vec![*side];
                // the ancestor goes with the side that is what it was, and no side's is nobody's
                if base.is_some() && base == kind(*side) {
                    stages.push(BASE);
                }
                moves.push((path.clone(), *side, stages));
            }
            if base.is_some_and(|base| base != ours && base != theirs) {
                (to.remove(gix::path::from_byte_slice(path), BASE)).map_err(failing)?;
            }
        }
        let moved = !moves.is_empty();
        match moved {
            // the renames go too, below
            true => moves.extend(renamed_away),
            false => plan
                .renamed
                .extend(renamed_away.into_iter().map(|(path, ..)| path)),
        }
        for (path, side, stages) in moves {
            let label = if side == OURS {
                &labels.ours
            } else {
                &labels.theirs
            };
            let name = renamed(&path, label, &taken);
            taken.insert(name.clone());
            for stage in stages {
                let Some(mut entry) = at.get_mut(&path).and_then(|sides| sides.remove(&stage))
                else {
                    continue;
                };
                (to.remove(gix::path::from_byte_slice(&path), stage)).map_err(failing)?;
                entry.path.clone_from(&name);
                entry.flags = staged_as(if stage == BASE { BASE } else { side });
                to.add(&entry).map_err(failing)?;
            }
            // what is left at the path is another's
            if side == OURS && self.held.get(&path).is_some_and(|now| !is_link(now)) {
                plan.gone.insert(path);
            }
        }
        // as git: one text both sides added with two modes is a conflict of the modes, where libgit2 takes the one that runs
        for (path, ours) in from
            .iter()
            .filter(|(path, _)| !labels.before.contains_key(*path))
        {
            let Some(theirs) = labels.other.get(path) else {
                continue;
            };
            let merged = at.get(path).is_some_and(|sides| sides.contains_key(&0));
            if merged && ours.id == theirs.id && ours.mode != theirs.mode {
                (to.remove(gix::path::from_byte_slice(path), 0)).map_err(failing)?;
                for (side, entry) in [(OURS, ours), (THEIRS, theirs)] {
                    to.add(&unread(entry, staged_as(side), 0))
                        .map_err(failing)?;
                }
            }
        }
        if moved {
            // without the renames libgit2 keeps beside its entries, which name the paths they had
            let mut plain = git2::Index::new().map_err(failing)?;
            to.iter()
                .try_for_each(|entry| plain.add(&entry))
                .map_err(failing)?;
            *to = plain;
        }
        let conflicts = to.iter().filter(|entry| entry.flags & STAGES != 0);
        plan.links = (conflicts.filter(is_link))
            .map(|entry| entry.path)
            .collect();
        Ok(())
    }
}
