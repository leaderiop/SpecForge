//! Ported from gsd-core v1.24.0 tests/gsd-secret-read-guard.test.cjs, MIT, Copyright (c) 2026 Open GSD; see gsd/core/LICENSE-GSD
//!
//! The cases of v1.24.0's suite its recording cannot replay: calls over the recorder's input cap, and the "in
//! process" rows that call the scan directly. Each row runs the hook on the command and checks the answer upstream's
//! test asserts; where upstream counted its scan's work (`workSpent`) the row keeps only the verdict.

use super::v1_24::{Want, bash, holds, read, too_complex};
use super::*;

const MIB: usize = 1024 * 1024;
const TAIL: &str = "claude --agent gsd-debugger";

fn row(command: impl Into<String>, want: Want) -> (String, Want) {
    (command.into(), want)
}

/// `"$(` opened `n` times: a nesting that never closes.
fn deep(n: usize) -> String {
    "\"$(".repeat(n)
}

/// `unit` repeated to fill a command of 1 MiB after `echo `.
fn runs(unit: &str) -> String {
    unit.repeat((MIB - "echo ".len()) / unit.len())
}

/// `bash -c $'…'` whose body decodes into `depth` nested `"$( )"`, then `tail`.
fn decoded_nesting(depth: usize, tail: &str) -> String {
    format!(
        "bash -c $'{}:{}'; {tail}",
        r#"echo \"$("#.repeat(depth),
        r#")\""#.repeat(depth)
    )
}

/// `judged in linear time` (#5825, #6438, #5515) and `judged in bounded time` (#6132): long runs of one shape.
#[test]
fn long_runs_of_one_shape_are_judged_whole() {
    let key = "a".repeat(40_000);
    let mut rows = vec![
        row(format!("http POST x.test {key}=b"), Want::Allow),
        row(
            format!("http POST x.test {key}=@.env"),
            Want::Says("Bash would read"),
        ),
        row(
            format!("gh api repos/o/r/issues \"-{}\nx\"", "F".repeat(40_000)),
            Want::Allow,
        ),
        row(format!("cat {}.env", "{ ".repeat(20_000)), read(".env")),
        row(format!("cat {}notes.md", "{ ".repeat(20_000)), Want::Allow),
        row(
            format!("cat {}{}x", "<<A ".repeat(20_000), "\\\n".repeat(100_000)),
            Want::Allow,
        ),
        row(
            format!("echo {}x", "$(cat <<A) \\\n".repeat(5_000)),
            Want::Allow,
        ),
        row(
            format!(
                "echo {}x\n{}cat .env",
                "$(cat <<EOF) ".repeat(500),
                "EOF\n".repeat(500)
            ),
            read(".env"),
        ),
    ];
    for word in ["! ", ">o ", "A=1 "] {
        rows.push(row(
            format!("{}{{ cat .env; }}", word.repeat(20_000)),
            read(".env"),
        ));
    }
    // `allows: ${label}` (#6132), the two rows past the recorder's cap
    let defaults = (0..9)
        .map(|i| format!("V{i}=${{V{i}:-{i}}}"))
        .collect::<Vec<_>>()
        .join("; ");
    rows.push(row(
        format!(
            "bash -c '{defaults}; {}'",
            "echo ordinary text here; ".repeat(200)
        ),
        Want::Allow,
    ));
    let defaults = (0..10)
        .map(|i| format!("${{V{i}:-{i}}}"))
        .collect::<Vec<_>>()
        .join(" ");
    rows.push(row(
        format!(
            "git commit -m \"{defaults} {}\"",
            "ordinary words ".repeat(300)
        ),
        Want::Allow,
    ));
    holds(rows);
}

