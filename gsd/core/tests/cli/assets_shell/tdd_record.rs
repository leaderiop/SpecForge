//! The RED evidence record is the runner's answer, not the executor's word: tdd.md's RED step runs the target test
//! through `specforge run --format json` into the plan's evidence directory.

use super::{Shell, asset, fence_after};
use crate::harness::project;

const EVIDENCE: &str = ".specforge/state/gsd__core/tdd-evidence/01-01/red-run.json";

/// The record holds the run as the runner answered it: the argv, the exit code and the report's text.
#[test]
fn the_red_record_is_the_runners_answer() {
    let sh = Shell::only(&["sh"]);
    let fence = fence_after(
        &asset("gsd-core/references/tdd.md"),
        "4. Persist the RED evidence",
    );
    assert!(fence.contains("{the target test command}"), "{fence}");
    let fence = fence.replace(
        "{the target test command}",
        "sh -c 'echo \"not ok 1 - adds a task\"; exit 1'",
    );
    let p = project("execute");
    // the Write tool writes the plan's half first, which makes the folder (the files port withholds the state directory)
    p.write(&EVIDENCE.replace("red-run.json", "target.json"), "{}");
    let (out, err, code) = sh.run_in(p.root(), &format!("PHASE=01\nPLAN=01\n{fence}"));
    assert_eq!(code, 0, "{out} {err}");
    let record: serde_json::Value =
        serde_json::from_str(&p.read(EVIDENCE)).unwrap_or_else(|e| panic!("{e}: {out} {err}"));
    assert_eq!(record["exit"], 1, "{record}");
    assert_eq!(record["argv"][0], "sh", "{record}");
    assert_eq!(record["stdout"], "not ok 1 - adds a task\n", "{record}");
}
