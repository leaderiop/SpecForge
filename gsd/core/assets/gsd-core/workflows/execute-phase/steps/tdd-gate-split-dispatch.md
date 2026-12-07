<!-- Ported from gsd-core v1.24.0 gsd-core/workflows/execute-phase/steps/tdd-gate-split-dispatch.md, MIT, Copyright (c) 2026 Open GSD; see gsd/core/LICENSE-GSD -->
# TDD gate split dispatch (#4696)

Apply response_language to all user-facing prose — narration between tool calls, status
updates, progress notes, and findings included; preserve code, paths, and identifiers.

A `type: tdd` plan normally runs as ONE executor dispatch. When `model_overrides` gives its RED gate and
its GREEN/REFACTOR gates different models, the plan instead runs as TWO sequential dispatches: a RED
dispatch, then a GREEN/REFACTOR dispatch, each on its own model. This file has two parts, both run from
`sequential-root-pin.md` for each plan in step 3 (`@gsd/core` has no step 2.5: every plan is dispatched in
sequential mode): **Part 1** decides, **Part 2** dispatches.

## Contract

- The two gate models are the settings `model_overrides.<executor-type>.tdd-red` and
  `model_overrides.<executor-type>.tdd-green-refactor` (upstream's `<executor-type>:tdd-red` keys: a setting's
  key segment takes no `:`, and the import of a GSD config writes them in this form). A gate whose setting is unset or
  blank uses the routed executor's own model (`model_overrides.<executor-type>`, which `model_profile` presets
  for `gsd-executor` from the profile; a routed executor with no entry uses its own model). An entry of
  `inherit` is a real value: that gate runs on the session's model (`model=` omitted). With neither entry set
  the two models are equal and nothing splits.
- A plan splits only when ALL of these hold: `TDD_MODE` is `true`; the plan's `type` is `tdd`; the plan
  declares no `executor_runtime`; every model read succeeded; and the two gate models differ (`inherit`
  and empty count as the same model).
- Any other case is a single dispatch, byte-identical to before. A failed read is never a split.
- A split plan runs in this checkout, like every plan here: GREEN starts from the RED commit, and
  `sequential-root-pin.md` serializes it against the rest of the wave.

## Part 1 — Decide (run for each plan in step 3, after the TDD-applicability resolution)

`plan_id`, `TDD_MODE` and `EXECUTOR_TYPE` (from `per-plan-executor-routing.md`) are in scope.

```bash
# the commands below are specforge commands: there is no launcher to define
TDD_GATE_SPLIT=false; TDD_RED_MODEL=""; TDD_GREEN_MODEL=""
TDD_MODE=${TDD_MODE:-false}   # the loop capability is not part of @gsd/core: --tdd is read from the arguments
TDD_PLAN_TYPE=$(specforge query "$plan_id" --depth 0 --pick '.nodes[0].fields.type' 2>/dev/null || echo "")
TDD_PLAN_RUNTIME=$(specforge query "$plan_id" --depth 0 --pick '.nodes[0].fields.executor_runtime' 2>/dev/null || echo "")
if [ "$TDD_MODE" = "true" ] && [ "$TDD_PLAN_TYPE" = "tdd" ]; then
  if [ -n "$TDD_PLAN_RUNTIME" ]; then
    echo "note: plan ${plan_id} keeps a single dispatch: executor_runtime plans do not split TDD gates." >&2
  else
    # One model per gate: the setting's value, empty when the key is unset (that gate then uses the executor's own model).
    tdd_gate_model() {
      specforge settings --extension @gsd/core --pick ".extensions[0].settings[name=model_overrides.$1].value"
    }
    # An empty model and `inherit` both mean "omit model=", so they are the same model.
    tdd_norm_model() {
      if [ -z "$1" ]; then echo inherit; else echo "$1"; fi
    }
    tdd_same_model() {
      [ "$(tdd_norm_model "$1")" = "$(tdd_norm_model "$2")" ]
    }
    if TDD_BASE=$(tdd_gate_model "${EXECUTOR_TYPE:-gsd-executor}") \
      && TDD_RED_KEY_MODEL=$(tdd_gate_model "${EXECUTOR_TYPE:-gsd-executor}.tdd-red") \
      && TDD_GREEN_KEY_MODEL=$(tdd_gate_model "${EXECUTOR_TYPE:-gsd-executor}.tdd-green-refactor"); then
      TDD_RED_MODEL="${TDD_RED_KEY_MODEL:-$TDD_BASE}"
      TDD_GREEN_MODEL="${TDD_GREEN_KEY_MODEL:-$TDD_BASE}"
      if ! tdd_same_model "$TDD_RED_MODEL" "$TDD_GREEN_MODEL"; then
        TDD_GATE_SPLIT=true
      fi
    else
      echo "note: plan ${plan_id} could not read its TDD gate models, so it keeps a single dispatch." >&2
      TDD_RED_MODEL=""; TDD_GREEN_MODEL=""
    fi
  fi
fi
printf 'TDD_GATE_SPLIT=%s\nTDD_RED_MODEL=%s\nTDD_GREEN_MODEL=%s\n' "$TDD_GATE_SPLIT" "$TDD_RED_MODEL" "$TDD_GREEN_MODEL"
```

