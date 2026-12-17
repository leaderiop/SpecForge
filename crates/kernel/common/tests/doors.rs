//! `remedy::Door` implementations are a closed list (D-32(6)): a [`specforge_common::remedy::Prose`] is written whole
//! to whatever door it is handed, so the type's promise (no surface writes it unmasked) holds only while every door
//! masks. Each `impl … Door for` in the workspace's Rust is found here, read as code (a comment is no impl), and
//! allowed only where [`DOORS`] names it, with its reason: a production door is a display door, and a door that writes
//! prose whole is a test's, under `#[cfg(test)]` or in a test crate. A rename of the trait (`Door as D`) is followed.

use std::path::Path;

/// Every door the workspace may hold: the file, the type, whether only a test reaches it, and why it may.
const DOORS: &[(&str, &str, bool, &str)] = &[
    (
        "crates/surfaces/mcp/src/extension_reply.rs",
        "Held",
        false,
        "MCP's display door (D-31): every string and key through the display door but an entity id or a source file \
         the compiled graph holds, two keys it writes alike kept apart",
    ),
    (
        "crates/kernel/common/src/remedy/prose.rs",
        "Words",
        true,
        "under #[cfg(test)]: it counts the words it is handed, the proof that a door reads the text whole",
    ),
    (
        "crates/runtime/wasm/tests/prompt_wire.rs",
        "Whole",
        true,
        "under #[cfg(test)] in a test crate: it hands the text back, the proof that the runtime reads a prompt whole",
    ),
];

/// One `impl … Door for` found: the type it is for, and whether a `#[cfg(test)]` before it in its file scopes it.
#[derive(Debug, PartialEq, Eq)]
struct Found {
    ty: String,
    under_test: bool,
}

/// `text` as code: each comment (line and block), string literal (plain, byte and raw) and character literal blanked to
/// spaces (its line breaks kept), so none is read as code. A lifetime (`'a`) is code.
fn code(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let blank = |out: &mut String, run: &[char]| {
        out.extend(run.iter().map(|&c| if c == '\n' { '\n' } else { ' ' }));
    };
    let mut i = 0;
    while i < chars.len() {
        let rest = &chars[i..];
        let starts = |s: &str| rest.iter().take(s.chars().count()).copied().eq(s.chars());
        let end = if starts("//") {
            rest.iter().position(|&c| c == '\n').unwrap_or(rest.len())
        } else if starts("/*") {
            let mut depth = 0;
            let mut j = 0;
            loop {
                if j + 1 >= rest.len() {
                    break rest.len();
                }
                match (rest[j], rest[j + 1]) {
                    ('/', '*') => {
                        depth += 1;
                        j += 2;
                    }
                    ('*', '/') => {
                        depth -= 1;
                        j += 2;
                        if depth == 0 {
                            break j;
                        }
                    }
                    _ => j += 1,
                }
            }
        } else if let Some(open) = raw_open(rest) {
            // `r#"…"#` (or `br#"`): up to a quote followed by as many hashes.
            let hashes = rest[..open - 1]
                .iter()
                .rev()
                .take_while(|&&c| c == '#')
                .count();
            let close: Vec<char> = std::iter::once('"')
                .chain(std::iter::repeat_n('#', hashes))
                .collect();
            (open..rest.len())
                .find(|&j| rest[j..].starts_with(&close))
                .map_or(rest.len(), |j| j + close.len())
        } else if rest[0] == '"' || starts("b\"") {
            let mut j = if rest[0] == '"' { 1 } else { 2 };
            while j < rest.len() && rest[j] != '"' {
                j += if rest[j] == '\\' { 2 } else { 1 };
            }
            (j + 1).min(rest.len())
        } else if rest[0] == '\'' && rest.get(1) == Some(&'\\') {
            // `'\n'`, `'\''`, `'\u{1b}'`: the escape is at least one character past the backslash.
            rest.iter()
                .skip(3)
                .position(|&c| c == '\'')
                .map_or(rest.len(), |p| p + 4)
        } else if rest[0] == '\'' && rest.get(2) == Some(&'\'') {
            3
        } else {
            out.push(rest[0]);
            i += 1;
            continue;
        };
        blank(&mut out, &rest[..end]);
        i += end;
    }
    out
}

/// Where a raw string's text starts (just past its opening quote), when `rest` starts one (`r"`, `r#"`, `br##"`).
fn raw_open(rest: &[char]) -> Option<usize> {
    let after = match rest {
        ['b', 'r', ..] => 2,
        ['r', ..] => 1,
        _ => return None,
    };
    let hashes = rest[after..].iter().take_while(|&&c| c == '#').count();
    (rest.get(after + hashes) == Some(&'"')).then_some(after + hashes + 1)
}

