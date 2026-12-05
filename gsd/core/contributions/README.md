# Contributions

**Status: built so far: the collector `gsd-git` (r38), the 15 hooks and the install goldens (r44, K20c), the 15 core agents, the command `record_verdict` and the prompt `spec_phase` (r40), the writing commands and the command-backed slash commands (five in r41, seven by r43), the 16 lifecycle prompts with the command `reference` (r42), and the remaining 27 prompts with the read-only command `smart_entry` (r43): every command `@gsd/core` owns is served.** What `@gsd/*` contributes beyond kinds and rules: commands, agents, prompts, skills and hooks
(K8, K9). Generated from gsd-core's `commands/gsd/` and `agents/`, and checked against v1.24.0: the parity suite's
roster check re-runs the comparison on every tracked version.

Every `@gsd/*` extension declares `ext_short: "gsd"`, so all of them route under `gsd`; a clash between them is E039.
A slash command `/gsd-<name>` (`$gsd-<name>` in Codex) is rendered for Claude Code, Codex and Cursor and binds to one
of two things (K9 U4):

- **a workflow**: the MCP prompt `specforge.gsd.<name_with_underscores>` (K8), ported from `gsd-core/workflows/`,
  also reached through the core tool `specforge.prompt` and the CLI `specforge prompt`. The host agent follows it;
  each step's writes are a command's edit plan (K5), and a step whose gate fails is refused.
- **a command**: code in the extension, served as the MCP tool `specforge.gsd.<name>` and the CLI
  `specforge gsd <name>`. The command-backed ones built are `@gsd/core`'s `/gsd-help`, `/gsd-surface`, `/gsd-phase`,
  `/gsd-workstreams`, `/gsd-cleanup`, `/gsd-health` and `/gsd-stats` (7); `@gsd/codebase`'s `/gsd-graphify` is not built.
  Every other row below is a workflow. `/gsd-workspace` and `/gsd-update` are workflows too: a command runs nothing
  (the sandbox), and worktrees and updates need git and the package manager, which the agent runs.

A configuration command (`/gsd-settings`, `/gsd-config`, `/gsd-surface`) writes `specforge.json` through
`specforge settings set|unset` (K16, protocol 1.11.0; MCP `specforge.settings_set`), which admits a value by the setting's own type and never writes a secret; `/gsd-surface`
toggles skills, which are `when` settings.

