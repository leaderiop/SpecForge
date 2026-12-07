# `@gsd/core`

**Status: `@gsd/core` 1.1.0 tracks gsd-core 1.24.0: every upstream item is accounted in [ACCEPTANCE](../parity/ACCEPTANCE.md), which lists the named gaps (hooks are 16 of 29 upstream items, the `specforged` harness is later, Codex and Cursor are unrun). All 50 core host names are served: 44 prompts, 53 commands and 50 slash commands, that is the lifecycle prompts (`/gsd-new-project` to `/gsd-ship`) with their gates and the command `reference`, then the utility, session, configuration, review, git, learning, onboarding and workspace prompts, `/gsd-update`, `/gsd-next` over the read-only command `smart_entry`, and the six `/gsd-ns-*` routers; the foundation and the discuss, specify, research, plan and execute kinds are built, with the collectors that bring commits and tests into the project; the verify kinds (verification, UAT, validation, audit, the broken-window ledger) are built, with their computed values and rules; the 15 hooks; the 15 core agents, the command `record_verdict` and the prompt `spec_phase` are built, and so are the commands and slash commands that read the graph a call receives (ADR 0299), and ten judged rules take an agent's verdict (`gsd/W311`, `W313`, `W315`, `W316`, `E501`, `W525`, `W205`, `E518`, and `E202` and `W203` by the prompt); the plan flow is SpecForge's own (ADR 0378): a plan's `strict_wave` and `gsd/W526` keep plans that share a path apart, `plan_phase` threads a phase's plans through `thread_plan` and `specforge trace --plan` before the plan checker, a phase computes its critical path and a completed plan its estimate error.** The unified GSD meta-model: project,
requirements, milestones, phases, plans, tasks, decisions, research, results, verification, UAT and validation, with
GSD's checks as rules and its commands, agents, prompts and hooks as contributions. Tracks gsd-core 1.24.0 (the crate's
`[package.metadata.gsd] tracks` and the handshake keyword `tracks:gsd-core@1.24.0`).

It declares no dependency on any `@specforge/*` extension and on no other `@gsd/*` extension; the capability
extensions and the profiles declare it as their peer.

## What it declares

