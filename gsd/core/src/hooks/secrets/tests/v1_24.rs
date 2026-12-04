//! Ported from gsd-core v1.24.0 tests/gsd-secret-read-guard.test.cjs, MIT, Copyright (c) 2026 Open GSD; see gsd/core/LICENSE-GSD
//!
//! What the v1.24.0 recording cannot replay of that suite: the calls over the recorder's input cap, written out by
//! hand, the "in process" cases that call the scan directly, run here through the hook, and upstream's properties
//! walked over their whole domain rather than one run's draws. Each row is a Bash command and the answer upstream's
//! test asserts; `PORTED` names, for the accounting, the test that runs each case.

use super::*;

/// The cases of v1.24.0's suite the recording does not replay (over `REC_INPUT_MAX`, or in process), by the test that
/// runs them: the accounting counts them as ported.
pub const PORTED: &[(&str, &[&str])] = &[
    (
        "v1_24::a_mebibyte_of_wrappers_is_walked_in_linear_time",
        &[
            "gsd-secret-read-guard: gsd-debugger CLI spawn (#5214) > blocks: 1 MiB of leading timeout wrappers finishes inside the hook budget",
            "gsd-secret-read-guard: gsd-debugger CLI spawn (#5214) > a ${bytes}-byte command is denied as ${code}",
        ],
    ),
    (
        "v1_24::a_long_or_dense_cluster_is_judged_as_a_short_one",
        &[
            "gsd-secret-read-guard: bundled short-flag clusters (#5046) > dense value, ${n} units: `.env` x N + `.example` is allowed",
            "gsd-secret-read-guard: bundled short-flag clusters (#5046) > dense value, ${n} units: `.envrc` x N is allowed",
            "gsd-secret-read-guard: bundled short-flag clusters (#5046) > dense value, ${n} units: `.envrc` x N + `/.env` is blocked",
            "gsd-secret-read-guard: bundled short-flag clusters (#5046) > dense value, ${n} units: `.env` x N is blocked",
        ],
    ),
    (
        "limits::long_runs_of_one_shape_are_judged_whole",
        &[
            "gsd-secret-read-guard: gh api fields and httpie request items that read a file (#5825) > a long operand is judged in linear time",
            "gsd-secret-read-guard: a lone brace among arguments is an ordinary word (#6438) > many reserved words, redirections and assignments before a brace are judged in linear time",
            "gsd-secret-read-guard: a lone brace among arguments is an ordinary word (#6438) > many lone braces in one segment are judged in linear time",
            "gsd-secret-read-guard: a heredoc left waiting by a substitution closed on its line (#5515) > many line continuations after many pending tags are judged in linear time",
            "gsd-secret-read-guard: a heredoc left waiting by a substitution closed on its line (#5515) > many orphans in one command are judged in linear time",
            "gsd-secret-read-guard: the default of a ${…} word is a name the command reads (#6132) > allows: ${label}",
        ],
    ),
    (
        "limits::an_env_split_string_is_judged_whole_however_long",
        &[
            "gsd-secret-read-guard: gsd-debugger CLI spawn (#5214) > a reading that cannot finish is not read as no launch (#5441)",
            "gsd-secret-read-guard: the command inside an env -S string (#5514) > blocks: ${label}, 1 MiB, in one pass",
            "gsd-secret-read-guard: the command inside an env -S string (#5514) > blocks: a read with a 1,000,000-slash word in an env -S string, in two passes",
            "gsd-secret-read-guard: the command inside an env -S string (#5514) > blocks: a ${label} after a string whose split overflows the parser, in one pass",
            "gsd-secret-read-guard: the command inside an env -S string (#5514) > blocks: a launch after a string only the other dialects read slowly, in one pass",
            "gsd-secret-read-guard: the command inside an env -S string (#5514) > blocks: a launch after a deeply nested env -S chain, in one pass",
            "gsd-secret-read-guard: the command inside an env -S string (#5514) > the env -S readings share the command's one scan budget, and keep its command-too-complex deny > a command that spends the budget only under a splitting reading is denied as command-too-complex",
            "gsd-secret-read-guard: the command inside an env -S string (#5514) > the env -S readings share the command's one scan budget, and keep its command-too-complex deny > an env -S string whose split command overflows the debugger-spawn tokenizer is denied as command-too-complex",
            "gsd-secret-read-guard: the command inside an env -S string (#5514) > the env -S readings share the command's one scan budget, and keep its command-too-complex deny > a command that spends most of the budget under the first reading gets no fresh budget for the next",
            "gsd-secret-read-guard: the command inside an env -S string (#5514) > the env -S readings share the command's one scan budget, and keep its command-too-complex deny > with no env -S option, a block that is not a read or a launch is emitted as next emits it",
        ],
    ),
    (
        "limits::a_scan_that_cannot_finish_is_denied_and_a_read_before_it_named",
        &[
            "regressions: #5255 — dollar-quoting ($'…' and $\"…\") > a $'…' word with no value to check is denied, never waved through > in process: a megabyte of `$` is read once, not once per character",
            "regressions: #5255 — dollar-quoting ($'…' and $\"…\") > a command the scan cannot finish is denied as command-too-complex (#5255) > a nesting deep enough to overflow the stack is denied, with or without a read before it",
            "regressions: #5255 — dollar-quoting ($'…' and $\"…\") > a command the scan cannot finish is denied as command-too-complex (#5255) > an overflow in an ANSI-C reading is denied when no reading finds a read",
            "regressions: #5255 — dollar-quoting ($'…' and $\"…\") > a command the scan cannot finish is denied as command-too-complex (#5255) > an overflow in the debugger-spawn scan is denied too",
            "regressions: #5255 — dollar-quoting ($'…' and $\"…\") > a command the scan cannot finish is denied as command-too-complex (#5255) > in process: findSecretRead returns command-too-complex, and the next command is judged on its own",
            "gsd-secret-read-guard: host opt-in to deny on its own failure (#5784) > opted in: a command nested deep enough to overflow the stack is still command-too-complex",
            "regressions: #5255 — dollar-quoting ($'…' and $\"…\") > a command that needs more than the scan budget is denied as command-too-complex (#5255) > in process: a megabyte of `${unit}` spends the separator budget and is command-too-complex",
            "regressions: #5255 — dollar-quoting ($'…' and $\"…\") > a command that needs more than the scan budget is denied as command-too-complex (#5255) > in process: a megabyte of `${unit}` spends the budget and is command-too-complex",
            "regressions: #5255 — dollar-quoting ($'…' and $\"…\") > a command that needs more than the scan budget is denied as command-too-complex (#5255) > in process: a read only the dollar-quoting readings decode, before ${label}, is command-too-complex",
            "regressions: #5255 — dollar-quoting ($'…' and $\"…\") > a command that needs more than the scan budget is denied as command-too-complex (#5255) > in process: a read before 200,000 unclosed `$[` in a ${…} is still named",
            "regressions: #5255 — dollar-quoting ($'…' and $\"…\") > a command that needs more than the scan budget is denied as command-too-complex (#5255) > in process: 200,000 unclosed `$[` in a ${…} spend the budget and are command-too-complex",
            "regressions: #5255 — dollar-quoting ($'…' and $\"…\") > a command that needs more than the scan budget is denied as command-too-complex (#5255) > in process: a read after two dollar-quoted `$( )` levels around a 200,000-separator operand is still named",
            "regressions: #5255 — dollar-quoting ($'…' and $\"…\") > a command that needs more than the scan budget is denied as command-too-complex (#5255) > in process: the budget is per command",
            "regressions: #5255 — dollar-quoting ($'…' and $\"…\") > a command that needs more than the scan budget is denied as command-too-complex (#5255) > in process: a budget spent by an earlier command does not carry to the next",
        ],
    ),
    (
        "limits::a_command_at_the_length_cap_is_scanned_and_one_past_it_is_not",
        &[
            "regressions: #5255 — dollar-quoting ($'…' and $\"…\") > boundaries (#5255) > ${label}: LIMIT - 1 and LIMIT are scanned, LIMIT + 1 is command-too-large",
        ],
    ),
    (
        "limits::a_parameter_body_the_shell_closes_leaves_the_read_after_it_visible",
        &[
            "regressions: #5255 — dollar-quoting ($'…' and $\"…\") > ${…} is read past its quotes, spans and substitutions (#5255) > in process: the second look keeps its verdict when it spends the budget",
            "regressions: #5255 — dollar-quoting ($'…' and $\"…\") > ${…} is read past its quotes, spans and substitutions (#5255) > in process: the second look keeps its verdict when its plain scan spends its budget",
            "regressions: #5255 — dollar-quoting ($'…' and $\"…\") > ${…} is read past its quotes, spans and substitutions (#5255) > in process: a ${…} holding 130,000 backtick spans is scanned, not command-too-complex",
            "regressions: #5255 — dollar-quoting ($'…' and $\"…\") > ${…} is read past its quotes, spans and substitutions (#5255) > property: a ${…} body of pieces the shell closes leaves the read after it visible",
        ],
    ),
    (
        "limits::the_scan_answers_each_shape_of_result",
        &[
            "findSecretRead returns one result shape (#5255) > ${JSON.stringify(cmd)} -> ${JSON.stringify(want)}",
        ],
    ),
    (
        "limits::a_grep_glob_of_fifty_thousand_braces_is_too_complex",
        &[
            "regressions: #5255 — dollar-quoting ($'…' and $\"…\") > a command the scan cannot finish is denied as command-too-complex (#5255) > a Grep glob whose braces overflow the stack is denied as glob-too-complex",
        ],
    ),
    (
        "limits::a_script_of_upstreams_documented_reach_is_scanned",
        &[
            "regressions: #5255 — dollar-quoting ($'…' and $\"…\") > a command that needs more than the scan budget is denied as command-too-complex (#5255) > in process: a case-block script a shell reads from a heredoc is denied between 30,000 and 40,000 characters",
        ],
    ),
    (
        "nesting::a_script_nested_past_three_levels_is_denied",
        &[
            "regressions: #5255 — dollar-quoting ($'…' and $\"…\") > a body nested past MAX_NESTING_DEPTH is denied by name, never allowed unscanned (#6136) > ${label}: 1 to 3 layers scan, 4, 5, 6 and 10 are nesting-too-deep",
            "gsd-secret-read-guard: host opt-in to deny on its own failure (#5784) > opted in: a body nested past MAX_NESTING_DEPTH is still nesting-too-deep",
        ],
    ),
    (
        "ansi_c::the_decoders_match_the_shells_on_upstreams_oracle",
        &[
            "decodeAnsiC against bash 5.2 and zsh 5.9 > agrees with the committed oracle on all ${oracle.cases.length} spans, both shells",
        ],
    ),
    (
        "ansi_c::each_decoder_branch_gives_the_shells_value",
        &[
            "decodeAnsiC against bash 5.2 and zsh 5.9 > ${JSON.stringify(raw)} is ${JSON.stringify(bash)} to bash and ${JSON.stringify(zsh)} to zsh",
        ],
    ),
    (
        "ansi_c::an_escape_spelled_or_plain_string_decodes_to_itself",
        &[
            "decodeAnsiC against bash 5.2 and zsh 5.9 > property: an escape-spelled string decodes to itself in bash and zsh",
            "decodeAnsiC against bash 5.2 and zsh 5.9 > property: text with no backslash and no NUL is its own value in both shells",
        ],
    ),
];

