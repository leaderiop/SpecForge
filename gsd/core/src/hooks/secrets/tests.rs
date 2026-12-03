//! Ported from gsd-core v1.24.0 tests/gsd-secret-read-guard.test.cjs, MIT, Copyright (c) 2026 Open GSD; see gsd/core/LICENSE-GSD
//!
//! The suite's every call to the hook is replayed: `parity/upstream/v1.24.0/hook-cases/gsd-secret-read-guard.json`
//! holds the payloads upstream's tests sent and the answers upstream's hook gave (recorded by
//! `gsd/parity/record-hook-cases.cjs`). Each is run through `secret_read_guard`, which must deny exactly where
//! upstream blocked and name the same file. The calls too long to record (over 2000 characters: the 1 MiB limit,
//! the 20000-unit dense values) are written out below and in `v1_24`; the rest are skipped by describe block, each
//! with its reason.

use serde_json::Value;

use super::*;
use crate::hooks::{accounting, corpus};

mod ansi_c;
mod braces;
mod depth;
mod env_split;
mod expansion;
mod feeds;
mod nesting;
mod readings;
mod replays;
mod rereaders;
mod search;
mod v1_24;
mod wrappers;

const SUITE: &str = include_str!(gsd_kit::snapshot!("tests/gsd-secret-read-guard.test.cjs"));
const RECORDING: &str = include_str!(gsd_kit::snapshot!("hook-cases/gsd-secret-read-guard.json"));

const SKIPPED: &[(&str, &str)] = &[
    (
        "gsd-secret-read-guard: Kimi vocabulary",
        "runtime: Kimi's tool names (ReadFile, Shell) have no renderer here",
    ),
    (
        "gsd-secret-read-guard: gsd-debugger CLI spawn (#5214) > the Kimi Shell vocabulary is covered too",
        "runtime: Kimi's Shell tool",
    ),
    (
        "gsd-secret-read-guard: scope and crash policy > non-object payloads and a missing tool_name exit 0",
        "runtime: the kernel reads the event; a payload with no tool is no tool event",
    ),
    (
        "gsd-secret-read-guard: scope and crash policy > malformed JSON fails OPEN (declared HOOK_ON_CRASH.ALLOW)",
        "runtime: the kernel reads the event and applies on_failure, which is deny here (F7: SpecForge fails closed)",
    ),
    (
        "gsd-secret-read-guard: host opt-in to deny on its own failure (#5784)",
        "diverges: [guard-always-fail-closed] the host's opt-in, the crash fixtures loaded by NODE_OPTIONS and the \
         guard-error causes test a crash policy the guard does not have: it always denies on its own failure",
    ),
    (
        "gsd-secret-read-guard: hooks.secret_read_exempt (#4432)",
        "diverges: [secret-read-exempt-inert] an exempted file committed at HEAD is still denied",
    ),
    (
        "gsd-secret-read-guard: the default of a ${…} word is a name the command reads (#6132) > blocks: a default past \
         the nesting bound (fails closed)",
        "diverges: [expansion-too-complex] denied as command-too-complex, where upstream names the word",
    ),
    (
        "gsd-secret-read-guard: the default of a ${…} word is a name the command reads (#6132) > blocks: thirty-three \
         levels around a split name",
        "diverges: [expansion-too-complex] denied as command-too-complex, where upstream names the word",
    ),
    (
        "gsd-secret-read-guard: the default of a ${…} word is a name the command reads (#6132) > blocks: thirteen \
         optional groups (fails closed)",
        "diverges: [expansion-too-complex] denied as command-too-complex, where upstream names the word",
    ),
    (
        "gsd-secret-read-guard: the default of a ${…} word is a name the command reads (#6132) > blocks: thirty-one \
         levels around a split name",
        "diverges: [expansion-too-complex] the balanced word's variant `.env` is named, where upstream names the \
         unbalanced word its first `}` leaves",
    ),
    (
        "gsd-secret-read-guard: the default of a ${…} word is a name the command reads (#6132) > blocks: a default \
         holding a quoted expansion",
        "diverges: [expansion-too-complex] the balanced word's variant `.env` is named, where upstream names the \
         unbalanced word its first `}` leaves",
    ),
    (
        "gsd-secret-read-guard: gsd-debugger CLI spawn (#5214) > blocks: 65 alternatives, past the expansion limit \
         (#6439)",
        "diverges: [expansion-too-complex] denied as brace-list-too-complex, where upstream counts a launch",
    ),
    (
        "readings: an error, the block reported, and the heredoc tag > #5513's earlier tag reading: a heredoc tag \
         holding a $'…' span nested past the limit is denied by name (#6136)",
        "diverges: [nesting-code] denied as the read the earlier tag reading finds in the body at the limit",
    ),
    (
        "regressions: #5255 — dollar-quoting ($'…' and $\"…\") > pinned: the shapes the header lists under \
         \"Documented gaps\" stay allowed (#5255) > allowed: \": <<${x#'}'}\\n${x#'}'}\\ncat .env\\n\"",
        "diverges: [heredoc-tag-quoted-pattern] bash 5.3 runs the read after the body, so it is denied",
    ),
];

/// Whether a recorded call belongs to a case `SKIPPED` names, or lies under one: it is not judged.
fn skipped(path: &str) -> bool {
    SKIPPED.iter().any(|(p, _)| {
        path == *p
            || path
                .strip_prefix(p)
                .is_some_and(|rest| rest.starts_with(" > "))
    })
}

