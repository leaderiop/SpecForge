//! The prints of every crate but the CLI. None of them has a `Terminal`, so each print there is one line, all of it
//! inside the display door: `eprintln!("{}", printable(..))`, or a literal that interpolates nothing. What must write
//! otherwise is named in [`APART`] with its reason.

use super::lexed::{Lexed, test_only};
use super::{call_args, sources, stdio_uses};
use specforge_repo_root::repo_root;
use std::collections::BTreeMap;

/// The places outside the CLI that write the process's stdio past the door: the file, the token, how many times, and why.
const APART: &[(&str, &str, usize, &str)] = &[
    (
        "crates/adapters/process/src/lib.rs",
        "stdout()",
        1,
        "the bytes of the program a person runs (`specforge run`), as it writes them",
    ),
    (
        "crates/adapters/process/src/lib.rs",
        "stderr()",
        1,
        "the bytes of the program a person runs, as it writes them",
    ),
    (
        "crates/surfaces/lsp/src/main.rs",
        "stdout()",
        1,
        "the language server's transport: JSON-RPC, which an editor reads",
    ),
    (
        "crates/surfaces/registry-server/src/main.rs",
        "println!(",
        10,
        "the registry operator's own program: the token it makes, exact, and what its database holds. It has no dependency on \
         specforge-common, where the door is",
    ),
    (
        "crates/surfaces/registry-server/src/main.rs",
        "eprintln!(",
        1,
        "why that program did not run, from the words its operator typed",
    ),
];

/// The door by each name a crate calls it.
const DOOR: &[&str] = &[
    "printable(",
    "remedy::printable(",
    "specforge_common::remedy::printable(",
];

/// Whether the print whose arguments start at `open` is one line inside the door.
fn held(source: &str, lexed: &Lexed, code: &str, open: usize) -> bool {
    let args = call_args(code, open);
    let Some(literal) = (lexed.literal_after(open)).filter(|l| l.end <= open + args.len()) else {
        return args.trim().is_empty();
    };
    let format = &source[literal.start..literal.end];
    if !format.contains('{') {
        return true;
    }
    let shown = code[literal.end..open + args.len()].trim_start_matches(['"', ',', ' ', '\n']);
    let shown = shown.trim_end().trim_end_matches(',');
    format == "{}"
        && DOOR.iter().any(|door| {
            shown
                .strip_prefix(door)
                .is_some_and(|rest| call_args(rest, 0).len() + 1 == rest.len())
        })
}

/// Every print of the file `name` that is neither held nor named in [`APART`], one line each.
fn raw_prints(name: &str, source: &str) -> Vec<String> {
    let lexed = Lexed::of(source);
    let code = lexed.production();
    let mut found: BTreeMap<&str, Vec<usize>> = BTreeMap::new();
    for (at, token) in stdio_uses(&code) {
        let print = token.ends_with("print!(") || token.ends_with("println!(");
        if !(print && held(source, &lexed, &code, at + token.len())) {
            let line = code[..at].matches('\n').count() + 1;
            found.entry(token).or_default().push(line);
        }
    }
    let apart = |token: &str| {
        let named = APART
            .iter()
            .find(|(file, t, ..)| *file == name && *t == token);
        named.map_or(0, |(_, _, count, _)| *count)
    };
    found
        .iter()
        .filter(|(token, lines)| lines.len() != apart(token))
        .map(|(token, lines)| {
            format!(
                "{name}: `{token}` past the display door at {lines:?}, the list names {}",
                apart(token)
            )
        })
        .collect()
}

#[specforge_test_macros::test(requirement = "FEATURE-017")]
fn every_crate_that_prints_on_its_own_prints_through_the_display_door() {
    let root = repo_root();
    let mut found = Vec::new();
    let mut crates = 0;
    for layer in std::fs::read_dir(root.join("crates")).unwrap() {
        let layer = layer.unwrap().path();
        if !layer.is_dir() {
            continue;
        }
        for member in std::fs::read_dir(layer).unwrap() {
            let src = member.unwrap().path().join("src");
            if !src.is_dir() || src.ends_with("surfaces/cli/src") {
                continue;
            }
            crates += 1;
            let mut files = Vec::new();
            sources(&src, &mut files);
            let named = |from: &std::path::Path, file: &std::path::Path| {
                (file.strip_prefix(from).unwrap().to_string_lossy()).replace('\\', "/")
            };
            let texts: BTreeMap<String, String> = files
                .iter()
                .map(|file| (named(&src, file), std::fs::read_to_string(file).unwrap()))
                .collect();
            let tests = test_only(&texts);
            for (name, text) in texts.iter().filter(|(name, _)| !tests.contains(*name)) {
                found.extend(raw_prints(&named(root, &src.join(name)), text));
            }
        }
    }
    assert!(crates > 20, "{crates} crates read");
    for (file, ..) in APART {
        assert!(
            root.join(file).is_file(),
            "the list names {file}, which is gone"
        );
    }
    assert!(found.is_empty(), "{}", found.join("\n"));
}

#[specforge_test_macros::test(requirement = "FEATURE-017")]
fn a_print_outside_the_cli_is_one_line_inside_the_door() {
    let held = r#"
fn a(path: &Path, e: Error) {
    eprintln!("{}", printable(&path.display().to_string()));
    eprintln!(
        "{}",
        specforge_common::remedy::printable(&format!("{} is not read: {e}", path.display())),
    );
    eprintln!("a literal, and no more");
    eprintln!();
}
"#;
    assert_eq!(raw_prints("planted.rs", held), [""; 0]);
    for raw in [
        r#"eprintln!("{why}");"#,
        r#"eprintln!("{}", why);"#,
        r#"eprintln!("{} is not read: {e}", printable(&path));"#,
        r#"eprintln!("{}", printable(&path).to_string() + &why);"#,
        r#"eprintln!("{}", my::printable(&why));"#,
        r#"println!("{why:?}");"#,
        r#"print!("{}", exact(&why));"#,
        r#"dbg!(why);"#,
        r#"writeln!(std::io::stderr(), "{}", printable(&why)).ok();"#,
        r#"let mut out = std::io::stdout();"#,
    ] {
        let found = raw_prints("planted.rs", &format!("fn a() {{\n    {raw}\n}}\n"));
        assert_eq!(found.len(), 1, "{raw}: {found:?}");
        assert!(found[0].contains("at [2]"), "{raw}: {found:?}");
    }
}
