//! `/gsd-resume-work`'s reads, end to end: the plans its incomplete-work check lists are a graph answer, not a shell
//! filter of plans against summaries.

use crate::harness::project;

/// resume-project's incomplete-plan loop: every plan of the milestone no summary names, in the graph's order. The
/// `execute` project has three plans and one summary (01-01's).
#[test]
fn resume_lists_each_plan_without_a_summary() {
    let p = project("execute");
    let run = p.run(&[
        "query",
        "v1.0",
        "--depth",
        "3",
        "--kinds",
        "plan",
        "--pick",
        ".nodes[fields.summarized=false].id",
    ]);
    assert_eq!(run.code, 0, "{}", run.all());
    assert_eq!(
        run.stdout,
        "v1.0/01/01-02\nv1.0/02/02-01\n",
        "{}",
        run.all()
    );
    // the summarized plan answers true, so the filter is the field's value, never its absence
    assert_eq!(p.fields_of("v1.0/01/01-01")["summarized"], true);
}
