<!-- Ported from gsd-core v1.24.0 gsd-core/workflows/execute-phase/steps/verify-phase-goal.md, MIT, Copyright (c) 2026 Open GSD; see gsd/core/LICENSE-GSD -->
Apply response_language to all user-facing prose — narration between tool calls, status updates, progress notes, and findings included; preserve code, paths, and identifiers.

<step name="verify_phase_goal_regeneration">
**The one verification action for a phase (#5118, ADR-5057 Phase 4).** The verification owner
routes `stale` (and `missing`) to `execute-phase`; this file is what that route runs, and it is the
ONLY place the verification sequence is written, whole and in this order: the `verify:post` hook
dispatch with the SECURITY threats-open gate (`verify_post_security_gate`), the code-review gate,
the gap-closure parent-artifact close, the manifest-gated regression gate, the verifier dispatch,
the covered-input fingerprint, and the owner's status read. Two workflows include it —
`execute-phase.md` step `verify_phase_goal` and `verify-work.md` step `complete_session` (a report
routed to `execute-phase`) — and both run every step below, in order, identically. There is no
per-caller branch; what stays in `execute-phase.md` is only its own bookkeeping (the wave summary
table in `aggregate_results`, the roadmap/state writes after a `passed` verdict).

**Inputs — the step reads its own.** Both callers set `PHASE_ID`; the block below reads the rest from
the graph and the settings: the phase number (`PHASE_NUMBER`), its requirement ids (`PHASE_REQ_IDS`,
the requirement entities the verifier traces) and the response language (`RESPONSE_LANGUAGE`). The
verifier's model is the host's (no `model=`), and no section manifest exists: every gated step below runs.
The phase goal is the `**Goal**` of this phase in ROADMAP.md, loaded explicitly below as `PHASE_GOAL`
(`specforge query "$PHASE_ID" --depth 0 --pick '.nodes[0].fields.goal'`, the query `verify-work/steps/mvp-uat-framing.md` uses) — the same
value for both callers, never left for the model to resolve. Resolve the rest the same way:

```bash

PHASE_NUMBER="${PHASE_ID##*/}"; PHASE_REQ_IDS=$(specforge query "$PHASE_ID" --depth 0 --pick '.nodes[0].fields.requirements[]')   # the phase's inputs; the commands below are specforge commands: there is no launcher to define
TDD_MODE=${TDD_MODE:-false}   # the loop capability is not part of @gsd/core: --tdd is read from the arguments

VERIFIER_SKILLS=""; RESPONSE_LANGUAGE=$(specforge settings --extension @gsd/core --pick '.extensions[0].settings[name=response_language].value' 2>/dev/null)   # the host install carries the skills of gsd-verifier; the language is a setting
# #5984: capability rules addressed to this verifier (active `contribution` hooks, `into: verifier`, at execute:post). Advisory: any failure leaves the prompt without them and never blocks verification.
# Hooks with kind == "contribution" reach an agent through that role's landing site: into: verifier here (#5984), into: code-reviewer in code-review.md (#4790).
VERIFIER_HOOKS_JSON=$(for c in ai codebase ops security ui; do specforge gsd "$c-hooks" execute:post --pick . 2>/dev/null || [ $? -eq 2 ] || echo "⚠ $c-hooks failed: its hooks are left out" >&2; done)   # one compact JSON answer per line, one per capability extension
VERIFIER_CONTRIBUTIONS=""   # composed in-context from VERIFIER_HOOKS_JSON, below
PHASE_GOAL=$(specforge query "$PHASE_ID" --depth 0 --pick '.nodes[0].fields.goal')
MILESTONE="${PHASE_ID%/*}"   # the phase's milestone, whose earlier verifications the verifier reads
```

**The verifier's contributions.** Read the `activeHooks` of every line of `VERIFIER_HOOKS_JSON` in-context (do NOT
pipe it through a shell parser) and keep each hook with `kind == "contribution"`, `into == "verifier"` and a
non-empty string `fragment.inline`. A literal closing tag inside a fragment is escaped (`</capability_verifier_rules>`
becomes `<\/capability_verifier_rules>`) so third-party text cannot end the block early. When any is kept, set
`VERIFIER_CONTRIBUTIONS` to `<capability_verifier_rules>`, a newline, the fragments joined by a blank line, a newline
and `</capability_verifier_rules>`; otherwise it stays empty. An empty or unparseable line contributes nothing.
</step>

