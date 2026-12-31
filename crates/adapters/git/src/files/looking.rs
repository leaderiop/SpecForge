//! What stands in the worktree beside what the index says, asked before a verb changes anything: a file that is not as
//! its entry has it, one the index does not hold, and what of either stands where another goes.

use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsString;
use std::fs::FileType;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use specforge_common::remedy::{command, printable};
use specforge_effects::git::{GitError, GitPlace};

use super::{
    ASSUMED, Entries, Files, Paths, Plan, Stands, alike, announced, copied, is_link, read_as,
    skipped,
};
use crate::comparing::{Names, composes, differing, listed};
use crate::failed;
use crate::suggesting::{from_there, typed_again};
use crate::write::only_left_out;

/// Why a file of the person's refuses the one that would go there.
pub(super) const LEFT: &str =
    "untracked, and this would write over it or remove it: move it away, or commit it first";

/// What stands where a file would go, and is not known to be free to go.
enum Blocks {
    /// One the index does not hold.
    Loose(Vec<u8>),
    /// One the index holds under another name, or in a folder that would go: free when it is as the index has it.
    Held(Vec<u8>),
    /// One the index holds in a folder where a file goes, though nothing takes it out of the index.
    Under(Vec<u8>),
}

impl Files<'_> {
    /// Those of `paths` (every one the index holds, for none) whose file is not as the index says, whatever flag its entry
    /// has, and whether something is there.
    pub(super) fn changed(
        &self,
        paths: Option<&Paths>,
    ) -> Result<BTreeMap<Vec<u8>, bool>, GitError> {
        let asked: Vec<&git2::IndexEntry> = match paths {
            Some(paths) => paths
                .iter()
                .filter_map(|path| self.held.get(path))
                .collect(),
            None => self.held.values().collect(),
        };
        let entries = asked.iter().copied().map(copied).collect();
        let mut out = differing(self.repo, entries, self.stamp, false)
            .map_err(|e| failed("compare the files with the index", &e))?;
        for (path, there) in &mut out {
            *there = *there || self.stands(path)? != Stands::Nothing;
        }
        // as git, which never looks into a flagged file: one written since the index last read it may be the person's
        for entry in asked {
            if (skipped(entry) || entry.flags & ASSUMED != 0)
                && let Ok(meta) = std::fs::symlink_metadata(self.at(&entry.path)?)
                && !meta.is_dir()
                && !read_as(entry, &meta)
            {
                out.insert(entry.path.clone(), true);
            }
        }
        Ok(out)
    }

    /// The files `named` takes that are not as the index has them, and whether each is on the disk: those in conflict
    /// always, and none under a flag.
    pub(crate) fn unstaged_of(
        &self,
        named: &dyn Fn(&[u8]) -> bool,
    ) -> Result<BTreeMap<Vec<u8>, bool>, GitError> {
        let asked = (self.held.values())
            .filter(|entry| !skipped(entry) && entry.flags & ASSUMED == 0 && named(&entry.path));
        let mut out = differing(self.repo, asked.map(copied).collect(), self.stamp, true)
            .map_err(|e| failed("compare the files with the index", &e))?;
        // as git: a file two entries name, on a disk that takes the two for one, is staged when it is as neither has it
        if self.folds() && !out.is_empty() {
            let folded: BTreeSet<Vec<u8>> = out.keys().map(|p| p.to_ascii_lowercase()).collect();
            let twins: Vec<_> = (self.held.values())
                .filter(|entry| !out.contains_key(&entry.path))
                .filter(|entry| folded.contains(&entry.path.to_ascii_lowercase()))
                .collect();
            let asked = twins.iter().copied().map(copied).collect();
            let changed = differing(self.repo, asked, self.stamp, true)
                .map_err(|e| failed("compare the files with the index", &e))?;
            let same: BTreeSet<Vec<u8>> = (twins.iter())
                .filter(|entry| !changed.contains_key(&entry.path))
                .map(|entry| entry.path.to_ascii_lowercase())
                .collect();
            out.retain(|path, _| !same.contains(&path.to_ascii_lowercase()));
            // and under the last of them alone, so the other keeps its text
            let last: BTreeMap<Vec<u8>, Vec<u8>> = (out.iter())
                .filter(|(_, there)| **there)
                .map(|(path, _)| (path.to_ascii_lowercase(), path.clone()))
                .collect();
            out.retain(|path, there| !*there || last.get(&path.to_ascii_lowercase()) == Some(path));
        }
        for path in self.unmerged.iter().filter(|path| named(path)) {
            let there = matches!(self.stands(path)?, Stands::File | Stands::Folder);
            out.insert(path.clone(), there);
        }
        Ok(out)
    }

    /// Refused where one of `paths` holds what the index does not: a write would lose it.
    pub(super) fn unchanged(&self, paths: &Paths) -> Result<(), GitError> {
        let edited: Paths = (self.changed(Some(paths))?.into_iter())
            .filter_map(|(path, there)| there.then_some(path))
            .collect();
        match edited.is_empty() {
            true => Ok(()),
            false => Err(self.refused(
                &edited,
                "local changes the index does not hold, which this would lose: commit them or stash them (specforge git \
                 stash push), or put the file back (specforge git restore)",
            )),
        }
    }

    /// Refused as `git rm` refuses without `-f`: a file whose entry differs from `head` and from the disk, or (unless
    /// `cached`, which keeps the file) either one. A file that is gone, or in conflict, is removed whatever its sides hold.
    pub(crate) fn unlost(
        &self,
        head: &Entries,
        paths: &Paths,
        cached: bool,
        place: &GitPlace,
    ) -> Result<(), GitError> {
        let changed = self.changed(Some(paths))?;
        for (path, now) in paths
            .iter()
            .filter_map(|path| self.held.get_key_value(path))
        {
            let local = match self.stands(path)? {
                Stands::File => !super::assumed(now) && changed.contains_key(path),
                // a repository that holds its own `.git` has nowhere else to be, so it always has something to lose
                Stands::Folder if is_link(now) => self.at(path)?.join(".git").is_dir(),
                _ => continue,
            };
            let staged = !alike(head.get(path), Some(now));
            let refused = match cached {
                true => staged && local && !announced(now),
                false => staged || local,
            };
            if !refused {
                continue;
            }
            let what = match (staged, local) {
                (true, true) => "staged content different from both the file and HEAD",
                (true, false) => "changes staged in the index",
                _ => "local modifications",
            };
            let path = String::from_utf8_lossy(path);
            let there = from_there(place, &path);
            return Err(GitError(format!(
                "{path} has {what}: remove it with {}, or keep the file with {}",
                typed_again(place, &command("specforge git rm -f -- {}", &[&there])),
                typed_again(
                    place,
                    &command("specforge git rm --cached -- {}", &[&there])
                ),
            )));
        }
        Ok(())
    }

    /// Refused where a file of `plan` would go over what the person has there and the index does not hold.
    pub(super) fn free(&self, paths: &Paths, plan: &Plan) -> Result<(), GitError> {
        let (mut loose, mut held, mut under) = (Paths::new(), Paths::new(), Paths::new());
        for path in paths {
            match self.in_the_way(path, plan)? {
                None => {}
                Some(Blocks::Loose(at)) => _ = loose.insert(at),
                Some(Blocks::Held(at)) => _ = held.insert(at),
                Some(Blocks::Under(at)) => _ = under.insert(at),
            }
        }
        if !loose.is_empty() {
            return Err(self.refused(&loose, LEFT));
        }
        if !under.is_empty() {
            return Err(self.refused(
                &under,
                "in a folder that goes for a file of the same name, and nothing takes it out of the index: remove it \
                 first (specforge git rm), or move it away",
            ));
        }
        // as git: an entry in another case is this file only when the file is as the entry has it
        self.unchanged(&held)
    }

    /// What of the person's may stand where the file at `path` goes: a file or a link, a folder with one in it. As git,
    /// one the ignore rules name is nobody's.
    fn in_the_way(&self, path: &[u8], plan: &Plan) -> Result<Option<Blocks>, GitError> {
        let at = match self.stands(path)? {
            Stands::Nothing => return Ok(None),
            Stands::File => path.to_vec(),
            Stands::Behind(above) => self.path_of(&above),
            // the folder is the repository's own, whatever it holds: only its entry comes
            Stands::Folder if plan.write.get(path).is_some_and(is_link) => return Ok(None),
            Stands::Folder => {
                let found = self.untracked_under(path, plan)?;
                return Ok(found.map(|at| match self.held.contains_key(&at) {
                    true => Blocks::Under(at),
                    false => Blocks::Loose(at),
                }));
            }
        };
        if plan.gone.contains(&at) {
            return Ok(None);
        }
        Ok(match self.known(&at) {
            Some(held) => Some(Blocks::Held(held)),
            None if self.ignored(&at)? => None,
            None => Some(Blocks::Loose(at)),
        })
    }

    /// The name the index holds `path` under: its own or, where the disk takes the two for one, one in another case.
    fn known(&self, path: &[u8]) -> Option<Vec<u8>> {
        let folded = |other: &&Vec<u8>| other.eq_ignore_ascii_case(path);
        match self.held.contains_key(path) {
            true => Some(path.to_vec()),
            false if self.folds() => self.held.keys().find(folded).cloned(),
            false => None,
        }
    }

    pub(crate) fn folds(&self) -> bool {
        (self.repo.config())
            .and_then(|config| config.get_bool("core.ignorecase"))
            .unwrap_or(false)
    }

    fn ignored(&self, path: &[u8]) -> Result<bool, GitError> {
        (self.repo.is_path_ignored(gix::path::from_byte_slice(path)))
            .map_err(|e| failed("read the ignore rules", &e))
    }

    /// The first file under the folder at `path` that is neither the index's to lose nor ignored.
    pub(super) fn untracked_under(
        &self,
        path: &[u8],
        plan: &Plan,
    ) -> Result<Option<Vec<u8>>, GitError> {
        for (at, name, kind) in self.below(path)? {
            if name.eq_ignore_ascii_case(".git") {
                return Ok(Some(path.to_vec()));
            }
            if self.ignored(&at)? {
                continue;
            }
            match kind.is_dir() {
                true => {
                    if let Some(found) = self.untracked_under(&at, plan)? {
                        return Ok(Some(found));
                    }
                }
                false if plan.gone.contains(&at) => {}
                false => return Ok(Some(at)),
            }
        }
        Ok(None)
    }

    /// What is in the folder at `path` (the top, for none), in order: its path, its name and what it is.
    fn below(&self, path: &[u8]) -> Result<Vec<(Vec<u8>, OsString, FileType)>, GitError> {
        let dir = self.folder(path)?;
        let read = |e: std::io::Error| failed(&format!("read {}", dir.display()), &e);
        let mut below = Vec::new();
        for entry in std::fs::read_dir(&dir).map_err(read)? {
            let entry = entry.map_err(read)?;
            let mut at = path.to_vec();
            if !at.is_empty() {
                at.push(b'/');
            }
            at.extend(entry.file_name().as_encoded_bytes());
            below.push((at, entry.file_name(), entry.file_type().map_err(read)?));
        }
        below.sort_by(|a, b| a.0.cmp(&b.0));
        Ok(below)
    }

    /// Whether something that `plan` does not take away stands at `path`, a folder or a file in the place of one, where no search
    /// came: a folder above it cannot be listed.
    pub(super) fn unseen(&self, path: &[u8], plan: &Plan) -> Result<bool, GitError> {
        let shut = |dir: &Path| {
            std::fs::read_dir(dir).is_err_and(|e| e.kind() == ErrorKind::PermissionDenied)
        };
        let at = self.at(path)?;
        let mut above = (at.ancestors().skip(1)).take_while(|dir| dir.starts_with(self.top));
        Ok(above.any(shut) && self.stays(path, plan)?)
    }

    /// Whether a file is at `path` or under it that `plan` does not take away, ignored or not.
    fn stays(&self, path: &[u8], plan: &Plan) -> Result<bool, GitError> {
        if !matches!(self.stands(path)?, Stands::Folder) {
            return Ok(!plan.gone.contains(path));
        }
        for (at, ..) in self.below(path)? {
            if self.stays(&at, plan)? {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// Whether a repository of its own is in the folder at `path`, whatever ignores it.
    pub(super) fn repository_under(&self, dir: &Path) -> Result<bool, GitError> {
        let read = |e: std::io::Error| failed(&format!("read {}", dir.display()), &e);
        for entry in std::fs::read_dir(dir).map_err(read)? {
            let entry = entry.map_err(read)?;
            if entry.file_name().eq_ignore_ascii_case(".git")
                || entry.file_type().map_err(read)?.is_dir()
                    && self.repository_under(&entry.path())?
            {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// The files the index does not hold, but the ignored ones unless `forced`; a repository of its own is one path. Where
    /// the disk takes two names that differ in case for one, a file the index holds under the other is not among them, and
    /// a folder is spelled as the index has it, but for the files of `found` that are gone.
    pub(crate) fn loose(
        &self,
        forced: bool,
        found: &BTreeMap<Vec<u8>, bool>,
    ) -> Result<Paths, GitError> {
        let mut listing = self.listing(forced, found);
        listing.under(b"")?;
        Ok(listing.out)
    }

    /// Those of [`Files::loose`] that `path` takes in, as a person typed it. Where the index holds nothing at or under it, it
    /// is never passed over in silence: refused, with why, but for a folder that has nothing new. Where it is typed as a folder,
    /// with its `slash`, the case of its last name is as free as that of the ones before it; without, as git, it is not.
    pub(crate) fn typed(
        &self,
        path: &[u8],
        slash: bool,
        forced: bool,
        found: &BTreeMap<Vec<u8>, bool>,
    ) -> Result<Paths, GitError> {
        let said = |why: &str| {
            let path = String::from_utf8_lossy(path);
            GitError(format!("{} {why}", printable(&path)))
        };
        let under = [path, b"/"].concat();
        let mut held = (self.held.keys().chain(&self.unmerged))
            .filter(|at| at.as_slice() == path || at.starts_with(&under))
            .peekable();
        let holds = held.peek().is_some();
        if holds && held.all(|at| self.left_out(at)) {
            return Err(only_left_out(&String::from_utf8_lossy(path)));
        }
        let mut listing = self.listing(forced, found);
        let (at, folder) = match self.reached(path, &listing, holds)? {
            Reached::File(at) => (at, false),
            Reached::Folder(at) => (at, true),
            Reached::Nothing(_) if holds => return Ok(listing.out),
            Reached::Nothing(why) => return Err(said(&why)),
        };
        let named = |at: &[u8], whose: &str| {
            let at = String::from_utf8_lossy(at);
            said(&format!(
                "is {} {whose}: it is staged by that name",
                printable(&at)
            ))
        };
        // git finds a last name in a listing of its folder, and every other by the disk
        if !slash && listing.folded.is_none() {
            let above = at.iter().rposition(|byte| *byte == b'/').unwrap_or(0);
            match self.spelled(&at[..above], &at, holds)? {
                Some(here) if listed(&here, listing.composed) != listed(&at, listing.composed) => {
                    return match holds {
                        true => Ok(listing.out),
                        false => Err(named(&here, "here")),
                    };
                }
                _ => {}
            }
        }
        let last = |path: &[u8]| {
            let path = listed(path, listing.composed);
            path.rsplit(|byte| *byte == b'/').next().map(<[u8]>::to_vec)
        };
        if slash && !folder {
            // a file where the index has a folder: its files are gone
            let mut tracked = self.held.keys().chain(&self.unmerged);
            return match tracked.any(|at| at.starts_with(&under)) {
                true => Ok(listing.out),
                false => Err(said("did not match any files")),
            };
        }
        if !holds && !slash && last(&at) != last(path) {
            return Err(named(&at, "here"));
        }
        if !holds && !forced && self.ignored(&at)? {
            return Err(said(
                "is ignored by the repository's ignore rules: it is staged only when forced, as with specforge git commit \
                 --force",
            ));
        }
        match folder {
            true => listing.folder(&at)?,
            // the index has it by the name typed, whatever the disk calls it
            false if self.held.contains_key(path) || self.unmerged.contains(path) => {}
            false => listing.file(&at),
        }
        // a folder that has nothing new is no mistake, unless it is one entry
        let passed = holds || slash && !listing.own(&at)?;
        match listing.held_as(&at) {
            Some(held) if !passed && listing.out.is_empty() => Err(named(&held, "in the index")),
            _ => Ok(listing.out),
        }
    }

    fn listing(&self, forced: bool, found: &BTreeMap<Vec<u8>, bool>) -> Listing<'_, '_> {
        let folded = self.folds().then(|| Folded::of(self, found));
        let mut listing = Listing {
            files: self,
            forced,
            composed: composes(self.repo),
            folded,
            links: Paths::new(),
            folders: Paths::new(),
            out: Paths::new(),
        };
        for path in self.held.keys().chain(&self.unmerged) {
            let slashes = (path.iter().enumerate()).filter(|(_, byte)| **byte == b'/');
            for (at, _) in slashes.rev() {
                // the ones above it are in already
                if !listing.folders.insert(listing.told(&path[..at])) {
                    break;
                }
            }
        }
        let links = self.held.values().filter(|entry| is_link(entry));
        listing.links = links.map(|entry| listing.told(&entry.path)).collect();
        listing
    }

    /// `path`, in the folder `above`, as the disk spells it: the one spelled so and, for want of one, the one that differs in case
    /// alone. One the index `holds` is itself in a folder nobody may list, where git asks for no other.
    fn spelled(&self, above: &[u8], path: &[u8], holds: bool) -> Result<Option<Vec<u8>>, GitError> {
        let (composed, dir) = (composes(self.repo), self.folder(above)?);
        let there = match Names::of(&dir, composed) {
            Ok(there) => there,
            Err(e) if holds && e.kind() == ErrorKind::PermissionDenied => {
                return Ok(Some(path.to_vec()));
            }
            Err(e) => return Err(failed(&format!("read {}", dir.display()), &e)),
        };
        let from = (path.iter().rposition(|byte| *byte == b'/')).map_or(0, |at| at + 1);
        let found = there.spelled(&listed(&path[from..], composed));
        Ok(found.map(|(_, name)| [&path[..from], name.as_encoded_bytes()].concat()))
    }

    /// The folder at `path`, the top for none.
    fn folder(&self, path: &[u8]) -> Result<PathBuf, GitError> {
        match path.is_empty() {
            true => Ok(self.top.to_path_buf()),
            false => self.at(path),
        }
    }

    /// What the typed `path` comes to on the disk, one name after the other from the top. Where the disk folds case, a name is
    /// the one [`Files::spelled`] there.
    fn reached(
        &self,
        path: &[u8],
        listing: &Listing<'_, '_>,
        holds: bool,
    ) -> Result<Reached, GitError> {
        let Ok(end) = std::fs::symlink_metadata(self.at(path)?) else {
            return Ok(Reached::Nothing("did not match any files".into()));
        };
        let folds = self.folds();
        let mut at: Vec<u8> = Vec::new();
        for name in path.split(|byte| *byte == b'/') {
            let mut next = name.to_vec();
            if !at.is_empty() {
                let above = self.at(&at)?;
                if above.is_symlink() {
                    let path = String::from_utf8_lossy(path);
                    return Err(GitError(format!(
                        "{} is beyond a symbolic link: it is no file of this worktree",
                        printable(&path)
                    )));
                }
                if listing.own(&at)? {
                    let own = String::from_utf8_lossy(&at);
                    return Ok(Reached::Nothing(format!(
                        "is in {}, a repository of its own: stage it from there",
                        printable(&own)
                    )));
                }
                next = [at.as_slice(), b"/", name].concat();
            }
            if folds {
                let Some(spelled) = self.spelled(&at, &next, holds)? else {
                    return Ok(Reached::Nothing("is spelled another way here".into()));
                };
                next = spelled;
            }
            at = next;
        }
        Ok(match end.is_dir() {
            true => Reached::Folder(at),
            false if kept(&end) => Reached::File(at),
            false => Reached::Nothing(NEITHER.into()),
        })
    }
}

/// Why a pipe, a socket or a device is not taken in.
const NEITHER: &str = "is no file, link or folder, and git keeps no other: leave it out";

pub(crate) fn kept(meta: &std::fs::Metadata) -> bool {
    meta.is_file() || meta.is_symlink() || meta.is_dir()
}

/// Refused where what is at `path` under `top` is of a kind git does not keep: libgit2 opens a pipe and waits for who writes to
/// it.
pub(crate) fn refuse_other(top: &Path, path: &Path) -> Result<(), GitError> {
    match top.join(path).symlink_metadata() {
        Ok(meta) if !kept(&meta) => Err(GitError(format!(
            "{} {NEITHER}",
            printable(&path.display().to_string())
        ))),
        _ => Ok(()),
    }
}

/// Whether the `.git` of the folder `dir` is a repository's, as git answers: one that is empty, of no sense or names none is
/// not, and a file nobody may read is taken for one.
pub(crate) fn repository(dir: &Path) -> bool {
    let dot = dir.join(".git");
    let git_dir = match is_file(&dot) {
        true if std::fs::File::open(&dot).is_err() => return true,
        true => gix::discover::path::from_gitdir_file(&dot).ok(),
        false => Some(dot.clone()),
    };
    git_dir.is_some_and(|at| is_head(&at.join("HEAD")) && stores(&at))
}

/// Whether the git directory `at`, or the one it shares with others as a worktree's does, has where objects and references are.
fn stores(at: &Path) -> bool {
    let common = at.join("commondir");
    let shared = match is_file(&common) {
        true => gix::discover::path::from_plain_file(&common).and_then(Result::ok),
        false => Some(at.to_path_buf()),
    };
    shared.is_some_and(|shared| {
        ["objects", "refs"]
            .iter()
            .all(|name| at.join(&shared).join(name).is_dir())
    })
}

/// A file, or a link to one: what is neither, a pipe, is never opened.
fn is_file(at: &Path) -> bool {
    at.metadata().is_ok_and(|meta| meta.is_file())
}

/// Whether the file at `at` says where a `HEAD` is, a reference or a commit: gix takes any text for one. A link does by where it
/// goes, whether a file is there or not.
fn is_head(at: &Path) -> bool {
    if let Ok(to) = std::fs::read_link(at) {
        return gix::path::into_bstr(to).starts_with(b"refs/");
    }
    let text = match is_file(at) {
        true => std::fs::read(at).unwrap_or_default(),
        false => return false,
    };
    match text.strip_prefix(b"ref:") {
        Some(name) => name.trim_ascii_start().starts_with(b"refs/"),
        None => text.len() >= 40 && text[..40].iter().all(u8::is_ascii_hexdigit),
    }
}

/// What a typed path comes to, as the disk spells it.
enum Reached {
    File(Vec<u8>),
    Folder(Vec<u8>),
    /// Nothing to stage, and why.
    Nothing(String),
}

/// The names the index holds, as a disk that folds case tells them apart.
struct Folded {
    files: BTreeSet<Vec<u8>>,
    /// Each folder by its name folded, as the index spells it.
    folders: BTreeMap<Vec<u8>, Vec<u8>>,
}

impl Folded {
    fn of(files: &Files<'_>, found: &BTreeMap<Vec<u8>, bool>) -> Self {
        let mut out = Folded {
            files: BTreeSet::new(),
            folders: BTreeMap::new(),
        };
        for path in files.held.keys().chain(&files.unmerged) {
            out.files.insert(path.to_ascii_lowercase());
            if found.get(path) == Some(&false) {
                continue;
            }
            for (at, _) in path.iter().enumerate().filter(|(_, byte)| **byte == b'/') {
                (out.folders.entry(path[..at].to_ascii_lowercase()))
                    .or_insert_with(|| path[..at].to_vec());
            }
        }
        out
    }

    /// `path` with its folders as the index spells them, the longest it has.
    fn spelled(&self, path: &[u8]) -> Vec<u8> {
        let slashes = (path.iter().enumerate()).filter(|(_, byte)| **byte == b'/');
        for (at, _) in slashes.rev() {
            if let Some(folder) = self.folders.get(&path[..at].to_ascii_lowercase()) {
                return [folder, &path[at..]].concat();
            }
        }
        path.to_vec()
    }
}

struct Listing<'f, 'r> {
    files: &'f Files<'r>,
    forced: bool,
    composed: bool,
    folded: Option<Folded>,
    /// The commits of other repositories the index holds, and the folders it has a file under, as [`Listing::told`] says them.
    links: Paths,
    folders: Paths,
    out: Paths,
}

impl Listing<'_, '_> {
    /// `path` as this disk tells it apart from others.
    fn told(&self, path: &[u8]) -> Vec<u8> {
        match self.folded {
            Some(_) => path.to_ascii_lowercase(),
            None => path.to_vec(),
        }
    }

    /// Whether the folder at `path` is a repository of its own, as git answers: the index holds a commit there or, where it
    /// holds no file under it, its `.git` is a repository's.
    fn own(&self, path: &[u8]) -> Result<bool, GitError> {
        let told = self.told(&listed(path, self.composed));
        Ok(self.links.contains(&told)
            || !self.folders.contains(&told) && repository(&self.files.at(path)?))
    }

    /// The name the index has what is at `path` by, where the disk takes the two for one: a folder, or a file.
    fn held_as(&self, path: &[u8]) -> Option<Vec<u8>> {
        let path = listed(path, self.composed);
        let folder = (self.folded.as_ref()?.folders).get(&path.to_ascii_lowercase());
        let mut files = self.files.held.keys().chain(&self.files.unmerged);
        folder
            .or_else(|| files.find(|held| held.eq_ignore_ascii_case(&path)))
            .cloned()
    }

    fn file(&mut self, path: &[u8]) {
        let path = listed(path, self.composed);
        let held = self.files.held.contains_key(&path) || self.files.unmerged.contains(&path);
        match &self.folded {
            _ if held => {}
            Some(folded) if folded.files.contains(&path.to_ascii_lowercase()) => {}
            Some(folded) => _ = self.out.insert(folded.spelled(&path)),
            None => _ = self.out.insert(path),
        }
    }

    fn folder(&mut self, path: &[u8]) -> Result<(), GitError> {
        if !self.own(path)? {
            return self.under(path);
        }
        let path = listed(path, self.composed);
        match self.files.held.get(&path) {
            // in the place of a file
            Some(held) if !is_link(held) => _ = self.out.insert(path),
            _ => self.file(&path),
        }
        Ok(())
    }

    fn under(&mut self, path: &[u8]) -> Result<(), GitError> {
        // as git, which says so and goes on
        if !path.is_empty()
            && let Err(e) = std::fs::read_dir(self.files.at(path)?)
            && e.kind() == ErrorKind::PermissionDenied
        {
            let path = String::from_utf8_lossy(path);
            eprintln!("{}", printable(&format!("{path} is not read: {e}")));
            return Ok(());
        }
        for (at, name, kind) in self.files.below(path)? {
            if name.eq_ignore_ascii_case(".git") || !self.forced && self.files.ignored(&at)? {
                continue;
            }
            if kind.is_dir() {
                self.folder(&at)?;
            } else if kind.is_file() || kind.is_symlink() {
                self.file(&at);
            }
        }
        Ok(())
    }
}
