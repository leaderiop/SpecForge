//! Text a person, a project or a repository wrote, as a terminal may show it (ADR 0230, ADR 0231): the one place the
//! CLI escapes what it prints of a diagnostic's message or help, a refusal, a file's text, or a name a project wrote.
//! Every line the CLI writes of such text goes through [`text`] or [`line`]; `tests/printed_text.rs` holds every other
//! CLI source to that (no escape call of its own, no message or help printed around these two).

use std::borrow::Cow;

/// A message, a help, or a file's text, which may lay out its own lines: each control character (ESC, C1) and
/// bidirectional control (U+202E) written as its escape, its line breaks and tabs kept. Project-written text a
/// message quotes is already on one line: its builder escaped it ([`specforge_common::remedy::printable`]).
pub(crate) fn text(text: &str) -> Cow<'_, str> {
    specforge_common::remedy::printable_lines(text)
}

/// One line of written text (a name, an alias, a scheme, a value, a note): [`text`]'s escapes, a line break and a tab
/// escaped too, so it can never start a line of its own.
pub(crate) fn line(text: &str) -> Cow<'_, str> {
    specforge_common::remedy::printable(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_message_keeps_its_lines_and_a_name_keeps_one() {
        let written = "a\u{1b}[31m\u{202e}b\nerror[E001]: c\td";
        assert_eq!(text(written), "a\\u{1b}[31m\\u{202e}b\nerror[E001]: c\td");
        assert_eq!(line(written), "a\\u{1b}[31m\\u{202e}b\\nerror[E001]: c\\td");
        assert!(matches!(text("plain"), Cow::Borrowed("plain")));
        assert!(matches!(line("plain"), Cow::Borrowed("plain")));
    }
}