<step name="verify_post_security_gate">
**`verify:post` hook dispatch and the SECURITY threats-open gate.** This runs BEFORE the verifier
writes (and fingerprints) the report, so the dispatch takes no `--after-fingerprint` — nothing is
fingerprinted yet, and gating on it here would be a no-op by construction (the allowlisted exception
in `scripts/lint-verify-lifecycle-writes.allowlist.json`).

```bash
VERIFY_POST_HOOKS_JSON=$(for c in ai codebase ops security ui; do specforge gsd "$c-hooks" verify:post --pick . 2>/dev/null || [ $? -eq 2 ] || echo "⚠ $c-hooks failed: its hooks are left out" >&2; done)   # one compact JSON answer per line, one per capability extension: its activeHooks / skippedHooks are those of every line, in order
SECURITY_GATE_JSON=$([ -z "$(specforge gsd security-hooks verify:post --pick '.activeHooks[capId=security].capId' 2>/dev/null)" ] || specforge gsd security-gate "$PHASE_ID" --format json 2>/dev/null || echo '{"block":true,"message":"security-gate could not be read","details":{"code":"SECURITY_GATE_READ_FAILED","exists":null,"threats_open":null}}')   # the gate runs when security-hooks answers an active security hook
```

Dispatch every `kind == "step"` hook per @gsd-core/references/loop-hook-dispatch.md (skip when none). The secure-phase routing below applies when that specific hook is active.

If no active secure-phase step hook exists: skip.

If an active secure-phase step hook exists AND `SECURITY_GATE_JSON` is empty or not JSON (the command failed), or its `details.exists` is neither `false` nor `true`, treat it as blocking: include in the next-steps routing output `⚠ Security enforcement enabled — the security gate for this phase could not be read ({message|empty answer}). Run \`specforge gsd security-gate {phase}\` and \`specforge check\` to diagnose (a spec file with a syntax error can hide a threat) before advancing.` Otherwise, if an active secure-phase step hook exists AND `details.exists` of `SECURITY_GATE_JSON` is `false` (no security audit yet):
Include in the next-steps routing output:
```
⚠ Security enforcement enabled — run before advancing:
  /gsd:secure-phase {PHASE}
```

If an active secure-phase step hook exists AND the audit exists: check `details.threats_open`. If > 0:
```
⚠ Security gate: {threats_open} threats open
  /gsd:secure-phase {PHASE} — resolve before advancing
```
</step>

<step name="code_review_gate" required="true">
**This step is REQUIRED to evaluate the capability hook.** When the code-review capability is active, auto-invoke code review on the phase's source changes. Advisory only — never blocks execution flow. Also dispatches advisory execute:post gate hooks (e.g. tdd.review-checkpoint).

**Capability gate:**
```bash
EXECUTE_POST_HOOKS_JSON=${EXECUTE_POST_HOOKS_JSON:-$(for c in ai codebase ops security ui; do specforge gsd "$c-hooks" execute:post --pick . 2>/dev/null || [ $? -eq 2 ] || echo "⚠ $c-hooks failed: its hooks are left out" >&2; done)}   # one compact JSON answer per line, one per capability extension: its activeHooks / skippedHooks are those of every line, in order
```

Dispatch `kind == "step"` hooks per @gsd-core/references/loop-hook-dispatch.md. `ref.skill == "code-review"`:

If no active code-review step hook exists: display "Code review skipped (code-review capability inactive)" and proceed to gate dispatch.

**Invoke review:**
```
Skill(skill="gsd-${ref.skill}", args="${PHASE_NUMBER}")
```

**Report the review, and record what happened to each finding.** The disposition ledger is `@gsd/ops`'s: its code-review hook records each finding as an entity, and with `@gsd/core` alone this step reports the review and stops (`gsd-core/workflows/execute-phase/steps/code-review-disposition.md`).

