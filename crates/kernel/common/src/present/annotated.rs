//! The human, source-annotated rendering of diagnostics (ariadne).

use crate::{Diagnostic, Severity, remedy};
use std::collections::HashMap;
use std::ops::Range;

type Span = (FileId, Range<usize>);

/// A source file as ariadne knows it: looked up by its name as written, shown by its name on one line
/// ([`super::file_name`]), so a name holding ESC or a line feed neither colours the header nor forges a line.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct FileId(String);

impl std::fmt::Display for FileId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", super::file_name(&self.0))
    }
}

/// Render `diagnostics` with source context: one ariadne report per
/// diagnostic, a blank line between them, no trailing whitespace. A
/// diagnostic with no span, or spanned in a file `sources` does not hold, is
/// written spanless: its heading, the location it names, its help. With
/// `color` each severity heading is coloured (red for an error, yellow for
/// a warning, blue for an info); without it the text carries no ANSI
/// escape. Only the caller knows whether it writes to a terminal.
pub fn render_diagnostics<S: AsRef<str>>(
    diagnostics: &[Diagnostic],
    sources: &HashMap<String, S>,
    color: bool,
) -> String {
    let mut buf = Vec::new();

    let mut cache = ariadne::sources(sources.iter().map(|(k, v)| {
        (
            FileId(k.clone()),
            String::from(remedy::printable_lines(v.as_ref())),
        )
    }));

    for diag in diagnostics {
        let kind = match diag.severity {
            Severity::Error => ariadne::ReportKind::Error,
            Severity::Warning => ariadne::ReportKind::Warning,
            // ariadne colours advice lavender; a custom kind with the same
            // label is blue. Only when colouring: a custom kind's colour
            // ignores `with_color(false)`.
            Severity::Info if color => ariadne::ReportKind::Custom("Advice", ariadne::Color::Blue),
            Severity::Info => ariadne::ReportKind::Advice,
        };

        // A diagnostic with no span, or spanned in a file it was not handed,
        // has no snippet to show: it is written as its heading, the location
        // its span names and its help, never anchored at some unrelated file,
        // and ariadne is never asked for a file it cannot fetch.
        let Some((span, original)) = diag.span.as_ref().and_then(|span| {
            sources
                .get(span.file.as_str())
                .map(|text| (span, text.as_ref()))
        }) else {
            if !buf.is_empty() {
                buf.push(b'\n');
            }
            buf.extend_from_slice(super::plain(diag, diag.span.as_ref()).as_bytes());
            buf.push(b'\n');
            continue;
        };
        // Columns are the original's; the cache holds the escaped text, so the range moves with it.
        let byte_range = line_col_to_byte_range(
            original,
            span.start_line,
            span.start_col,
            span.end_line,
            span.end_col,
        );
        let offset = remedy::printable_lines_at(original, byte_range.start)
            ..remedy::printable_lines_at(original, byte_range.end);
        let span: Span = (FileId(span.file.to_string()), offset.clone());

        // The message goes in the heading only: repeated as the label, a
        // long one runs through the snippet and wraps the box apart. The
        // label's text is empty rather than absent because ariadne draws
        // no underline or range for a label without a message.
        // ariadne indents a help's later lines under `Help:` itself; the heading's message is indented here.
        let mut builder = ariadne::Report::<Span>::build(kind, span.clone())
            .with_code(diag.code.clone())
            .with_message(super::continued(&diag.message, super::MESSAGE_INDENT))
            .with_label(ariadne::Label::new(span).with_message(""));

        if let Some(help) = &diag.suggestion {
            builder = builder.with_help(help.as_str());
        }

        // Colour only on request: ANSI escapes corrupt piped/agent-facing
        // output (and split substrings for consumers matching rendered
        // lines), so callers ask for it only when writing to a terminal.
        // Spans are byte ranges; ariadne counts chars unless told otherwise,
        // which shifts every span after a multi-byte character.
        let report = builder
            .with_config(
                ariadne::Config::default()
                    .with_color(color)
                    .with_index_type(ariadne::IndexType::Byte),
            )
            .finish();
        // A blank line between reports, so each one reads on its own.
        if !buf.is_empty() {
            buf.push(b'\n');
        }
        report.write(&mut cache, &mut buf).ok();
    }

    // ariadne pads rows with spaces; drop them so the output is clean to
    // copy, diff or store.
    String::from_utf8_lossy(&buf)
        .lines()
        .map(|line| format!("{}\n", line.trim_end()))
        .collect()
}