When `TDD_GATE_SPLIT` is `true`, keep it with the plan's decision (`plan_id → TDD_GATE_SPLIT`, `TDD_RED_MODEL`,
`TDD_GREEN_MODEL`) and follow Part 2. When it is `false`, the rest of this file does not apply: the plan's
dispatch and its model are exactly what they were.

## Part 2 — Dispatch (run in step 3, for a plan kept as `TDD_GATE_SPLIT=true`)

The plan is in Sequential mode, so follow step 3's Sequential-mode instructions for BOTH dispatches below:
run `sequential-root-pin.md`, and embed the `<sequential_execution>` and `<project_root_pin>` blocks. Both
dispatches are foreground: do not set `run_in_background`, because the second dispatch needs the first one's commit.

1. **Resume check.** Before the RED dispatch, run the RED-commit lookup of `gsd-core/references/tdd.md` ("Executor Gate
   Validation", the first `specforge git log` command) with `PHASE` and `PLAN` set to this plan's numbers. If it
   already prints a RED commit and the plan has no summary yet, the RED gate already ran (a resumed plan): skip
   straight to step 4.
2. **RED dispatch.** Emit the plan-start heartbeat, then dispatch step 3's sequential `Agent()` prompt with `model`
   set to `TDD_RED_MODEL` (omit `model=` when it is `inherit` or empty, the existing rule), add
   `gsd-core/references/tdd-gate-dispatch.md` to the embedded `<execution_context>` list, and add the line
   `TDD_GATE=red` to the `<objective>`. Change three things in that prompt: drop the sentence that asks for the
   summary from the `<objective>`; drop the `REQUIRED ORDER` summary line from `<sequential_execution>`; and replace
   `<success_criteria>` with exactly `- [ ] The failing test is committed with the RED commit scope` and
   `- [ ] The RED evidence verdict is reported`. The prompt must ask for no summary and no plan close.
3. **Verify the RED dispatch.** After it returns, run the same RED-commit lookup. Halt this plan, start no GREEN
   dispatch and surface the executor's report when any of these holds: the lookup prints nothing; the report carries a
   RED halt (`INVALID_RED`, or the test passed before any implementation); the plan has a summary; or an
   implementation commit for the plan exists. A halted plan follows the wave's normal failure handling.
4. **GREEN/REFACTOR dispatch.** Dispatch the same sequential prompt again with `model` set to `TDD_GREEN_MODEL` (same
   omit rule), `gsd-core/references/tdd-gate-dispatch.md` embedded, and the line `TDD_GATE=green-refactor`. Keep the
   sequential prompt's summary and plan-close success criteria: this dispatch finishes the plan.
5. **Continue as usual.** The wave's spot-checks and summary handling use the second dispatch's result, exactly as
   they use a single dispatch's.

Add nothing about checkpoints or auto-approval to either prompt (#3370).
