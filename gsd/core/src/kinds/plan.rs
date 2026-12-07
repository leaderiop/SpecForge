//! `plan`, and the kinds scoped by it (`spec/plan.md`).
//!
//! Also ports gsd-core bin/lib modules: task-content-resolution.cjs.

use gsd_kit::dsl::*;

const PLAN_TYPE: &[&str] = &["execute", "tdd"];
const PLAN_STATUS: &[&str] = &[
    "draft",
    "checked",
    "ready",
    "executing",
    "complete",
    "halted",
    "blocked",
];
const COUPLING: &[Field] = &[rf("peer", "plan").r(), str("reason").r()];
const ESTIMATE: &[Field] = &[int("tokens"), int("tasks")];
/// The members of `plan.estimate_error`: the one list the derive pass measures and `progress-report` prints.
pub const ESTIMATE_ERROR: &[Field] = &[num("tasks")];

/// `NN-MM-PLAN.md`, named `03-02` and scoped by its phase; a quick plan has no phase and is named by its quick id.
pub const PLAN: Kind = Kind::new(
    "plan",
    "A plan: the work of one phase in tasks, with its must-haves (GSD NN-MM-PLAN.md)",
    &[
        rf("phase", "phase")
            .i()
            .doc("`phase:`; absent for a quick plan (gsd/W323 checks the name)"),
        en("type", PLAN_TYPE).r().doc("`type:`"),
        rfs("depends_on", "plan").doc("`depends_on:`"),
        paths("files_modified", Mode::Planned)
            .r()
            .doc("`files_modified:` (paths from the project root, checked once the plan is complete: E016)"),
        paths("files_deleted", Mode::WhileOpen)
            .doc("`files_deleted:` (checked while the plan is pending: E016; closed once it is complete)"),
        blocks("coupling_justified", COUPLING)
            .doc("`coupling_justified:`; exempts only non-file coupling"),
        rfs_any("gap_closure", &["verify_gap", "uat_gap"])
            .doc("`gap_closure: true` and `gap_ids:`; the gaps this plan closes"),
        rfs("requirements", "requirement")
            .doc("`requirements:` (non-empty: gsd/E302 is the one diagnostic of its absence)"),
        bool("wave0").doc("`wave: 0`: the plan builds the phase's wave-0 items"),
        str("agent_hint").doc("`agent_hint:`"),
        str("executor_runtime").doc("`executor_runtime:`; informational, read by no rule"),
        block("estimate", ESTIMATE).doc("`estimate:`"),
        str("objective").r().doc("`<objective>`"),
        str("purpose").doc("`Purpose:`"),
        str("output").doc("`Output:`"),
        paths("context_refs", Mode::Present).doc("`<context>` @-refs (paths that exist now: E016)"),
        strs("verification").doc("`<verification>`"),
        strs("success_criteria").doc("`<success_criteria>`"),
        str("slug").doc("a quick plan's slug: the one `quick-init` answered"),
        int("wave")
            .c()
            .doc("longest `depends_on` path plus the phase's base (phase-plan-index)"),
        int("strict_wave").c().doc(
            "the wave the plan runs in once plans of its phase that share a path are kept apart: the longest \
             `depends_on` path plus, for each pair sharing a path in `files_modified`, `files_deleted` or a task's \
             `files`, the earlier plan (by wave, then id as a person reads it: `01-2` before `01-10`) first; equals \
             `wave` unless a shared path pushes it (gsd/W526); absent where `wave` is",
        ),
        bool("autonomous")
            .c()
            .doc("false exactly when the plan has a checkpoint"),
        en("status", PLAN_STATUS)
            .c()
            .doc("derived from the plan-check verdict and the summary"),
        bool("quick").c().doc("no phase: a quick task"),
        bool("summarized")
            .c()
            .doc("true exactly when a summary names this plan"),
        strs("files_touched")
            .c()
            .doc("the sorted, distinct files of its recorded commits; absent without one"),
        int("estimate_slices").c().doc(
            "how many plans `estimate.tokens` makes under `workflow.smart_zone_tokens`, rounded up: over 1 is a \
             re-slice to recommend, never a block; absent without an estimate",
        ),
        block("estimate_error", ESTIMATE_ERROR).c().doc(
            "(actual - estimate) / estimate for a plan whose summary is complete, rounded to 4 decimal places: \
             `tasks` against the plan's task count, only when the estimate writes it above 0, absent never 0; \
             `tokens` is not measured, since the summary holds no `actuals.tokens`",
        ),
        context_record("context_pack")
            .o()
            .doc("the `gsd/executor` pack `start-plan` recorded (gsd/W524)"),
    ],
)
.scoped_by("phase")
.complete_when("status", &["complete"]);

const TASK_TYPE: &[&str] = &["auto", "tdd", "tracer"];
const RATING: &[&str] = &["reversible", "costly", "one_way"];
const REVERSIBILITY: &[Field] = &[
    en("rating", RATING).r(),
    str("why"),
    rf("settled_by", "decision"),
];
const VERIFY: &[Field] = &[str("automated").r(), str("fails_when")];
const TASK_STATUS: &[&str] = &["pending", "done"];

