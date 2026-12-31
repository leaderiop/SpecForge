//! Projects for the read operations' tests: `Assembled` ones (a graph parsed
//! from source, registries declaring what made-up extensions declare, and a
//! root directory to record a test report in), viewed through `Viewed`.

use std::path::Path;
use std::sync::Arc;

use specforge_common::{ConfigRead, Diagnostic};
use specforge_extension_sdk::PeerDependency;
use specforge_extension_sdk::prelude::*;
use specforge_graph::Graph;
use specforge_ops::read::plan::{PlanGapKind, PlanOutcome};
use specforge_ops::read::stats::Stats;
use specforge_ops::read::trace::{Follow, Target, Trace, TraceChain, TraceOutcome, Traces, trace};
pub use specforge_ops::testing::Viewed;
pub use specforge_project::testing::Assembled;
use specforge_project::{ExtensionLoad, Loaded};
use specforge_protocol_types::ExtensionDeclaration;
use specforge_registry::{RegistryBuild, build_registries};
use specforge_wasm::testing::InProcessRuntime;

/// A project of five kinds of connectedness: `hub` is referenced
/// by `linked`; `lonely` and `alone` reference nothing and nothing references
/// them; `dangling`'s only reference does not resolve; `selfish` references
/// only itself.
pub const R1_SOURCE: &str = "\
feature hub \"Hub\" {
}

behavior linked \"Linked\" {
  features [hub]
  verify unit \"linked works\"
}

behavior lonely \"Lonely\" {
  verify unit \"lonely works\"
}

behavior dangling \"Dangling\" {
  needs [nowhere]
  verify unit \"dangling works\"
}

feature selfish \"Selfish\" {
  depends_on [selfish]
}

feature alone \"Alone\" {
}
";

/// `kind` declaring each of `fields` as a reference list (into `target` when given): the lists a fixture writes
/// to draw an edge, since a field its kind does not declare links nothing (ADR 0093).
pub fn lists(
    kind: &'static str,
    fields: &'static [&'static str],
    target: Option<&'static str>,
) -> impl FnOnce(&mut ContributionsBuilder) {
    move |c| {
        c.enhance(kind, |e| {
            for field in fields {
                e.field(field, |f| {
                    f.field_type(FieldType::ReferenceList);
                    if let Some(target) = target {
                        f.target_kind(target);
                    }
                });
            }
        });
    }
}

/// Registries whose `obligated` kinds are testable and must declare
/// obligations (the `@t/obligations` rule targets each), and whose `free`
/// kinds are testable with no such rule.
pub fn registries(obligated: &[&str], free: &[&str]) -> RegistryBuild {
    registries_with(obligated, free, |_| {})
}

/// [`registries`], with `extra` adding more to `@t/soft`, the extension
/// that declares the kinds.
pub fn registries_with(
    obligated: &[&str],
    free: &[&str],
    extra: impl FnOnce(&mut ContributionsBuilder),
) -> RegistryBuild {
    let mut soft = ContributionsBuilder::new(ExtensionMeta::new("@t/soft", "1.0.0"));
    for name in obligated.iter().chain(free) {
        soft.kind(name, |k| {
            k.keyword(name).testable(true).supports_verify(true);
        });
    }
    extra(&mut soft);
    let rules = obligation_rules("@t/soft", obligated);
    let build = build_registries(vec![soft.declaration(), rules.declaration()]);
    assert!(
        build.diagnostics().next().is_none(),
        "{:?}",
        build.diagnostics().collect::<Vec<_>>()
    );
    build
}

/// `@t/obligations` 1.0.0, peer of `peer` (the extension declaring the
/// kinds; it declares none itself): the obligation rule `W904`, an entity
/// of each `obligated` kind that declares no `verify` statement is
/// reported.
pub fn obligation_rules(peer: &'static str, obligated: &[&str]) -> ContributionsBuilder {
    let mut rules = ContributionsBuilder::new(ExtensionMeta::new("@t/obligations", "1.0.0"));
    rules.meta.peer_dependencies = vec![PeerDependency {
        name: peer.into(),
        version: "^1".into(),
        optional: false,
    }];
    rules.code("W904", |d| {
        d.title("No verify")
            .explanation("A testable entity declares no verify obligations.");
    });
    for name in obligated {
        rules.rule("W904", |r| {
            r.severity(ValidationSeverity::Warning)
                .message_template("{kind} '{id}' is testable but declares no verify obligations")
                .check(CheckKind::NoVerifyStatements)
                .target_kind(name)
                .field("verify");
        });
    }
    rules
}

/// `config` read as the `specforge.json` at `root` (not written to disk).
pub fn config_read(root: &Path, config: serde_json::Value) -> ConfigRead {
    specforge_common::parse_project_config(&root.join("specforge.json"), &config.to_string())
}

