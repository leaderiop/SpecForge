//! The VS Code client hands a person text through one door, `shown` (`integrations/vscode/src/display.ts`): each C0
//! control but a tab, DEL, each C1 control and each bidirectional control or line separator written as its visible
//! escape, as `remedy::printable` writes it. The views `specforge/graph` and `specforge/entity` answer data, ids and
//! paths the client navigates by and sends back raw, and beside them each node's and edge's `display` members, which
//! the server masked and escaped (D-27(4)): the client shows only those, so a sink's text that reads a view's data
//! member ([`DATA`]: `.id`, `.title`, `.label`, …) and not a display member (`.display.id`, `.shown.title`,
//! `.shownLabel`) is not through the door either, nor are the lines handed to the webview's `showTooltip`. The guard
//! reads the client's sources (the graph webview's script among them, `graph-script.ts`, which the panel's page runs
//! with the same `shown`) as code, comments and the inside of literals blanked, and fails on each display sink whose
//! text is not a literal, `shown(…)` or `….map(shown).join(<literal>)`: an assigned or appended (`+=`) member, a
//! tree item, a notification, a quick pick's or an input box's items and options wherever their object is built, the
//! status bar, an output channel and the webview's text; and on a sink function that is aliased or passed rather than
//! called, whose text it cannot read. Its self-test plants each sink.
//!
//! The door's escapes are the host's: `display-table.json` (`integrations/vscode/test/fixtures`) holds what
//! `remedy::printable` writes for each character it changes; `display_table.rs` proves the host against it, and the
//! client's `node:test` proves `shown` against the same file.

mod caught;

use std::path::{Path, PathBuf};

/// Members whose assigned text a person reads: a tree item's, a quick pick's, the status bar's, an element's.
const ASSIGNED: &[&str] = &[
    "textContent",
    "innerText",
    "title",
    "label",
    "description",
    "tooltip",
    "detail",
    "text",
    "placeholder",
];

/// The data members of a view's node or edge: what the client navigates and matches by, never what it shows. A read of
/// one in a display sink's text is a read of data; its display member is read under `display` or `shown`.
const DATA: &[&str] = &["id", "kind", "title", "label", "source", "target", "fields"];

/// What a display member is read under: `node.display.id`, `n.shown.title`.
const DISPLAY: &[&str] = &["display", "shown"];

/// The calls whose argument (by index) is the lines a person reads, which the call itself puts through the door: the
/// webview's tooltip.
const LINE_SINKS: &[(&str, usize)] = &[("showTooltip(", 2)];

/// Members whose assigned text is markup: only a literal may be written there.
const MARKUP: &[&str] = &["innerHTML", "outerHTML"];

/// Calls whose arguments a person reads, and which of them: `None` for every one.
const CALLS: &[(&str, Option<usize>)] = &[
    ("new vscode.TreeItem(", Some(0)),
    ("showInformationMessage(", None),
    ("showWarningMessage(", None),
    ("showErrorMessage(", None),
    ("createTextNode(", Some(0)),
    ("appendLine(", Some(0)),
    (".append(", Some(0)),
    ("insertAdjacentHTML(", Some(usize::MAX)),
    ("setStatusBarMessage(", Some(0)),
];

/// The functions a person reads the text of: each must be called by its name, so the guard reads what it is given.
const SINK_FUNCTIONS: &[&str] = &[
    "showInformationMessage",
    "showWarningMessage",
    "showErrorMessage",
    "showQuickPick",
    "createQuickPick",
    "showInputBox",
    "createTextNode",
    "appendLine",
    "insertAdjacentHTML",
    "setStatusBarMessage",
];

/// The pickers whose first argument is the items a person picks from.
const PICKERS: &[&str] = &["showQuickPick("];

/// The members of an object a person reads where the extension hands it over (a quick pick's item, an input box's
/// options, a tree item's or a progress's): read in every object a file that talks to `vscode` builds, before the
/// call or in it.
const MEMBERS: &[&str] = &[
    "label",
    "description",
    "detail",
    "tooltip",
    "placeholder",
    "placeHolder",
    "prompt",
    "title",
];

