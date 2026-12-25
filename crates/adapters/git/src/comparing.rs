//! Entries of an index beside the files of the worktree. Where the disk takes two names that differ in case for one, a
//! file may be listed under a name its entry does not have, so libgit2 compares by `core.ignorecase`; and an index that
//! does so keeps one of two such entries, where git keeps both (RR23-09). So what is compared is an index of its own, in
//! memory, that holds the entries asked about and no two of one file; the repository's is never read that way.

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};

use crate::files::{ASSUMED, SKIP, STAGES, attributes, copied};

/// Those of `entries` whose file is not as they say, whatever flag they have, and whether there is one. As git, an entry
/// as new as the second `written`, when the index they are of was, is compared by the text of its file. `links`: a
/// repository inside the worktree is compared too, by the commit it is at.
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
        // what is asked goes over one of these
        for entry in &rules {
            asked.add(entry)?;
        }
        let mut of = BTreeMap::new();
        for (name, entry) in now {
            let mut plain = copied(&entry);
            plain.flags &= !ASSUMED;
            plain.flags_extended &= !SKIP;
            if written.is_some_and(|written| i64::from(entry.mtime.seconds()) >= written) {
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
        for delta in beside
            .diff_index_to_workdir(Some(&asked), Some(&mut options))?
            .deltas()
        {
            let entry = delta.old_file().path_bytes().and_then(|at| now.get(at));
            if let Some(entry) = entry {
                out.insert(entry.path.clone(), delta.new_file().exists());
            }
        }
        rest = later.into_iter().chain(lost).collect();
    }
    Ok(out)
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

/// `path` as it is listed, `composed` or as it is.
pub(crate) fn listed(path: &[u8], composed: bool) -> Vec<u8> {
    match composed {
        true => (gix::utils::str::precompose_bstr(Cow::Borrowed(path.into())).into_owned()).into(),
        false => path.to_vec(),
    }
}
