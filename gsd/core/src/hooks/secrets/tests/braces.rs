//! Ported from gsd-core v1.24.0 tests/gsd-secret-read-guard.test.cjs, MIT, Copyright (c) 2026 Open GSD; see gsd/core/LICENSE-GSD
//!
//! gsd-core v1.24.0 #6438 (a lone brace among arguments is an ordinary word), #6132 (the default of a `${…}` word is
//! a name the command reads), #6433 (an escaped quote in a double-quoted backtick) and #5515 (a heredoc left waiting
//! by a substitution closed on its line).

use super::v1_24::bash;
use super::*;

/// What the guard says of `command`: `read <file>`, `spawn`, `too-complex`, `allow`, or the reason of another denial.
fn said(command: &str) -> String {
    let answer = bash(command);
    let reason = answer.reason.unwrap_or_default();
    if answer.decision != Some(Decision::Deny) {
        return "allow".into();
    }
    if let Some((_, rest)) = reason.split_once("would read '") {
        return format!("read {}", rest.split('\'').next().unwrap_or_default());
    }
    if reason.contains("launches the debugger as a CLI process") {
        "spawn".into()
    } else if reason.contains("expand to more than 4096 variants") {
        "too-complex".into()
    } else if reason.contains("brace list") {
        "braces-too-complex".into()
    } else {
        reason
    }
}

/// The rows whose answer is not `want`, each with what the guard said.
fn misses(rows: &[(String, &str)]) -> Vec<String> {
    rows.iter()
        .filter_map(|(command, want)| {
            let got = said(command);
            let shown: String = command.chars().take(120).collect();
            (got != *want).then(|| format!("{shown:?}: {got}, want {want}"))
        })
        .collect()
}

fn holds(rows: &[(String, &str)]) {
    let missed = misses(rows);
    assert!(
        missed.is_empty(),
        "{} of {}: {missed:#?}",
        missed.len(),
        rows.len()
    );
}

