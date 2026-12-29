//! Entries of an index beside the files of the worktree. Where the disk takes two names that differ in case for one, a
//! file may be listed under a name its entry does not have, so libgit2 compares by `core.ignorecase`; and an index that
//! does so keeps one of two such entries, where git keeps both (RR23-09). So what is compared is an index of its own, in
//! memory, that holds the entries asked about and no two of one file; the repository's is never read that way.

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};
use std::io::ErrorKind;

use crate::files::{ASSUMED, SKIP, STAGES, attributes, copied};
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
    let composed = composes(repo);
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
            let there = delta.new_file().exists();
            // `core.ignorecase` may say that this disk tells two cases apart where it does not: as git, the disk is asked
            let other = (!there).then(|| on_disk(repo, name)).flatten();
            match other.filter(|other| other != name) {
                Some(other) => rest.push((other, copied(entry))),
                None => _ = out.insert(entry.path.clone(), there),
            }
        }
    }
    Ok(out)
}

/// What the disk calls the file it gives for `path` of the worktree, as it is listed: the name spelled so before one in
/// another case. None where it gives none.
pub(crate) fn on_disk(repo: &git2::Repository, path: &[u8]) -> Option<Vec<u8>> {
    let mut dir = repo.workdir()?.to_path_buf();
    (dir.join(gix::path::from_byte_slice(path))
        .symlink_metadata())
    .ok()?;
    let composed = composes(repo);
    let mut at: Vec<Vec<u8>> = Vec::new();
    for name in listed(path, composed).split(|byte| *byte == b'/') {
        let mut found = None;
        for entry in std::fs::read_dir(&dir).ok()? {
            let entry = entry.ok()?.file_name();
            let one = listed(entry.as_encoded_bytes(), composed);
            let exact = one == name;
            if exact || folded(&one, false) == folded(name, false) {
                found = Some((entry, one));
            }
            if exact {
                break;
            }
        }
        let (entry, one) = found?;
        dir.push(entry);
        at.push(one);
    }
    Some(at.join(&b'/'))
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
