//! A project that loads no software kind still states its rules (`invariant`)
//! and checks its formal kinds (ADR 0280). The kinds are declared by the
//! crate's fakes (`fakes::GOVERNANCE`, `fakes::FORMAL`, `fakes::DESIGN`).

use crate::fakes::{self, DESIGN, FORMAL, GOVERNANCE};
use specforge_common::Severity;
use specforge_project::testing::TestProject;

// The regulated-process example retired (ADR 0394 D1); its three files are kept
// here as they were at 231d88863 (two comments aside), checked on the fakes.
const RULES: &str = r#"// The rules no batch may break, and the limits the quality lab works to.

invariant no_release_without_certification "No release without QP certification" {
  guarantee  "A batch reaches the market only after a Qualified Person has certified it."
  risk       critical
  expression expr {
    uncertified_batches_released < 1
  }
}

invariant no_release_with_open_deviation "No release with an open deviation" {
  guarantee  "A batch with an open deviation stays in quarantine until the deviation is closed."
  risk       critical
  expression expr {
    open_deviations_at_release < 1
  }
}

invariant within_registered_specification "Released batches meet the registered specification" {
  guarantee   "Every released batch has an assay result inside the limit registered with the authority."
  risk        critical
  description "Follows from the tighter internal release limit below."
  expression  expr {
    assay_purity >= 95.0
  }
}

constraint internal_release_limit "Internal release limit" {
  category    quality
  priority    critical
  description "The lab releases only batches above an internal limit set tighter than the registered one."
  metric      expr {
    assay_purity >= 98.0
  }
  protects    [within_registered_specification]
}

constraint deviation_gate "Deviations closed before certification" {
  category    quality
  priority    critical
  description "Certification is refused while any deviation on the batch is open."
  metric      expr {
    open_deviations_at_release <= 0
  }
  protects    [no_release_with_open_deviation]
}

constraint certification_gate "Certification before shipment" {
  category    quality
  priority    critical
  description "The warehouse ships only batches whose record carries a QP certification."
  metric      expr {
    uncertified_batches_released <= 0
  }
  protects    [no_release_without_certification]
}

property certified_before_shipped "Certification always precedes shipment" {
  property_type safety
  description   "Across the whole lifecycle, no path ships a batch that was not certified first."
  expression    "batch_released never happens before batch_certified for the same batch"
  scope         "batch lifecycle"
}

property every_batch_decided "Every batch is eventually decided" {
  property_type liveness
  description   "No batch waits in quarantine forever: it is released or rejected."
  expression    "every batch in quarantine eventually reaches released or rejected"
  scope         "batch lifecycle"
}
"#;
const LIFECYCLE: &str = r#"// The batch lifecycle as a state machine (the formal kinds).

process batch_lifecycle "Batch lifecycle" {
  description   "The states a batch moves through from manufacture to market or destruction."
  alphabet      ["batch_record_reviewed", "batch_certified", "batch_rejected", "batch_released"]
  states        ["quarantine", "reviewed", "certified", "released", "rejected"]
  initial_state "quarantine"
  composition   "parallel"
  sub_processes [deviation_handling]
}

process deviation_handling "Deviation handling" {
  description   "Each deviation on a batch runs alongside the batch lifecycle until it is closed."
  alphabet      ["deviation_closed"]
  states        ["open", "closed"]
  initial_state "open"
}

protocol qa_qp_handover "QA to QP handover" {
  description   "QA hands a reviewed batch to the QP, who answers with a certification or a rejection."
  alphabet      ["batch_record_reviewed", "batch_certified", "batch_rejected"]
  states        ["waiting_for_qa", "with_qp", "decided"]
  initial_state "waiting_for_qa"
  transitions   [
    "waiting_for_qa -> batch_record_reviewed -> with_qp",
    "with_qp -> batch_certified -> decided",
    "with_qp -> batch_rejected -> decided",
  ]
}
"#;
const PROCEDURE: &str = r#"// The steps of the procedure, and the records each one leaves behind.
//
// The kinds come from a software design extension, but nothing here is code:
// a `behavior` is a step with a contract, an `event` is a record the step
// produces.

use "lifecycle"
use "rules"

behavior review_batch_record "Review the batch record" {
  category   command
  invariants [no_release_with_open_deviation]
  contract   """
    Quality Assurance MUST review the executed batch record against the
    master record, check every in-process result, and list every
    deviation found. The review MUST be signed and dated by the reviewer.
  """
  requires {
    record_complete "the executed batch record has every page and signature"
  }
  ensures {
    deviations_listed "every deviation found is logged against the batch"
    review_signed     "the review is signed and dated by one named reviewer"
  }
  produces   [batch_record_reviewed]
}

behavior close_deviation "Investigate and close a deviation" {
  category   command
  invariants [no_release_with_open_deviation]
  contract   """
    Each deviation MUST have a root cause, an impact assessment on the
    batch and, where needed, a corrective action, before QA closes it.
  """
  requires {
    deviation_logged "the deviation is recorded against the batch"
  }
  ensures {
    impact_assessed "the impact on product quality is documented"
  }
  produces   [deviation_closed]
}