**Error handling:** If the Skill invocation fails or throws, catch the error, display "Code review encountered an error (non-blocking): {error}" and proceed to gate dispatch. Review failures must never block execution.

**Execute:post gate hook dispatch.** After code review, dispatch all active gate hooks from `EXECUTE_POST_HOOKS_JSON` where `kind == "gate"`. ⚠ **Validate `check` before shell use** (third-party manifest input; wherever `${hook.check.query}` appears, write the dot-normalized query, each `.` as `-`, and validate and pass that same value) — `loop-hook-dispatch.md` § `gate`. For each, run the gate's own verb: its dot-normalized query, or — for a `predicate` gate (ADR-2008 / #2008) — its capability's `{capId}-gate`. The gate's answer is its verb's JSON, `{block, message, …}`. A verb no loaded extension declares exits non-zero (an unknown `gsd` command is refused), and so does a gate that could not look (`69`): a check-command failure, routed by `onError`, never a verdict. `specforge check` is never a gate's verdict: it answers the project's diagnostics, with no `block`, and exits 1 on any unrelated spec error.

```bash
GATE_VERB='{the validated, dot-normalized check.query; for a predicate gate, {hook.capId}-gate}'   # the gate's own verb, declared by its capability extension; unquoted below: a validated multi-word query word-splits
GATE_RESULT=$(specforge gsd $GATE_VERB "$PHASE_ID" --format json) && CHECK_EXIT=0 || CHECK_EXIT=$?
```

`${hook.check.query}` is deliberately left unquoted: it is a multi-word query (verb plus flags) that must word-split, and it is safe only because it is charset-validated first per `loop-hook-dispatch.md` § `gate`.

**Gate evaluation** uses the same two-step contract as the `execute:wave:post` gates (`execute-phase/steps/wave-post-gate-hooks.md`) — EXCEPT for `tdd.review-checkpoint` under `TDD_MODE`, where the Proceed rule below overrides it: a non-zero `CHECK_EXIT` is a STOP for that gate, and the generic `onError: "skip"` continue-without-reading-`GATE_RESULT.block` arm never applies to it.

