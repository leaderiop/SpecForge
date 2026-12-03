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
