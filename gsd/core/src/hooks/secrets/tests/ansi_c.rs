//! Ported from gsd-core v1.24.0 tests/gsd-secret-read-guard.test.cjs, MIT, Copyright (c) 2026 Open GSD; see gsd/core/LICENSE-GSD
//!
//! gsd-core v1.24.0 #5255 and #5264 ("dollar-quoting is read as bash, zsh and dash read it"): a `$'…'` word is the
//! value bash or zsh decodes, and dash reads its `$` as a literal; the line is scanned under each reading and then as
//! before, and any reading's read or spawn denies. A `$'…'` word with no value to check, one that never closes or does
//! not decode, is denied by name.

use super::v1_24::bash;
use super::*;
use crate::hooks::secrets::ansi_c::{Shell, decode};

/// What the guard says of `command`: `read <file>`, `spawn`, `unterminated`, `undecodable`, `allow`, or the reason of
/// another denial.
fn said(command: &str) -> String {
    let answer = bash(command);
    let reason = answer.reason.unwrap_or_default();
    if answer.decision != Some(Decision::Deny) {
        return "allow".into();
    }
    if let Some((_, rest)) = reason.split_once("would read '") {
        return format!("read {}", rest.split('\'').next().unwrap_or_default());
    }
    if reason.contains("'--agent gsd-debugger'") {
        "spawn".into()
    } else if reason.contains("an unterminated $'…' word") {
        "unterminated".into()
    } else if reason.contains("a $'…' escape no shell decodes") {
        "undecodable".into()
    } else {
        reason
    }
}

/// The rows whose answer is not `want`, each with what the guard said.
fn misses(rows: &[(&str, &str)]) -> Vec<String> {
    rows.iter()
        .filter_map(|&(command, want)| {
            let got = said(command);
            (got != want).then(|| format!("{command:?}: {got}, want {want}"))
        })
        .collect()
}

