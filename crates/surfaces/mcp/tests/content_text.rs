//! The text an MCP reply hands a client to show (a tool's `content[].text`, a resource's `contents[].text`, a prompt
//! message's text) holds no raw C1 or bidirectional character once the client decodes the JSON-RPC line: a JSON value
//! is written by the safe serializer (`remedy::json_document`), never by its `Display` or serde's own text, and every
//! such text member passes the crate's door (`json_text` for a value made for a model, `ModelText::written` for a
//! text by what made it: a document made for a model where its values were made, or prose, D-28(1)). The guard reads
//! `crates/surfaces/mcp/src` as code (comments, the inside of literals and every `#[cfg(test)]` item blanked); its
//! self-test plants each rule's case.

use std::path::{Path, PathBuf};

/// The macros that format their arguments into text.
const FORMATS: &[&str] = &["format!(", "format_args!(", "write!(", "writeln!("];

/// serde's own JSON text: it leaves C1 and the bidirectional controls raw.
const SERDE_TEXT: &[&str] = &[
    "serde_json::to_string",
    "serde_json::to_vec",
    "serde_json::to_writer",
    "to_string_pretty(",
];

/// The door a text member of a reply that is a value is written through; a text is written by
/// `ModelText::written` (a member that is a `.written()` call).
const DOORS: &[&str] = &["json_text("];

fn ident(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_'
}

/// `source` as code: each comment and the inside of each string or character literal blanked (a space for each byte,
/// line breaks kept, so offsets hold), then each item under `#[cfg(test)]` blanked.
fn code_of(source: &str) -> String {
    let b = source.as_bytes();
    let mut out = b.to_vec();
    let blank = |out: &mut Vec<u8>, from: usize, to: usize| {
        for byte in &mut out[from..to.min(b.len())] {
            if *byte != b'\n' {
                *byte = b' ';
            }
        }
    };
    let mut i = 0;
    while i < b.len() {
        let before = |n: usize| i >= n && ident(b[i - n]);
        match b[i] {
            b'/' if b.get(i + 1) == Some(&b'/') => {
                let end = source[i..].find('\n').map_or(b.len(), |n| i + n);
                blank(&mut out, i, end);
                i = end;
            }
            b'/' if b.get(i + 1) == Some(&b'*') => {
                let (mut depth, mut j) = (0usize, i);
                while j < b.len() {
                    if b[j..].starts_with(b"/*") {
                        depth += 1;
                        j += 2;
                    } else if b[j..].starts_with(b"*/") {
                        depth -= 1;
                        j += 2;
                        if depth == 0 {
                            break;
                        }
                    } else {
                        j += 1;
                    }
                }
                blank(&mut out, i, j);
                i = j;
            }
            b'r' if (!before(1) || (b[i - 1] == b'b' && !before(2)))
                && b[i + 1..]
                    .iter()
                    .position(|&c| c != b'#')
                    .map(|n| b[i + 1 + n])
                    == Some(b'"') =>
            {
                let hashes = b[i + 1..].iter().take_while(|&&c| c == b'#').count();
                let open = i + 1 + hashes + 1;
                let close = format!("\"{}", "#".repeat(hashes));
                let end = source[open..].find(&close).map_or(b.len(), |n| open + n);
                blank(&mut out, open, end);
                i = end + close.len();
            }
            b'"' => {
                let mut j = i + 1;
                while j < b.len() && b[j] != b'"' {
                    j += if b[j] == b'\\' { 2 } else { 1 };
                }
                blank(&mut out, i + 1, j);
                i = j + 1;
            }
            b'\'' => {
                let next = source[i + 1..].chars().next().map_or(0, char::len_utf8);
                if b.get(i + 1) == Some(&b'\\') {
                    let end = source[i + 2..].find('\'').map_or(b.len(), |n| i + 2 + n);
                    blank(&mut out, i + 1, end);
                    i = end + 1;
                } else if b.get(i + 1 + next) == Some(&b'\'') {
                    blank(&mut out, i + 1, i + 1 + next);
                    i += 2 + next;
                } else {
                    i += 1;
                }
            }
            _ => i += 1,
        }
    }
    let mut code =
        String::from_utf8(out).expect("blanking keeps UTF-8: whole characters become spaces");
    while let Some(at) = code.find("#[cfg(test)]") {
        let mut depth = 0i64;
        let mut end = code.len();
        for (j, c) in code[at + "#[cfg(test)]".len()..].char_indices() {
            let j = at + "#[cfg(test)]".len() + j;
            match c {
                '{' => depth += 1,
                '}' => {
                    depth -= 1;
                    if depth == 0 {
                        end = j + 1;
                        break;
                    }
                }
                ';' if depth == 0 => {
                    end = j + 1;
                    break;
                }
                _ => {}
            }
        }
        let blanked: String = code[at..end]
            .chars()
            .map(|c| if c == '\n' { '\n' } else { ' ' })
            .collect();
        code.replace_range(at..end, &blanked);
    }
    code
}