/// What a load in an in-process runtime serving nothing gave:
/// `declarations`, nothing enabled.
pub fn loaded(declarations: Vec<ExtensionDeclaration>) -> ExtensionLoad {
    ExtensionLoad::In {
        runtime: Arc::new(InProcessRuntime::new()),
        loaded: Loaded {
            enabled: Vec::new(),
            declarations,
        },
    }
}

/// The stats of `graph`, whose `testable` kinds are testable and must
/// declare obligations, with no recorded report, reporting `diagnostics`.
pub fn stats_of(graph: &Graph, testable: &[&str], diagnostics: &[Diagnostic]) -> Stats {
    let project = Assembled::over(registries(testable, &[])).graph(graph.clone());
    specforge_ops::read::stats::stats(&project.view().reporting(diagnostics))
}

/// `plan` checked against `graph`, whose `testable` kinds are testable and
/// must declare obligations.
pub fn plan_check(graph: &Graph, testable: &[&str], plan: &serde_json::Value) -> PlanOutcome {
    let project = Assembled::over(registries(testable, &[])).graph(graph.clone());
    specforge_ops::read::plan::check(
        &project.view(),
        &specforge_ops::read::plan::AgentPlan::read(plan).expect("an AgentPlan"),
    )
}

/// The contexts of `outcome`'s gaps of `kind`, in order.
pub fn gap_texts(outcome: &PlanOutcome, kind: PlanGapKind) -> Vec<&str> {
    outcome
        .gaps
        .iter()
        .filter(|gap| gap.kind == kind)
        .map(|gap| gap.context.as_str())
        .collect()
}

/// The chain of `entity_id` in `graph`, its expected edges from
/// `registries`; `None` when the graph lacks it.
pub fn chain_in(graph: &Graph, registries: RegistryBuild, entity_id: &str) -> Option<TraceChain> {
    let project = Assembled::over(registries).graph(graph.clone());
    specforge_ops::read::trace::chain(&project.view(), entity_id)
        .ok()
        .map(|document| plain(document).trace)
}

/// The chain of `entity_id` in `graph`, with no extension: nothing is
/// expected, so nothing is missing.
pub fn chain(graph: &Graph, entity_id: &str) -> TraceChain {
    chain_in(graph, RegistryBuild::default(), entity_id).unwrap()
}

/// Every entity's trace in `graph`, with `registries`, as the trace
/// operation returns them following the reach: the document.
pub fn every_chain(graph: &Graph, registries: RegistryBuild) -> Traces {
    let project = Assembled::over(registries).graph(graph.clone());
    match plain(trace(&project.view(), Target::Every, Follow::Reach).unwrap()) {
        TraceOutcome::Every(traces) => traces,
        TraceOutcome::One(_) => unreachable!("every entity is traced"),
    }
}

/// [`every_chain`]'s chains: the reach traces every entity as a chain.
pub fn every_chain_list(graph: &Graph, registries: RegistryBuild) -> Vec<TraceChain> {
    every_chain(graph, registries)
        .traces
        .into_iter()
        .map(|trace| match trace {
            Trace::Chain(chain) => chain,
            Trace::Route(_) => unreachable!("the reach follows no route"),
        })
        .collect()
}

/// A noticed read's value, its notices let go: for a test of the value.
pub fn plain<T>(read: specforge_ops::Noticed<T>) -> T {
    read.into_value_and_notices().0
}

/// A read that answered: its value.
pub fn ok<T, F: std::fmt::Debug>(read: Result<T, specforge_ops::Refusal<F>>) -> T {
    read.expect("the read answers")
}

/// The coverage view's one row for `entity_id`, counted or not.
pub fn row(
    view: &specforge_ops::view::ProjectView<'_>,
    entity_id: &str,
) -> specforge_ops::read::coverage::CoverageRow {
    let query = specforge_ops::read::coverage::CoverageQuery {
        entity_id: Some(entity_id),
        ..Default::default()
    };
    answered(specforge_ops::read::coverage::coverage(view, &query))
        .rows
        .into_iter()
        .next()
        .expect("the coverage view has a row for the entity")
}

/// A read that answered: its value, its notices dropped.
pub fn answered<T, F: std::fmt::Debug>(
    read: Result<specforge_ops::Noticed<T>, specforge_ops::Refusal<F>>,
) -> T {
    plain(ok(read))
}

/// The document `specforge.schema` answers for `request` over `view`.
pub fn schema_json(
    view: &specforge_ops::view::ProjectView<'_>,
    request: &specforge_ops::read::schema::SchemaRequest<'_>,
) -> serde_json::Value {
    let outcome = plain(specforge_ops::read::schema::schema(view, request).unwrap());
    serde_json::to_value(outcome).expect("a schema serializes")
}
