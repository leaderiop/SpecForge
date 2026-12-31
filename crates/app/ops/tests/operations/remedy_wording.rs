//! A remedy names a command or the request's words, never a bare flag (ADR 0135). Every string literal in the
//! `src/` of every crate below the surfaces is read (in code and in macro arguments; not in attributes, doc
//! comments or `#[cfg(test)]` modules), and a `--flag` in one is refused unless a program (`specforge`, `cargo`,
//! `z3`) precedes it in its clause: a whole command reads the same on every surface. The diagnostic catalog's
//! explanations are exempt: they name each surface's spelling side by side. So is the engine-tool catalogue, whose
//! CLI twins are the words after `specforge`, a table of the CLI's spellings and no remedy (ADR 0334).
//!
//! A command a remedy names with a value is written by `specforge_common::remedy::command`, never by hand
//! (ADR 0230): a literal below the surfaces holding `specforge <subcommand> … {value}` is refused, since the value
//! it pastes may be a lock entry, a `specforge.json` entry or a declaration. The template of a `remedy::command`
//! call is the one literal allowed to hold a `{}`: a call by its whole path `specforge_common::remedy::command`, a
//! `remedy::command(…)` in a file that imports `specforge_common::remedy`, or a bare `command(…)` in a file that
//! imports `specforge_common::remedy::command`, or, in `specforge_common` itself, `crate::remedy::command`; any other
//! function named `command` (another crate's, a file's own `remedy` module's, `my::remedy::command`) is read as any
//! call is.
//!
//! A command's declared description is read from the committed `describe_surfaces.json` of each builtin (ADR 0135 D5);
//! an `argument_hint`, a command's own usage line, is its syntax and is not read (ADR 0373 D6).
//!
//! Not seen: strings built at run time from pieces (`format!("--{}", name)`), text coming from extensions, and the
//! surfaces themselves (the CLI's own errors may name its flags).

use std::path::{Path, PathBuf};

use proc_macro2::{TokenStream, TokenTree};
use syn::visit::Visit;

const LAYERS: [&str; 7] = [
    "leaf", "kernel", "pipeline", "runtime", "session", "app", "adapters",
];
/// The CLI's subcommands, from `specforge --help`. A new subcommand is not guarded until it is added here. `context`,
/// `prompt` and `grants` are not yet: their messages write the id an extension declares by hand.
const SUBCOMMANDS: [&str; 52] = [
    "init",
    "check",
    "export",
    "schema",
    "model",
    "outline",
    "query",
    "trace",
    "format",
    "stats",
    "explore",
    "anchors",
    "refs",
    "diff",
    "review",
    "infer-guide",
    "add",
    "remove",
    "extensions",
    "publish",
    "search",
    "analyze",
    "watch",
    "new",
    "set",
    "unset",
    "link",
    "unlink",
    "delete",
    "update",
    "login",
    "logout",
    "providers",
    "collect",
    "doctor",
    "mcp",
    "migrate",
    "completions",
    "explain",
    "infer-status",
    "extension",
    "files",
    "git",
    "harness",
    "hook",
    "http",
    "install",
    "run",
    "settings",
    "uninstall",
    "wait",
    "help",
];
const PROGRAMS: [&str; 3] = ["specforge ", "cargo ", "z3 "];
/// Relative to `crates/`.
const EXEMPT: [&str; 4] = [
    "leaf/diagnostics/src/catalog.rs",
    "leaf/diagnostics/src/catalog_checks.rs",
    "leaf/diagnostics/src/catalog_registry.rs",
    "leaf/protocol-types/src/engine_tools.rs",
];

/// Whether the flag that follows `clause` belongs to a whole command: the last program in the clause is followed by
/// nothing but the command's own words, so no closing backtick and no connecting word (`or pass --x`, `and --y`)
/// stands between the program and the flag.
fn attached_to_a_program(clause: &str) -> bool {
    let Some(from) = PROGRAMS.iter().filter_map(|p| clause.rfind(p)).max() else {
        return false;
    };
    let between = &clause[from..];
    !between.contains('`')
        && ![" or ", " and ", " pass ", " use ", " with "]
            .iter()
            .any(|word| between.contains(word))
}

