<!-- Ported from gsd-core v1.24.0 gsd-core/workflows/execute-phase/steps/wave-post-gate-hooks.md, MIT, Copyright (c) 2026 Open GSD; see gsd/core/LICENSE-GSD -->
# Wave-Post Gate Hook Evaluation (execute:wave:post)

Detail for the `kind == "gate"` dispatch at the execute:wave:post hook point, extracted from the host step 5.7 (#3606 — the host file carries a frozen pre-phase-6 byte ceiling, #1168; evaluation detail lives here).

⚠ **Validate `check` before shell use** (third-party manifest input; wherever `${hook.check.query}` appears, write the dot-normalized query, each `.` as `-`, and validate and pass that same value) — `gsd-core/references/loop-hook-dispatch.md` § `gate`.

**For each active entry where `kind == "gate"`** (process in array order), run the gate's own verb — a `predicate` gate (ADR-2008 / #2008) runs its capability's gate verb, which evaluates the predicate for the phase (shown in the second block below):

When `check.query` is set (a named-query gate):

```bash
# the commands below are specforge commands: there is no launcher to define
GATE_VERB='{the validated, dot-normalized check.query}'   # the gate's own verb, declared by its capability extension; unquoted below: a validated multi-word query word-splits
GATE_RESULT=$(specforge gsd $GATE_VERB "$PHASE_ID" --format json) && CHECK_EXIT=0 || CHECK_EXIT=$?
```

When `check.predicate` is set (a predicate gate), pass every phase value this step holds (`phase_dir` and `phase_number` from the init bundle) (#5290):

```bash
# the commands below are specforge commands: there is no launcher to define
GATE_VERB='{hook.capId}-gate'   # the capability's own gate verb evaluates the predicate it declares (`security-gate` for `security`); the capId is validated as a query is
GATE_RESULT=$(specforge gsd $GATE_VERB "$PHASE_ID" --format json) && CHECK_EXIT=0 || CHECK_EXIT=$?
```

The gate's answer is its verb's JSON, `{block, message, …}`. A verb no loaded extension declares exits non-zero (an unknown `gsd` command is refused), and so does a gate that could not look (`69`): a check-command failure, routed by `onError`, never a verdict. `specforge check` is never a gate's verdict: it answers the project's diagnostics, with no `block`, and exits 1 on any unrelated spec error.

**Step 1 — did the CHECK COMMAND itself succeed?**

If the check command failed (non-zero `CHECK_EXIT`, empty output, or unparseable JSON):
- `onError == "halt"` → treat as a fatal error: stop wave completion, do NOT proceed to step 5.8, and surface: `⚠ Gate check command failed ({hook.capId}): command error. Resolve before continuing.`
- `onError == "skip"` → log a warning and continue to the next hook. Do NOT read `GATE_RESULT.block`.

**Step 2 — read `GATE_RESULT.block` (boolean).** This step is only reached when the command succeeded.

- **Blocking gate (`hook.blocking == true`) AND `GATE_RESULT.block == true`:** HALT — stop wave completion, do NOT proceed to step 5.8, and present:

  ```
  ⚠ Wave {N} blocked by capability gate ({hook.capId}): {GATE_RESULT.message}
  Resolve before continuing to next wave.
  ```

  This halt is **not** bypassed by `onError` — `onError` only covers command errors (step 1 above), not the gate's block decision.

- **Non-blocking gate (`hook.blocking == false`):** never halts. If `GATE_RESULT.block` is `true` (or non-empty `message`), print "⚠ {hook.capId} advisory (wave {N}): {GATE_RESULT.message}", then:
  - If `GATE_RESULT.spawn_mapper == true` OR `GATE_RESULT.directive == "auto-remap"`: spawn `gsd-codebase-mapper` per `execute-phase/steps/codebase-drift-gate.md`; pass `--paths {GATE_RESULT.affected_paths}`. Continue regardless (wave NOT failed by remap failure).
  - Otherwise: continue after advisory.
  - If block `false` and no `message`: continue silently.

- **Blocking gate (`hook.blocking == true`) AND `GATE_RESULT.block == false`:** continue silently.

**When all active gates are processed without a blocking halt:** continue to step 5.8.
