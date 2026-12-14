//! What the language server hands the editor to show (ADR 0230): every text of an answer, a published diagnostic,
//! a log line and a progress report passes [`Shown::held`] ([`held_lines`]), the escaping door of every other sink
//! ([`specforge_common::remedy::printable`]): each credential in a name, a value, a message or a guest's description
//! is masked on its raw text, then each control, C1 or bidirectional character is written as its escape, so the editor
//! shows what the text holds and nothing it would act on. Every escape here is common's, which masks first (D-25), so
//! none shows a key, whatever is masked or escaped after it. A hover's markdown is built from the parts here, so no
//! text it quotes can break it: a value is a code span whose fence is longer than any backtick run in it ([`code`]), a
//! line of quoted text and a guest's prose are escaped as markdown ([`text`], [`prose`]), a block of lines is fenced
//! the same way ([`fenced`]).

use serde_json::Value;
use specforge_common::remedy::{Escaped, printable, printable_lines};
use tower_lsp::lsp_types::{
    CodeAction, CodeActionOrCommand, CodeLens, CompletionResponse, Diagnostic, DocumentLink,
    DocumentSymbolResponse, GotoDefinitionResponse, Hover, Location, PrepareRenameResponse,
    SemanticTokensResult, SymbolInformation, TextEdit, WorkspaceEdit,
};

/// An LSP answer the server writes to the editor: [`Shown::held`] is it with every text it shows held.
pub trait Shown: Sized {
    /// This answer, every text it shows held: a member [`LINE`] names [`printable`], one [`LINES`] names
    /// [`printable_lines`], at any depth but under [`OPAQUE`]. Every other member (a URI, a text edit's `newText`, a
    /// range) is as it was.
    fn held(self) -> Self;
}

/// Each LSP type whose JSON holds a text an editor shows: held through its JSON, the names the protocol gives its
/// members.
macro_rules! shown {
    ($($answer:ty),* $(,)?) => {$(
        impl Shown for $answer {
            fn held(self) -> Self {
                let mut value = serde_json::to_value(&self).expect("an LSP type is JSON");
                hold(&mut value, None);
                serde_json::from_value(value).expect("an LSP type reads back what it writes")
            }
        }
    )*};
}

shown!(
    Hover,
    CompletionResponse,
    CodeAction,
    CodeActionOrCommand,
    CodeLens,
    Diagnostic,
    DocumentLink,
    DocumentSymbolResponse,
    PrepareRenameResponse,
    SymbolInformation,
    WorkspaceEdit,
);

/// Each LSP type that holds no text an editor shows: a place, a token, an edit's text.
macro_rules! unshown {
    ($($answer:ty),* $(,)?) => {$(
        impl Shown for $answer {
            fn held(self) -> Self {
                self
            }
        }
    )*};
}

unshown!(
    GotoDefinitionResponse,
    Location,
    SemanticTokensResult,
    TextEdit,
    ()
);

impl<T: Shown> Shown for Option<T> {
    fn held(self) -> Self {
        self.map(Shown::held)
    }
}

impl<T: Shown> Shown for Vec<T> {
    fn held(self) -> Self {
        self.into_iter().map(Shown::held).collect()
    }
}

/// The members whose text an editor shows on one line: [`printable`].
const LINE: &[&str] = &[
    "label",
    "title",
    "name",
    "containerName",
    "detail",
    "description",
    "source",
    "placeholder",
    "code",
];

/// The members whose text an editor shows as lines (a message, a tooltip, markup): [`printable_lines`], a line break
/// and a tab kept.
const LINES: &[&str] = &["message", "value", "documentation", "contents", "tooltip"];

/// The members an editor hands back untouched (a code action's and a completion's `data`, a command's
/// `arguments`): never shown, so never rewritten.
const OPAQUE: &[&str] = &["data", "arguments"];

/// One text an editor shows as lines (a log line, a progress message, an error's message), held as [`Shown::held`] holds
/// a `message`.
pub fn held_lines(text: &str) -> String {
    printable_lines(text).to_string()
}

fn hold(value: &mut Value, member: Option<&str>) {
    match value {
        Value::String(text) => match member {
            Some(name) if LINE.contains(&name) => *text = printable(text).to_string(),
            Some(name) if LINES.contains(&name) => *text = printable_lines(text).to_string(),
            _ => {}
        },
        // An array holds what its member holds (a hover's `contents`, an inlay hint's label parts).
        Value::Array(items) => items.iter_mut().for_each(|item| hold(item, member)),
        Value::Object(members) => {
            for (name, below) in members.iter_mut() {
                if !OPAQUE.contains(&name.as_str()) {
                    hold(below, Some(name));
                }
            }
        }
        _ => {}
    }
}