/// The bare flags in `text`. A flag is `--` then a lowercase letter, then letters, digits or `-`, not glued to a
/// word before it or a word or `{` after it (`||--o{` is Mermaid). It is bare unless one of `PROGRAMS` appears in
/// its clause (the text after the last `;`, `,`, `(` or `)` before it) with nothing but the command's own words
/// between the program and the flag (`attached_to_a_program`). A literal that is one argv token
/// (`--out={report}`, no whitespace, starting with `--`) has none.
fn bare_flags(text: &str) -> Vec<&str> {
    if text.starts_with("--") && !text.contains(char::is_whitespace) {
        return Vec::new();
    }
    let bytes = text.as_bytes();
    let mut flags = Vec::new();
    let mut at = 0;
    while let Some(found) = text[at..].find("--") {
        let start = at + found;
        at = start + 2;
        if !bytes.get(start + 2).is_some_and(u8::is_ascii_lowercase) {
            continue;
        }
        if start > 0 && bytes[start - 1].is_ascii_alphanumeric() {
            continue;
        }
        let mut end = start + 2;
        while bytes
            .get(end)
            .is_some_and(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || *b == b'-')
        {
            end += 1;
        }
        if bytes
            .get(end)
            .is_some_and(|b| b.is_ascii_alphanumeric() || *b == b'{')
        {
            continue;
        }
        let clause_start = text[..start]
            .rfind([';', ',', '(', ')'])
            .map_or(0, |i| i + 1);
        let clause = &text[clause_start..start];
        if !attached_to_a_program(clause) {
            flags.push(&text[start..end]);
        }
        at = end;
    }
    flags
}

/// The string literals outside attributes and `#[cfg(test)]` modules, macro arguments included. `bare` when the file
/// imports `specforge_common::remedy::command`, so a bare `command(…)` is the writer; `remedy` when it imports
/// `specforge_common::remedy`, so `remedy::command(…)` is; `own` when the file is `specforge_common`'s, where
/// `crate::remedy::command(…)` is.
#[derive(Default)]
struct Literals {
    found: Vec<String>,
    bare: bool,
    remedy: bool,
    own: bool,
}

impl Literals {
    fn tokens(&mut self, tokens: TokenStream) {
        // The last trees before this one: `specforge_common :: remedy :: command`, `remedy :: command` (not after another
        // `::`), or a bare `command`, then its argument group.
        let mut trail: Vec<String> = Vec::new();
        for tree in tokens {
            match &tree {
                TokenTree::Group(group) => {
                    let bare = self.bare
                        && trail.last().is_some_and(|name| name == "command")
                        && !trail
                            .iter()
                            .rev()
                            .nth(1)
                            .is_some_and(|before| before == ":" || before == ".");
                    let path = |names: &[&str]| {
                        let mut words: Vec<&str> = Vec::new();
                        for (at, name) in names.iter().enumerate() {
                            if at > 0 {
                                words.extend([":", ":"]);
                            }
                            words.push(name);
                        }
                        trail.len() >= words.len()
                            && trail[trail.len() - words.len()..]
                                .iter()
                                .zip(&words)
                                .all(|(tree, word)| tree == word)
                    };
                    let before_remedy = trail.len().checked_sub(5).map(|at| trail[at].as_str());
                    let template = path(&["specforge_common", "remedy", "command"])
                        || (self.own && path(&["crate", "remedy", "command"]))
                        || (self.remedy
                            && path(&["remedy", "command"])
                            && before_remedy != Some(":"))
                        || bare;
                    if template {
                        // The writer's template is not a hand-written command: skip its first literal.
                        let mut rest = group.stream().into_iter();
                        let first = rest.next();
                        if !matches!(first, Some(TokenTree::Literal(_))) {
                            self.tokens(first.into_iter().collect());
                        }
                        self.tokens(rest.collect());
                    } else {
                        self.tokens(group.stream());
                    }
                }
                TokenTree::Literal(literal) => {
                    if let syn::Lit::Str(text) = syn::Lit::new(literal.clone()) {
                        self.found.push(text.value());
                    }
                }
                _ => {}
            }
            trail.push(tree.to_string());
            if trail.len() > 8 {
                trail.remove(0);
            }
        }
    }
}

