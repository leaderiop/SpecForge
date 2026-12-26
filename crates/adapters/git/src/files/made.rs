//! The files a plan puts in the worktree, written by libgit2 in the git directory first (D-38(2)): what cannot be written
//! (a path it refuses, a text the repository lacks, a full disk) is known before a file is touched. libgit2 knows the line
//! ends of this repository, how a conflict is written, and whether this disk has links. It writes in a folder that is
//! empty, from an index of these files alone, so it is given no name, which it would read as a pattern, and finds nothing
//! to compare with.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use specforge_common::remedy::printable;
use specforge_effects::git::GitError;
use specforge_effects::leftover::{Leftover, whole};

use super::{
    Files, Labels, Paths, Plan, STAGES, Stands, Way, announced, attributes, converted, copied,
    is_link, unread,
};
use crate::failed;

/// A file to put in the worktree.
pub(super) struct One {
    pub(super) path: Vec<u8>,
    /// Where it is written already.
    pub(super) at: PathBuf,
    pub(super) runs: bool,
    /// The object it is; none for a conflict's.
    pub(super) id: Option<git2::Oid>,
}

pub(super) struct Made {
    /// The folder they are in, which goes with this.
    pub(super) dir: Leftover,
    pub(super) files: Vec<One>,
}

/// The folder of the git directory where a verb keeps what it is about to put in the worktree, and what it takes off.
/// Its names are short: a file is written under it at its whole path, and a system takes no path over a length.
pub(super) fn scratch(repo: &git2::Repository) -> std::io::Result<Leftover> {
    let at = repo.path().join("specforge");
    match std::fs::remove_dir_all(&at) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e),
        _ => {}
    }
    whole(|| std::fs::create_dir(&at).map(|()| Leftover::at(&at)))
}

