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
mod codex;
mod depth;
mod docs;
mod env_split;
mod expansion;
mod feeds;
mod limits;
mod nesting;
mod programs;
mod readings;
mod replays;
mod rereaders;
mod search;
mod spawns;
mod startup;
mod v1_24;
mod wrappers;
mod written;

/// The cases of v1.24.0's suite ported: replayed from the recording, or run by a test `v1_24::PORTED` names (267 once
/// `[operand-brace-expansion]` skipped `grep -if{.env,x} pat f`, 289 once the #4432 and #5784 cases that agree replay,
/// 287 once `[command-settings]` skipped three #5045 cases).
const CASES_PORTED: usize = 287;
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
        "gsd-secret-read-guard: host opt-in to deny on its own failure (#5784) > only the exact value deny opts in",
        "diverges: [guard-always-fail-closed] a malformed payload is the kernel's, which denies on the hook's failure; \
        no value of the variable opts in or out",
    ),
    (
        "gsd-secret-read-guard: host opt-in to deny on its own failure (#5784) > the guard-error causes are exactly the \
         three failure paths",
        "diverges: [guard-always-fail-closed] GUARD_ERROR_CAUSE names the causes of a crash policy the guard does not \
         have: it always denies on its own failure",
    ),
    (
        "gsd-secret-read-guard: host opt-in to deny on its own failure (#5784) > property: any value other than \
        exactly deny keeps a crash fail-open",
        "diverges: [guard-always-fail-closed] a malformed payload is the kernel's, which denies on the hook's failure; \
        no value of the variable opts in or out",
    ),
    (
        "gsd-secret-read-guard: host opt-in to deny on its own failure (#5784) > opted in: malformed JSON (the outer \
        catch) blocks as guard-error",
        "runtime: the kernel reads the event and applies on_failure, which is deny here (F7: SpecForge fails closed)",
    ),
    (
        "gsd-secret-read-guard: host opt-in to deny on its own failure (#5784) > opted in: a reading that fails blocks \
        as guard-error, after its diagnostic",
        "diverges: [guard-always-fail-closed] the crash fixture NODE_OPTIONS loads makes upstream's guard fail; ours \
        reads the command, so it answers as for any other call",
    ),
    (
        "gsd-secret-read-guard: host opt-in to deny on its own failure (#5784) > opted in: a stack overflow after the \
        scans is still command-too-complex, not guard-error",
        "diverges: [guard-always-fail-closed] the crash fixture NODE_OPTIONS loads makes upstream's guard fail; ours \
        reads the command, so it answers as for any other call",
    ),
    (
        "gsd-secret-read-guard: host opt-in to deny on its own failure (#5784) > opted in: a stack overflow on a Read \
        blocks as guard-error, cause hook-error, not command-too-complex",
        "diverges: [guard-always-fail-closed] the crash fixture NODE_OPTIONS loads makes upstream's guard fail; ours \
        reads the command, so it answers as for any other call",
    ),
    (
        "gsd-secret-read-guard: host opt-in to deny on its own failure (#5784) > opted in: an error after the scans \
        that is not an overflow blocks as guard-error, cause hook-error",
        "diverges: [guard-always-fail-closed] the crash fixture NODE_OPTIONS loads makes upstream's guard fail; ours \
        reads the command, so it answers as for any other call",
    ),
    (
        "gsd-secret-read-guard: host opt-in to deny on its own failure (#5784) > opted in: an error inside the scans \
        that is not an overflow blocks as guard-error, cause hook-error",
        "diverges: [guard-always-fail-closed] the crash fixture NODE_OPTIONS loads makes upstream's guard fail; ours \
        reads the command, so it answers as for any other call",
    ),
    (
        "gsd-secret-read-guard: host opt-in to deny on its own failure (#5784) > unset: the same overflow after the \
        scans is command-too-complex",
        "diverges: [guard-always-fail-closed] the crash fixture NODE_OPTIONS loads makes upstream's guard fail; ours \
        reads the command, so it answers as for any other call",
    ),
    (
        "gsd-secret-read-guard: hooks.secret_read_exempt (#4432) > Bash absolute path honors the exemption",
        "diverges: [secret-read-exempt-inert] an exempted file committed at HEAD is still denied",
    ),
    (
        "gsd-secret-read-guard: hooks.secret_read_exempt (#4432) > Bash exemption requires a read-only command line",
        "diverges: [secret-read-exempt-inert] an exempted file committed at HEAD is still denied",
    ),
    (
        "gsd-secret-read-guard: hooks.secret_read_exempt (#4432) > Bash exemption: an env -S string is judged under \
        the reading that splits it (#5514)",
        "diverges: [secret-read-exempt-inert] an exempted file committed at HEAD is still denied",
    ),
    (
        "gsd-secret-read-guard: hooks.secret_read_exempt (#4432) > Grep path honors the exemption",
        "diverges: [secret-read-exempt-inert] an exempted file committed at HEAD is still denied",
    ),
    (
        "gsd-secret-read-guard: hooks.secret_read_exempt (#4432) > an exempt operand does not end the scan",
        "diverges: [secret-read-exempt-inert] the exempted file is still denied, so it is the read named, not the .env \
        after it",
    ),
    (
        "gsd-secret-read-guard: hooks.secret_read_exempt (#4432) > exemption is not .env-specific",
        "diverges: [secret-read-exempt-inert] an exempted file committed at HEAD is still denied",
    ),
    (
        "gsd-secret-read-guard: hooks.secret_read_exempt (#4432) > missing cwd falls back to the process cwd",
        "diverges: [secret-read-exempt-inert] an exempted file committed at HEAD is still denied",
    ),
    (
        "gsd-secret-read-guard: hooks.secret_read_exempt (#4432) > one listed committed file is readable",
        "diverges: [secret-read-exempt-inert] an exempted file committed at HEAD is still denied",
    ),
    (
        "gsd-secret-read-guard: hooks.secret_read_exempt (#4432) > option-value absolute path honors the exemption",
        "diverges: [secret-read-exempt-inert] an exempted file committed at HEAD is still denied",
    ),
    (
        "gsd-secret-read-guard: hooks.secret_read_exempt (#4432) > relative Read path resolves against the payload cwd",
        "diverges: [secret-read-exempt-inert] an exempted file committed at HEAD is still denied",
    ),
    (
        "gsd-secret-read-guard: hooks.secret_read_exempt (#4432) > two listed files each readable, unlisted .env \
        blocked",
        "diverges: [secret-read-exempt-inert] an exempted file committed at HEAD is still denied",
    ),
    (
        "gsd-secret-read-guard: hooks.secret_read_exempt (#4432) > Kimi ReadFile honors the exemption",
        "runtime: Kimi's ReadFile tool has no renderer here",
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
    (
        "gsd-secret-read-guard: bundled short-flag clusters (#5046) > expansion form matches its unbundled form: grep \
         -if{.env,x} pat f",
        "diverges: [operand-brace-expansion] bash expands it to grep -if.env -ifx, so -f reads .env and it is denied",
    ),
    (
        "gsd-secret-read-guard: command-valued git config (#5045) > allows \"git -c core.pager='cat .env' log\"",
        "diverges: [command-settings] git runs core.pager as a shell command, which prints .env on a terminal, so it \
         is denied",
    ),
    (
        "gsd-secret-read-guard: command-valued git config (#5045) > allows \"git -c alias.x='echo .env' x\"",
        "diverges: [command-settings] the alias runs `git echo .env`, judged as that command is: its operand .env is \
         a read",
    ),
    (
        "gsd-secret-read-guard: command-valued git config (#5045) > property: ordinary config values mentioning \
         secret reads are still data",
        "diverges: [command-settings] its core.pager values are commands git runs, so `cat .env` there is denied; \
         its user.name and diff.externalCommand values stay allowed",
    ),
    (
        "gsd-secret-read-guard: the default of a ${…} word is a name the command reads (#6132) > many expansions in one word are judged in bounded time",
        "diverges: [expansion-too-complex] a word of 2,000 defaults is denied as command-too-complex, where upstream names the word",
    ),
    (
        "gsd-secret-read-guard: the command inside an env -S string (#5514) > blocks: a ${label} in a string, when skipping it overflows the parser, in ${passes} passes",
        "diverges: [nesting-code] the skipped body nests past the 128-span cap, so the command is denied as too nested before the split read is named",
    ),
    (
        "gsd-secret-read-guard: the command inside an env -S string (#5514) > the hook emits a read the scan found before the crash verdict a throw brings",
        "diverges: [nesting-code] the same command: denied as too nested, where upstream emits the read before its crash verdict",
    ),
    (
        "gsd-secret-read-guard: the command inside an env -S string (#5514) > the env -S readings share the command's one scan budget, and keep its command-too-complex deny > a stack overflow in the debugger-spawn check is denied as command-too-complex, with no split and after one",
        "runtime: the case injects a failing debugger-spawn check into scanBashReadings, a JS function with no counterpart",
    ),
    (
        "gsd-secret-read-guard: the command inside an env -S string (#5514) > the env -S readings share the command's one scan budget, and keep its command-too-complex deny > the env -S readings together spend 13 times the characters and 14 times the separators",
        "diverges: [scan-budget-tokens] the case measures upstream's character and separator budget (workSpent), which the guard does not have",
    ),
    (
        "gsd-secret-read-guard: the command inside an env -S string (#5514) > the env -S readings share the command's one scan budget, and keep its command-too-complex deny > the shared character budget at ${label}",
        "diverges: [scan-budget-tokens] the case measures upstream's character and separator budget (workSpent), which the guard does not have",
    ),
    (
        "gsd-secret-read-guard: the command inside an env -S string (#5514) > the env -S readings share the command's one scan budget, and keep its command-too-complex deny > the shared separator budget at ${label}",
        "diverges: [scan-budget-tokens] the case measures upstream's character and separator budget (workSpent), which the guard does not have",
    ),
    (
        "gsd-secret-read-guard: the command inside an env -S string (#5514) > the env -S readings share the command's one scan budget, and keep its command-too-complex deny > property: each budget is met exactly at the readings' total, and one less denies",
        "diverges: [scan-budget-tokens] the case measures upstream's character and separator budget (workSpent), which the guard does not have",
    ),
    (
        "regressions: #5255 — dollar-quoting ($'…' and $\"…\") > a $'…' word with no value to check is denied, never waved through > an error in the ANSI-C reading does not cost the plain reading's verdict",
        "diverges: [nesting-code] the plain reading of the body nests past the span cap too, so the command is denied as too nested",
    ),
    (
        "regressions: #5255 — dollar-quoting ($'…' and $\"…\") > a command the scan cannot finish is denied as command-too-complex (#5255) > a read before a nesting the scan finishes is still reported as the read",
        "diverges: [nesting-code] a nesting of 1,000 spans is past the span cap, so it is the denial, not the read before it",
    ),
    (
        "regressions: #5255 — dollar-quoting ($'…' and $\"…\") > a command that needs more than the scan budget is denied as command-too-complex (#5255) > the budget is eight times the length cap, and half a million separators",
        "diverges: [scan-budget-tokens] the case measures upstream's character and separator budget (workSpent), which the guard does not have",
    ),
    (
        "regressions: #5255 — dollar-quoting ($'…' and $\"…\") > a command that needs more than the scan budget is denied as command-too-complex (#5255) > in process: a read on the line before ${label} is still named",
        "diverges: [nesting-code] the span cap, or (`[expansion-too-complex]`) the readers budget the plain reading of a balanced `${…}` spends, stops the scan, so the command is denied as too nested or too complex, not as the read before it",
    ),
    (
        "regressions: #5255 — dollar-quoting ($'…' and $\"…\") > a command that needs more than the scan budget is denied as command-too-complex (#5255) > in process: the scan budget is compared at limit - 1, limit and limit + 1",
        "diverges: [scan-budget-tokens] the case measures upstream's character and separator budget (workSpent), which the guard does not have",
    ),
    (
        "regressions: #5255 — dollar-quoting ($'…' and $\"…\") > a command that needs more than the scan budget is denied as command-too-complex (#5255) > in process: the readers' step budget is compared at limit - 1, limit and limit + 1",
        "diverges: [scan-budget-tokens] the case measures upstream's character and separator budget (workSpent), which the guard does not have",
    ),
    (
        "regressions: #5255 — dollar-quoting ($'…' and $\"…\") > a command that needs more than the scan budget is denied as command-too-complex (#5255) > in process: the separator budget is compared at limit - 1, limit and limit + 1",
        "diverges: [scan-budget-tokens] the case measures upstream's character and separator budget (workSpent), which the guard does not have",
    ),
    (
        "regressions: #5255 — dollar-quoting ($'…' and $\"…\") > a command that needs more than the scan budget is denied as command-too-complex (#5255) > in process: the same kind of script inside `$( )` is denied between 3,000 and 5,000 characters",
        "diverges: [scan-budget-tokens] the 3,000-character script is read (limits.rs); the 5,000-character one needs 522,048 tokens and is allowed",
    ),
    (
        "regressions: #5255 — dollar-quoting ($'…' and $\"…\") > a command that needs more than the scan budget is denied as command-too-complex (#5255) > in process: the debugger-spawn check spends what the secret scan left",
        "diverges: [scan-budget-tokens] the case measures upstream's character and separator budget (workSpent), which the guard does not have",
    ),
    (
        "regressions: #5255 — dollar-quoting ($'…' and $\"…\") > a command that needs more than the scan budget is denied as command-too-complex (#5255) > in process: the readings, the second look and the heredoc passes draw on one budget",
        "diverges: [scan-budget-tokens] the case measures upstream's character and separator budget (workSpent), which the guard does not have",
    ),
    (
        "regressions: #5255 — dollar-quoting ($'…' and $\"…\") > a command that needs more than the scan budget is denied as command-too-complex (#5255) > in process: a commit message holding a reading trigger is scanned to about 70,000 characters",
        "diverges: [scan-budget-tokens] a `cat` heredoc body is data, so a commit message is read whole past 77,000 characters and allowed",
    ),
    (
        "regressions: #5255 — dollar-quoting ($'…' and $\"…\") > zsh's arithmetic: a quote in `$(( ))`, `(( ))` or `$[ ]` is not a quote > property: tokenize and doubleQuoteEnd end a \"…\" in the same place under every reading",
        "runtime: a property of two JS readers (tokenize, doubleQuoteEnd); here both step by `param_reader::dq_element`",
    ),
    (
        "nothing the scanner denied before #5255 is allowed > property: every command the frozen scanner denies, the hook denies",
        "runtime: the frozen pre-#5255 scanner is a Node fixture (secret-read-guard-base-scanner.cjs) the port does not run",
    ),
    (
        "nothing the scanner denied before #5255 is allowed > the frozen scanner is what it says: it misses the reads #5255 is about",
        "runtime: the frozen pre-#5255 scanner is a Node fixture (secret-read-guard-base-scanner.cjs) the port does not run",
    ),
];

