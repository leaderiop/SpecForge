<!-- Ported from gsd-core v1.24.0 gsd-core/workflows/plan-phase/steps/plan-pre-dispatch.md, MIT, Copyright (c) 2026 Open GSD; see gsd/core/LICENSE-GSD -->
# Plan:Pre Generic Step and Gate Dispatch (#5982)

Implements @gsd-core/references/loop-hook-dispatch.md for `plan:pre`. Read the `activeHooks` of every line of `PLAN_PRE_HOOKS_JSON` in-context. This runs in **manual and auto-chain mode alike**, before the planner is spawned — a resolved hook is dispatched, never silently dropped.

**Dedicated sections.** These `capId`s own a `plan:pre` step or gate that a named section of `plan-phase.md` already runs with its own mode-specific behavior. Skip their `step` and `gate` entries here so none runs twice; dispatch **every other** active `step` and `gate`, first-party or third-party, in array order. (Contributions are injected at §5.55 and §8, not here.)

| capId | Section | What that section owns |
|---|---|---|
| `research` | §5 | the research step, behind §5's research decision |
| `drift` | §4.6 | the context-drift gate (§4.6) and the codebase-drift gate (§5.65), both non-blocking |
| `ui` | §5.6 | the `ui-phase` step and the `ui.plan-gate` gate (Branches 2–6) |
| `ai-integration` | §5.6 | the AI-integration step (pipeline: skill; manual: recommendation) |
| `pattern-mapper` | §7.8 | the pattern-mapper agent step, which needs the phase's research |
| `intel` | §7.9 | the `intel api-surface` command step, which sets `API_SURFACE_PATH` |

If no active `step` or `gate` remains after that, return to §5.6. Otherwise make sure the phase values the dispatch lines carry are set — §1 already read them from the phase, so each is only filled when empty:

```bash
# the commands below are specforge commands: there is no launcher to define
PHASE_NUMBER="${PHASE_NUMBER:-${PHASE_ID##*/}}"
PHASE_REQ_IDS="${PHASE_REQ_IDS:-$(specforge query "$PHASE_ID" --depth 0 --pick '.nodes[0].fields.requirements[]' --join ,)}"
PHASE_REQ_IDS="${PHASE_REQ_IDS:-TBD}"
AUTO_CHAIN="{{setting:workflow._auto_chain_active|}}"   # workflow._auto_chain_active (the settings)
AUTO_CHAIN="${AUTO_CHAIN:-false}"
```

## Steps

For each remaining active entry where `kind == "step"` (exactly one of `ref.skill`, `ref.agent`, `ref.command` is set):

- **`ref.skill`** → `Skill(skill="gsd-${ref.skill}", args="${PHASE}")`, appending `--auto` to `args` only when `AUTO_CHAIN` is `true`. Prepend `gsd-` to `ref.skill`.
- **`ref.agent`** → print `◆ Spawning ${ref.agent}... (runs in a subagent — no output until it returns; expected, not a freeze)`, then `Agent(prompt=filled_hook_fragment, subagent_type=ref.agent)` with the hook's `fragment.inline` as the prompt body, phase fields filled. The installed agent carries its own model, so no `model=` is passed.
- **`ref.command`** → validate it IN-CONTEXT before any shell use: the value must match `^[a-z][a-z0-9-]*( [a-z][a-z0-9-]*)*$`. Check it yourself — never by pasting it into a shell command to be tested there. A value that fails is a malformed manifest: record a warning naming the `capId`, skip it, continue. Only a value that passed is run, with the phase number appended, as @gsd-core/references/loop-hook-dispatch.md § `step` shows.

Wait for each result before the next hook. A step is advisory: on error record a warning naming the `capId` and continue, unless `onError == "halt"` — then surface the error and stop the plan-phase workflow.

## Gates

For each remaining active entry where `kind == "gate"`, in array order. ⚠ **Validate `check` before shell use** (third-party manifest input; `loop-hook-dispatch.md` § `gate`): replace every `.` in `check.query` with `-`, check that normalized value against `^[a-z][a-z0-9]*(-[a-z0-9]+)*( [a-z][a-z0-9]*(-[a-z0-9]+)*)*$` in-context, and write the dot-normalized query wherever `${hook.check.query}` appears. Pass `check.predicate` as one compact JSON value, never re-quoted into a shell string. A malformed check is routed per `onError` in step 1, never run.

When `check.query` is set (a named-query gate), the phase is `PHASE_ID`:

```bash
# the commands below are specforge commands: there is no launcher to define
GATE_VERB='{the validated, dot-normalized check.query}'   # the gate's own verb, declared by its capability extension; unquoted below: a validated multi-word query word-splits
GATE_RESULT=$(specforge gsd $GATE_VERB "$PHASE_ID" --format json) && CHECK_EXIT=0 || CHECK_EXIT=$?
```

When `check.predicate` is set (a predicate gate, ADR-2008), the phase is `PHASE_ID`:

```bash
# the commands below are specforge commands: there is no launcher to define
GATE_VERB='{hook.capId}-gate'   # the capability's own gate verb evaluates the predicate it declares (`security-gate` for `security`); the capId is validated as a query is
GATE_RESULT=$(specforge gsd $GATE_VERB "$PHASE_ID" --format json) && CHECK_EXIT=0 || CHECK_EXIT=$?
```

A gate carrying neither — including an `agentVerdict` check, which has no runner at `plan:pre` — cannot be evaluated here: record a warning naming the `capId` and treat it as a check-command failure in step 1, **never** as a silent pass.

The gate's answer is its verb's JSON, `{block, message, …}`. A verb no loaded extension declares exits non-zero (an unknown `gsd` command is refused), and so does a gate that could not look (`69`): a check-command failure, routed by `onError`, never a verdict. `specforge check` is never a gate's verdict: it answers the project's diagnostics, with no `block`, and exits 1 on any unrelated spec error.

**Step 1 — did the check command fail?** (malformed check, non-zero `CHECK_EXIT` including `69` UNAVAILABLE, empty output, or unparseable JSON — its `block` is not a verdict):
- `onError == "halt"` → surface `⚠ plan:pre gate check failed ({hook.capId})` with the error and stop the plan-phase workflow.
- otherwise → record a warning naming the `capId` and continue to the next gate.

**Step 2 — read `GATE_RESULT.block`:**
- `blocking == true` and `block == true` → output `⚠ Planning blocked by capability gate ({hook.capId}): {message}` (`check.message`, plus the result's own `message` when it has one) and **EXIT the plan-phase workflow. Do not spawn the planner.**
- `blocking == false` → advisory: surface the message when `block` is `true`, and continue.
- `block == false` → continue silently.

## Products for the planner (#5960)

A step dispatched above records what it produced as entities of the phase, so the planner reads it through its pack
(`specforge context gsd/planner`, which holds the phase's entities), and only when its step was active this run. No
file list is carried to the planner, so a `produces` name of the step is not collected here. A dedicated-section
capability's output reaches the planner through its own section.

When every remaining hook has been handled, return to §5.6.
