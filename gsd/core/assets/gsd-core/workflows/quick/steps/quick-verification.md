<!-- Ported from gsd-core v1.24.0 gsd-core/workflows/quick/steps/quick-verification.md, MIT, Copyright (c) 2026 Open GSD; see gsd/core/LICENSE-GSD -->
**Step 6.5: Verification (only when `$VALIDATE_MODE`)**

Skip this step entirely if NOT `$VALIDATE_MODE`.

Display banner:
```
### GSD ► VERIFYING RESULTS

◆ Spawning verifier... (runs in a subagent — no output until it returns, ~1–5 min; expected, not a freeze)
```

**The verifier's contributions (#6349, #5984).** Capability rules addressed to this verifier: the active
`contribution` hooks with `into: verifier` at execute:post. Advisory: any failure leaves the prompt without them and
never blocks verification.

```bash
VERIFIER_HOOKS_JSON=$(for c in ai codebase ops security ui; do specforge gsd "$c-hooks" execute:post --pick . 2>/dev/null || [ $? -eq 2 ] || echo "⚠ $c-hooks failed: its hooks are left out" >&2; done)   # one compact JSON answer per line, one per capability extension
VERIFIER_CONTRIBUTIONS=""   # composed in-context from VERIFIER_HOOKS_JSON, below
```

Read the `activeHooks` of every line of `VERIFIER_HOOKS_JSON` in-context (do NOT pipe it through a shell parser) and
keep each hook with `kind == "contribution"`, `into == "verifier"` and a non-empty string `fragment.inline`. A literal
closing tag inside a fragment is escaped (`</capability_verifier_rules>` becomes `<\/capability_verifier_rules>`) so
third-party text cannot end the block early. When any is kept, set `VERIFIER_CONTRIBUTIONS` to
`<capability_verifier_rules>`, a newline, the fragments joined by a blank line, a newline and
`</capability_verifier_rules>`; otherwise it stays empty. An empty or unparseable line contributes nothing.

```
Agent(
  prompt="Verify quick task goal achievement.
Task directory: ${QUICK_DIR}
Task goal: ${DESCRIPTION}

<required_reading>
- `specforge query ${quick_id} --depth 1 --format context` (Plan)
</required_reading>

${AGENT_SKILLS_VERIFIER}

${VERIFIER_CONTRIBUTIONS}

Check must_haves against actual codebase. Record a verdict on each truth of plan ${quick_id}, as your Record the verdicts step says: the verification's status is computed from them.",
  subagent_type="gsd-verifier",
  model="{verifier_model}",
  description="Verify: ${DESCRIPTION}"
)
```

> **ORCHESTRATOR RULE — CODEX RUNTIME**: After calling Agent() above, stop working on this task immediately. Do not read more files, edit code, or run tests related to this task while the subagent is active. Wait for the subagent to return its result. This prevents duplicate work, conflicting edits, and wasted context. Only resume when the subagent result is available.

Read verification status via the canonical query (frontmatter-anchored, and total over its input space):
```bash
# the commands below are specforge commands: there is no launcher to define
STATUS=$(specforge query "${quick_id}" --kinds verification --pick '.nodes[kind=verification].fields.status') || { echo "the verification of this task was refused — see the error above." >&2; exit 1; }; STATUS=${STATUS%%$'\n'*}; STATUS=${STATUS:-pending}
```

`--pick` prints the bare value, so this path needs **no JSON tool**. That is deliberate: #2589
established that a field read piped through jq yields an **empty** variable with no diagnostic on any
machine without jq — the default on Windows/Git-Bash — which here would route a perfectly good
`passed` verification into the recovery arm below.

Route on `$STATUS` and store the display string as `$VERIFICATION_STATUS` (consumed by the quick index row and the completion banner).

The query is **total** over the closed VerificationStatus set (#5118): beyond the verifier's own statuses it can also return `missing` (the plan has no verification yet, or its verification no status), `stale` (the covered inputs changed after the verifier ran), `unparseable` or `phase_dir_not_found`. A report `status` outside `passed | gaps_found | human_needed` is not a status at all: the query exits non-zero with the reason on stderr, and the fence above stops. Which status wins when more than one applies is the query's own precedence, not this table's concern — every non-verifier status lands in the same arm here. That arm is reachable in normal operation and must never be dropped.

| `$STATUS` | Action |
|--------|--------|
| `passed` | Store `$VERIFICATION_STATUS = "Verified"`, continue to step 7 |
| `human_needed` | Display items needing manual check, store `$VERIFICATION_STATUS = "Needs Review"`, continue |
| `gaps_found` | Display gap summary, offer: 1) Re-run executor to fix gaps, 2) Accept as-is. Store `$VERIFICATION_STATUS = "Gaps"` |
| anything else — `missing`, `stale`, `unparseable`, `phase_dir_not_found` | Do **not** improvise a result. Report that verification produced no usable status, naming `$STATUS`, then offer: 1) Re-run the verifier, 2) Accept as-is without verification. Store `$VERIFICATION_STATUS = "Unverified (${STATUS})"` |

> **Why the status only, and not `next_action` / `next_command`.** The query projects those two for the
> phase pipeline: they name `execute-phase`, `/gsd:plan-phase --gaps` and `verify-work` with a phase argument, and a
> quick plan has no phase, so a projected command would carry its date-derived quick id as a phase number. Quick
> therefore supplies its own recovery actions above: the status is computed from the verifier's verdicts on the quick
> plan, so it holds for a quick task, and the projected commands are the half quick must not use.
