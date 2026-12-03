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
