use super::*;

fn entity(id: &str, kind: &str, fields: &[(&str, &str)]) -> PassEntity {
    PassEntity {
        id: id.into(),
        kind: kind.into(),
        fields: fields
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect(),
        ..Default::default()
    }
}

fn edge(source: &str, label: &str, target: &str) -> PassEdge {
    PassEdge {
        source: source.into(),
        target: target.into(),
        label: label.into(),
    }
}

fn summary_input(planned: &[&str], completed: &[&str]) -> PassInput {
    let mut edges = vec![edge("S", "plan", "P")];
    edges.extend(planned.iter().map(|r| edge("P", "requirements", r)));
    edges.extend(
        completed
            .iter()
            .map(|r| edge("S", "requirements_completed", r)),
    );
    PassInput {
        entities: vec![entity("P", "plan", &[]), entity("S", "summary", &[])],
        edges,
        ..Default::default()
    }
}

#[test]
fn e401_names_the_missing_and_the_extra_ids() {
    let found = requirements(&summary_input(&["A-1", "A-2"], &["A-2", "B-1"]));
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].code, "E401");
    assert!(
        found[0].message.contains("missing A-1")
            && found[0].message.contains("not in the plan: B-1"),
        "{}",
        found[0].message
    );
    assert_eq!(found[0].entity.as_deref(), Some("S"));
    // Order does not matter, and a quick plan with none on either side is clean.
    assert!(requirements(&summary_input(&["A-1", "A-2"], &["A-2", "A-1"])).is_empty());
    assert!(requirements(&summary_input(&[], &[])).is_empty());
}

fn commit(kind: &str, task: Option<&str>) -> Commit {
    Commit {
        id: format!("P/{kind}0123456789"),
        kind: CommitType::parse(kind),
        plan: Some("P".into()),
        task: task.map(String::from),
        ..Default::default()
    }
}

fn tdd_input(task_types: &[&str]) -> PassInput {
    let mut entities = vec![entity("P", "plan", &[("type", "execute")])];
    for (i, kind) in task_types.iter().enumerate() {
        entities.push(entity(&format!("P/T{}", i + 1), "task", &[("type", kind)]));
    }
    PassInput {
        entities,
        ..Default::default()
    }
}

#[test]
fn w403_needs_a_red_commit_before_the_green_one() {
    let input = tdd_input(&["tdd"]);
    let green = red_before_green(&input, &[commit("feat", Some("P/T1"))]);
    assert_eq!(green.len(), 1, "{green:?}");
    assert_eq!(green[0].entity.as_deref(), Some("P/T1"));
    assert!(
        green[0].message.contains("GREEN commit 'feat0123456789'"),
        "{}",
        green[0].message
    );
    // RED first is clean; RED after GREEN is not; a task nobody committed is not judged.
    assert!(
        red_before_green(
            &input,
            &[commit("test", Some("P/T1")), commit("feat", Some("P/T1"))]
        )
        .is_empty()
    );
    assert_eq!(
        red_before_green(
            &input,
            &[commit("feat", Some("P/T1")), commit("test", Some("P/T1"))]
        )
        .len(),
        1
    );
    assert!(red_before_green(&input, &[commit("test", Some("P/T1"))]).is_empty());
    assert!(red_before_green(&input, &[]).is_empty());
}

/// `commit` with the recorded ancestry the collector wrote (`descends_from`).
fn descending(kind: &str, from: &[&Commit]) -> Commit {
    Commit {
        descends_from: Some(from.iter().map(|c| c.id.clone()).collect()),
        ..commit(kind, Some("P/T1"))
    }
}

#[test]
fn w403_follows_ancestry_when_it_was_collected() {
    let input = tdd_input(&["tdd"]);
    // RED on a parallel branch, made earlier than GREEN but not its ancestor: the clock is not evidence.
    let red = descending("test", &[]);
    let green = descending("feat", &[]);
    let found = red_before_green(&input, &[red.clone(), green]);
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(
        found[0].message.contains(
            "GREEN 'feat0123456789' does not descend from any RED (`test`) commit of task 'P/T1' (green_before_red)"
        ),
        "{}",
        found[0].message
    );
    // RED merged before GREEN, with a later clock (skew): GREEN descends from it, so it is clean.
    let green = descending("feat", &[&red]);
    assert!(red_before_green(&input, &[green.clone(), red.clone()]).is_empty());
    // Any GREEN of the task that descends from a RED is enough; a `fix` counts as GREEN.
    let early = descending("fix", &[]);
    assert!(red_before_green(&input, &[early, red.clone(), green]).is_empty());
    // A GREEN with no RED at all keeps the plain message.
    let alone = red_before_green(&input, &[descending("feat", &[])]);
    assert!(
        alone[0]
            .message
            .contains("with no RED `test(…)` commit before it"),
        "{}",
        alone[0].message
    );
}

