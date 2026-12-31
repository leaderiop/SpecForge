//! A diff is a document (D-29(1)): its header paths are data, every other line is prose. A unified diff a surface
//! answers with ([`Diff`]: an edit's, a format's, a migration's) quotes the file it changes, so a key a `.spec` file
//! holds in a title, a contract or a line of context is in it; a model reads each such line through the display door
//! (masked, escaped) and the `---`/`+++` lines that name the file exact, since the path is what a later call names.
//! Every other reader (a file, a pipe, a CLI's JSON) reads the diff as it is.

use serde::ser::{self, Serialize};

/// The name [`Diff`] serializes under as a newtype struct: [`super::for_model`] reads it, every other serializer writes
/// the text it holds.
pub(crate) const DIFF: &str = "$specforge::remedy::Diff";

/// A unified diff: exact to a program, a document to a model ([`for_model`]: its header lines exact, every other line
/// through the display door).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Diff(pub String);

impl Diff {
    /// The diff as it is.
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Whether it changes nothing.
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

impl From<String> for Diff {
    fn from(text: String) -> Self {
        Diff(text)
    }
}

impl std::ops::Deref for Diff {
    type Target = str;

    fn deref(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Display for Diff {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl PartialEq<str> for Diff {
    fn eq(&self, other: &str) -> bool {
        self.0 == other
    }
}

impl PartialEq<&str> for Diff {
    fn eq(&self, other: &&str) -> bool {
        self.0 == *other
    }
}

impl Serialize for Diff {
    fn serialize<S: ser::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_newtype_struct(DIFF, &self.0)
    }
}

impl<'de> serde::Deserialize<'de> for Diff {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        String::deserialize(deserializer).map(Diff)
    }
}

impl crate::shape::Shape for Diff {
    fn body(_defs: &mut crate::shape::Definitions) -> serde_json::Value {
        serde_json::json!({"type": "string"})
    }
}

/// `diff` as a model reads it: each header line (`--- <path>`, `+++ <path>`, `@@ -a,b +c,d @@`) outside a hunk as it
/// is, every other line through the display door with its lines ([`super::printable_lines`]). A hunk's lines are
/// counted from its header, so a removed line that reads `-- x` (written `--- x`) is a line of the file, never a
/// header; a header holding a character the display door escapes is prose too.
pub(crate) fn for_model(diff: &str) -> String {
    let mut written = String::with_capacity(diff.len());
    let mut prose = String::new();
    // The old and new lines the current hunk still holds.
    let (mut old, mut new) = (0usize, 0usize);
    for line in diff.split_inclusive('\n') {
        if old == 0 && new == 0 {
            let header = line.starts_with("--- ") || line.starts_with("+++ ");
            let hunk = hunk(line);
            if (header || hunk.is_some()) && super::unprintable_in_lines(line).is_none() {
                written.push_str(&super::escaped(&prose, true));
                prose.clear();
                written.push_str(line);
                (old, new) = hunk.unwrap_or_default();
                continue;
            }
        } else {
            match line.as_bytes().first() {
                Some(b' ') => (old, new) = (old.saturating_sub(1), new.saturating_sub(1)),
                Some(b'-') => old = old.saturating_sub(1),
                Some(b'+') => new = new.saturating_sub(1),
                _ => {}
            }
        }
        prose.push_str(line);
    }
    written.push_str(&super::escaped(&prose, true));
    written
}

/// The old and new line counts of a hunk header `line` (`@@ -a[,b] +c[,d] @@`, nothing after it but its line break).
fn hunk(line: &str) -> Option<(usize, usize)> {
    let line = line.strip_suffix('\n').unwrap_or(line);
    let line = line.strip_suffix('\r').unwrap_or(line);
    let ranges = line.strip_prefix("@@ -")?.strip_suffix(" @@")?;
    let (old, new) = ranges.split_once(" +")?;
    Some((count(old)?, count(new)?))
}

/// The line count of a hunk range `start[,count]` (one when it has none).
fn count(range: &str) -> Option<usize> {
    let (start, count) = range.split_once(',').unwrap_or((range, "1"));
    start.parse::<usize>().ok()?;
    count.parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    const KEY: &str = "ghp_u8jzPde0IgxLd6GncfBAepfJBd0Kh8oQ3wEz";
    const FOLDER: &str = "ASIAPACIFICSALES2024";

    /// A diff's header paths are exact, each line of the file it quotes masked: a title, a contract and a line of
    /// context; a removed line that reads like a header is a line of the file.
    #[test]
    fn a_model_reads_a_diff_s_paths_exact_and_its_lines_masked() {
        let diff = format!(
            "--- spec/{FOLDER}/a.spec\n+++ spec/{FOLDER}/a.spec\n@@ -1,4 +1,3 @@\n behavior bar \"Bar\" {{\n\
             -  title \"Bar {KEY}\"\n+  title \"T\"\n   contract \"The system MUST use {KEY}\"\n\
             --- {KEY}\n\\ No newline at end of file\n--- b/{KEY}.spec\n+++ b/{KEY}.spec\n@@ -1 +1,2 @@\n x\n+y\x1b {KEY}\n"
        );
        let shown = for_model(&diff);
        assert_eq!(
            shown,
            format!(
                "--- spec/{FOLDER}/a.spec\n+++ spec/{FOLDER}/a.spec\n@@ -1,4 +1,3 @@\n behavior bar \"Bar\" {{\n\
                 -  title \"Bar ‹masked›\"\n+  title \"T\"\n   contract \"The system MUST use ‹masked›\"\n\
                 --- ‹masked›\n\\ No newline at end of file\n--- b/{KEY}.spec\n+++ b/{KEY}.spec\n@@ -1 +1,2 @@\n x\n\
                 +y\\u{{1b}} ‹masked›\n"
            )
        );
        // Every other reader reads the diff as it is.
        assert_eq!(
            serde_json::to_value(Diff(diff.clone())).unwrap(),
            serde_json::Value::String(diff.clone())
        );
        assert_eq!(
            super::super::for_model(&Diff(diff)).unwrap(),
            shown.as_str()
        );
    }

    /// Only a header outside a hunk is read as one: a header line that holds a control, a hunk header with text
    /// after it, and every line once the counts run out are prose.
    #[test]
    fn what_is_no_header_is_prose() {
        let diff = format!(
            "--- a\x1b{KEY}\n@@ -1 +1 @@ {KEY}\n+++ {KEY}\n@@ -1 +1 @@\n-a {KEY}\n+x\n+a {KEY}\n"
        );
        assert_eq!(
            for_model(&diff),
            format!(
                "--- a\\u{{1b}}‹masked›\n@@ -1 +1 @@ ‹masked›\n+++ {KEY}\n@@ -1 +1 @@\n-a ‹masked›\n+x\n+a ‹masked›\n"
            )
        );
        assert_eq!(hunk("@@ -0,0 +1,3 @@\n"), Some((0, 3)));
        assert_eq!(hunk("@@ -2 +2 @@"), Some((1, 1)));
        assert_eq!(hunk("@@ -x +2 @@"), None);
    }
}
