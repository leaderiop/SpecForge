//! A typed edit's graph change is what its edits declare (ADR 0198): no verb over a real project is refused as
//! undeclared_change.

use super::typed_todo::{todo_example, typed_todo};
use super::*;
use specforge_project::testing::TestProject;

fn retitle(id: &str, title: &str) -> Edit {
    Edit::Retitle {
        entity_id: id.to_string(),
        title: title.to_string(),
    }
}

fn verify(id: &str, text: &str) -> (Edit, Edit) {
    let (entity_id, kind, text) = (id.to_string(), Some("unit".to_string()), text.to_string());
    (
        Edit::AddVerify {
            entity_id: entity_id.clone(),
            kind: kind.clone(),
            text: text.clone(),
        },
        Edit::RemoveVerify {
            entity_id,
            kind,
            text,
        },
    )
}

#[specforge_test_macros::test(requirement = "FEATURE-131")]
fn every_verb_over_the_tasks_project_is_accepted() {
    let c = project(&[("tasks.spec", TASKS)]);
    let (_, remove) = verify("complete_task", "completing sets the status");
    let (add, _) = verify("complete_task", "completing stamps the time");
    let verbs = [
        set("list_tasks", "category", one("command")),
        unset("complete_task", "invariants"),
        link("list_tasks", "invariants", "extra_rule"),
        unlink("complete_task", "invariants", "done_stamped"),
        retitle("complete_task", "Complete It"),
        add,
        remove,
        create(
            "behavior",
            "archive_task",
            "tasks.spec",
            &[
                ("types", many(&["Task"])),
                ("contract", one("When asked, the system MUST archive.")),
                ("category", one("command")),
            ],
        ),
        Edit::Delete {
            entity_id: "extra_rule".into(),
            unlink_references: true,
        },
        Edit::Delete {
            entity_id: "done_stamped".into(),
            unlink_references: true,
        },
    ];
    for verb in &verbs {
        let planned = plan(&c, std::slice::from_ref(verb))
            .unwrap_or_else(|e| panic!("{verb:?}: {}", e.error.message));
        assert!(!planned.change().is_empty(), "{verb:?} changes something");
    }
    // The list at once: the deletes of one entity and the edit of another do not interfere.
    let list: Vec<Edit> = verbs[..9].to_vec();
    plan(&c, &list).unwrap_or_else(|e| panic!("{}", e.error.message));
}

#[test]
fn every_block_of_the_todo_app_is_retitled_and_given_a_verify_line_without_a_stray_change() {
    retitled_and_verified(&todo_example(), &[]);
}

#[test]
fn every_block_of_the_typed_todo_app_is_retitled_and_given_a_verify_line_without_a_stray_change() {
    // A union's body holds only its variants: it takes no verify line.
    retitled_and_verified(&typed_todo(), &[("TaskStatus", "not_editable")]);
}

/// Every block of `todo` plans a retitle and a verify line, each a change, but for the `refused_as` ones (an id and
/// the code), and none is refused as an undeclared change.
fn retitled_and_verified(todo: &TestProject, refused_as: &[(&str, &str)]) {
    let compiled = todo.compile();
    let view = ProjectView::of(&compiled);
    let (mut blocks, mut planned, mut refused) = (0, 0, Vec::new());
    for node in compiled.graph().nodes() {
        let id = node.id.raw.to_string();
        if node.kind.raw == "spec" {
            continue;
        }
        blocks += 1;
        let title = format!("{} again", node.title.clone().unwrap_or_default());
        let (add, _) = verify(&id, "the obligation holds");
        for edit in [retitle(&id, &title), add] {
            match edit::plan(&view, std::slice::from_ref(&edit)) {
                Ok(plan) => {
                    assert!(!plan.change().is_empty(), "{edit:?} changes something");
                    planned += 1;
                }
                Err(refusal) => {
                    let code = refusal.error.code.to_string();
                    assert_ne!(
                        code, "undeclared_change",
                        "{edit:?}: {}",
                        refusal.error.message
                    );
                    refused.push((id.clone(), code));
                }
            }
        }
    }
    let expected: Vec<(String, String)> = refused_as
        .iter()
        .map(|(id, code)| (id.to_string(), code.to_string()))
        .collect();
    assert_eq!(refused, expected);
    assert_eq!(planned, 2 * blocks - refused.len());
    assert!(blocks > 1, "the project holds blocks: {blocks}");
}

/// A block holding a padded value, which format keeps, takes every verb.
#[specforge_test_macros::test(requirement = "FEATURE-131")]
fn a_block_holding_a_padded_value_takes_a_typed_edit() {
    const PADDED: &str = "invariant done_stamped \"Done Stamped\" {\n  guarantee \"done tasks carry a time\"\n}\n\n\
        invariant extra_rule \"Extra Rule\" {\n  guarantee \"something else\"\n}\n\n\
        behavior list_tasks \"List Tasks\" {\n  category   \" query\"\n  invariants [\" done_stamped \"]\n  \
        contract   \"When asked, the system MUST list.\"\n}\n";
    let c = project(&[("p.spec", PADDED)]);
    let (add, _) = verify("list_tasks", "lists every task");
    for edit in [
        set(
            "list_tasks",
            "contract",
            one("When asked, the system MUST list all."),
        ),
        link("list_tasks", "invariants", "extra_rule"),
        add,
    ] {
        let text = after(&c, "p.spec", std::slice::from_ref(&edit));
        assert!(text.contains("category   \" query\""), "{edit:?}: {text}");
        assert!(text.contains("\" done_stamped \""), "{edit:?}: {text}");
    }
}