/// `text` as a markdown code span, on one line ([`printable`]): its fence one backtick longer than the longest run
/// of backticks it holds, and a space inside each fence when it starts or ends with a backtick or a space (CommonMark
/// strips one space from each side of such a span), so nothing it holds can close the span early.
pub fn code(text: &str) -> String {
    code_of(printable(text))
}

/// [`code`] for text already written printable (masked and escaped): a value of `specforge.json` through
/// `credential_shape::redacted_printable`.
pub fn code_of(text: Escaped) -> String {
    let text = String::from(text);
    let longest = text.split(|c| c != '`').map(str::len).max().unwrap_or(0);
    let fence = "`".repeat(longest + 1);
    let padded = text.is_empty() || text.starts_with(['`', ' ']) || text.ends_with(['`', ' ']);
    match padded {
        true => format!("{fence} {text} {fence}"),
        false => format!("{fence}{text}{fence}"),
    }
}

/// `text` as a fenced block of lines ([`printable_lines`]) of `language`: its fence one backtick longer than any run
/// in it, and three at least.
pub fn fenced(language: &str, text: &str) -> String {
    let text = String::from(printable_lines(text));
    let longest = text.split(|c| c != '`').map(str::len).max().unwrap_or(0);
    let fence = "`".repeat((longest + 1).max(3));
    format!("{fence}{language}\n{text}\n{fence}")
}

/// `text`, a name or a value quoted inside a hover's line, as markdown that shows it as written: on one line
/// ([`printable`]), each character markdown reads as markup outside a code span backslash-escaped (a backtick
/// included), and a block marker at its start (`#`, `-`, `+`, `>`, `=`, `1.`) escaped, so it opens no span, emphasis,
/// link, raw HTML or block.
pub fn text(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 8);
    escaped_line(&String::from(printable(text)), true, &mut out);
    out
}

/// `text`, a guest's or an author's prose (a description, a statement), as markdown that renders as written but cannot
/// reach outside itself: its lines kept ([`printable_lines`]); on each line a code span closed on that line copied
/// as written, a backtick run left open escaped, every other character markdown reads as markup outside a code span
/// (`\`, `*`, `_`, `[`, `]`, `<`, `>`, `&`, `|`, `~`) escaped, and a block marker at the line's start escaped, so no
/// emphasis, link, raw HTML, table, heading, list or fence it writes pairs with the hover around it.
pub fn prose(text: &str) -> String {
    let text = String::from(printable_lines(text));
    let mut out = String::with_capacity(text.len() + 8);
    for (i, line) in text.split('\n').enumerate() {
        if i > 0 {
            out.push('\n');
        }
        escaped_line(line, false, &mut out);
    }
    out
}

/// The characters [`text`] and [`prose`] escape wherever they are, outside a code span: what opens emphasis, a
/// strikethrough, a link, raw HTML, an entity or a table cell, and the escape itself. A `_` inside a word opens no
/// emphasis, and is left as written ([`escaped_line`]).
const MARKUP: &[char] = &['\\', '*', '_', '[', ']', '<', '&', '|', '~'];

/// Where `line` (its indent removed) opens a block, the byte to escape: a heading (`#`), a quote (`>`), a list item
/// (`-`, `+`, `1.`, `1)` before a space or the end), a rule or an underline (a line of `-` or `=` alone).
fn block_marker(line: &str) -> Option<usize> {
    let spaced = |at: usize| line[at..].is_empty() || line[at..].starts_with([' ', '\t']);
    let digits = line.chars().take_while(char::is_ascii_digit).count();
    let only = |c: char| line.chars().all(|x| x == c || x == ' ');
    match line.chars().next()? {
        '#' | '>' => Some(0),
        '-' | '+' if spaced(1) || only('-') => Some(0),
        '=' if only('=') => Some(0),
        c if c.is_ascii_digit()
            && digits <= 9
            && line[digits..].starts_with(['.', ')'])
            && spaced(digits + 1) =>
        {
            Some(digits)
        }
        _ => None,
    }
}

/// One line: a block marker at its start escaped ([`block_marker`]); then, unless `every_backtick`, a code span closed
/// on the line copied as written; every other backtick and every [`MARKUP`] character escaped, but a `_` between two
/// letters or digits.
fn escaped_line(line: &str, every_backtick: bool, out: &mut String) {
    let indent = line.len() - line.trim_start_matches(' ').len();
    out.push_str(&line[..indent]);
    let rest = &line[indent..];
    let marker = block_marker(rest);
    let bytes = rest.as_bytes();
    let run_at = |from: usize| bytes[from..].iter().take_while(|b| **b == b'`').count();
    let mut i = 0;
    while i < rest.len() {
        if marker == Some(i) {
            out.push('\\');
            let c = rest[i..].chars().next().unwrap_or(' ');
            out.push(c);
            i += c.len_utf8();
            continue;
        }
        let c = rest[i..].chars().next().unwrap_or(' ');
        if c == '`' {
            let n = run_at(i);
            let close = (!every_backtick)
                .then(|| {
                    let mut j = i + n;
                    while j < rest.len() {
                        if bytes[j] == b'`' {
                            let m = run_at(j);
                            if m == n {
                                return Some(j + m);
                            }
                            j += m;
                        } else {
                            j += 1;
                        }
                    }
                    None
                })
                .flatten();
            match close {
                Some(end) => {
                    out.push_str(&rest[i..end]);
                    i = end;
                }
                None => {
                    for _ in 0..n {
                        out.push_str("\\`");
                    }
                    i += n;
                }
            }
            continue;
        }
        let intraword = c == '_'
            && rest[..i]
                .chars()
                .next_back()
                .is_some_and(char::is_alphanumeric)
            && rest[i + 1..]
                .chars()
                .next()
                .is_some_and(char::is_alphanumeric);
        if MARKUP.contains(&c) && !intraword {
            out.push('\\');
        }
        out.push(c);
        i += c.len_utf8();
    }
}

