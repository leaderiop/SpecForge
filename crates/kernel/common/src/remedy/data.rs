//! The data door (D-26(1)): text a program acts on, written exact. A path, a URI, a file's text, a diff, an edit, a
//! watcher's glob and every JSON document a surface answers with is data: a credential's shape in it is never masked
//! (a folder named like a key still names the folder, a file's text still reads back as the file), and only what a
//! terminal or a reader would act on is escaped (a control, C1 or bidirectional character), so it reaches a pipe or a
//! terminal harmless and still means what it meant. Text a person reads goes through the display door instead
//! ([`super::printable`] and its family), which masks first and then escapes. A value is one or the other by what
//! consumes it, never both.
//!
//! What this door writes is its own type, [`Exact`]: it does not write itself out (no `Display`), so no message, line
//! or diagnostic formats it, and it is no text (no `Deref`, `AsRef<str>` or `Borrow<str>`), so no display door takes
//! it; a sink that acts on data takes its bytes. Display text is no data either: an [`super::Escaped`] serializes to
//! nothing, so no data door takes it. Each of these fails to compile:
//!
//! ```compile_fail,E0277
//! let data = specforge_common::remedy::exact("spec/ASIAPACIFICSALES2024/a.spec");
//! let line = format!("wrote {data}");
//! ```
//!
//! ```compile_fail,E0308
//! let data = specforge_common::remedy::exact("spec/ASIAPACIFICSALES2024/a.spec");
//! specforge_common::remedy::printable(&data);
//! ```
//!
//! ```compile_fail,E0277
//! let shown = specforge_common::remedy::printable("spec/ASIAPACIFICSALES2024/a.spec");
//! specforge_common::remedy::json_document(&shown, false);
//! ```

use std::borrow::Cow;

/// Data a program acts on, as the data door wrote it: exact, never masked, its control, C1 and bidirectional
/// characters escaped ([`exact`], [`exact_lines`], [`json_document`], [`exact_json`]). A sink writes its bytes; a
/// document that holds it as a part takes it back as text by hand (`String::from`), and a data document nests it
/// whole (it serializes as the string it holds).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Exact(String);

impl Exact {
    /// Its bytes, for a sink that writes data (a pipe, a transport, a file).
    pub fn as_bytes(&self) -> &[u8] {
        self.0.as_bytes()
    }

    /// Its length in bytes.
    pub fn len(&self) -> usize {
        self.0.len()
    }

    /// Whether it holds nothing.
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

/// A document built of parts (a diff whose header names a file, a markdown export's location) takes a part back as
/// text, by hand.
impl From<Exact> for String {
    fn from(exact: Exact) -> String {
        exact.0
    }
}

/// A data document that holds another as a string (a JSON-RPC reply's `content[].text`): the string it holds.
impl serde::Serialize for Exact {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.0)
    }
}

/// `text` as one line of data (a path, a name a program reads back): each control character (a line break and a tab
/// too), C1 and bidirectional character written as its escape ([`escaped_exact`]), and nothing masked.
pub fn exact(text: &str) -> Exact {
    Exact(escaped_exact(text, false).into_owned())
}

/// A file's text, or a document that lays out its own lines (a diff, a patch), as data: [`exact`], its line breaks
/// and tabs kept.
pub fn exact_lines(text: &str) -> Exact {
    Exact(escaped_exact(text, true).into_owned())
}