/// The text of the arguments of the call whose `(` is just before `open`, up to its `)`.
fn call_args(code: &str, open: usize) -> &str {
    let mut depth = 0i64;
    for (i, c) in code[open..].char_indices() {
        match c {
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' if depth == 0 => return &code[open..open + i],
            ')' | ']' | '}' => depth -= 1,
            _ => {}
        }
    }
    &code[open..]
}

/// Each name `code` binds to a `serde_json::Value`: typed (`v: &Value`, `v: serde_json::Value`, `mut v: Value`) or a
/// payload's (`Json(v)`).
fn value_names(code: &str) -> Vec<String> {
    let mut names = Vec::new();
    let name_before = |head: &str| -> Option<String> {
        let name: String = {
            let mut name: Vec<char> = head
                .chars()
                .rev()
                .take_while(|&c| ident(c as u8) && c.is_ascii())
                .collect();
            name.reverse();
            name.into_iter().collect()
        };
        (!name.is_empty() && name.starts_with(|c: char| c.is_ascii_lowercase() || c == '_'))
            .then_some(name)
    };
    for (at, _) in code.match_indices("Value") {
        let after = &code[at + "Value".len()..];
        if (at > 0 && ident(code.as_bytes()[at - 1]))
            || after.starts_with(|c: char| ident(c as u8))
            || after.starts_with("::")
        {
            continue;
        }
        let mut head = code[..at]
            .strip_suffix("serde_json::")
            .unwrap_or(&code[..at])
            .trim_end();
        head = head.strip_suffix("mut").map_or(head, str::trim_end);
        head = head.strip_suffix('&').map_or(head, str::trim_end);
        if let Some(head) = head.strip_suffix(':').filter(|h| !h.ends_with(':')) {
            names.extend(name_before(head.trim_end()));
        }
    }
    for (at, _) in code.match_indices("Json(") {
        if at > 0 && ident(code.as_bytes()[at - 1]) {
            continue;
        }
        let inner = call_args(code, at + "Json(".len()).trim();
        if inner.bytes().all(ident) {
            names.extend(name_before(inner));
        }
    }
    names.sort();
    names.dedup();
    names
}

