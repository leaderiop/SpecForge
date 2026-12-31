//! Entries of an index beside the files of the worktree. Where the disk takes two names that differ in case for one, a
//! file may be listed under a name its entry does not have, so libgit2 compares by `core.ignorecase`; and an index that
//! does so keeps one of two such entries, where git keeps both (RR23-09). So what is compared is an index of its own, in
//! memory, that holds the entries asked about and no two of one file; the repository's is never read that way.

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsString;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use crate::files::{ASSUMED, SKIP, STAGES, SYMLINK, attributes, copied, is_link, read_as, runs};
use crate::racy::racy;

/// Those of `entries` whose file is not as they say, whatever flag they have, and whether there is one. As git, one that
/// is [`racy`] in an index of the second `written` is compared by the text of its file. `links`: a repository inside the
/// worktree is compared too, by the commit it is at.
pub(crate) fn differing(
    repo: &git2::Repository,
    entries: Vec<git2::IndexEntry>,
    written: Option<i64>,
    links: bool,
) -> Result<BTreeMap<Vec<u8>, bool>, git2::Error> {
    let mut out = BTreeMap::new();
    let mut disk = Disk::of(repo);
    let composed = disk.composed;
    // a file is compared by its attributes, which are the index's where the disk has none
    let rules: Vec<git2::IndexEntry> = (repo.index()?.iter())
        .filter(|entry| entry.flags & STAGES == 0 && attributes(&entry.path))
        .collect();
    // in the order the comparison keeps them, so that each goes last
    let mut rest: Vec<(Vec<u8>, git2::IndexEntry)> = (entries.into_iter())
        .map(|entry| (listed(&entry.path, composed), entry))
        .collect();
    rest.sort_by_cached_key(|(name, _)| name.to_ascii_lowercase());
    while !rest.is_empty() {
        let mut seen = BTreeSet::new();
        let (now, later): (Vec<_>, Vec<_>) =
            (rest.into_iter()).partition(|(name, _)| seen.insert(name.to_ascii_lowercase()));
        // a repository of its own: libgit2 walks the disk by the case of its index, and not of the one it compares
        let mut beside = git2::Repository::open(repo.path())?;
        if let Some(top) = repo.workdir() {
            beside.set_workdir(top, false)?;
        }
        let mut asked = beside.index()?;
        asked.clear()?;
        // what is asked goes over one of these, which are there to be read by and not compared
        for entry in &rules {
            let mut rule = copied(entry);
            rule.flags |= ASSUMED;
            asked.add(&rule)?;
        }
        let mut of = BTreeMap::new();
        for (name, entry) in now {
            let mut plain = copied(&entry);
            plain.flags &= !ASSUMED;
            plain.flags_extended &= !SKIP;
            if written.is_some_and(|written| racy(repo, &entry, written)) {
                plain.file_size = 0;
            }
            plain.path.clone_from(&name);
            asked.add(&plain)?;
            of.insert(name, entry);
        }
        // one a file's name took the place of (`a` and `A/b`)
        let (now, lost): (BTreeMap<_, _>, BTreeMap<_, _>) =
            (of.into_iter()).partition(|(name, _)| {
                asked
                    .get_path(gix::path::from_byte_slice(name), 0)
                    .is_some()
            });
        let mut options = git2::DiffOptions::new();
        options
            // a comparison only: libgit2 would otherwise write what it finds
            .update_index(false)
            .include_typechange(true)
            .ignore_submodules(!links);
        let mut compared = beside.diff_index_to_workdir(Some(&asked), Some(&mut options));
        if compared.is_err() {
            // as git: a file nobody may read is a changed one
            for (name, entry) in now.iter().filter(|(name, _)| shut(repo, name)) {
                let mut left = copied(entry);
                left.path.clone_from(name);
                left.flags |= ASSUMED;
                asked.add(&left)?;
                out.insert(entry.path.clone(), true);
            }
            compared = beside.diff_index_to_workdir(Some(&asked), Some(&mut options));
        }
        rest = later.into_iter().chain(lost).collect();
        for delta in compared?.deltas() {
            let Some((name, entry)) =
                (delta.old_file().path_bytes()).and_then(|at| now.get_key_value(at))
            else {
                continue;
            };
            if delta.new_file().exists() {
                out.insert(entry.path.clone(), true);
                continue;
            }
            // libgit2 lists the folders. As git, which lists none for an entry, the disk is asked for its name: `core.ignorecase`
            // may say that two cases are two names here, and a folder may be one nobody may list
            let there = match disk.name(name) {
                None => Some(false),
                Some(other) if other != *name => {
                    rest.push((other, copied(entry)));
                    continue;
                }
                Some(_) => unlisted(repo, &mut asked, name, entry, written, links),
            };
            out.extend(there.map(|there| (entry.path.clone(), there)));
        }
    }
    Ok(out)
}

