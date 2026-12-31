//! The commands of `@gsd/core` (K5): the writing commands the workflows call. r40 builds `record_verdict`; r41
//! builds the others, each file the commands of one family (D-r41-2).

mod automated_guard;
mod branch_check;
mod complexity;
mod digest;
mod execute;
mod gate;
mod help;
mod learning;
mod milestone;
mod milestone_branches;
mod phase;
mod probe_rows;
mod quick;
mod re_verify;
mod refactor;
mod reference;
pub(crate) mod reports;
mod review;
pub(crate) mod review_cap;
pub mod smart_entry;
mod state;
pub(crate) mod support;
mod thread_plan;
pub(crate) use support::{id_order, natural};
mod edge_probe;
mod plan_coverage;
mod surface;
mod user_story;
mod verdict;
mod verification_debt;
mod verify;
mod version;
mod waive_trailer;
mod windows;
mod workstreams;

use specforge_extension_sdk::prelude::*;

/// The harness fields and the one thing that writes each: `(kind, field, writer)`. A writer is a writing command, or
/// the collector `gsd-git` for a commit's fields but its `waiver`, which `waive_trailer` writes (a person's, never the
/// collector's), and for a milestone's `tag` (ADR 0390 D6). `tests/writer_roster.rs` pins the table against the `H`
/// fields the kinds declare. `record_window` is the writer of a window's `recorded_at`; `propose_refactor` also stamps
/// it on the deviation window it creates under `refactor.trigger_strict`.
pub const WRITERS: &[(&str, &str, &str)] = &[
    ("milestone", "completion", "close_milestone"),
    ("milestone", "tag", "gsd-git"),
    ("checkpoint", "answer", "answer_checkpoint"),
    ("user_setup", "done", "confirm_setup"),
    ("plan_start", "at", "start_plan"),
    ("plan_start", "head", "start_plan"),
    ("summary", "started", "complete_plan"),
    ("summary", "completed", "complete_plan"),
    ("pause", "at", "pause"),
    ("pause", "by", "pause"),
    ("blocker", "raised", "raise_blocker"),
    ("lesson", "graduated", "graduate_lessons"),
    ("quick_batch", "base", "start_batch"),
    ("quick_batch", "created", "start_batch"),
    ("blocker", "gate", "raise_blocker"),
    ("uat_test", "result", "set_uat_result"),
    ("uat_test", "source", "set_uat_result"),
    ("uat_session", "follow_ups", "set_uat_result"),
    ("validation", "approval", "approve_validation"),
    ("broken_window", "waiver", "waive_window"),
    ("broken_window", "fixed_at", "fix_window"),
    ("broken_window", "recorded_at", "record_window"),
    ("refactor_proposal", "score", "propose_refactor"),
    ("refactor_proposal", "baseline", "propose_refactor"),
    ("refactor_proposal", "delta", "propose_refactor"),
    ("refactor_proposal", "reasons", "propose_refactor"),
    ("refactor_proposal", "candidates", "propose_refactor"),
    ("refactor_proposal", "disposition", "dispose_refactor"),
    ("review", "reviewed_at", "record_review"),
    ("revision_conflict", "raised", "record_conflict"),
    ("revision_conflict", "resolved", "resolve_conflict"),
    ("commit", "hash", "gsd-git"),
    ("commit", "task", "gsd-git"),
    ("commit", "plan", "gsd-git"),
    ("commit", "linked_by", "gsd-git"),
    ("commit", "type", "gsd-git"),
    ("commit", "subject", "gsd-git"),
    ("commit", "at", "gsd-git"),
    ("commit", "files", "gsd-git"),
    ("commit", "created", "gsd-git"),
    ("commit", "insertions", "gsd-git"),
    ("commit", "deletions", "gsd-git"),
    ("commit", "descends_from", "gsd-git"),
    ("commit", "items_changed", "gsd-git"),
    ("commit", "waiver", "waive_trailer"),
];

pub fn declare(c: &mut ContributionsBuilder) {
    verdict::declare(c);
    digest::declare(c);
    execute::declare(c);
    verify::declare(c);
    state::declare(c);
    windows::declare(c);
    waive_trailer::declare(c);
    refactor::declare(c);
    milestone::declare(c);
    phase::declare(c);
    workstreams::declare(c);
    help::declare(c);
    reports::declare(c);
    reference::declare(c);
    review::declare(c);
    review_cap::declare(c);
    user_story::declare(c);
    edge_probe::declare(c);
    probe_rows::declare(c);
    plan_coverage::declare(c);
    verification_debt::declare(c);
    re_verify::declare(c);
    thread_plan::declare(c);
    gate::declare(c);
    automated_guard::declare(c);
    branch_check::declare(c);
    milestone_branches::declare(c);
    smart_entry::declare(c);
    quick::declare(c);
    learning::declare(c);
    surface::declare(c);
    version::declare(c);
}