/// Where the graph webview's script starts and ends in its template.
const SCRIPT_OPEN: &str = "<script nonce=\"${nonce}\">";
const SCRIPT_CLOSE: &str = "</script>";

/// How the webview's script gets the extension's own `shown`: its source, written into the page.
const SCRIPT_SHOWN: &str = "${shown.toString()}";

fn ident(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'$'
}

/// Blank `out[from..to]` but its line breaks.
fn blank(out: &mut [u8], from: usize, to: usize) {
    let to = to.min(out.len());
    for byte in &mut out[from..to] {
        if *byte != b'\n' {
            *byte = b' ';
        }
    }
}

/// Lex `b` from `i` as TypeScript or JavaScript, blanking in `out` each comment, the text of each string, template
/// (its `${…}` code kept) and regular expression; up to the `}` that closes an enclosing `${` when `nested`.
fn lex(b: &[u8], mut i: usize, out: &mut [u8], nested: bool) -> usize {
    let mut depth = 0usize;
    let mut last = 0u8;
    while i < b.len() {
        let c = b[i];
        if c == b'/' && b.get(i + 1) == Some(&b'/') {
            let end = b[i..]
                .iter()
                .position(|&c| c == b'\n')
                .map_or(b.len(), |n| i + n);
            blank(out, i, end);
            i = end;
            continue;
        }
        if c == b'/' && b.get(i + 1) == Some(&b'*') {
            let end = b[i + 2..]
                .windows(2)
                .position(|w| w == b"*/")
                .map_or(b.len(), |n| i + 2 + n + 2);
            blank(out, i, end);
            i = end;
            continue;
        }
        // A `/` starts a regular expression where an operand is due: after an operator, a bracket, `return` or `typeof`.
        let before = b[..i].iter().rposition(|c| !c.is_ascii_whitespace());
        let word = before.map_or(&b[..0], |p| {
            let start = b[..=p]
                .iter()
                .rposition(|&c| !ident(c))
                .map_or(0, |s| s + 1);
            &b[start..=p]
        });
        let after_word = word == b"return" || word == b"typeof";
        if c == b'/' && (after_word || last == 0 || b"(,=:[!&|?{};+-*%<>~^".contains(&last)) {
            let (mut j, mut class) = (i + 1, false);
            while j < b.len() && b[j] != b'\n' {
                match b[j] {
                    b'\\' => j += 1,
                    b'[' => class = true,
                    b']' => class = false,
                    b'/' if !class => break,
                    _ => {}
                }
                j += 1;
            }
            blank(out, i + 1, j);
            i = j + 1;
            while i < b.len() && b[i].is_ascii_alphabetic() {
                i += 1;
            }
            last = b'/';
            continue;
        }
        match c {
            b'\'' | b'"' => {
                let mut j = i + 1;
                while j < b.len() && b[j] != c && b[j] != b'\n' {
                    j += if b[j] == b'\\' { 2 } else { 1 };
                }
                blank(out, i + 1, j);
                i = j + 1;
                last = c;
                continue;
            }
            b'`' => {
                let (mut j, mut from) = (i + 1, i + 1);
                while j < b.len() {
                    if b[j] == b'\\' {
                        j += 2;
                    } else if b[j] == b'`' {
                        break;
                    } else if b[j..].starts_with(b"${") {
                        blank(out, from, j);
                        j = lex(b, j + 2, out, true) + 1;
                        from = j;
                    } else {
                        j += 1;
                    }
                }
                blank(out, from, j);
                i = j + 1;
                last = c;
                continue;
            }
            b'{' => depth += 1,
            b'}' if depth == 0 && nested => return i,
            b'}' => depth = depth.saturating_sub(1),
            _ => {}
        }
        if !c.is_ascii_whitespace() {
            last = c;
        }
        i += 1;
    }
    i
}