/// Whether the times `entry` was read with are those of the file `meta` is of, as libgit2 compares them: git leaves out what is
/// below the second, for a disk may not keep it. Where they are not, a text is read that need not be, and nothing is missed.
fn to_the_nanosecond(entry: &git2::IndexEntry, meta: &std::fs::Metadata) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt as _;
        i64::from(entry.mtime.nanoseconds()) == meta.mtime_nsec()
            && i64::from(entry.ctime.nanoseconds()) == meta.ctime_nsec()
    }
    #[cfg(not(unix))]
    {
        let _ = (entry, meta);
        true
    }
}

/// Whether the file at `path`, which no listing has, is not as `entry` says, and whether it is there: git's own comparison
/// (`ie_modified`), step by step, for libgit2 has none for one file. Its kind is first, then whether it runs, then its size, and
/// its text, put in the index `beside`, only where its times or its place are others or it is [`racy`]: a text can be read as the
/// one it had, by its attributes, though the file is another. One nobody may look at is changed, but for a repository's commit.
fn unlisted(
    repo: &git2::Repository,
    beside: &mut git2::Index,
    path: &[u8],
    entry: &git2::IndexEntry,
    written: Option<i64>,
    links: bool,
) -> Option<bool> {
    let at = gix::path::from_byte_slice(path);
    let Some(meta) = (repo.workdir()).and_then(|top| top.join(at).symlink_metadata().ok()) else {
        return (!is_link(entry)).then_some(true);
    };
    let said = |name: &str| {
        let config = repo.config();
        config.is_ok_and(|config| config.get_bool(name).unwrap_or(true))
    };
    let text = |beside: &mut git2::Index| {
        beside.add_path(at).ok()?;
        beside.get_path(at, 0).map(|now| now.id)
    };
    if is_link(entry) {
        // the commit it is at, whatever its folder is like; one that is at none is as it was
        let moved =
            !meta.is_dir() || links && text(beside).is_some_and(|commit| commit != entry.id);
        return moved.then_some(true);
    }
    if meta.is_dir() {
        return Some(false);
    }
    // where the disk says it of no file, the index does
    let bit = |meta: &std::fs::Metadata| cfg!(not(unix)) || runs(meta) == (entry.mode & 0o100 != 0);
    let kind = match entry.mode == SYMLINK {
        true => meta.is_symlink() || meta.is_file() && !said("core.symlinks"),
        false => meta.is_file() && (bit(&meta) || !said("core.filemode")),
    };
    // an index keeps the low half of the size, and none for a file whose text is to be asked
    let sized = entry.file_size != 0;
    let resized = sized && entry.file_size != meta.len() as u32;
    let as_read = || {
        let racy = || written.is_some_and(|written| racy(repo, entry, written));
        sized && read_as(entry, &meta) && to_the_nanosecond(entry, &meta) && !racy()
    };
    let changed = !kind || resized || !as_read() && text(beside) != Some(entry.id);
    changed.then_some(true)
}

/// Whether the disk gives nothing for `path` under `top`, or gives it through a link, behind which no file is this worktree's.
/// What nobody may look at is there.
pub(crate) fn absent(top: &Path, path: &Path) -> bool {
    let through = |folder: &Path| !folder.as_os_str().is_empty() && top.join(folder).is_symlink();
    let none =
        |e: std::io::Error| matches!(e.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory);
    path.ancestors().skip(1).any(through) || top.join(path).symlink_metadata().is_err_and(none)
}

/// What the disk calls the files of the worktree, each folder read once. For one question: the next may find other names.
pub(crate) struct Disk<'r> {
    top: Option<&'r Path>,
    composed: bool,
    /// None for a folder that cannot be read.
    read: BTreeMap<PathBuf, Option<Names>>,
}