/// Whether `func` is `specforge_common::remedy::command` by its whole path, `remedy::command` where the file imports
/// `specforge_common::remedy` (`remedy`), or a bare `command` where the file imports it (`bare`), which writes a
/// command of `specforge.json`'s values through it, each masked first.
fn is_remedy_command(func: &syn::Expr, literals: &Literals) -> bool {
    let syn::Expr::Path(path) = func else {
        return false;
    };
    let names: Vec<_> = path
        .path
        .segments
        .iter()
        .map(|s| s.ident.to_string())
        .collect();
    names == ["specforge_common", "remedy", "command"]
        || (literals.own && names == ["crate", "remedy", "command"])
        || (literals.remedy && names == ["remedy", "command"])
        || (literals.bare && names == ["command"])
}

/// Whether `tree`, a `use` under `prefix`, brings `specforge_common::remedy` in by its own name (by name, as `self` in
/// a group, or by a glob of `specforge_common`).
fn imports_remedy(tree: &syn::UseTree, prefix: &mut Vec<String>) -> bool {
    match tree {
        syn::UseTree::Path(path) => {
            prefix.push(path.ident.to_string());
            let found = imports_remedy(&path.tree, prefix);
            prefix.pop();
            found
        }
        syn::UseTree::Name(name) => {
            (name.ident == "remedy" && *prefix == ["specforge_common"])
                || (name.ident == "self" && *prefix == ["specforge_common", "remedy"])
        }
        syn::UseTree::Glob(_) => *prefix == ["specforge_common"],
        syn::UseTree::Group(group) => group.items.iter().any(|tree| imports_remedy(tree, prefix)),
        syn::UseTree::Rename(_) => false,
    }
}

/// Whether `tree`, a `use` under `prefix`, brings `specforge_common::remedy::command` in by its own name (by name, in a
/// group, or by a glob of `remedy`).
fn imports_command(tree: &syn::UseTree, prefix: &mut Vec<String>) -> bool {
    let remedy = |prefix: &[String]| prefix == ["specforge_common", "remedy"];
    match tree {
        syn::UseTree::Path(path) => {
            prefix.push(path.ident.to_string());
            let found = imports_command(&path.tree, prefix);
            prefix.pop();
            found
        }
        syn::UseTree::Name(name) => name.ident == "command" && remedy(prefix),
        syn::UseTree::Glob(_) => remedy(prefix),
        syn::UseTree::Group(group) => group.items.iter().any(|tree| imports_command(tree, prefix)),
        syn::UseTree::Rename(_) => false,
    }
}

