//! What a collector's command is told its files are (ADR 0348 D2): their paths, with nothing in them that a program
//! could read as code. A file's name is held plain where it is declared; the project's own folder may be named anything
//! (`R&D`, `it's mine`, `x$(rm -rf ~)`), and what reads a command's words is not ours to know (a shell in a container, an
//! `awk` script, `eval`), so a name that is not plain never enters one.

use specforge_effects::leftover::Leftover;
use std::path::{Path, PathBuf};

/// Whether `path` holds only letters, digits, `/`, `.`, `_` and `-` (on Windows its own separator and its drive's colon
/// too, and the `\\?\` the system itself puts before a path it resolved): no shell, no program and no format reads any of
/// them as anything but a name.
#[must_use]
pub fn is_plain(path: &Path) -> bool {
    let Some(text) = path.to_str() else {
        return false;
    };
    let text = match text.strip_prefix(r"\\?\") {
        Some(rest) if cfg!(windows) => rest,
        _ => text,
    };
    let text = match text.split_once(':') {
        Some((drive, rest)) if cfg!(windows) && drive.len() == 1 => rest,
        _ => text,
    };
    text.chars()
        .all(|c| c.is_ascii_alphanumeric() || "/._-".contains(c) || (cfg!(windows) && c == '\\'))
}

/// The folder a command finds the project's files in.
pub(super) enum Told {
    /// The project's own, whose path is plain.
    Itself(PathBuf),
    /// A link to it in a folder made for this run, both removed when this is dropped or the host is stopped. A program
    /// that wants an absolute path (nextest's `--tool-config-file`) or reads a relative one from a folder of its own
    /// (nextest's report, api-extractor's) is told one it can use.
    Linked {
        at: PathBuf,
        _made: Box<[Leftover; 2]>,
    },
    /// The folder the command starts in, where no link could be made.
    Start,
}

impl Told {
    /// Where a command of the project at `root` is told its files are; `temporary` are the folders a link may be made in.
    pub(super) fn of(root: &Path, temporary: &[PathBuf]) -> Self {
        if is_plain(root) {
            return Told::Itself(root.to_path_buf());
        }
        (temporary.iter())
            .filter(|folder| folder.is_absolute() && is_plain(folder))
            .find_map(|folder| linked(root, folder).ok())
            .unwrap_or(Told::Start)
    }

    /// The path of `file`, a declared name read from the project's folder.
    pub(super) fn path(&self, file: &str) -> PathBuf {
        match self {
            Told::Itself(at) | Told::Linked { at, .. } => at.join(file),
            // `./`, so that no name is read as an option.
            Told::Start => Path::new(".").join(file),
        }
    }
}

/// The folders a link may be made in: the one for temporary files, and the system's own where that one's path is not
/// plain either.
pub(super) fn temporary() -> Vec<PathBuf> {
    let mut folders = vec![std::env::temp_dir()];
    if cfg!(unix) {
        folders.push(PathBuf::from("/tmp"));
    }
    folders
}

/// A link to `root` in a new folder of `temporary` that nobody else may enter.
fn linked(root: &Path, temporary: &Path) -> std::io::Result<Told> {
    let name = crate::random::random_hex::<8>()
        .map_err(|error| std::io::Error::other(error.to_string()))?;
    let folder = temporary.join(format!("specforge-{name}"));
    let mut making = std::fs::DirBuilder::new();
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut making, 0o700);
    // It fails where anything is at that name.
    making.create(&folder)?;
    let folder = Leftover::at(&folder);
    let at = folder.path().join("project");
    let target = std::path::absolute(root)?;
    #[cfg(unix)]
    std::os::unix::fs::symlink(target, &at)?;
    #[cfg(windows)]
    std::os::windows::fs::symlink_dir(target, &at)?;
    // Removed in this order: the link, then its folder.
    let _made = Box::new([Leftover::at(&at), folder]);
    Ok(Told::Linked { at, _made })
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "a test's unwrap is its assertion")]

    use super::*;

    #[test]
    fn a_plain_path_is_told_as_it_is() {
        for plain in ["/p/a-b_c.d/E9", "/"] {
            assert!(is_plain(Path::new(plain)), "{plain}");
            let told = Told::of(Path::new(plain), &[]);
            assert_eq!(told.path("r.txt"), Path::new(plain).join("r.txt"));
        }
        for odd in [
            "/p/a b",
            "/p/R&D",
            "/p/it's",
            "/p/\u{e9}",
            "/p/$x",
            "/p/a\nb",
            "/p/a,b",
            "/p/a:b",
            "/p/~",
            "/p/a=b",
            "/p/{report}",
            "/p/%x%",
            "/p/a@b",
            "/p/+",
        ] {
            assert!(!is_plain(Path::new(odd)), "{odd}");
        }
        assert_eq!(is_plain(Path::new("/p/a\\b")), cfg!(windows));
        for windows in [r"C:\p\a", r"\\?\C:\p\a"] {
            assert_eq!(is_plain(Path::new(windows)), cfg!(windows), "{windows}");
        }
        for odd in [r"C:\p\a?b", r"C:\p\R&D", r"\\?\C:\p a"] {
            assert!(!is_plain(Path::new(odd)), "{odd}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_link_has_a_plain_name_is_the_project_and_goes_with_the_run() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let (root, temporary) = (dir.path().join("R&D $(x)"), dir.path().join("t"));
        std::fs::create_dir(&root).unwrap();
        std::fs::create_dir(&temporary).unwrap();
        // The first folder is not plain, so the link is made in the second.
        let told = Told::of(&root, &[root.clone(), temporary.clone()]);
        let report = told.path("r.txt");
        assert!(is_plain(&report), "{}", report.display());
        std::fs::write(&report, "made").unwrap();
        assert_eq!(std::fs::read_to_string(root.join("r.txt")).unwrap(), "made");
        let folder = std::fs::read_dir(&temporary)
            .unwrap()
            .next()
            .unwrap()
            .unwrap();
        assert_eq!(
            folder.metadata().unwrap().permissions().mode() & 0o777,
            0o700
        );
        drop(told);
        assert_eq!(std::fs::read_dir(&temporary).unwrap().count(), 0);
        assert!(root.join("r.txt").exists(), "what it reached stays");
    }

    #[test]
    fn where_no_link_can_be_made_a_path_is_read_from_where_the_command_starts() {
        let dir = tempfile::tempdir().unwrap();
        for temporary in [dir.path().join("missing"), "relative".into(), "/a b".into()] {
            let told = Told::of(Path::new("/p/R&D"), std::slice::from_ref(&temporary));
            assert_eq!(told.path("-r.txt"), Path::new("./-r.txt"), "{temporary:?}");
        }
    }
}
