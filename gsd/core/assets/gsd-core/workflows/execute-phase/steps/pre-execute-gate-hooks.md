<!-- Ported from gsd-core v1.24.0 gsd-core/workflows/execute-phase/steps/pre-execute-gate-hooks.md, MIT, Copyright (c) 2026 Open GSD; see gsd/core/LICENSE-GSD -->
# Execute:pre Capability Dispatch (execute:pre)

The whole execute:pre dispatch, extracted from the host's `discover_and_group_plans` step (#5848; the host file carries a frozen pre-phase-6 byte ceiling, #1168, so dispatch lives here). The host reaches this step once, after plan discovery and before the first plan is dispatched. For gates it mirrors `wave-post-gate-hooks.md`. The difference is what a block stops: here it stops the whole phase before any plan is dispatched (the phase's status is computed, so nothing records its start).

```bash
EXECUTE_PRE_HOOKS_JSON=$(for c in ai codebase ops security ui; do specforge gsd "$c-hooks" execute:pre --pick . 2>/dev/null || [ $? -eq 2 ] || echo "⚠ $c-hooks failed: its hooks are left out" >&2; done)   # one compact JSON answer per line, one per capability extension: its activeHooks / skippedHooks are those of every line, in order
```

Read the `activeHooks` of every line of `EXECUTE_PRE_HOOKS_JSON` in-context (do NOT pipe through a shell parser). When none is active, return to the host step silently.

**Contribution dispatch:** inject every `kind == "contribution"` fragment per @gsd-core/references/loop-hook-dispatch.md (skip when none).

**Step dispatch:** dispatch every `kind == "step"` hook per @gsd-core/references/loop-hook-dispatch.md. A step never blocks. ⚠ Validate `ref.command` in-context before any shell use.

## Gate evaluation

⚠ **Validate `check` before shell use** (third-party manifest input; wherever `${hook.check.query}` appears, write the dot-normalized query, each `.` as `-`, and validate and pass that same value) — `gsd-core/references/loop-hook-dispatch.md` § `gate`.

**For each active entry where `kind == "gate"`** (process in array order), run the gate's own verb:

When `check.query` is set (a named-query gate):

```bash
# the commands below are specforge commands: there is no launcher to define
GATE_VERB='{the validated, dot-normalized check.query}'   # the gate's own verb, declared by its capability extension; unquoted below: a validated multi-word query word-splits
GATE_RESULT=$(specforge gsd $GATE_VERB "$PHASE_ID" --format json) && CHECK_EXIT=0 || CHECK_EXIT=$?
```

When `check.predicate` is set (a predicate gate), the phase is `PHASE_ID`:

```bash
# the commands below are specforge commands: there is no launcher to define
GATE_VERB='{hook.capId}-gate'   # the capability's own gate verb evaluates the predicate it declares (`security-gate` for `security`); the capId is validated as a query is
GATE_RESULT=$(specforge gsd $GATE_VERB "$PHASE_ID" --format json) && CHECK_EXIT=0 || CHECK_EXIT=$?
```

The gate's answer is its verb's JSON, `{block, message, …}`. A verb no loaded extension declares exits non-zero (an unknown `gsd` command is refused), and so does a gate that could not look (`69`): a check-command failure, routed by `onError`, never a verdict. `specforge check` is never a gate's verdict: it answers the project's diagnostics, with no `block`, and exits 1 on any unrelated spec error.

**Step 1 — did the CHECK COMMAND itself succeed?**

If the check command failed (non-zero `CHECK_EXIT`, empty output, or unparseable JSON):
- `onError == "halt"` → treat as a fatal error: HALT the phase, do NOT dispatch any plan, and surface: `⚠ Gate check command failed ({hook.capId}): command error. Resolve before continuing.`
- `onError == "skip"` → log a warning and continue to the next hook. Do NOT read `GATE_RESULT.block`.

**Step 2 — read `GATE_RESULT.block` (boolean).** This step is only reached when the command succeeded.

- **Blocking gate (`hook.blocking == true`) AND `GATE_RESULT.block == true`:** HALT — do NOT dispatch any plan, and present:

  ```
  ⚠ Phase {PHASE_NUMBER} execution blocked by capability gate ({hook.capId}): {GATE_RESULT.message}
  Resolve before re-running /gsd:execute-phase.
  ```

  This halt is **not** bypassed by `onError` — `onError` only covers command errors (step 1 above), not the gate's block decision.

- **Non-blocking gate (`hook.blocking == false`):** never halts. If `GATE_RESULT.block` is `true` (or non-empty `message`), print "⚠ {hook.capId} advisory (phase {PHASE_NUMBER}): {GATE_RESULT.message}" and continue. If block `false` and no `message`: continue silently.

- **Blocking gate (`hook.blocking == true`) AND `GATE_RESULT.block == false`:** continue silently.

**When all active gates are processed without a blocking halt:** return to the host step and dispatch the plans.
