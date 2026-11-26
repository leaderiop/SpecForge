use serde_json::json;
use specforge_extension_sdk::prelude::FieldType;
use specforge_ops::read::coverage::{CoverageQuery, CoverageRow, coverage};
use specforge_project::coverage::Status;
use specforge_test::prelude::*;

use crate::view_support::{Assembled, Viewed, answered, registries, registries_with, row};

/// login (a passing test), logout (no test), a union, an abstract
/// behavior, a governance constraint that declares nothing and one that
/// declares an obligation, and a feature (not testable).
fn project() -> Assembled {
    let build = registries_with(&["behavior", "type"], &["constraint"], |c| {
        c.kind("feature", |k| {
            k.keyword("feature");
        });
        c.enhance("behavior", |e| {
            e.field("abstract", |f| {
                f.field_type(FieldType::Bool).exempts_obligations();
            });
        });
    });
    let project = Assembled::over(build).source(
        r#"
behavior login "Login" {
  verify unit "logs in"
}

behavior logout "Logout" {
  verify unit "logs out"
}

behavior base "Base" {
  abstract true
}

type Status = active | inactive

constraint latency "Latency" {
}

constraint uptime "Uptime" {
  verify unit "stays up"
}

feature signin "Sign in" {
  verify unit "a feature's statement"
}
"#,
    );
    project.record_passing(&[("login", "logs in"), ("signin", "a feature's statement")]);
    project
}

fn ids(rows: &[CoverageRow]) -> Vec<&str> {
    rows.iter().map(|r| r.entity_id.as_str()).collect()
}

#[specforge_test(requirement = "FEATURE-025")]
#[specforge_test(requirement = "FEATURE-064")]
fn the_view_lists_what_counts_toward_coverage() {
    let project = project();
    let outcome = answered(coverage(&project.view(), &CoverageQuery::default()));
    // The union, the abstract behavior and the constraint that declares
    // nothing owe nothing; the feature's kind is not testable.
    assert_eq!(ids(&outcome.rows), ["login", "logout", "uptime"]);
    assert!(outcome.rows.iter().all(|r| r.status.counts()));

    // Narrowed by kind and by status.
    let behaviors = CoverageQuery {
        kind: Some("behavior"),
        ..Default::default()
    };
    let rows = answered(coverage(&project.view(), &behaviors)).rows;
    assert_eq!(ids(&rows), ["login", "logout"]);
    let uncovered = CoverageQuery {
        status: Some(Status::Uncovered),
        ..Default::default()
    };
    let rows = answered(coverage(&project.view(), &uncovered)).rows;
    // login's passing test proves nothing on the host (ADR 0394 D5).
    assert_eq!(ids(&rows), ["login", "logout", "uptime"]);
}

#[specforge_test(requirement = "FEATURE-025")]
#[specforge_test(requirement = "FEATURE-064")]
#[specforge_test(requirement = "FEATURE-130")]
fn coverage_rows_and_stats_read_one_standing() {
    let project = project();
    let view = project.view();
    let outcome = answered(coverage(&view, &CoverageQuery::default()));
    let entities = view.entities();
    // Every listed row is its entity's standing, and only those that count
    // are listed.
    for row in &outcome.rows {
        let standing = entities.standing(&row.entity_id).unwrap();
        assert_eq!(row.status, standing.status(), "{}", row.entity_id);
        assert_eq!(row.obligations, standing.declared, "{}", row.entity_id);
        assert!(standing.counts(), "{}", row.entity_id);
    }
    let counted = entities.iter().filter(|(_, s)| s.counts()).count();
    assert_eq!(outcome.rows.len(), counted);
    // A row named by id is its standing too, counted or not.
    for (record, standing) in entities.iter() {
        let row = row(&view, &record.id);
        assert_eq!(row.status, standing.status());
    }
    // Stats count the same entities.
    let stats = specforge_ops::read::stats::stats(&view);
    assert_eq!(stats.testable_count, counted);
}

#[specforge_test(requirement = "FEATURE-025")]
#[specforge_test(requirement = "FEATURE-064")]
fn an_exempt_entity_is_reachable_by_id() {
    let project = project();
    for exempt in ["Status", "base", "latency"] {
        let query = CoverageQuery {
            entity_id: Some(exempt),
            ..Default::default()
        };
        let rows = answered(coverage(&project.view(), &query)).rows;
        assert_eq!(ids(&rows), [exempt]);
        assert_eq!(rows[0].status, Status::Exempt, "{exempt}");
        assert_eq!(row(&project.view(), exempt), rows[0]);
    }
    // Not testable: reachable, and its status says so.
    let signin = row(&project.view(), "signin");
    assert_eq!(signin.status, Status::NotTestable);
}

#[specforge_test(requirement = "FEATURE-025")]
#[specforge_test(requirement = "FEATURE-064")]
#[specforge_test(requirement = "FEATURE-130")]
fn a_coverage_row_is_one_document() {
    let project = project();
    let view = project.view();

    let login = serde_json::to_value(row(&view, "login").document()).unwrap();
    assert_eq!(
        login,
        serde_json::json!({
            "entity_id": "login",
            "kind": "behavior",
            "status": "uncovered",
            "declared": true,
            "obligations": 1,
        })
    );

    let base = serde_json::to_value(row(&view, "base").document()).unwrap();
    assert_eq!(base["status"], "exempt");
    assert_eq!(base["declared"], false);
    assert_eq!(base["obligations"], 0);
    assert_eq!(base.as_object().unwrap().len(), 5);
}

/// `two`, a behavior of obligations "a" and "b", with `tests` (verify text, status) recorded for it.
fn two_with(tests: &[(&str, &str)]) -> Assembled {
    let project = Assembled::over(registries(&["behavior"], &[]))
        .source("behavior two \"Two\" {\n  verify unit \"a\"\n  verify unit \"b\"\n}\n");
    let tests: Vec<serde_json::Value> = tests
        .iter()
        .map(|(verify, status)| json!({"name": verify, "verify": verify, "status": status}))
        .collect();
    project.write(
        "specforge-report.json",
        json!({"runner": "fixture", "results": {"two": {"tests": tests}}}).to_string(),
    );
    project
}

/// `two`'s row as every surface writes it.
fn two(project: &Assembled) -> serde_json::Value {
    serde_json::to_value(row(&project.view(), "two").document()).unwrap()
}

#[specforge_test(requirement = "FEATURE-025")]
#[specforge_test(requirement = "FEATURE-064")]
fn a_recorded_report_changes_no_row() {
    // The host proves nothing from recorded tests (ADR 0394 D5): passing,
    // partial or failing, the row is its standing's.
    for tests in [
        &[("a", "passed"), ("b", "passed")][..],
        &[("a", "passed")],
        &[("a", "failed")],
    ] {
        let row = two(&two_with(tests));
        assert_eq!(
            (&row["status"], &row["obligations"]),
            (&json!("uncovered"), &json!(2)),
            "{tests:?}"
        );
    }
}
