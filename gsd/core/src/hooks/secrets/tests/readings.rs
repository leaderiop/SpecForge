//! Ported from gsd-core v1.24.0 tests/gsd-secret-read-guard.test.cjs, MIT, Copyright (c) 2026 Open GSD; see gsd/core/LICENSE-GSD
//!
//! The readings of #5255 the shells agree on and the guard must make too, each row a call of upstream's suite and the
//! answer upstream gave: a run of `$` pairs left to right inside "…" and in a heredoc body.

use super::v1_24::{Want, holds, read};

fn rows(commands: &[&str], want: impl Fn() -> Want) -> Vec<(String, Want)> {
    commands
        .iter()
        .map(|c| ((*c).to_string(), want()))
        .collect()
}

/// `a run of `$` before `{` or `(` pairs left to right` and its dash reading: `"$$("` is the PID and a `(`, so the
/// quote ends at its own `"` and the read after it runs.
#[test]
fn a_run_of_dollars_pairs_inside_quotes_and_heredoc_bodies() {
    holds(rows(
        &[
            "echo \"$$(\" ; cat .env",
            "echo \"x$$(\" ; cat .env",
            "echo \"$$$$(\" ; cat .env",
            "echo $(echo \"$$(\" ; cat .env)",
            "echo $${\"$$(\" ; cat .env",
            "echo $${\"$$(\"\ncat .env",
            "cat <(echo \"$$(\") .env",
            "cat <<EOF\n$$( ' $(cat .env) ' )\nEOF",
            "echo \"$(cat <<EOF\n$$( ' $(cat .env) ' )\nEOF\n)\"",
            "cat <<EOF\n\\$$$( ' $(cat .env) ' )\nEOF",
            "cat <<EOF\n\\\\\\$$$( ' $(cat .env) ' )\nEOF",
            "echo \"$$(\"x$'\\''${$'\ncat .env",
        ],
        || read(".env"),
    ));
}

/// `${…} is read past its quotes, spans and substitutions` and `a line continuation inside a ${…} within "…": dash
/// removes it first`: each `${…}` ends where a shell ends it, and the read after it runs. The rows with a `#` comment
/// or a `case` pattern in a `$( )` in the `${…}` are found by the scan with the reader off.
#[test]
fn a_parameter_expansion_is_read_past_its_quotes_and_spans() {
    let mut all = rows(
        &[
            "cat $'a' ${x:-<(cat .env)}",
            "echo \"${x%'\"'$${y}'}\" $'\\'; cat .env #'",
            "echo \"${10%'\"'$${y}'}\" $'\\'; cat .env #'",
            "echo \"${?%'\"'$${y}'}\" $'\\'; cat .env #'",
            "echo \"${x\\\n%'\"'$${y}'}\" $'\\'; cat .env #'",
            "echo \"${\\\nx%'\"'$${y}'}\" $'\\'; cat .env #'",
            "echo \"$\\\n{x%'\"'$${y}'}\" $'\\'; cat .env #'",
            "echo \"${x\\\n\\\n#'\"'$${y}'}\" $'\\'; cat .env #'",
        ],
        || read(".env"),
    );
    all.extend(rows(
        &[
            "echo \"${x:-\"'\"}\"; cat $'.env' #'\"",
            "echo \"${x#\"'\"}\"; cat $'.env' #'\"",
            "echo $'a' \"${x##\"'\"$'\\'}\"; cat $'.env' #'",
            "echo \"${x%<(echo })\"'\"}\"; cat $'.env'",
            "echo ${x:-$(: # (\n)} # )\ncat $'.env' # }",
            "echo ${x:-$( (echo a)# (\n)}\ncase a in a) : ;; esac; cat $'.env' #}",
            "( echo ${x:-$( (echo a)# (\n)}\n)\ncat $'.env' #}",
            "echo ${x:-$( ((1))# (\n)}\ncase a in a) : ;; esac; cat $'.env' #}",
            "echo ${x:-$( (echo a)\\\n# (\n)}\ncase a in a) : ;; esac; cat $'.env' #}",
            "echo ${x:-$(echo $((1)); : # (\n)}\ncase a in a) : ;; esac; cat $'.env' #}",
            "echo ${x:-$(case a in a) : # '\n;; esac)}; cat $'.env' #'}",
            "echo ${x:-$((echo a) # (\n)}\ncase a in a) : ;; esac; cat $'.env' #}",
            "echo ${x:-\\}; cat $'.e\\x6ev'",
        ],
        || read(".env"),
    ));
    holds(all);
}

/// `a heredoc tag that is a brace, or holds a `${` that never closes` and `nothing the scanner denied before #5255 is
/// allowed`: a brace or a `${` where a tag is due is the tag's text to dash and the plain reading, and the earlier
/// reading, where the brace is a group and the `${` an expansion, is scanned too.
#[test]
fn a_heredoc_tag_holding_a_brace_is_read_both_ways() {
    let mut all = rows(
        &[
            "<<${;cat .env",
            "<<${x;cat .env",
            "<<${#;cat .env",
            "<<${ ;cat .env",
            "<<x${;cat .env",
            ": <<${;cat .env #}",
            "<<${;cat .env\n}\n",
            "<<$'E'${; cat .env #",
            ": <<} E$(x y)F\nE$(x y)F\ncat .env\n",
            ": <<{ E$(x y)F\nE$(x y)F\ncat .env\n",
            ": <<} E\r\nE\r\ncat .env\n",
            "<<{ E\r\nE\r\ncat .env\n",
            ": <<{ E`x y`F\nE`x y`F\ncat .env\n",
            "(: <<} E$(x y)F\nE$(x y)F\ncat .env\n)",
            "eval ': <''<} E$(x y)F\nE$(x y)F\ncat .env\n'",
            "<<}\n$(<<\n) t .env",
            "<<$(<<} E\r\n)\nE\r\nt .env",
        ],
        || read(".env"),
    );
    all.push((
        ": <<} E\nE\nclaude --agent gsd-debugger\n".into(),
        Want::Debugger,
    ));
    holds(all);
}

