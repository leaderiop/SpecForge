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

/// The stages of an index, by path.
type Stages = BTreeMap<Vec<u8>, BTreeMap<i32, git2::IndexEntry>>;

fn stages(index: &git2::Index) -> Stages {
    let mut at = Stages::new();
    for entry in index.iter() {
        let stage = i32::from((entry.flags & STAGES) >> 12);
        at.entry(entry.path.clone())
            .or_default()
            .insert(stage, entry);
    }
    at
}

/// One file of the ancestor that `side` gave another name. A merge of libgit2's makes one conflict of it: what the ancestor
/// and the other side have stays at the old name, and the side's is at the new one.
struct Pair {
    old: Vec<u8>,
    side: i32,
}

/// What takes a name of its own: the stages of `path` that go with `side`.
struct Move {
    path: Vec<u8>,
    side: i32,
    stages: Vec<i32>,
}

/// Every path of `sides`, and every folder one of them is in.
fn taken<'p>(sides: impl Iterator<Item = &'p Vec<u8>>) -> Paths {
    let mut taken = Paths::new();
    for path in sides {
        let slashes = (path.iter().enumerate()).filter(|(_, byte)| **byte == b'/');
        taken.extend(slashes.map(|(at, _)| path[..at].to_vec()));
        taken.insert(path.clone());
    }
    taken
}

/// Whether a file of `at` stands under `path`. What the ancestor alone has stands nowhere.
fn below(at: &Stages, path: &[u8]) -> bool {
    let under = [path, b"/"].concat();
    (at.range(under.clone()..)
        .take_while(|(next, _)| next.starts_with(&under)))
    .any(|(_, sides)| sides.keys().any(|stage| *stage != BASE))
}

/// The side whose file is at a path another has a folder at.
fn holder(from: &Entries, path: &[u8], sides: &BTreeMap<i32, git2::IndexEntry>) -> i32 {
    let ours = match sides.contains_key(&0) {
        true => from.contains_key(path),
        false => sides.contains_key(&OURS),
    };
    if ours { OURS } else { THEIRS }
}

/// Of two sides that have two types at `path`, the one that is a plain file moves, and both where neither is.
fn of_two_types(path: &[u8], sides: &BTreeMap<i32, git2::IndexEntry>) -> Vec<Move> {
    let kind = |stage: i32| sides.get(&stage).map(|entry| entry.mode & TYPE);
    let (Some(ours), Some(theirs)) = (kind(OURS), kind(THEIRS)) else {
        return Vec::new();
    };
    let moving: &[i32] = match (ours, theirs) {
        _ if ours == theirs => &[],
        (FILE, _) => &[OURS],
        (_, FILE) => &[THEIRS],
        _ => &[OURS, THEIRS],
    };
    let with = |side: i32| {
        // the ancestor goes with the side that is what it was, and no side's is nobody's
        match kind(BASE).is_some() && kind(BASE) == kind(side) {
            true => vec![side, BASE],
            false => vec![side],
        }
    };
    (moving.iter())
        .map(|side| Move {
            path: path.to_vec(),
            side: *side,
            stages: with(*side),
        })
        .collect()
}

impl Files<'_> {
    /// The files of `before` that a side renamed, as a merge of libgit2's finds them, where `at` has a conflict of one.
    fn pairs(&self, from: &Entries, labels: &Labels, at: &Stages) -> Result<Vec<Pair>, GitError> {
        let of_ancestor = |sides: &BTreeMap<i32, _>| sides.contains_key(&BASE);
        let mut pairs = Vec::new();
        if !at.values().any(of_ancestor) {
            return Ok(pairs);
        }
        for (side, files) in [(OURS, from), (THEIRS, &labels.other)] {
            let named = self.new_names(&labels.before, files)?.into_iter();
            pairs.extend(named.filter_map(|[old, new]| {
                (at.get(&old).is_some_and(of_ancestor)
                    && at.get(&new).is_some_and(|sides| sides.contains_key(&side)))
                .then_some(Pair { old, side })
            }));
        }
        Ok(pairs)
    }

    fn new_names(&self, before: &Entries, side: &Entries) -> Result<Vec<[Vec<u8>; 2]>, GitError> {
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
        let renamed = (diff.deltas()).filter(|delta| delta.status() == git2::Delta::Renamed);
        Ok(renamed
            .filter_map(|delta| {
                let (old, new) = (delta.old_file(), delta.new_file());
                Some([old.path_bytes()?.to_vec(), new.path_bytes()?.to_vec()])
            })
            .collect())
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
        let failing = |e: git2::Error| failed(&self.what, &e);
        let mut at = stages(to);
        let pairs = self.pairs(from, labels, &at)?;
        let mut taken = taken(
            (from.keys().chain(labels.other.keys()))
                .chain(labels.before.keys())
                .chain(at.keys()),
        );
        let (mut moves, mut renamed_away) = (Vec::new(), Vec::new());
        for (path, sides) in &at {
            if below(&at, path) {
                let side = holder(from, path, sides);
                let its = Move {
                    path: path.clone(),
                    side,
                    stages: sides.keys().copied().collect(),
                };
                // the other side renamed it: libgit2 merges the two edits under the new name, and nothing stands here
                match pairs
                    .iter()
                    .any(|pair| pair.old == *path && pair.side != side)
                {
                    true => renamed_away.push(its),
                    false => moves.push(its),
                }
                continue;
            }
            let parts = of_two_types(path, sides);
            // the ancestor is of a third type
            if !parts.is_empty()
                && sides.contains_key(&BASE)
                && [OURS, THEIRS]
                    .iter()
                    .all(|side| sides[side].mode & TYPE != sides[&BASE].mode & TYPE)
            {
                (to.remove(gix::path::from_byte_slice(path), BASE)).map_err(failing)?;
            }
            moves.extend(parts);
        }
        let moved = !moves.is_empty();
        match moved {
            // the renames go too, below
            true => moves.extend(renamed_away),
            false => plan
                .renamed
                .extend(renamed_away.into_iter().map(|its| its.path)),
        }
        for Move { path, side, stages } in moves {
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