/// Cases accounted as skipped whose calls are still replayed: each holds a call the replay cannot judge, and its other
/// calls must agree.
const REPLAYED_IN_PART: &[(&str, &str)] = &[(
    "gsd-secret-read-guard: host opt-in to deny on its own failure (#5784) > opted in: verdicts on a parsed payload are \
     unchanged",
    "runtime: its null payload is the kernel's to read, a payload with no tool is no tool event; its two parsed \
     payloads are replayed",
)];

/// Whether a recorded call belongs to a case `SKIPPED` names, or lies under one: it is not judged.
fn skipped(path: &str) -> bool {
    skipped_by(SKIPPED, path)
}

/// Whether one of `entries` names the call at `path`, as the accounting reads an entry.
fn skipped_by(entries: &[(&str, &str)], path: &str) -> bool {
    entries.iter().any(|(p, _)| accounting::names(p, path))
}

/// `judge` reads a skip entry as the accounting does: `d > blocks: x` names the case `d > blocks: xy` for both, so no
/// case is counted as skipped while its calls are still judged.
#[test]
fn judge_reads_a_skip_entry_as_the_accounting_does() {
    let entries = [("d > blocks: x", "runtime: one entry, two cases")];
    let suite = "describe('d', () => {\n  test('blocks: x', () => {});\n  test('blocks: xy', () => {});\n});\n";
    accounting::account(suite, &[], &entries);
    assert!(skipped_by(&entries, "d > blocks: xy"));
}