/// The place `name` (a file of the crate) builds a reply's text from serde's own text or a `Value`'s `Display`, or
/// writes a reply's text member past the door.
fn violations(name: &str, source: &str) -> Vec<String> {
    let code = code_of(source);
    let line_of = |at: usize| code[..at].matches('\n').count() + 1;
    let mut found = Vec::new();
    for text in SERDE_TEXT {
        for (at, _) in code.match_indices(text) {
            found.push(format!(
                "{name}:{}: serde's own JSON text (`{text}`): write it with `json_text`",
                line_of(at)
            ));
        }
    }
    for value in value_names(&code) {
        let call = format!("{value}.to_string()");
        for (at, _) in code.match_indices(&call) {
            if at > 0 && (ident(code.as_bytes()[at - 1]) || code.as_bytes()[at - 1] == b'.') {
                continue;
            }
            found.push(format!(
                "{name}:{}: a `Value` written by its `Display` (`{call}`)",
                line_of(at)
            ));
        }
        for macro_call in FORMATS {
            for (at, _) in code.match_indices(macro_call) {
                if at > 0 && ident(code.as_bytes()[at - 1]) {
                    continue;
                }
                let open = at + macro_call.len();
                let args = call_args(&code, open);
                let written = &source[open..open + args.len()];
                let inline = written.contains(&format!("{{{value}}}"))
                    || written.contains(&format!("{{{value}:"));
                let positional = args
                    .split(',')
                    .skip(1)
                    .any(|arg| arg.trim().trim_start_matches(['&', '*']) == value);
                if inline || positional {
                    found.push(format!(
                        "{name}:{}: a `Value` written by its `Display` (`{value}` in `{}..)`)",
                        line_of(at),
                        macro_call.trim_end_matches('(')
                    ));
                }
            }
        }
    }
    for (at, _) in source.match_indices("\"text\":") {
        if code.as_bytes()[at] != b'"' || code.as_bytes()[at + 1] != b' ' {
            continue;
        }
        let member = code[at + "\"text\":".len()..].trim_start();
        let member = member.strip_prefix("crate::").unwrap_or(member);
        let expression = member
            .split([',', '}'])
            .next()
            .unwrap_or_default()
            .trim_end();
        if !DOORS.iter().any(|door| member.starts_with(door)) && !expression.ends_with(".written()")
        {
            found.push(format!(
                "{name}:{}: a reply's text member not through `json_text` or `ModelText::written`",
                line_of(at)
            ));
        }
    }
    found.sort();
    found
}

fn sources(dir: &Path, found: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            if path.file_name().is_some_and(|n| n != "tests") {
                sources(&path, found);
            }
        } else if path.extension().is_some_and(|e| e == "rs")
            && path.file_name().is_some_and(|n| n != "tests.rs")
        {
            found.push(path);
        }
    }
}

#[specforge_test_macros::test(requirement = "FEATURE-072")]
fn no_reply_text_is_a_json_value_s_display_or_past_the_door() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut files = Vec::new();
    sources(&root.join("src"), &mut files);
    files.sort();
    assert!(files.len() > 50, "the crate's sources: {files:?}");
    let mut found = Vec::new();
    for file in &files {
        let name = file.strip_prefix(root).unwrap().display().to_string();
        found.extend(violations(&name, &std::fs::read_to_string(file).unwrap()));
    }
    assert!(found.is_empty(), "{found:#?}");
}

#[specforge_test_macros::test(requirement = "FEATURE-072")]
fn the_scan_finds_each_reply_text_written_past_the_safe_serializer() {
    // serde's text, a payload's and a typed `Value`'s `Display`, and a text member past the door; then what is none:
    // the same words in a comment, a string and a `#[cfg(test)]` item, a `&str` named like no `Value`, and the doors.
    let planted = r##"
fn content(payload: &Payload) -> Vec<Value> {
    match payload {
        Payload::Json(value) => vec![json!({ "type": "text", "text": value.to_string() })],
        Payload::Text(blocks) => blocks.iter().map(|text| json!({ "type": "text", "text": text })).collect(),
    }
}

fn read(rows: &[Row], schema: &serde_json::Value) -> String {
    let text = serde_json::to_string(&rows).unwrap();
    format!("{text} {}", schema)
}

fn safe(value: &Value, word: &str) -> Value {
    // serde_json::to_string(value) and value.to_string() in a comment
    let _ = "serde_json::to_string(value) \"text\": value.to_string()";
    let _ = word.to_string();
    json!({ "text": json_text(value), "more": [{ "text": word.written() }] })
}

#[cfg(test)]
mod tests {
    fn reply(value: &Value) -> String {
        serde_json::to_string(value).unwrap() + &value.to_string()
    }
}
"##;
    // In the order the scan sorts its findings: as text.
    let expected = [
        "planted.rs:10: serde's own JSON text (`serde_json::to_string`): write it with `json_text`",
        "planted.rs:11: a `Value` written by its `Display` (`schema` in `format!..)`)",
        "planted.rs:4: a `Value` written by its `Display` (`value.to_string()`)",
        "planted.rs:4: a reply's text member not through `json_text` or `ModelText::written`",
        "planted.rs:5: a reply's text member not through `json_text` or `ModelText::written`",
    ];
    assert_eq!(violations("planted.rs", planted), expected);
}
