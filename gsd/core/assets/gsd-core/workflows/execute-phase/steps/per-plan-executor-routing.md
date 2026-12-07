<!-- Ported from gsd-core v1.24.0 gsd-core/workflows/execute-phase/steps/per-plan-executor-routing.md, MIT, Copyright (c) 2026 Open GSD; see gsd/core/LICENSE-GSD -->
# Per-plan executor routing (#1689)

Run for each plan, immediately before its `Agent()` dispatch in step 3. Sets
`EXECUTOR_TYPE` so a plan can opt into a specialist executor instead of the
default `gsd-executor`. `plan_id` (the current plan's id, a line of
`PLAN_INDEX`) and `PHASE_NUMBER` are in scope.

## Contract

- Default: `EXECUTOR_TYPE="gsd-executor"` — byte-identical to pre-#1689 dispatch.
- A plan opts into a specialist by its `agent_hint` field (the plan entity's
  `agent_hint`; absent when unset).
- When routing is enabled AND the hint is non-empty AND the named agent resolves
  on the active runtime, `EXECUTOR_TYPE` becomes the hint. Otherwise it stays
  `gsd-executor`.
- The resolved `EXECUTOR_TYPE` is used as `subagent_type` in BOTH worktree and
  sequential dispatch (sequential reuses the worktree-mode `Agent()` template).
- `EXECUTOR_MODEL` follows the routed executor (#6213). An installed agent carries its own model, the routed
  one as `gsd-executor`, so nothing is resolved: the block prints `EXECUTOR_MODEL` empty with
  `EXECUTOR_MODEL_SOURCE=init`, and the orchestrator keeps execute-phase's model rule unchanged and ignores the
  empty `EXECUTOR_MODEL`.
- A hint naming a GSD non-executor role (for example `gsd-verifier`, any agent of `@gsd/core`'s roster but
  `gsd-executor`) is refused with a warning: `EXECUTOR_TYPE` stays `gsd-executor`. So is a hint that is no agent
  name (it holds a `/`, a space, or starts with `.`).
- Effort comes from the agent's own frontmatter; no `effort=` is passed.
- A plan's `executor_runtime: <id>` is informational: no cross-runtime dispatch exists (ADR 0394 D16), so the
  plan takes this block's host dispatch like any other.

## Resolution

```bash
# the commands below are specforge commands: there is no launcher to define
# Default-on; opt out with: specforge settings set workflow.agent_hint_routing false
AGENT_HINT_ROUTING="{{setting:workflow.agent_hint_routing|true}}"   # workflow.agent_hint_routing (the settings)

RUNTIME="{{setting:runtime|@host}}"   # runtime (the settings): whose agent directory holds the installed agents

EXECUTOR_TYPE="gsd-executor"
if [ "${AGENT_HINT_ROUTING:-true}" != "false" ]; then
  PLAN_HINT=$(specforge query "$plan_id" --depth 0 --pick '.nodes[0].fields.agent_hint') || PLAN_HINT=""
  case "$PLAN_HINT" in
    ""|gsd-executor) ;;
    gsd-advisor-researcher|gsd-assumptions-analyzer|gsd-doc-classifier|gsd-doc-synthesizer|gsd-integration-checker|gsd-nyquist-auditor|gsd-pattern-mapper|gsd-phase-researcher|gsd-plan-checker|gsd-planner|gsd-project-researcher|gsd-research-synthesizer|gsd-roadmapper|gsd-verifier)
      echo "warning: plan $plan_id's agent_hint '$PLAN_HINT' names a GSD role, not an executor: gsd-executor runs it" >&2 ;;
    .*|*[!A-Za-z0-9._-]*)
      echo "warning: plan $plan_id's agent_hint '$PLAN_HINT' is no agent name: gsd-executor runs it" >&2 ;;
    *)
      case "$RUNTIME" in
        codex) AGENT_FILE=".codex/agents/$PLAN_HINT.toml" ;;
        cursor) AGENT_FILE=".cursor/agents/$PLAN_HINT.md" ;;
        *) AGENT_FILE=".claude/agents/$PLAN_HINT.md" ;;
      esac
      # installed on this runtime: its agent file in the project's agent directory or the user's
      if [ -f "$AGENT_FILE" ] || [ -f "$HOME/$AGENT_FILE" ]; then
        EXECUTOR_TYPE="$PLAN_HINT"
      else
        echo "note: plan $plan_id's agent_hint '$PLAN_HINT' is not installed on $RUNTIME ($AGENT_FILE): gsd-executor runs it" >&2
      fi ;;
  esac
fi

# #6213: the model follows the routed executor. The installed agent carries it, so nothing is resolved:
# EXECUTOR_MODEL_SOURCE=init keeps execute-phase's model rule.
EXECUTOR_MODEL=""
EXECUTOR_MODEL_SOURCE=init

# every plan dispatches through Agent() (sequential mode): a resolved hint is always routed

# The orchestrator reads these three lines and substitutes them into the Agent() template.
printf 'EXECUTOR_TYPE=%s\nEXECUTOR_MODEL=%s\nEXECUTOR_MODEL_SOURCE=%s\n' "$EXECUTOR_TYPE" "$EXECUTOR_MODEL" "$EXECUTOR_MODEL_SOURCE"
```

The resolution reads the **active runtime's agent directory** (project-local and
user-global, in the file form `specforge install` writes for the runtime: `.md` for
Claude Code and Cursor, `.toml` for Codex) and fails closed to `gsd-executor` when
the named agent does not resolve or on any error, so a missing or misspelled hint
never blocks dispatch.

## Scope

Routing applies to the `Agent()`-based dispatch (harness-worktree and sequential
modes). The `orchestrator-worktree` isolation backend spawns executors via a
separate process path that has no `subagent_type` and is not routed in this
release.

## Checkpoint gate rule (#3370)

Loaded with the routing resolution so the orchestrator reads it immediately
before composing each dispatch prompt, in every isolation mode.

On `checkpoint:human-verify` / `checkpoint:decision` tasks, `gate="blocking"`
(the default) is auto-approvable in auto-mode — that is the executor's own
`<checkpoint_protocol>` (`agents/gsd-executor.md`), and `checkpoints.md` (the
full gate table) is embedded in the dispatch `<execution_context>` verbatim.
Only `gate="blocking-human"` always surfaces to a human, regardless of
auto-mode. An unmet `<precondition>` checkpoint (executor step 0, `Blocked by:
Precondition not met` — unmet `user_setup` step, missing env var, absent
prior-phase artifact) reports `blocking-human` and therefore always surfaces
to a human, in every mode (#3210): the missing prerequisite is a fact only a
human can establish, not a verification step to rubber-stamp.

When composing the `Agent()` prompt, do NOT add text refusing or overriding
auto-approval for a `blocking` gate. Orchestrator-composed instructions that contradict the
executor's protocol win the executor's attention, stall autonomous runs at the
checkpoint, and defeat `_auto_chain_active`/auto-advance for the common case.
Executor-side gate semantics are already complete; compose nothing about gates
beyond what the template already embeds.