/// `the command inside an env -S string (#5514)`: the rows that run 1 MiB strings, a slash run, a split that
/// overflows the parser, or a budget only a splitting reading spends.
#[test]
fn an_env_split_string_is_judged_whole_however_long() {
    let fill = |unit: &str| format!("{}{TAIL}", unit.repeat((MIB - 1 - TAIL.len()) / unit.len()));
    let inner = format!("sh -c \"{}: <<E\\nE\"", "x;".repeat(200_000));
    holds(vec![
        row(fill("env -S 'env' "), Want::Debugger),
        row(format!("env {}", fill("-S 'env' ")), Want::Debugger),
        row(
            format!("env -S '{}' {TAIL}", "a ".repeat(500_000)),
            Want::Debugger,
        ),
        row(
            format!("env -S 'cat foo{}x .env'", "/".repeat(1_000_000)),
            read(".env"),
        ),
        row(
            format!("env -S 'sh -c {}' ; cat .env", r#"\"\$("#.repeat(20_000)),
            read(".env"),
        ),
        row(
            format!("env -S 'sh -c {}' ; {TAIL}", r#"\"\$("#.repeat(20_000)),
            Want::Debugger,
        ),
        row(
            format!("env -S '${{Z}}\\ A=1 ls {}x'; {TAIL}", "/".repeat(300_000)),
            Want::Debugger,
        ),
        row(
            format!("env {}x; {TAIL} -p hi", "-S".repeat(20_000)),
            Want::Debugger,
        ),
        row(format!("env -S '{inner}'"), too_complex()),
        row(format!("env -u '{inner}' ls"), Want::Allow),
        row(
            format!(
                "env -S 'timeout 5 bash -c \"claude --agent gsd-debugger; echo {}\"'",
                r#"\"\$("#.repeat(100_000)
            ),
            too_complex(),
        ),
        row(
            format!("env -S true; {}", "x;".repeat(200_000)),
            too_complex(),
        ),
        row(
            "claude --agent gsd-debugger -p x; echo $'abc",
            Want::Says("an unterminated $'…' word"),
        ),
        // `a reading that cannot finish is not read as no launch (#5441)`
        row(
            format!("bash -c $'{}'", r"\x22$(".repeat(20_000)),
            too_complex(),
        ),
    ]);
}

/// `a command the scan cannot finish is denied as command-too-complex (#5255)` and `a $'…' word with no value to
/// check is denied`: a nesting or a run the scan cannot finish is denied, and a read it finds first is named.
#[test]
fn a_scan_that_cannot_finish_is_denied_and_a_read_before_it_named() {
    let mut rows = vec![
        row(
            format!("echo {}; ls", "$".repeat(MIB - "echo ; ls".len())),
            Want::Allow,
        ),
        row(
            format!(
                "echo {}; cat .env",
                "$".repeat(MIB - "echo ; cat .env".len())
            ),
            read(".env"),
        ),
        row(format!("cat .env; {}", deep(300_000)), too_complex()),
        row(format!("echo {}", deep(300_000)), too_complex()),
        row("echo ok; ls", Want::Allow),
        row(decoded_nesting(40_000, "ls"), too_complex()),
        row(
            format!(
                "timeout 5 bash -c 'claude --agent gsd-debugger; echo {}'",
                deep(100_000)
            ),
            too_complex(),
        ),
    ];
    for unit in ["x;y|", "a;b&", "a|b c|", "a|(b)|", "a|$x|"] {
        let fill = unit.repeat((MIB - "echo $'a'; ".len()) / unit.len());
        rows.push(row(format!("echo $'a'; {fill}"), too_complex()));
    }
    for unit in ["$$(", "$$$("] {
        rows.push(row(format!("echo {}", runs(unit)), too_complex()));
    }
    // the budget is per command
    rows.push(row(r"echo $'x'; cat .env", read(".env")));
    let unclosed = [
        "${$(".repeat(200),
        "${\"${".repeat(200),
        format!("${{$({}", "x".repeat(2_000)).repeat(40),
        format!("${{$({}", "$".repeat(2_000)).repeat(150),
        format!("${{$( <<E\n{}E\n", "a\n".repeat(1_000)).repeat(500),
        format!("${{\"}}{}", "x".repeat(2_000)).repeat(60),
        format!("${{\"}}{}", "$".repeat(2_000)).repeat(50),
        format!("$(${{{}", ")".repeat(2_000)).repeat(50),
    ];
    for tail in &unclosed {
        rows.push(row(format!("cat $'.e\\x6ev'\n{tail}"), too_complex()));
    }
    rows.extend([
        row(
            format!("cat .env\necho $'a' ${{x+{}", "$[".repeat(200_000)),
            read(".env"),
        ),
        row(
            format!("echo $'a' ${{x+{}", "$[".repeat(200_000)),
            too_complex(),
        ),
        row(
            format!("cat $(cat $(cat {}x $'a') $'a') .env", "/".repeat(200_000)),
            read(".env"),
        ),
    ]);
    holds(rows);
}

/// `boundaries (#5255)`: a command of 1 MiB - 1 and 1 MiB is scanned, one more character is too large.
#[test]
fn a_command_at_the_length_cap_is_scanned_and_one_past_it_is_not() {
    let sized = |prefix: &str, suffix: &str, len: usize| {
        format!(
            "{prefix}{}{suffix}",
            "$".repeat(len - prefix.len() - suffix.len())
        )
    };
    let mut rows = Vec::new();
    for prefix in ["echo ", "echo $'x' "] {
        for len in [MIB - 1, MIB] {
            rows.push(row(sized(prefix, "; ls", len), Want::Allow));
            rows.push(row(sized(prefix, "; cat .env", len), read(".env")));
        }
        rows.push(row(sized(prefix, "; ls", MIB + 1), Want::TooLarge));
    }
    holds(rows);
}

/// `${…} is read past its quotes, spans and substitutions (#5255)`: a long `${…}` is scanned, a second look that
/// spends the budget keeps that verdict, and every body of up to three pieces the shell closes leaves the read after
/// it visible (all 3,768 of upstream's property, not 300 draws).
#[test]
fn a_parameter_body_the_shell_closes_leaves_the_read_after_it_visible() {
    let script = |n: usize| {
        format!(
            r"echo \x24(echo \x24(echo \x24(echo \x24\x27a\x27 {})))",
            "A".repeat(n)
        )
    };
    let mut rows = vec![
        row(
            format!("echo $'a' ${{x+{}}}; ls", "``".repeat(130_000)),
            Want::Allow,
        ),
        row(
            format!("echo ${{x:-\\}}; bash -c $'{}'; echo }}", script(150_000)),
            too_complex(),
        ),
        row(
            format!(
                "echo ${{x:-\\}}; bash -c $'{}'; echo {} }} >/dev/null; cat ${{y:-${{z}}.env}}",
                script(30_000),
                "B".repeat(800_000)
            ),
            too_complex(),
        ),
    ];
    let pieces = [
        "'$'",
        "'}'",
        "\"}\"",
        "\"$\"",
        "\\}",
        "\\$",
        "$'}'",
        "$(echo })",
        "`echo }`",
        "${y:-'}'}",
        "\"$(echo '}')\"",
        "a",
    ];
    // every sequence of one to three pieces
    let mut bodies: Vec<String> = pieces.iter().map(ToString::to_string).collect();
    let mut last = bodies.clone();
    for _ in 0..2 {
        last = last
            .iter()
            .flat_map(|b| pieces.iter().map(move |p| format!("{b}{p}")))
            .collect();
        bodies.extend(last.iter().cloned());
    }
    assert_eq!(2 * bodies.len(), 3_768, "upstream's count of commands");
    for op in [":-", "#"] {
        for body in &bodies {
            rows.push(row(
                format!("echo ${{x{op}{body}}}; cat $'.env'"),
                read(".env"),
            ));
        }
    }
    holds(rows);
}

/// `findSecretRead returns one result shape (#5255)`: its rows, as the hook answers them.
#[test]
fn the_scan_answers_each_shape_of_result() {
    holds(vec![
        row("cat .env", read(".env")),
        row("cat < .env", read(".env")),
        row(r"cat $'.e\x6ev'", read(".env")),
        row("find . -name x | xargs cat .env", read(".env")),
        row(r"echo $'abc", Want::Says("an unterminated $'…' word")),
        row("ls", Want::Allow),
    ]);
}

/// `a Grep glob whose braces overflow the stack is denied as glob-too-complex`.
#[test]
fn a_grep_glob_of_fifty_thousand_braces_is_too_complex() {
    let glob = format!("{}.env", "{}".repeat(50_000));
    let facts = corpus::claude_facts(&serde_json::json!({
        "tool_name": "Grep",
        "tool_input": { "pattern": "KEY", "glob": glob },
    }))
    .expect("a Grep event");
    let answer = secret_read_guard(&facts);
    assert_eq!(answer.decision, Some(Decision::Deny));
    assert!(
        answer
            .reason
            .unwrap_or_default()
            .contains("more than 64 alternatives")
    );
}

/// A Grep glob of many `*` after a class is matched in one pass over each probe name: `[.]` and 30 `*` before a `z`
/// took 2^30 paths per probe (5 s at 10 stars), and is now judged at once, as a mebibyte of them is.
#[test]
fn a_grep_glob_of_many_stars_is_matched_in_linear_time() {
    let judged = |glob: &str| {
        let facts = corpus::claude_facts(&serde_json::json!({
            "tool_name": "Grep",
            "tool_input": { "pattern": "KEY", "glob": glob },
        }))
        .expect("a Grep event");
        let started = std::time::Instant::now();
        let denied = secret_read_guard(&facts).decision == Some(Decision::Deny);
        (denied, started.elapsed())
    };
    for stars in [30, 1 << 20] {
        let star = "*".repeat(stars);
        for (glob, deny) in [
            (format!("[.]{star}z"), false),
            (format!("[.]{star}v"), true),
            (format!("?{star}?{star}s"), true),
        ] {
            let (denied, took) = judged(&glob);
            assert_eq!(
                denied,
                deny,
                "{stars} stars: {}",
                &glob[..glob.len().min(12)]
            );
            assert!(took.as_secs() < 2, "{stars} stars took {took:?}");
        }
    }
}

/// `a case-block script a shell reads from a heredoc is denied between 30,000 and 40,000 characters`, and the lower
/// reach of `the same kind of script inside $( )`: the scripts the hook comment and the user guide say are read.
#[test]
fn a_script_of_upstreams_documented_reach_is_scanned() {
    holds(vec![
        row(case_blocks(30_000, ""), Want::Allow),
        row(case_blocks(40_000, ""), too_complex()),
        row(substituted(3_000, ""), Want::Allow),
    ]);
}

/// A case-block script of `chars` characters a shell reads from a heredoc, `last` its last line.
fn case_blocks(chars: usize, last: &str) -> String {
    let mut body = String::new();
    for i in 0.. {
        if body.len() >= chars {
            break;
        }
        body += &format!(
            "case \"$x\" in\n  a{i}) y=1 ;;\n  b{i}) y=2 ;;\n  *) y=0 ;;\nesac\n[ \"$y\" -gt 0 ] && echo \"$((y * {i}))\"\n"
        );
    }
    format!("bash <<'EOF'\n{body}{last}EOF\n")
}

/// The same kind of script inside `$( )`, `last` its last line.
fn substituted(chars: usize, last: &str) -> String {
    let mut body = String::from("set -euo pipefail\nIFS=$'\\n\\t'\n");
    for k in 0.. {
        if body.len() >= chars {
            break;
        }
        body += &format!("(( n += {k} ))\n");
    }
    format!("out=$(bash <<'EOF'\n{body}{last}EOF\n)\necho \"$out\"")
}

/// A commit message of `chars` characters a `cat` heredoc prints inside `$( )`, each line holding a reading trigger
/// (`$(`, a backtick, `<<`), and `last` the substitution's last line after the heredoc.
fn commit_message(chars: usize, last: &str) -> String {
    let line = "docs: say why $(date) and `pwd` and <<EOF stay text in the guide\n";
    let body = line.repeat(chars.div_ceil(line.len()));
    format!("git commit -m \"$(cat <<'EOF'\n{body}EOF\n{last})\"")
}

/// A script of `chars` characters, `last` its last line.
type Script = fn(usize, &str) -> String;

/// The budget sweep's scripts, each with the sizes it is run at: the sweep below runs them, and the docs that say how
/// many scripts it sweeps are held to this list (`docs`).
pub(super) const SWEPT: [(&str, Script, &[usize]); 3] = [
    (
        "case blocks",
        case_blocks,
        &[10_000, 30_000, 35_000, 40_000],
    ),
    (
        "substituted",
        substituted,
        &[3_000, 4_000, 5_000, 6_000, 8_000],
    ),
    (
        "commit message",
        commit_message,
        &[20_000, 77_000, 80_000, 150_000],
    ),
];

/// `[scan-budget-tokens]`: the guard allows only a scan that ran to its end (a stopped scan or a held part denies
/// before any allow, `secrets.rs`), so a command it allows past upstream's budget is read to its last word. Each
/// script below, at each size, is either denied as too complex or allowed. When it is allowed, its scan read every
/// reading inside the token budget, and the same command with `cat .env` as its last line is denied as that read;
/// a scan that needed more tokens is denied. The 5,000-character `$( )` script and the commit message past 77,000
/// characters, which upstream denies as `command-too-complex`, are allowed and read whole.
#[test]
fn a_command_allowed_past_upstreams_budget_is_read_to_its_last_word() {
    let (mut allowed, mut past_budget) = (Vec::new(), Vec::new());
    let mut wrong = Vec::new();
    for (name, script, sizes) in SWEPT {
        for &chars in sizes {
            let answer = bash(&script(chars, ""));
            let reason = answer.reason.unwrap_or_default();
            let tokens = shell::LAST_SCANNED.get();
            if tokens > shell::MAX_SCAN_TOKENS {
                past_budget.push((name, chars));
            }
            if answer.decision != Some(Decision::Deny) {
                allowed.push((name, chars));
                if tokens > shell::MAX_SCAN_TOKENS {
                    wrong.push(format!("{name} {chars} allowed after {tokens} tokens"));
                }
                let planted = bash(&script(chars, "cat .env\n"))
                    .reason
                    .unwrap_or_default();
                if !planted.contains("would read '.env'") {
                    wrong.push(format!("{name} {chars} with cat .env: {planted:?}"));
                }
            } else if !reason.contains("is denied rather than read") {
                wrong.push(format!("{name} {chars}: {reason}"));
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
    assert!(
        past_budget.contains(&("case blocks", 35_000))
            && past_budget.contains(&("substituted", 6_000)),
        "the sweep reaches the budget: {past_budget:?}"
    );
    for named in [
        ("substituted", 5_000),
        ("commit message", 77_000),
        ("commit message", 80_000),
    ] {
        assert!(
            allowed.contains(&named),
            "{named:?} not allowed: {allowed:?}"
        );
    }
}

/// ACCEPTANCE's `[scan-budget-tokens]` quotes the sweep above: the reach the guard reads and the size it denies, and
/// the largest substituted script and commit message it allows, with the tokens that script takes. Each verdict is the
/// guard's and the token count is its scan's, so a change of the guard that moves one leaves the prose failing here.
#[test]
fn acceptance_quotes_the_sweeps_verdicts() {
    use super::docs::{flat, grouped};
    let allowed = |script: Script, chars: usize| {
        let answer = bash(&script(chars, ""));
        (
            answer.decision != Some(Decision::Deny),
            shell::LAST_SCANNED.get(),
        )
    };
    let (read_case, read_substituted, denied_case) = (30_000, 3_000, 40_000);
    let (looser_substituted, looser_message) = (5_000, 77_000);
    assert!(allowed(case_blocks, read_case).0 && allowed(substituted, read_substituted).0);
    assert!(
        !allowed(case_blocks, denied_case).0,
        "{denied_case} case-block characters are allowed"
    );
    let (substituted_allowed, tokens) = allowed(substituted, looser_substituted);
    assert!(
        substituted_allowed,
        "{looser_substituted} substituted characters are denied"
    );
    assert!(allowed(commit_message, looser_message).0);
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../parity/ACCEPTANCE.md");
    let acceptance = flat(&std::fs::read_to_string(path).expect("ACCEPTANCE.md"));
    for stated in [
        format!(
            "a {}-character case-block script read from a heredoc and a {}-character one inside `$( )`, and denies the \
             {}-character one",
            grouped(read_case),
            grouped(read_substituted),
            grouped(denied_case)
        ),
        format!(
            "the guard allows a {}-character script inside `$( )` ({} tokens) and a commit message whose `cat` heredoc \
             body is past {} characters",
            grouped(looser_substituted),
            grouped(tokens),
            grouped(looser_message)
        ),
    ] {
        assert!(
            acceptance.contains(&stated),
            "ACCEPTANCE does not state \"{stated}\""
        );
    }
}
