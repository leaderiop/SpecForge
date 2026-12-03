//! Ported from gsd-core v1.24.0 tests/gsd-secret-read-guard-search-operands.test.cjs and tests/gsd-secret-read-guard-regex-escape.test.cjs, MIT, Copyright (c) 2026 Open GSD; see gsd/core/LICENSE-GSD
//!
//! A search command's pattern or program and the value of an exclusion option are names, never files it opens
//! (#5884), and a backslash in a word that can only be a regex is an escape, not a path separator (#5883). What the
//! command does open stays a read: a pattern file, `--exclude-from`, `--include`, a selecting glob, every operand
//! after an option the command's table does not list, and a Windows-shaped path.

use super::v1_24::bash;
use super::*;

/// The file the guard says the command would read, or `None` when it allows the command.
fn read(command: &str) -> Option<String> {
    let answer = bash(command);
    (answer.decision == Some(Decision::Deny)).then(|| answer.reason.unwrap_or_default())
}

#[test]
fn a_search_pattern_naming_a_secret_reads_nothing() {
    let allowed = [
        r"grep -r '\.env' src",
        r"rg '\.env$' .",
        "jq '.env' package.json",
        "jq -r '.env.DISABLE_AUTOUPDATER' settings.json",
        "grep --exclude=.env -r KEY .",
        "grep -rn token . --exclude .env",
        "rg --include=.env.example KEY .",
        "rg -g '!.env' token .",
        "rg --iglob '!.env.local' token .",
        "egrep -n 'a|.env.local' src/setup.ts",
        "ls | xargs grep -n token --exclude=.env",
        r"grep -E 'migrations/|\.env' list.txt",
        r"git ls-files | grep -i 'data|\.env'",
    ];
    let wrongly: Vec<_> = allowed
        .iter()
        .filter_map(|c| read(c).map(|why| format!("{c}: {why}")))
        .collect();
    assert!(wrongly.is_empty(), "denied: {wrongly:#?}");
    let denied = [
        ("grep -f .env x", ".env"),
        ("grep --file .env x", ".env"),
        ("grep --exclude-from=.env -r K .", "--exclude-from=.env"),
        ("grep -rn token --include .env.local .", ".env.local"),
        ("grep --frobnicate .env", ".env"),
        ("grep -Y .env x", ".env"),
        ("grep -C 3 .env", ".env"),
        ("grep KEY .env", ".env"),
        ("grep '.env.local' .env", ".env"),
        ("grep -e pat .env", ".env"),
        ("rg -r '.env' src", ".env"),
        ("rg -g .env '' .", ".env"),
        ("jq . .env", ".env"),
        ("jq -n --arg x .env '.'", ".env"),
        ("jq --slurpfile v .env '.'", ".env"),
        ("xargs grep token --exclude=.env .env.local", ".env.local"),
        ("xargs cp src .env", ".env"),
        (r"grep KEY 'C:\proj\.env'", r"C:\proj\.env"),
        (r"rg KEY \\\\server\\share\\.env", r"\\server\share\.env"),
        (r"cat 'C:\x|y\.env'", r"C:\x|y\.env"),
    ];
    let missed: Vec<_> = denied
        .iter()
        .filter(|(c, path)| {
            !read(c).is_some_and(|why| why.contains(&format!("would read '{path}'")))
        })
        .map(|(c, _)| format!("{c}: {:?}", read(c)))
        .collect();
    assert!(missed.is_empty(), "not denied as the read: {missed:#?}");
}

/// A backslash separates path segments in a Windows-shaped word (a drive, a UNC host) and in any word that cannot be a
/// regex; in a word holding `|`, `*` or `?`, which no Windows name holds, it is a regex escape (#5883).
#[test]
fn a_backslash_splits_a_path_unless_the_word_is_a_regex() {
    for command in [
        r"cat 'config\.env'",
        r"cat '.\.env'",
        r"cat 'config(1)\.env'",
        r"cat 'D:\a\b\.secrets'",
        r"cat < 'C:\proj\.env'",
        r#"powershell -NoProfile -Command "Get-Content .\.env | Select -First 1""#,
    ] {
        assert!(read(command).is_some(), "{command}");
    }
    for command in [r"cat 'x|\.env'", r"cat 'a*\.env'", r"cat 'src/data?\.env'"] {
        assert_eq!(read(command), None, "{command}");
    }
}
