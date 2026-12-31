use crate::support::{Cli, TestProject};
use specforge_test_macros::test as specforge_test;

/// The example where it lives, not a frozen copy: its review document's snapshot moves with the example, on purpose.
fn todo_app() -> TestProject {
    TestProject::copy_of(specforge_repo_root::repo_root().join("examples/todo-app"))
}

fn shop() -> TestProject {
    TestProject::copy_of(specforge_repo_root::repo_root().join("examples/shop"))
}

#[specforge_test(requirement = "FEATURE-112")]
fn todo_app_review_document() {
    let run = Cli::on(&todo_app())
        .run(&["export", "--format", "markdown"])
        .exits(0);
    assert_eq!(
        run.stdout.matches("\n## ").count(),
        9,
        "one section per entity"
    );
    assert!(
        run.stdout
            .contains("## requirement `TASK-02` — Complete a task"),
        "{}",
        run.stdout
    );
    insta::assert_snapshot!("todo_app_review_document", run.stdout);
}

#[specforge_test(requirement = "FEATURE-112")]
fn shop_review_document() {
    let run = Cli::on(&shop())
        .run(&["export", "--format", "markdown"])
        .exits(0);
    assert!(
        run.stdout
            .contains("## requirement `CART-01` — An item enters the cart once"),
        "{}",
        run.stdout
    );
    insta::assert_snapshot!("shop_review_document", run.stdout);
}

#[test]
fn markdown_ignores_the_budget_and_the_schema_flags() {
    let project = shop();
    let plain = Cli::on(&project)
        .run(&["export", "--format", "markdown"])
        .exits(0);
    let flagged = Cli::on(&project)
        .run(&[
            "export",
            "--format",
            "markdown",
            "--max-tokens",
            "5",
            "--with-schema",
        ])
        .exits(0);
    assert_eq!(flagged.stdout, plain.stdout);
}

#[test]
fn a_written_reference_that_does_not_resolve_is_in_the_document() {
    let project = shop();
    project.write(
        "spec/plan.spec",
        concat!(
            "milestone v1 \"First\" {\n}\n\n",
            "phase 01 \"Cart\" {\n  milestone v1\n  slug \"cart\"\n  goal \"The cart holds items\"\n",
            "  requirements [CART-01, ghost_req]\n  success_criteria [\"An item enters once\", \"An empty name is refused\"]\n}\n",
        ),
    );
    let run = Cli::on(&project)
        .run(&["export", "--format", "markdown"])
        .exits(0);
    assert!(
        run.stdout
            .contains("| requirements | `CART-01` | requirement | An item enters the cart once |"),
        "{}",
        run.stdout
    );
    assert!(
        run.stdout
            .contains("| requirements | `ghost_req` | — | *unresolved* |"),
        "{}",
        run.stdout
    );
}

#[specforge_test(requirement = "FEATURE-112")]
fn complete_task_reads_as_a_review_document() {
    let project = todo_app();
    let run = Cli::on(&project)
        .run(&[
            "export", "--format", "markdown", "--scope", "TASK-02", "--depth", "0",
        ])
        .exits(0);
    insta::assert_snapshot!(run.stdout, @r###"
    # Specification

    1 entity around `TASK-02` (depth 0).

    ## requirement `TASK-02` — Complete a task

    `spec/project.spec:52`

    **Fields**

    | Field | Value |
    |---|---|
    | category | Tasks |
    | tier | v1 |
    | proof | not_run *(computed)* |
    | status | pending *(computed)* |

    **text**

    Completing an existing task MUST set its status to `done` and emit a
    task_completed event, once per completion.
    "###);
}