/// What upstream's test asserts of a command.
pub(super) enum Want {
    Allow,
    /// Denied as a secret read, naming this word.
    Read(String),
    /// Denied as the debugger spawned from a shell.
    Debugger,
    /// Denied unscanned as too large.
    TooLarge,
    /// Denied with a reason holding this text.
    Says(&'static str),
}

/// Denied as a command the scan cannot finish: upstream's `command-too-complex`.
pub(super) fn too_complex() -> Want {
    Want::Says("is denied rather than read")
}

pub(super) fn read(path: &str) -> Want {
    Want::Read(path.into())
}

pub(super) fn bash(command: &str) -> HookOutput {
    secret_read_guard(&Facts {
        class: "shell".into(),
        tool: "Bash".into(),
        input: serde_json::json!({ "command": command }),
        ..Facts::default()
    })
}

/// The rows whose answer differs from `want`, each with what we said.
fn misses(rows: Vec<(String, Want)>) -> Vec<String> {
    rows.into_iter()
        .filter_map(|(command, want)| {
            let answer = bash(&command);
            let reason = answer.reason.unwrap_or_default();
            let denied = answer.decision == Some(Decision::Deny);
            let ok = match &want {
                Want::Allow => !denied,
                Want::Read(path) => denied && reason.contains(&format!("would read '{path}'")),
                Want::Debugger => denied && reason.contains("'--agent gsd-debugger'"),
                Want::TooLarge => denied && reason.contains("over 1048576 characters"),
                Want::Says(text) => denied && reason.contains(text),
            };
            let shown: String = command.chars().take(120).collect();
            (!ok).then(|| {
                format!(
                    "{shown:?}: {}",
                    if denied { reason } else { "allowed".into() }
                )
            })
        })
        .collect()
}

pub(super) fn holds(rows: Vec<(String, Want)>) {
    let n = rows.len();
    let missed = misses(rows);
    assert!(
        missed.is_empty(),
        "{} of {n} rows differ:\n{}",
        missed.len(),
        missed.join("\n")
    );
}

const WRAPPERS: [&str; 37] = [
    "timeout 5",
    "timeout -s KILL 5",
    "timeout --signal=KILL --kill-after=2 5",
    "timeout --foreground 5",
    "nice -n 5",
    "nice -5",
    "nice -n5",
    "nice --adjustment=5",
    "nice --adjustment 5",
    "timeout 5 --",
    "timeout -- 5",
    "env -P /usr/bin",
    "env -i",
    "env -u HOME",
    "env -C /tmp",
    "env -i A=1",
    "env --",
    "env -0",
    "command -p",
    "command --",
    "time -p",
    "time -f %e",
    "stdbuf -oL",
    "stdbuf -i0 -oL -eL",
    "stdbuf --output=L",
    "setsid",
    "setsid -w",
    "exec",
    "exec -a name",
    "nohup",
    "sudo -u root",
    "sudo -E",
    "sudo --",
    "sudo -u root -g wheel",
    "doas -u root",
    "nice -n 5 timeout -s KILL 5 env -i",
    "sudo -n timeout 5 nohup",
];
const NESTED: &str = "bash -c 'cat .env'";

/// Upstream's property draws 1–3 wrappers that hold no inner `timeout`/`env`; here every stack of up to 40 is
/// walked, the wrappers taken in a fixed rotation.
#[test]
fn any_wrapper_stack_in_front_of_a_nested_read_is_read() {
    let rows = (0..=40)
        .map(|depth| {
            let stack: Vec<&str> = (0..depth)
                .map(|k| WRAPPERS[(k * 7 + depth) % WRAPPERS.len()])
                .collect();
            (format!("{} {NESTED}", stack.join(" ")), read(".env"))
        })
        .collect();
    holds(rows);
}

/// `property: stacked timeout wrappers only change the verdict through the final agent`, over its whole domain (the
/// recording holds one run's draws).
#[test]
fn the_debugger_is_seen_through_stacked_wrappers() {
    let mut rows: Vec<(String, Want)> = Vec::new();
    for depth in 0..=40 {
        let stack = "timeout 1 ".repeat(depth);
        rows.push((
            format!("{stack}claude --agent gsd-debugger"),
            Want::Debugger,
        ));
        rows.push((format!("{stack}claude --agent gsd-executor"), Want::Allow));
    }
    holds(rows);
}

/// 1 MiB of `timeout 1 ` in front of the debugger: the walk is linear, so it is scanned inside upstream's 4 s kill
/// bound; one byte more is refused unscanned. The bound is on work, not time: the quadratic walk this replaced
/// (`unwrap_timeout`, a `resolve` per wrapper) took 2.85 s here against 0.34 s, inside any safe wall-clock bound.
#[test]
fn a_mebibyte_of_wrappers_is_walked_in_linear_time() {
    const TAIL: &str = "claude --agent gsd-debugger";
    let padded = |bytes: usize| {
        let base = format!("{}{TAIL}", "timeout 1 ".repeat((bytes - TAIL.len()) / 10));
        let pad = " ".repeat(bytes - base.len());
        base + &pad
    };
    let command = padded(MAX_COMMAND_LENGTH - 1);
    let words = command.split_whitespace().count();
    command::RESOLVED_WORDS.with(|n| n.set(0));
    holds(vec![(command, Want::Debugger)]);
    // One `resolve` of the segment per scan (the secret read, the debugger spawn): linear in the words.
    let resolved = command::RESOLVED_WORDS.with(std::cell::Cell::get);
    assert!(
        resolved <= 2 * words,
        "the 1 MiB scan resolved {resolved} words of {words}"
    );
    holds(vec![
        (padded(MAX_COMMAND_LENGTH), Want::Debugger),
        (padded(MAX_COMMAND_LENGTH + 1), Want::TooLarge),
    ]);
}

/// The 20000-unit dense values are over 80 000 characters, more than upstream's recorder stores (the 199–201-unit rows
/// replay); the `.a` interleave with a space before `pat` is a variant of upstream's row the recording does not hold.
#[test]
fn a_long_or_dense_cluster_is_judged_as_a_short_one() {
    let mut rows: Vec<(String, Want)> = [199, 200, 201]
        .into_iter()
        .map(|n| (format!("grep -{} pat f", ".a".repeat(n)), Want::Allow))
        .collect();
    let n = 20000;
    rows.push((
        format!("grep -i{}.example pat f", ".env".repeat(n)),
        Want::Allow,
    ));
    rows.push((format!("grep -i{} pat f", ".envrc".repeat(n)), Want::Allow));
    let word = format!("-i{}/.env", ".envrc".repeat(n));
    rows.push((format!("grep {word} pat f"), read(&word)));
    let word = format!("-if{}", ".env".repeat(n));
    rows.push((format!("grep {word} pat f"), read(&word)));
    holds(rows);
}

const CLUSTER_PREFIX: [&str; 16] = [
    "i", "n", "v", "q", "c", "2", "1", "0", "i2", "2i", "n2", "if", "nf", "i1f", "vfq2", "c1n",
];
const SECRET: [&str; 5] = [
    ".env",
    ".env.local",
    ".secrets",
    "config/.env.production",
    ".ENV",
];
const LOOKALIKE: [&str; 5] = [
    ".env.example",
    ".env.sample",
    ".env.template",
    ".env.dist",
    ".envrc",
];

/// Upstream's two cluster properties, over every pair of their generators' constants.
#[test]
fn every_cluster_shape_hides_no_secret_and_spares_the_templates() {
    let mut rows: Vec<(String, Want)> = Vec::new();
    for prefix in CLUSTER_PREFIX {
        for secret in SECRET {
            let cluster = format!("-{prefix}{secret}");
            rows.push((format!("grep {cluster} pat f"), read(&cluster)));
        }
        for lookalike in LOOKALIKE {
            rows.push((format!("grep -{prefix}{lookalike} pat f"), Want::Allow));
        }
    }
    holds(rows);
}

/// `property: a bundled value is judged like the same value unbundled`, over a fixed sample of its generators.
#[test]
fn a_bundled_value_is_judged_like_the_same_value_unbundled() {
    const FLAG_RUN: [&str; 6] = ["i", "n", "f", "2A", "vf1", "Ain2"];
    const LEAD: [&str; 8] = [
        ".env",
        ".envrc",
        ".ENVRC",
        ".secrets.bak",
        ".env.example",
        ".secretsx",
        "/",
        ".",
    ];
    const DENSE: [&str; 8] = [
        ".env",
        ".envrc",
        ".ENVRC",
        ".secrets.bak",
        ".env.example",
        ".secretsx",
        "a",
        "/",
    ];
    const TERMINAL: [&str; 11] = [
        "", ".example", ".local", ".env", ".ENV", ".envrc", ".secrets", "/x", ".sample", ".env.",
        ":x",
    ];
    let mut differ = Vec::new();
    let mut k = 0;
    for flags in FLAG_RUN {
        for lead in LEAD {
            for terminal in TERMINAL {
                k += 1;
                let units: String = (0..k % 4)
                    .map(|u| DENSE[(k + u * 3) % DENSE.len()])
                    .collect();
                let value = format!("{lead}{units}{terminal}");
                let denied = |command: String| bash(&command).decision == Some(Decision::Deny);
                if denied(format!("grep -{flags}{value} pat f")) != denied(format!("cat {value}")) {
                    differ.push(format!("-{flags}{value}"));
                }
            }
        }
    }
    assert!(
        differ.is_empty(),
        "bundled and unbundled differ: {differ:?}"
    );
}

/// Only a command that opens a heredoc can read differently: any other is not walked again (`cat .env` would be
/// denied by any walk, so `None` means none ran).
#[test]
fn no_heredoc_runs_one_reading() {
    let other = |command: &str| {
        let mut found = scan::Found::new(false);
        super::super::readings::under_other_readings(command, &mut found, false, &mut false);
        found.read
    };
    assert_eq!(other("cat .env"), None);
    assert_eq!(other("cat <<EOF\nx\nEOF\ncat .env"), Some(".env".into()));
}

#[test]
fn the_reading_is_restored_after_a_panic() {
    let other = shell::Reading {
        bodies_skipped_in_spans: false,
        tags_as_words: false,
        ..shell::Reading::DEFAULT
    };
    let caught = std::panic::catch_unwind(|| {
        shell::with_reading(other, || {
            assert!(!shell::reading().tags_as_words);
            panic!("inside the reading")
        })
    });
    assert!(caught.is_err());
    let now = shell::reading();
    assert!(now.bodies_skipped_in_spans && now.tags_as_words);
}

/// Every test `PORTED` names is a `#[test]` of its module (`limits::a_…`): a renamed or deleted test would leave its
/// cases counted as ported.
#[test]
fn every_test_ported_names_is_a_test() {
    let source = |module: &str| match module {
        "v1_24" => include_str!("v1_24.rs"),
        "limits" => include_str!("limits.rs"),
        "nesting" => include_str!("nesting.rs"),
        "ansi_c" => include_str!("ansi_c.rs"),
        _ => "",
    };
    let missing: Vec<&str> = PORTED
        .iter()
        .map(|(test, _)| *test)
        .filter(|test| {
            let (module, name) = test.split_once("::").unwrap_or(("", test));
            !source(module).contains(&format!("#[test]\nfn {name}() {{"))
        })
        .collect();
    assert!(missing.is_empty(), "no such test: {missing:?}");
}
