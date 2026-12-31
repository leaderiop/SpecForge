//! Two things that cannot stand at one path, as a merge of git's leaves them (`merge-ort.c`): the file takes a name of its
//! own, `<path>~<side>`, in the index and on the disk, so that each side is somewhere and the conflict is one to resolve.

use std::collections::BTreeMap;

use specforge_effects::git::GitError;

use super::pairs::Renamed;
use super::{Entries, Files, Labels, Paths, Plan, STAGES, Stands, is_link, unread};
use crate::failed;

pub(super) const TYPE: u32 = 0o170_000;
pub(super) const FILE: u32 = 0o100_000;
pub(crate) const LINK: u32 = 0o120_000;
/// A repository's commit.
pub(super) const COMMIT: u32 = 0o160_000;

/// The stages of an index: the common ancestor's, ours and theirs.
pub(super) const BASE: i32 = 1;
pub(super) const OURS: i32 = 2;
pub(super) const THEIRS: i32 = 3;

/// The flags of an entry at `stage`.
pub(super) fn staged_as(stage: i32) -> u16 {
    u16::try_from(stage).unwrap_or_default() << 12
}

/// The stages of an index, by path.
pub(super) type Stages = BTreeMap<Vec<u8>, BTreeMap<i32, git2::IndexEntry>>;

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

/// Whether what `path` has at `stage` is a file there. What the ancestor has stands nowhere, and what a renamed file has at its
/// old name stands at the new one.
fn stands(renames: &[Renamed], path: &[u8], stage: i32) -> bool {
    let kept = |one: &Renamed| one.old() == path && one.went().all(|(side, _)| side != stage);
    stage != BASE && !renames.iter().any(kept)
}

/// Whether a file of `at` stands under `path`.
fn below(at: &Stages, renames: &[Renamed], path: &[u8]) -> bool {
    let under = [path, b"/"].concat();
    (at.range(under.clone()..)
        .take_while(|(next, _)| next.starts_with(&under)))
    .any(|(next, sides)| sides.keys().any(|stage| stands(renames, next, *stage)))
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
    /// The name `path` takes for the side `label` names.
    fn beside(&self, path: &[u8], label: &str, taken: &Paths) -> Result<Vec<u8>, GitError> {
        let name = [path, b"~", label.replace('/', "_").as_bytes()].concat();
        self.unused(name, taken)
    }

    /// `name`, which nobody gave its file, or the first of its numbers, as git numbers them, that no path of `taken` has and
    /// nothing on the disk: what is there is the person's, though an ignore rule names it.
    pub(super) fn unused(&self, name: Vec<u8>, taken: &Paths) -> Result<Vec<u8>, GitError> {
        let (mut next, mut numbers) = (name.clone(), 0u32..);
        while taken.contains(&next) || matches!(self.stands(&next)?, Stands::File | Stands::Folder)
        {
            let number = numbers.next().expect("the numbers do not run out");
            next = [name.as_slice(), format!("_{number}").as_bytes()].concat();
        }
        Ok(next)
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
        let renames = self.renames(to, &at)?;
        plan.renamed = renames.iter().map(|one| one.old().clone()).collect();
        let is_new = |path: &Vec<u8>| {
            renames
                .iter()
                .any(|one| one.went().any(|(_, new)| new == path))
        };
        // its file goes from the old name, where another may come
        let left = plan
            .renamed
            .iter()
            .filter(|path| self.held.contains_key(*path) && !is_new(path));
        plan.gone.extend(left.cloned());
        let mut taken = taken(
            (from.keys().chain(labels.other.keys()))
                .chain(labels.before.keys())
                .chain(at.keys()),
        );
        let beside = |path: &[u8], side: i32, taken: &Paths| match side == OURS {
            true => self.beside(path, &labels.ours, taken),
            false => self.beside(path, &labels.theirs, taken),
        };
        let mut moves = Vec::new();
        for (path, sides) in &at {
            if !sides.keys().any(|stage| stands(&renames, path, *stage)) {
                continue;
            }
            if below(&at, &renames, path) {
                moves.push(Move {
                    path: path.clone(),
                    side: holder(from, path, sides),
                    stages: sides.keys().copied().collect(),
                });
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
        let (asked, mut named) = (stages(to), BTreeMap::new());
        for Move { path, side, stages } in moves {
            let name = beside(&path, side, &taken)?;
            taken.insert(name.clone());
            named.insert((path.clone(), side), name.clone());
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
        // each of them has one turn
        let whole: Vec<_> = (renames.iter())
            .filter_map(|one| Some((one, one.now()?, one.sides(&asked)?)))
            .collect();
        for &(one, (side, new), ref sides) in &whole {
            let moved = |path: &Vec<u8>, side: i32| {
                let name = named.get(&(path.clone(), side));
                name.unwrap_or(path).clone()
            };
            let mut name = moved(new, side);
            // another file has that name too: each stands beside it, for one alone there would be taken for the merge of both
            let another = (asked.get(new).into_iter().flatten())
                .find(|(stage, _)| {
                    let at = (new.clone(), **stage);
                    !one.stages().any(|own| own == (new, **stage)) && !named.contains_key(&at)
                })
                .filter(|_| name == *new);
            // as git, which merges it by the attributes of the name it had, and writes it by those of the one it was to have
            let (rules, at) = match another {
                Some(_) => {
                    name = beside(new, side, &taken)?;
                    (one.old(), new)
                }
                None => (&name, &name),
            };
            let file = self.merged_file(sides, rules, at, labels)?;
            taken.insert(name.clone());
            let its_turn = |stage: i32| {
                (whole.iter()).any(|(two, ..)| two.stages().any(|own| own == (new, stage)))
            };
            if let Some((stage, other)) = another.filter(|(stage, _)| !its_turn(**stage)) {
                let beside = beside(new, *stage, &taken)?;
                taken.insert(beside.clone());
                plan.settled.insert((new.clone(), *stage));
                plan.edited.insert(beside, unread(other, 0, 0));
            }
            let own = one
                .stages()
                .map(|(path, stage)| (moved(path, stage), stage));
            plan.settled.extend(own);
            plan.edited.insert(name, file);
        }
        if !renames.is_empty() {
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