A workflow reads a typed argument through a `{{arg:<name>|<fallback>}}` placeholder, inside double quotes in a shell
fence of a file its prompt inlines (ADR 0340). The render fills it last, after the host conversion, with the value the
host parsed, escaped as a setting is (`"`, `\`, `$`, the backtick), and never rescans what it wrote: typed text is data,
never shell. No shell fence reads `$ARGUMENTS`, so no argument heredoc is left, and upstream's per-install terminator
nonce (#5637) has nothing to guard. `$ARGUMENTS` stays in prose, as data the agent reads. `specforge gsd reference`
fills settings, not arguments: it serves a workflow with `$ARGUMENTS` literal, and a file it serves holds no
placeholder.

The workflows' steps call writing commands that are not slash commands; they are the [roster below](#writing-commands).
A workflow that names an entity takes the full path when a short form is ambiguous project-wide (the host refuses an
ambiguous one, naming each candidate).

## Commands

| Owner | Commands | Count |
|---|---|---|
| @gsd/core | `/gsd-add-tests`, `/gsd-audit-milestone`, `/gsd-audit-uat`, `/gsd-autonomous`, `/gsd-cleanup`, `/gsd-complete-milestone`, `/gsd-config`, `/gsd-discuss-phase`, `/gsd-execute-phase`, `/gsd-extract-learnings`, `/gsd-fast`, `/gsd-health`, `/gsd-help`, `/gsd-ingest-docs`, `/gsd-manager`, `/gsd-milestone-summary`, `/gsd-mvp-phase`, `/gsd-new-milestone`, `/gsd-new-project`, `/gsd-next`, `/gsd-onboard`, `/gsd-pause-work`, `/gsd-phase`, `/gsd-plan-phase`, `/gsd-plan-review-convergence`, `/gsd-pr-branch`, `/gsd-progress`, `/gsd-quick`, `/gsd-quick-batch`, `/gsd-resume-work`, `/gsd-review`, `/gsd-review-backlog`, `/gsd-settings`, `/gsd-ship`, `/gsd-spec-phase`, `/gsd-stats`, `/gsd-surface`, `/gsd-ultraplan-phase`, `/gsd-undo`, `/gsd-update`, `/gsd-validate-phase`, `/gsd-verify-work`, `/gsd-workspace`, `/gsd-workstreams` | 44 |
| @gsd/ai | `/gsd-ai-integration-phase`, `/gsd-eval-review` | 2 |
| @gsd/codebase | `/gsd-docs-update`, `/gsd-graphify`, `/gsd-map-codebase` | 3 |
| @gsd/import | `/gsd-import` | 1 |
| @gsd/ops | `/gsd-audit-fix`, `/gsd-capture`, `/gsd-code-review`, `/gsd-debug`, `/gsd-explore`, `/gsd-forensics`, `/gsd-inbox`, `/gsd-mempalace-capture`, `/gsd-mempalace-recall`, `/gsd-profile-user`, `/gsd-sketch`, `/gsd-spike`, `/gsd-thread` | 13 |
| @gsd/security | `/gsd-secure-phase` | 1 |
| @gsd/ui | `/gsd-ui-phase`, `/gsd-ui-review` | 2 |
| @gsd/core skills (namespace routers: they list and dispatch, nothing else) | `/gsd-ns-context`, `/gsd-ns-ideate`, `/gsd-ns-manage`, `/gsd-ns-project`, `/gsd-ns-review`, `/gsd-ns-workflow` | 6 |
| **total** | | **72** |

## Round and mechanism of each command

Every `/gsd-*` command of v1.24.0 has one owner and one round (`tests/roster.rs` checks the 72 rows against the vendored `commands.json`). The 22 commands of the capability extensions are owned and named; each is served when its extension ships.

| Command | Round | Mechanism |
|---|---|---|
| `/gsd-add-tests` | r42 | prompt `add_tests` |
| `/gsd-ai-integration-phase` | after r44 | @gsd/ai |
| `/gsd-audit-fix` | after r44 | @gsd/ops |
| `/gsd-audit-milestone` | r42 | prompt `audit_milestone` |
| `/gsd-audit-uat` | r42 | prompt `audit_uat` |
| `/gsd-autonomous` | r43 | prompt `autonomous` |
| `/gsd-capture` | after r44 | @gsd/ops |
| `/gsd-cleanup` | r41 | command `cleanup`, command-backed slash |
| `/gsd-code-review` | after r44 | @gsd/ops |
| `/gsd-complete-milestone` | r42 | prompt `complete_milestone` |
| `/gsd-config` | r43 | prompt `config` |
| `/gsd-debug` | after r44 | @gsd/ops |
| `/gsd-discuss-phase` | r42 | prompt `discuss_phase` |
| `/gsd-docs-update` | after r44 | @gsd/codebase |
| `/gsd-eval-review` | after r44 | @gsd/ai |
| `/gsd-execute-phase` | r42 | prompt `execute_phase` (and `execute_plan`, which has no slash command) |
| `/gsd-explore` | after r44 | @gsd/ops |
| `/gsd-extract-learnings` | r43 | prompt `extract_learnings` |
| `/gsd-fast` | r43 | prompt `fast` |
| `/gsd-forensics` | after r44 | @gsd/ops |
| `/gsd-graphify` | after r44 | @gsd/codebase (command-backed there) |
| `/gsd-health` | r41 | command `health` |
| `/gsd-help` | r41 | command `help` |
| `/gsd-import` | after r44 | @gsd/import |
| `/gsd-inbox` | after r44 | @gsd/ops |
| `/gsd-ingest-docs` | r43 | prompt `ingest_docs` |
| `/gsd-manager` | r43 | prompt `manager` |
| `/gsd-map-codebase` | after r44 | @gsd/codebase |
| `/gsd-mempalace-capture` | after r44 | @gsd/ops |
| `/gsd-mempalace-recall` | after r44 | @gsd/ops |
| `/gsd-milestone-summary` | r43 | prompt `milestone_summary` |
| `/gsd-mvp-phase` | r42 | prompt `mvp_phase` |
| `/gsd-new-milestone` | r42 | prompt `new_milestone` |
| `/gsd-new-project` | r42 | prompt `new_project` |
| `/gsd-next` | r43 | prompt `next` over the command `smart_entry` |
| `/gsd-ns-context` | r43 | router prompt `ns_context` |
| `/gsd-ns-ideate` | r43 | router prompt `ns_ideate` |
| `/gsd-ns-manage` | r43 | router prompt `ns_manage` |
| `/gsd-ns-project` | r43 | router prompt `ns_project` |
| `/gsd-ns-review` | r43 | router prompt `ns_review` |
| `/gsd-ns-workflow` | r43 | router prompt `ns_workflow` |
| `/gsd-onboard` | r43 | prompt `onboard` |
| `/gsd-pause-work` | r43 | prompt `pause_work` over the command `pause` |
| `/gsd-phase` | r41 | command `phase` (r43 adds `--promote`) |
| `/gsd-plan-phase` | r42 | prompt `plan_phase` |
| `/gsd-plan-review-convergence` | r42 | prompt `plan_review_convergence` |
| `/gsd-pr-branch` | r43 | prompt `pr_branch` |
| `/gsd-profile-user` | after r44 | @gsd/ops |
| `/gsd-progress` | r43 | prompt `progress` over the command `progress_report` |
| `/gsd-quick-batch` | r43 | prompt `quick_batch` over `quick_init` and `start_batch` |
| `/gsd-quick` | r43 | prompt `quick` |
| `/gsd-resume-work` | r43 | prompt `resume_work` over the command `resume` |
| `/gsd-review-backlog` | r43 | prompt `review_backlog` over `phase --promote` |
| `/gsd-review` | r43 | prompt `review` |
| `/gsd-secure-phase` | built: @gsd/security 1.0.0 | @gsd/security |
| `/gsd-settings` | r43 | prompt `settings` |
| `/gsd-ship` | r42 | prompt `ship` |
| `/gsd-sketch` | after r44 | @gsd/ops |
| `/gsd-spec-phase` | r40 | prompt `spec_phase` |
| `/gsd-spike` | after r44 | @gsd/ops |
| `/gsd-stats` | r41 | command `stats` |
| `/gsd-surface` | r41 | command `surface` |
| `/gsd-thread` | after r44 | @gsd/ops |
| `/gsd-ui-phase` | after r44 | @gsd/ui |
| `/gsd-ui-review` | after r44 | @gsd/ui |
| `/gsd-ultraplan-phase` | r42 | prompt `ultraplan_phase` |
| `/gsd-undo` | r43 | prompt `undo` |
| `/gsd-update` | r43 | prompt `update`, a text of ours |
| `/gsd-validate-phase` | r42 | prompt `validate_phase` |
| `/gsd-verify-work` | r42 | prompt `verify_work` |
| `/gsd-workspace` | r43 | prompt `workspace` |
| `/gsd-workstreams` | r41 | command `workstreams` |

## Lifecycle prompts (r42)

Built in `@gsd/core`: the prompt id, the slash command `/gsd-<id with ->`, the gate (the guard rules a refused prompt
names) and the steps (an agent, a command or the next prompt). `reference` serves the workflows, references and
templates a prompt does not inline (`specforge gsd reference gsd-core/references/<file>.md`).

| Prompt | Gate | Steps |
|---|---|---|
| `new_project`, `new_milestone` | none | researcher, synthesizer, roadmapper; `record_research`; `discuss_phase` |
| `discuss_phase` | none | assumptions analyzer, advisor researcher; `plan_phase` |
| `spec_phase` | none | `record_spec`; `discuss_phase` |
| `mvp_phase` | E516 | `plan_phase` |
| `plan_phase` | E201, W204, E206, W406, E516 | phase researcher, pattern mapper, planner, plan checker; `record_research`, `thread_plan` (the step `thread` between the planner and the plan checker, its answer checked by `specforge trace --plan`), `record_verdict`, `record_conflict`, `resolve_conflict`; `execute_phase` |
| `plan_review_convergence` | E201, W204, E206, W406, E516 | `plan_phase`; plan checker |
| `ultraplan_phase` | E201, W204, E206, W406, E516 | plan checker; `record_verdict` |
| `execute_phase` | E301, W309, E310, W311, W313, W315, W318, E516 | `execute_plan`; `re_verify`; verifier; `record_verdict`, `record_window`, `raise_blocker` (a tripped TDD gate); `verify_work` |
| `execute_plan` (no slash command) | W318, E516 | `start_plan`, `answer_checkpoint`, `confirm_setup`, `raise_blocker`, `complete_plan`; executor |
| `verify_work` | E516 | `set_uat_result` (`--follow-up` keeps a deferred follow-up), `record_automated_uat`; planner, plan checker |
| `validate_phase` | E516 | nyquist auditor; `record_validation`, `approve_validation` |
| `add_tests` | E516 | none |
| `audit_uat` | none | `set_uat_result` |
| `audit_milestone` | E516 | integration checker; `record_verdict`; `plan_phase` |
| `complete_milestone` | E106, E511, E516 | `close_milestone` |
| `ship` | E511, E512, E516 | `fix_window`, `waive_window` |

The seven commands that record what a person says (`answer_checkpoint`, `confirm_setup`, `set_uat_result`,
`approve_validation`, `waive_window`, `dispose_refactor`, `waive_trailer`) are human-attested (ADR 0301): the host runs
them only for a person at a terminal and refuses an agent's call `human_only`, so a prompt step that needs one asks the
person to run it, and gsd/E521's suggestion names `specforge gsd waive-trailer` with the commit's name (ADR 0381).
`pause` stays an agent's call.

### What the lifecycle prompts do not do (known, not fixed)

The assets are upstream's text; where the spec has no counterpart a line was defaulted, not ported (each is a line in
`REWRITTEN` of `tests/port_workflows.rs`):

- Settings. `{{setting:<key>|<fallback>}}` reads the settings block. `features.graduation*`, `workflow._auto_chain_active`,
  `workflow.code_review_command` and `workflow.live_dom_uat` are not keys of the roster
  (`NOT_SETTINGS` in `tests/ported_text.rs`), so they always take their fallback, and a `settings set` on them would be
  refused. `USE_WORKTREES` is `false` and `ISOLATION` is `none`: `@gsd/core` runs no worktree isolation, so every
  plan of `execute_phase` dispatches in sequential mode and its four isolation steps are not reached (ADR 0343).
  `RUNTIME` is the rendered host.
- Defaulted gaps: worktrees, the loop hooks, `intel`, `resolve-model`, learnings and the dispatch-isolation steps.
- `init` JSON fields (`phase_dir`, `plan_count`, ...) have no counterpart: the text reads the graph (`specforge query`)
  and the ids named at the end of the text (`$PHASE_ID`, `$MILESTONE`, `$PROJECT`).
- Shell: upstream's blocks read JSON (and the wave's worktree manifest) with `node -e`, because upstream is a node
  program, and its review lanes and its own JSON need jq. Here the blocks need neither: a value comes from `--pick`, a
  document is read by the agent, gh filters with `--jq`, and the batch list is tab-separated lines
  (plans 03 and 05, F9 and G4; `tests/port_tools.rs` forbids a `jq` command word, `tests/cli/assets_shell/` runs each
  rewritten line with no jq and no node). node stays where the user's own JavaScript project runs (`KEEP` in
  `tests/port_tools.rs`); `code-review-disposition.md`'s ledger builder is gone, the ledger being `@gsd/ops`'s. The
  edge-probe steps of `spec-phase` and `specless-probe-fallback` run `specforge gsd edge-probe` and read the
  graph's counts of a spec's `edge` and `spec_prohibition` rows (ADR 0333), where upstream ran its runtime
  libraries `edge-probe.cjs` / `spec-section.cjs` with node.
- `gsd/W506` reads the text of a complete plan, of its summaries and the subjects of its recorded commits for a decision's
  id (ADR 0371 D4): where upstream also reads the files the summaries list and the commit bodies, this reads neither
  (ACCEPTANCE.md `[decision-shipped-reach]`).
- The ledger scope in `ship` (`ship.md`, the broken-window step) is the milestone's (`"$MILESTONE" --depth 2`: every phase of it), not upstream's project-wide file: the graph links a window to its phase, not to the project. The `windows_enforce` gate (E512) still refuses on an open window anywhere in the project.
- Cursor: upstream's section A (the Claude-only blocks) is dropped, and `~/.claude` paths read `~/.cursor`. Codex maps
  an agent's effort to `high` as upstream does (`gsd/kit/tests/golden/host/` holds the probe and both conversions, made with
  upstream's converters). Both keep a `.claude`-prefixed name that is not the config dir (Claude Code's own
  `~/.claude.json` and `~/.claude-plugin`, a `~/.claude-work`) byte for byte, by #5715's config-dir boundary, where
  v1.18.0's Codex converter renamed it.
- The twin has no commit, broken-window, human-item, methodology or lesson data, so the query tests do not reach them.
- The goldens (`tests/golden/prompts/`) are hashes plus the first 80 lines, the 60 lines after the preamble, the last 40 and
  the counts, not the whole text.
- `cargo gate full` is the check for all of it; a revendor or a kernel change is K20, not done here.

### What the r43 prompts do not do (known, not fixed)

Found by REVIEW-r43 and kept, each on purpose or as a kernel limit (K20):

- `update` has no upstream attribution: its text is ours (upstream's installs upstream GSD over this one), D-r43-16.
- `smart_entry` differs from upstream in three signals, all read from the computed graph (K18):
  - `progress` is the plan percent (summaries over plans), upstream's is STATE's percent (the twin reads 67% against 0%);
  - `verify_failed` means the current phase's `verification.status == gaps_found`; upstream's `detectVerifyFailed`
    fires only on `STATUS: blocked|failed`, so on gaps_found the port recommends `/gsd-verify-work` where upstream
    goes to `/gsd-progress --next`;
  - the current milestone is "the one in progress, else the last by id string" (`reports.rs`): v1.9 sorts after
    v1.10, a declared v1.1 wins over a not-started v1.0, and a shipped last milestone re-reports `complete`.
- The reviewer settings `review.models.*`, `review.timeouts.*` and `review.effort.*` are declared and inert: `review`
  runs each CLI from its own `--help` (no lane manifest, no runner). The cap settings `review.max_prompt_tokens*` and
  `review.context_window_tokens.*` are read by `review_lane_cap`.
- `phase --promote` finds a backlog phase (`999.x`) in any milestone and moves it under the target one (its id follows
  its milestone, so does a `999.x` child); upstream's backlog is roadmap-wide. Whether a `commit` entity's `plan`
  reference follows is not checked.
- E080 counts the errors a backlog subtree already has as new ones, so a promote or an edit of it is refused until
  `specforge check` is clean; `gsd/E310` is silent on `999.x` and fires once the phase is numbered. This is the kernel's
  E080 (K20), not changed here; `review-backlog` tells the user to run `specforge check` first.
- A commit step of `autonomous`, `quick`, `review-backlog`, `pause-work` and `next` runs `git add spec && git commit`
  where upstream commits named files: spec edits the user has not committed are swept in.
- `quick` in worktree mode (F8): upstream's pre-dispatch step commits `NN-PLAN.md` (and `-CONTEXT.md`, `-RESEARCH.md`)
  and the executor materializes them; here the step commits `spec`, where the plan is `plan <id>` in
  `spec/quick.spec`, and the executor checks its own worktree's `spec/quick.spec`, restoring `spec/` from
  `QUICK_PLAN_COMMIT` when the plan is missing there. With no commit that declared the plan, there is no alternate
  worktree base (upstream falls back to `HEAD`).
- `quick --discuss` / `--research` (G3): upstream writes `quick/<id>/<id>-CONTEXT.md` and `<id>-RESEARCH.md`; here
  they are a `context` (its decisions are `decision`s named `<id>-D-01`, `origin context`) and a `research` that name
  the quick plan in `plan` and sit in the project scope beside it. `gsd/E206` holds one context and one research per
  quick plan, a context naming exactly one of `phase` and `plan`, and a `plan` that is a quick plan. A reference needs
  its target, so the quick plan is made first, by whichever of the two steps runs first, and the planner then sets its
  fields with `specforge set`. The sub-agents' reading lists hand a `specforge query` of the plan, the context or the
  research instead of a path, and the orchestrator's existence checks query the entity. The plan checks
  (`gsd/W311`–`W316`) select the context by `self.phase`, so a quick plan's check reads no context.
- A lesson id `L-<phase>-<n>` is not unique across milestones: with `--reset-phase-numbers` the re-run rule (`specforge
  set` an existing id) overwrites an earlier milestone's lesson.
- `/gsd-settings` writes no `~/.gsd/defaults.json` (it is upstream GSD's store and nothing here reads it): there are no
  global defaults. `/gsd-config --integrations` never takes an API key in the conversation: the user sets the variable
  in their own shell profile.
- `workspace` takes `--name` only; `--repos`, `--strategy`, `--branch` and `--auto` are asked for or absent.

The other rows of the roster above are r43's. A rendered text may name them (the preamble says to skip what is not
installed); `tests/ported_text.rs` lists every such name.

## Writing commands

Every `H` field of the model has exactly one writer, a command whose edit plan the host checks and applies (K5), or a
collector. The workflows call these; none is a slash command. Round r41 and K18 (ADR 0299) build all of them (the digest writers read the computed context digest from the graph a command receives, ADR 0299). CLI names
are the ids with `-`: `specforge gsd complete-plan`.

| Command | Writes (`H` fields) |
|---|---|
| `start_plan` | `plan_start` `at` and `head`, each once (it also runs the entry gates) |
| `complete_plan` | summary `started`, `completed` |
| `answer_checkpoint` | checkpoint `answer` |
| `confirm_setup` | user_setup `done` |
| `set_uat_result` | uat_test `result`, `source` (a person's answer); with `skipped --follow-up <words>`, uat_session `follow_ups` (the reason becomes `Deferred follow-up: <words>`) |
| `record_automated_uat` | uat_test `result`, `source: automated` (an agent's or CI's call; the same fields, so the roster lists `set_uat_result`) |
| `approve_validation` | validation `approval` |
| `close_milestone` | milestone `completion` (gated by gsd/E106, E511, E516), its retrospective |
| `pause`, `resume` | pause `at`, `by`; removes the pause |
| `raise_blocker`, `resolve_blocker` | blocker `raised` (and `gate`, the task whose TDD gate tripped, with `--plan <plan> --gate <task>`: the open blocker of the same gate is reused), `resolved` |
| `record_window`, `waive_window`, `fix_window` | broken_window `recorded_at`; `waiver`; `fixed_at` |
| `waive_trailer <commit> <reason> <by>` (`specforge gsd waive-trailer`) | commit `waiver` (a commit gsd/E521 judges, once; human-attested, ADR 0381) |
| `record_review <phase> --review <json> [--round <review>]` (`specforge gsd record-review`; upstream wrote NN-REVIEWS.md) | a `review` round (`RV<n>`, scoped by its phase, in the phase's file) with its reviewers, lanes, coverage, consensus and unchecked symbols, and `reviewed_at`, and one `review_concern` (`RC<n>`) per concern, in one plan; every plan, reviewer and enum is checked first, naming where it stands. `--round` adds unchecked symbols and concerns to a recorded round, nothing else |
| `record_conflict <plan> --dimension D --property P --conflicts-with C [--alternatives A]`, `resolve_conflict <how> (--conflict <id> \| --plan <plan>)` (`specforge gsd record-conflict`, `resolve-conflict`; upstream kept REVISION_CONFLICT lines in the planner's return) | revision_conflict `raised` (`CF<n>` in the plan's phase, each field on one line, the open one that says the same reused); `resolved` `{at, how}` of one open conflict, or of every open one of a plan. A quick plan has no conflict channel |
| `start_batch <batch> --items <json list> --base <sha>` (`specforge gsd start-batch`; upstream wrote `BATCH.json`) | a `quick_batch` named by the batch id `quick_init --batch` answered: its quick plans in item order (at least 2, none of a phase, none twice), `base` (40 lowercase hex digits) and `created`, once; its `status` and `eligible` items are computed from the plans |
| `graduate_lessons <json list of lessons> --disposition <promoted\|deferred\|dismissed> [--target <decision>] [--until <phase>]` (`specforge gsd graduate-lessons`; upstream's `**Graduated:**` mark and `graduation_backlog` row) | lesson `graduated` `{disposition, target?, until?, at}` on each lesson of the cluster: a promotion names its decision, a deferral its phase, a dismissal neither; a promoted or dismissed lesson is refused. Its `status` is computed: a deferral is open again once its phase is complete |
| `propose_refactor`, `dispose_refactor` | refactor_proposal `score`, `baseline`, `delta`, `reasons`, `candidates`; `disposition` |
| `record_research`, `record_spec`, `record_validation` | research, phase_spec, validation `context_pack`, recorded by the host: the pack of `gsd/phase-context` (a quick plan's research: `gsd/quick-context`) |
| `health`, `stats`, `progress_report` (`/gsd-health`, `/gsd-stats`) | nothing: they report from the computed values of the graph |
| `smart_entry` (`/gsd-next`) | nothing: it is read-only, and classifies the project from its computed `status`, `backlog` and `verification.status` fields |
| `quick_init [--description <text>\|--tasks <text>] [--batch] [--template <text>]` (`specforge gsd quick-init`; upstream's `init quick`) | nothing: it is read-only, no gate, no subject, and answers `{items[{id, date, count, batch?, description, title, slug, branch_name?}]}`: one quick id per task, with the host's date on each, so one row of one call reads everything, drawn from the host's nonce (ADR 0341) and free in the graph. `--tasks` strips list markers and blank lines, and `--batch` needs 2 entries of it. A task whose text gives no slug takes its id as one |
| `automated_guard <command> [--common-dir D]` (`specforge gsd automated-guard`; the shell guard of `worktree-path-safety.md` step 0c) | nothing: it is read-only, and answers `{ok, top, main, outside: [{word, path, why}], dynamic: [word]}` from the command's words, never running them; not `ok` is exit 1 with a FATAL line per finding, and an unreadable command is refused |
| `branch_check` (`specforge gsd branch-check`; gsd-tools' `git.base-branch --is-protected`) | nothing: it is read-only, and answers `{branch, detached, protected, agent, unreadable, blocks_commit}` from the git port and the settings. `protected`: `main`, `master`, `develop`, `trunk`, `release/…`, `git.protected_branches` or `git.base_branch`, without case; a `git.protected_branches` or `git.base_branch` of another type in `specforge.json` is refused `invalid_input`, naming it. `agent` is the agent namespace (`agent-`, `worktree-agent-`, `worktree-wf_`); `unreadable` is that the host could not read `HEAD`; `blocks_commit` is detached, unreadable, or protected and not `git.allow_default_branch_commits`. What to say about a blocked commit is each asset's |
| `milestone_branches <milestone>` (`specforge gsd milestone-branches`; the listing of `complete-milestone`) | nothing: it is read-only, and answers `{milestone, strategy, branches}`: the local branches the milestone's work sits on, from `git.branching_strategy`, each computed `branch` and the git port. A phase the strategy names no branch for (`gsd/W409`) is refused `invalid_input`; a backlog phase has none |
| `worktree_contains <target>` (`specforge gsd worktree-contains`; the prefix test of `worktree-path-safety.md` step 0b) | nothing: it is read-only, and answers `{path, top, inside}`, the path read lexically as `automated_guard` reads a target: `<top>-evil` and `<top>/..` are outside |
| `gate_command <build\|test> [--scope post_merge\|regression] [--xcode-project <dir>] [--xcode-list <json>] [--simulators <json>] [--files <lines>]` (`specforge gsd gate-command build`; grows gsd-tools' `resolve-package-manager`, #5346) | nothing: it is read-only and runs nothing. It answers `{target, scope, source, argv, note}`, and the `note` on stderr too, so a block that picks the words still shows it: the argv the build or test gate runs with `specforge run -- "${ARGV[@]}"`, never re-parsed: the `workflow.<target>_command` setting as `bash -c <setting>`, else Xcode (the block hands in the text of `xcodebuild -list -json` and `xcrun simctl list devices available -j`: a command runs no process), a Makefile rule, a Justfile, `Cargo.toml`, `go.mod`, python and `package.json` in upstream's order per target. The package arm is the project's manager (`package.json`'s `packageManager`, else `pnpm-lock.yaml`, `yarn.lock`, `bun.lock`, `bun.lockb`, else npm; `test` is `<pm> test`, bun's `bun run test`). It reads the files through declared reads (ADR 0293), at the project root only; a manifest that is there and did not read (a link out of the project or to nothing, a directory, a file over the host's 64 KiB text cap; upstream reads 1 MiB) answers `source: unread`, the `note` and exit 1 where its runner decides. Nothing to run is an empty `argv` and the `note`; a word that is empty or holds a line break is refused `invalid_input` |
| `user_story_validate --story <text>` (`specforge gsd user-story-validate`; gsd-tools' `user-story validate`) | nothing: it is read-only, and answers whether the text is the canonical `As a <role>, I want to <capability>, so that <outcome>.` on one line, with upstream's per-clause errors, for `/gsd-mvp-phase`, the verifier and the MVP UAT framing. Divergence: the slots are flat fields `role`, `capability`, `outcome` (upstream nests them in `slots`), so a prompt picks `.role` |
| `review_lane_cap --lane <slug> --prompt-bytes <n>` (`specforge gsd review-lane-cap`; gsd-tools' `review-lane invoke` cap check, `resolveLaneCap` and `refuseIfOverCap`, #4559) | nothing: it is read-only, and answers `{lane, estimated_tokens, cap, cap_source, cap_key, context_window_tokens, refused, stub, refusal}`: the lane's cap from `review.max_prompt_tokens_per_reviewer.<lane>` (`-1` unset, `0` no cap), `review.max_prompt_tokens`, else 65% of `review.context_window_tokens.<lane>` or of the lane's declared window (claude 200000, codex 272000, qwen 131072, kimi-code 262144; `0` no cap; CodeRabbit, fed no prompt, never capped), against the estimate, a quarter of the prompt's bytes rounded up. A prompt strictly over the cap is refused, never trimmed: `stub` is the text the lane's review file holds and `refusal` the row `record_review` takes in `refused`. Divergence `[cap-counts-bytes]`: the size is bytes, as a command cannot read the review's temp file; upstream divides UTF-16 length, which bytes never undercount |
| `version_at_least --version <text> --min <x.y.z>` (`specforge gsd version-at-least`; the `grep -Eo` / `sort -V` gate of upstream's `ultraplan-phase.md`) | nothing: it is read-only, and answers `{found, minimum, at_least}`: `found` is the first `x.y.z` of the text (`null` when it names none), compared with the minimum part by part as numbers, so an equal version is at least the minimum. A minimum that is not `x.y.z` is refused by name. `/gsd-ultraplan-phase` gates on `claude --version` with it |
| `verification_debt [--milestone M] [--phase P]` (`specforge gsd verification-debt`; gsd-tools' `audit-uat` and `phase uat-passed`) | nothing: it is read-only, and counts the UAT tests still open by the uat_test kind's rule (pending or no result, blocked, an issue with an unresolved or no gap, a skip without a `Deferred follow-up` reason), for `/gsd-progress`'s debt lines and `/gsd-verify-work`'s gates: `{milestone, current, archived: [{milestone, open}], archived_total, blockers}`. Divergence: one answer of counts and ids, not upstream's audit report (`summary.total_items`, `parse_gap_files`) or its exit-code verdict; an archived milestone is a shipped one |
| `re_verify <phase\|plan> [--stale-only]` (`specforge gsd re-verify`, MCP `specforge.gsd.re_verify`; the step of `execute_phase` before the verifier) | nothing: it is read-only, and lists the verifier's verdicts (`gsd/E501` on a truth, an artifact, a key link; `gsd/W525` on a prohibition) of the subject's plans (a phase's by its `phase` edge): `{subject, items: [{entity, kind, rule, state, outcome?, at?, changed: [{input, selector}], files: [{path, digest}], cited_tests}], fresh, not_fresh}` (fresh and not fresh by state, whatever the outcome), each changed input with the selector the rule reads it with (`cited` and `cited_tests` as themselves). `--stale-only` keeps the verdicts that are not fresh (stale, missing, unrecorded, unreadable); a fresh one, passing or failing, would be judged the same again. An entity that owes no verdict yet (its plan not complete) lists nothing. SpecForge's own: upstream re-verifies a whole phase |
| `thread_plan <phase>` (`specforge gsd thread-plan`, MCP `specforge.gsd.thread_plan`; the step of `plan_phase` between the planner and the plan checker) | nothing: it is read-only, and answers the phase's agent plan, the `AgentPlan` `specforge trace --plan` reads: `{plan_id, entries: [{entity_id, action}]}`, the plans whose `phase` edge targets the phase by their computed `strict_wave` then their id, each (`execute`) followed by its tasks (`implement`) by id. The order holds `depends_on` and `task.plan` by construction, so a gap `trace --plan` finds comes from a coupling peer that runs later or a reordered list; the order of the tasks inside a plan is not checked (a task has no `depends_on`). A quick plan is in no phase's thread; a phase whose `depends_on` has a cycle has no strict wave and is refused naming `gsd/E102`, and a plan without a strict wave in a phase with no cycle (a graph computed without the plan flow) is refused naming `specforge check`. SpecForge's own: upstream's plan-phase never checks the order against a graph |
| `plan_coverage <phase> --review <text>` (`specforge gsd plan-coverage`; review.md's inline node script, no gsd-tools verb) | nothing: it is read-only, and answers `{complete, missing_ids, total}`: whether a reviewer's text names each of the phase's plans (`phase` names it), an id standing alone with no word character or `-` beside it. The text is an argument (a command reads no runtime path), so a report over the platform's argument size cannot be checked |
| `edge_probe <subject>` (`specforge gsd edge-probe`; edge-probe.cjs's CLI, `runProbeCli`, ADR 0333) | nothing: it is read-only, and answers upstream's coverage report of a phase spec (its locked requirements and its recorded `edge` rows) or of a phase (its requirements; it records none): `{subject, kind, items, coverage}`, each item with its `edge` id (or null) and whether the engine `proposed` it. Divergence: the requirements and resolutions are the graph's, not two JSON files; an edge the engine did not propose (the agent raised it) is an unresolved item of the report before the roll-up, where upstream refuses it as an orphan |
| `resolve_edge <requirement> <category> <status> [--verification V] [--resolution TEXT] [--reason TEXT]` (`specforge gsd resolve-edge`; ADR 0333, no gsd-tools verb: upstream's agent edited a resolutions JSON file) | an `edge` of the requirement's spec, created when no edge holds the pair: its `status`, `verification`, `resolution` and `reason`, set or unset in one plan so the row holds exactly the resolution given, judged by the probe engine first (gsd/E523 refuses a half-written row) |
| `resolve_prohibition <prohibition> <status> [--verification V] [--reason TEXT]` (`specforge gsd resolve-prohibition`; ADR 0333) | a `spec_prohibition`'s `status`, `verification` and `reason` in one plan, its `check_*` descriptor cleared unless the row is resolved with the `test` tier (upstream's descriptor rides only a resolved/test row) |
| `phase`, `workstreams` (the slash commands `/gsd-phase`, `/gsd-workstreams`) | phase and workstream entities: add, insert, remove (renumbering), edit; create, complete, switch |
| `record_verdict` (built: `specforge gsd record-verdict`, MCP `specforge.gsd.record_verdict`) | a verdict (`V` fields), through `set_verdict`, under a `gsd/` rule only (`@gsd/security` writes its own with `record_security_verdict`); a truth's or a judgment-tier prohibition's verdict that cites no file of the project and no test is refused, since it could never go stale on a code edit (ADR 0377) |
| the `gsd-git` collector: `specforge collect --runner gsd-git --yes` | commit (every field but `waiver`) |

## Agents

Each agent is a contribution of its extension (K9): declared metadata (role, host-neutral tool classes, model tier or
a setting naming one) and a body the extension renders, written into the host's agent files by `specforge install`.
It is not a `.spec` entity: prompt text is the extension's source, not project state. Its prompt is ported under MIT
from `agents/gsd-<name>.md`; the `.compact.md` file is the agent's `compact` variant, chosen by a setting. A judged
rule's `judge` names one of these agents (K7), and its rendered file lists the rules it judges.

| Owner | Agents | Count |
|---|---|---|
| @gsd/core | `gsd-advisor-researcher`, `gsd-assumptions-analyzer`, `gsd-doc-classifier`, `gsd-doc-synthesizer`, `gsd-executor`, `gsd-integration-checker`, `gsd-nyquist-auditor`, `gsd-pattern-mapper`, `gsd-phase-researcher`, `gsd-plan-checker`, `gsd-planner`, `gsd-project-researcher`, `gsd-research-synthesizer`, `gsd-roadmapper`, `gsd-verifier` | 15 |
| @gsd/ai | `gsd-ai-researcher`, `gsd-domain-researcher`, `gsd-eval-auditor`, `gsd-eval-planner`, `gsd-framework-selector` | 5 |
| @gsd/codebase | `gsd-codebase-mapper`, `gsd-doc-verifier`, `gsd-doc-writer`, `gsd-intel-updater` | 4 |
| @gsd/ops | `gsd-code-fixer`, `gsd-code-reviewer`, `gsd-debug-session-manager`, `gsd-debugger`, `gsd-mempalace-curator`, `gsd-user-profiler` | 6 |
| @gsd/security | `gsd-security-auditor` | 1 |
| @gsd/ui | `gsd-behavior-verifier`, `gsd-dom-verifier`, `gsd-ui-auditor`, `gsd-ui-checker`, `gsd-ui-researcher` | 5 |
| **total** | | **36** |

### Which agent judges which rule

The judged rules (K7) a `@gsd/core` agent judges; `specforge install` appends the list to the agent's file under
"## Judged rules" (`tests/cli/agents.rs` reads the rows from the judged table, `src/judged.rs`). `record_verdict` is
how the judge records its verdict; its body also ends with a section that names the command (the host's own list names only
`specforge.verdict_inputs`). The judge is the rule's own, but that is not an identity check: any agent can call
`record_verdict` and `--model` is free text, as any agent can write VERIFICATION.md upstream.

| Agent | Judges |
|---|---|
| `gsd-plan-checker` | `gsd/W311`, `gsd/W313`, `gsd/W315`, `gsd/W316` (a plan) |
| `gsd-phase-researcher` | `gsd/W205` (a package audit) |
| `gsd-integration-checker` | `gsd/E518` (a milestone audit) |
| prompt `spec_phase` | `gsd/E202` (a phase spec), `gsd/W203` (a locked requirement) |
| `gsd-verifier` | `gsd/E501` (a truth, an artifact, a key link without a `pattern`), `gsd/W525` (a prohibition that names no `test`) |

Every other core agent judges nothing.

## Hooks

GSD's `hooks/` become 15 typed hook contributions (K9, r44). `specforge install <host>` wires each into the host as
`specforge hook <id>`; a host without that event gets none, and the install report lists it as `not_rendered`.

| GSD hook | Contribution |
|---|---|
| gsd-read-guard, gsd-write-guard | `read_guard`, `write_guard` (`pre_tool`): the paths a workflow may touch; `write_guard` measures bytes, not lines |
| gsd-secret-read-guard | `secret_read_guard` (`pre_tool`): fails closed (`on_failure` deny), where upstream fails open |
| gsd-read-injection-scanner | `injection_scanner` (`post_tool`): scans what was read; advisory only, and a block would land after the read (see below) |
| gsd-prompt-guard | `prompt_guard` (`pre_tool`): scans content written to spec files |
| hooks/lib/injection-patterns.js (the matcher) | `injection_scanner`'s and `prompt_guard`'s matcher (`src/js_regex.rs`) is linear in the text: each pattern runs as a compiled program with a visited set (G2), so no text runs them past the hook budget. Upstream's V8 regex backtracks and is quadratic on `MD-LINK-USERINFO`: `](http://` + `a:` x 2 000 / 8 000 / 32 000 takes 5 / 76 / 1 139 ms in node 25 (16x per 4x), and the hook has no size cap. Here 32 000 take 1 ms natively, and a 1 MiB line about 0.5 s in the guest, process start included (divergence: linear here) |
| gsd-agent-isolation-guard | none: dropped in the roster, because `@gsd/core` runs its executors sequentially in the checkout and the guard would always allow (r44 post-fix N7; ACCEPTANCE's divergences) |
| gsd-worktree-path-guard | `worktree_path_guard` (`pre_tool`): path based; refuses a path whose git toplevel is not the worktree's, so also through a symlink into the main checkout, and a relative path that climbs into it (stricter than upstream, which allows every relative path; see ACCEPTANCE's divergences) |
| gsd-workflow-guard | `workflow_marker` (`user_prompt`: a `/gsd-...` prompt sets the marker, which lasts the session) and `workflow_guard` (`pre_tool`, `hooks.workflow_guard`; it also refuses `git add -f` on an `agent-*` branch, and is silent on a hook input with no session, such as a subagent's, as upstream skips subagents) |
| gsd-context-monitor | `context_monitor` (`post_tool`) and `context_compacted` (`pre_compact`): warnings at the `hooks.context_*` thresholds, metrics kept in session state |
| gsd-statusline | `statusline`, from the graph and the session state (`statusline.show_git` adds the branch) |
| gsd-validate-commit | `validate_commit` (`pre_commit`, `hooks.community`): `^([a-z][a-z0-9-]*)(\(.+\))?:\s.+`, the types plus `hooks.commit_types`, subject at most 72 characters |
| gsd-phase-boundary | `phase_boundary` (`post_tool`, `hooks.community`): after a spec file is written, reminds that status and progress are computed; it writes nothing |
| gsd-session-state | `session_state` (`session_start`, `hooks.community`): shows the computed state, or "No project found - suggest /gsd-new-project ..." |
| (core) `core.spec_guard` | wired by every install: `pre_tool` write on `.spec` refuses a raw write of a computed, harness or human-only value and names the command that writes it |
| gsd-ensure-canonical-path, gsd-check-update, gsd-check-update-worker, gsd-update-banner, gsd-graphify-update, gsd-node-runner | none, each with its reason in `src/hooks/roster.rs` |
| gsd-config-reload | `config_reload` (`file_changed` on `specforge.json`, Claude Code only): tells the session the settings changed |
| gsd-cursor-pre-tool, -post-tool, -session-start | the Cursor renderings of the events above |
| gsd-cursor-stop, -subagent-start, -subagent-stop, gsd-windsurf-* | none: no hook of ours registers on those events, and Windsurf is a later host |

At defaults an install writes 10 gsd hook lines for Claude Code, 8 for Codex and 8 for Cursor; with `hooks.community` and
the other booleans on, 14, 12 and 12. `read_guard` is wired on Codex and Cursor only. Codex does not render `config_reload`, `injection_scanner` and
`statusline`; Cursor does not render `config_reload`, `context_compacted` and `statusline`.

### Hosts

No host is run, so Codex and Cursor stay drafts. The table cross-checks the install against upstream's own installer.

| Host point | Claim here | Upstream evidence | Status |
|---|---|---|---|
| Cursor hook events | preToolUse, postToolUse, sessionStart, beforeSubmitPrompt, stop, subagentStart, subagentStop | `CURSOR_HOOK_EVENTS`, `imperative-hook-bus.cts:35-42` | agrees |
| Cursor answer | `{block, reason, additional_context}`; a deny is `permission: deny` | `gsd-cursor-*.js` | agrees |
| Cursor subagentStart answer | `permission: deny` + `user_message` | `gsd-cursor-subagent-start.js:26-31` | unverified (no gsd hook answers it) |
| Codex `[features] hooks = true` | written by install | changeset 3566, `bin/install.js` | agrees |
| Codex event set | the events of `CODEX_EXTENDED_HOOK_EVENTS` (nine, with SessionStart), five used here | `bin/install.js:162` | agrees for the five used |
| Codex hook copies | 8 of the 15 hook ids (`config_reload`, `injection_scanner` and `statusline` are not rendered; the community hooks only when on) | upstream copies two (`CODEX_HOOKS_TO_COPY`) | divergence: more here |
| Cursor `postToolUse` block | `injection_scanner`'s block is dropped to `additional_context` (Cursor cannot deny after a tool runs); on Claude Code it lands after the read | `gsd-read-injection-scanner.js` answers `decision: block` | divergence: advisory on Cursor |
| Codex and Cursor agent and skill files | as the kernel renders | not compared | unverified |

### What the hooks do not do (known, not fixed)

- The statusline's git status read is declared statically, so the host runs `git status` on every render even while
  `statusline.show_git` is off (upstream spawns nothing then, and drops the segment at 1.5 s).
- The context monitor has no stopped-at record and no Stop or SubagentStop rows.
- A `git -C <dir> add -f` is judged by the branch of the hook's cwd, not of `<dir>` (`[cwd-branch]`).
- The statusline is plain text (the kernel escapes control characters); `show_state_freshness` is
  inert (no STATE.md stamp); phase counts read completed over total; the milestone shown is the one `reports::current` chooses.
- Injection scanning answers a block for a HIGH scan only when `@gsd/security` sets `security.injection_blocking`; it is
  not built, so the scanner is advisory today (ADR 0323). Even then the block cannot stop the read: on Claude Code it
  lands after the tool ran (as upstream's does), and on Cursor, which cannot deny after a tool runs, it stays advisory.
- `validate_commit` lets `-F`, `--fixup` and similar commits through (no message on the command line), and a literal
  `fixup! ...` subject; the heredoc form `$(cat <<'EOF' ... EOF)` is read only for a quoted delimiter, nothing after the
  closing paren, no cleanup directive but `whitespace` (the host reads git's abbreviations and spliced quotes, from the commit's own words) and an `-m` that is not single-quoted (as upstream blocks the
  others). It blocks `git commit -m $MSG` (unquoted) and `-m "" -m "feat: x"`, which upstream lets through.
- The milestone-choice weakness (`v1.9` sorts after `v1.10`, id-string order) is in `smart_entry`, the statusline and
  `session_state`.
- The statusline reads `persistence (1/4)` as "1 of 4 phases complete" (not the phase being executed); its context
  meter has no auto-compact-off branch, so it warns early when compaction is off.
- The workflow marker lasts the session: one `/gsd-*` prompt mutes the workflow guard until the session ends, and a
  skill the model invokes sets none. `sessions/<id>.json` files are never pruned.
- A session patch with no session shows the user a `systemMessage` ("the state patch names a session, and this run has
  none"); a subagent's hook input carries no session, and its patch is dropped with no notice.
- Hooks of the injection family judge a file as in the spec root only when it is a `.spec` file (the kernel calls
  every path "in the spec root" when `spec_root` is `.`).
- `write_guard` continues when an existing file's bytes are unreadable; upstream fails closed. `secret_read_guard`
  reads the raw `command`, not shell words, and denies a command nested past 128 `$( )` spans (in double quotes or in
  a heredoc tag) as `command-too-nested`: upstream's reader recurses without a cap, and a stack overflow lands in its
  fail-open catch (`ON_CRASH = HOOK_ON_CRASH.ALLOW`, `hooks/gsd-secret-read-guard.js:138-140`). It also denies a
  command whose scan reads more than 524288 tokens across its nested scripts, heredoc bodies and readings as
  `command-too-complex`; upstream has no such bound, so a large command runs into its hook's timeout. It reads the
  `$( )` and backtick bodies inside a parameter expansion (`echo ${x:-$(cat .env)}` is denied), which upstream's
  lexer skips by jumping from `${` to the next `}` (`hooks/gsd-secret-read-guard.js:695-701`).
  `prompt_guard` does not scan a Codex `apply_patch`. The Codex "any `session_id` is silent" rule of `read_guard` does
  not hold: Codex payloads carry one and the advice names the Read tool.
- A host without `specforge` on its PATH runs no guard (exit 127 does not block), except `secret_read_guard`, whose
  line is rendered to fail closed (ADR 0324: Claude Code's `"onFailure": "block"`, the guarded `command -v specforge`
  line on Codex and Cursor).
- `secret_read_guard` declares `on_failure` deny: a trap, a timeout or a malformed answer denies the call. Upstream
  fails open by design (`ON_CRASH = HOOK_ON_CRASH.ALLOW`, #3911), so that a bug in a hook on every Bash call cannot
  brick a session; here a guard that cannot judge a command refuses it, as `command-too-nested` and
  `command-too-complex` already do for the shapes known to stop it.
- Hook latency (p50, 20 events, taskboard): `write_guard` 0.13 s, `spec_guard` 0.16 s; the budget is enforced by
  `hooks_guards.rs`.
