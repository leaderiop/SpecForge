# Plans and tasks

**Status: built: the nine kinds below, with their non-judged rules in [rules.md](rules.md); the plan checker's four judged rules (gsd/W311, W313, W315, W316) are built and owed while the plan is open, and a judgment-tier prohibition owes the verifier gsd/W525 once the plan is complete; the review ledger waits for a later round; `gap_closure` is built. `commits` is read back from `commit`; the derive pass computes `status` there, `draft` and `checked` from the plan-check verdicts. The plan flow is SpecForge's own, beyond gsd-core (ADR 0378): the computed `strict_wave` and gsd/W526 keep plans that share a path apart, `plan_phase` threads a phase's plans through `trace --plan` before the checker, and `estimate_error` measures a completed plan's estimate.**

```
 phase ─1──*─ plan ─1──*─ task
   ├──*─ review ─1──*─ review_concern   (a cross-AI review round)
   ├──*─ revision_conflict              (a conflict a replan reported)
                │   ├──*─ checkpoint         (options are a block of it)
                │   ├──*─ truth          ┐
                │   ├──*─ artifact       │ must_haves
                │   ├──*─ key_link       │
                │   ├──*─ prohibition    ┘
                │   ├──*─ disposition    (review ledger, append-only)
                │   └──*─ user_setup
                ├── depends_on →* plan   (a DAG; waves are computed from it)
                └── requirements →* requirement
```

File: `plans/<NN-MM>.spec` in the phase folder: the plan, its tasks, checkpoints and must-haves, its plan-check
verdicts, and later its summary
([execute.md](execute.md)). A quick task (`/gsd-quick`) is a plan with no phase, named by its quick id, which `specforge gsd quick-init` answers from the host's nonce (ADR 0341), free in the graph; the fence that reads that answer writes the plan with `specforge new`, so its slug never crosses a fence; the prompt then fills it, and opens and completes it with `start-plan` and `complete-plan`. Its `--discuss` and `--research` write a `context` (with its decisions) and a `research` that name it in `plan` ([discuss.md](discuss.md); one of each, gsd/E206).

## plan

GSD: `NN-MM-PLAN.md` frontmatter and body. Name `03-02`, scoped by its phase (a quick plan: its quick id, no phase).