**TDD review escalation (overrides the advisory default for the `tdd.review-checkpoint` gate only).** The tdd `execute:post` gate is declared `blocking: false`, so by the generic contract above it displays its `message`/table and continues. There is ONE documented exception (see `~/.claude/gsd-core/references/execute-mvp-tdd.md`): when `TDD_MODE=true` AND `GATE_RESULT.block == true` (one or more TDD plans miss a RED or GREEN gate commit, or have no GREEN commit that follows a RED commit — `reason: green_before_red`, #5275; #4011 — no MVP condition), the end-of-phase TDD review escalates from advisory to **blocking under TDD** — refuse to mark the phase complete and present:

```
Phase blocked: {N} TDD plan(s) violate the RED→GREEN gate sequence under TDD.
Resolve and re-run /gsd:execute-phase.
```

No flag releases this block: `@gsd/core` records no TDD deviation acceptance (`[no-tdd-deviations]`), so the plans' RED→GREEN gate sequence is fixed and the phase re-run. Outside TDD mode, TDD-review violations remain advisory (table shown, execution continues).

**Proceed rule:** For `tdd.review-checkpoint` under `TDD_MODE`, evaluate in order. **(1) No usable verdict** — `CHECK_EXIT` non-zero, or `GATE_RESULT.passed == false` with a non-empty `GATE_RESULT.unreadable` array: STOP — an unreadable plan never passes; do NOT proceed to `close_parent_artifacts`, `regression_gate`, the verifier, or `phase.complete`; surface the unreadable sources so the plan can be repaired. **(2) `GATE_RESULT.block == true`:** STOP with the Phase blocked message — do NOT proceed to `close_parent_artifacts`, `regression_gate`, the verifier, or `phase.complete`. **(3) Otherwise** proceed normally.
</step>

<step name="close_parent_artifacts_dispatch">
**Gap-closure parent artifacts (its original place: after the code-review gate, before the regression
gate).** No section manifest gates it: read
and execute `gsd-core/workflows/execute-phase/steps/gap-closure-artifacts.md` on every run.
It applies to decimal (gap-closure) phases only and is a no-op for any other phase.
</step>

<step name="regression_gate_dispatch">
**Regression gate (#2932).** No section manifest gates it: read and execute
the step file below on every run:
`gsd-core/workflows/execute-phase/steps/regression-gate.md`.
On `REGRESSION GATE ABORTED`, HALT — do not dispatch the verifier.
</step>

<step name="verifier_dispatch">
**Dispatch the verifier.** Verify the phase achieved its GOAL, not just completed tasks.

```
Agent(
  description="Verify phase {PHASE_NUMBER} goal achievement",
  prompt="Verify phase {PHASE_NUMBER} goal achievement.
Phase: {PHASE_ID} (its plans, summaries and requirements are entities: read them with `specforge query`)
Phase goal: {PHASE_GOAL}
Phase requirement IDs: {PHASE_REQ_IDS}
Check must_haves against actual codebase.
Every requirement of the phase's threads (`specforge trace --route gsd/requirement-thread --in {PHASE_ID} --partial`) MUST be accounted for.
Record your verdicts; the verification is computed from them.
Write all user-facing prose (narration between tool calls, status updates, progress notes, findings) in {RESPONSE_LANGUAGE}; keep code and paths as they are.

<required_reading>
specforge context gsd/verifier "{PHASE_ID}"
Run the line above first. Its pack is the phase with its goal and success criteria, its requirements, its plans with their truths, artifacts and key links, and its summaries; the files they name, the phase's context (the user's decisions: verify they were honored) and the research's pitfalls join it as the verifier route's budget allows.
- `specforge query {MILESTONE} --depth 2 --kinds verification --format context` (the earlier phases' verifications, which the pack does not serve: a regression check)
</required_reading>

${VERIFIER_SKILLS}

${VERIFIER_CONTRIBUTIONS}",
  subagent_type="gsd-verifier",

)
```

(When `RESPONSE_LANGUAGE` is empty, omit the `Use response_language …` line.)

> **ORCHESTRATOR RULE — CODEX RUNTIME**: After calling Agent() above, stop working on this task immediately. Do not read more files, edit code, or run tests related to this task while the subagent is active. Wait for the subagent to return its result. This prevents duplicate work, conflicting edits, and wasted context. Only resume when the subagent result is available. If the session ends abnormally (`turn_aborted`), reconcile via the `verification.status` query below — the session's terminal state is not evidence of failure (#4217).

**Regeneration.** The verifier — not the orchestrator — recomputes the covered-input fingerprint
through the CLI over the report's covered set and copies the command's `covered_files` /
`covered_digest` output verbatim into the new report (`agents/gsd-verifier.md` `<output>`):

```bash
# Run by gsd-verifier over the files the report covers — never computed by hand.
: # verification.fingerprint is not part of @gsd/core: the verification entity records the files its verdicts covered
```

**Read the regenerated verdict** through the owner, keeping stderr:

```bash
STATUS=$(specforge query "$PHASE_ID" --kinds verification --pick '.nodes[kind=verification].fields.status') || { echo "verification.status refused this phase's report — see the error above. The report the verifier wrote carries a status outside passed | gaps_found | human_needed; fix its frontmatter before continuing." >&2; exit 1; }; STATUS=${STATUS%%$'\n'*}; STATUS=${STATUS:-pending}
case "$STATUS" in passed) ROUTE=complete ;; gaps_found) ROUTE=gap-closure ;; human_needed) ROUTE=human ;; *) ROUTE=verify ;; esac
NEXT_ACTION=   # a verification has no next-command field: the route names the next step
NEXT_COMMAND=   # a verification has no next-command field: the route names the next step

```

A non-zero exit here is the write-time hard error (#5118): the report is rejected in the run that
produced it. Present the error verbatim and stop — never read it as "no status".

Never silently proceed past a stale gate: if `STATUS` is still `stale` after the verifier ran,
stop and present `$NEXT_ACTION` (#4623 covers what the digest hashes).

Otherwise return to the including step with `STATUS`, `ROUTE`, `NEXT_ACTION` and `NEXT_COMMAND`
set.
</step>
