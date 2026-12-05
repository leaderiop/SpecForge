//! The text re-ports of `/gsd-review`: the over-cap lane refusal (v1.20 row 15, upstream #4559, carried from the phase
//! 21 verifier) and the `--cycle-summary` counters (v1.23 #4, upstream #4617).

use super::{HOSTS, rendered_with};

/// The body of the shell function `name` in `text`, from its `name() {` line to its closing `}` line.
fn function<'a>(text: &'a str, name: &str) -> &'a str {
    let open = format!("{name}() {{");
    let start = text
        .find(&open)
        .unwrap_or_else(|| panic!("no function {name}"));
    let body = &text[start..];
    let end = body.find("\n}\n").expect("the function's closing brace");
    &body[..end]
}

/// A lane whose prompt exceeds its context cap does not run, and no prompt is trimmed: `run_review_lane` asks
/// `specforge gsd review-lane-cap` for the whole prompt's size before it runs the lane, writes the answer's stub to
/// the lane's review file, hands the refusal row to the round, and returns before the lane's result line.
#[test]
fn the_review_lane_refuses_an_over_cap_prompt() {
    for host in HOSTS {
        let text = rendered_with("review", host, &[("phase", "3")]);
        let lane = function(&text, "run_review_lane");
        let size = lane
            .find(r#"PROMPT_BYTES=$(specforge files stat "$RUN_DIR/gsd-review-prompt.md" --pick '.entries[0].size')"#)
            .unwrap_or_else(|| panic!("{host}: the lane does not measure the whole prompt"));
        let ask = lane
            .find(r#"STUB=$(specforge gsd review-lane-cap --lane "$SLUG" --prompt-bytes "$PROMPT_BYTES" --pick .stub)"#)
            .unwrap_or_else(|| panic!("{host}: the lane does not ask review-lane-cap"));
        let run = lane
            .find("# review-lane invoke:")
            .unwrap_or_else(|| panic!("{host}: no lane run"));
        assert!(
            size < ask && ask < run,
            "{host}: the cap is not asked before the lane runs"
        );
        let refused = &lane[ask..run];
        for line in [
            r#"printf '%s\n' "$STUB" > "$RUN_DIR/gsd-review-$SLUG.md""#,
            r#"--pick .refusal > "$RUN_DIR/gsd-review-refused-$SLUG.json""#,
            "return 0",
        ] {
            assert!(
                refused.contains(line),
                "{host}: a refused lane does not run `{line}`"
            );
        }
        for trim in [
            "prepare_trimmed_prompt_for_reviewer",
            "prompt-budget",
            "budget_too_small",
            "review skipped: prompt budget",
            "budget-skipped",
            "trimmed lane",
            "PROMPT_ARG",
        ] {
            assert!(
                !text.contains(trim),
                "{host}: the review still trims: {trim}"
            );
        }
        // the skip gate and the coverage loop key on the stub's marker
        assert_eq!(
            text.matches(r#"specforge files search -q -F "review did not run: prompt exceeds""#)
                .count(),
            2,
            "{host}: the gates do not key on the refusal marker"
        );
        assert!(
            text.contains("- `refused`: the lanes refused for their prompt cap (#4559)"),
            "{host}: the round does not record its refused lanes"
        );
    }
}

/// The lines of `text` that read `count` from the recorded round.
fn reads<'a>(text: &'a str, count: &str) -> Vec<&'a str> {
    text.lines()
        .filter(|l| l.starts_with(&format!("{count}=$(specforge query \"$REVIEW_ID\"")))
        .collect()
}

const CYCLE_SUMMARY: &str =
    "CYCLE_SUMMARY: current_high={HIGH_COUNT} current_actionable={ACTIONABLE_COUNT}";

/// v1.23 #4 (upstream #4617): `--cycle-summary` ends the review with the machine-readable counters. The flag is typed,
/// so it must reach the step that acts on it: a flag that is only declared prints nothing.
#[test]
fn the_review_prints_its_cycle_summary_when_asked() {
    for host in HOSTS {
        let asked = rendered_with("review", host, &[("phase", "3"), ("cycle_summary", "true")]);
        assert!(
            asked.contains(r#"CYCLE_SUMMARY_ASKED="true""#),
            "{host}: the typed --cycle-summary does not reach the cycle_summary step"
        );
        assert!(
            asked.contains(CYCLE_SUMMARY),
            "{host}: no CYCLE_SUMMARY line"
        );
        for section in [
            "## Current HIGH Concerns",
            "## Current Actionable Non-HIGH Concerns",
        ] {
            assert!(asked.contains(section), "{host}: no `{section}`");
        }
        assert!(
            asked.contains("emit no\nCYCLE_SUMMARY line"),
            "{host}: a run that reviewed nothing still prints counters"
        );
        let plain = rendered_with("review", host, &[("phase", "3")]);
        assert!(
            plain.contains(r#"CYCLE_SUMMARY_ASKED="false""#),
            "{host}: without the flag the step does not read false"
        );
    }
}

/// The counters `/gsd-review --cycle-summary` prints are the ones `/gsd-plan-review-convergence` prints: the same
/// line, read from the same fields of the recorded round (`open.high`, `open.actionable`) by the same query.
#[test]
fn the_cycle_summary_counts_are_the_convergence_counts() {
    for host in HOSTS {
        let review = rendered_with("review", host, &[("phase", "3"), ("cycle_summary", "true")]);
        let convergence = rendered_with("plan-review-convergence", host, &[("phase", "3")]);
        for text in [&review, &convergence] {
            assert!(text.contains(CYCLE_SUMMARY), "{host}: no `{CYCLE_SUMMARY}`");
        }
        for (count, field) in [
            ("HIGH_COUNT", "'.nodes[0].fields.open.high'"),
            ("ACTIONABLE_COUNT", "'.nodes[0].fields.open.actionable'"),
        ] {
            let ours = reads(&review, count);
            let theirs = reads(&convergence, count);
            assert!(
                !ours.is_empty() && ours.iter().all(|l| l.contains(field)),
                "{host}: the review does not read {count} from {field}: {ours:?}"
            );
            assert!(
                ours.iter().all(|l| theirs.contains(l)),
                "{host}: the review reads {count} unlike convergence: {ours:?} vs {theirs:?}"
            );
        }
    }
}
