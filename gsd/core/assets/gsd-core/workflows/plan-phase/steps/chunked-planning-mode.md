<!-- Ported from gsd-core v1.24.0 gsd-core/workflows/plan-phase/steps/chunked-planning-mode.md, MIT, Copyright (c) 2026 Open GSD; see gsd/core/LICENSE-GSD -->
## 8.5. Chunked Planning Mode

**Skip if `CHUNKED_MODE` is `false`.**

Chunked mode splits the single planner run into a short outline run + N short per-plan
runs (~3–5 min each), committing each plan individually for crash resilience. Rerunning
`/gsd:plan-phase {N} --chunked` resumes from the last committed plan.

For recovering plans from a prior *non-chunked* run, use step 6's "Add more plans" or
proceed to `/gsd:execute-phase` — don't start a fresh chunked run over them.

Set `CHUNKED_PARALLEL` from config, here rather than in `plan-phase.md`, so the two extra
`specforge` calls it costs are paid only on a run that already reached this section (#3777) —
`CHUNKED_MODE` is `true` at this point, per the skip-check above. STRICT equality on `"true"`
is deliberate, matching `review.parallel_lanes` (#3034): a mistyped or non-canonical value
(`"1"`, `"yes"`, `"TRUE"`) gets the conservative behavior, and any tooling failure
(`config-get`/`dispatch-capacity` erroring or printing nothing) fails safe to serial — never the
opposite polarity, since firing concurrent Agent() dispatch is the risky direction here, not the
safe default. `dispatch-capacity` is the same negotiated dispatch-capability query
`quick-batch-dispatch.cts` already consults (#3673) — a host that declares no `maxConcurrency`
(reason `missing`/`undocumented`) resolves to the fail-closed floor of `1`, which degrades this
flag to serial regardless of the config value:
```bash
# the commands below are specforge commands: there is no launcher to define
CHUNKED_PARALLEL_CFG="{{setting:planning.chunked_parallel|false}}"   # planning.chunked_parallel (the settings)
DISPATCH_CAPACITY="1"   # dispatch capacity is not part of @gsd/core: run one agent at a time
CHUNKED_PARALLEL=false
if [[ "$CHUNKED_PARALLEL_CFG" == "true" ]] && [[ "${DISPATCH_CAPACITY:-1}" -gt 1 ]] 2>/dev/null; then
  CHUNKED_PARALLEL=true
fi
```

### 8.5.1 Outline Phase (outline-only mode, ~2 min)

**Resume detection:** If the outline file (below, a stable temp file of this milestone's phase) contains
the `## OUTLINE COMPLETE` marker (written by the outline agent — #2762), skip to 8.5.2.

```bash
MILESTONE=$(specforge query "$PHASE_ID" --depth 0 --pick '.nodes[0].fields.milestone') && [ -n "$MILESTONE" ] || exit 1; OUTLINE_FILE=$(specforge files temp --name "gsd-outline-${MILESTONE}-${PHASE_ID##*/}.md" --pick .path) || exit 1; echo "OUTLINE_FILE=$OUTLINE_FILE"
rc=0; specforge files search -q '^## OUTLINE COMPLETE' "$OUTLINE_FILE" || rc=$?
case "$rc" in 0) echo "OUTLINE_REUSE=true" ;; 1) echo "OUTLINE_REUSE=false" ;; *) echo "the outline could not be read" >&2; exit 1 ;; esac
# OUTLINE_REUSE=true: reuse the existing outline, skip to 8.5.2; another milestone's outline of this phase number has another name
```

Display:
```text
◆ Chunked mode: spawning outline planner... (runs in a subagent — no output until it returns, ~1–5 min; expected, not a freeze)
```

Spawn the planner in **outline-only** mode — it must write only the outline manifest, and no plan
entity:

**Dispatch/wait gate — `PLANNER_STALL_DETECTION_ENABLED` (config key `planner.stall_detection_enabled`, resolved in `plan-phase/steps/stall-detection-helpers.md`):**
- **`true` (default):** use `run_in_background=true` in the Agent() call below, then run the outline watch cycle after it (it watches the outline, the one file this planner writes).

```javascript
Agent(
  prompt="{same planning_context as step 8, plus:}

  **Chunked mode: outline-only.**
  Write no plan entity in this Task.
  Write only: {OUTLINE_FILE}

  The outline must be a markdown table with columns:
  Plan ID | Objective | Wave | Depends On | Requirements

  End the file with a final line `## OUTLINE COMPLETE` — §8.5.1's resume-check greps
  the file for it, so it MUST be written here, not just returned.
  Return: ## OUTLINE COMPLETE with plan count.",
  subagent_type="gsd-planner",
  model="{planner_model}",
  description="Outline Phase {X} (chunked)",
  run_in_background=true
)
```

**ORCHESTRATOR RULE — ALL RUNTIMES (when `PLANNER_STALL_DETECTION_ENABLED` is `true`):** repeat the outline watch cycle until the outline planner's real return arrives: its final message, with a line starting `## OUTLINE COMPLETE` -> `marker_received`; a quiet cycle once the cycles add up to `planner.stall_threshold_minutes` -> `stalled`.

- **`false`:** issue the same Agent() call but omit `run_in_background`; await its ordinary runtime-native completion and consume the real returned result. Skip the watch cycle entirely and treat a recognized `## OUTLINE COMPLETE` return exactly like `marker_received`; empty or unrecognized returns keep the existing Retry/Stop path.

Handle return:
- **`marker_received`:** Read `$OUTLINE_FILE`, extract plan list. Continue to 8.5.2.
- **`stalled` / any other return or empty:** Display error. Offer: 1) Retry outline, 2) Stop.

### 8.5.2 Per-Plan Tasks (single-plan mode, ~3-5 min each)

Plans are dispatched **wave by wave**, in ascending Wave order (a blank/missing Wave value on a
row is treated as Wave `1` — see §8.5.1's example table). Within one Wave, dispatch is either
serial (today's behavior, always used when `CHUNKED_PARALLEL` is `false`) or concurrent
(`CHUNKED_PARALLEL` is `true` — resolved above from `planning.chunked_parallel` gated on
`dispatch-capacity`, #3777). A Wave containing only one runnable entry always takes the serial
path regardless of `CHUNKED_PARALLEL` — there is nothing to batch.

**For each Wave, in order:**

1. **Collect this wave's Plan IDs**: walk the outline in its order and keep the Plan ID of each
   row whose Wave is this one, the first time it appears. A Plan ID the outline repeats would
   otherwise start two Agent() calls on one plan at once (`review.md` guards `DISPATCH_SLUGS` the same way, #3034):
   ```bash
   # Rewrapped through unquoted command substitution, not consumed as a bare
   # `$WAVE_PLAN_IDS`: bash word-splits an unquoted scalar on IFS by default,
   # but zsh does not, so a bare re-split collapses every Plan ID onto one
   # iteration under zsh (gsd-core#4109 — same fix review.md's DISPATCH_SLUGS
   # loop already applies). Unquoted `$(...)` re-splits identically under
   # both shells regardless of `SH_WORD_SPLIT`.
   BATCH_PLAN_IDS=""
   for PLAN_ID in $(printf '%s' "$WAVE_PLAN_IDS"); do
     case " $BATCH_PLAN_IDS " in
       *" $PLAN_ID "*) continue ;;
     esac
     BATCH_PLAN_IDS="$BATCH_PLAN_IDS $PLAN_ID"
   done
   ```
   `WAVE_PLAN_IDS` is the space-separated Plan ID list for this Wave, in outline row order — the
   orchestrator (already reading the outline table to extract plan entries, per §8.5.1) populates
   it directly from the table before this block runs.

2. **Resume check, per entry:** for each `plan_id` in `BATCH_PLAN_IDS`, skip it (remove it from
   this batch's runnable set) if its plan entity `$PHASE_ID/{plan_id}` exists (recorded once valid) —
   UNLESS `--reviews` is set, whose purpose is to REPLAN with review feedback (§6), so existing
   plans are overwritten, not skipped (#2762). Unchanged from before this change, applied per entry
   before dispatch rather than immediately before each individual spawn:
   ```bash

   PLAN_ENTITY="${PHASE_ID}/${plan_id}"   # the plan entity: an unknown id is refused (exit 1)
   if specforge query "$PLAN_ENTITY" --depth 0 --pick '.nodes[0].id' >/dev/null 2>&1 && [ "${REVIEWS:-false}" != true ]; then
     : # resume safety — skip this plan, remove from the batch's runnable set — NOT under --reviews (replan)
   fi
   ```
   If every entry in the Wave is resumed (runnable set empty), skip straight to the next Wave —
   nothing to dispatch, nothing to wait on.

3. Display:
   ```text
   ◆ Chunked mode: planning {plan_id} ({k}/{N})... (runs in a subagent — no output until it returns, ~1–5 min; expected, not a freeze)
   ```
   Serial dispatch (`CHUNKED_PARALLEL` is `false`, or the runnable set has exactly one entry):
   print one line per plan, immediately before that plan's own Agent() call, exactly as before.
   Concurrent dispatch: print one line per plan in the runnable set, immediately before issuing
   the batch's Agent() calls together.

4. Spawn the planner in **single-plan** mode — it must write exactly one plan entity. The prompt
   is unchanged per plan; what changes is whether the runnable set's Agent() calls are issued one
   at a time (serial) or together in one message (concurrent, every call still carrying
   `run_in_background=true` exactly as today when `PLANNER_STALL_DETECTION_ENABLED` (config key `planner.stall_detection_enabled`) is `true`
   (default)):
   ```javascript
   Agent(
     prompt="{same planning_context as step 8, plus:}

     **Chunked mode: single-plan.**
     Write exactly ONE plan: the plan entity `{phase_id}/{plan_id}`, with the plan edit of `<plan_format>`
     holding this plan alone.
     While a later plan of the outline is not written, the call reports `gsd/E301` or `gsd/E310` and is
     written, not refused. Return ## PLAN BLOCKED with the codes only when the call is refused.
     Plan to write: {plan_id} — {objective}
     Wave: {wave} | Depends on: {depends_on}
     Phase requirement IDs to cover in this plan: {plan_requirements}

     Return: ## PLAN COMPLETE with the plan ID.",
     subagent_type="gsd-planner",
     model="{planner_model}",
     description="Plan {plan_id} (chunked {k}/{N})",
     run_in_background=true
   )
   ```
   **Serial dispatch:** issue one Agent() call, wait for it (step 5), verify and commit it
   (steps 6-7), THEN move to the next entry in the runnable set — byte-identical to the
   pre-#3777 loop.
   **Concurrent dispatch:** issue every runnable entry's Agent() call together, in this one
   message, before waiting on any of them.

5. **ORCHESTRATOR RULE — ALL RUNTIMES, per batch (when `PLANNER_STALL_DETECTION_ENABLED` is `true`):** for every entry dispatched in this round,
   repeat the watch cycle, one for the whole batch, until each waiting entry's real return arrives: its
   final message, with a line starting `## PLAN COMPLETE` -> `marker_received`, or `## PLAN BLOCKED` ->
   `blocked` (a return like the first: no further cycle for that entry); a quiet cycle once the cycles add up
   to `planner.stall_threshold_minutes` -> `stalled`, for THAT entry. Serial dispatch waits on one entry at a
   time (unchanged).
   Concurrent dispatch waits on every entry issued in step 4 before proceeding — this is the
   "per-batch" join the config makes possible: nothing in step 6 runs until every plan dispatched
   this round has reached `marker_received`, `blocked` or `stalled`. A `blocked` or `stalled` entry falls
   into step 8's recovery for that one plan; it does not block verifying/committing sibling entries
   in the same batch that already reached `marker_received`.

   - **`false`:** when `PLANNER_STALL_DETECTION_ENABLED` is `false`, omit `run_in_background`
     from every call, skip the watch cycle, and await each real returned result through the
     ordinary runtime-native completion mechanism. A concurrent batch still issues the runnable
     calls together and awaits all of their ordinary results before step 6. Treat each recognized
     `## PLAN COMPLETE` return exactly like `marker_received` and each `## PLAN BLOCKED` return like
     `blocked`; empty or unrecognized returns keep step 8's Retry/Stop path. This is never
     fire-and-forget.

6. **Verify disk, per entry:** check the plan entity `{phase_id}/{plan_id}` exists (`specforge query`) for each entry that
   reached `marker_received`. Unchanged per-plan check.

7. **Commit, per entry, in outline row order (not completion order):** for each verified entry —
   never one combined commit for the batch — preserving crash resilience: an interrupt mid-batch
   leaves every already-verified entry committed, exactly as a mid-loop interrupt did before this
   change.
```bash
specforge git commit --add spec -m "docs(${PADDED_PHASE}): plan ${plan_id} (chunked)" && specforge collect --runner gsd-git --yes
```

8. **Recovery:** an entry that is `stalled` in step 5, or whose plan is missing in step 6, offers
   1) Retry, 2) Stop — scoped to that one plan. Sibling entries in the same batch that already
   verified and committed keep their commits either way; only the failed/stalled plan is retried
   or the run stopped. A `blocked` entry (its `## PLAN BLOCKED` names the codes of a refused call,
   which wrote nothing; `gsd/E301` and `gsd/E310` never block, since a later plan settles them)
   offers instead 1) Retry, with the codes in the planner's prompt,
   2) Plan the rest of the phase in one run, 3) Stop. Option 2 is step 8's single planner spawn with
   `CHUNKED_MODE` false, whose prompt names the plans the graph already holds
   (`specforge query "$PHASE_ID" --kinds plan --pick '.nodes[kind=plan].id'`): its plan edit
   creates every plan the outline still lists and none of those, since an id that exists is refused
   as a conflict. The plans already committed stay.

   A run stopped before the outline's last plan leaves the phase half-planned: the `gsd/E301` and
   `gsd/E310` its plans reported stay in the repository, `check` fails on them, and the gate of
   `/gsd-execute-phase` refuses the phase until the rest is planned (this mode again, whose resume
   skips the plans that exist, or option 2).

Move to the next Wave only once every entry in the current Wave is committed or the run was
stopped. After every Wave's plans are written and committed, treat this as `## PLANNING COMPLETE`
and continue to step 9.
