//! The CLI's output module (ADR 0230, ADR 0231): what a command writes reaches a terminal only through
//! [`crate::terminal::Terminal`], and only in one of four forms: three held here, and JSON.
//!
//! - A line (`outln!`, `errln!`, `out!`, `err!`, a note): [`held`], every control character (ESC, C1) and
//!   bidirectional control (U+202E) written as its escape, and every line after the first indented under it. Whatever
//!   a line interpolates (a message, a name, a path, an error) can neither act on a terminal nor start a line of its
//!   own, so an `error[...]` it holds is never at column 0.
//! - A document ([`crate::terminal::Terminal::write_document`]): text that lays out its own lines (a diff, a file, a
//!   markdown or DOT export, a rendered report): escaped as a line is, its lines kept. Never JSON. `tests/printed_text.rs` allows it only where the
//!   text is a document, each place with its reason.
//! - Rendered colour ([`crate::terminal::Terminal::write_rendered`]): what a renderer that escapes on its own coloured
//!   (`render_diagnostics`, clap's styled help, `explain`'s bold code), written as it is; allowed the same way.
//! - JSON ([`crate::terminal::Terminal::json`], `json_line`, `write_json_text`): the safe serializer's text
//!   (`remedy::json_document`), the same bytes into a pipe and before a terminal, and never escaped again.
//!
//! [`text`] and [`line`] write project text inside a line or a document: a message keeps its lines, a name keeps one;
//! [`masked_line`] is [`line`] for `specforge.json`'s text. Each masks a credential's shape on the raw text first, as
//! every escape of `specforge_common::remedy` does (D-25), so no line, document or JSON the terminal writes shows a
//! key. No other CLI source escapes (`tests/printed_text.rs`).

use specforge_common::remedy::Escaped;
use std::borrow::Cow;
use std::fmt;

/// How far a line's later lines are indented under it: as a diagnostic's message is (`specforge_common::continued`).
const INDENT: usize = 4;

/// A line as the terminal writes it: `line` formatted, [`text`]'s escapes, and every line after the first indented
/// under it (an empty one stays empty), so no line it holds starts at column 0.
pub(crate) fn held(line: fmt::Arguments<'_>) -> String {
    let formatted = match line.as_str() {
        Some(literal) => Cow::Borrowed(literal),
        None => Cow::Owned(line.to_string()),
    };
    specforge_common::continued(&String::from(text(&formatted)), INDENT).into_owned()
}

/// A message, a help, or a file's text, which may lay out its own lines: each control character (ESC, C1) and
/// bidirectional control (U+202E) written as its escape, its line breaks and tabs kept. Project-written text a
/// message quotes is already on one line: its builder escaped it ([`specforge_common::remedy::printable`]).
pub(crate) fn text(text: &str) -> Escaped {
    specforge_common::remedy::printable_lines(text)
}

/// One line of written text (a name, an alias, a scheme, a value, a path, a note): [`text`]'s escapes, a line break
/// and a tab escaped too, so it can never start a line of its own.
pub(crate) fn line(text: &str) -> Escaped {
    specforge_common::remedy::printable(text)
}

/// One line of `specforge.json`'s text (a spec root, a registry's alias or root): [`line`] under the name of its
/// source, a credential's shape masked on the raw text, then escaped, as every escape does (D-25), so a key right after
/// an escaped character is masked too. Its input is text and its output [`Escaped`].
pub(crate) use specforge_common::credential_shape::redacted_printable as masked_line;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_message_keeps_its_lines_and_a_name_keeps_one() {
        let written = "a\u{1b}[31m\u{202e}b\nerror[E001]: c\td";
        assert_eq!(text(written), "a\\u{1b}[31m\\u{202e}b\nerror[E001]: c\td");
        assert_eq!(line(written), "a\\u{1b}[31m\\u{202e}b\\nerror[E001]: c\\td");
        assert_eq!(text("plain"), "plain");
        assert_eq!(line("plain"), "plain");
    }

    #[test]
    fn a_line_s_later_lines_are_indented_and_nothing_in_it_acts_on_a_terminal() {
        let written = "a\u{1b}[31m\u{202e}b\nerror[E001]: forged\n\nnext";
        assert_eq!(
            held(format_args!("x {written}")),
            "x a\\u{1b}[31m\\u{202e}b\n    error[E001]: forged\n\n    next"
        );
        assert_eq!(held(format_args!("plain")), "plain");
    }
}
