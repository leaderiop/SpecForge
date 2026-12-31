//! Which files a merge of libgit2's took for renamed, and the one text each has now. It makes one conflict of one: what the
//! ancestor and the other side have stays at the old name, the side's is at the new one, and what says that the two are one file
//! is beside the entries, where git2 has no call for it. An index on the disk has it in a part of its own, `NAME`, read here: a
//! second search for the renames could find others. libgit2 is not given such a file to write: it says whether marks go in it,
//! and where it goes, from the entries of one of its names.

use std::collections::BTreeMap;

use specforge_effects::git::GitError;

use super::made::scratch;
use super::parting::{BASE, COMMIT, FILE, LINK, OURS, Stages, THEIRS, TYPE};
use super::{Files, Labels, copied, unread};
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

    /// The one name its file has now, and a side that gave it: none where a side has no file, or each side another name.
    pub(super) fn now(&self) -> Option<(i32, &Vec<u8>)> {
        let mut went = self.went();
        let (side, new) = went.next()?;
        let one = self.0.iter().all(|name| !name.is_empty()) && went.all(|(_, other)| other == new);
        one.then_some((side, new))
    }

    /// The entries of its stages in `at`, where both sides have a file of it, or both a link.
    pub(super) fn sides<'s>(&self, at: &'s Stages) -> Option<[&'s git2::IndexEntry; 3]> {
        let mut sides = self.stages().map(|(path, stage)| at.get(path)?.get(&stage));
        let sides = [sides.next()??, sides.next()??, sides.next()??];
        let [ours, theirs] = [sides[1], sides[2]].map(|side| side.mode & TYPE);
        (ours == theirs && [FILE, LINK].contains(&ours)).then_some(sides)
    }

    /// Its stages, each by the name that side has it under.
    pub(super) fn stages(&self) -> impl Iterator<Item = (&Vec<u8>, i32)> {
        self.0.iter().zip([BASE, OURS, THEIRS])
    }
}

/// The labels of the ancestor and of the two sides between the marks of a conflict.
pub(super) type Said = [Vec<u8>; 3];

impl Files<'_> {
    /// The file that `sides`, the stages of one, make at `path`, the way git merges it by the attributes of `rules`: it runs where
    /// the side that changed that says so, and a link goes where the side that changed it does, or ours.
    pub(super) fn merged_file(
        &self,
        [base, ours, theirs]: &[&git2::IndexEntry; 3],
        rules: &[u8],
        path: &[u8],
        labels: &Labels,
    ) -> Result<git2::IndexEntry, GitError> {
        let mut file = copied(ours);
        file.path = path.to_vec();
        if base.mode == ours.mode {
            file.mode = theirs.mode;
        }
        if ours.mode & TYPE == LINK {
            file.id = if base.id == ours.id {
                theirs.id
            } else {
                ours.id
            };
        } else if !self.unmarked(rules)? {
            let said = |label: &str, side: &git2::IndexEntry| {
                [label.as_bytes(), b":", side.path.as_slice()].concat()
            };
            let base_said = labels.base.clone().into_bytes();
            let said = [
                base_said,
                said(&labels.ours, ours),
                said(&labels.theirs, theirs),
            ];
            file.id = self.in_one(Some(base), ours, theirs, Some(said))?;
        }
        Ok(file)
    }

    /// Whether the attributes of `path` say that a merge puts no marks in it.
    fn unmarked(&self, path: &[u8]) -> Result<bool, GitError> {
        let from = git2::AttrCheckFlags::FILE_THEN_INDEX;
        let value = (self.repo)
            .get_attr_bytes(gix::path::from_byte_slice(path), "merge", from)
            .map_err(|e| failed("read the attributes", &e))?;
        Ok(match git2::AttrValue::from_bytes(value) {
            git2::AttrValue::False => true,
            git2::AttrValue::String(driver) => driver == "binary",
            _ => false,
        })
    }

    /// The text the three of one file make: both sides' with the marks `merge.conflictstyle` asks for, as libgit2's checkout has
    /// them, or ours where one of the three is binary.
    pub(super) fn in_one(
        &self,
        base: Option<&git2::IndexEntry>,
        ours: &git2::IndexEntry,
        theirs: &git2::IndexEntry,
        said: Option<Said>,
    ) -> Result<git2::Oid, GitError> {
        let failing = |e: git2::Error| failed(&self.what, &e);
        let text = |entry: &git2::IndexEntry| {
            let blob = self.repo.find_blob(entry.id).map_err(failing)?;
            Ok(blob.content().to_vec())
        };
        let base = base.map(text).transpose()?.unwrap_or_default();
        let texts = [base, text(ours)?, text(theirs)?];
        let [base, own, other] = texts.each_ref().map(|text| {
            let mut input = git2::MergeFileInput::new();
            input.content(text);
            input
        });
        let mut options = git2::MergeFileOptions::new();
        if let Some([base, ours, theirs]) = said {
            (options.ancestor_label(base))
                .and_then(|options| options.our_label(ours))
                .and_then(|options| options.their_label(theirs))
                .map_err(failing)?;
        }
        let config = self.repo.config().map_err(failing)?;
        match config.get_string("merge.conflictstyle") {
            Err(e) if e.code() == git2::ErrorCode::NotFound => {}
            Err(e) => return Err(failing(e)),
            Ok(style) => match style.as_str() {
                "merge" => {}
                "diff3" => _ = options.style_diff3(true),
                "zdiff3" => _ = options.style_zdiff3(true),
                _ => {
                    let why = format!("unknown style '{style}' given for 'merge.conflictstyle'");
                    return Err(failed(&self.what, &why));
                }
            },
        }
        let one = git2::merge_file(&base, &own, &other, Some(&mut options)).map_err(failing)?;
        // libgit2 gives a binary file no name, and no text
        match one.path_bytes() {
            None => Ok(ours.id),
            Some(_) => self.repo.blob(one.content()).map_err(failing),
        }
    }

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

    /// The index libgit2 writes on the disk for the conflicts of `merged`, without an entry: what it says beside them. It
    /// writes no file of a conflict, each being a repository's commit for that time: one would go where another conflict, or what
    /// a side merged, has a folder.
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
            .update_index(false)
            .disable_pathspec_match(true);
        let conflicts = at.iter().filter(|(_, of)| !of.contains_key(&0));
        for (path, sides) in conflicts.clone() {
            checkout.path(path.as_slice()).map_err(failing)?;
            for side in sides.values() {
                let mut none = unread(side, side.flags, side.flags_extended);
                none.mode = COMMIT;
                merged.add(&none).map_err(failing)?;
            }
        }
        let told = repo.checkout_index(Some(merged), Some(&mut checkout));
        for side in conflicts.flat_map(|(_, sides)| sides.values()) {
            merged.add(side).map_err(failing)?;
        }
        told.map_err(failing)?;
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