/// `<task type="auto|tdd|tracer">`, gsd-core's task types (a `checkpoint:*` task is a `checkpoint`), named `T1` within
/// its plan; the order is the name's number.
// `commits` is not a field of the task: it is the inverse of `commit.task` (`commit`, round r38).
pub const TASK: Kind = Kind::new(
    "task",
    "A task of a plan (GSD <task>)",
    &[
        rf("plan", "plan").r().i().doc("parent"),
        en("type", TASK_TYPE).r().doc("`type=`"),
        paths("files", Mode::Planned).doc(
            "`<files>` (paths, checked once the task is done: E016; required for `auto`, gsd/E303)",
        ),
        paths("read_first", Mode::Planned)
            .doc("`<read_first>` (paths, checked once the task is done: E016)"),
        str("precondition").doc("`<precondition>`"),
        block("reversibility", REVERSIBILITY)
            .doc("`<reversibility>`; `settled_by` names the decision that already settles a one-way door (gsd/W308)"),
        str("action").r().doc("`<action>`"),
        blocks("verify", VERIFY).doc(
            "`<verify><automated>` and its `<fails_when>`: one item per command (gsd/E303, gsd/E507)",
        ),
        str("verify_text")
            .doc("a bare `<verify>` body: not an `<automated>` command, so no probe reads it"),
        str("verify_human").doc("`<verify><human-check>`: harvested into UAT"),
        strs("acceptance").doc("`<acceptance_criteria>`"),
        str("done").r().doc("`<done>`"),
        strs("verify_paths")
            .c()
            .doc("the directory and the manifest each `automated` command runs in (a `cd`, or a tool's prefix option), read by gsd/E320; each distinct path is listed once, on the first task (by id) that names it, so the host reads it once"),
        en("status", TASK_STATUS)
            .c()
            .doc("done when its plan's summary lists it complete"),
    ],
)
.scoped_by("plan")
.complete_when("status", &["done"]);

const CHECKPOINT_KIND: &[&str] = &["human_verify", "decision", "human_action", "tdd_review"];
const GATE: &[&str] = &["blocking", "blocking_human", "advisory"];
const ANSWER: &[Field] = &[str("option"), str("text"), str("by"), ts("at")];

/// `<task type="checkpoint:*">`, named `C1` within its plan.
pub const CHECKPOINT: Kind = Kind::new(
    "checkpoint",
    "A checkpoint of a plan: a point where a human verifies, decides or acts (GSD <task type=\"checkpoint:*\">)",
    &[
        rf("plan", "plan").r().i().doc("parent"),
        rf("after", "task").doc("position in the task order"),
        en("kind", CHECKPOINT_KIND).r().doc("`type=`"),
        en("gate", GATE).doc("`gate=` (blocking when absent)"),
        str("what_built").doc("`<what-built>`: required for `human_verify` (gsd/E307)"),
        str("how_to_verify").doc("`<how-to-verify>`: required for `human_verify` (gsd/E307)"),
        str("decision").doc("`<decision>`: required for `decision` (gsd/E307)"),
        blocks("options", super::OPTION)
            .doc("`<options>`: required for `decision`; names unique within the checkpoint (gsd/E307)"),
        str("auto_select").doc("`auto_select=`: names one of `options` (gsd/E307)"),
        str("instructions").doc("`<instructions>`: required for `human_action` (gsd/E307)"),
        str("action").doc("`<action>`: required for `human_action` (gsd/E307)"),
        str("verification").doc("`<verification>`: required for `human_action` (gsd/E307)"),
        str("resume_signal").r().doc("`<resume-signal>`"),
        block("answer", ANSWER)
            .h()
            .doc("the human's reply, written by the command that resumes, with the host's clock"),
    ],
)
.scoped_by("plan");

const OUTCOME: &[&str] = &["addressed", "deferred"];

/// A row of the plan's Review Dispositions Ledger, named `DSP1`: append-only, every field immutable (GSD
/// `planner-reviews.md`; written by `/gsd-plan-review-convergence`).
pub const DISPOSITION: Kind = Kind::new(
    "disposition",
    "A review finding and what the plan did about it (GSD Review Dispositions Ledger)",
    &[
        rf("plan", "plan").r().i().doc("parent"),
        int("round").r().i().doc("the review round"),
        str("feedback").r().i().doc("the finding"),
        en("outcome", OUTCOME).r().i().doc("addressed or deferred"),
        str("reason").i().doc("why it was deferred"),
        rf("concern", "review_concern")
            .i()
            .doc("the review concern it rules on; the concern's status reads the highest round"),
    ],
)
.append_only()
.scoped_by("plan")
.never_inferred();

const ENV_VAR: &[Field] = &[str("name").r(), str("source")];
const DASHBOARD: &[Field] = &[str("task"), str("location"), str("details")];
const SETUP_DONE: &[Field] = &[ts("at"), str("by")];

/// `user_setup:` of a plan, named `US1`: what a human must do outside the code.
pub const USER_SETUP: Kind = Kind::new(
    "user_setup",
    "A setup step only a human can do: an account, an environment variable, a dashboard setting (GSD user_setup)",
    &[
        rf("plan", "plan").r().i().doc("parent"),
        str("service").r().doc("`service:`"),
        str("why").r().doc("`why:`"),
        blocks("env_vars", ENV_VAR).doc("`env_vars:`"),
        blocks("dashboard", DASHBOARD).doc("`dashboard_config:`"),
        strs("local_dev").doc("`local_dev:`"),
        block("done", SETUP_DONE)
            .h()
            .doc("written when the human confirms (`confirm_setup`)"),
    ],
)
.scoped_by("plan");