/// The answer a recorded call expects of our hook: deny with upstream's typed `code` and `path`, or allow.
fn judge(call: &corpus::Call) -> Option<Result<(), String>> {
    // a host's opt-in to deny on the hook's own failure (#5784): ours always does (`[guard-always-fail-closed]`)
    if skipped(&call.path) || call.env.get("GSD_SECRET_READ_GUARD_ON_CRASH").is_some() {
        return None;
    }
    let facts = corpus::claude_facts(call.input.as_ref()?)?;
    let answer = secret_read_guard(&facts);
    let blocked = call.status == 2;
    let denied = answer.decision == Some(Decision::Deny);
    if blocked != denied {
        return Some(Err(format!(
            "upstream {} and we {}: {}",
            if blocked { "blocked" } else { "allowed" },
            if denied { "deny" } else { "allow" },
            call.input
                .as_ref()
                .map(Value::to_string)
                .unwrap_or_default()
        )));
    }
    if blocked {
        let reason = answer.reason.unwrap_or_default();
        let (code, path) = (
            call.out["code"].as_str().unwrap_or_default(),
            call.out["path"].as_str().unwrap_or_default(),
        );
        let said = match code {
            "secret-read" => reason.contains(&format!("would read '{path}'")),
            "glob-too-complex" => reason.contains("more than 64 alternatives"),
            "command-too-large" => reason.contains("over 1048576 characters"),
            "debugger-cli-spawn" => reason.contains(&format!("'--agent {path}'")),
            // one code for every nesting limit, its reason naming the limit (`[nesting-code]`)
            "nesting-too-deep" => {
                reason.contains(&format!("nested past {MAX_NESTING_DEPTH} scripts"))
            }
            "split-string-too-deep" => reason.contains(&format!(
                "nests env -S strings past {MAX_NESTING_DEPTH} levels"
            )),
            // a too-complex reason, or the span cap where upstream's stack overflows (`[nesting-code]`)
            "command-too-complex" => reason.contains("is denied rather than read"),
            "ansi-c-unterminated" => reason.contains("an unterminated $'…' word"),
            "ansi-c-undecodable" => reason.contains("a $'…' escape no shell decodes"),
            other => panic!("a code we do not know: {other}"),
        };
        if !said {
            let input = call
                .input
                .as_ref()
                .map(Value::to_string)
                .unwrap_or_default();
            return Some(Err(format!(
                "upstream {code} {path}; we: {reason}; on {input}"
            )));
        }
    }
    Some(Ok(()))
}

fn ported() -> Vec<String> {
    let mut ported = corpus::replay(SUITE, RECORDING, judge);
    // The two cases about the 1 MiB limit send a command too large to record.
    let big = |n: usize| Facts {
        class: "shell".into(),
        tool: "Bash".into(),
        input: serde_json::json!({"command": format!("echo {}", "a".repeat(n - 5))}),
        ..Facts::default()
    };
    let over = secret_read_guard(&big(MAX_COMMAND_LENGTH + 1));
    assert!(
        over.reason
            .unwrap_or_default()
            .contains("over 1048576 characters")
    );
    ported.push("gsd-secret-read-guard: Bash blocks > denies a command over 1 MiB as command-too-large without scanning it".into());
    for n in [MAX_COMMAND_LENGTH, MAX_COMMAND_LENGTH - 1] {
        assert_eq!(secret_read_guard(&big(n)).decision, None, "{n} bytes");
    }
    ported.push("gsd-secret-read-guard: Bash allows > allows benign commands at exactly 1 MiB and 1 MiB - 1".into());
    ported.extend(
        v1_24::PORTED
            .iter()
            .flat_map(|(_, cases)| cases.iter().map(ToString::to_string)),
    );
    ported
}

use crate::hooks::pending;

#[test]
fn secret_read_guard_matches_upstreams_cases() {
    // v1.19.0's recording held 1230 calls (10 over the input cap, `input: null`; 1 malformed JSON) and 100 cases
    // ported; v1.24.0's waits for its re-port in PENDING_RESYNC, which is done when it replays and accounts.
    let check = || {
        accounting::account(SUITE, &ported(), SKIPPED);
        let calls = corpus::calls(RECORDING)
            .iter()
            .filter(|c| c.input.is_some())
            .count();
        let cases = ported();
        assert!(calls >= 1219, "{calls} recorded payloads");
        assert!(cases.len() >= 100, "{} cases ported", cases.len());
    };
    let path = "tests/gsd-secret-read-guard.test.cjs";
    if pending::is_pending(path) {
        pending::assert_still_pending(path, check);
        return;
    }
    check();
}

#[test]
fn secret_read_guard_accounts_for_every_upstream_case() {
    let path = "tests/gsd-secret-read-guard.test.cjs";
    if pending::is_pending(path) {
        pending::assert_still_pending(path, || accounting::account(SUITE, &ported(), SKIPPED));
        return;
    }
    accounting::account(SUITE, &ported(), SKIPPED);
}

/// The guard reads `specforge files` as it reads any command: an operand that names a secret is a read, whatever the
/// verb and its walk flags, and a search pattern is an operand.
#[test]
fn a_search_pattern_naming_a_secret_reads_as_an_operand() {
    let denied = |command: &str| v1_24::bash(command).decision == Some(Decision::Deny);
    for command in [
        r"specforge files search '\.env' file.md",
        "specforge files search --hidden --no-ignore KEY .env",
        "specforge files read .env",
        "specforge files read .env --pick .text",
    ] {
        assert!(denied(command), "{command}");
    }
    for command in [
        r"specforge files search '\.env\b' file.md",
        "specforge files read .env.example",
    ] {
        assert!(!denied(command), "{command}");
    }
}
