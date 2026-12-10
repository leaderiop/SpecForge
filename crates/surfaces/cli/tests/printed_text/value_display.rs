//! A `serde_json::Value` written by its `Display` (`v.to_string()`, `{v}`, a `{}` given `v`): serde's own text, which
//! leaves C1 and the bidirectional controls raw, whichever door then writes it. The rule [`value_display`] checks for
//! [`super::violations`], and its self-test.

use super::call_args;
use super::lexed::Lexed;

/// The macros that format their arguments into text.
const FORMATS: &[&str] = &[
    "format!(",
    "format_args!(",
    "write!(",
    "writeln!(",
    "outln!(",
    "errln!(",
    "out!(",
    "err!(",
    "panic!(",
];

/// Whether `c` may stand in an identifier.
fn ident_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// Where the block whose `{` is the innermost one still open at `at` closes (its `}`), or the end of `code`.
fn block_end(code: &str, at: usize) -> usize {
    let mut depth = 0i64;
    for (i, c) in code[at..].char_indices() {
        depth += match c {
            '{' => 1,
            '}' => -1,
            _ => 0,
        };
        if depth < 0 {
            return at + i;
        }
    }
    code.len()
}

/// Where the innermost `open` still unclosed at `at` stands, `close` closing it.
fn open_before(code: &str, at: usize, open: char, close: char) -> Option<usize> {
    let mut depth = 0i64;
    for (i, c) in code[..at].char_indices().rev() {
        if c == close {
            depth += 1;
        } else if c == open {
            if depth == 0 {
                return Some(i);
            }
            depth -= 1;
        }
    }
    None
}

/// Each name the CLI file binds to a `serde_json::Value`, with the part of `code` it is bound in: a binding typed
/// `Value` (`v: &Value`, `v: serde_json::Value`, `mut v: Value`), a function's parameter in its function's body and any
/// other to the end of its block; and the catch-all arm of a match whose arms test `Value::` (`other =>`,
/// `Some(other) =>`), to the end of the match.
fn value_bindings(code: &str) -> Vec<(String, usize, usize)> {
    let mut found = Vec::new();
    for (at, _) in code.match_indices("Value") {
        let before = code[..at].chars().next_back();
        let after = &code[at + "Value".len()..];
        if before.is_some_and(ident_char)
            || after.starts_with(|c: char| ident_char(c))
            || after.trim_start().starts_with("::")
        {
            continue;
        }
        let mut head = code[..at]
            .strip_suffix("serde_json::")
            .unwrap_or(&code[..at])
            .trim_end();
        if let Some(rest) = head.strip_suffix("mut")
            && !rest.ends_with(ident_char)
        {
            head = rest.trim_end();
        }
        head = head.strip_suffix('&').unwrap_or(head).trim_end();
        let Some(head) = head.strip_suffix(':').filter(|h| !h.ends_with(':')) else {
            continue;
        };
        let head = head.trim_end();
        let name: String = {
            let mut name: Vec<char> = head.chars().rev().take_while(|c| ident_char(*c)).collect();
            name.reverse();
            name.into_iter().collect()
        };
        if name.is_empty() || name.starts_with(|c: char| c.is_ascii_digit()) {
            continue;
        }
        // A function's parameter: the innermost open `(` follows `fn name` (its generics too).
        let parameter = open_before(code, at, '(', ')').filter(|&open| {
            let signature = &code[..open];
            let item = signature
                .rfind(['{', '}', ';'])
                .map_or(signature, |n| &signature[n + 1..]);
            item.split_whitespace().any(|word| word == "fn")
        });
        let (from, end) = match parameter {
            Some(_) => match code[at..].find('{') {
                Some(body) => (at + body + 1, block_end(code, at + body + 1)),
                None => continue,
            },
            None => (at, block_end(code, at)),
        };
        found.push((name, from, end));
    }
    for (at, _) in code.match_indices("=>") {
        let line = code[..at].rfind('\n').map_or(0, |n| n + 1);
        let pattern = code[line..at].trim();
        let pattern = pattern
            .strip_prefix("Some(")
            .and_then(|p| p.strip_suffix(')'))
            .unwrap_or(pattern)
            .trim();
        if pattern.is_empty()
            || pattern == "_"
            || !pattern.chars().all(ident_char)
            || !pattern.starts_with(|c: char| c.is_ascii_lowercase() || c == '_')
        {
            continue;
        }
        let Some(open) = open_before(code, at, '{', '}') else {
            continue;
        };
        if code[open..at].contains("Value::") {
            found.push((pattern.to_string(), at, block_end(code, open + 1)));
        }
    }
    found
}