/// `source` as code: comments and the text of literals blanked, every offset and line kept.
fn code_of(source: &str) -> String {
    let mut out = source.as_bytes().to_vec();
    lex(source.as_bytes(), 0, &mut out, false);
    String::from_utf8(out).expect("whole characters are blanked")
}

/// The expression of `code` from `start` to its end: a `;`, a closer of what encloses it, or, in a list, a `,`.
fn expression(code: &str, start: usize, in_list: bool) -> &str {
    let mut depth = 0i64;
    for (i, c) in code[start..].char_indices() {
        match c {
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' if depth == 0 => return &code[start..start + i],
            ')' | ']' | '}' => depth -= 1,
            ';' if depth == 0 => return &code[start..start + i],
            ',' if depth == 0 && in_list => return &code[start..start + i],
            _ => {}
        }
    }
    &code[start..]
}

/// The arguments of the call whose `(` ends just before `open`, each with its offset.
fn arguments(code: &str, open: usize) -> Vec<(usize, &str)> {
    let mut found = Vec::new();
    let mut at = open;
    loop {
        let argument = expression(code, at, true);
        if !argument.trim().is_empty() {
            found.push((at, argument));
        }
        at += argument.len();
        if code[at..].starts_with(',') {
            at += 1;
        } else {
            return found;
        }
    }
}

/// Whether `expression` (as code) is a literal with no interpolation.
fn literal(expression: &str) -> bool {
    let e = expression.trim();
    let quote = e.chars().next();
    quote.is_some_and(|q| matches!(q, '\'' | '"' | '`'))
        && e.len() >= 2
        && e.ends_with(quote.unwrap())
        && e[1..e.len() - 1].trim().is_empty()
}

/// Whether `expression` (as code) reads a view's data member ([`DATA`]) other than under a display member
/// ([`DISPLAY`]): `node.id`, `${e.label}`, but not `node.display.id` or `n.shown.title`.
fn reads_data(expression: &str) -> bool {
    let bytes = expression.as_bytes();
    DATA.iter().any(|member| {
        let dotted = format!(".{member}");
        expression.match_indices(&dotted).any(|(at, _)| {
            let end = at + dotted.len();
            if bytes.get(end).is_some_and(|&b| ident(b)) {
                return false;
            }
            let start = bytes[..at]
                .iter()
                .rposition(|&b| !ident(b))
                .map_or(0, |p| p + 1);
            !DISPLAY.contains(&&expression[start..at])
        })
    })
}

/// Whether `expression` (as code) is text the door wrote: a literal, `shown(…)` whole, or `….map(shown).join(<literal>)`,
/// none of them reading a view's data member ([`reads_data`]).
fn through_the_door(expression: &str) -> bool {
    !reads_data(expression) && door_form(expression)
}

/// Whether `expression` (as code) has the door's form: a literal, `shown(…)` whole, or `….map(shown).join(<literal>)`.
fn door_form(expression: &str) -> bool {
    let e = expression.trim();
    if literal(e) {
        return true;
    }
    if let Some(rest) = e.strip_prefix("shown(") {
        return expression_len(rest) == rest.len() - 1 && rest.ends_with(')');
    }
    // A chain may break its lines between calls; a literal's text is blank, so it stays a literal without spaces.
    let compact: String = e.chars().filter(|c| !c.is_whitespace()).collect();
    compact
        .strip_suffix(')')
        .and_then(|e| {
            e.rfind(".map(shown).join(")
                .map(|at| literal(&e[at + ".map(shown).join(".len()..]))
        })
        .unwrap_or(false)
}

/// The length of the call arguments `rest` starts with, up to the `)` that closes them.
fn expression_len(rest: &str) -> usize {
    expression(rest, 0, false).len()
}

/// The offset of the bracket that opens the bracket closing at `close`, scanning back over `code`.
fn opener(code: &str, close: usize) -> Option<usize> {
    let mut depth = 0i64;
    for (i, c) in code[..close].char_indices().rev() {
        match c {
            ')' | ']' | '}' => depth += 1,
            '(' | '[' | '{' if depth == 0 => return Some(i),
            '(' | '[' | '{' => depth -= 1,
            _ => {}
        }
    }
    None
}