impl<'ast> Visit<'ast> for Literals {
    fn visit_attribute(&mut self, _: &'ast syn::Attribute) {}

    fn visit_item_mod(&mut self, item: &'ast syn::ItemMod) {
        let cfg_test = item.attrs.iter().any(|attr| {
            attr.path().is_ident("cfg")
                && attr
                    .parse_args::<syn::Ident>()
                    .is_ok_and(|arg| arg == "test")
        });
        if !cfg_test {
            syn::visit::visit_item_mod(self, item);
        }
    }

    fn visit_expr_call(&mut self, call: &'ast syn::ExprCall) {
        if is_remedy_command(&call.func, self) {
            // The first argument is the template; the values after it are visited as any expression.
            for value in call.args.iter().skip(1) {
                self.visit_expr(value);
            }
        } else {
            syn::visit::visit_expr_call(self, call);
        }
    }

    fn visit_lit_str(&mut self, literal: &'ast syn::LitStr) {
        self.found.push(literal.value());
    }

    fn visit_macro(&mut self, mac: &'ast syn::Macro) {
        self.tokens(mac.tokens.clone());
    }
}

fn literals(source: &str) -> Result<Vec<String>, syn::Error> {
    literals_in(source, false)
}

/// [`literals`] of a file of `specforge_common` itself when `own`.
fn literals_in(source: &str, own: bool) -> Result<Vec<String>, syn::Error> {
    let file = syn::parse_file(source)?;
    let imports = |by: fn(&syn::UseTree, &mut Vec<String>) -> bool| {
        file.items
            .iter()
            .any(|item| matches!(item, syn::Item::Use(used) if by(&used.tree, &mut Vec::new())))
    };
    let mut found = Literals {
        found: Vec::new(),
        bare: imports(imports_command),
        remedy: imports(imports_remedy),
        own,
    };
    found.visit_file(&file);
    Ok(found.found)
}

fn source_files() -> Vec<PathBuf> {
    let crates = specforge_repo_root::repo_root().join("crates");
    let mut files = Vec::new();
    for layer in LAYERS {
        for entry in std::fs::read_dir(crates.join(layer)).unwrap() {
            let src = entry.unwrap().path().join("src");
            if src.is_dir() {
                crate::groups::rust_files(&src, &mut files);
            }
        }
    }
    files.retain(|path| {
        let relative = path.strip_prefix(&crates).unwrap();
        let name = relative.file_name().unwrap().to_string_lossy();
        !EXEMPT.iter().any(|exempt| relative == Path::new(exempt))
            && name != "tests.rs"
            && !name.ends_with("_tests.rs")
            && !relative
                .components()
                .any(|part| part.as_os_str() == "tests")
    });
    files.sort();
    files
}

#[test]
fn no_message_below_the_surfaces_names_a_bare_flag() {
    let crates = specforge_repo_root::repo_root().join("crates");
    let mut offenders = Vec::new();
    for path in source_files() {
        let relative = path.strip_prefix(&crates).unwrap().display().to_string();
        let source = std::fs::read_to_string(&path).unwrap();
        let own = path
            .strip_prefix(&crates)
            .unwrap()
            .starts_with("kernel/common");
        let found = literals_in(&source, own).unwrap_or_else(|error| panic!("{relative}: {error}"));
        for text in &found {
            let flags = bare_flags(text);
            if !flags.is_empty() {
                let shown: String = text.chars().take(100).collect();
                offenders.push(format!("{relative}: {flags:?}: {shown}"));
            }
        }
    }
    assert!(
        offenders.is_empty(),
        "{} literals name a bare flag (ADR 0135):\n{}",
        offenders.len(),
        offenders.join("\n")
    );
}

/// The clauses in `text` that write a value into a `specforge <subcommand>` command by hand: the clause (up to the
/// first backtick, `,`, `;`, `(`, `)` or line end) after a `specforge ` whose first word is a subcommand, holding a `{` that
/// is not a doubled `{{`.
fn hand_written_commands(text: &str) -> Vec<&str> {
    let mut found = Vec::new();
    for (at, _) in text.match_indices("specforge ") {
        if text[..at].ends_with(|c: char| c.is_alphanumeric() || c == '.' || c == '-') {
            continue;
        }
        let rest = &text[at + "specforge ".len()..];
        let clause = &rest[..rest
            .find(['`', ',', ';', '(', ')', '\n'])
            .unwrap_or(rest.len())];
        let first = clause.split_whitespace().next().unwrap_or_default();
        if SUBCOMMANDS.contains(&first) && clause.replace("{{", "").contains('{') {
            found.push(clause);
        }
    }
    found
}

#[test]
fn no_command_below_the_surfaces_writes_a_value_by_hand() {
    let crates = specforge_repo_root::repo_root().join("crates");
    let mut offenders = Vec::new();
    for path in source_files() {
        let relative = path.strip_prefix(&crates).unwrap().display().to_string();
        let source = std::fs::read_to_string(&path).unwrap();
        let own = path
            .strip_prefix(&crates)
            .unwrap()
            .starts_with("kernel/common");
        let found = literals_in(&source, own).unwrap_or_else(|error| panic!("{relative}: {error}"));
        for text in &found {
            for clause in hand_written_commands(text) {
                offenders.push(format!("{relative}: {clause}"));
            }
        }
    }
    assert!(
        offenders.is_empty(),
        "{} commands write a value by hand; use specforge_common::remedy::command (ADR 0230):\n{}",
        offenders.len(),
        offenders.join("\n")
    );
}

#[test]
fn a_command_clause_holding_a_placeholder_is_written_by_hand() {
    for refused in [
        "install it with: specforge add {peer}",
        "remove that entry first: specforge remove {path}",
        "(`specforge explain {}`)",
        "run: specforge login --registry {} --token <T>",
    ] {
        assert!(!hand_written_commands(refused).is_empty(), "{refused}");
    }
    for allowed in [
        "no specforge project at {}",
        "failed to load specforge grammar: {e}",
        "this specforge build's builtin extensions are broken",
        "rewrite it with `specforge harness gc`, or delete {FILE}",
        "run: specforge login --registry <alias> --token <NEW_TOKEN> (for {root})",
        "specforge update --major moves them together",
        "{{literal braces}} specforge add {{x}}",
        "specforge.json {path}",
        "specforge check\n\nspec \"{project}\" {",
    ] {
        assert!(hand_written_commands(allowed).is_empty(), "{allowed}");
    }
}

#[test]
fn the_remedy_writers_templates_are_not_literals() {
    let source = r#"
        use specforge_common::remedy::{self, command, printable};
        fn f(x: &str) -> String {
            let a = specforge_common::remedy::command("specforge add {}", &[x]);
            let b = format!("run `{}`", remedy::command("specforge login --registry {} --token <TOKEN>", &[x]));
            let c = "specforge add {x}";
            let d = command("specforge add {}", &[x]);
            let e = specforge_common::remedy::command("specforge remove {}", &[x]);
            let f = format!("run `{}`", command("specforge add {}", &[x]));
            a + &b + c
        }
    "#;
    let found = literals(source).unwrap();
    // Only the hand-written literals are read: the templates (and their --flags) are the writer's.
    assert_eq!(found, ["run `{}`", "specforge add {x}", "run `{}`"]);
    // Another function named `command`, by a path or called as a method, and a bare one in a file that does not import
    // the writer, are read as any call is.
    let others = r#"
        use other::command;
        fn f(x: &str, cli: Cli) {
            let a = command("specforge add {x}", &[x]);
            let b = shell::command("specforge add {y}");
            let c = cli.command("specforge add {z}");
            let d = format!("{}", command("specforge add {w}", &[x]));
        }
    "#;
    assert_eq!(
        literals(others).unwrap(),
        [
            "specforge add {x}",
            "specforge add {y}",
            "specforge add {z}",
            "{}",
            "specforge add {w}"
        ]
    );
    // `remedy::command` is the writer only where the file imports `specforge_common::remedy`: another path ending
    // in it, or a file's own `remedy` module, is read.
    let paths = r#"
        use specforge_common::remedy::command;
        mod remedy {
            pub fn command(t: &str) -> &str { t }
        }
        fn f() {
            let a = remedy::command("specforge add {v}");
            let b = my::remedy::command("specforge add {u}");
            let c = format!("{}", remedy::command("specforge add {t}"));
            let d = format!("{}", my::remedy::command("specforge add {s}"));
        }
    "#;
    assert_eq!(
        literals(paths).unwrap(),
        [
            "specforge add {v}",
            "specforge add {u}",
            "{}",
            "specforge add {t}",
            "{}",
            "specforge add {s}"
        ]
    );
    let module = "use specforge_common::remedy;\nfn f(x: &str) { let a = remedy::command(\"specforge add {}\", &[x]); let b = format!(\"{}\", remedy::command(\"specforge add {}\", &[x])); }\n";
    assert_eq!(literals(module).unwrap(), ["{}"]);
    // `crate::remedy::command` is the writer in `specforge_common` alone.
    let own = "fn f(x: &str) { let a = crate::remedy::command(\"specforge add {}\", &[x]); }\n";
    assert_eq!(literals(own).unwrap(), ["specforge add {}"]);
    assert!(literals_in(own, true).unwrap().is_empty());
    // A glob of `remedy` imports the writer.
    let glob = "use specforge_common::remedy::*;\nfn f(x: &str) { let a = command(\"specforge add {}\", &[x]); }\n";
    assert!(literals(glob).unwrap().is_empty());
    assert!(bare_flags("specforge login --registry {} --token <TOKEN>").is_empty());
}

/// Every string value of one declaration, in document order, but the value of an `argument_hint` key: a command's
/// usage line is its own syntax, where a flag is fine (ADR 0373 D6).
fn declared_strings_of(value: &serde_json::Value) -> Vec<String> {
    fn walk(value: &serde_json::Value, out: &mut Vec<String>) {
        match value {
            serde_json::Value::String(text) => out.push(text.clone()),
            serde_json::Value::Array(items) => items.iter().for_each(|item| walk(item, out)),
            serde_json::Value::Object(map) => map
                .iter()
                .filter(|(key, _)| key.as_str() != "argument_hint")
                .for_each(|(_, item)| walk(item, out)),
            _ => {}
        }
    }
    let mut out = Vec::new();
    walk(value, &mut out);
    out
}

/// Every string value of every `describe_surfaces.json` snapshot of a builtin or a fixture, as `snapshot-dir: text`,
/// in directory-name then document order.
fn declared_strings() -> Vec<(String, String)> {
    let root = specforge_repo_root::repo_root().join("crates/runtime/component/tests/declarations");
    let mut dirs: Vec<_> = std::fs::read_dir(&root)
        .unwrap_or_else(|error| panic!("{}: {error}", root.display()))
        .map(|entry| entry.unwrap().path())
        .collect();
    dirs.sort();
    let mut out = Vec::new();
    for dir in dirs {
        let file = dir.join("describe_surfaces.json");
        if !file.is_file() {
            continue;
        }
        let text = std::fs::read_to_string(&file).unwrap();
        let value: serde_json::Value = serde_json::from_str(&text)
            .unwrap_or_else(|error| panic!("{}: {error}", file.display()));
        let name = dir.file_name().unwrap().to_string_lossy().into_owned();
        out.extend(
            declared_strings_of(&value)
                .into_iter()
                .map(|text| (name.clone(), text)),
        );
    }
    out
}

/// A slash command's argument hint is the command's own usage line, its syntax and no remedy (ADR 0373 D6, amending
/// ADR 0135 D5): the walk does not read it, and reads the same flag in a description.
#[test]
fn an_argument_hint_is_syntax_and_is_not_read() {
    let declaration = serde_json::json!({
        "items": [{
            "slash_commands": [{"argument_hint": "<phase> [--auto]", "description": "plan it"}],
            "commands": [{"description": "with --auto, faster"}],
        }],
    });
    let mut strings = declared_strings_of(&declaration);
    strings.sort();
    assert_eq!(strings, ["plan it", "with --auto, faster"]);
    assert_eq!(bare_flags("with --auto, faster"), ["--auto"]);
}

#[test]
fn no_declared_description_names_a_bare_flag() {
    let offenders: Vec<String> = declared_strings()
        .into_iter()
        .filter_map(|(dir, text)| {
            let flags = bare_flags(&text);
            let shown: String = text.chars().take(100).collect();
            (!flags.is_empty()).then(|| format!("{dir}: {flags:?}: {shown}"))
        })
        .collect();
    assert!(
        offenders.is_empty(),
        "{} literals name a bare flag (ADR 0135):\n{}",
        offenders.len(),
        offenders.join("\n")
    );
}

#[test]
fn the_declared_walk_reads_a_builtins_commands() {
    let strings = declared_strings();
    let gsd = specforge_component::committed::key_of("@gsd/core");
    assert!(
        strings
            .iter()
            .any(|(dir, text)| *dir == gsd && text.starts_with("Open a plan: ")),
        "the command descriptions of @gsd/core are not read"
    );
    assert!(strings.len() > 100, "only {} strings read", strings.len());
}

#[test]
fn a_flag_is_bare_unless_a_program_precedes_it_in_its_clause() {
    for refused in [
        "--min needs test results",
        "run without --no-run to produce one",
        "in a terminal, or with --yes; or add 'k' to trusted_keys",
        "pick one with --runner (available: a)",
        "the --report files don't exist",
        "run `specforge collect` or pass --test-results",
        "run specforge collect or pass --test-results",
    ] {
        assert!(!bare_flags(refused).is_empty(), "{refused}");
    }
    for allowed in [
        "or run `specforge collect --yes`; reading",
        "raise `specforge analyze --prove-timeout`",
        "cargo build --release --target wasm32-wasip2",
        "`z3 --version` exited with status 1",
        "--out={report}",
        "||--o{",
        "specforge update --major moves them together",
        "in a terminal (`specforge add --yes` and `specforge update --yes` accept it without asking)",
    ] {
        assert!(bare_flags(allowed).is_empty(), "{allowed}");
    }
}