/// `href`, a link a guest declared (its code's docs), as a markdown link destination, on one line ([`printable`]):
/// as written when it holds no space, parenthesis or angle bracket, else in angle brackets with each `<`, `>` and
/// space percent-encoded, so no character of it ends the link.
pub fn link_target(href: &str) -> String {
    let href = String::from(printable(href));
    if !href.contains([' ', '(', ')', '<', '>']) {
        return href;
    }
    let encoded = href
        .replace('<', "%3C")
        .replace('>', "%3E")
        .replace(' ', "%20");
    format!("<{encoded}>")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_code_span_holds_whatever_its_text_holds() {
        assert_eq!(code("plain"), "`plain`");
        assert_eq!(code("a`b"), "``a`b``");
        assert_eq!(code("`a``"), "``` `a`` ```");
        assert_eq!(code(" x"), "`  x `");
        assert_eq!(code(""), "`  `");
        assert_eq!(code("a\nb\u{202e}\u{1b}"), "`a\\nb\\u{202e}\\u{1b}`");
    }

    #[test]
    fn a_fence_is_longer_than_any_run_in_its_block() {
        assert_eq!(fenced("text", "a\nb"), "```text\na\nb\n```");
        assert_eq!(fenced("text", "```\nx"), "````text\n```\nx\n````");
    }

    #[test]
    fn text_shows_as_written_and_opens_nothing() {
        assert_eq!(text("plain words."), "plain words.");
        assert_eq!(
            text("*a* _b_ [l](u) <i> & | ~ \\ `c`"),
            "\\*a\\* \\_b\\_ \\[l\\](u) \\<i> \\& \\| \\~ \\\\ \\`c\\`"
        );
        assert_eq!(text("# h"), "\\# h");
        assert_eq!(text("1. x"), "1\\. x");
        assert_eq!(text("- x"), "\\- x");
        assert_eq!(text("---"), "\\---");
        // What opens no block or span is as written.
        assert_eq!(text("1.5e3 -> x_y -1"), "1.5e3 -> x_y -1");
        assert_eq!(text("_x_ a_"), "\\_x\\_ a\\_");
        // An escape is shown as written: its backslash escaped.
        assert_eq!(text("a\nb"), "a\\\\nb");
    }

    #[test]
    fn prose_keeps_its_lines_and_closed_code_spans() {
        assert_eq!(
            prose("Use `verify` here.\n- not a list\nopen ` tick *x*"),
            "Use `verify` here.\n\\- not a list\nopen \\` tick \\*x\\*"
        );
        assert_eq!(prose("a\u{202e}\u{9b}"), "a\\\\u{202e}\\\\u{9b}");
    }

    #[test]
    fn every_shown_text_is_held_and_nothing_else() {
        let held = CompletionResponse::Array(vec![tower_lsp::lsp_types::CompletionItem {
            label: "a\u{202e}\nb".into(),
            detail: Some("\u{1b}[31m".into()),
            insert_text: Some("x\ny".into()),
            data: Some(serde_json::json!({"name": "\u{202e}"})),
            ..Default::default()
        }])
        .held();
        let CompletionResponse::Array(items) = held else {
            panic!("{held:?}")
        };
        let held = &items[0];
        assert_eq!(held.label, "a\\u{202e}\\nb");
        assert_eq!(held.detail.as_deref(), Some("\\u{1b}[31m"));
        assert_eq!(held.insert_text.as_deref(), Some("x\ny"));
        assert_eq!(held.data, Some(serde_json::json!({"name": "\u{202e}"})));
        assert_eq!(held_lines("a\nb\u{9b}"), "a\nb\\u{9b}");
    }

    #[test]
    fn a_link_target_cannot_end_its_link() {
        assert_eq!(
            link_target("https://d.example/a b>(c)"),
            "<https://d.example/a%20b%3E(c)>"
        );
        assert_eq!(
            link_target("https://d.example/c#e1"),
            "https://d.example/c#e1"
        );
    }
}