/// The offset of the bracket that closes the one opened at `open`.
fn closer(code: &str, open: usize) -> Option<usize> {
    let inner = expression(code, open + 1, false);
    let at = open + 1 + inner.len();
    code[at..].starts_with([')', ']', '}']).then_some(at)
}

/// Whether the object literal (or pattern) opened at `open` is a destructuring: assigned to (`{ label } = item`), or
/// a function's parameter (`({ label }) => …`, `function f({ label }) {…}`).
fn destructuring(code: &str, open: usize) -> bool {
    let Some(close) = closer(code, open) else {
        return false;
    };
    let after = code[close + 1..].trim_start();
    if after.starts_with('=') && !after.starts_with("==") && !after.starts_with("=>") {
        return true;
    }
    // A parameter: the brace sits in a parenthesis whose close is followed by `=>`, a body or a return type.
    let before = code[..open].trim_end();
    if !(before.ends_with('(') || before.ends_with(',')) {
        return false;
    }
    let Some(paren) = opener(code, open).filter(|&p| code[p..].starts_with('(')) else {
        return false;
    };
    closer(code, paren).is_some_and(|end| {
        let after = code[end + 1..].trim_start();
        after.starts_with("=>") || after.starts_with('{') || after.starts_with(':')
    })
}

/// The type names a type literal's member may hold (`{ label: string }`): no text of a value.
const TYPES: &[&str] = &[
    "string",
    "number",
    "boolean",
    "unknown",
    "undefined",
    "null",
];

/// Each member of `MEMBERS` an object literal of `code` sets (`label: x`, or `label` alone) whose text is not through
/// the door: where it is built, before the call that hands it over or in it.
fn object_members(code: &str) -> Vec<(usize, &'static str)> {
    let mut found = Vec::new();
    for member in MEMBERS {
        for (at, _) in code.match_indices(member) {
            let bytes = code.as_bytes();
            let end = at + member.len();
            if (at > 0 && (ident(bytes[at - 1]) || bytes[at - 1] == b'.'))
                || bytes.get(end).is_some_and(|&b| ident(b))
            {
                continue;
            }
            let before = code[..at].trim_end();
            if !(before.ends_with('{') || before.ends_with(',')) {
                continue;
            }
            let Some(open) = opener(code, at).filter(|&o| code[o..].starts_with('{')) else {
                continue;
            };
            if destructuring(code, open) {
                continue;
            }
            let after = code[end..].trim_start();
            let value = if let Some(value) = after.strip_prefix(':').filter(|v| !v.starts_with(':'))
            {
                let start = code.len() - value.len();
                expression(code, start, true)
            } else if after.starts_with([',', '}']) {
                // `{ label }`: the value is the variable of that name.
                member
            } else {
                continue;
            };
            let a_type = value
                .split('|')
                .all(|part| TYPES.contains(&part.trim().trim_end_matches("[]")));
            if a_type || through_the_door(value) {
                continue;
            }
            found.push((at, *member));
        }
    }
    found
}

