<!-- Ported from gsd-core v1.24.0 gsd-core/workflows/autonomous.md, MIT, Copyright (c) 2026 Open GSD; see gsd/core/LICENSE-GSD -->
@~/.claude/gsd-core/references/response-language-directive.md

<purpose>

Drive milestone phases autonomously — all remaining phases, a range via `--from N`/`--to N`, or a single phase via `--only N`. For each incomplete phase: discuss → plan → execute using Skill() flat invocations. When `--converge` is set, route the planning step through plan-review convergence before execution. Pauses only for explicit user decisions (grey areas that need the user, blockers, validation requests). Re-reads the milestone's phases (`specforge gsd progress-report`) after each phase to catch dynamically inserted phases.

</purpose>

<required_reading>

Read all files referenced by the invoking prompt's execution_context before starting.

</required_reading>

<process>

<step name="initialize" priority="first">

## 1. Initialize

The host has parsed `--from N`, `--to N`, `--only N`, `--interactive` and `--converge`; the lines below read them:

```bash

# #4748: the phase token is the canonical grammar (src/phase-id.cts) — digits,
# an optional uppercase letter, any number of dotted segments — so `12A` and
# `23.1.2` extract whole instead of truncating to `12` / `23.1`.
FROM_PHASE="{{arg:from|}}"

TO_PHASE="{{arg:to|}}"

ONLY_PHASE="{{arg:only|}}"; [ -n "$ONLY_PHASE" ] && FROM_PHASE="$ONLY_PHASE"

INTERACTIVE=""; [ "{{arg:interactive|false}}" = true ] && INTERACTIVE=true

PLAN_STRATEGY=local; [ "{{arg:converge|false}}" = true ] && PLAN_STRATEGY=converge

```

When `--only` is set, also set `FROM_PHASE` to the same value so existing filter logic applies.

When `--interactive` is set, discuss stays inline. If `dispatch-should-flatten` returns `false`, dispatch plan and execute as background agents; if it returns `true`, run them inline and keep phases sequential. Preserve user input on all design decisions.

When `PLAN_STRATEGY=converge`, the planning step MUST invoke the plan-review convergence workflow instead of `gsd-plan-phase`, with `CONVERGENCE_ARGS`, which carries `--override-gate`: the convergence workflow takes its own reviewer and cycle defaults.

Bootstrap via milestone-level init:

```bash

# the commands below are specforge commands: there is no launcher to define

INIT=$(specforge gsd progress-report --format json)

INIT_AUTONOMOUS='{"section_manifest":null}'   # no init bundle: every section of this workflow is part of the prompt

```

Extract `section_manifest` from `INIT_AUTONOMOUS` (used by the `converge-*` sections below and in step 3).