#[test]
fn an_ansi_c_quoted_word_is_read_as_the_shell_decodes_it() {
    let rows = [
        // the value bash and zsh give the word
        (r"cat $'.e\x6ev'", "read .env"),
        (r"cat $'\056env'", "read .env"),
        ("cat $'.env'", "read .env"),
        (r"cat $'.e\x{6e}v'", "read .env"),
        (r"cat $'.\u0065nv'", "read .env"),
        (r"cat $'.env\0'x", "read .env"),
        // zsh drops an unknown escape's backslash
        (r"cat $'.env.\local'", "read .env.local"),
        // bash's `\'` does not close the span, so the read after it runs
        (r"echo $'x\'y'; cat .env", "read .env"),
        // dash reads `$` and a plain quote, so the read after it runs
        (r"echo $'x\'; cat .env; echo '\'", "read .env"),
        // a run of `$` before a quote pairs as each shell pairs it
        (r"echo $$'x\'; cat .env; echo '\'", "read .env"),
        (r"echo $${$'\''}'; cat .env", "read .env"),
        // inside a substitution and a shell's script
        (r"echo $(cat $'.e\x6ev')", "read .env"),
        (r"bash -c $'cat .e\x6ev'", "read .env"),
        (r"cat <<$'E\x4fF'", "allow"),
        (
            r"cat <<$'E\x4fF'
EOF
cat .env",
            "read .env",
        ),
        // no value to check
        ("echo $'abc", "unterminated"),
        (r"echo $'\ud800'", "undecodable"),
        // a read the word does not hide still names the file
        ("cat .env $'abc", "read .env"),
        // benign
        (r"echo $'hello\n'", "allow"),
        (r"printf $'%s\n' notes.md", "allow"),
        (r"cat $'.env.example'", "allow"),
        (r#"echo $"hello""#, "allow"),
        (r"echo $$'x'", "allow"),
    ];
    let missed = misses(&rows);
    assert!(
        missed.is_empty(),
        "{} of {}: {missed:#?}",
        missed.len(),
        rows.len()
    );
}

/// zsh takes `$[ … ]`, and a `$(( … ))` or `(( … ))` ending in `))`, as arithmetic, where a quote is not a quote
/// (gsd-core v1.24.0 #5255, `zshMathEnd`); zsh 5.9 runs the read in every deny row. The `true ||` rows keep zsh from
/// evaluating the arithmetic, whose error would stop the line.
#[test]
fn a_quote_in_zsh_arithmetic_hides_no_read() {
    let rows = [
        // upstream's three rows
        (r#"x$(($"));cat .env"#, "read .env"),
        ("((x' ));cat .env;''", "read .env"),
        ("echo ${x+$[ } ' ]}; cat $'.env' #'", "read .env"),
        // `$[ … ]` after any run of `$`; inside double quotes only after an odd run (`"$$"` is the PID there)
        (r#"echo "$[ " ]"; cat .env"#, "read .env"),
        (r#"echo "$$$[ " ]"; cat .env"#, "read .env"),
        (r#"true || echo "$$[ " ]; cat .env; " ]""#, "read .env"),
        ("true || echo $[ ' ]; cat .env", "read .env"),
        ("true || echo $$[ ' ]; cat .env", "read .env"),
        ("true || echo ${x:-$[ ' ]}; cat .env", "read .env"),
        (r#"echo ${x:-"$[ " ]"}; cat .env"#, "read .env"),
        ("true || echo $(( $[ ' ] )); cat .env", "read .env"),
        ("true || echo $$(( ' )); cat .env", "read .env"),
        ("false && ((x' ));cat .env;''", "read .env"),
        // inside a `$( )` too, which zsh lexes as it lexes the line
        (r#"echo "$( echo "$[ " ]" )"; cat .env"#, "read .env"),
        ("true || echo $( echo $[ ' ] ); cat .env; ' ]'", "read .env"),
        (
            "true || echo $( echo $(( ' )) ); cat .env; ' ))'",
            "read .env",
        ),
        // the spawn check reads the same way
        (r#"x$(($"));claude --agent gsd-debugger -p x"#, "spawn"),
        // benign
        ("echo $[ 1 + 2 ]", "allow"),
        ("(( x = 2 )); echo ok", "allow"),
        (r#"echo $(( "1" ))"#, "allow"),
        (r#"echo "$[ " ]""#, "allow"),
        ("echo $(( 1 )) '.env'", "allow"),
    ];
    let missed = misses(&rows);
    assert!(
        missed.is_empty(),
        "{} of {}: {missed:#?}",
        missed.len(),
        rows.len()
    );
}

/// An arithmetic opener that never closes is read to the end once per opener: the reading charges what it reads, and
/// past the budget the command is denied as too complex rather than read for minutes.
#[test]
fn unclosed_zsh_arithmetic_is_read_within_a_budget() {
    let command = format!("{}'", "$[".repeat(400_000));
    let started = std::time::Instant::now();
    let got = said(&command);
    assert!(got.contains("zsh arithmetic openers"), "{got}");
    assert!(
        started.elapsed() < std::time::Duration::from_secs(20),
        "{:?}",
        started.elapsed()
    );
}

#[test]
fn the_debugger_named_in_ansi_c_quoting_is_a_spawn() {
    let rows = [
        ("claude --agent $'gsd-debugger' -p x", "spawn"),
        (r"claude --agent $'gsd-\x64ebugger' -p x", "spawn"),
        ("claude --agent=$'gsd-debugger' -p x", "spawn"),
        ("bash -c $'claude --agent gsd-debugger -p x'", "spawn"),
        (r"eval $'claude --agent gsd-\x64ebugger -p x'", "spawn"),
        ("claude --agent $'gsd-planner' -p x", "allow"),
    ];
    let missed = misses(&rows);
    assert!(
        missed.is_empty(),
        "{} of {}: {missed:#?}",
        missed.len(),
        rows.len()
    );
}

/// gsd-core v1.24.0's `tests/fixtures/ansi-c-decode-oracle.json` (#5255): 1200 `$'…'` spans, each with the bytes GNU
/// bash 5.2 and zsh 5.9 gave a child process for it (cut at the first NUL, as an argument is), or null where the shell
/// refused the line. Both decoders give those bytes for every row.
#[test]
fn the_decoders_match_the_shells_on_upstreams_oracle() {
    let oracle: serde_json::Value = serde_json::from_str(include_str!(gsd_kit::snapshot!(
        "tests/fixtures/ansi-c-decode-oracle.json"
    )))
    .expect("the oracle is JSON");
    let rows = oracle["cases"].as_array().expect("the oracle's cases");
    assert_eq!(rows.len(), 1200, "rows in the oracle");
    let hex = |bytes: Vec<u8>| {
        let cut = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
        bytes[..cut]
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect::<String>()
    };
    let mut wrong = Vec::new();
    for row in rows {
        let raw = row[0].as_str().expect("a raw span");
        for (shell, name, want) in [(Shell::Bash, "bash", &row[1]), (Shell::Zsh, "zsh", &row[2])] {
            let got = decode(raw, shell).map(hex);
            if got.as_deref() != want.as_str() {
                wrong.push(format!("{name} $'{raw}': {got:?}, the shell gave {want}"));
            }
        }
    }
    assert!(
        wrong.is_empty(),
        "{} of 2400 differ:\n{}",
        wrong.len(),
        wrong.join("\n")
    );
}