/// The offsets of the items of `items` (an expression of `code` at `at`) whose text is not through the door: an array
/// literal's items that are no object (objects are read where they are built), a `.map` whose callback writes no
/// object and is not the door, or a variable's items where it is declared. An expression the guard cannot read is
/// reported whole.
fn unshown_items(code: &str, at: usize, items: &str, depth: u8) -> Vec<usize> {
    let e = items.trim_start();
    let start = at + (items.len() - e.len());
    if e.starts_with('[') {
        return arguments(code, start + 1)
            .into_iter()
            .filter(|(_, item)| !item.trim_start().starts_with('{') && !through_the_door(item))
            .map(|(item_at, _)| item_at)
            .collect();
    }
    let compact: String = e.chars().filter(|c| !c.is_whitespace()).collect();
    if let Some(map) = compact.find(".map(") {
        let callback = &compact[map + ".map(".len()..];
        let body = callback.split_once("=>").map_or(callback, |(_, body)| body);
        let objects = body.starts_with("({");
        return match objects || callback.starts_with("shown)") || body.starts_with("shown(") {
            true => Vec::new(),
            false => vec![start],
        };
    }
    let name = e.trim_end();
    if depth > 0 && !name.is_empty() && name.bytes().all(ident) {
        for keyword in ["const ", "let ", "var "] {
            let declared = format!("{keyword}{name}");
            for (found, _) in code.match_indices(&declared) {
                let after = code[found + declared.len()..].trim_start();
                let after = after.strip_prefix(':').map_or(after, |typed| {
                    let at = typed.find('=').unwrap_or(typed.len());
                    &typed[at..]
                });
                let Some(value) = after.strip_prefix('=').filter(|v| !v.starts_with('=')) else {
                    continue;
                };
                let value_at = code.len() - value.len();
                let value = expression(code, value_at, false);
                return unshown_items(code, value_at, value, depth - 1);
            }
        }
    }
    vec![start]
}

/// Each display sink of `code` (lexed from `source`, lines counted from `line`) whose text is not through the door;
/// with `api` (a file that talks to `vscode`), the members of every object it builds that `MEMBERS` names too.
fn sinks(name: &str, source: &str, code: &str, line: usize, api: bool) -> Vec<String> {
    let line_of = |at: usize| line + code[..at].matches('\n').count();
    let mut found = Vec::new();
    let mut report = |at: usize, sink: &str| {
        found.push(format!(
            "{name}:{}: {sink} shows text not through `shown`",
            line_of(at)
        ));
    };
    for member in ASSIGNED.iter().chain(MARKUP).chain(&["items"]) {
        let dotted = format!(".{member}");
        for (at, _) in code.match_indices(&dotted) {
            let after = &code[at + dotted.len()..];
            if after.starts_with(|c: char| ident(c as u8)) {
                continue;
            }
            let after = after.trim_start();
            let (operator, value) = match after.strip_prefix("+=") {
                Some(value) => ("+=", value),
                None => match after.strip_prefix('=').filter(|v| !v.starts_with('=')) {
                    Some(value) => ("=", value),
                    None => continue,
                },
            };
            let start = code.len() - value.len();
            let value = expression(code, start, false);
            let safe = if *member == "items" {
                unshown_items(code, start, value, 2).is_empty()
            } else if MARKUP.contains(member) {
                literal(value)
            } else {
                through_the_door(value)
            };
            if !safe {
                report(at, &format!("`{dotted} {operator}`"));
            }
        }
    }
    for (call, which) in CALLS {
        for (at, _) in code.match_indices(call) {
            if !call.starts_with(['.', ' '])
                && !call.starts_with("new")
                && at > 0
                && ident(code.as_bytes()[at - 1])
            {
                continue;
            }
            for (index, (_, argument)) in arguments(code, at + call.len()).into_iter().enumerate() {
                let checked = match which {
                    None => true,
                    Some(usize::MAX) => !literal(argument),
                    Some(n) => *n == index,
                };
                if checked && (*which == Some(usize::MAX) || !through_the_door(argument)) {
                    report(at, &format!("`{}…)`", call.trim_start_matches('.')));
                }
            }
        }
    }
    for (call, which) in LINE_SINKS {
        for (at, _) in code.match_indices(call) {
            let lines = arguments(code, at + call.len());
            if lines
                .get(*which)
                .is_some_and(|(_, lines)| reads_data(lines))
            {
                report(at, &format!("`{call}…)` line"));
            }
        }
    }
    for function in SINK_FUNCTIONS {
        for (at, _) in code.match_indices(function) {
            let bytes = code.as_bytes();
            let end = at + function.len();
            if (at > 0 && ident(bytes[at - 1])) || bytes.get(end).is_some_and(|&b| ident(b)) {
                continue;
            }
            if !code[end..].trim_start().starts_with('(') {
                report(at, &format!("`{function}` aliased or passed, not called,"));
            }
        }
    }
    for picker in PICKERS {
        for (at, _) in code.match_indices(picker) {
            let open = at + picker.len();
            if let Some((items_at, items)) = arguments(code, open).into_iter().next() {
                for item_at in unshown_items(code, items_at, items, 2) {
                    report(
                        item_at,
                        &format!("`{}…)` item", picker.trim_end_matches('(')),
                    );
                }
            }
        }
    }
    if api {
        for (at, member) in object_members(code) {
            report(at, &format!("`{{ {member}: … }}`"));
        }
    }
    for (at, _) in code.match_indices("setAttribute(") {
        let args = arguments(code, at + "setAttribute(".len());
        if let [(name_at, attribute), (_, value), ..] = args.as_slice() {
            let written = source[*name_at..*name_at + attribute.len()].trim();
            let shows =
                ["'title'", "\"title\"", "'aria-label'", "\"aria-label\""].contains(&written);
            if shows && !through_the_door(value) {
                report(at, "`setAttribute(title…)`");
            }
        }
    }
    found
}