/// `${…} is read past its quotes, spans and substitutions`, the allowed rows: inside a `${…}` a `$'…'` span holds its
/// `$( )` or backticks as text, and `$$(` is the PID and a `(`, so no shell runs the read (bash 5.3, zsh 5.9 and dash
/// measured on each).
#[test]
fn a_parameter_default_runs_no_span_a_quote_or_pid_holds() {
    holds(rows(
        &[
            "echo ${x:-$'\\'$(cat .env)\\''}; ls",
            "echo a${x:-$'\\'`cat .env`\\''}; ls",
            "echo $'a' ${x:-$$(cat .env)}; ls",
            "echo ${x:-$$(cat .env)}; ls",
        ],
        || Want::Allow,
    ));
}

/// `the default of a ${…} word is a name the command reads` (#6132): an input redirect and a word xargs reads on stdin
/// name the word as written, as upstream's denial does; an operand names the variant that reads.
#[test]
fn a_redirect_or_xargs_word_with_a_default_is_named_as_written() {
    let mut all: Vec<(String, Want)> = [
        ("cat < ${x:-.env}", "${x:-.env}"),
        ("cat 0< ${x:-.env}", "${x:-.env}"),
        ("exec 3< ${x:-.env}", "${x:-.env}"),
        ("while read l; do :; done < ${x:-.env}", "${x:-.env}"),
        ("cat < ${x:-a .env}", "${x:-a .env}"),
        ("xargs cat <<< ${y[a b]-.env}", "${y[a b]-.env}"),
        ("xargs cat <<EOF\n${y[a b]-.env}\nEOF", "${y[a b]-.env}"),
    ]
    .into_iter()
    .map(|(c, w)| (c.to_string(), read(w)))
    .collect();
    all.push(("cat ${x:-.env}".into(), read(".env")));
    holds(all);
}

/// The read-write redirect `<>` opens its target on stdin (fd 0 by default) as `<` does: each read row printed the
/// file under bash 5.3, zsh 5.9 and dash in a scratch directory (ksh93 the `0<>` one); `3<>` opens it on fd 3, which
/// `cat` does not read, but the file is opened for reading all the same.
#[test]
fn a_read_write_redirect_reads_its_target() {
    let mut all = rows(
        &["cat <> .env", "cat 0<> .env", "cat 3<> .env", "cat <>.env"],
        || read(".env"),
    );
    all.extend(rows(&["cat <> notes.txt", "cat <> .env.example"], || {
        Want::Allow
    }));
    holds(all);
}

/// `a heredoc left waiting by a substitution closed on its line` (#5515): an opener spelled with quotes in an `eval`
/// or `bash -c` body leaves a heredoc waiting the line does not spell, so the reading where it waits for nothing runs
/// on the body; and the debugger-spawn check reads spans with no queue, because a queued orphan takes lines a real
/// shell runs.
#[test]
fn an_orphan_heredoc_in_a_body_or_before_a_spawn_hides_nothing() {
    let mut all = rows(
        &[
            "eval '$(cat <''<B)\ncat .env'",
            "bash -c '$(cat <''<B)\ncat .env'",
            "eval '$(cat <''<A) $(cat <''<B)\nA\ncat .env'",
            "eval '\"$(cat <''<A) $(echo\n)\"\ncat .env'",
        ],
        || read(".env"),
    );
    all.extend(rows(
        &[
            "echo $(cat <<EOF) x\nclaude --agent gsd-debugger\nEOF\n",
            "cat <(cat <<EOF) x\nclaude --agent gsd-debugger\nEOF\n",
            "echo $(cat <<EOF) x\nclaude --agent gsd-debugger",
        ],
        || Want::Debugger,
    ));
    holds(all);
}

/// The `${…}` reader's second walk (`readAsBefore`) runs where the line holds a `${` once its continuations are joined:
/// the check reads the line in place and answers as joining it first would, over every string of `$`, `{`, `\`, a
/// newline and a letter up to six characters long.
#[test]
fn a_parameter_opener_is_found_across_continuations_without_a_copy() {
    let alphabet = ['$', '{', '\\', '\n', 'a'];
    let mut strings = vec![String::new()];
    let mut checked = 0;
    for _ in 0..6 {
        strings = strings
            .iter()
            .flat_map(|s| alphabet.iter().map(move |c| format!("{s}{c}")))
            .collect();
        for s in &strings {
            let joined = s.replace("\\\n", "").contains("${");
            assert_eq!(super::super::readings::opens_parameter(s), joined, "{s:?}");
            checked += 1;
        }
    }
    assert_eq!(checked, 5 + 25 + 125 + 625 + 3125 + 15625);
}