/// `text` with each character the display door escapes ([`super::printable`]; with `keep_lines` a tab, a line feed and
/// a carriage return before a line feed kept) written as its Unicode escape, `\u{a}`, never a letter's (`\n`): every
/// escape ends in `}`, which ends a token, so a key right after an escaped character is still a token in what this
/// writes. Data shown to a person later (a markdown export on a terminal, a picked JSON value) is masked by the display
/// door over it, and that mask still finds the key: masking what this door writes ([`exact`], [`exact_lines`],
/// [`json_document`], [`exact_json`]) masks every key the raw text holds, since the mask reads a JSON escape
/// (`\t`, `\u001b`) as a boundary too (D-27(2)).
#[expect(
    clippy::disallowed_methods,
    reason = "the data door's escape: each ends in a brace, so a later display still masks a key after it"
)]
pub(super) fn escaped_exact(text: &str, keep_lines: bool) -> Cow<'_, str> {
    let escapes = |at: usize, c: char| super::escapes(text, at, c, keep_lines);
    if !text.char_indices().any(|(at, c)| escapes(at, c)) {
        return Cow::Borrowed(text);
    }
    Cow::Owned(
        text.char_indices()
            .map(|(at, c)| match escapes(at, c) {
                true => c.escape_unicode().to_string(),
                false => c.to_string(),
            })
            .collect(),
    )
}

/// `value` as the text of a JSON document (pretty when `pretty`, else one line): the one serializer of every JSON
/// document the host answers a program with (ADR 0230, D-26). Each character a terminal acts on that JSON itself
/// leaves raw (DEL, C1, the bidirectional controls and the line separators; serde_json escapes C0) is written as a
/// `\uXXXX` escape, so the bytes are valid JSON, parse to `value` unchanged, and carry no raw control or bidirectional
/// character into a pipe or onto a terminal. Nothing is masked: a path or a file's text in it is the program's to act
/// on. Text a person reads that it holds (a message, a report row) was masked where it was built.
pub fn json_document<T: serde::Serialize + ?Sized>(
    value: &T,
    pretty: bool,
) -> serde_json::Result<Exact> {
    let text = if pretty {
        serde_json::to_string_pretty(value)?
    } else {
        serde_json::to_string(value)?
    };
    // serde_json's text is valid JSON: no need to read it again.
    Ok(Exact(match super::escaped_in_strings(&text) {
        Cow::Borrowed(_) => text,
        Cow::Owned(held) => held,
    }))
}

/// `value` as the bytes of a JSON file SpecForge writes and reads back (a cache, a lock, a store, a record): the
/// document [`json_document`] makes, so a person who opens or compares the file reads no line a character reordered
/// (D-35(8)).
///
/// # Panics
///
/// When `value` is no JSON: a map whose keys are no strings.
pub fn json_file<T: serde::Serialize + ?Sized>(value: &T, pretty: bool) -> Vec<u8> {
    let text = json_document(value, pretty).expect("what a file holds is JSON");
    text.0.into_bytes()
}