/// Every display sink of the client file `name` whose text is not through the door: its own code, and the script of a
/// webview its template holds (which must get the door as `${shown.toString()}`).
fn violations(name: &str, source: &str) -> Vec<String> {
    let api = ["from \"vscode\"", "from 'vscode'", "require(\"vscode\")"]
        .iter()
        .any(|import| source.contains(import));
    let code = code_of(source);
    let mut found = sinks(name, source, &code, 1, api);
    found.extend(caught::file_errors(&code).into_iter().map(|at| {
        let line = code[..at].matches('\n').count() + 1;
        format!("{name}:{line}: a file's error shows its text, which names the file's URI: show its `code`")
    }));
    let mut from = 0;
    while let Some(open) = source[from..]
        .find(SCRIPT_OPEN)
        .map(|n| from + n + SCRIPT_OPEN.len())
    {
        let close = source[open..]
            .find(SCRIPT_CLOSE)
            .map_or(source.len(), |n| open + n);
        let script = &source[open..close];
        let line = source[..open].matches('\n').count() + 1;
        found.extend(sinks(name, script, &code_of(script), line, false));
        if !script.contains(SCRIPT_SHOWN) {
            found.push(format!(
                "{name}:{line}: the webview's script does not get `shown` ({SCRIPT_SHOWN})"
            ));
        }
        from = close;
    }
    found.sort();
    found
}

fn client_files(dir: &Path, found: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            client_files(&path, found);
        } else if path.extension().is_some_and(|e| e == "ts" || e == "js") {
            found.push(path);
        } else if path.extension().is_some_and(|e| e == "html") {
            // A page's own script would be a sink this guard does not read yet: none may hold one.
            let page = std::fs::read_to_string(&path).unwrap();
            assert!(
                !page.contains("<script"),
                "{} holds a script: scan it here",
                path.display()
            );
        }
    }
}

#[specforge_test_macros::test(requirement = "FEATURE-028")]
fn every_text_the_client_shows_a_person_goes_through_shown() {
    let client = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../integrations/vscode");
    let mut files = Vec::new();
    client_files(&client.join("src"), &mut files);
    client_files(&client.join("media"), &mut files);
    files.sort();
    let mut found = Vec::new();
    for file in &files {
        let name = file.strip_prefix(&client).unwrap().display().to_string();
        let source = std::fs::read_to_string(file).unwrap();
        found.extend(violations(&name, &source));
    }
    assert!(found.is_empty(), "{found:#?}");
    let door = std::fs::read_to_string(client.join("src/display.ts")).unwrap();
    assert!(
        door.contains("export function shown(text: unknown): string"),
        "{door}"
    );
    // The graph's page runs its script from the checked file, with the door: the panel holds no script of its own.
    let panel = std::fs::read_to_string(client.join("src/graph-webview.ts")).unwrap();
    assert!(
        panel.contains("(${graphScript.toString()})(acquireVsCodeApi(), ${shown.toString()});"),
        "{panel}"
    );
}

