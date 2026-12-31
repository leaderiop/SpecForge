<!-- Ported from gsd-core v1.24.0 gsd-core/workflows/audit-uat.md, MIT, Copyright (c) 2026 Open GSD; see gsd/core/LICENSE-GSD -->
@~/.claude/gsd-core/references/response-language-directive.md

<purpose>
Cross-phase audit of all UAT and verification files. Finds every outstanding item (pending, skipped, blocked, human_needed), optionally verifies against the codebase to detect stale docs, and produces a prioritized human test plan.
</purpose>

<process>

<step name="initialize">
Run the audit over the milestone still open (else the last), as `specforge gsd progress-report` names it:

```bash
# the commands below are specforge commands: there is no launcher to define
MILESTONE=$(specforge gsd progress-report --pick .milestone_version) || exit 1
[ -n "$MILESTONE" ] || { echo "audit-uat: no milestone to audit" >&2; exit 1; }
AUDIT=$(specforge query "$MILESTONE" --depth 3 --kinds uat_test,human_item --format json) || exit 1
# #6294: what the audit read, upstream's `summary.files_scanned`: each phase's UAT sessions and verifications
UAT_SESSIONS=$(specforge query "$MILESTONE" --depth 3 --kinds uat_session --pick '.nodes[kind=uat_session].id' --count) || exit 1
VERIFICATIONS=$(specforge query "$MILESTONE" --depth 3 --kinds verification --pick '.nodes[kind=verification].id' --count) || exit 1
FILES_SCANNED=$((UAT_SESSIONS + VERIFICATIONS))
# upstream's `summary.total_items`: each UAT test short of `pass` (no result is `pending`), and each human item no UAT test asks yet
UAT_TESTS=$(specforge query "$MILESTONE" --depth 3 --kinds uat_test --pick '.nodes[kind=uat_test].id' --count) || exit 1
UAT_PASSED=$(specforge query "$MILESTONE" --depth 3 --kinds uat_test --pick '.nodes[fields.result=pass].id' --count) || exit 1
HUMAN_ITEMS=$(specforge query "$MILESTONE" --depth 3 --kinds human_item --pick '.nodes[kind=human_item].id' --count) || exit 1
HUMAN_ASKED=$(specforge query "$MILESTONE" --depth 3 --kinds human_item --pick '.nodes[kind=human_item].fields.uat' --count) || exit 1
OPEN_ITEMS=$((UAT_TESTS - UAT_PASSED + HUMAN_ITEMS - HUMAN_ASKED))
```

`AUDIT` is the milestone's graph (`nodes`, each with its `id`, `kind`, `title` and `fields`): an outstanding item is a `uat_test` whose `result` is not `pass` (`pending` when none is recorded) or a `human_item` with no `uat` test; `OPEN_ITEMS` counts them. A UAT test is a typed entity the kernel compiled, so no file holds a test block the audit could not read: there is no parse-gap branch.

If `FILES_SCANNED` is 0, the audit read no UAT session or verification at all, so there is nothing to call clear — an empty scan is not an all-clear:
```
## Nothing Scanned

The audit reached no UAT session or verification, so it cannot report the milestone clear.
Check that the phases of {MILESTONE} you expect hold their `uat_session` / `verification` entities.
```
Stop here.

If `OPEN_ITEMS` is 0 (and `FILES_SCANNED` is positive):
```
## All Clear

No outstanding UAT or verification items found across the phases of {MILESTONE}
({FILES_SCANNED} files scanned).
All tests are passing, resolved, or diagnosed with fix plans.
```
Stop here.
</step>

<step name="categorize">
Group items by what's actionable NOW vs. what needs prerequisites:

**Testable Now** (no external dependencies):
- `pending` — tests never run
- `human_uat` — human verification items
- `skipped_unresolved` — skipped without clear blocking reason

**Needs Prerequisites:**
- `server_blocked` — needs external server running
- `device_needed` — needs physical device (not simulator)
- `build_needed` — needs release/preview build
- `third_party` — needs external service configuration

For each item in "Testable Now", use Grep/Read to check if the underlying feature still exists in the codebase:
- If the test references a component/function that no longer exists → mark as `stale`
- If the test references code that has been significantly rewritten → mark as `needs_update`
- Otherwise → mark as `active`
</step>

<step name="present">

Present the audit report:

```
## UAT Audit Report

**{OPEN_ITEMS} outstanding items across {total_files} files in {phase_count} phases**

### Testable Now ({count})

| # | Phase | Test | Description | Status |
|---|-------|------|-------------|--------|
| 1 | {phase} | {test_name} | {expected} | {active/stale/needs_update} |
...

### Needs Prerequisites ({count})

| # | Phase | Test | Blocked By | Description |
|---|-------|------|------------|-------------|
| 1 | {phase} | {test_name} | {category} | {expected} |
...

### Stale (can be closed) ({count})

| # | Phase | Test | Why Stale |
|---|-------|------|-----------|
| 1 | {phase} | {test_name} | {reason} |
...

---

## Recommended Actions

1. **Close stale items:** `/gsd:verify-work {phase}` — mark stale tests as resolved
2. **Run active tests:** Human UAT test plan below
3. **When prerequisites met:** Retest blocked items with `/gsd:verify-work {phase}`
```
</step>

<step name="test_plan">
Generate a human UAT test plan for "Testable Now" + "active" items only:

In a phase's label, `{N}` is the phase's number, the last segment of its `id` (`v1.0/03` gives `03`).

Group by what can be tested together (same screen, same feature, same prerequisite):

```
## Human UAT Test Plan

### Group 1: {category — e.g., "Billing Flow"}
Prerequisites: {what needs to be running/configured}

1. **{Test name}** (Phase {N})
   - Navigate to: {where}
   - Do: {action}
   - Expected: {expected behavior}

2. **{Test name}** (Phase {N})
   ...

### Group 2: {category}
...
```
</step>

</process>