impl Files<'_> {
    /// The files `plan` writes, and those of the conflicts `merged` holds, the index in memory as `plan` has it.
    pub(super) fn made(
        &self,
        plan: &Plan,
        merged: Option<(&mut git2::Index, &Labels)>,
    ) -> Result<Made, GitError> {
        let dir = scratch(self.repo).map_err(|e| failed(&self.what, &e))?;
        let conflicted = merged.as_ref().map(|(merged, _)| &**merged);
        let rules = Rules::of(self, plan, conflicted, false)?;
        let mut files = Vec::new();
        let written = plan.write.values().filter(|entry| !is_link(entry));
        // the untracked files of a stash, which has no entry for them
        let (tracked, loose): (Vec<_>, Vec<_>) =
            written.partition(|entry| plan.restoring || plan.index.contains_key(&entry.path));
        let beside = match loose.is_empty() {
            true => Rules::default(),
            false => Rules::of(self, plan, conflicted, true)?,
        };
        let mut rounds = Vec::new();
        for (written, rules) in [(loose, &beside), (tracked, &rules)] {
            // by themselves, for a file is written by the attributes the index has
            let (first, rest): (Vec<_>, Vec<_>) =
                (written.into_iter()).partition(|entry| attributes(&entry.path));
            rounds.extend([(rest, rules), (first, rules)]);
        }
        let mut tops = 0..;
        while let Some((now, rules)) = rounds.pop() {
            if now.is_empty() {
                continue;
            }
            let mut source = git2::Index::new().map_err(|e| failed(&self.what, &e))?;
            for entry in &now {
                if announced(entry) {
                    // git has the empty file built in, so none may be in the store
                    self.repo.blob(b"").map_err(|e| failed(&self.what, &e))?;
                }
                source
                    .add(&unread(entry, 0, 0))
                    .map_err(|e| failed(&self.what, &e))?;
            }
            let top = dir.path().join(tops.next().unwrap_or(0).to_string());
            self.checked_out(&top, &mut source, None, rules)?;
            let (whole, alone) = apart(&top, now).map_err(|path| self.unwritten(&path))?;
            files.extend(whole.into_iter().map(|entry| One {
                at: top.join(gix::path::from_byte_slice(&entry.path)),
                path: entry.path.clone(),
                runs: entry.mode & 0o111 != 0,
                id: Some(entry.id),
            }));
            rounds.extend(alone.into_iter().rev().map(|entry| (vec![entry], rules)));
        }
        let mut apart = Paths::new();
        for (n, own) in plan.renames.iter().enumerate() {
            let top = dir.path().join(format!("r{n}"));
            let mut source = own
                .index(&top.with_extension("own"))
                .map_err(|e| failed(&self.what, &e))?;
            let labels = merged.as_ref().map(|(_, labels)| *labels);
            self.checked_out(&top, &mut source, labels, &rules)?;
            let found = files.len();
            self.found(&top, &top, &rules, &mut files)?;
            for one in &mut files[found..] {
                if let Some((_, name)) = own.named.as_ref().filter(|(path, _)| *path == one.path) {
                    one.path.clone_from(name);
                }
            }
            let (old, new) = own.paths();
            apart.extend(old.into_iter().chain(new));
        }
        if let Some((merged, labels)) = merged
            && (plan.conflicts.difference(&plan.links)).any(|path| !apart.contains(path))
        {
            let top = dir.path().join("c");
            self.only_conflicts(merged, plan, &apart)?;
            self.checked_out(&top, merged, Some(labels), &rules)?;
            let found = files.len();
            self.found(&top, &top, &rules, &mut files)?;
            if files.len() == found {
                return Err(self.unwritten(plan.conflicts.first().map_or(b"", Vec::as_slice)));
            }
        }
        Ok(Made { dir, files })
    }

    pub(super) fn unwritten(&self, path: &[u8]) -> GitError {
        let path = String::from_utf8_lossy(path);
        failed(
            &self.what,
            &format!("{} is not written on this disk", printable(&path)),
        )
    }

    /// `merged` with its conflicts alone, but those of a repository's commit, which no file is, and those `apart`, which are
    /// written.
    fn only_conflicts(
        &self,
        merged: &mut git2::Index,
        plan: &Plan,
        apart: &Paths,
    ) -> Result<(), GitError> {
        let gone: Vec<(Vec<u8>, i32)> = (merged.iter())
            .map(|entry| (i32::from((entry.flags & STAGES) >> 12), entry.path))
            .filter(|(stage, path)| {
                *stage == 0 || plan.links.contains(path) || apart.contains(path)
            })
            .map(|(stage, path)| (path, stage))
            .collect();
        // the last first: each is then taken off the end
        for (path, stage) in gone.iter().rev() {
            (merged.remove(gix::path::from_byte_slice(path), *stage))
                .map_err(|e| failed(&self.what, &e))?;
        }
        Ok(())
    }

    /// `source` written in the folder `top`, made for it, by `rules`. Refused where they name a program or an encoding for
    /// a file: libgit2 does neither, and what it would write is not the file.
    fn checked_out(
        &self,
        top: &Path,
        source: &mut git2::Index,
        labels: Option<&Labels>,
        rules: &Rules,
    ) -> Result<(), GitError> {
        let write = |e: &dyn std::fmt::Display| failed(&self.what, e);
        std::fs::create_dir(top).map_err(|e| write(&e))?;
        for (path, text) in &rules.loose {
            let at = top.join(gix::path::from_byte_slice(path));
            (at.parent().map_or(Ok(()), std::fs::create_dir_all))
                .and_then(|()| std::fs::write(at, text))
                .map_err(|e| write(&e))?;
        }
        // no index is at this path, so libgit2 takes every file for a new one
        let mut index = git2::Index::open(&top.with_extension("index")).map_err(|e| write(&e))?;
        for entry in &rules.held {
            index.add(entry).map_err(|e| write(&e))?;
        }
        let mut checkout = git2::build::CheckoutBuilder::new();
        checkout
            .safe()
            .recreate_missing(true)
            .allow_conflicts(true)
            .update_index(false);
        if let Some(labels) = labels {
            (checkout.ancestor_label(&labels.base))
                .and_then(|checkout| checkout.our_label(&labels.ours))
                .and_then(|checkout| checkout.their_label(&labels.theirs))
                .map_err(|e| write(&e))?;
        }
        let mut repo = git2::Repository::open(self.repo.path()).map_err(|e| write(&e))?;
        (repo.set_workdir(top, false))
            .and_then(|()| repo.set_index(&mut index))
            .map_err(|e| write(&e))?;
        let config = (self.repo.config()).map_err(|e| failed("read the config", &e))?;
        for entry in source.iter() {
            let path = gix::path::from_byte_slice(&entry.path);
            if let Some(why) = converted(&repo, path, Way::Out(&config))? {
                return Err(write(&format!("{why}: use git for it")));
            }
        }
        (repo.checkout_index(Some(source), Some(&mut checkout))).map_err(|e| write(&e))
    }

    /// What libgit2 wrote under `dir` for the conflicts, `top` its worktree: it names some of them itself.
    fn found(
        &self,
        top: &Path,
        dir: &Path,
        rules: &Rules,
        out: &mut Vec<One>,
    ) -> Result<(), GitError> {
        let read = |e: std::io::Error| failed(&self.what, &e);
        let mut there: Vec<_> = std::fs::read_dir(dir)
            .and_then(Iterator::collect)
            .map_err(read)?;
        there.sort_by_key(std::fs::DirEntry::file_name);
        for entry in there {
            let (at, meta) = (entry.path(), entry.metadata().map_err(read)?);
            if meta.is_dir() {
                self.found(top, &at, rules, out)?;
                continue;
            }
            let rel = at.strip_prefix(top).unwrap_or(&at);
            let path = gix::path::to_unix_separators_on_windows(gix::path::into_bstr(rel)).to_vec();
            if !rules.loose.contains_key(&path) {
                out.push(One {
                    runs: runs(&meta),
                    path,
                    at,
                    id: None,
                });
            }
        }
        Ok(())
    }
}