behavior certify_batch "QP certifies the batch" {
  category   command
  invariants [no_release_with_open_deviation, within_registered_specification]
  satisfies  [certified_before_shipped]
  contract   """
    The Qualified Person MUST certify a batch only when the batch record
    review is signed, every deviation is closed and every release test
    is inside the internal limit. Otherwise the QP MUST reject it.
  """
  requires {
    record_reviewed   "the batch record review is signed"
    deviations_closed "no deviation on the batch is open"
    tests_in_limit    "every release test result is inside the internal limit"
  }
  ensures {
    certification_recorded "the certification is signed, dated and attributable to one QP"
  }
  consumes   [batch_record_reviewed, deviation_closed]
  produces   [batch_certified]
}

behavior reject_batch "QP rejects the batch" {
  category  command
  satisfies [every_batch_decided]
  contract  """
    When a batch cannot be certified, the QP MUST reject it with a
    written reason, and the batch MUST stay segregated until destroyed.
  """
  produces  [batch_rejected]
}

behavior ship_batch "Release the batch to market" {
  category   command
  invariants [no_release_without_certification]
  satisfies  [certified_before_shipped, every_batch_decided]
  contract   """
    The warehouse MUST move a batch from quarantine to saleable stock
    only after reading a QP certification on its record.
  """
  consumes   [batch_certified]
  produces   [batch_released]
}

event batch_record_reviewed "Batch record reviewed" {
  category        record
  participates_in [batch_lifecycle]
  sync {
    timeout "5 working days after manufacture"
  }
}

event deviation_closed "Deviation closed" {
  category        record
  participates_in [deviation_handling]
  sync {
    timeout "30 days after the deviation is logged"
  }
}

event batch_certified "Batch certified" {
  category         record
  participates_in  [batch_lifecycle]
  follows_protocol [qa_qp_handover]
  sync {
    timeout "2 working days after the review"
  }
}

event batch_rejected "Batch rejected" {
  category        record
  participates_in [batch_lifecycle]
  sync {
    timeout "2 working days after the review"
  }
}

event batch_released "Batch released" {
  category        record
  participates_in [batch_lifecycle]
  sync {
    timeout "1 working day after certification"
  }
}
"#;

/// The `(code, message)` of every diagnostic, sorted.
fn reported(project: TestProject) -> Vec<(String, String)> {
    let compiled = project.compile();
    let mut pairs: Vec<(String, String)> = compiled
        .diagnostics()
        .iter()
        .map(|d| (d.code.clone(), d.message.clone()))
        .collect();
    pairs.sort();
    pairs
}

#[specforge_test_macros::test(requirement = "FEATURE-044")]
fn governance_alone_declares_invariant() {
    let pairs = reported(
        TestProject::new()
            .enabling(&[GOVERNANCE])
            .serving(fakes::runtime(&[GOVERNANCE]))
            .file(
                "main.spec",
                concat!(
                    "invariant launch_needs_legal \"No launch without legal sign-off\" {\n",
                    "  guarantee \"A campaign goes live only after legal has signed it off.\"\n",
                    "  risk high\n}\n",
                    "invariant orphan_rule \"A rule nothing names\" {\n  guarantee \"g\"\n}\n",
                    "constraint legal_review \"Legal review\" {\n",
                    "  description \"Legal reviews every campaign.\"\n",
                    "  protects [launch_needs_legal]\n}\n",
                ),
            ),
    );
    assert!(pairs.iter().all(|(code, _)| code != "E024"), "{pairs:?}");
    // The governance fake's unreferenced-invariant rule, reported qualified.
    let w003: Vec<&str> = pairs
        .iter()
        .filter(|(code, _)| code == "test.governance/W003")
        .map(|(_, message)| message.as_str())
        .collect();
    assert_eq!(w003.len(), 1, "{pairs:?}");
    assert!(w003[0].contains("'orphan_rule'"), "{w003:?}");
}

#[specforge_test_macros::test(requirement = "FEATURE-037")]
#[specforge_test_macros::test(requirement = "FEATURE-044")]
fn rules_and_lifecycles_check_without_software() {
    let pairs = reported(
        TestProject::new()
            .enabling(&[GOVERNANCE, FORMAL])
            .serving(fakes::runtime(&[GOVERNANCE, FORMAL]))
            .file("rules.spec", RULES)
            .file("lifecycle.spec", LIFECYCLE),
    );
    // What is left: a root process no event joins, the formal fake's W134.
    // Its rules through the design kinds' edges are not built without them.
    let codes: Vec<&str> = pairs.iter().map(|(code, _)| code.as_str()).collect();
    assert_eq!(codes, ["test.formal/W134"], "{pairs:?}");
    assert!(pairs[0].1.contains("'batch_lifecycle'"), "{pairs:?}");
}

#[specforge_test_macros::test(requirement = "FEATURE-044")]
fn a_software_project_with_governance_keeps_its_rules() {
    let compiled = TestProject::new()
        .enabling(&[DESIGN, GOVERNANCE, FORMAL])
        .serving(fakes::runtime(&[DESIGN, GOVERNANCE, FORMAL]))
        .file("rules.spec", RULES)
        .file("lifecycle.spec", LIFECYCLE)
        .file("procedure.spec", PROCEDURE)
        .compile();
    let diagnostics = compiled.diagnostics();
    assert!(
        diagnostics
            .iter()
            .all(|d| !matches!(d.severity, Severity::Error | Severity::Warning)),
        "{diagnostics:?}"
    );
}