/// Every door `text` (a Rust file) implements.
fn doors_in(text: &str) -> Vec<Found> {
    let code = code(text);
    let mut names = vec!["Door".to_string()];
    for (at, _) in code.match_indices("Door as ") {
        let rest = &code[at + "Door as ".len()..];
        let alias: String = rest
            .chars()
            .take_while(|c| c.is_alphanumeric() || *c == '_')
            .collect();
        names.push(alias);
    }
    let mut found = Vec::new();
    for (at, _) in code.match_indices("impl") {
        let word_start =
            at == 0 || !code[..at].ends_with(|c: char| c.is_alphanumeric() || c == '_');
        let rest = &code[at + 4..];
        if !word_start || !rest.starts_with(|c: char| c == '<' || c.is_whitespace()) {
            continue;
        }
        let end = rest.find(['{', ';']).unwrap_or(rest.len());
        let header = rest[..end].split_whitespace().collect::<Vec<_>>().join(" ");
        let Some((head, ty)) = header.split_once(" for ") else {
            continue;
        };
        let head = head.trim();
        let head = match head.strip_prefix('<') {
            // The impl's own generics: up to their closing `>`.
            Some(inner) => {
                let mut depth = 1;
                let close = inner
                    .char_indices()
                    .find(|&(_, c)| {
                        depth += match c {
                            '<' => 1,
                            '>' => -1,
                            _ => 0,
                        };
                        depth == 0
                    })
                    .map_or(inner.len(), |(i, _)| i + 1);
                inner[close..].trim()
            }
            None => head,
        };
        let head = head.split('<').next().unwrap_or(head);
        let last = head.rsplit("::").next().unwrap_or(head).trim();
        if names.iter().any(|name| name == last) {
            let ty: String = ty
                .trim_start_matches(['&', ' '])
                .chars()
                .take_while(|c| c.is_alphanumeric() || *c == '_')
                .collect();
            found.push(Found {
                ty,
                under_test: code[..at].contains("#[cfg(test)]"),
            });
        }
    }
    found
}

/// Every Rust file under `dir`, skipping build output and what git does not hold.
fn rust_files(dir: &Path, into: &mut Vec<std::path::PathBuf>) {
    let skip = ["target", ".git", "node_modules", ".claude", ".planning"];
    for entry in walkdir::WalkDir::new(dir)
        .into_iter()
        .filter_entry(|e| {
            let name = e.file_name().to_string_lossy();
            !(e.file_type().is_dir()
                && (skip.contains(&name.as_ref()) || name.starts_with("target")))
        })
        .filter_map(Result::ok)
    {
        if entry.file_type().is_file() && entry.path().extension().is_some_and(|e| e == "rs") {
            into.push(entry.into_path());
        }
    }
}

#[test]
fn every_door_is_one_the_list_names() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let root = std::fs::canonicalize(root).unwrap();
    let mut files = Vec::new();
    rust_files(&root, &mut files);
    assert!(
        files.len() > 1000,
        "the workspace's Rust is read: {}",
        files.len()
    );
    let mut seen = Vec::new();
    let mut stray = Vec::new();
    for path in &files {
        let Ok(text) = std::fs::read_to_string(path) else {
            continue;
        };
        let rel = path
            .strip_prefix(&root)
            .unwrap()
            .to_string_lossy()
            .replace('\\', "/");
        for door in doors_in(&text) {
            match DOORS
                .iter()
                .find(|(file, ty, _, _)| *file == rel && *ty == door.ty)
            {
                Some((_, _, test_only, _)) if !test_only || door.under_test => {
                    seen.push((rel.clone(), door.ty))
                }
                _ => stray.push(format!(
                    "{rel}: impl Door for {} (under #[cfg(test)]: {})",
                    door.ty, door.under_test
                )),
            }
        }
    }
    assert!(
        stray.is_empty(),
        "doors the list does not name:\n{}",
        stray.join("\n")
    );
    for (file, ty, _, why) in DOORS {
        assert!(
            seen.iter().any(|(f, t)| f == file && t == ty),
            "{file}: no impl Door for {ty} ({why}): update the list"
        );
    }
}

/// The reader finds each shape a door takes, and nothing that only reads as one.
#[test]
fn the_reader_finds_every_shape_of_a_door() {
    let shapes = [
        ("impl Door for Held<'_> {", "Held"),
        (
            "impl<'a> specforge_common::remedy::Door for Held<'a> {",
            "Held",
        ),
        ("impl<T: Clone> remedy::Door<> for Wrap<T>\n{", "Wrap"),
        ("impl Door\n    for Spread {", "Spread"),
        (
            "use specforge_common::remedy::Door as Shown;\nimpl Shown for Renamed {",
            "Renamed",
        ),
    ];
    for (text, ty) in shapes {
        let found = doors_in(text);
        assert_eq!(
            found,
            [Found {
                ty: ty.to_string(),
                under_test: false
            }],
            "{text}"
        );
    }
    let tested = "fn a() {}\n#[cfg(test)]\nmod tests {\n    impl Door for Words {}\n}\n";
    assert!(doors_in(tested)[0].under_test);
    // A literal holding a quote does not open a string: the door after it is code.
    let after = "let q = '\"'; let e = '\\''; let r = r#\"a \" b\"#;\nimpl Door for After {";
    assert_eq!(doors_in(after)[0].ty, "After");
    for not_one in [
        "// impl Door for Commented {",
        "/* impl Door for Blocked { */",
        "let s = \"impl Door for Quoted {\";",
        "let s = r#\"impl Door for Raw { \"# ;",
        "impl Doorway for Other {",
        "impl Display for Prose {",
        "fn simpl(d: &dyn Door) -> X {",
    ] {
        assert!(doors_in(not_one).is_empty(), "{not_one}");
    }
}