/// Those of `entries` that stand under `top` each as a file of its own, and those that do not: two names this disk takes
/// for one, of which it holds the last. `Err`: one that is not there.
type Apart<'e> = (Vec<&'e git2::IndexEntry>, Vec<&'e git2::IndexEntry>);
fn apart<'e>(top: &Path, entries: Vec<&'e git2::IndexEntry>) -> Result<Apart<'e>, Vec<u8>> {
    let mut of = BTreeMap::<_, Vec<_>>::new();
    for entry in entries {
        let meta = std::fs::symlink_metadata(top.join(gix::path::from_byte_slice(&entry.path)))
            .ok()
            .filter(|meta| !meta.is_dir())
            .ok_or_else(|| entry.path.clone())?;
        of.entry(one(&entry.path, &meta)).or_default().push(entry);
    }
    let (mut whole, mut alone) = (Vec::new(), Vec::new());
    for group in of.into_values() {
        match group.len() {
            1 => whole.extend(group),
            _ => alone.extend(group),
        }
    }
    // each comes after those before it in the index, as git writes them
    for list in [&mut whole, &mut alone] {
        list.sort_by(|a, b| a.path.cmp(&b.path));
    }
    Ok((whole, alone))
}

/// What tells the file at `path` from the others of its folder.
#[cfg(unix)]
fn one(_: &[u8], meta: &std::fs::Metadata) -> u64 {
    std::os::unix::fs::MetadataExt::ino(meta)
}

#[cfg(not(unix))]
fn one(path: &[u8], _: &std::fs::Metadata) -> String {
    String::from_utf8_lossy(path).to_lowercase()
}

#[cfg(unix)]
fn runs(meta: &std::fs::Metadata) -> bool {
    std::os::unix::fs::PermissionsExt::mode(&meta.permissions()) & 0o100 != 0
}

#[cfg(not(unix))]
fn runs(_: &std::fs::Metadata) -> bool {
    false
}

/// The attributes that say how the files of a plan are written, one `.gitattributes` for a path.
#[derive(Default)]
struct Rules {
    held: Vec<git2::IndexEntry>,
    loose: BTreeMap<Vec<u8>, Vec<u8>>,
}

/// One of them: an entry, or the text of a file of the worktree.
enum Rule {
    Held(git2::IndexEntry),
    Loose(Vec<u8>),
}

impl Rules {
    /// Those of `plan`, `merged` its conflicts. `beside`: for the untracked files of a stash, which are written last.
    fn of(
        files: &Files<'_>,
        plan: &Plan,
        merged: Option<&git2::Index>,
        beside: bool,
    ) -> Result<Self, GitError> {
        let mut asked = Paths::new();
        for path in plan.write.keys().chain(&plan.conflicts) {
            let folders = (path.iter().enumerate()).filter(|(_, byte)| **byte == b'/');
            for at in std::iter::once(0).chain(folders.map(|(at, _)| at + 1)) {
                asked.insert([&path[..at], b".gitattributes"].concat());
            }
        }
        let mut rules = Rules::default();
        for path in asked {
            let rule = match plan.restoring {
                true => Rule::by_disk(files, plan, &path)?,
                false => Rule::by_index(files, plan, merged, beside, &path)?,
            };
            match rule {
                None => {}
                Some(Rule::Held(entry)) => rules.held.push(unread(&entry, 0, 0)),
                Some(Rule::Loose(text)) => _ = rules.loose.insert(path, text),
            }
        }
        Ok(rules)
    }
}