If `PLAN_STRATEGY` is `converge`, the dispatch below carries `--override-gate` (#4600): the operator's explicit `--converge` overrides the convergence feature gate for this run. Without the flag, `PLAN_STRATEGY` is `local` and this block never appends it.

```bash

# autonomous declares no reviewer lane and no --max-cycles: convergence takes its own defaults.

CONVERGENCE_ARGS=""


# #4600: the dispatched convergence workflow re-checks the feature gate in its own §1.5 —
# an explicit --converge must override it, so mark this dispatch explicitly.
# Conditional on PLAN_STRATEGY: a local-strategy run must never carry the override.
if [ "${PLAN_STRATEGY}" = "converge" ]; then
  CONVERGENCE_ARGS="${CONVERGENCE_ARGS} --override-gate"
fi
```

<!-- gsd:section id="converge-fail-fast" when="state:plan-strategy-converge" -->
If `section_manifest` is `null` or `"converge-fail-fast"` is in its `included` list: read and execute `gsd-core/workflows/autonomous/steps/converge-fail-fast.md`. Otherwise skip — do not read the file.
<!-- /gsd:section -->

Parse JSON for: `milestone_version`, `milestone_name`, `phases`, `percent` (what `progress-report` prints). `phase_count` is the length of `phases` and `completed_phases` counts those with status `Complete`; `roadmap_exists` is `phases` non-empty and `state_exists` is `milestone_version` non-null (the project state is computed).

**If `roadmap_exists` is false:** Error — "No ROADMAP.md found. Run `/gsd:new-milestone` first."
**If `state_exists` is false:** Error — "No STATE.md found. Run `/gsd:new-milestone` first."

Display startup banner:

```
### GSD ► AUTONOMOUS

 Milestone: {milestone_version} — {milestone_name}
 Phases: {phase_count} total, {completed_phases} complete
```

If `ONLY_PHASE` is set, display: "Single phase mode: Phase ${ONLY_PHASE}"
Else if `FROM_PHASE` is set, display: "Starting from phase ${FROM_PHASE}"
If `TO_PHASE` is set, display: "Stopping after phase ${TO_PHASE}"
If `INTERACTIVE` is set, display: "Mode: Interactive (discuss inline, plan+execute inline — background on Codex only)"
<!-- gsd:section id="converge-banner" when="state:plan-strategy-converge" -->
If `section_manifest` is `null` or `"converge-banner"` is in its `included` list: read and execute `gsd-core/workflows/autonomous/steps/converge-banner.md`. Otherwise skip — do not read the file.
<!-- /gsd:section -->

**Agent skills (delegated agents self-load):** Plan/execute/review run as flat `Skill()` invocations, so this workflow does not resolve `agent_skills`; each consumer agent (`gsd-planner`, `gsd-executor`, `gsd-plan-checker`, `gsd-verifier`, …) self-loads its configured the settings `agent_skills` per `@~/.claude/gsd-core/references/agent-skills-bootstrap.md`. See open-gsd/gsd-core#1866.

</step>

<step name="discover_phases">

## 2. Discover Phases

Run phase discovery:

```bash

# a field of the answer is read with --pick, never jq
STATE_PATH=""   # the project state is computed: specforge gsd progress-report
STATE_CONTENT=$(specforge gsd progress-report 2>/dev/null || true)
```

Parse the JSON `phases` array.

A deferred phase is an open `blocker` on it, raised when its verification was deferred (3d below) or it needed a human (handle_blocker). List the open ones:

```bash
# one line per open blocker on a phase: its id, its phase and its text (the command that resumes it)
specforge query "$MILESTONE" --depth 2 --kinds blocker --pick '.nodes[kind=blocker]' --fields id,fields.phase,fields.resolved,fields.text | while IFS=$'\x1f' read -r BL_ID BL_PHASE BL_RESOLVED BL_TEXT; do [ -n "$BL_RESOLVED" ] || [ -z "$BL_PHASE" ] || printf '%s\t%s\t%s\n' "$BL_ID" "$BL_PHASE" "$BL_TEXT"; done
```

Each text names the deferral and its resume command:
- `verification_deferred_human` -> `/gsd:verify-work <phase>`
- `verification_deferred_gaps` -> `/gsd:plan-phase <phase> --gaps`
- `needs_human` -> resolve the blocker, then `/gsd:autonomous --from <phase>`

**Skip deferred phases on autonomous re-entry:** drop any phase with an open blocker from this run's queue; resume it only through the command its blocker names.

**Filter to incomplete phases:** Keep phases whose `status` is not `Complete`: a phase is `Complete` only once its verification passed, so an implemented phase whose verification has not passed is kept.

**Apply `--from N`:** If set, filter out phases where `number < FROM_PHASE` (numeric compare; handles "5.1").

**Apply `--to N`:** If set, filter out phases where `number > TO_PHASE` (numeric compare).

**Apply `--only N`:** If set, filter out phases where `number != ONLY_PHASE`.

**If `TO_PHASE` is set and no phases remain** (all phases up to N are already completed):

```
All phases through ${TO_PHASE} are already completed. Nothing to do.
```

Exit cleanly.

**If `ONLY_PHASE` is set and no phases remain** (phase already complete):

```
Phase ${ONLY_PHASE} is already complete. Nothing to do.
```

Exit cleanly.

**Sort by `number`** in numeric ascending order.

**If no incomplete phases remain:**

```
### GSD ► AUTONOMOUS ▸ COMPLETE 🎉

 All phases complete! Nothing left to do.
```

Exit cleanly.

**Display phase plan** (the Phase column is each phase's `title`, from the details fetched below, never the report's
`name`, which is the phase's slug read as words):

```
## Phase Plan

| # | Phase | Status |
|---|-------|--------|
| 5 | Skill Scaffolding & Phase Discovery | In Progress |
| 6 | Smart Discuss | Not Started |
| 7 | Auto-Chain Refinements | Not Started |
| 8 | Lifecycle Orchestration | Not Started |
```

**If any deferred phases were skipped:** display "## Deferred Verification (Skipped on Re-entry)" with the skipped rows and resume commands, then omit them from this run's queue.

**Fetch details for each phase:**

```bash
DETAIL=$(specforge query "$MILESTONE/${PHASE_NUM}" --depth 0 --format json)
```

From each node: `PHASE_NAME` (`phase_name`) is its `title`, `goal` and `success_criteria` are its fields of those
names, and `PHASE_NUM` is the last segment of its `id`, so a phase's label reads "Phase ${PHASE_NUM}: ${PHASE_NAME}".
Store them for use in execute_phase and transition messages.

</step>

<step name="execute_phase">

## 3. Execute Phase

For the current phase, display the progress banner:

```
### GSD ► AUTONOMOUS ▸ Phase ${PHASE_NUM}/{T}: ${PHASE_NAME} [████░░░░] {P}%
```

Where `${PHASE_NUM}` is the phase number, T is the milestone `phase_count`, and P = completed milestone phases / T × 100. Use `phase_count`, not remaining phases: phase 63 in a 7-phase milestone is `Phase 63/7`, not `Phase 63/3`. If `${PHASE_NUM}` > T, render "Phase ${PHASE_NUM} ({position}/{T})", where `{position}` is its place among the milestone's phases. Use an 8-character bar with █ and ░.

**3a. Smart Discuss**

Check if CONTEXT.md already exists for this phase:

```bash

PHASE_STATE=$(specforge query "$MILESTONE/${PHASE_NUM}" --depth 1 --format json)
```

Parse `has_context` from JSON.

**If has_context is true:** Skip discuss — context already gathered. Display:

```
Phase ${PHASE_NUM}: Context exists — skipping discuss.
```

Proceed to 3b.

**If has_context is false:** Check if discuss is disabled via settings:

```bash
SKIP_DISCUSS="{{setting:workflow.skip_discuss|}}"   # workflow.skip_discuss (the settings)
```

**If SKIP_DISCUSS is `true`:** Skip discuss entirely — the ROADMAP phase description is the spec. Display:

```
Phase ${PHASE_NUM}: Discuss skipped (workflow.skip_discuss=true) — using ROADMAP phase goal as spec.
```

Record a minimal phase context so downstream plan-phase has valid input. Get phase details:

```bash
DETAIL=$(specforge query "$MILESTONE/${PHASE_NUM}" --depth 0 --format json)
```

Read `gsd-core/workflows/autonomous/templates/minimal-context.md` and write it as the phase's `context` entity (`specforge new context ${padded_phase}-CONTEXT "{Phase Name}" --in spec/context.spec --phase "$MILESTONE/${PHASE_NUM}" --gathered {date} --boundary "{goal}" --canonical_refs '[{"topic":"No external specs: the roadmap phase goal and success criteria","paths":[]}]'`; the entity is refused without `canonical_refs`), filling its placeholders (`{PHASE_NUM}`, `{Phase Name}`, `{date}`, the goal) from the roadmap phase: `{Phase Name}` is its `title`, `PHASE_NAME`.

Commit the minimal context:

```bash
specforge git commit --add spec -m "docs(${PADDED_PHASE}): auto-generated context (discuss skipped)" && specforge collect --runner gsd-git --yes
```

Proceed to 3b.

**If SKIP_DISCUSS is `false` (or unset):**

**IMPORTANT — Discuss must be single-pass in autonomous mode.**
The discuss step in `--auto` mode MUST NOT loop. If CONTEXT.md already exists after discuss completes, do NOT re-invoke discuss for the same phase. The `has_context` check below is authoritative — once true, discuss is done for this phase regardless of perceived "gaps" in the context file.

**If `INTERACTIVE` is set:** Run the standard discuss-phase skill inline (asks interactive questions, waits for user answers). This preserves user input on all design decisions while keeping plan+execute out of the main context:

```
Skill(skill="gsd-discuss-phase", args="${PHASE_NUM}")
```

**If `INTERACTIVE` is NOT set:** Execute the smart_discuss step for this phase (classified grey-area questions).

After discuss completes (either mode), verify context was written:

```bash

PHASE_STATE=$(specforge query "$MILESTONE/${PHASE_NUM}" --depth 1 --format json)
```

Check `has_context`. If false → go to handle_blocker with the message "No context exists yet for phase ${PHASE_NUM}, although its discussion ran to the end."

**3a.5. UI Design Contract (Frontend Phases)**

> Full instructions are in `gsd-core/references/autonomous-ui-design-contract.md`. Read that file now and follow it exactly.

**Inputs:** `PHASE_NUM`, `PHASE_DIR` from execute_phase. Asks the active `plan:pre` step hooks, ahead of planning, whether this phase calls for a UI design contract (`@gsd/ui`'s `ui_spec`). Always non-blocking — proceeds to 3b regardless of outcome.

Read and execute: `$HOME/.claude/gsd-core/references/autonomous-ui-design-contract.md`

**3b. Plan**

**If `INTERACTIVE` is set:** Background dispatch is only safe on a runtime where a backgrounded agent can still nest the pipeline's subagents (plan-checker / worktree executors / verifier). This is determined from the documentation-sourced dispatch capability in the registry (#1708); Claude Code's backgrounded agents have no `Agent`/`Task` tool, and every other runtime either prohibits nested subagents or disables them by default. So run **inline** everywhere except where `dispatch-should-flatten` returns `false`. Resolve first:

```bash
FLATTEN="true"   # inline everywhere: no host reports a backgrounded orchestrator that can still nest subagents
```

- **If `FLATTEN` is `false`:** Dispatch plan as a background agent to keep the main context lean. While plan runs, the workflow can immediately start discussing the next phase (see step 4).

  <!-- gsd:section id="converge-dispatch-bg" when="state:plan-strategy-converge" -->
  If `section_manifest` is `null` or `"converge-dispatch-bg"` is in its `included` list: read and execute `gsd-core/workflows/autonomous/steps/converge-dispatch-bg.md`. Otherwise skip — do not read the file.
  <!-- /gsd:section -->

  - Otherwise, print: "◆ Spawning background planner for phase ${PHASE_NUM}... (runs in a subagent — no output until it returns, ~1–5 min; expected, not a freeze)"

  ```
  Agent(
    description="Plan phase ${PHASE_NUM}: ${PHASE_NAME}",
    run_in_background=true,
    prompt="Run plan-phase for phase ${PHASE_NUM}: Skill(skill=\"gsd-plan-phase\", args=\"${PHASE_NUM}\")"
  )
  ```

  Store the agent task_id. After discuss for the next phase completes (or if no next phase), wait for the plan agent to finish before proceeding to execute.

- **Otherwise (`FLATTEN` is `true` — run inline):** Run plan **inline** (do NOT background) so the plan-checker runs. The next phase's discuss does not overlap planning here — correctness over overlap.

  <!-- gsd:section id="converge-dispatch-inline" when="state:plan-strategy-converge" -->
  If `section_manifest` is `null` or `"converge-dispatch-inline"` is in its `included` list: read and execute `gsd-core/workflows/autonomous/steps/converge-dispatch-inline.md`. Otherwise skip — do not read the file.
  <!-- /gsd:section -->

  - Otherwise (local planning):

  ```
  Skill(skill="gsd-plan-phase", args="${PHASE_NUM}")
  ```

**If `INTERACTIVE` is NOT set (default):** Run plan inline.

<!-- gsd:section id="converge-loop" when="state:plan-strategy-converge" -->
If `section_manifest` is `null` or `"converge-loop"` is in its `included` list: read and execute `gsd-core/workflows/autonomous/steps/converge-loop.md`. Otherwise skip — do not read the file.
<!-- /gsd:section -->

If `PLAN_STRATEGY=local`, run the regular planner:

```
Skill(skill="gsd-plan-phase", args="${PHASE_NUM}")
```

Verify plan produced output — re-run `init phase-op` and check `has_plans`. If false → go to handle_blocker: "Plan phase ${PHASE_NUM} did not produce any plans."

**3c. Execute**

**If `INTERACTIVE` is set:** Wait for the plan agent to complete (if not already) and verify plans exist. Same rule as the plan dispatch above (#1708): run **inline** unless `dispatch-should-flatten` returns `false`. Resolve first:

```bash
FLATTEN="true"   # inline everywhere: no host reports a backgrounded orchestrator that can still nest subagents
```

- **If `FLATTEN` is `false`:** Dispatch execute as a background agent:

```
Agent(
  description="Execute phase ${PHASE_NUM}: ${PHASE_NAME}",
  run_in_background=true,
  prompt="Run execute-phase for phase ${PHASE_NUM}: Skill(skill=\"gsd-execute-phase\", args=\"${PHASE_NUM}\")"
)
```

  Store the agent task_id. The workflow can now start discussing the next phase while this phase executes in the background. Before starting post-execution routing for this phase, wait for the execute agent to complete.

- **Otherwise (`FLATTEN` is `true` — run inline):** Run execute **inline** (do NOT background) so worktree isolation and verification run:

```
Skill(skill="gsd-execute-phase", args="${PHASE_NUM}")
```

**If `INTERACTIVE` is NOT set (default):** Run execute inline as before.

```
Skill(skill="gsd-execute-phase", args="${PHASE_NUM}")
```

**3c.5. Code Review and Fix**

Auto-invoke code review and fix chain. Autonomous mode chains both review and fix (unlike execute-phase/quick which only suggest fix).

**Capability dispatch:**
```bash
EXECUTE_POST_HOOKS_JSON=$(for c in ai codebase ops security ui; do specforge gsd "$c-hooks" execute:post --pick . 2>/dev/null || [ $? -eq 2 ] || echo "⚠ $c-hooks failed: its hooks are left out" >&2; done)   # one compact JSON answer per line, one per capability extension: its activeHooks / skippedHooks are those of every line, in order
```

Resolve active step hooks from `EXECUTE_POST_HOOKS_JSON` where `kind == "step"` and `ref.skill == "code-review"`.

A `kind == "contribution"` hook is never dispatched here: an `into: verifier` contribution reached the verifier through execute-phase's verify step (`gsd-core/workflows/execute-phase/steps/verify-phase-goal.md`), which the `Skill(skill="gsd-execute-phase", …)` call above ran (#6349, #5984).

If no active code-review step hook exists: display "Code review skipped (code-review capability inactive)" and proceed to 3d. This covers `workflow.code_review=false` through the Capability Registry; do not query the code-review toggle directly here.

For each active code-review step hook, dispatch the skill using the registry-provided stem:

```
Skill(skill="gsd-${ref.skill}", args="${PHASE_NUM}")
```

Parse status from REVIEW.md frontmatter. If "clean" or "skipped": proceed to 3d. If findings found after the capability-dispatched review, auto-invoke the consolidated fix entry point:
```
Skill(skill="gsd-code-review", args="${PHASE_NUM} --fix --auto")
```

**Error handling:** If either Skill fails, catch the error, display as non-blocking, and proceed to 3d.

**3d. Post-Execution Routing**

After execute, read canonical verification:

```bash
VERIFY_ERROR=""  # reset every loop iteration — a prior phase's refusal must not leak into this one
VERIFY_STATUS=$(specforge query "${PHASE_NUM}" --kinds verification --pick '.nodes[kind=verification].fields.status') || VERIFY_ERROR=1; VERIFY_STATUS=${VERIFY_STATUS%%$'\n'*}; VERIFY_STATUS=${VERIFY_STATUS:-pending}
```


If `VERIFY_ERROR` is set, handle_blocker with the error printed above — the report's `status` is outside the closed set (#5118); never read it as "no results".

**If `passed`:**

Display "Phase ${PHASE_NUM} ✅ ${PHASE_NAME} — Verification passed", run `@~/.claude/gsd-core/workflows/transition.md`, then Proceed to iterate step.

A phase deferred on an earlier run that now passes has its open blockers resolved:

```bash
for BLOCKER in $(specforge query "$MILESTONE/${PHASE_NUM}" --depth 1 --kinds blocker --pick '.nodes[kind=blocker]' --fields id,fields.resolved | while IFS=$'\x1f' read -r BL_ID BL_RESOLVED; do [ -n "$BL_RESOLVED" ] || echo "$BL_ID"; done); do
  specforge gsd resolve-blocker "$BLOCKER" "verification passed" || exit 1
done
```

**Any status other than `passed`/`human_needed`/`gaps_found`:** execute-phase already ran, so a non-passed route after it is a real blocker — read `specforge query "${PHASE_NUM}" --kinds verification --format json` (the report's `status` and findings) and handle_blocker with it (#5118: branch on the owner's answer, never on a status word).

**If `human_needed`:**

Read `human_verification` items. In text mode (`--text` or init `text_mode=true`), replace AskUserQuestion with a plain-text numbered list. Otherwise ask whether to validate now or continue without validation. If validating now, present items, then ask `Validation result?` with `All good — continue` / `Found issues`.

On "All good — continue": each result is the person's to record, so show them, for every human item they approved that links a UAT test (its `uat`), the line `specforge gsd set-uat-result <test> pass --by <who>` with their name; the verification's status is computed from those results. Then display "Phase ${PHASE_NUM} ✅ Human validation passed", run `@~/.claude/gsd-core/workflows/transition.md` and iterate.

On "Found issues": Go to handle_blocker with the user's reported issues as the description.

On **"Continue without validation"**: record an explicit deferred state and stop autonomous mode:

```bash
specforge gsd raise-blocker "verification_deferred_human: resume with /gsd:verify-work ${PHASE_NUM}" --phase "$MILESTONE/${PHASE_NUM}" || exit 1
```

The blocker is the deferral: the next run's re-entry list skips the phase until it is resolved. Display "Phase ${PHASE_NUM} ⏭ verification_deferred_human — resume with /gsd:verify-work ${PHASE_NUM}", then handle_blocker: "Human verification deferred for phase ${PHASE_NUM}."

**If `gaps_found`:**

Read gap score/items from VERIFICATION.md. Display:
```
⚠ Phase ${PHASE_NUM}: ${PHASE_NAME} — Gaps Found
Score: {N}/{M} must-haves verified
```

Ask how to proceed: `Run gap closure` / `Continue without fixing` / `Stop autonomous mode`.

On **"Run gap closure"**: one gap-closure attempt:

```
Skill(skill="gsd-plan-phase", args="${PHASE_NUM} --gaps")
```

Re-run `init phase-op ${PHASE_NUM}`; if `has_plans` is false, handle_blocker: "Gap closure planning for phase ${PHASE_NUM} did not produce plans."

Re-execute:
```
Skill(skill="gsd-execute-phase", args="${PHASE_NUM}")
```

Re-read verification status:
```bash
VERIFY_ERROR=""  # reset every loop iteration — a prior phase's refusal must not leak into this one
VERIFY_STATUS=$(specforge query "${PHASE_NUM}" --kinds verification --pick '.nodes[kind=verification].fields.status') || VERIFY_ERROR=1; VERIFY_STATUS=${VERIFY_STATUS%%$'\n'*}; VERIFY_STATUS=${VERIFY_STATUS:-pending}
```

If `VERIFY_ERROR` is set: handle_blocker with the error printed above (#5118).

If `passed` or `human_needed`: route normally.

Any status other than `passed`/`human_needed`/`gaps_found`: handle_blocker with the owner's `next_action` (`--pick next_action`).

When the retry still ends in `gaps_found`, display "Gaps persist after closure attempt." and let the user pick "Continue anyway" or "Stop autonomous mode".

On "Continue anyway", run the fence below: it raises the `verification_deferred_gaps` blocker. Then display "Phase ${PHASE_NUM} ⏭ verification_deferred_gaps — resume with /gsd:plan-phase ${PHASE_NUM} --gaps" and go to handle_blocker with "Verification gaps deferred for phase ${PHASE_NUM}."
On "Stop autonomous mode": Go to handle_blocker.

This limits gap closure to 1 retry.

On **"Continue without fixing"**: record an explicit deferred state and stop autonomous mode:

```bash
specforge gsd raise-blocker "verification_deferred_gaps: resume with /gsd:plan-phase ${PHASE_NUM} --gaps" --phase "$MILESTONE/${PHASE_NUM}" || exit 1
```

The blocker is the deferral: the next run's re-entry list skips the phase until it is resolved. Display "Phase ${PHASE_NUM} ⏭ verification_deferred_gaps — resume with /gsd:plan-phase ${PHASE_NUM} --gaps", then handle_blocker: "Verification gaps deferred for phase ${PHASE_NUM}."

On **"Stop autonomous mode"**: Go to handle_blocker with "User stopped — gaps remain in phase ${PHASE_NUM}".

**3d.5. UI Review (Frontend Phases)**

> Run only after `passed` or human verification was updated to `passed`.

Resolve the active post-verification hooks and the UI-SPEC gate:

```bash
UI_SPEC_FILE=$(specforge query "$MILESTONE/${PHASE_NUM}" --depth 1 --kinds ui_spec --pick '.nodes[kind=ui_spec].id' 2>/dev/null)   # @gsd/ui's: empty when it is not loaded
HOOKS_JSON=$(for c in ai codebase ops security ui; do specforge gsd "$c-hooks" verify:post --after-fingerprint "$MILESTONE/${PHASE_NUM}" --pick . 2>/dev/null || [ $? -eq 2 ] || echo "⚠ $c-hooks failed: its hooks are left out" >&2; done)   # one compact JSON answer per line, one per capability extension: its activeHooks / skippedHooks are those of every line, in order
```

Read the `activeHooks` array directly from the `HOOKS_JSON` value already in context (do not invoke a shell pipeline — parse each line as the JSON object it is). **If `activeHooks` is empty or absent:** skip silently to the iterate step. `--after-fingerprint "$MILESTONE/${PHASE_NUM}"` (#5105) moves a step whose declared artifact the phase already has (the capability extension decides: the secure-phase step's declared artifact is the phase's `security_audit`) into `skippedHooks` instead of `activeHooks` — execute-phase already ran it, so it is not re-dispatched here.

For each entry in `activeHooks` in array order where `kind == "step"` and `ref.skill` is set:

- **Honor `consumes`:** a hook whose `consumes` names `ui_spec` is skipped (`onError: skip`) while `UI_SPEC_FILE` is empty, the phase having no `ui_spec` entity; a hook that does not name it runs either way.
- Invoke:

```
Skill(skill="gsd-${ref.skill}", args="${PHASE_NUM}")
```

(i.e. prepend `gsd-` to `ref.skill` — so `ui-review` → `gsd-ui-review`.)

Display the review result summary and score from UI-REVIEW.md if produced. Continue to iterate step regardless of result — hooks at this point are advisory, not blocking.

</step>

<step name="smart_discuss">

## Smart Discuss

> Full instructions are in `gsd-core/references/autonomous-smart-discuss.md`. Read that file now and follow it exactly.

Smart discuss is an autonomous-optimized variant of `gsd-discuss-phase`. It auto-decides reversible technical questions (logged), asks the rest (preference questions neutrally), and records the same `context` and `decision` entities discuss-phase records.

**Inputs:** `PHASE_NUM` from execute_phase.

Read and execute: `$HOME/.claude/gsd-core/references/autonomous-smart-discuss.md`

</step>

<step name="iterate">

## 4. Iterate

**If `ONLY_PHASE` is set:** Do not iterate. Proceed directly to lifecycle step (which exits cleanly per single-phase mode).

**If `TO_PHASE` is set and current phase number >= `TO_PHASE`:** The target phase has been reached. Do not iterate further. Display:

```
### GSD ► AUTONOMOUS ▸ --to ${TO_PHASE} REACHED

 Completed through phase ${TO_PHASE} as requested.
 Remaining phases were not executed.

 Resume with: /gsd:autonomous --from ${next_incomplete_phase}
```

Proceed to lifecycle step (partial completion skips audit/complete/cleanup). Exit cleanly.

**Otherwise:** After each phase, re-read manager projection, then the computed progress fresh (one `specforge gsd progress-report` fetch backs both the JSON re-filter below and the raw re-read, no double-fetch):

```bash

# a field of the answer is read with --pick, never jq
STATE_PATH=""   # the project state is computed: specforge gsd progress-report
STATE_CONTENT=$(specforge gsd progress-report 2>/dev/null || true)
printf '%s\n' "$STATE_CONTENT"
```

Re-filter incomplete phases using discover_phases logic: keep phases whose `status` is not `Complete`, drop phases with an open blocker (discover_phases' list, read again) from the autonomous queue, re-apply `--from` / `--to`, then sort by number ascending.

Check the open blockers of the phases still queued. If blockers are found, go to handle_blocker with the blocker description.

If incomplete phases remain: proceed to next phase, loop back to execute_phase.

If no runnable phases remain but deferred phases were skipped, display "Autonomous run stopped: deferred phases still hold open blockers. Resume each with the command its blocker names." Proceed to lifecycle only if every non-deferred phase is complete; otherwise go to handle_blocker.

**Interactive mode overlap:** When `INTERACTIVE` is set, Codex can overlap discuss for Phase N+1 with background plan+execute for Phase N. Other runtimes keep plan/execute inline, so phases stay sequential:
1. After discuss completes for Phase N, dispatch plan+execute as background agents
2. Immediately start discuss for Phase N+1 (the next incomplete phase) while Phase N builds
3. Before starting plan for Phase N+1, wait for Phase N's execute agent to complete and handle its post-execution routing (verification, gap closure, etc.)

The main context only accumulates discuss conversations; background plan/execute work stays isolated in its agents.

If all phases complete, proceed to lifecycle step.

</step>

<step name="lifecycle">

## 5. Lifecycle

**If `ONLY_PHASE` is set:** Skip lifecycle. A single phase does not trigger audit/complete/cleanup. Display:

```
### GSD ► AUTONOMOUS ▸ PHASE ${ONLY_PHASE} COMPLETE ✓

 Phase ${ONLY_PHASE}: ${PHASE_NAME} — Done
 Mode: Single phase (--only)

 Lifecycle skipped — run /gsd:autonomous without --only
 after all phases complete to trigger audit/complete/cleanup.
```

Exit cleanly.

**Otherwise:** After all phases complete, run the milestone lifecycle sequence: audit → complete → cleanup.

Display lifecycle transition banner:

```
### GSD ► AUTONOMOUS ▸ LIFECYCLE

 All phases complete → Starting lifecycle: audit → complete → cleanup
 Milestone: {milestone_version} — {milestone_name}
```

**5a. Audit**

```
Skill(skill="gsd-audit-milestone")
```

After audit completes, detect the result:

```bash
AUDIT_STATUS=$(specforge query "${milestone_version}" --kinds milestone_audit --pick '.nodes[kind=milestone_audit].fields.status' --last 1)   # the latest audit
```

**If AUDIT_STATUS is empty** (no audit file or no status field):

Go to handle_blocker: "Audit did not produce results — audit file missing or malformed."

**If `passed`:**

Display:
```
Audit ✅ passed — proceeding to complete milestone
```

Proceed to 5b (no user pause — per CTRL-01).

**If `gaps_found`:**

Read the gaps summary from the audit file. Display:
```
⚠ Audit: Gaps Found
```

Ask user via AskUserQuestion:
- **question:** "Milestone audit found gaps. How to proceed?"
- **options:** "Continue anyway — accept gaps" / "Stop — fix gaps manually"

On **"Continue anyway"**: Display "Audit ⏭ Gaps accepted — proceeding to complete milestone" and proceed to 5b.

On **"Stop"**: Go to handle_blocker with "User stopped — audit gaps remain. Run /gsd:audit-milestone to review, then /gsd:complete-milestone when ready."

**If `tech_debt`:**

Read the tech debt summary from the audit file. Display:
```
⚠ Audit: Tech Debt Identified
```

Show the summary, then ask user via AskUserQuestion:
- **question:** "Milestone audit found tech debt. How to proceed?"
- **options:** "Continue with tech debt" / "Stop — address debt first"

On **"Continue with tech debt"**: Display "Audit ⏭ Tech debt acknowledged — proceeding to complete milestone" and proceed to 5b.

On **"Stop"**: Go to handle_blocker with "User stopped — tech debt to address. Run /gsd:audit-milestone to review details."

**5b. Complete Milestone**

```
Skill(skill="gsd-complete-milestone", args="${milestone_version}")
```

After complete-milestone returns, verify it produced output:

```bash
MILESTONE_STATE=$(specforge query "${milestone_version}" --depth 0 --pick '.nodes[0].fields.state')   # shipped once complete-milestone recorded the milestone's completion
```

If `MILESTONE_STATE` is not `shipped`, go to handle_blocker: "Complete milestone did not record the milestone's completion."

**5c. Cleanup**

```
Skill(skill="gsd-cleanup")
```

Cleanup shows its own dry-run and asks for approval internally — an acceptable pause per CTRL-01 (an explicit decision about file deletion).

**5d. Final Completion**

Display final completion banner:

```
### GSD ► AUTONOMOUS ▸ COMPLETE 🎉

 Milestone: {milestone_version} — {milestone_name}
 Status: Complete ✅
 Lifecycle: audit ✅ → complete ✅ → cleanup ✅

 Ship it! 🚀
```

</step>

<step name="handle_blocker">

## 6. Handle Blocker

When any phase operation fails or a blocker is detected, present 3 options via AskUserQuestion:

**Prompt:** "Phase ${PHASE_NUM} (${PHASE_NAME}) encountered an issue: {description}"

**Options:**
1. **"Fix and retry"** — Re-run the failed step (discuss, plan, or execute) for this phase
2. **"Skip this phase"** — Mark phase as skipped, continue to the next incomplete phase
3. **"Stop autonomous mode"** — Display summary of progress so far and exit cleanly

**On "Fix and retry":** Loop back to the failed step within execute_phase. Track the retry count per phase + step (`RETRY_COUNT`, kept in memory for the run). If the same step fails again after retry, re-present these options. **Retry ceiling (#3210):** once the same phase step has failed 3 "Fix and retry" attempts, do NOT re-present the options — escalate to a terminal `needs_human` halt: display "Phase ${PHASE_NUM} ⛔ ${PHASE_NAME} — needs_human", list the unmet items (the blocker description from each attempt), raise it as a blocker (`specforge gsd raise-blocker "needs_human: resolve blocker, then /gsd:autonomous --from ${PHASE_NUM}" --phase "$MILESTONE/${PHASE_NUM}" || exit 1`), and stop autonomous mode with the standard stopped-summary banner. A blocker that survives 3 fix attempts is an operator gate, not an executable gap.

**On "Skip this phase":** Log "Phase ${PHASE_NUM} ⏭ ${PHASE_NAME} — Skipped by user" and proceed to iterate.

**On "Stop autonomous mode":** Display progress summary:

```
### GSD ► AUTONOMOUS ▸ STOPPED

 Completed: {list of completed phases}
 Skipped: {list of skipped phases}
 Remaining: {list of remaining phases}

 Resume with: /gsd:autonomous ${ONLY_PHASE ? "--only " + ONLY_PHASE : "--from " + next_phase}${TO_PHASE ? " --to " + TO_PHASE : ""}
```

</step>

</process>

<success_criteria>
- [ ] All incomplete phases executed in order (smart discuss → ui-phase → plan → execute → ui-review each)
- [ ] Smart discuss auto-decides reversible technical questions and asks the rest
- [ ] Progress banners displayed between phases
- [ ] Execute-phase runs without a transition step: autonomous manages transitions
- [ ] Post-execution verification reads VERIFICATION.md and routes on status
- [ ] Passed verification → automatic continue to next phase
- [ ] Human-needed verification → user prompted to validate or skip
- [ ] Gaps-found → user offered gap closure, continue, or stop
- [ ] Gap closure limited to 1 retry (prevents infinite loops)
- [ ] Plan-phase and execute-phase failures route to handle_blocker
- [ ] The milestone's phases re-read after each phase (catches inserted phases)
- [ ] Open blockers checked before each phase
- [ ] Blockers handled via user choice (retry / skip / stop)
- [ ] Final completion or stop summary displayed
- [ ] After all phases complete, lifecycle step is invoked (not manual suggestion)
- [ ] Lifecycle transition banner displayed before audit
- [ ] Audit invoked via Skill(skill="gsd-audit-milestone")
- [ ] Audit result routing: passed → auto-continue, gaps_found → user decides, tech_debt → user decides
- [ ] Audit technical failure (no file/no status) routes to handle_blocker
- [ ] Complete-milestone invoked via Skill() with ${milestone_version} arg
- [ ] Cleanup invoked via Skill() — internal confirmation is acceptable (CTRL-01)
- [ ] Final completion banner displayed after lifecycle
- [ ] Progress bar uses phase number / total milestone phases (not position among incomplete), with fallback display when phase numbers exceed total
- [ ] Smart discuss documents relationship to discuss-phase with CTRL-03 note
- [ ] Frontend phases get UI-SPEC generated before planning (step 3a.5) if not already present
- [ ] Frontend phases get UI review audit after successful execution (step 3d.5) if UI-SPEC exists
- [ ] UI phase and UI review respect workflow.ui_phase and workflow.ui_review config toggles
- [ ] UI review is advisory (non-blocking) — phase proceeds to iterate regardless of score
- [ ] `--only N` restricts execution to exactly one phase
- [ ] `--only N` skips lifecycle step (audit/complete/cleanup)
- [ ] `--only N` exits cleanly after single phase completes
- [ ] `--only N` on already-complete phase exits with message
- [ ] `--only N` handle_blocker resume message uses --only flag
- [ ] `--to N` stops execution after phase N completes (halts at iterate step)
- [ ] `--to N` filters out phases with number > N during discovery
- [ ] `--to N` displays "Stopping after phase N" in startup banner
- [ ] `--to N` on already completed target exits with "already completed" message
- [ ] `--to N` compatible with `--from N` (run phases from M to N)
- [ ] `--to N` handle_blocker resume message preserves --to flag
- [ ] `--to N` skips lifecycle when not all milestone phases complete
- [ ] `--interactive` runs discuss inline via gsd-discuss-phase (asks questions, waits for user)
- [ ] `--interactive` dispatches plan and execute as background agents on Codex (the only runtime where a backgrounded agent can nest subagents); runs them inline on all other runtimes
- [ ] `--interactive` enables pipeline parallelism (discuss Phase N+1 while Phase N builds) on Codex; phases run sequentially on all other runtimes
- [ ] `--interactive` main context only accumulates discuss conversations on Codex (on all other runtimes, inline plan/execute also accumulate)
- [ ] `--interactive` waits for background agents before post-execution routing
- [ ] `--interactive` compatible with `--only`, `--from`, and `--to` flags
- [ ] `--converge` routes planning through `gsd-plan-review-convergence`
- [ ] `--converge` is the one convergence flag: the host refuses `--cross-ai`
- [ ] `--converge` overrides `workflow.plan_review_convergence=false` for the run — the dispatch carries `--override-gate`, which the convergence workflow's §1.5 gate honors (#4600)
- [ ] `--converge` forwards no reviewer selector and no `--max-cycles`: the convergence workflow takes its own reviewer and cycle defaults
- [ ] Default autonomous planning remains `gsd-plan-phase` when convergence is not requested
</success_criteria>
