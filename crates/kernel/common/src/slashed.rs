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

    /// The host's sources that read a `\` as `/` on every system: each reads the text of a spec, which is written alike
    /// everywhere (W175), and none a path of this disk.
    const OF_A_SPEC: [&str; 3] = [
        "kernel/effects/src/contained.rs",
        "session/project/src/file_reads.rs",
        "session/project/src/values/dispatch.rs",
    ];

    #[test]
    fn no_path_of_this_disk_has_its_backslashes_replaced() {
        let crates = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let mut found = Vec::new();
        let mut dirs = vec![crates.clone()];
        while let Some(dir) = dirs.pop() {
            for entry in std::fs::read_dir(dir).unwrap() {
                let path = entry.unwrap().path();
                let rel = slashed(path.strip_prefix(&crates).unwrap());
                let of_a_test = rel.split('/').any(|part| part.contains("test"));
                if path.is_dir() && !of_a_test {
                    dirs.push(path);
                } else if rel.ends_with(".rs")
                    && !of_a_test
                    && !rel.ends_with("common/src/slashed.rs")
                {
                    let text = std::fs::read_to_string(&path).unwrap();
                    let product = text.split("#[cfg(test)]\nmod ").next().unwrap();
                    let bare: String = product.split_whitespace().collect();
                    let at = |form: &str| bare.matches(form).count();
                    let replaced = at(r#"replace('\\',"/")"#) + at(r#"replace("\\","/")"#);
                    found.extend(std::iter::repeat_n(rel, replaced));
                }
            }
        }
        found.sort();
        assert_eq!(found, OF_A_SPEC);
    }
}