impl Rule {
    /// The one at `path` for a switch, a merge, a reset or a stash: the one that stands there once `plan` is done. The
    /// untracked files of a stash (`beside`) are written after that, and no index has theirs: git reads the disk, then those
    /// that come with them. They are for no tracked file.
    fn by_index(
        files: &Files<'_>,
        plan: &Plan,
        merged: Option<&git2::Index>,
        beside: bool,
        path: &[u8],
    ) -> Result<Option<Self>, GitError> {
        let new = plan.write.get(path).map(copied).map(Rule::Held);
        if new.is_some() && plan.index.contains_key(path) {
            return Ok(new);
        }
        if plan.conflicts.contains(path) {
            let left = merged.map(|merged| files.left_by(merged, path));
            return Ok(left.transpose()?.flatten().map(Rule::Held));
        }
        if !plan.gone.contains(path) && !plan.loose.contains(path) {
            let held = files.index.get_path(gix::path::from_byte_slice(path), 0);
            if let Some(held) = held.filter(|_| !beside) {
                return Ok(Some(Rule::Held(held)));
            }
            if let Some(text) = files.attributes_there(path)? {
                return Ok(Some(Rule::Loose(text)));
            }
        }
        Ok(new.filter(|_| beside))
    }

    /// The one at `path` for `git restore`, which looks on the disk first, once for a folder, then in the index as the verb
    /// has it. git takes a file off before it writes it again, so one that is written is not on the disk by then, unless a
    /// file before it in its folder is written first and has them read.
    fn by_disk(files: &Files<'_>, plan: &Plan, path: &[u8]) -> Result<Option<Self>, GitError> {
        let (new, held) = (plan.write.get(path), files.held.get(path));
        let folder = path[..path.len() - b".gitattributes".len()].to_vec();
        let early = plan.write.range(folder..).next();
        let goes = new.is_some() || plan.gone.contains(path);
        let text = match goes && early.is_none_or(|(early, _)| early.as_slice() >= path) {
            true => None,
            false => files.attributes_there(path)?,
        };
        Ok(match (text, new) {
            // the new one is written where this one would be read
            (Some(text), Some(new)) => {
                let mut there = copied(new);
                there.id = (files.repo.blob(&text)).map_err(|e| failed(&files.what, &e))?;
                Some(Rule::Held(there))
            }
            (Some(text), None) => Some(Rule::Loose(text)),
            // of a conflict, git reads our side
            (None, _) if files.unmerged.contains(path) => {
                (files.index.get_path(gix::path::from_byte_slice(path), 2)).map(Rule::Held)
            }
            (None, new) => new.or(held).map(copied).map(Rule::Held),
        })
    }
}

impl Files<'_> {
    /// The text of the `.gitattributes` at `path` of the worktree. None for a link: git follows none to one.
    fn attributes_there(&self, path: &[u8]) -> Result<Option<Vec<u8>>, GitError> {
        let at = self.at(path)?;
        if self.stands(path)? != Stands::File || at.is_symlink() {
            return Ok(None);
        }
        (std::fs::read(&at).map(Some)).map_err(|e| failed("read the attributes", &e))
    }

    /// What the conflict of `merged` at `path` leaves there: both texts with their marks, or the one a side still has.
    fn left_by(
        &self,
        merged: &git2::Index,
        path: &[u8],
    ) -> Result<Option<git2::IndexEntry>, GitError> {
        let failing = |e: git2::Error| failed(&self.what, &e);
        let side = |stage: i32| merged.get_path(gix::path::from_byte_slice(path), stage);
        let (mut ours, theirs) = match (side(2), side(3)) {
            (Some(ours), Some(theirs)) => (ours, theirs),
            (ours, theirs) => return Ok(ours.or(theirs)),
        };
        let text = |entry: &git2::IndexEntry| {
            let blob = self.repo.find_blob(entry.id).map_err(failing)?;
            Ok(blob.content().to_vec())
        };
        let before = side(1).as_ref().map(text).transpose()?.unwrap_or_default();
        let texts = [before, text(&ours)?, text(&theirs)?];
        let [before, own, other] = texts.each_ref().map(|text| {
            let mut input = git2::MergeFileInput::new();
            input.content(text);
            input
        });
        let left = git2::merge_file(&before, &own, &other, None).map_err(failing)?;
        ours.id = self.repo.blob(left.content()).map_err(failing)?;
        Ok(Some(ours))
    }
}