fn line_col_to_byte_range(
    source: &str,
    start_line: usize,
    start_col: usize,
    end_line: usize,
    end_col: usize,
) -> Range<usize> {
    let mut byte_offset = 0;
    let mut start = 0;
    let mut end = source.len();
    let src_bytes = source.as_bytes();

    for (i, line) in source.lines().enumerate() {
        let line_num = i + 1; // 1-based
        if line_num == start_line {
            start = byte_offset + start_col.saturating_sub(1);
        }
        if line_num == end_line {
            end = byte_offset + end_col.saturating_sub(1);
            break;
        }
        byte_offset += line.len();
        // Detect actual line ending: \r\n adds 2, \n adds 1
        if src_bytes.get(byte_offset) == Some(&b'\r')
            && src_bytes.get(byte_offset + 1) == Some(&b'\n')
        {
            byte_offset += 2;
        } else if byte_offset < source.len() {
            byte_offset += 1;
        }
    }

    // C14-13: clamp both ends into the buffer; never emit an empty or
    // past-EOF range (ariadne slices into the source).
    let len = source.len();
    if len == 0 {
        return 0..0;
    }
    let mut start = start.min(len - 1);
    // Spans are byte columns; snap mid-char values to boundaries so ariadne
    // can slice the source (floor the start, ceil the end).
    while start > 0 && !source.is_char_boundary(start) {
        start -= 1;
    }
    let mut end = end.clamp(start + 1, len);
    while end < len && !source.is_char_boundary(end) {
        end += 1;
    }
    start..end
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::codes;

    #[test]
    fn line_col_to_byte_range_unix_newlines() {
        // "abc\ndef\nghi\n" — line 2 col 1..3 should be bytes 4..6
        let source = "abc\ndef\nghi\n";
        let range = line_col_to_byte_range(source, 2, 1, 2, 3);
        assert_eq!(range, 4..6);
    }

    #[test]
    fn line_col_to_byte_range_crlf_newlines() {
        // "abc\r\ndef\r\nghi\r\n" — line 2 col 1..3 should be bytes 5..7
        let source = "abc\r\ndef\r\nghi\r\n";
        let range = line_col_to_byte_range(source, 2, 1, 2, 3);
        assert_eq!(range, 5..7);
        assert_eq!(&source[range], "de");
    }

    #[test]
    fn line_col_to_byte_range_crlf_multiline() {
        // Verify that offsets accumulate correctly across multiple CRLF lines
        let source = "line1\r\nline2\r\nline3\r\n";
        // line 3 starts at byte 14 (5+2+5+2), col 1..5 -> bytes 14..18
        let range = line_col_to_byte_range(source, 3, 1, 3, 5);
        assert_eq!(range, 14..18);
        assert_eq!(&source[range], "line");
    }

    #[test]
    fn line_col_to_byte_range_mixed_newlines() {
        // "abc\ndef\r\nghi\n" — line 3 col 1..3 should be bytes 9..11
        // abc(3) + \n(1) + def(3) + \r\n(2) = 9
        let source = "abc\ndef\r\nghi\n";
        let range = line_col_to_byte_range(source, 3, 1, 3, 3);
        assert_eq!(range, 9..11);
        assert_eq!(&source[range], "gh");
    }

    // C14-13: past-EOF spans must clamp into the buffer, never past it.
    #[test]
    fn line_col_past_eof_clamps_inside_buffer() {
        let source = "abc\ndef\n";
        let range = line_col_to_byte_range(source, 50, 1, 50, 5);
        assert!(range.end <= source.len());
        assert!(!range.is_empty());
        assert_eq!(&source[range.clone()], source);
    }

    // C14-13: multibyte columns are byte columns — a column landing inside
    // a multibyte char must not split it (range stays on char boundaries).
    #[test]
    fn line_col_multibyte_never_splits_char() {
        let source = "héllo wörld\n";
        let range = line_col_to_byte_range(source, 1, 1, 1, 3);
        assert!(
            source.get(range.clone()).is_some(),
            "range {range:?} splits a char"
        );
    }

    // A diagnostic with no span is written as one line, naming no file:
    // anchoring it at a source blames an unrelated file.
    #[test]
    fn a_spanless_diagnostic_names_no_file() {
        let mut sources = HashMap::new();
        sources.insert("zzz.spec".to_string(), "content z\n".to_string());
        sources.insert("aaa.spec".to_string(), "content a\n".to_string());
        let diag = Diagnostic::untyped("W001", Severity::Warning, "spanless".to_string());
        let out = render_diagnostics(&[diag], &sources, false);
        assert_eq!(out, "warning[W001]: spanless\n");
        assert!(
            !out.contains("aaa.spec") && !out.contains("zzz.spec"),
            "{out}"
        );
    }

    // A span in a file the renderer was not handed has no snippet to show: it is
    // written spanless, with the location it names, and ariadne is never asked
    // to fetch the file (its failure would go to stderr).
    #[test]
    fn a_diagnostic_spanned_in_a_file_it_does_not_hold_renders_spanless_with_its_location() {
        let sources: HashMap<String, String> = HashMap::new();
        let diag = Diagnostic::untyped("W166", Severity::Warning, "m".to_string())
            .with_span(crate::SourceSpan {
                file: "specforge.json".into(),
                start_line: 8,
                start_col: 5,
                end_line: 8,
                end_col: 14,
            })
            .with_suggestion("h");
        let out = render_diagnostics(&[diag], &sources, false);
        assert_eq!(
            out,
            "warning[W166]: m\n  --> specforge.json:8:5\n  = help: h\n"
        );
    }

    // C14-13: rendering a span whose lines exceed EOF must not panic.
    #[test]
    fn render_past_eof_span_does_not_panic() {
        let mut sources = HashMap::new();
        sources.insert("t.spec".to_string(), "abc\n".to_string());
        let diag =
            Diagnostic::new(codes::E001, "beyond eof".to_string()).with_span(crate::SourceSpan {
                file: "t.spec".into(),
                start_line: 999,
                start_col: 1,
                end_line: 999,
                end_col: 10,
            });
        let out = render_diagnostics(&[diag], &sources, false);
        assert!(out.contains("beyond eof"));
    }

    // Project-written text a message or a help quotes (a decoded settings key, an `extensions` entry) is escaped where
    // the message is built, a line break too, so it forges no line; the renderers write what is left of a message
    // and a help like a snippet's text, in the snippet form and in the spanless one alike.
    #[test]
    fn a_message_and_its_help_are_printable() {
        let key = "@acme/\u{1b}[31mRED\u{202e}x\nerror[E001]: forged";
        let quoted = crate::remedy::printable(key);
        let diag = Diagnostic::untyped(
            "W166",
            Severity::Warning,
            format!("settings for '{quoted}'"),
        )
        .with_suggestion(format!("add \"{quoted}\"\nor remove it"));
        // E072's builder quotes an `extensions` entry that is no package name.
        let entry = crate::package::invalid(
            &specforge_package::PackageName::parse(key)
                .unwrap_err()
                .to_string(),
        );
        let spanned = diag.clone().with_span(crate::SourceSpan {
            file: "specforge.json".into(),
            start_line: 1,
            start_col: 1,
            end_line: 1,
            end_col: 2,
        });
        let sources = HashMap::from([("specforge.json".to_string(), "{}\n".to_string())]);
        for out in [
            render_diagnostics(&[spanned], &sources, false),
            render_diagnostics(std::slice::from_ref(&diag), &sources, false),
            super::super::render_plain(&diag),
            super::super::format_diagnostic(&diag),
        ] {
            assert!(
                !out.contains('\u{1b}') && !out.contains('\u{202e}'),
                "{out:?}"
            );
            assert!(
                out.contains(r"settings for '@acme/\u{1b}[31mRED\u{202e}x\nerror[E001]: forged'"),
                "{out}"
            );
            assert!(
                out.contains(r#"add "@acme/\u{1b}[31mRED\u{202e}x\nerror[E001]: forged""#),
                "{out}"
            );
            // The quoted line break stays escaped: no line of its own; a line the help lays out itself stays one.
            assert!(!out.lines().any(|l| l.starts_with("error[")), "{out}");
            assert!(!out.contains("\\nor remove it"), "{out}");
        }
        for out in [
            super::super::render_plain(&entry),
            super::super::format_diagnostic(&entry),
        ] {
            assert!(out.contains(r"\nerror[E001]: forged"), "{out}");
            assert_eq!(
                out.lines().filter(|l| l.contains("error[")).count(),
                1,
                "{out}"
            );
        }
    }

    // A message or a help may lay out its own lines, and a line feed in either may come from text a builder did not
    // quote on one line: every human renderer prints a line after the first indented under its diagnostic, so no
    // line of a message or a help starts at column 0, and none forges an `error[...]` line.
    #[test]
    fn a_message_s_and_a_help_s_later_lines_are_indented_under_the_diagnostic() {
        let diag = Diagnostic::untyped(
            "W166",
            Severity::Warning,
            "first\nerror[E001]: forged by the message",
        )
        .with_suggestion("help\nerror[E002]: forged by the help\n\n= help: run it");
        let spanned = diag.clone().with_span(crate::SourceSpan {
            file: "a.spec".into(),
            start_line: 1,
            start_col: 1,
            end_line: 1,
            end_col: 2,
        });
        let sources = HashMap::from([("a.spec".to_string(), "abc\n".to_string())]);
        for out in [
            render_diagnostics(&[spanned], &sources, false),
            render_diagnostics(std::slice::from_ref(&diag), &sources, false),
            super::super::render_plain(&diag),
            super::super::format_diagnostic(&diag),
        ] {
            let at_zero: Vec<&str> = out
                .lines()
                .filter(|l| l.starts_with("error[") || l.starts_with('='))
                .collect();
            assert!(at_zero.is_empty(), "{at_zero:?} in\n{out}");
            for forged in [
                "error[E001]: forged by the message",
                "error[E002]: forged by the help",
            ] {
                let line = out.lines().find(|l| l.contains(forged)).expect(forged);
                assert!(line.starts_with(' '), "{line:?} in\n{out}");
            }
        }
    }

    // A file's name is project-written (a cloned repository chooses it; Unix lets it hold ESC and a line feed): the
    // ariadne header, the spanless location line and `format_diagnostic`'s location each print it on one line.
    #[test]
    fn a_file_name_is_printed_on_one_line() {
        let name = "spec/a\u{1b}[31mRED\nerror[E001]: forged.spec";
        let at = |file: &str| crate::SourceSpan {
            file: file.into(),
            start_line: 1,
            start_col: 1,
            end_line: 1,
            end_col: 4,
        };
        let diag =
            Diagnostic::untyped("W001", Severity::Warning, "m".to_string()).with_span(at(name));
        let held = HashMap::from([(name.to_string(), "abc\n".to_string())]);
        let none: HashMap<String, String> = HashMap::new();
        for out in [
            render_diagnostics(std::slice::from_ref(&diag), &held, false),
            render_diagnostics(std::slice::from_ref(&diag), &none, false),
            super::super::format_diagnostic(&diag),
        ] {
            assert!(!out.contains('\u{1b}'), "{out:?}");
            assert!(
                out.contains(r"spec/a\u{1b}[31mRED\nerror[E001]: forged.spec:1:1"),
                "{out}"
            );
            assert!(!out.lines().any(|l| l.starts_with("error[")), "{out}");
        }
        // The snippet is still the file's: the name is looked up as written.
        let shown = render_diagnostics(&[diag], &held, false);
        assert!(shown.contains("abc"), "{shown}");
    }

    #[test]
    fn an_echoed_source_line_is_printable() {
        let source = "a\u{202e}b\r\nfeature f1 {\r\n  status \"x\u{1b}[2Jy\"\r\n}\n";
        // Line 3: the quoted value, ESC inside.
        let diag = Diagnostic::new(codes::E061, "bad").with_span(crate::SourceSpan {
            file: "a.spec".into(),
            start_line: 3,
            start_col: 10,
            end_line: 3,
            end_col: 18,
        });
        let sources = HashMap::from([("a.spec".to_string(), source.to_string())]);
        let out = render_diagnostics(&[diag], &sources, false);
        assert!(
            !out.contains('\u{1b}') && !out.contains('\u{202e}'),
            "{out:?}"
        );
        assert!(out.contains("x\\u{1b}[2Jy"), "{out}");
        // The underline starts under the value, and ends with it.
        let line = out.lines().find(|l| l.contains("status")).unwrap();
        let under = out.lines().find(|l| l.contains('┬')).unwrap();
        let col = |l: &str, f: fn(&str) -> Option<usize>| f(l).map(|b| l[..b].chars().count());
        let (value, end) = (col(line, |l| l.find("\"x")), col(line, |l| l.rfind('"')));
        assert_eq!(col(under, |l| l.find('─')), value, "{out}");
        assert_eq!(col(under, |l| l.rfind('─')), end, "{out}");
        // A line holding none is echoed as written.
        let clean = Diagnostic::new(codes::E061, "bad").with_span(crate::SourceSpan {
            file: "a.spec".into(),
            start_line: 2,
            start_col: 1,
            end_line: 2,
            end_col: 8,
        });
        let out = render_diagnostics(&[clean], &sources, false);
        assert!(out.contains("feature f1 {"), "{out}");
    }
}
