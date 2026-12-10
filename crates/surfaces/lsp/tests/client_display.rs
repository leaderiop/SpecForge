//! The VS Code client hands a person text through one door, `shown` (`integrations/vscode/src/display.ts`): each C0
//! control but a tab, DEL, each C1 control and each bidirectional control or line separator written as its visible
//! escape, as `remedy::printable` writes it. The views `specforge/graph` and `specforge/entity` answer data, ids and
//! paths the client navigates by and sends back raw; what the client shows of them is its own to escape. The guard
//! reads the client's sources (and the graph webview's script, which runs the same `shown`) as code, comments and
//! the inside of literals blanked, and fails on each display sink whose text is not a literal, `shown(…)` or
//! `….map(shown).join(<literal>)`: a tree item's label, description and tooltip, a quick pick's items, a
//! notification, the status bar, an output channel and the webview's text. Its self-test plants each sink.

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
];

/// Calls whose object members `MEMBERS` a person reads (a quick pick's items, an input box's prompt).
const PICKERS: &[&str] = &["showQuickPick(", "createQuickPick(", "showInputBox("];
const MEMBERS: &[&str] = &[
    "label",
    "description",
    "detail",
    "placeHolder",
    "prompt",
    "title",
];

/// Where the graph webview's script starts and ends in its template.
const SCRIPT_OPEN: &str = "<script nonce=\"${nonce}\">";
const SCRIPT_CLOSE: &str = "</script>";

/// How the webview's script gets the extension's own `shown`.
const SCRIPT_SHOWN: &str = "const shown = ${shown.toString()};";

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

/// Whether `expression` (as code) is text the door wrote: a literal, `shown(…)` whole, or `….map(shown).join(<literal>)`.
fn through_the_door(expression: &str) -> bool {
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

/// Each display sink of `code` (lexed from `source`, lines counted from `line`) whose text is not through the door.
fn sinks(name: &str, source: &str, code: &str, line: usize) -> Vec<String> {
    let line_of = |at: usize| line + code[..at].matches('\n').count();
    let mut found = Vec::new();
    let mut report = |at: usize, sink: &str| {
        found.push(format!(
            "{name}:{}: {sink} shows text not through `shown`",
            line_of(at)
        ));
    };
    for member in ASSIGNED.iter().chain(MARKUP) {
        let dotted = format!(".{member}");
        for (at, _) in code.match_indices(&dotted) {
            let after = &code[at + dotted.len()..];
            if after.starts_with(|c: char| ident(c as u8)) {
                continue;
            }
            let Some(value) = after
                .trim_start()
                .strip_prefix('=')
                .filter(|v| !v.starts_with('='))
            else {
                continue;
            };
            let start = code.len() - value.len();
            let value = expression(code, start, false);
            let safe = match MARKUP.contains(member) {
                true => literal(value),
                false => through_the_door(value),
            };
            if !safe {
                report(at, &format!("`{dotted} =`"));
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
    for picker in PICKERS {
        for (at, _) in code.match_indices(picker) {
            let open = at + picker.len();
            let args = expression(code, open, false);
            for member in MEMBERS {
                let key = format!("{member}:");
                for (offset, _) in args.match_indices(&key) {
                    if offset > 0
                        && (ident(args.as_bytes()[offset - 1])
                            || args.as_bytes()[offset - 1] == b'.')
                    {
                        continue;
                    }
                    let value = expression(code, open + offset + key.len(), true);
                    if !through_the_door(value) {
                        report(
                            open + offset,
                            &format!("`{}…)` item `{member}`", picker.trim_end_matches('(')),
                        );
                    }
                }
            }
            if args.trim_start().starts_with('[') {
                let list = open + args.find('[').unwrap() + 1;
                for (item_at, item) in arguments(code, list) {
                    if !item.trim_start().starts_with('{') && !through_the_door(item) {
                        report(
                            item_at,
                            &format!("`{}…)` item", picker.trim_end_matches('(')),
                        );
                    }
                }
            }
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
/// webview its template holds (which must get the door as `const shown = ${shown.toString()};`).
fn violations(name: &str, source: &str) -> Vec<String> {
    let mut found = sinks(name, source, &code_of(source), 1);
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
        found.extend(sinks(name, script, &code_of(script), line));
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
}

#[specforge_test_macros::test(requirement = "FEATURE-028")]
fn the_scan_finds_each_display_sink_past_the_door() {
    // Each sink with raw text, then the same sinks through the door, a literal, and data that is no sink: an id sent
    // back, a comment and a string that hold the sink's words, and a comparison.
    let planted = r#"
const item = new vscode.TreeItem(entity.id, vscode.TreeItemCollapsibleState.None);
item.description = entity.title;
item.tooltip = `${entity.kind}: ${entity.id}`;
vscode.window.showErrorMessage(`Could not trace: ${errorText(err)}`);
vscode.window.showQuickPick(nodes.map((node) => ({ label: node.id, description: node.kind, node })));
statusBarItem.text = `$(error) SpecForge: ${errors}`;
const safe = new vscode.TreeItem(shown(entity.id), vscode.TreeItemCollapsibleState.None);
safe.description = shown(entity.title);
safe.tooltip = [entity.kind + ": " + entity.id, entity.title].filter(Boolean).map(shown).join("\n");
vscode.window.showInformationMessage("SpecForge language server restarted.", "OK");
vscode.window.showQuickPick(nodes.map((node) => ({ label: shown(node.id), description: shown(node.kind), node })));
// item.description = entity.title;
const words = "item.tooltip = entity.title";
if (item.label === entity.id) { vscode.commands.executeCommand("specforge.focusInGraph", entity.id); }
const html = `<div id="tooltip"></div>
  <script nonce="${nonce}">
  const shown = ${shown.toString()};
  label.textContent = n.label;
  idLabel.textContent = n.id.length > 20 ? n.id.slice(0, 18) + '..' : n.id;
  chip.title = capitalize(kind) + ' (' + count + ')';
  el.innerHTML = msg.message;
  el.setAttribute('title', n.title);
  ok.textContent = shown(n.label);
  tooltip.textContent = lines.filter(Boolean).map(shown).join('\\n');
  el.innerHTML = '';
  el.setAttribute('transform', 'translate(' + n.x + ')');
  </script>`;
"#;
    let expected = [
        "planted.ts:19: `.textContent =` shows text not through `shown`",
        "planted.ts:20: `.textContent =` shows text not through `shown`",
        "planted.ts:21: `.title =` shows text not through `shown`",
        "planted.ts:22: `.innerHTML =` shows text not through `shown`",
        "planted.ts:23: `setAttribute(title…)` shows text not through `shown`",
        "planted.ts:2: `new vscode.TreeItem(…)` shows text not through `shown`",
        "planted.ts:3: `.description =` shows text not through `shown`",
        "planted.ts:4: `.tooltip =` shows text not through `shown`",
        "planted.ts:5: `showErrorMessage(…)` shows text not through `shown`",
        "planted.ts:6: `showQuickPick…)` item `description` shows text not through `shown`",
        "planted.ts:6: `showQuickPick…)` item `label` shows text not through `shown`",
        "planted.ts:7: `.text =` shows text not through `shown`",
    ];
    assert_eq!(violations("planted.ts", planted), expected);
    // A webview script that does not get the door is found too.
    let bare =
        "const html = `<script nonce=\"${nonce}\">\n  ok.textContent = shown(x);\n</script>`;\n";
    assert_eq!(
        violations("bare.ts", bare),
        [
            "bare.ts:1: the webview's script does not get `shown` (const shown = ${shown.toString()};)"
        ]
    );
}
