//! Ported from gsd-core v1.24.0 hooks/gsd-secret-read-guard.js (the shell command it judges; a Codex argv is ours), MIT, Copyright (c) 2026 Open GSD; see gsd/core/LICENSE-GSD
//!
//! A Codex shell call hands an argv, not a shell line: its words are judged as the words they are, and only the
//! script a shell among them is handed is read as a script. Each row was run as that argv in a scratch directory
//! holding a fake `.env`: the denied ones print it (`od -c` spaced out).

use serde_json::json;

use super::*;
use crate::hooks::secrets::ansi_c::Shell;
use crate::hooks::secrets::shell::{Kind, tokenize, with_shell};

fn codex(argv: &serde_json::Value) -> HookOutput {
    secret_read_guard(&Facts {
        host: "codex".into(),
        class: "shell".into(),
        tool: "Bash".into(),
        input: json!({ "command": argv }),
        ..Facts::default()
    })
}

#[test]
fn a_codex_argv_is_judged_word_by_word() {
    let mut differ = Vec::new();
    for argv in [
        json!(["bash", "-lc", "cat .env"]),
        json!(["cat", "it's", ".env"]),
        json!(["env", "A=it's", "bash", "-c", "cat .env"]),
        json!(["bash", "--rcfile", "x'", "-c", "cat .env"]),
        json!(["sh", "-c", "cat \"$1\"", "x'", ".env"]),
        json!(["uniq", "-c", ".env"]),
        json!(["od", "-c", ".env"]),
        json!(["sudo", "-u", "root", "sh", "-c", "cat .env"]),
    ] {
        if codex(&argv).decision != Some(Decision::Deny) {
            differ.push(format!("{argv}: allowed"));
        }
    }
    for argv in [
        json!(["bash", "-c", "echo hi"]),
        json!(["echo", "it's", "fine"]),
        json!(["cat", "notes.txt", "it's"]),
        json!(["bash", "-lc", "cat .env.example"]),
        // a word is no script: `;` and `|` are text here
        json!(["echo", "a; cat .env"]),
        json!(["grep", "x", "a | cat .env"]),
    ] {
        if codex(&argv).decision.is_some() {
            differ.push(format!("{argv}: denied"));
        }
    }
    assert!(differ.is_empty(), "{}", differ.join("\n"));
}

/// The line `argv_line` builds tokenizes back to exactly its words, under every reading of dollar-quoting, for words
/// drawn from the characters a shell treats specially.
#[test]
fn an_argv_line_reads_back_as_its_words() {
    const ALPHABET: &[char] = &[
        'a', '.', 'e', '\'', '"', '\\', '$', '(', ')', '{', '}', '<', '>', '|', '&', ';', '#', '*',
        '?', '[', ']', '\n', '\t', ' ', '`', '~', '!', '=', ',', '-', '\r', '%', '^',
    ];
    let mut seed: u64 = 0x2545_f491_4f6c_dd1d;
    let mut next = |n: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        usize::try_from(seed % n as u64).unwrap_or_default()
    };
    for _ in 0..3000 {
        let argv: Vec<String> = (0..1 + next(4))
            .map(|_| {
                (0..next(7))
                    .map(|_| ALPHABET[next(ALPHABET.len())])
                    .collect()
            })
            .collect();
        let line = argv_line(argv.iter().map(String::as_str));
        for shell in [None, Some(Shell::Bash), Some(Shell::Zsh), Some(Shell::Dash)] {
            let words: Vec<String> = with_shell(shell, || tokenize(&line).0)
                .into_iter()
                .filter(|t| t.kind == Kind::Word)
                .map(|t| t.text.to_string())
                .collect();
            assert_eq!(words, argv, "{line:?} under {shell:?}");
        }
    }
}