#[specforge_test_macros::test(requirement = "FEATURE-028")]
fn the_scan_finds_each_display_sink_past_the_door() {
    // Each sink with raw text, then the same sinks through the door, a literal, and data that is no sink: an id sent
    // back, a destructuring, a type, a comment and a string that hold the sink's words, and a comparison.
    let planted = r#"
import * as vscode from "vscode";
const item = new vscode.TreeItem(entity.id, vscode.TreeItemCollapsibleState.None);
item.label = entity.id;
item.description = entity.title;
item.tooltip = `${entity.kind}: ${entity.id}`;
item.detail = entity.file;
statusBarItem.text = `$(error) SpecForge: ${errors}`;
input.placeholder = entity.id;
vscode.window.showErrorMessage(`Could not trace: ${errorText(err)}`);
vscode.window.showWarningMessage(entity.id);
vscode.window.showInformationMessage(entity.title, "OK");
vscode.window.setStatusBarMessage(entity.id);
channel.appendLine(entity.id);
channel.append(entity.id);
vscode.window.showQuickPick(nodes.map((node) => ({ label: node.id, description: node.kind, detail: node.file, node })));
vscode.window.showInputBox({ prompt: entity.id, placeHolder: entity.kind, title: entity.title });
const items = nodes.map((node) => ({ label: node.id, tooltip: node.title }));
vscode.window.showQuickPick(items);
const names = nodes.map((node) => node.id);
vscode.window.showQuickPick(names);
vscode.window.showQuickPick([entity.id, "literal"]);
const pick = vscode.window.createQuickPick();
pick.items = names;
const label = entity.id; const shorthand = { label };
const say = vscode.window.showErrorMessage;
say(entity.id);
errors.forEach(vscode.window.showWarningMessage);
el.textContent += entity.id;
const safe = new vscode.TreeItem(shown(entity.display.id), vscode.TreeItemCollapsibleState.None);
safe.description = shown(entity.display.title);
safe.tooltip = [entity.display.kind + ": " + entity.display.id, entity.display.title].filter(Boolean).map(shown).join("\n");
vscode.window.showInformationMessage("SpecForge language server restarted.", "OK");
vscode.window.showQuickPick(nodes.map((node) => ({ label: shown(node.display.id), description: shown(node.display.kind), node })));
vscode.window.showQuickPick(ids.map(shown));
const { label: picked } = item; const { description } = item;
function f({ title }: Shape) { return title; }
interface Shape { label: string; title?: string | undefined }
el.textContent += shown(entity.display.id);
// item.description = entity.title;
const data = new vscode.TreeItem(shown(entity.id), vscode.TreeItemCollapsibleState.None);
data.description = shown(entity.title);
data.tooltip = [entity.kind + ": " + entity.id, entity.title].filter(Boolean).map(shown).join("\n");
vscode.window.showInformationMessage(shown(`Copied ${node.id} JSON to clipboard.`));
detail.description = shown(`${e.label}: ${e.target}`);
shownLabel.textContent = shown(e.shownLabel + n.shown.kind + edge.display.target + node.identity);
const words = "item.tooltip = entity.title";
if (item.label === entity.id) { vscode.commands.executeCommand("specforge.focusInGraph", entity.id); }
const html = `<div id="tooltip"></div>
  <script nonce="${nonce}">
  (${graphScript.toString()})(acquireVsCodeApi(), ${shown.toString()});
  label.textContent = n.label;
  idLabel.innerText = n.id;
  chip.title = capitalize(kind) + ' (' + count + ')';
  el.innerHTML = msg.message;
  el.outerHTML = msg.message;
  el.setAttribute('title', n.title);
  el.setAttribute('aria-label', n.id);
  el.appendChild(document.createTextNode(n.id));
  el.insertAdjacentHTML('beforeend', n.id);
  ok.textContent = shown(n.caption);
  tooltip.textContent = lines.filter(Boolean).map(shown).join('\\n');
  showTooltip(ev.clientX, ev.clientY, [n.kind + ': ' + n.id, n.title]);
  showTooltip(ev.clientX, ev.clientY, [n.shown.kind + ': ' + n.shown.id, n.shown.title, 'Click']);
  el.innerHTML = '';
  el.setAttribute('transform', 'translate(' + n.x + ')');
  </script>`;
"#;
    let expected = [
        "planted.ts:10: `showErrorMessage(…)` shows text not through `shown`",
        "planted.ts:11: `showWarningMessage(…)` shows text not through `shown`",
        "planted.ts:12: `showInformationMessage(…)` shows text not through `shown`",
        "planted.ts:13: `setStatusBarMessage(…)` shows text not through `shown`",
        "planted.ts:14: `appendLine(…)` shows text not through `shown`",
        "planted.ts:15: `append(…)` shows text not through `shown`",
        "planted.ts:16: `{ description: … }` shows text not through `shown`",
        "planted.ts:16: `{ detail: … }` shows text not through `shown`",
        "planted.ts:16: `{ label: … }` shows text not through `shown`",
        "planted.ts:17: `{ placeHolder: … }` shows text not through `shown`",
        "planted.ts:17: `{ prompt: … }` shows text not through `shown`",
        "planted.ts:17: `{ title: … }` shows text not through `shown`",
        "planted.ts:18: `{ label: … }` shows text not through `shown`",
        "planted.ts:18: `{ tooltip: … }` shows text not through `shown`",
        "planted.ts:20: `showQuickPick…)` item shows text not through `shown`",
        "planted.ts:22: `showQuickPick…)` item shows text not through `shown`",
        "planted.ts:24: `.items =` shows text not through `shown`",
        "planted.ts:25: `{ label: … }` shows text not through `shown`",
        "planted.ts:26: `showErrorMessage` aliased or passed, not called, shows text not through `shown`",
        "planted.ts:28: `showWarningMessage` aliased or passed, not called, shows text not through `shown`",
        "planted.ts:29: `.textContent +=` shows text not through `shown`",
        "planted.ts:3: `new vscode.TreeItem(…)` shows text not through `shown`",
        // A view's data member read in a sink's text, through `shown` or not (D-27(4)).
        "planted.ts:41: `new vscode.TreeItem(…)` shows text not through `shown`",
        "planted.ts:42: `.description =` shows text not through `shown`",
        "planted.ts:43: `.tooltip =` shows text not through `shown`",
        "planted.ts:44: `showInformationMessage(…)` shows text not through `shown`",
        "planted.ts:45: `.description =` shows text not through `shown`",
        "planted.ts:4: `.label =` shows text not through `shown`",
        "planted.ts:52: `.textContent =` shows text not through `shown`",
        "planted.ts:53: `.innerText =` shows text not through `shown`",
        "planted.ts:54: `.title =` shows text not through `shown`",
        "planted.ts:55: `.innerHTML =` shows text not through `shown`",
        "planted.ts:56: `.outerHTML =` shows text not through `shown`",
        "planted.ts:57: `setAttribute(title…)` shows text not through `shown`",
        "planted.ts:58: `setAttribute(title…)` shows text not through `shown`",
        "planted.ts:59: `createTextNode(…)` shows text not through `shown`",
        "planted.ts:5: `.description =` shows text not through `shown`",
        "planted.ts:60: `insertAdjacentHTML(…)` shows text not through `shown`",
        "planted.ts:63: `showTooltip(…)` line shows text not through `shown`",
        "planted.ts:6: `.tooltip =` shows text not through `shown`",
        "planted.ts:7: `.detail =` shows text not through `shown`",
        "planted.ts:8: `.text =` shows text not through `shown`",
        "planted.ts:9: `.placeholder =` shows text not through `shown`",
    ];
    assert_eq!(violations("planted.ts", planted), expected);
    // A webview script that does not get the door is found too.
    let bare =
        "const html = `<script nonce=\"${nonce}\">\n  ok.textContent = shown(x);\n</script>`;\n";
    assert_eq!(
        violations("bare.ts", bare),
        ["bare.ts:1: the webview's script does not get `shown` (${shown.toString()})"]
    );
}