| Field | Type | Flags | GSD |
|---|---|---|---|
| phase | → phase | I | `phase:`; absent for a quick plan, which is in the project scope and named by its quick id (not `R`: a quick plan has none, so a forgotten `phase` is gsd/W323, the name check) |
| type | enum{execute, tdd} | R | `type:` |
| depends_on | →* plan | | `depends_on:` |
| files_modified | paths<planned> | R | `files_modified:`: paths from the project root, checked once the plan is complete (E016, ADR 0350): a plan names files it will create, so the check waits for it |
| files_deleted | paths<open> | | `files_deleted:`: checked while the plan is pending (the file is still there to delete), closed once it is complete |
| coupling_justified | {peer → plan R, reason str R} | | `coupling_justified:`; exempts only non-file coupling (D3b, gsd/I321), never file overlap (gsd/W305) |
| requirements | →* requirement | | `requirements:` (non-empty for a plan of a phase, not `R`, so gsd/E302 is the one diagnostic of its absence; a quick plan names none) |
| wave0 | bool | | `wave: 0`: the plan builds the phase's Nyquist wave-0 items (test stubs, fixtures, framework install) |
| gap_closure | →* verify_gap \| uat_gap | | `gap_closure: true` and `gap_ids:` (a reference union, ADR 0285 D5) |
| agent_hint | str | | `agent_hint:` |
| executor_runtime | str | | `executor_runtime:`: informational, read by no rule. gsd-core refuses it on a plan with a checkpoint task, `autonomous: false` or `agent_hint`, and refuses a value that is not a runtime id; here it is a plain string (`[executor-runtime-informational]`) |
| estimate | {tokens int, tasks int} | | `estimate:`: the tokens and the tasks the planner expects the plan to take |
| objective | str | R | `<objective>` |
| purpose, output | str | | `Purpose:` / `Output:` |
| context_refs | paths<present> | | `<context>` @-refs: paths that exist now, checked on every value (E016) |
| verification | strs | | `<verification>` |
| success_criteria | strs | | `<success_criteria>` |
| slug | str | | a quick plan's slug: the one `quick-init` answered, written once by the quick tail (`specforge new plan … --slug`); `/gsd-quick status` and `resume` find the plan by it. A plan is no place to compute it: a pass does not see its title |
| wave | int | C | `wave:`: longest `depends_on` path + base (0 if the phase has a `wave0` plan, else 1); file overlap never moves it (see gsd/W305); `strict_wave` does. Exactly GSD's executed wave (phase-plan-index); GSD's authored `wave:` is only a hint. |
| strict_wave | int | C | the wave the plan runs in once plans of its phase that share a path are kept apart (ADR 0378 D1): the longest-path level over the phase's `depends_on` edges plus an implied edge from the earlier plan (by `wave`, then id as a person reads it: `01-2` before `01-10`) to the later one for every pair sharing a path in `files_modified`, `files_deleted` or a task's `files`, with the same base as `wave`. It equals `wave` unless a shared path pushes the plan (gsd/W526); a plan of a later wave is pushed only behind an earlier plan that is itself pushed. Absent where `wave` is (a cycle, a quick plan) |
| autonomous | bool | C | `autonomous:`: false exactly when the plan has a checkpoint |
| status | enum{draft, checked, ready, executing, complete, halted, blocked} | C | checked: all four plan-check verdicts (gsd/W311, W313, W315, W316) are fresh and passing; draft: any of them is missing, stale, unrecorded or failing (with `workflow.plan_check` off the four rules are gated, a plan has no judgement and is `ready`, never `draft` or `checked`); complete / halted: from its summary (case-folded); blocked: a `depends_on` chain inside its phase reaches a halted plan, or a cycle contains it (GSD fails closed; Kahn's algorithm, `plan-dependency-graph.cts`); executing: a recorded commit names it and it has no summary. A summary and blocking win over a commit, and execution wins over the check; before that the plan-check verdicts decide between draft, checked and (check off) ready. The plan is complete (`complete_when`, ADR 0329 D4) while `complete`, else pending: a red proof of its truths is TDD, not a `@code/core` finding |
| quick | bool | C | no phase: a quick task |
| summarized | bool | C | true exactly when a summary names this plan (its `plan`, the summary's scope), whatever the summary's `status`; false otherwise, never absent. `/gsd-resume-work` lists the plans it calls incomplete with `--pick '.nodes[fields.summarized=false].id'` |
| files_touched | strs | C | the sorted, distinct files of its recorded commits; absent without one, as a summary's `files_created` |
| estimate_slices | int | C | `estimate.tokens` over `workflow.smart_zone_tokens`, rounded up (at least 1): over 1 is a re-slice the plan checker recommends, never a block; absent without an estimate or a budget |
| estimate_error | {tasks num} | C | (actual - estimate) / estimate for a plan whose summary (the first by id) is complete, case-folded (ADR 0378 D5), rounded half away from zero to 4 decimal places: `tasks` against the plan's task count (as the summary's `actuals.tasks` counts it), only when the estimate writes `tasks` above 0: absent, never 0. `tokens` is not measured: gsd-core pairs it with the summary's `actuals.tokens`, which is not held (`actuals` is computed, and the harness ledger vouches for no member of a block). `progress-report` prints it under the plan's phase |
| context_pack | {route str, digest str, max_tokens int} | P O | the `gsd/executor` pack `start_plan` recorded, on every call (ADR 0356); it moves no digest, so no plan check goes stale, and while the plan is open a pack that moved since is gsd/W524 |

### Where a plan runs

`wave` is gsd-core's executed wave and nothing about overlap moves it. `strict_wave` is where the plan runs once the
plans of its phase that share a path are kept apart: it adds an edge from the earlier plan (by `wave`, then id) to the
later one for every path the two share in `files_modified`, `files_deleted` or a task's `files`, so two tasks that touch
one path never run in one wave. Ids compare as a person reads them, `01-2` before `01-10`: the strict wave, gsd/W526,
gsd/W305, the critical path, `thread-plan` and `progress-report` share that one order. gsd/W526 says where a pushed plan runs instead of its wave: directly, naming the shared
paths, the earlier plan and the tasks that name them, or through a plan it depends on, naming that plan.
`coupling_justified` exempts no shared path. `plan_phase` threads the phase's plans through `specforge gsd thread-plan`
and `specforge trace --plan` before the plan checker; the order of the tasks inside a plan is not checked (a task has
no `depends_on`). Once the plan's summary is complete, `estimate_error` measures the plan's `estimate.tasks`, when it is
above 0, against its task count; without it the field is absent, never 0. `estimate.tokens` weighs the plan on the
critical path and sizes its slices, but is not measured: the summary holds no `actuals.tokens` to measure it against.

## task

GSD: `<task type="auto|tdd">`. Name `T1`, scoped by its plan; the order is the name's number.

| Field | Type | Flags | GSD |
|---|---|---|---|
| plan | → plan | R I | parent |
| type | enum{auto, tdd, tracer} | R | `type=` (gsd-core's types; a `checkpoint:*` task is a `checkpoint`) |
| files | paths<planned> | | `<files>`: paths, checked once the task is done (E016; required for `auto`, gsd/E303) |
| read_first | paths<planned> | | `<read_first>`: paths, checked once the task is done (E016) |
| precondition | str | | `<precondition>` |
| reversibility | {rating enum{reversible, costly, one_way} R, why str, settled_by → decision} | | `<reversibility>`; `settled_by` names the decision (a context decision, a project one, a checkpoint's) that already settles a one-way door: GSD's "unless the decision is already settled", made checkable (gsd/W308) |
| action | text | R | `<action>` |
| verify | {automated str R, fails_when str} | | `<verify><automated>` and its `<fails_when>`: a block list, N commands with N failing-direction statements (required for `auto`; gsd/E303, gsd/E507) |
| verify_text | str | | a bare `<verify>` body (the shape of `templates/phase-prompt.md`, checked against v1.24.0): not an `<automated>` command, so neither gsd/E320 nor gsd/E507 reads it |
| verify_human | str | | `<verify><human-check>`: harvested into UAT |
| acceptance | strs | | `<acceptance_criteria>` |
| done | str | R | `<done>` |
| verify_paths | strs | C | the directory and the manifest (`package.json`, `Makefile`) each `automated` command runs in, from its `cd` or `--prefix`, project-relative; the host reads them (K11) for gsd/E320 |
| commits | ←* commit | | read, not written: the inverse of `commit.task`, the commits whose subject names the task (`plan.commits` reads `commit.plan` the same way). The git collector records them |
| status | enum{pending, done} | C | done when a recorded commit names it or its plan's summary is complete; pending otherwise. The task is complete (`complete_when`) while `done` |

## checkpoint

GSD: `<task type="checkpoint:*">`. Name `C1`, scoped by its plan.

| Field | Type | Flags | GSD |
|---|---|---|---|
| plan | → plan | R I | parent |
| after | → task | | position in the task order |
| kind | enum{human_verify, decision, human_action, tdd_review} | R | `type=` |
| gate | enum{blocking, blocking_human, advisory} | | `gate=` (blocking when absent) |
| what_built, how_to_verify | str | | required for `human_verify` (gsd/E307) |
| decision | str | | required for `decision` (gsd/E307) |
| options | {name str R, pros strs, cons strs} | | required for `decision`; option names unique within the checkpoint (gsd/E307) |
| auto_select | str | | `auto_select=`: must name one of `options` (gsd/E307) |
| instructions | str | | required for `human_action` (gsd/E307) |
| action, verification | str | | required for `human_action` (`<action>`, `<verification>`; gsd/E307) |
| resume_signal | str | R | `<resume-signal>` |
| answer | {option str, text str, by str, at ts} | H | the human's reply, written by the command that resumes, with the host's clock (`now`, K14) |

An option is a block, not an entity: nothing outside its checkpoint names it, so it needs no identity (K3 D2).

## must-haves

GSD: the `must_haves:` block. Each item is an entity, so a verifier's verdict can name it.

| Kind | Fields |
|---|---|
| truth | `plan R I`, `text str R` (user-observable), `verification enum{explicit, backstop}` (`explicit`: a named passing test; `backstop`: judged, and a verifier abstains on it with no explicit evidence. The planner writes `backstop` for a lifted backstop edge, as upstream's `{ statement, verification: backstop }`; a person may change it). Name `TR1`. |
| artifact | `plan R I`, `path path<planned> R` (a path the plan creates: checked once the plan is complete, E016), `provides str R`, `min_lines int`, `exports strs`, `contains str`. Name `AR1`. |
| key_link | `plan R I`, `from path<planned> R`, `to path<planned> R` (paths the plan creates: checked once the plan is complete, E016), `via str R`, `pattern str`. Name `KL1`. |
| prohibition | `plan R I`, `statement str R`, `verification enum{test, judgment} R`, `test str` (the test it names when `verification test`, gsd/E319; one that names none owes the verifier a gsd/W525 verdict once the plan is complete, [verify.md](verify.md#what-changes-from-gsd)). Name `PR1`. |

## disposition

GSD: the plan's `## Review Dispositions Ledger`, written by `/gsd-plan-review-convergence`. Append-only. Name `DSP1`.
`plan → plan R`, `round int R`, `feedback str R`, `outcome enum{addressed, deferred} R`, `reason str`, `concern → review_concern` (the review concern it rules on: its status reads the disposition with the highest round).

## user_setup

GSD: `user_setup:` and `NN-USER-SETUP.md`. Name `US1`. `plan → plan R I`, `service str R`, `why str R`,
`env_vars` (a list of `{name str R, source str}`), `dashboard` (a list of `{task str, location str, details str}`, GSD's `dashboard_config`), `local_dev strs`;
`done {at ts, by str}` is `H`, written when the human confirms (`confirm_setup`). Both it and a checkpoint's `answer` are inputs of the plan check, so recording one stales the plan's W311-W316 verdicts while the plan is open; once its `status` is `complete` the plan check is no longer owed, so it is history and the gates W318 and E516 do not count it (ADR 0377).

## Reviews and revision conflicts

GSD: `NN-REVIEWS.md`, the cross-AI review `/gsd-review` writes and `/gsd-plan-review-convergence` reads. A round is a
`review` with one `review_concern` per concern, written in one call by `specforge gsd record-review <phase> --review
'<json>'`, in the phase's file. Neither is a plan-check input: a new round stales no plan check; the replan it causes
does. The frontmatter maps to fields (`reviewers`, `models` and `model_sources` are the `reviewers` rows,
`plans_reviewed` is `plans`, `plan_coverage` is `coverage`, `refused_reviewers` is `refused`, and `reviewed_at`
keeps its name); `### Agreed Concerns` are the concerns two or more reviewers raised, derived, not stored. A reviewer
lane is never trimmed: one whose prompt exceeds its context cap does not run (`specforge gsd review-lane-cap`) and is
a `refused` row, never a reviewer. Convergence records one round per cycle, so the latest round is the highest
`RV<n>`.

### review

Name `RV1`, scoped by its phase.

| Field | Type | Flags | GSD |
|---|---|---|---|
| phase | → phase | R I | `phase:` |
| plans | →* plan | R I | `plans_reviewed:`: plans of the phase |
| reviewers | {name str R, model str R, source str R}* | I | `reviewers:`, `models:`, `model_sources:`; names unique |
| lanes | {reviewer str R, summary str R, strengths strs, suggestions strs, risk enum{low, medium, high}}* | I | each reviewer's section |
| coverage | {reviewer str R, total int, missing strs}* | I | `plan_coverage:` |
| refused | {reviewer str R, reason enum{prompt_exceeds_context} R, estimated_tokens int R, cap int R, cap_source enum{lane, global, context-window} R}* | I | `refused_reviewers:`: the lanes refused because the prompt exceeds their context cap; names unique, none a reviewer of the round |
| consensus | str | I | `## Consensus Summary` |
| strengths | strs | I | `### Agreed Strengths` |
| divergent | strs | I | `### Divergent Views` |
| reviewed_at | ts | H | `reviewed_at:`: when `record-review` wrote the round |
| unchecked | {symbol str R, why str R}* | + | the symbols a convergence cycle could not check (`record-review --round`) |
| open | {high int, actionable int} | C | its open concerns that are not drift (a drift finding counts in neither): `high` ones not marked `actionable` false (a single-reviewer, unconfirmed HIGH), and `actionable` ones that are not high |

### review_concern

Name `RC1`, scoped by its review. Append-only, every authored field immutable.

| Field | Type | Flags | GSD |
|---|---|---|---|
| review | → review | R I | the round |
| plan | → plan | I | the plan it is about: one the round reviewed |
| reviewers | strs | I | who raised it; empty only for a drift finding |
| severity | enum{high, medium, low} | R I | HIGH, MEDIUM, LOW |
| text | str | R I | the concern |
| actionable | bool | I | the planner can act on it; false on a single-reviewer, unconfirmed HIGH, which keeps its severity and leaves the high count |
| drift | bool | I | a drift finding: advisory, never a blocker |
| evidence | strs | I | what the reviewers cited |
| status | enum{open, addressed, deferred} | C | the `outcome` of the disposition naming it (`disposition.concern`) with the highest `round`, else open |

### revision_conflict

GSD: a `REVISION_CONFLICT` line a planner returns when a reviewer's ask would break a property the plan must keep.
Name `CF1`, scoped by its phase, in the phase's file. `specforge gsd record-conflict <plan>` raises it (each field on
one line; the same open conflict twice is one entity), `specforge gsd resolve-conflict` closes it.

| Field | Type | Flags | GSD |
|---|---|---|---|
| phase | → phase | R I | parent |
| plan | → plan | R I | the plan whose revision reported it (a quick plan has no channel) |
| dimension | str | R I | the checker dimension or review lane that asked |
| property | str | R I | what the ask would change |
| conflicts_with | str | R I | the decision, requirement or must-have it would break |
| alternatives | str | I | the ways out the planner named |
| raised | ts | H | when `record_conflict` raised it |
| resolved | {at ts, how str} | H | when and how `resolve_conflict` closed it |
| status | enum{open, resolved} | C | resolved once `resolved` is set, open while only `raised` is, else none |

## The plan check

GSD's plan checker is a prompt with twelve dimensions. Here each dimension is a rule: the ones code can decide are
declarative rules or passes; the rest are **judged** (K7): the checker agent records a `verdict` member in the plan's file, and
the verdict goes stale when any of the plan-check inputs changes ([rules.md](rules.md#judged-rules-inputs)): the plan
and its tasks and must-haves, its phase, its requirements, the phase's and the project's decisions, the context,
the research, its sibling plans, the agent instruction files, and what the checker cited. A plan is `checked` only
with a fresh passing verdict, and `/gsd-execute-phase` refuses a phase whose plans are not. A plan check is owed while
the plan is open: once its `status` is `complete` the check is history, and neither a missing nor a stale one is
reported (ADR 0377). The mapping is in
[rules.md](rules.md#plan).

```spec
  verdict gsd/W311 passed {
    judge       "gsd-plan-checker@0.1.0"
    model       "claude-opus-5-5"
    at          "2026-10-26T14:02:11Z"
    cited       [AUTH-07, "src/http/middleware.ts"]
    cited_tests []
    inputs      { plan "sha256:9f1c…" body "sha256:41d7…" phase "sha256:04ab…" requirements "sha256:5e21…"
                  phase_decisions "sha256:5b17…" quick_decisions "sha256:3c09…"
                  project_decisions "sha256:e0b9…" resolved_decisions "sha256:d14e…"
                  settled_decisions "sha256:6a3e…"
                  context "sha256:7a4f…" research "sha256:19cd…" research_items "sha256:b6a2…"
                  siblings "sha256:2f80…" instructions "sha256:77e0…" cited "sha256:a8f3…" }
    findings    []
  }
```
