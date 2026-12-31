//! `core.sharedRepository`: the mode git gives each file and folder it makes in a git directory that a group, or
//! everybody, shares. gix and libgit2 make theirs by the umask alone, so another user of the repository could not write
//! after us.

use specforge_effects::git::{GitError, GitPlace};

use crate::{failed, open};

/// The permission bits `core.sharedRepository` asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Asked {
    bits: u32,
    /// An octal value says all of them; a name only adds its own to the umask's.
    whole: bool,
}

/// `value` as git reads it; none for the umask's own modes.
fn asked(value: &str) -> Result<Option<Asked>, String> {
    let (bits, whole) = match value.to_ascii_lowercase().as_str() {
        "umask" | "false" | "no" | "off" => return Ok(None),
        "group" | "true" | "yes" | "on" => (0o660, false),
        "all" | "world" | "everybody" => (0o664, false),
        text => match u32::from_str_radix(text, 8) {
            Ok(0) => return Ok(None),
            Ok(1) => (0o660, false),
            Ok(2) => (0o664, false),
            Ok(bits) if bits & 0o600 == 0o600 => (bits & 0o666, true),
            _ => {
                return Err(format!(
                    "core.sharedRepository is {value}: git takes umask, group, all, or an octal mode its owner can \
                     read and write"
                ));
            }
        },
    };
    Ok(Some(Asked { bits, whole }))
}

impl Asked {
    /// `mode`, a file's or a folder's (`dir`), as git adjusts it.
    #[cfg(unix)]
    fn adjusted(self, mode: u32, dir: bool) -> u32 {
        let mut bits = self.bits;
        if mode & 0o200 == 0 {
            bits &= !0o222;
        }
        if mode & 0o100 != 0 {
            bits |= (bits & 0o444) >> 2;
        }
        let kept = if self.whole { mode & !0o777 } else { mode };
        // where a new file does not take its folder's group by itself
        let group = dir && cfg!(not(any(target_vendor = "apple", target_os = "freebsd")));
        kept | bits | if group { 0o2000 } else { 0 }
    }
}

/// Dropped, each file and folder made in the git directory since is in the mode `core.sharedRepository` asks for.
pub(crate) struct Shared {
    #[cfg(unix)]
    kept: Option<(std::path::PathBuf, Asked, std::time::SystemTime)>,
}

pub(crate) fn shared(place: &GitPlace) -> Result<Shared, GitError> {
    let repo = open(place)?;
    let config = repo.config_snapshot();
    let value = match config.string("core.sharedRepository") {
        Some(value) => value.to_string(),
        // a key without a value is true
        None => match config.boolean("core.sharedRepository") {
            Some(true) => "true".into(),
            _ => "umask".into(),
        },
    };
    let asked = asked(&value).map_err(|why| failed("read the configuration", &why))?;
    #[cfg(not(unix))]
    let _ = asked;
    Ok(Shared {
        #[cfg(unix)]
        kept: asked.map(|asked| {
            // a file's time is the kernel's, up to a tick behind
            let since = std::time::SystemTime::now() - std::time::Duration::from_millis(20);
            (place.common_dir.clone(), asked, since)
        }),
    })
}

#[cfg(unix)]
impl Drop for Shared {
    fn drop(&mut self) {
        if let Some((dir, asked, since)) = self.kept.take() {
            let since = since
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default();
            adjust(&dir, asked, since, Of::Repository);
        }
    }
}

/// Whose folder it is.
#[cfg(unix)]
#[derive(Clone, Copy, PartialEq, Eq)]
enum Of {
    /// The repository's, or a linked worktree's under `worktrees/`.
    Repository,
    Worktree,
    Worktrees,
    Refs,
}

/// What git makes by the umask whatever is asked, and what is no part of this repository.
#[cfg(unix)]
const APART: [&str; 9] = [
    "COMMIT_EDITMSG",
    "MERGE_HEAD",
    "MERGE_MODE",
    "SQUASH_MSG",
    "commondir",
    "gitdir",
    "hooks",
    "locked",
    "modules",
];

/// Another user's file is that user's to share: a mode that cannot be set is passed over.
#[cfg(unix)]
fn adjust(dir: &std::path::Path, asked: Asked, since: std::time::Duration, of: Of) {
    use std::os::unix::fs::{MetadataExt as _, PermissionsExt as _};
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(meta) = std::fs::symlink_metadata(&path) else {
            continue;
        };
        let name = entry.file_name();
        let own = matches!(of, Of::Repository | Of::Worktree);
        // a merge's message is written plainly, a cherry-pick's is not
        let merging = || name == "MERGE_MSG" && dir.join("MERGE_HEAD").exists();
        if own && (APART.iter().any(|apart| name == *apart) || merging()) {
            continue;
        }
        let inside = match of {
            Of::Repository if name == "worktrees" => Of::Worktrees,
            Of::Worktrees => Of::Worktree,
            _ => Of::Refs,
        };
        let changed = std::time::Duration::new(
            u64::try_from(meta.ctime()).unwrap_or(0),
            u32::try_from(meta.ctime_nsec()).unwrap_or(0),
        );
        // a folder changes with what is put in it, so its birth says whether it was made here
        let made = match meta.is_dir() {
            true => (meta.created().ok())
                .and_then(|born| born.duration_since(std::time::UNIX_EPOCH).ok())
                .unwrap_or(changed),
            false => changed,
        };
        let mode = meta.mode() & 0o7777;
        let wanted = asked.adjusted(mode, meta.is_dir());
        let ours = made >= since && of != Of::Worktrees && (meta.is_dir() || meta.is_file());
        if ours && wanted != mode {
            let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(wanted));
        }
        if meta.is_dir() {
            adjust(&path, asked, since, inside);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_value_is_read_as_git_reads_it() {
        let named = |bits| Ok(Some(Asked { bits, whole: false }));
        for (value, expected) in [
            ("umask", Ok(None)),
            ("false", Ok(None)),
            ("0", Ok(None)),
            ("group", named(0o660)),
            ("TRUE", named(0o660)),
            ("1", named(0o660)),
            ("world", named(0o664)),
            ("2", named(0o664)),
            (
                "0640",
                Ok(Some(Asked {
                    bits: 0o640,
                    whole: true,
                })),
            ),
        ] {
            assert_eq!(asked(value), expected, "{value}");
        }
        for value in ["0440", "nobody", ""] {
            assert!(asked(value).is_err(), "{value:?}");
        }
    }
}