#[test]
fn w403_judges_each_green_by_its_own_ancestry_or_by_time() {
    let input = tdd_input(&["tdd"]);
    // RED and GREEN recorded before the collector read parents, a later commit recorded after: the old pair is judged
    // by time, so the upgrade raises nothing.
    let red = commit("test", Some("P/T1"));
    let green = commit("feat", Some("P/T1"));
    let docs = descending("docs", &[&red, &green]);
    assert!(red_before_green(&input, &[red.clone(), green.clone(), docs]).is_empty());
    // An old GREEN with no RED before it still warns, whatever a newer commit carries.
    let later = descending("test", &[&green]);
    assert_eq!(red_before_green(&input, &[green, later]).len(), 1);
    // A new GREEN is judged by its own list even when an old RED precedes it in time.
    let new_green = descending("feat", &[]);
    assert_eq!(red_before_green(&input, &[red, new_green]).len(), 1);
}

#[test]
fn a_plan_commit_counts_only_for_the_plans_only_task() {
    // A lone tdd task: a commit naming only the plan is its own.
    assert_eq!(
        red_before_green(&tdd_input(&["tdd"]), &[commit("feat", None)]).len(),
        1
    );
    // Beside an auto task, GSD's plan-only wording is that task's as likely as the tdd one's: it names neither.
    let sibling = tdd_input(&["tdd", "auto"]);
    assert!(red_before_green(&sibling, &[commit("feat", None)]).is_empty());
    let two = tdd_input(&["tdd", "tdd"]);
    assert!(red_before_green(&two, &[commit("feat", None)]).is_empty());
    // A task of another kind is not judged at all.
    assert!(red_before_green(&tdd_input(&["auto"]), &[commit("feat", Some("P/T1"))]).is_empty());
}

#[test]
fn a_task_of_a_tdd_plan_is_judged() {
    let mut input = tdd_input(&["auto"]);
    input.entities[0] = entity("P", "plan", &[("type", "tdd")]);
    assert_eq!(
        red_before_green(&input, &[commit("fix", Some("P/T1"))]).len(),
        1
    );
}

/// gsd-core v1.24.0 #5455: a `fix(<phase>-<plan>)` GREEN is a GREEN. After a RED it is clean, by time or by ancestry;
/// alone it is W403, which names it as the GREEN.
#[test]
fn w403_counts_a_fix_green_commit_as_green() {
    let input = tdd_input(&["tdd"]);
    let pair = [commit("test", Some("P/T1")), commit("fix", Some("P/T1"))];
    assert!(red_before_green(&input, &pair).is_empty());
    let red = descending("test", &[]);
    assert!(red_before_green(&input, &[red.clone(), descending("fix", &[&red])]).is_empty());
    let alone = red_before_green(&input, &[commit("fix", Some("P/T1"))]);
    assert_eq!(alone.len(), 1, "{alone:?}");
    assert!(
        alone[0].message.contains("GREEN commit 'fix0123456789'"),
        "{}",
        alone[0].message
    );
}

/// gsd-core v1.24.0 #6404: a breaking-change subject (`test(01-03)!:`, `feat(01-03)!:`) is a commit of its type. The
/// collector's header reading drops the `!`, so W403 sees the RED and the GREEN: the pair is clean, and the GREEN alone
/// is W403.
#[test]
fn a_breaking_subject_is_read_as_its_type() {
    let read = |subject: &str| {
        let kind = crate::collectors::subject::parse(subject)
            .expect("a header")
            .kind;
        let mut read = commit(&kind, Some("P/T1"));
        read.subject = subject.into();
        read
    };
    let (red, green) = (
        read("test(01-03)!: Store tests"),
        read("feat(01-03)!: Store"),
    );
    assert_eq!(
        (red.kind, green.kind),
        (Some(CommitType::Test), Some(CommitType::Feat))
    );
    let input = tdd_input(&["tdd"]);
    assert!(red_before_green(&input, &[red, green.clone()]).is_empty());
    assert_eq!(red_before_green(&input, &[green]).len(), 1);
}