/// The answer a recorded call expects of our hook: deny with upstream's typed `code` and `path`, or allow.
fn judge(call: &corpus::Call) -> Option<Result<(), String>> {
    if skipped(&call.path) {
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

#[test]
fn secret_read_guard_matches_upstreams_cases() {
    // v1.24.0's recording holds 4339 calls; 128 carry no payload to judge: 57 over the recorder's input cap
    // (`input: null`, which `limits.rs` writes out by hand) and 71 malformed-JSON payloads of the crash-policy cases
    let calls = corpus::calls(RECORDING);
    let unjudged = calls.iter().filter(|c| c.input.is_none()).count();
    assert_eq!((calls.len(), unjudged), (4339, 128), "recorded calls");
    let cases = ported();
    assert!(cases.len() >= CASES_PORTED, "{} cases ported", cases.len());
}

/// The calls of v1.24.0's recording `judge` replays (`Some`): the rest are skipped cases, crash-policy calls and calls
/// with no payload. A `judge` that skips too much, or a payload `claude_facts` stops reading, lowers it.
const CALLS_JUDGED: usize = 4100;

#[test]
fn the_replay_judges_every_call_it_can() {
    let judged = corpus::calls(RECORDING)
        .iter()
        .filter(|c| judge(c).is_some())
        .count();
    assert_eq!(judged, CALLS_JUDGED, "calls judged");
}

/// The replay's positive control: the recording with its first replayed allow flipped to upstream's block (status 2)
/// fails the replay.
#[test]
#[should_panic(expected = "1 calls differ")]
fn the_replay_fails_when_a_recorded_answer_flips() {
    let first = corpus::calls(RECORDING)
        .iter()
        .position(|c| c.status == 0 && judge(c) == Some(Ok(())))
        .expect("a replayed allow");
    let mut recorded: Vec<Value> = serde_json::from_str(RECORDING).expect("a recording is JSON");
    recorded[first]["status"] = 2.into();
    corpus::replay(SUITE, &Value::from(recorded).to_string(), judge);
}

#[test]
fn secret_read_guard_accounts_for_every_upstream_case() {
    accounting::account(SUITE, &ported(), &[SKIPPED, REPLAYED_IN_PART].concat());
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
