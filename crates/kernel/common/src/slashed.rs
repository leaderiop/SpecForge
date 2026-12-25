//! A path of this disk as text with `/` between its parts, which is how git, a glob and every answer of ours write one.
//! On Windows a `\` is a separator; everywhere else it is a character of a name, and a text that reads it as a separator
//! names another file.

use std::borrow::Cow;
use std::path::Path;

/// `path`, `/` between its parts.
pub fn slashed(path: &Path) -> String {
    slashes(&path.to_string_lossy()).into_owned()
}

/// `text`, a path a person typed or the disk gave, `/` between its parts.
pub fn slashes(text: &str) -> Cow<'_, str> {
    match cfg!(windows) && text.contains('\\') {
        true => Cow::Owned(text.replace('\\', "/")),
        false => Cow::Borrowed(text),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_backslash_separates_on_windows_alone() {
        let expected = if cfg!(windows) { "a/b/c" } else { "a\\b/c" };
        assert_eq!(slashed(Path::new("a\\b/c")), expected);
        assert_eq!(slashes("a\\b/c"), expected);
        assert_eq!(slashes("a/b"), "a/b");
    }
}
