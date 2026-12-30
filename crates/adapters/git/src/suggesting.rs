//! What a command a refusal suggests needs to act on the file the refusal names. A command reads a path from the folder it is
//! typed in, and this port knows a file by its path from the top: the same text names two files, and only one is the refused
//! one.

use std::path::Path;

use specforge_common::remedy::{Escaped, command};
use specforge_common::slashed;
use specforge_effects::git::GitPlace;

/// The file `path`, from the top of `place`, as the folder the refused verb was typed in reaches it; as it is from the top,
/// or where no folder is told.
pub(crate) fn from_there(place: &GitPlace, path: &str) -> String {
    match &place.typed {
        None => path.to_string(),
        Some(typed) => reached(&typed.folder, &place.toplevel.join(path)),
    }
}

/// `suggested`, a `specforge git` command, with the `--in` the refused verb was typed with: without it the shell's own folder
/// is read, and the repository around that.
pub(crate) fn typed_again(place: &GitPlace, suggested: &Escaped) -> String {
    let suggested = suggested.to_string();
    let within = place.typed.as_ref().and_then(|typed| typed.within.as_ref());
    match (within, suggested.strip_prefix("specforge git")) {
        (Some(dir), Some(verb)) => format!("{}{verb}", command("specforge git --in={}", &[dir])),
        _ => suggested,
    }
}

/// `at` from the folder `from`, both absolute with their links resolved; `at` itself where they share no root (another
/// drive).
fn reached(from: &Path, at: &Path) -> String {
    let both = from.components().zip(at.components());
    let shared = both.take_while(|(from, at)| from == at).count();
    if shared == 0 {
        return slashed(at);
    }
    let up = from.components().skip(shared).map(|_| "..".into());
    let down = at.components().skip(shared);
    up.chain(down.map(|part| part.as_os_str().to_string_lossy()))
        .collect::<Vec<_>>()
        .join("/")
}
