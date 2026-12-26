//! Which files a merge of libgit2's took for renamed. It makes one conflict of one: what the ancestor and the other side have
//! stays at the old name, the side's is at the new one, and what says that the two are one file is beside the entries, where
//! git2 has no call for it. An index on the disk has it in a part of its own, `NAME`. It is read there, for a second search
//! for the renames could find others, and it is written there, for libgit2 to write such a file with its marks.

use std::collections::BTreeMap;
use std::path::Path;

use specforge_effects::git::GitError;

use super::made::scratch;
use super::parting::{BASE, OURS, Stages, THEIRS, staged_as};
use super::{Files, Paths, STAGES, unread};
use crate::failed;

/// The names of one file: the ancestor's, ours and theirs, none where a side has none.
#[derive(Clone)]
pub(super) struct Renamed([Vec<u8>; 3]);

impl Renamed {
    pub(super) fn old(&self) -> &Vec<u8> {
        &self.0[0]
    }

    /// The sides that gave it another name, and the name.
    pub(super) fn went(&self) -> impl Iterator<Item = (i32, &Vec<u8>)> {
        [(OURS, &self.0[1]), (THEIRS, &self.0[2])]
            .into_iter()
            .filter(|(_, name)| !name.is_empty() && *name != self.old())
    }
}

/// Renamed files for libgit2 to write in one folder.
pub(super) struct Renames {
    files: Vec<Renamed>,
    entries: Vec<git2::IndexEntry>,
    /// The one of them that takes a name of its own, and that name: it has a folder to itself, since what it makes way for may
    /// be another of them.
    pub(super) named: Option<(Vec<u8>, Vec<u8>)>,
}

impl Renames {
    /// `files`, whose stages are `at`, those that take a name of their own in `named`, each by its path and its side.
    pub(super) fn of(
        files: &[Renamed],
        at: &Stages,
        named: &BTreeMap<(Vec<u8>, i32), Vec<u8>>,
    ) -> Vec<Self> {
        let its = |one: &Renamed| {
            one.went().find_map(|(side, new)| {
                let name = named.get(&(new.clone(), side))?;
                Some((new.clone(), name.clone()))
            })
        };
        let entries = |files: &[Renamed], alone: bool| {
            let mut entries = Vec::new();
            for (path, sides) in at {
                let old = files.iter().any(|one| one.old() == path);
                let new = |side: i32| {
                    let of = |one: &Renamed| one.went().any(|new| new == (side, path));
                    match alone {
                        true => files.iter().any(of),
                        // with what another side has there, but for what goes elsewhere
                        false => {
                            !named.contains_key(&(path.clone(), side))
                                && files
                                    .iter()
                                    .any(|one| one.went().any(|(_, new)| new == path))
                        }
                    }
                };
                let taken = sides.iter().filter(|(side, _)| old || new(**side));
                entries.extend(taken.map(|(side, entry)| unread(entry, staged_as(*side), 0)));
            }
            entries
        };
        let (mut out, mut rest) = (Vec::new(), Vec::new());
        for one in files {
            let Some(named) = its(one) else {
                rest.push(one.clone());
                continue;
            };
            let files = vec![one.clone()];
            out.push(Renames {
                entries: entries(&files, true),
                files,
                named: Some(named),
            });
        }
        if !rest.is_empty() {
            out.push(Renames {
                entries: entries(&rest, false),
                files: rest,
                named: None,
            });
        }
        out
    }

    /// The names they have in the index that is saved: the old ones, and those the files are at.
    pub(super) fn paths(&self) -> (Paths, Paths) {
        let at = |new: &Vec<u8>| match &self.named {
            Some((from, to)) if from == new => to.clone(),
            _ => new.clone(),
        };
        let new = self.files.iter().flat_map(Renamed::went);
        (
            self.files.iter().map(|one| one.old().clone()).collect(),
            new.map(|(_, new)| at(new)).collect(),
        )
    }