| | Declared now | Where |
|---|---|---|
| Kinds | `project` (one per repository: the kernel keeps `singleton` as metadata, `gsd/E108` enforces it), `requirement` (named by its GSD id), `milestone` (scoped by workstream), `phase` (scoped by milestone, named `03`, `03.1` or `999.1`), `workstream`, `retrospective`, `lesson`, `methodology`; `context` (named `02-CONTEXT`, scoped by its phase), `decision` (`D-01`, scoped by its phase or the project, a project decision is `/D-01` from inside a scope; from outside, a phase's is `v1.0/02/D-01`), `deferred_idea`, `phase_spec`, `locked_req`, `interview` (append-only), `edge` and `spec_prohibition` (a spec's edge-coverage rows), `discussion` (its entries append-only, its checkpoint set and cleared), `research` and its eight item kinds (`finding`, `stack_choice`, `pattern`, `pitfall`, `dont_hand_roll`, `open_question`, `source`, `package_audit`), each item scoped by its research; `plan` (named `03-02`, scoped by its phase; a quick plan by its quick id), `task` and `checkpoint` (scoped by their plan, `T1`, `C1`), the must-haves `truth`, `artifact`, `key_link` and `prohibition`, `disposition` (append-only), `user_setup` and `plan_start` (what `start_plan` recorded); `review` (a cross-AI review round, scoped by its phase), `review_concern` (append-only, scoped by its round) and `revision_conflict`; `summary` (scoped by its plan), `deliverable` (scoped by its summary, with computed check statuses), `deviation` (append-only), `commit` (written only by the git collector), `pause`, `handoff`, `blocker` (its `gate` names a tripped TDD gate's task) and `quick_batch`; `verification`, `verify_gap`, `override` (human-only), `human_item`, `uat_session`, `uat_test`, `uat_gap`, `validation`, `validation_row`, `wave0_item`, `manual_check`, `milestone_audit` (its `debt_accepted` only a human sets), `broken_window` and `refactor_proposal`: 61 kinds in all | `src/kinds/`, model in [spec/project.md](spec/project.md), [spec/discuss.md](spec/discuss.md), [spec/plan.md](spec/plan.md), [spec/execute.md](spec/execute.md) and [spec/verify.md](spec/verify.md) |
| Agents | the 15 core agents of gsd-core 1.24.0, bodies ported under MIT (`assets/agents/`), their tools mapped to host tool classes, ten with a compact variant (`specforge.agent_variant`) and each with a model line from `model_overrides.<agent>`. `specforge install <host>` writes them; a judge's file also lists the rules it judges: `gsd-plan-checker` (`gsd/W311`, `W313`, `W315`, `W316`), `gsd-verifier` (`gsd/E501`), `gsd-phase-researcher` (`gsd/W205`), `gsd-integration-checker` (`gsd/E518`); the others judge nothing. A judge's body ends with a section that names `record_verdict`. **The bodies are runnable:** every `specforge gsd <cmd>` a ported line names is a declared command (`tests/port_tools.rs`), and a judge's body ends with a section that names `record_verdict` and the refusals of K17. The attribution notice always names the full file `agents/<id>.md`, also when the compact body renders | `src/agents/`, `src/judged.rs` |
| Commands, prompts | 53 commands (31 write; `reference` prints an embedded workflow, reference or template, and `smart_entry` is read-only: it answers what `/gsd-next` routes by): `record_verdict` records a judge's verdict through `set_verdict`, the read-only `re_verify` lists the verifier's verdicts of a phase or a plan that are not fresh, and the read-only `thread_plan` answers a phase's plans and tasks in order as the agent plan `specforge trace --plan` checks; the plan, summary, checkpoint, UAT, validation, pause, blocker, broken-window, refactor, milestone, review, revision-conflict, quick-batch, lesson and commit-waiver commands write the `H` fields (`contributions/README.md` names the writer of each, a command or the `gsd-git` collector); `health`, `stats` and `progress_report` read the computed values of the graph a command receives (ADR 0299); `phase`, `workstreams`, `cleanup`, `help`, `health`, `stats` and `surface` are also slash commands. 44 prompts and 50 slash commands (43 prompt-backed and 7 command-backed; `execute_plan` has no slash command): the lifecycle prompts `new_project`, `new_milestone`, `discuss_phase`, `spec_phase`, `mvp_phase`, `plan_phase`, `plan_review_convergence`, `ultraplan_phase`, `execute_phase`, `execute_plan`, `verify_work`, `validate_phase`, `add_tests`, `audit_uat`, `audit_milestone`, `complete_milestone`, `ship`, then `next`, `progress`, `manager`, `quick`, `quick_batch`, `fast`, `autonomous`, `pause_work`, `resume_work`, `review`, `review_backlog`, `settings`, `config`, `undo`, `pr_branch`, `milestone_summary`, `extract_learnings`, `ingest_docs`, `onboard`, `workspace`, `update` and the routers `ns_context`, `ns_ideate`, `ns_manage`, `ns_project`, `ns_review`, `ns_workflow`. Each renders upstream's workflow (293 ported assets under `assets/`, each span byte-equal to the vendored v1.24.0 text or an own span of `tests/port.lock`: the lines that named `.planning` or `gsd-tools`, and the spans re-ported to v1.24.0's text, each with its group, none waiting as `resync`; `update` renders a text of ours, because upstream's installs upstream GSD over this one, and a router adds the route table of this install) for claude-code, codex and cursor. A prompt with a subject is gated: `plan_phase` and `ultraplan_phase` by `gsd/E201`, `W204`, `E206`, `W406`, `E516`; `execute_phase` by `E301`, `W309`, `E310` (a half-planned phase), `W311`, `W313`, `W315`, `W318`, `E516`; `execute_plan` by `W318`, `E516`; `complete_milestone` by `E106`, `E511`, `E516`, `E533`, `E535`; `ship` by `E511`, `E512`, `E516`; the others by `E516`. `plan_phase` runs `thread_plan` as its step `thread`, between the planner and the plan checker, and feeds the answer to `specforge trace --plan`: an `ok: false` result is fixed, and the step run again, before the check. `gsd/W506` (a decision of a phase's context that no summary or commit mentions) gates `workflow.context_coverage_gate` | `src/commands/`, `src/prompts/` |
| Collectors | `gsd-git` records each commit that names a plan or task as a `commit` entity in its plan's file: `specforge collect --runner gsd-git --yes`, through the host's git port (no `git` program), and whether each shipped milestone's release tag `v<version>` resolves (`milestone.tag`). Tests are not GSD's to collect: a runner pack (`@javascript/node-test`, `@rust/test`) records them as `@code/core`'s test facts (`specforge collect --runner node-test --no-run` reads node's JUnit report), a `[gsd:<id>]` tag in a test's name names its entity, and a deliverable check's `ref` (GSD's `path#test name`, or a fact's id) names a fact | `src/collectors/` |
| Passes | `derive` (the computed fields: verification status, score and re-verification, UAT totals and status, validation coverage, audit status, the phase `completed` ladder and the window counts; plan, task, summary and deliverable-check status from the commits and the test facts; requirement, phase, milestone, project, workstream and context values), `execute` (`gsd/E401`, `gsd/W403`, `gsd/W407`, `gsd/W408`), `schema_drift` (`gsd/E405`), `roadmap` (`gsd/E101`, `gsd/E102`, `gsd/W103`, `gsd/W104`, `gsd/E108`, `gsd/W109`, `gsd/E206`), `research` (`gsd/W204`), `plan_shape` (`gsd/W323`, `gsd/E302`, `gsd/E303`, `gsd/W304`, `gsd/E307`, `gsd/W308`, `gsd/W309`, `gsd/E322`), `waves` (the computed `plan.wave`, `plan.autonomous` and `plan.strict_wave`), `file_scope` (`gsd/W305`, `gsd/W306`), `wave_collision` (`gsd/W526`), `scope` (`gsd/E312`, `gsd/W317`), `cross_plan` (`gsd/E301`, `gsd/E310`, `gsd/I321`), `scan` (computes the file facts: anti-patterns, debt markers, artifact and key-link states) with `scan_check` (`gsd/E505`), `nyquist` (`gsd/E314`, `gsd/W510`), `verify_rules` (`gsd/E503`, `gsd/W504`, `gsd/E509`), `stale_truths` (`gsd/I527`, from the graph delta), `windows` (`gsd/E513`, `gsd/W514`), `gates` (the guards `gsd/E106`, `gsd/E511`, `gsd/E512`, `gsd/W318`, `gsd/W404`, `gsd/E515`, `gsd/E516`, `gsd/E533` (a breaking API change without a major version bump, from the milestone's computed `api_breaks`), `gsd/E535` (release evidence that does not match the milestone, from its computed `release`), which answer at a gate trigger and are silent on a write) and `verify_paths` (`gsd/E320`, `gsd/W324`; computes `task.verify_paths`, which it reads through the project's files) `fails_when` (`gsd/E507`) and `traceability` (`gsd/W520`, `gsd/E521`, `gsd/W522`; reads the files a complete plan deletes), `decision_coverage` (`gsd/W506`), `probe_rows` (`gsd/E523`), `criterion_baseline` (`gsd/E325`, `gsd/W326`) and `workstreams` (`gsd/E517`) | `src/passes/` |
| Hooks | 15 hooks (r44, K20c): `read_guard`, `write_guard`, `secret_read_guard`, `injection_scanner`, `prompt_guard`, `worktree_path_guard`, `workflow_marker`, `workflow_guard`, `context_monitor`, `context_compacted`, `statusline`, `config_reload` and, under `hooks.community`, `validate_commit`, `phase_boundary`, `session_state`; what each does and does not do is in `contributions/README.md` | `src/hooks/` |
| Rules | `gsd/E105` (an `out_of_scope` requirement has a reason), `gsd/E201` (a context has canonical refs: two declarative rules under one code), `gsd/E107` (generated for each authored timestamp field and block member: first `blocker.resolved.at`), `gsd/E402` (a halted summary says why), the seven declarative `gsd/E307` rules (what each checkpoint kind requires) and `gsd/E319` (a test-tier prohibition names a test) | `src/rules.rs`, `../kit/src/dsl.rs` |
| Code book | all 77 `gsd/` codes of [spec/rules.md](spec/rules.md), each with its `gsd-compat` severity and what `gsd-strict` raises it to; the rules of the others land with their kinds | `src/codes.rs` |
| Settings | the GSD configuration keys `@gsd/core` declares: the 173 core keys of gsd-core 1.24.0's 228 but its containers, and the keys only GSD's docs list (`tests/settings_roster.rs` holds both counts; ACCEPTANCE counts the keys on the same basis), typed with GSD's default, and 13 families (`models.*`, `granularities.*`, …), `specforge.agent_variant`, `specforge.release_exempt` (the package names gsd/E535 does not judge), the ten `specforge.surface.<cluster>` settings that show or hide skills; the 15 `model_overrides.<agent>` keys belong to the `model_overrides.*` family and are set by a preset | `src/settings/keys.rs`, model in [spec/settings.md](spec/settings.md) |
| Profiles | `profile` (`gsd-compat` by default, `gsd-strict`, `gsd-plus`), presetting nine settings (`workflow.windows_enforce` and eight `specforge.*` gates, among them `specforge.interface_gate` and `specforge.release_gate`) and raising rule severities; `model_profile` presets the 15 `model_overrides.<agent>` and `workflow.compact_content` presets `specforge.agent_variant` | `src/settings/profiles.rs` |
| Gates | the eight `specforge.*` gate settings and the `workflow.*` toggles switch off the rules [spec/rules.md](spec/rules.md#setting-gated-rules) lists | `src/settings/gates.rs` |
| Secrets | the key half of the eight search flags (`brave_search_key` … `jina_key`, `serply_search_key`), read from `BRAVE_API_KEY` … `JINA_API_KEY`, `SERPLY_API_KEY`; `github_token`, read from `GH_TOKEN`, for the pull requests ship and pr-branch open | `src/settings/profiles.rs` |

A setting is declared before the round that reads it, so most are inert today; `specforge settings` lists what a
project resolves them to. A rule whose code is in the book is silent until its round.

Under gsd-strict and gsd-plus an edit to a file a verdict cites refuses every gated step, in every phase and
milestone, but the prompts that judge that verdict again on the phase or milestone that holds it, until the verdict is
recorded again. The refusal (`gsd/E516`) names those prompts and that holder, with the flags a run needs
(`/gsd-plan-phase <phase> --research` for a researcher verdict), and every verdict that refuses every run it names, by
the entities that owe it, at most five per holder and judge then how many more: one owed in another phase or
milestone, or one of another judge in the same phase, and one no phase or milestone holds by its own entity. Record
those with `specforge gsd record-verdict`, which no gate refuses; `specforge gsd re-verify <plan> --stale-only` lists
the verifier's verdicts that are not fresh and records nothing. A verdict no prompt's run records again (a quick
plan's, or a researcher's in a complete phase) names `specforge gsd record-verdict` alone.
`specforge.verdict_gate: false` beside the profile is the way out for a project that will not judge again.

## Build, test, load

The family is one Cargo workspace under `gsd/` ([ADR gsd/0001](../adr/0001-one-cargo-workspace-built-on-demand.md)).
Cargo reads the SDK patch from `gsd/.cargo/config.toml`, so run it **in `gsd/`**:

```sh
cd gsd
cargo build --locked -p gsd-core -p gsd-import -p gsd-security --release --target wasm32-wasip2
W=$PWD/target/wasm32-wasip2/release                            # gsd_core.wasm, gsd_import.wasm, gsd_security.wasm
(cd .. && SPECFORGE_SOURCE_GSD_CORE_WASM=$W/gsd_core.wasm SPECFORGE_SOURCE_GSD_IMPORT_WASM=$W/gsd_import.wasm \
  cargo build --locked --profile gsd-source -p specforge-cli --bin specforge --features specforge-cli/source-builtins)
SPECFORGE_BIN=<repo target>/gsd-source/specforge \
GSD_SECURITY_WASM=$W/gsd_security.wasm \
  cargo test                                                   # declaration, roster, profile and CLI tests
```

Every path is **absolute**: `env!` reads the two `SPECFORGE_SOURCE_*` paths from the build's directory, cargo runs the
tests in `gsd/core`, and each test project resolves the component from its own temp directory, so the harness refuses a
relative one. From the repository root, `cargo gate full --only gsd` runs all of it (clippy for native and wasm, the
release build of the three components, the `gsd-source` CLI build, the tests); `cargo gate quick` runs it when `gsd/`
or any crate changed. Plain `cargo gate --only gsd` is `quick`: on a clean tree nothing changed, so it selects nothing
and runs nothing.

The component is vendored: its blob is committed in `wasm/` and embedded in the `specforge` binary a release ships
([ADR 0366](../../docs/adr/0366-gsd-core-is-vendored-as-a-builtin-with-a-size-allowance-of-its-own.md),
[ADR 0373](../../docs/adr/0373-gsd-core-is-vendored-on-a-pinned-rustc-with-its-load-and-size-measured.md)). The CLI
tests drive the `source-builtins` build above, which embeds this crate's source build instead
([ADR 0395](../../docs/adr/0395-the-gsd-suite-tests-its-source-and-tracks-gsd-core-v1-24-0.md)), so an edit here
reaches them in its own commit; the blob follows at `cargo run -p xtask --bin revendor` from the repository root
([../README.md](../README.md#build-order)), and the `builtins` check fails until then.

To use it in a project, add it by name:

```sh
specforge init --name my-project
specforge add @gsd/core                                        # lists @gsd/core in specforge.json
specforge check
specforge settings --extension @gsd/core
```

`specforge init --extensions @gsd/core` enables it at once and writes its starter as `spec/hello.spec`
([src/starter.spec](src/starter.spec)): the `spec` block and one `project` whose required fields hold a value to
replace. It checks with no error or warning.

A path entry for it is refused: a file entry whose component declares a builtin's name reports E028
([ADR 0214](../../docs/adr/0214-a-builtins-name-is-refused-where-extensions-load.md)).

**Requirements.** The prompts' shell blocks need `bash`, `git` and `specforge` on the `PATH`, and no jq anywhere: a value
is read with `--pick` (`specforge query`, `export`, `check`, `settings` and the extension commands, ADR 0325), a document
is read by the agent (`--format context` or `brief`, or a command's own JSON), gh filters its answers with `--jq`, and
data a prompt owns (the quick batch's list) is tab-separated lines. `gh` and the review
lanes' own CLIs (codex, gemini, opencode, ollama, ...) are needed only for the steps that call those services. node is
needed only where the user's own project is JavaScript: the verifier's module and CLI checks
(`node -e "…require('$MODULE_PATH')…"`, `node $CLI_PATH`, at `agents/gsd-verifier.md`) (`KEEP` in
`tests/port_tools.rs`); a dev server is waited for with `specforge wait --url`. `tests/port_tools.rs` keeps jq out of every shell block and inline code run,
and `tests/cli/assets_shell/` runs the rewritten lines with no jq and no node on the `PATH`.

## Folders

| Folder | What |
|---|---|
| [spec/](spec/) | the model: kinds, fields, identity, settings, rules |
| [contributions/](contributions/) | the command, agent and hook rosters |
| `src/` | the extension crate, built to `wasm32-wasip2`: `kinds/`, `passes/`, `rules.rs`, `codes.rs`, `settings/` |
| `assets/agents/` | the 15 agent bodies ported under MIT from gsd-core v1.24.0 (`gsd-<name>.md`, and `.compact.md` for ten), each starting with its notice; `tests/port.rs` compares them with [the vendored upstream files](../parity/upstream/v1.24.0/SOURCE.md) |
| `tests/` | `declaration.rs` (the whole declaration through the SDK's `MockHost`) and one `declaration_*.rs` file per model doc, `provenance.rs` (every authored field's row in [spec/provenance.md](spec/provenance.md): its upstream line or the capability that reads it, ADR 0370 D1), `settings_roster.rs` and `profiles.rs` (against [the frozen upstream roster](../parity/upstream/v1.24.0/SOURCE.md) and the spec), `cli/` (the `specforge` binary on the projects in `tests/projects/`, including `discuss/`, and on the [taskboard](../parity/fixtures/taskboard/)), `cli/plan*.rs` and `cli/parity_plans.rs` on `projects/plan/` and `projects/gate_cutover/`, `cli/execute*.rs`, `cli/collect.rs`, `cli/progress.rs` on `projects/execute/` (git runs with a pinned identity and dates), and `cli/parity_state.rs` on the taskboard's summaries and recorded tests |
| [../parity/](../parity/) | the upstream roster, the taskboard fixture and the `gsd-tools` goldens |

`LICENSE-GSD` is the upstream licence, kept for the text ported from it.

### Where `health`, `stats` and `progress_report` differ from gsd-tools

The three reports answer from the computed values of the graph a command receives (ADR 0299), not from `.planning/`, so
they differ from `gsd-tools` in these named ways (checked against v1.24.0). Backlog (`999.x`) phases are left out, as upstream and
`milestone.progress` do, and `stats` counts the v1 requirements (upstream's checkbox lines) and says `Not Started`.

| Divergence | `gsd-tools` v1.24.0 | `@gsd/core` |
|---|---|---|
| `health.status`, `errors`, `warnings` | `healthy`, `degraded` or `broken` from its rule table | always `healthy` with both lists empty; only the `I001` info is reproduced, `specforge check` is the health check |
| `/gsd-health --repair`, `--context` | supported | refused: the command takes no argument |
| `milestone_version`, `milestone_name` | `STATE.md` | the milestone's id and name; a workstream-scoped milestone reads `ws/v1.0`, not `v1.0` |
| the current milestone | `STATE.md`, the active workstream | the first `in_progress` milestone by node order, else the last: ambiguous with two workstreams in progress |
| `stats.last_activity` | `STATE.md`'s `last_activity` text | the newest summary `completed` date; `null` with none |
| `stats.git_commits`, `git_first_commit_date` | asks git (`rev-list`) | counts the recorded `commit` entities (`gsd-git`): `0` and `null` with none |
| `stats.requirements_complete` | the `- [x]` checkbox lines | requirements of `status` `complete` (a `gaps_found` one is not counted) |
| `percent`, `plan_percent` | `null` unless the phase scope is complete; capped at 100 | always a number, not capped (a summary never outnumbers its plans here) |
| `progress_report` status of a phase nothing has begun | `Pending` | `Pending` (as `progress json`) |
| `progress_report --phase <id>` | no such option: a workflow picks the phase by number from the current milestone | that phase alone, from its own milestone, so a later milestone's phase (or `--reset-phase-numbers`) reads its own counts |

### Waiting on the kernel

ADR 0299 put the computed values and judgements in the graph a call receives, so a command reads a phase's `status`,
and `/gsd-health`, `/gsd-stats` and the progress report are built; ADR 0356 has the host record a context pack, so
`record_research`, `record_spec` and `record_validation` are built on it. K17 closed the E080 treatment of a judged rule's finding, a collector's plan judged before its own report, and the
human-only guarantee on existing entities and deletes (ADR 0297, ADR 0298), and `gsd/E502` is built on top of them.
ADR 0300 serves a commit's source files to the baseline, so `re_verification` reports `previous_status` and
`previous_score` and compares scan states (r39 T13 is built). K20a, K20b and K20c are built (protocol 1.14.0; `@gsd/core` needs a host of 1.15.0 or later, as its guests stamp the SDK's version: a 1.13 host refuses all its commands, prompts and hooks, as one hook declares `file_changed`): the answer commands are a person's, a verdict is trusted against its tests and files, install and uninstall are safe, and the SDK, the wire and the prompts carry what `@gsd/core` asked for (ADRs 0310-0319). What still waits for kernel work:

- **`--ws` is text.** A command or prompt reads its extension's state (`call.state()`, ADR 0310), so `/gsd-workstreams
  progress` (as upstream's does), `/gsd-progress` and `/gsd-resume-work` name the active workstream; the `--ws` argument stays free
  text.
- **The install path.** A host without `specforge` on its PATH: a hook whose policy is deny (the kernel's spec and human guards) fails closed, and an allow hook fails open, as upstream's `node` lines do (ADR 0324).
- **The refactor trigger differs from upstream's.** `propose_refactor` records one proposal per function while one is
  untriaged (it answers `nothing new` and writes nothing, so a hook may call it on every phase event), as upstream
  freezes the anchor. It does not port upstream's anchor on first observation: the baseline is the score of the latest
  *disposed* proposal, so a function that creeps below the threshold in small steps never fires `jump` until it crosses.
- **`specforge <ext> help <cmd>` is gone for every extension.** T17 turned off clap's `help` subcommand on an
  extension's command line (the extension's own `help` command shadowed it). Use `specforge <ext> <cmd> --help`;
  `specforge gsd help` lists the commands.
- **What stays.** A truth's gsd/E501 verdict reads what it cites, and a judgment-tier
  prohibition's gsd/W525 verdict its plan's files and what it cites (ADR 0377), so `record_verdict` refuses either one
  that cites no file of the project and no test, which could never go stale on a code change; an artifact's and a key
  link's read their own files. A must-have owes its verdict once its plan is complete and a plan check while its plan
  is open, so `check` reports no missing verdict on an unexecuted plan's must-haves; and the kernel reports
  `(0 findings)` in every judged message (it counts a list of values, not of blocks). `gsd/E502` counts the test facts
  that name a truth (a `[gsd:<id>]` tag) and the facts its verdict's `cited_tests` names.