/// gsd-core v1.24.0 #6528 found a RED by a case-sensitive test-file pathspec, so a RED made only of capitalised test
/// files (`Tests/FooTest.php`, `Foo.TEST.js`, `Foo_Test.go`) was missed. W403 reads no path: a RED is a `test` commit
/// by its type, so the fix has nothing here to apply to. What can regress is a path reading added later, and the
/// control pins its absence: a `chore` commit made only of those test files is no RED, and the GREEN after it still
/// warns.
#[test]
fn a_red_is_read_by_its_type_never_by_its_test_files() {
    let input = tdd_input(&["tdd"]);
    let tests = || {
        ["Tests/FooTest.php", "Foo.TEST.js", "Foo_Test.go"]
            .map(String::from)
            .to_vec()
    };
    let green = Commit {
        files: vec!["src/Foo.php".into()],
        ..commit("feat", Some("P/T1"))
    };
    let red = Commit {
        files: tests(),
        ..commit("test", Some("P/T1"))
    };
    assert!(red_before_green(&input, &[red, green.clone()]).is_empty());
    let chore = Commit {
        files: tests(),
        ..commit("chore", Some("P/T1"))
    };
    assert_eq!(red_before_green(&input, &[chore, green]).len(), 1);
}

fn task_input(plan_status: &str) -> PassInput {
    PassInput {
        entities: vec![
            entity("P", "plan", &[("status", plan_status)]),
            entity("P/T1", "task", &[("type", "auto")]),
        ],
        ..Default::default()
    }
}

#[test]
fn w407_judges_complete_plans_only() {
    let named = [commit("feat", Some("P/T1"))];
    assert_eq!(task_commits(&task_input("complete"), &[]).len(), 1);
    // The tasks after a halt never ran.
    assert!(task_commits(&task_input("halted"), &[]).is_empty());
    assert!(task_commits(&task_input("executing"), &[]).is_empty());
    assert!(task_commits(&task_input("complete"), &named).is_empty());
    // A commit that names only the plan is not the task's.
    assert_eq!(
        task_commits(&task_input("complete"), &[commit("feat", None)]).len(),
        1
    );
}

fn deliverable(fields: &[(&str, &str)], checks: &[(&str, Option<&str>)]) -> PassInput {
    let mut d = entity("D", "deliverable", fields);
    d.values.insert(
        "checks".into(),
        serde_json::Value::Array(
            checks
                .iter()
                .map(|(r, s)| {
                    let mut check = serde_json::json!({ "kind": "unit", "ref": r });
                    if let Some(s) = s {
                        check["status"] = (*s).into();
                    }
                    check
                })
                .collect(),
        ),
    );
    PassInput {
        entities: vec![d],
        ..Default::default()
    }
}

#[test]
fn w408_judges_checks_that_have_a_status_and_rationales() {
    let judged = |fields: &[(&str, &str)], checks: &[(&str, Option<&str>)]| {
        deliverables(&deliverable(fields, checks))
            .into_iter()
            .map(|d| d.message)
            .collect::<Vec<_>>()
    };
    let auto = [("human_judgment", "false")];
    assert!(judged(&auto, &[("a", Some("pass"))]).is_empty());
    // No test fact: no status, no judgement.
    assert!(judged(&auto, &[("a", None)]).is_empty());
    assert_eq!(
        judged(&auto, &[("a", Some("pass")), ("b", Some("fail"))]).len(),
        1
    );
    assert!(judged(&auto, &[("b", Some("unknown"))])[0].contains("'b' is unknown"));
    assert!(judged(&auto, &[])[0].contains("no checks"));
    let human = [("human_judgment", "true")];
    assert!(judged(&human, &[])[0].contains("no rationale"));
    assert!(
        judged(
            &[
                ("human_judgment", "true"),
                ("rationale", "seen by a person")
            ],
            &[]
        )
        .is_empty()
    );
}