fn rows(rows: &[(&str, &'static str)]) -> Vec<(String, &'static str)> {
    rows.iter()
        .map(|&(c, w)| (c.to_string(), if w == "read" { "read .env" } else { w }))
        .collect()
}

#[test]
fn a_lone_brace_is_an_ordinary_word() {
    let mut cases = rows(&[
        ("cat { .env", "read"),
        ("cat } .env", "read"),
        ("cat x { .env", "read"),
        ("grep KEY { .env", "read"),
        ("cat x { y .env", "read"),
        ("cat { } .env", "read"),
        ("cat .env }", "read"),
        ("cat >out { .env", "read"),
        ("A=1 cat { .env", "read"),
        // a group where a command may start is still read
        ("{ cat .env; }", "read"),
        ("echo ok; { cat .env; }", "read"),
        ("true && { cat .env; }", "read"),
        ("if true; then { cat .env; }; fi", "read"),
        ("! { cat .env; }", "read"),
        ("{ { cat .env; }; }", "read"),
        ("for i in 1; do { cat .env; }; done", "read"),
        ("function f { cat .env; }; f", "read"),
        ("coproc P { cat .env; }", "read"),
        ("time -p { cat .env; }", "read"),
        ("time -f %e { cat .env; }", "read"),
        (">out { cat .env; }", "read"),
        ("2>&1 { cat .env; }", "read"),
        (">&out { cat .env; }", "read"),
        ("A=1 { cat .env; }", "read"),
        ("a[0]+=x { cat .env; }", "read"),
        ("A='x' { cat .env; }", "read"),
        ("if true { cat .env; }", "read"),
        ("while true { cat .env; }", "read"),
        ("repeat 3 { cat .env; }", "read"),
        ("for i in 1 2 { cat .env; }", "read"),
        ("foreach i (1 2) { cat .env; }", "read"),
        ("{ true; } always { cat .env; }", "read"),
        ("{ echo x } always { cat .env }", "read"),
        ("{ { echo x } } always { cat .env }", "read"),
        ("if [[ -f x ]] { cat .env }", "read"),
        (
            "while case x in x) true;; esac { cat .env; break; }",
            "read",
        ),
        ("while true && (true) { cat .env; break; }", "read"),
        ("if true { true } else { cat .env }", "read"),
        ("cat <<}\nbody\n}\ncat .env", "read"),
        // allowed
        ("{ ls; }", "allow"),
        ("{ echo x } always { echo ok }", "allow"),
        ("{ ls; } && echo } done", "allow"),
        ("printf '%s|' cat { x }", "allow"),
        ("cat { notes.md", "allow"),
        ("echo } done", "allow"),
        ("'if' { cat notes.md", "allow"),
    ]);
    // a long run is read in linear time
    for word in ["! ", ">o ", "A=1 "] {
        cases.push((
            format!("{}{{ cat .env; }}", word.repeat(20_000)),
            "read .env",
        ));
    }
    cases.push((format!("cat {}.env", "{ ".repeat(20_000)), "read .env"));
    cases.push((format!("cat {}notes.md", "{ ".repeat(20_000)), "allow"));
    holds(&cases);
}

#[test]
fn a_parameter_default_is_judged_with_and_without_its_word() {
    let opt = |n: usize| "${a:+x}".repeat(n);
    let deep = |n: usize, inner: &str, pad: &str| {
        format!(
            "cat {}{inner}{}",
            format!("${{x:-{pad}").repeat(n),
            format!("{pad}}}").repeat(n)
        )
    };
    let defaults = |n: usize| {
        (0..n)
            .map(|i| format!("V{i}=${{V{i}:-{i}}}"))
            .collect::<Vec<_>>()
    };
    let mut cases = rows(&[
        ("cat ${x:-.env}", "read"),
        ("cat ${x:+.env}", "read"),
        ("cat ${x:=.env}", "read"),
        ("cat ${x=.env}", "read"),
        ("cat ${x+.env}", "read"),
        ("cat ${x-.env}", "read"),
        ("cat ${x:-$'.env'}", "read"),
        (r"cat ${x-$'.e\x6ev'}", "read"),
        ("cat ${x:+a}$'.env'", "read"),
        ("cat .env${}", "read"),
        ("cat ${x:-'.env'}", "read"),
        (r#"cat ${x:-".env"}"#, "read"),
        (r"cat ${x:-.e\nv}", "read"),
        ("cat .${x:-env}", "read"),
        ("cat ${x:-${y:-.env}}", "read"),
        ("cat ${a:-${b:-${c:-${d:-.env}}}}", "read"),
        ("cat ${a:+x}${b:+x}${c:+x}${d:+x}${e:-.}env", "read"),
        (r#"cat ${x:-"${y:-.env}"}"#, "read"),
        ("cat ${1:-.env}", "read"),
        ("cat ${10:-.env}", "read"),
        ("cat ${@:-.env}", "read"),
        ("cat ${!x:-.env}", "read"),
        (r#"cat ${x:-$".env"}"#, "read"),
        ("cat ${:-.env}", "read"),
        ("cat ${${x}:-.env}", "read"),
        ("cat ${=x:-.env}", "read"),
        ("cat ${x[']']:-.env}", "read"),
        ("cat ${a[1]:-.env}", "read"),
        ("cat ./${x:-.env}", "read ./.env"),
        ("grep -f ${x:-.env} pattern", "read"),
        ("cat ${x:-.e}${y:-nv}", "read"),
        ("cat ${x:-a .env}", "read"),
        ("cat ${x:-.env foo}", "read"),
        // a redirect's and an xargs stdin word's denial names the word as written, as upstream's does
        ("cat < ${x:-.env}", "read ${x:-.env}"),
        ("cat 0< ${x:-.env}", "read ${x:-.env}"),
        ("exec 3< ${x:-.env}", "read ${x:-.env}"),
        ("cat ${x:-.en\\\nv}", "read"),
        // the files a request tool sends, named by the word that sends them, and the names xargs reads
        ("gh api -F f=@${x:-.env} /x", "read -F"),
        (
            "gh api --field=f=@.env${y:-} /x",
            "read --field=f=@.env${y:-}",
        ),
        ("http POST h f@${x:-.env}", "read f@${x:-.env}"),
        ("https POST h f=@.${x:-env}", "read f=@.${x:-env}"),
        ("xargs cat <<< ${y[a b]-.env}", "read ${y[a b]-.env}"),
        (
            "xargs cat <<EOF\n${y[a b]-.env}\nEOF",
            "read ${y[a b]-.env}",
        ),
        // a script with a default
        ("eval ${x:-cat .env}", "read"),
        (r#"eval "${x:-cat .env}""#, "read"),
        ("eval cat ${x:-.e}nv", "read"),
        ("bash <(echo ${x:-cat .env})", "read"),
        ("sh -c ${x:-'cat .env'}", "read"),
        ("bash <<< ${x:-cat .env}", "read"),
        ("bash <<< 'echo hi; ${x:-cat .env}'", "read"),
        ("bash <<EOF\n${x:-cat .env}\nEOF", "read"),
        // a command word with a default
        ("${x:-cat} .env", "read"),
        ("time ${x:-cat .env}", "read"),
        ("env ${x:-cat .env}", "read"),
        ("${x:-cat} ${y:-.e}nv", "read"),
        ("${x:-/bin/bash} -c 'cat .env'", "read"),
        ("${x:-/usr/bin/env} sh -c 'cat .env'", "read"),
        ("${x:-/bin/sh -c 'cat .env'}", "read"),
        ("${x:-sh} <<< 'cat .env'", "read"),
        ("${SHELL:-bash} <<< 'cat .env'", "read"),
        ("${x:-bash} <<EOF\ncat .env\nEOF", "read"),
        ("echo 'cat .env' | ${x:-sh}", "read"),
        ("${x:-xargs} cat <<< .env", "read"),
        ("echo .env | ${x:-xargs} cat", "read"),
        ("echo 'cat .env' | sudo ${x:-sh}", "read"),
        // allowed
        ("cat ${x:-notes.md}", "allow"),
        ("cat ${x:-.env.example}", "allow"),
        ("cat ${x:-}", "allow"),
        ("cat ${HOME}/notes.md", "allow"),
        ("cat ${x#.env}", "allow"),
        ("cat ${x:?.env}", "allow"),
        ("echo ${x:-.env}", "allow"),
        ("cat ${x:-a.env}", "allow"),
        (
            r#"git commit -m "${MSG:-update .env.example docs}""#,
            "allow",
        ),
        (
            "docker run --env-file ${ENV_FILE:-.env.example} img",
            "allow",
        ),
        ("cp notes.md ${DST:-.env.example}", "allow"),
        ("cat <<< ${x:-.env}", "allow"),
        ("cat < ${x:-.env.example}", "allow"),
        ("gh api -F f=@${x:-notes.md} /x", "allow"),
        (
            "bash -c '[ -f .env ] || touch x; echo ${PORT:-3000}'",
            "allow",
        ),
        (
            "bash -c 'cp .env.example .env && echo ${PORT:-3000}'",
            "allow",
        ),
        (
            r#"git commit -m "chore: ignore .env files ${A:-b}""#,
            "allow",
        ),
        ("sh -c 'ls .env ${A:-b}'", "allow"),
        ("${EDITOR:-vi} notes.md", "allow"),
        (r#"${GIT:-git} commit -m "fix .env handling""#, "allow"),
        (r#"${X:-echo} "see .env docs""#, "allow"),
        (r#"time ${X:-git} commit -m "fix .env""#, "allow"),
        ("eval ${x:-ls}", "allow"),
    ]);
    cases.extend([
        (deep(30, ".env", ""), "read .env"),
        (deep(31, ".e${y:-nv}", "  "), "read .env"),
        (format!("cat {} ${{b:-.e}}${{c:-nv}}", opt(12)), "read .env"),
        (format!("cat {}.env", opt(9)), "read .env"),
        (format!("cat {}notes.md", opt(12)), "allow"),
        (
            format!("bash -c '{}; cat .env'", defaults(9).join("; ")),
            "read .env",
        ),
        (format!("bash -c '{}'", defaults(9).join("; ")), "allow"),
        (
            format!("bash <<EOF\n{}\nEOF", defaults(12).join("\n")),
            "allow",
        ),
        (
            format!(
                "cc {}",
                (0..9)
                    .map(|i| format!("${{F{i}:-x{i}}}"))
                    .collect::<Vec<_>>()
                    .join(" ")
            ),
            "allow",
        ),
        // past a bound the word cannot be read exhaustively
        (
            format!("cat {} ${{b:-.e}}${{c:-nv}}", opt(13)),
            "too-complex",
        ),
        (deep(40, ".env", ""), "too-complex"),
        (format!("cat {}", "${x:-a}".repeat(2000)), "too-complex"),
    ]);
    for op in ["-", ":-", "=", ":=", "+", ":+"] {
        for name in ["x", "VAR_1", "a[0]"] {
            cases.push((format!("cat ${{{name}{op}.env}}"), "read .env"));
        }
    }
    holds(&cases);
}

#[test]
fn an_escaped_quote_in_a_double_quoted_backtick_is_a_quote() {
    holds(&rows(&[
        (r#"echo "`cat \".env\"`""#, "read"),
        (r#"echo "`cat \"./.env\"`""#, "read ./.env"),
        (r#"echo "`cat \".en\"v`""#, "read"),
        (r#"echo "`cat .env`""#, "read"),
        (r#"echo "${x:-`cat \".env\"`}""#, "read"),
        (r#"echo "${x:-"`cat \".env\"`"}""#, "read"),
        (r#"echo "$((`cat \".env\"`))""#, "read"),
        ("cat <<E\n`cat \\\".env\\\"`\nE", "read"),
        ("cat <<E\n${x:-`cat \\\".env\\\"`}\nE", "read"),
        (r#"echo "`date`""#, "allow"),
        (r#"echo "`echo \"hello\"`""#, "allow"),
    ]));
}

#[test]
fn a_heredoc_opened_in_a_closed_substitution_stays_pending() {
    holds(&rows(&[
        ("echo $(cat <<EOF) x\nit's\nEOF\ncat .env", "read"),
        ("echo $(cat <<EOF) x\nbody \"\nEOF\ncat .env", "read"),
        ("echo $(cat <<A) $(cat <<B)\na'\nA\nb'\nB\ncat .env", "read"),
        ("echo $(cat <<EOF)\nit's\nEOF\ncat .env", "read"),
        ("echo $(cat <<EOF) x\nit's\nEOF", "allow"),
        ("echo $(cat <<EOF) x\n.env\nEOF", "allow"),
    ]));
}

#[test]
fn a_brace_list_after_agent_names_the_debugger() {
    let list = |n: usize| {
        (0..n)
            .map(|i| format!("a{i}"))
            .collect::<Vec<_>>()
            .join(",")
    };
    let mut cases: Vec<(String, &str)> = [
        ("claude --agent {gsd-debugger,x} -p x", "spawn"),
        ("claude --agent gsd-{debugger,x} -p x", "spawn"),
        ("claude --agent={gsd-debugger,x} -p x", "spawn"),
        ("claude -p x --agent={x,gsd-debugger}", "spawn"),
        ("claude --agent {gsd:gsd-debugger,x} -p x", "spawn"),
        ("claude --agent {x,{y,gsd-debugger}} -p x", "spawn"),
        ("claude {--agent,gsd-debugger} -p x", "spawn"),
        ("claude --{agent,x}=gsd-debugger -p x", "spawn"),
        ("claude --agent{,=gsd-debugger} -p x", "spawn"),
        (r#"claude --agent {"gsd-debugger",x} -p x"#, "spawn"),
        ("claude --agent {'gsd-debugger',x} -p x", "spawn"),
        (r#"claude --agent "gsd-"{debugger,x} -p x"#, "spawn"),
        ("claude --agent gsd-debugge{a..z} -p x", "spawn"),
        ("claude --agent gsd-debugge{r..r} -p x", "spawn"),
        ("bash -c 'claude --agent {gsd-debugger,x} -p x'", "spawn"),
        ("claude --agent {gsd-planner,x} -p x", "allow"),
        ("claude --agent {gsd-planner,gsd-executor} -p x", "allow"),
        ("claude --agent gsd-debugger{-extra,-more} -p x", "allow"),
        ("claude --agent gsd-debugge{a..q} -p x", "allow"),
        ("echo --agent {gsd-debugger,x}", "allow"),
    ]
    .iter()
    .map(|&(c, w)| (c.to_string(), w))
    .collect();
    cases.extend([
        (format!("claude --agent {{{}}} -p x", list(64)), "allow"),
        (format!("claude --agent {{{}}} -p x", list(63)), "allow"),
        // past the expander's cap the agent cannot be checked
        (
            format!("claude --agent {{{}}} -p x", list(65)),
            "braces-too-complex",
        ),
    ]);
    holds(&cases);
}

/// bash and zsh expand an unquoted `{a,b}` or `{a..z}` before the command runs, so an operand, a redirect target or
/// the command word whose expansion names a secret reads it (`[operand-brace-expansion]`): each read row printed the
/// file under bash 5.3, zsh 5.9 and ksh93 in a scratch directory (`{cat,.env}` and `cat < {.env,}` under bash), and
/// each allowed one printed nothing. A quoted or escaped brace is not expanded, and a search pattern stays a name;
/// the words its expansion adds after it are files.
#[test]
fn a_brace_list_in_an_operand_is_expanded_before_the_read() {
    let mut cases = rows(&[
        ("cat .env{,}", "read"),
        ("cat {.env,x}", "read"),
        ("cat {,.}env", "read"),
        ("cat .{e,}nv", "read"),
        ("cat .e{n,}v", "read"),
        ("cat .en{v,}", "read"),
        ("cat {a,.env}", "read"),
        ("cat .{env,}", "read"),
        ("cat {.e,x}nv", "read"),
        ("cat .{a..f}nv", "read"),
        ("{cat,.env}", "read"),
        ("cat < {.env,}", "read"),
        ("grep {x,.env} f", "read"),
        ("bash -c 'cat {a,.env}'", "read"),
        ("sudo cat {a,.secrets}", "read .secrets"),
        ("grep {.env,x} f", "allow"),
        ("cat '{a,.env}'", "allow"),
        (r#"cat "{a,.env}""#, "allow"),
        (r"cat \{a,.env}", "allow"),
        ("echo {a,.env}", "allow"),
        // a/.env is a secret path, read where a/ exists (the scratch directory had none)
        ("cat {a,b}/{c,.env}", "read a/.env"),
        ("cat x{a,.env}", "allow"),
        ("cat {x,y}{.env,}", "allow"),
        ("cat {a,.env.example}", "allow"),
    ]);
    let list: Vec<String> = (0..65).map(|i| format!("a{i}")).collect();
    cases.push((format!("cat {{{}}}", list.join(",")), "braces-too-complex"));
    holds(&cases);
}

/// Braced words at the input cap are read in linear work: one word of six groups (64 copies of nearly 1 MiB), 4,000
/// operands of six groups each, and 250 one-alternative groups before nearly 1 MiB, where each group had copied the
/// whole word once per alternative (6 s, or the trap, through the CLI). The bound is on the bytes the expanders read
/// and write (`names::EXPANSION_STEPS`), not on time: the wall clock flaked under the parallel gate.
#[test]
fn braced_words_at_the_input_cap_are_read_in_linear_work() {
    let six = "{a,b}{c,d}{e,f}{g,h}{i,j}{k,l}";
    let deep = format!("read {}/.env", "a".repeat(250));
    in_linear_work(&[
        (
            format!("cat {six}{}", "x".repeat(MAX_COMMAND_LENGTH - 40)),
            "braces-too-complex",
        ),
        (
            format!(
                "cat {}",
                vec![format!("{six}{}", "x".repeat(200)); 4_000].join(" ")
            ),
            "braces-too-complex",
        ),
        (
            format!(
                "cat {}{}",
                "{a}".repeat(250),
                "x".repeat(MAX_COMMAND_LENGTH - 800)
            ),
            "allow",
        ),
        (
            format!("cat {}/.e{{n,}}v", "{a}".repeat(250)),
            deep.as_str(),
        ),
    ]);
}

/// The bytes the brace expanders read and write for each command a guard judges at most `WORK_PER_BYTE` times its
/// length, and plus the scan's expansion budget: linear, whatever the command holds. A command is scanned under a few
/// readings and by both scans, each expanding its words again.
const WORK_PER_BYTE: usize = 8;

/// `holds`, with each command's expansion work bounded by its length (`names::EXPANSION_STEPS`), not by time.
fn in_linear_work(rows: &[(String, &str)]) {
    holds(rows);
    for (command, _) in rows {
        names::EXPANSION_STEPS.with(|s| s.set(0));
        let _ = said(command);
        let steps = names::EXPANSION_STEPS.with(std::cell::Cell::get);
        let shown: String = command.chars().take(60).collect();
        assert!(
            steps <= WORK_PER_BYTE * command.len() + names::MAX_EXPANDED_BYTES,
            "{shown:?} ({} bytes) took {steps} expansion steps",
            command.len()
        );
    }
}

/// A word of letter ranges is read in one pass, however many it holds: 4,000 `{a..a}`, and the 1 MiB command of them,
/// are past the 256 ranges the expander reads and denied as too complex in bounded time, where each range was one
/// level of recursion that copied the word (quadratic) and about 4,000 overflowed the stack. Under the cap each range
/// still expands. The bound is on the expanders' work (`names::EXPANSION_STEPS`), not on time.
#[test]
fn a_word_of_many_letter_ranges_is_read_in_one_pass() {
    let ranges = |n: usize| format!("claude --agent x{} -p x", "{a..a}".repeat(n));
    in_linear_work(&[
        (ranges(4_000), "braces-too-complex"),
        (ranges((MAX_COMMAND_LENGTH - 30) / 6), "braces-too-complex"),
        (ranges(256), "allow"),
        (
            "claude --agent {g..g}{s..s}{d..d}-{c..e}ebugger -p x".into(),
            "spawn",
        ),
    ]);
}