/// `json`, the text of JSON another program wrote (one document, or several in a row; a language server's frame, a
/// hook's answer, an export), as data: each character [`super::printable`] escapes inside its strings written as a JSON
/// escape (`\u009b`), so it parses to the same values; the bytes between its tokens (a space, a tab, a carriage
/// return, a line feed) are left as they are. Text that is not JSON is data with lines ([`exact_lines`]).
pub fn exact_json(json: &str) -> Exact {
    let valid = serde_json::Deserializer::from_str(json)
        .into_iter::<serde::de::IgnoredAny>()
        .all(|read| read.is_ok());
    Exact(match valid {
        true => super::escaped_in_strings(json).into_owned(),
        false => escaped_exact(json, true).into_owned(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What a file SpecForge writes holds is read back as it was, and shows no character raw (D-35(8)).
    #[test]
    fn a_json_file_holds_no_raw_control_or_bidirectional_character() {
        let odd = "a\u{1b}\u{7f}\u{85}\u{202e}\u{2066}\n\tb";
        let value = serde_json::json!({ odd: [odd] });
        for pretty in [false, true] {
            let bytes = json_file(&value, pretty);
            assert!(bytes.is_ascii(), "{bytes:?}");
            assert_eq!(
                serde_json::from_slice::<serde_json::Value>(&bytes).unwrap(),
                value
            );
        }
    }

    const KEY: &str = "sk-21f575e1710302d99b29fac9c2b7d266";

    fn text(exact: Exact) -> String {
        String::from(exact)
    }

    #[test]
    fn data_is_exact_and_only_escaped() {
        let path = format!("spec/ASIAPACIFICSALES2024/{KEY}\u{1b}.spec");
        assert_eq!(
            text(exact(&path)),
            format!("spec/ASIAPACIFICSALES2024/{KEY}\\u{{1b}}.spec")
        );
        assert_eq!(
            text(exact_lines(&format!("a\r\n\t{KEY}\n"))),
            format!("a\r\n\t{KEY}\n")
        );
        assert_eq!(text(exact("a\nb\tc")), "a\\u{a}b\\u{9}c");
    }

    /// Data a person later reads is masked by the display door over it (a markdown export on a terminal, a picked JSON
    /// value): the mask reads each escape this door writes as a boundary, a JSON one (`\t`, `\b`, `\u001b`) too, so it
    /// finds a key right after any escaped character, as it would on the raw text.
    #[test]
    fn masking_what_the_data_door_wrote_finds_every_key_the_raw_text_holds() {
        let befores = (0u32..0x20)
            .chain([0x7f, 0x9b, 0x202e, 0x2028])
            .filter_map(char::from_u32);
        for before in befores {
            let raw = format!("spec/a{before}{KEY}/b.spec");
            let span = serde_json::json!({ "file": raw, "start_line": 2 });
            for data in [
                text(exact(&raw)),
                text(exact_lines(&raw)),
                text(json_document(&raw, false).unwrap()),
                text(json_document(&span, true).unwrap()),
                text(exact_json(&serde_json::to_string(&span).unwrap())),
            ] {
                assert!(data.contains(KEY), "{data}");
                let shown = crate::credential_shape::redacted(&data);
                assert!(
                    !shown.contains(KEY) && shown.contains("‹masked›"),
                    "{before:?}: {shown}"
                );
            }
        }
        assert_eq!(text(exact_lines("a\r\n\tb\rc")), "a\r\n\tb\\u{d}c");
    }

    #[test]
    fn a_json_document_keeps_every_value_and_escapes_what_a_terminal_acts_on() {
        let value = serde_json::json!({ "file": "spec/ASIAPACIFICSALES2024/a\u{202e}.spec", "text": format!("x\n{KEY}\u{9b}") });
        for pretty in [false, true] {
            let written = text(json_document(&value, pretty).unwrap());
            assert!(written.contains(KEY) && written.contains("ASIAPACIFICSALES2024"));
            assert!(written.contains(r"\u202e") && written.contains(r"\u009b"));
            assert!(!written.contains(['\u{202e}', '\u{9b}']));
            assert_eq!(
                serde_json::from_str::<serde_json::Value>(&written).unwrap(),
                value
            );
        }
    }

    #[test]
    fn another_program_s_json_keeps_its_values_and_its_layout() {
        let written =
            format!("{{\n\t\"uri\": \"file:///p/{KEY}/a.spec\",\r\n\t\"b\": \"y\u{202e}\"\n}}\n");
        assert_eq!(
            text(exact_json(&written)),
            format!("{{\n\t\"uri\": \"file:///p/{KEY}/a.spec\",\r\n\t\"b\": \"y\\u202e\"\n}}\n")
        );
        assert_eq!(
            text(exact_json(&format!("not json\n{KEY}\u{1b}"))),
            format!("not json\n{KEY}\\u{{1b}}")
        );
    }

    #[test]
    fn data_nests_in_data_as_the_string_it_holds() {
        let inner = json_document(&serde_json::json!({"a": KEY}), false).unwrap();
        let outer = text(json_document(&serde_json::json!({ "text": inner }), false).unwrap());
        let read: serde_json::Value = serde_json::from_str(&outer).unwrap();
        assert_eq!(read["text"], format!("{{\"a\":\"{KEY}\"}}"));
    }
}