/// Each place the CLI file writes a `serde_json::Value` by its `Display` (`v.to_string()`, `{v}` or a `{}` given `v`):
/// serde's own text, which leaves C1 and the bidirectional controls raw, whichever door then writes it.
pub(super) fn value_display(name: &str, source: &str, lexed: &Lexed, code: &str) -> Vec<String> {
    let line_of = |at: usize| code[..at].matches('\n').count() + 1;
    let mut found = Vec::new();
    for (ident, from, to) in value_bindings(code) {
        // A `let` of the same name shadows the binding: in the binding's own block its scope ends there, in an inner
        // block only until that block closes.
        let depth = |at: usize| {
            code[from..at].chars().fold(0i64, |depth, c| match c {
                '{' => depth + 1,
                '}' => depth - 1,
                _ => depth,
            })
        };
        let mut shadowed = to;
        let mut hidden: Vec<(usize, usize)> = Vec::new();
        for shadow in [format!("let {ident}"), format!("let mut {ident}")] {
            for (at, _) in code[from..to].match_indices(shadow.as_str()) {
                let at = from + at;
                if code[at + shadow.len()..]
                    .chars()
                    .next()
                    .is_some_and(ident_char)
                    || code[..at].chars().next_back().is_some_and(ident_char)
                {
                    continue;
                }
                match depth(at) {
                    0 => shadowed = shadowed.min(at),
                    _ => hidden.push((at, block_end(code, at))),
                }
            }
        }
        let scope = &code[from..shadowed];
        let shown = |at: usize| {
            !hidden
                .iter()
                .any(|&(start, end)| (start..end).contains(&(from + at)))
        };
        let call = format!("{ident}.to_string()");
        for (at, _) in scope.match_indices(&call) {
            if !shown(at)
                || scope[..at]
                    .chars()
                    .next_back()
                    .is_some_and(|c| ident_char(c) || c == '.')
            {
                continue;
            }
            found.push(format!(
                "{name}:{}: a `serde_json::Value` written by its `Display` (`{call}`): write it with the safe serializer",
                line_of(from + at)
            ));
        }
        for macro_call in FORMATS {
            for (at, _) in scope.match_indices(macro_call) {
                if !shown(at) || scope[..at].chars().next_back().is_some_and(ident_char) {
                    continue;
                }
                let open = from + at + macro_call.len();
                let args = call_args(code, open);
                let Some(literal) = lexed
                    .literal_after(open)
                    .filter(|l| l.start < open + args.len())
                else {
                    continue;
                };
                let text = &source[literal.start..literal.end];
                let inline =
                    text.contains(&format!("{{{ident}}}")) || text.contains(&format!("{{{ident}:"));
                let positional = args.split(',').any(
                    |arg| matches!(arg.trim().trim_start_matches(['&', '*']), a if a == ident),
                );
                if inline || positional {
                    found.push(format!(
                        "{name}:{}: a `serde_json::Value` written by its `Display` (`{ident}` in `{}..)`): write it \
                         with the safe serializer",
                        line_of(from + at),
                        macro_call.trim_end_matches('(')
                    ));
                }
            }
        }
    }
    found.sort();
    found.dedup();
    found
}

#[specforge_test_macros::test(requirement = "FEATURE-017")]
fn the_scan_finds_a_json_value_written_by_its_display() {
    // A `serde_json::Value` written by its `Display` (serde's text, C1 and bidi raw): a match's catch-all arm after a
    // `Value::` arm (`to_string`, a `{}` given it, `{other}`), a binding typed `Value` (a parameter, a `let`), then
    // what is no `Value`: the same names in another function, a name a `let` shadows, and a value the safe
    // serializer writes. A `let` of the name in an inner block shadows it only in that block: after it, the
    // parameter is written.
    let planted = r##"
fn picked(value: &Value) -> Option<String> {
    match value {
        Value::Null => None,
        Value::String(s) => Some(s.clone()),
        other => Some(other.to_string()),
    }
}

fn cell(item: &serde_json::Value, t: &Terminal) -> String {
    match item.get("k") {
        None | Some(Value::Null) => String::new(),
        Some(other) => format!("{}", other),
    }
}

fn line(t: &Terminal, key: &str, document: &serde_json::Value) {
    outln!(t, "{key}: {document}");
    let mut held: Value = Value::Null;
    err!(t, "{:?} {}", key, held);
}

fn safe(t: &Terminal, value: &Value) {
    let text = specforge_common::remedy::json_document(value, false).unwrap();
    outln!(t, "{text}");
}

fn no_value(value: &str, other: &str) -> String {
    format!("{other}{}", value.to_string())
}

fn shadowed(item: &Value) -> String {
    let item = item.get("id").map_or(String::new(), |id| format!("{id:?}"));
    format!("{item}")
}

fn inner(t: &Terminal, v: &Value) {
    if x { let v = 1; }
    outln!(t, "{v}");
}
"##;
    let mut found = super::violations("planted.rs", planted);
    found.sort();
    let mut expected = [
        "planted.rs:6: a `serde_json::Value` written by its `Display` (`other.to_string()`): write it with the safe \
         serializer",
        "planted.rs:13: a `serde_json::Value` written by its `Display` (`other` in `format!..)`): write it with the \
         safe serializer",
        "planted.rs:18: a `serde_json::Value` written by its `Display` (`document` in `outln!..)`): write it with \
         the safe serializer",
        "planted.rs:20: a `serde_json::Value` written by its `Display` (`held` in `err!..)`): write it with the safe \
         serializer",
        "planted.rs:39: a `serde_json::Value` written by its `Display` (`v` in `outln!..)`): write it with the safe \
         serializer",
    ];
    expected.sort();
    assert_eq!(found, expected);
}
