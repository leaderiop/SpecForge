//! The CLI's output module (ADR 0230, ADR 0231): what a command writes reaches a terminal only through
//! [`crate::terminal::Terminal`], and only in one of four forms: three held here, and JSON.
//!
//! - A line (`outln!`, `errln!`, `out!`, `err!`, a note): [`held`], every credential's shape masked, every control
//!   character (ESC, C1) and bidirectional control (U+202E) written as its escape, and every line after the first
//!   indented under it. Whatever a line interpolates (a message, a name, a path, an error) can neither show a key, act
//!   on a terminal nor start a line of its own, so an `error[...]` it holds is never at column 0.
//! - A document ([`crate::terminal::Terminal::write_document`]): text that lays out its own lines (a diff, a file, a
//!   markdown or DOT export, a rendered report): into a pipe exact, data a program acts on; before a terminal a person
//!   reads it, masked and escaped as a line is, its lines kept. Never JSON. `tests/printed_text.rs` allows it only
//!   where the text is a document, each place with its reason.
//! - Rendered colour ([`crate::terminal::Terminal::write_rendered`]): what a renderer that escapes on its own coloured
//!   (`render_diagnostics`, `explain`'s bold code), written as it is; allowed the same way. Clap's help and errors
//!   have their own writer ([`crate::terminal::Terminal::write_clap`]), which holds them ([`styled`]).
//! - JSON ([`crate::terminal::Terminal::json`], `json_line`, `write_json_text`): data, the data door's text
//!   (`remedy::json_document`, `remedy::exact_json`): exact, the same bytes into a pipe and before a terminal, never
//!   masked or escaped again (D-26).
//!
//! [`text`] and [`line`] are the display door for project text a person reads inside a line (a message keeps its
//! lines, a name keeps one), whoever wrote it (`specforge.json`, a `.spec` file, a registry): each masks a credential's
//! shape on the raw text first, as every display escape of `specforge_common::remedy` does (D-25). What a program acts
//! on goes through the data door (`remedy::exact`, `exact_lines`) and is never masked (D-26). No other CLI source
//! escapes (`tests/printed_text.rs`).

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

/// Text a renderer styled for a stream that takes colour (clap's help and errors): [`text`]'s door, the renderer's
/// colours kept.
pub(crate) fn styled(text: &str) -> Escaped {
    specforge_common::remedy::printable_styled(text)
}

/// One line of written text (a name, an alias, a scheme, a value, a path, a note): [`text`]'s escapes, a line break
/// and a tab escaped too, so it can never start a line of its own.
pub(crate) fn line(text: &str) -> Escaped {
    specforge_common::remedy::printable(text)
}

/// Whether [`line`] writes `c` as an escape: a control character, or a bidirectional one.
pub(crate) fn is_control(c: char) -> bool {
    specforge_common::remedy::holds_unprintable(c.encode_utf8(&mut [0; 4]))
}

/// What an extension answered for a person to read, read whole by the runtime (a prompt's message, D-31): [`text`]'s
/// door, its lines kept.
pub(crate) fn prose(prose: &specforge_common::remedy::Prose) -> Escaped {
    prose.printable_lines()
}

/// A message a person reads that a JSON document carries as a string (a refusal's `error` and `suggestion` under
/// `--format json`): the display door, its lines kept, as [`text`] holds a document's; the document itself is data.
pub(crate) fn message(text: &str) -> Escaped {
    specforge_common::remedy::printable_lines(text)
}

/// A refusal under `--format json`, as the document it is written from (D-33(3)): its `message` and its
/// `suggestion`, words a person reads that may quote a value, go through [`message`]'s door here, where the document is
/// built, as the human format's line does; every other member is data, exact.
pub(crate) fn refusal(refusal: &impl serde::Serialize) -> serde_json::Value {
    let mut document = serde_json::to_value(refusal).expect("a refusal serializes");
    for words in ["message", "suggestion"] {
        if let Some(serde_json::Value::String(text)) = document.get_mut(words) {
            *text = message(text).into();
        }
    }
    document
}

/// [`refusal`] on one line of JSON text, for [`crate::extension_command::write_refusal`].
pub(crate) fn refusal_line(refused: &impl serde::Serialize) -> String {
    let line = specforge_common::remedy::json_document(&refusal(refused), false);
    String::from(line.expect("a refusal serializes")) + "\n"
}

/// A JSON value a person reads on one line (a value a setting was set to, a summary's member): display JSON
/// (`remedy::printable_json`), each string masked on its value, then escaped.
pub(crate) fn json(value: &serde_json::Value) -> Escaped {
    specforge_common::remedy::printable_json(value).expect("a JSON value serializes")
}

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

    /// A styled text keeps its renderer's colours and nothing else a terminal acts on, and a key it colours is masked.
    #[test]
    fn a_styled_text_keeps_its_colours_and_masks_the_key_they_wrap() {
        let key = "ghp_u8jzPde0IgxLd6GncfBAepfJBd0Kh8oQ3wEz";
        for (written, shown) in [
            (
                format!("\u{1b}[1m--how\u{1b}[0m [default: \u{1b}[1;32m{key}\u{1b}[0m]\n  x"),
                "\u{1b}[1m--how\u{1b}[0m [default: \u{1b}[1;32m‹masked›\u{1b}[0m]\n  x",
            ),
            (
                "\u{1b}]0;t\u{7}\u{1b}[2J\u{1b}[31\u{1b}[m\u{202e}".to_string(),
                "\\u{1b}]0;t\\u{7}\\u{1b}[2J\\u{1b}[31\u{1b}[m\\u{202e}",
            ),
            ("plain".to_string(), "plain"),
        ] {
            assert_eq!(styled(&written), shown);
        }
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
