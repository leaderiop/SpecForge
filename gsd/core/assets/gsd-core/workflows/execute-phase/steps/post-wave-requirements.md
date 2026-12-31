<!-- Ported from gsd-core v1.24.0 gsd-core/workflows/execute-phase/steps/post-wave-requirements.md, MIT, Copyright (c) 2026 Open GSD; see gsd/core/LICENSE-GSD -->
# Post-wave requirement completion (#6102)

Read and follow this fragment from `execute-phase.md` step 5.7, once the wave's plans are summarized. Substitute
`{completed_plan_ids}` with the plan IDs that COMPLETED in this wave (each has a summary), written out as a literal
list.

Upstream runs this pass because a worktree executor sees only ITS OWN summary, so a requirement ID declared by two or
more plans of the wave is blocked in every executor and none marks it. Neither half arises here: every plan runs in
this checkout, one after another, and no requirement is ever marked. A requirement's `status` is computed from the
plans that declare it (`spec/project.md`, the requirement's `status` row), so the moment the last declaring plan's
summary is written it reads `complete`, in the same graph every later step reads. The pass is therefore a read: list
the wave's requirement IDs with their status, so a shared ID still waiting on an unfinished declaring plan is reported
rather than lost. Nothing is read as complete when the post-merge tests failed or timed out, exactly like the progress
report.

```bash
# the commands below are specforge commands: there is no launcher to define
if [ "${TEST_EXIT:-0}" -eq 0 ]; then
  for plan_id in {completed_plan_ids}; do
    for r in $(specforge query "$plan_id" --depth 0 --pick '.nodes[0].fields.requirements[]'); do
      printf '%s %s\n' "$r" "$(specforge query "$r" --depth 0 --pick '.nodes[0].fields.status')"
    done
  done
fi
```

A later `gaps_found` verification moves a requirement it traces to `gaps_found` by the same computation; nothing is
reverted by hand.