    /// An index of them alone that says which are one file, by way of `file`, where none is.
    pub(super) fn index(&self, file: &Path) -> Result<git2::Index, Box<dyn std::error::Error>> {
        let mut names = Vec::new();
        for name in self.files.iter().flat_map(|one| &one.0) {
            names.extend_from_slice(name);
            names.push(0);
        }
        // version 2, no entry, one part, and a sum of zeros, which says that none was made
        let mut bytes = b"DIRC\0\0\0\x02\0\0\0\0NAME".to_vec();
        bytes.extend(u32::try_from(names.len())?.to_be_bytes());
        bytes.extend(names);
        bytes.extend([0; 20]);
        std::fs::write(file, bytes)?;
        let mut index = git2::Index::open(file)?;
        for entry in &self.entries {
            index.add(entry)?;
        }
        Ok(index)
    }
}

impl Files<'_> {
    /// The renamed files among the conflicts of `merged`, whose stages are `at`.
    pub(super) fn renames(
        &self,
        merged: &mut git2::Index,
        at: &Stages,
    ) -> Result<Vec<Renamed>, GitError> {
        // the ancestor's at one path and a side's at another
        let both = |of: &BTreeMap<i32, _>| of.contains_key(&OURS) && of.contains_key(&THEIRS);
        let old = (at.values()).any(|of| of.contains_key(&BASE) && !both(of));
        let new = (at.values()).any(|of| !of.contains_key(&BASE) && !of.contains_key(&0));
        if !(old && new) {
            return Ok(Vec::new());
        }
        let bytes = self.beside_the_entries(merged, at)?;
        let mut all = names(&bytes);
        all.retain(|one| one.went().next().is_some());
        Ok(all)
    }

    /// The index libgit2 writes on the disk for the conflicts of `merged`, without an entry: what it says beside them.
    fn beside_the_entries(
        &self,
        merged: &mut git2::Index,
        at: &Stages,
    ) -> Result<Vec<u8>, GitError> {
        let io = |e: std::io::Error| failed(&self.what, &e);
        let failing = |e: git2::Error| failed(&self.what, &e);
        let dir = scratch(self.repo).map_err(io)?;
        let (top, file) = (dir.path().join("n"), dir.path().join("names"));
        std::fs::create_dir(&top).map_err(io)?;
        let mut index = git2::Index::open(&file).map_err(failing)?;
        let mut repo = git2::Repository::open(self.repo.path()).map_err(failing)?;
        repo.set_workdir(&top, false).map_err(failing)?;
        repo.set_index(&mut index).map_err(failing)?;
        let mut checkout = git2::build::CheckoutBuilder::new();
        checkout
            .safe()
            .recreate_missing(true)
            .allow_conflicts(true)
            .disable_filters(true)
            .disable_pathspec_match(true);
        for (path, _) in at.iter().filter(|(_, of)| !of.contains_key(&0)) {
            checkout.path(path.as_slice()).map_err(failing)?;
        }
        (repo.checkout_index(Some(merged), Some(&mut checkout))).map_err(failing)?;
        let entries: Vec<_> = index.iter().collect();
        for entry in entries.iter().rev() {
            let stage = i32::from((entry.flags & STAGES) >> 12);
            (index.remove(gix::path::from_byte_slice(&entry.path), stage)).map_err(failing)?;
        }
        index.write().map_err(failing)?;
        std::fs::read(&file).map_err(io)
    }
}

/// What `index`, the bytes of one without an entry, says of renamed files: after its header each part is a name of four
/// letters, a length and as many bytes.
fn names(index: &[u8]) -> Vec<Renamed> {
    let mut rest = index.get(12..).unwrap_or_default();
    while let Some((name, after)) = rest.split_first_chunk::<4>()
        && let Some((length, after)) = after.split_first_chunk::<4>()
        && let Some((part, after)) = usize::try_from(u32::from_be_bytes(*length))
            .ok()
            .and_then(|length| after.split_at_checked(length))
    {
        if name == b"NAME" {
            let words: Vec<&[u8]> = part.split(|byte| *byte == 0).collect();
            let files = words.as_chunks::<3>().0.iter();
            return files
                .map(|names| Renamed(names.map(<[u8]>::to_vec)))
                .collect();
        }
        rest = after;
    }
    Vec::new()
}
