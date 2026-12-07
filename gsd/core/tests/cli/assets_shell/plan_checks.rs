//! The planning checks' blocks: the validate-only parse forms read the body on stdin (the plan checker writes no
//! file), smart discuss marks its own decisions so the count reads that mark, and a review's open counts that cannot
//! be read stop the block.

use super::{Shell, asset, block, line};
use crate::harness::{Project, project};

const VALIDATION: &str = "gsd-core/references/planner-verify-command-validation.md";

/// The parse form starting with `start`, run on `body` from its heredoc: its exit code.
fn parse(sh: &Shell, start: &str, body: &str) -> i32 {
    let text = asset(VALIDATION);
    let lines: Vec<&str> = text.lines().collect();
    let at = lines
        .iter()
        .position(|l| l.trim_start().starts_with(start))
        .unwrap_or_else(|| panic!("no form starts with {start}"));
    let len = lines[at + 1..]
        .iter()
        .position(|l| l.trim() == "GSD_BODY")
        .expect("the heredoc ends");
    let form = lines[at..=at + 1 + len]
        .join("\n")
        .replace("{the body, verbatim}", body);
    let p = project("empty");
    sh.run_in(p.root(), &form).2
}

/// `bash-n` and `python-ast` take the body on stdin through the runner, so the read-only checker re-runs them with no
/// body file: a body that does not parse fails its form, one that parses passes.
#[test]
fn the_parse_forms_read_the_body_on_stdin() {
    let sh = Shell::only(&["bash", "python3"]);
    let bash = "specforge run --deadline 10 -- bash -n <<'GSD_BODY'";
    assert_ne!(parse(&sh, bash, "echo $("), 0);
    assert_eq!(
        parse(&sh, bash, "echo \"$(id)\" `whoami`"),
        0,
        "the body stays inert"
    );
    let python = "specforge run --deadline 10 -- python3 -I -c";
    assert_ne!(parse(&sh, python, "def ("), 0);
    assert_eq!(parse(&sh, python, "x = 1"), 0);
    let text = asset("agents/gsd-plan-checker.md");
    let check = block(&text, "### Check 8g", "## Dimension 9");
    assert!(check.contains("on stdin"), "{check}");
    assert!(check.contains("not re-run (no write)"), "{check}");
}

/// Smart discuss marks the decisions it takes on its own with `autonomous`, and `{auto_count}` counts that mark: a
/// decision the person chose and rated `reversible` is not counted, and the planner's text reads the mark.
#[test]
fn an_autonomous_decision_is_the_marked_one() {
    let sh = Shell::only(&[]);
    let p = project("discuss");
    let phase = "v1.0/02";
    for (id, extra) in [("D-08", vec!["--autonomous", "true"]), ("D-09", vec![])] {
        let mut args = vec![
            "new",
            "decision",
            id,
            "A choice",
            "--in",
            "spec/discuss.spec",
            "--phase",
            phase,
            "--origin",
            "context",
            "--area",
            "Storage",
            "--text",
            "A choice",
            "--reversibility",
            "reversible",
            "--rationale",
            "cheap to undo",
        ];
        args.extend(extra);
        let run = p.run(&args);
        assert_eq!(run.code, 0, "{id}: {}", run.all());
    }
    let text = asset("gsd-core/references/autonomous-smart-discuss.md");
    let count = line(
        &text,
        "specforge query \"$MILESTONE/${PHASE_NUM}\" --depth 1 --kinds decision",
    );
    let (out, err, code) = sh.run_in(p.root(), &format!("MILESTONE=v1.0\nPHASE_NUM=02\n{count}"));
    assert_eq!((out.as_str(), code), ("v1.0/02/D-08\n", 0), "{err}");
    for path in [
        "agents/gsd-planner.md",
        "gsd-core/references/planner-reversibility.md",
    ] {
        let text = asset(path);
        assert!(
            !text.contains("Decided autonomously"),
            "{path} reads a heading nothing renders"
        );
        assert!(
            text.contains("`autonomous`"),
            "{path} does not read the mark"
        );
    }
}

/// A review id that holds no derived counts (not a review) stops the block: an unread `open.high` is not 0, which
/// would read as converged. A review with no open concern reads 0 and 0 and goes on.
#[test]
fn an_unread_open_count_stops_the_block() {
    let sh = Shell::only(&[]);
    let p: Project = project("execute");
    p.write(
        "spec/review.spec",
        "review RV9 \"Round 1\" {\n  phase v1.0/01\n  plans [v1.0/01/01-01]\n}\n",
    );
    for (path, setup) in [
        ("gsd-core/workflows/review.md", ""),
        (
            "gsd-core/workflows/plan-review-convergence.md",
            "PHASE_ID=v1.0/01\n",
        ),
    ] {
        let text = asset(path);
        let counts = block(
            &text,
            "HIGH_COUNT=$(specforge query",
            "open.high or open.actionable",
        );
        let (out, err, code) = sh.run_in(
            p.root(),
            &format!("{setup}REVIEW_ID=v1.0/01\n{counts}\necho went-on"),
        );
        assert_ne!(code, 0, "{path}: {out}");
        assert!(!out.contains("went-on"), "{path}: {out}");
        assert!(err.contains("unreadable"), "{path}: {err}");
        let (out, err, code) = sh.run_in(
            p.root(),
            &format!("{setup}REVIEW_ID=v1.0/01/RV9\n{counts}\necho \"went-on $HIGH_COUNT $ACTIONABLE_COUNT\""),
        );
        assert_eq!((out.as_str(), code), ("went-on 0 0\n", 0), "{path}: {err}");
    }
}