/// The names in a folder as they are listed: what each is on the disk, and which it is by its name folded.
pub(crate) struct Names {
    there: BTreeMap<Vec<u8>, OsString>,
    folded: BTreeMap<String, Vec<u8>>,
}

impl Names {
    pub(crate) fn of(dir: &Path, composed: bool) -> std::io::Result<Self> {
        let mut out = Names {
            there: BTreeMap::new(),
            folded: BTreeMap::new(),
        };
        #[cfg(test)]
        tests::READ.with(|read| read.set(read.get() + 1));
        for entry in std::fs::read_dir(dir)? {
            let entry = entry?.file_name();
            let name = listed(entry.as_encoded_bytes(), composed);
            out.folded.insert(folded(&name, false), name.clone());
            out.there.insert(name, entry);
        }
        Ok(out)
    }

    /// The one spelled as `name` before one in another case.
    pub(crate) fn spelled(&self, name: &[u8]) -> Option<(&Vec<u8>, &OsString)> {
        self.there.get_key_value(name).or_else(|| {
            self.there
                .get_key_value(self.folded.get(&folded(name, false))?)
        })
    }
}

impl<'r> Disk<'r> {
    pub(crate) fn of(repo: &'r git2::Repository) -> Self {
        Disk {
            top: repo.workdir(),
            composed: composes(repo),
            read: BTreeMap::new(),
        }
    }

    /// The name of the file the disk gives for `path`, as it is listed; a name no listing has, as in a folder nobody may list, is
    /// the one asked for. None where it gives none.
    pub(crate) fn name(&mut self, path: &[u8]) -> Option<Vec<u8>> {
        let mut dir = self.top?.to_path_buf();
        if absent(&dir, gix::path::from_byte_slice(path)) {
            return None;
        }
        let mut at: Vec<Vec<u8>> = Vec::new();
        for name in listed(path, self.composed).split(|byte| *byte == b'/') {
            let names = (self.read.entry(dir.clone()))
                .or_insert_with(|| Names::of(&dir, self.composed).ok());
            match names.as_ref().and_then(|names| names.spelled(name)) {
                Some((name, entry)) => {
                    dir.push(entry);
                    at.push(name.clone());
                }
                None => {
                    dir.push(gix::path::from_byte_slice(name));
                    at.push(name.to_vec());
                }
            }
        }
        Some(at.join(&b'/'))
    }
}

/// Whether the file at `path` of the worktree is there and may not be read.
fn shut(repo: &git2::Repository, path: &[u8]) -> bool {
    let at = repo
        .workdir()
        .map(|top| top.join(gix::path::from_byte_slice(path)));
    at.is_some_and(|at| {
        at.symlink_metadata().is_ok_and(|meta| meta.is_file())
            && std::fs::File::open(at).is_err_and(|e| e.kind() == ErrorKind::PermissionDenied)
    })
}

/// Whether the names of this disk are read composed, as git reads them there: macOS keeps them as they were written.
pub(crate) fn composes(repo: &git2::Repository) -> bool {
    cfg!(target_os = "macos")
        && (repo.config())
            .and_then(|config| config.get_bool("core.precomposeunicode"))
            .unwrap_or(false)
}

/// `text`, a path a person typed or the disk gave, as the index has it, where names are read `composed`: git does so to
/// every argument.
pub(crate) fn composed(text: &str, composed: bool) -> String {
    match composed {
        true => gix::utils::str::precompose(Cow::Borrowed(text)).into_owned(),
        false => text.to_string(),
    }
}

/// Each of `paths` as the index of `repo` has it.
pub(crate) fn typed(repo: &git2::Repository, paths: &[String]) -> Vec<String> {
    let on = composes(repo);
    paths.iter().map(|path| composed(path, on)).collect()
}

/// `path` as it is [`listed`], in one case: what a disk that folds case tells it from others by.
pub(crate) fn folded(path: &[u8], composed: bool) -> String {
    String::from_utf8_lossy(&listed(path, composed)).to_lowercase()
}

/// `path` as it is listed, `composed` or as it is.
pub(crate) fn listed(path: &[u8], composed: bool) -> Vec<u8> {
    match composed {
        true => (gix::utils::str::precompose_bstr(Cow::Borrowed(path.into())).into_owned()).into(),
        false => path.to_vec(),
    }
}

#[cfg(test)]
mod tests;
