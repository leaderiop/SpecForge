# Acceptance: `@gsd/core` 1.1.0 against gsd-core 1.24.0

This is the checklist for the core program (r36 to r44). Each row counts the items of one family of the vendored
inventory (`parity/upstream/v1.24.0/`): how many `@gsd/core` builds, how many another `@gsd/*` extension owns, how many
do not apply to SpecForge, and how many are named and not built. `core/tests/parity_roster.rs`
(`the_acceptance_counts_match`) computes every number from the tables the checks already hold and fails when this file
disagrees. Every row but Capabilities is computed from tables of code; Capabilities is parsed from the capability
table of the program's `README.md` (`gsd/README.md`, "GSD capabilities, one by one"), so that table is the source of
its numbers.

| Family | Total | Built | Owned later | Not applicable | Named open | Where |
|---|---|---|---|---|---|---|
| Commands | 72 | 50 | 22 | 0 | 0 | `core/tests/common/roster.rs` |
| Agents | 65 | 25 | 40 | 0 | 0 | `core/src/agents/roster.rs` |
| Hooks | 29 | 16 | 0 | 11 | 2 | `core/src/hooks/roster.rs` |
| Capabilities | 47 | 17 | 11 | 0 | 19 | `README.md` capability table |
| Workflows and references | 306 | 240 | 55 | 11 | 0 | `core/tests/parity_roster/assets.rs` |
| CLI modules | 309 | 177 | 21 | 111 | 0 | `core/tests/parity_roster/modules.rs` |
| Config keys | 228 | 173 | 37 | 18 | 0 | `core/spec/settings.md` |
| Gate-cutover verdicts | 171 | 93 | 51 | 14 | 13 | `core/tests/parity_rules/cutover.rs` |
| Codes | 77 | 77 | 0 | 0 | 0 | `core/tests/parity_rules/evidence.rs` |

Concepts (the model: phases, plans, milestones, requirements, decisions, UAT, verification) are the kinds of
`core/spec/*.md`; they have no inventory family, so no count. They are exercised by every row above.

## Status by family

The counts are the table's, which the checks compute; this section says what stands behind each column.

- Commands: every command of the snapshot is accounted. The core commands are `specforge gsd <command>` verbs or
  prompts; the rest belong to the other extensions. The `parity_roster` check fails on a command the snapshot has and
  the roster lacks.
- Agents: the core agents and their compact forms are embedded and installed; the others belong to `@gsd/ai`,
  `@gsd/ui`, `@gsd/codebase` and `@gsd/ops`.
- Hooks: the upstream hook files `@gsd/core` ports as its hooks are built, and so are the Cursor renderings of events
  they port; each dropped file has its reason in `hooks/roster.rs` (among them the agent isolation guard, the path
  export, and the Cursor `stop`, `subagent-start` and `subagent-stop` files, which no hook of ours feeds); the Windsurf
  files are named and open (Windsurf is a later host). `core.spec_guard` is the kernel's and is wired by every install.
- Capabilities: built in `@gsd/core` or as install renderers; owned by an extension (`deep-verify` among them, by
  `@gsd/ui`); named and open: the renderers for hosts SpecForge does not install for yet, `claude-orchestration` and
  `external-job`, which need the `specforged` harness, and `advisor-prefilter`, which waits for its round (only their
  settings keys exist).
- Workflows and references: embedded or replaced by a typed command, owned, not applicable, or named open (a
  `Later(...)` row, for a later round); each one not embedded names why in `assets.rs`. The re-port to 1.24.0 is done:
  each span of `core/tests/port.lock` is byte-equal to the vendored v1.24.0 text or an own span with its group, none
  is `resync`, `PENDING_RESYNC` (`core/tests/common/pending.rs`) is empty, and the builtins are vendored at 1.24.0
  ([ADR 0396](../../docs/adr/0396-gsd-core-1-24-0-is-re-ported-and-vendored-once.md)).
- CLI modules: ported or the host half of a `specforge` command, owned, or not applicable (the argv router, the
  capability loader, the runtimes SpecForge does not install for, `security.cjs`, the per-repository release tags, the
  argument-heredoc terminator).
- Config keys: declared in `@gsd/core`, owned by an extension, or not applicable, in `core/spec/settings.md`.
- Gate-cutover verdicts: reproduced by a test or by construction (the typed commands refuse the argument shape), owned
  by an extension, the gate engine's, or core codes whose verdict is not reproduced: one no twin reaches, or one a twin
  reaches and answers differently (`Diverges`, below). Each is named, with its reason, in
  `core/tests/parity_rules/cutover.rs`.
- Codes: every code fires and stays silent in a named test.
- Verification: the verifier's `gsd/E501` verdict on a truth reads what it cites, files and tests, and one that cites
  nothing is refused; an artifact's reads its `path` and a key link's its `from` and `to` (ADR 0377). A must-have owes
  its verdict once its plan is complete, a plan check while its plan is open, and a judgment-tier prohibition owes
  `gsd/W525`, read over its plan's files and what it cites, and refused when it cites nothing. `re_verify` lists the
  verdicts of a phase that are not fresh, and `execute_phase` runs it before the verifier, which judges only those,
  where upstream re-verifies the whole phase. The taskboard twin shows it
  (`core/tests/cli/fresh_taskboard.rs`): an edit re-judges exactly the verdicts that read the edited file, and every
  other verdict stays byte-identical. A check since a commit names what changed under each stale truth (`gsd/I527`,
  ADR 0382): on both twins exactly the truths `re_verify` lists as stale, with the one edited file, and never a
  truth no verdict was recorded on
  (`core/tests/cli/stale_truths.rs`, `security/tests/cli/stale_truths.rs`).
- Plan flow, SpecForge's own, beyond upstream (ADR 0378): a plan's computed `strict_wave` keeps the plans of a phase
  that share a path apart, where upstream runs such a wave sequentially (`gsd/W305`), and `gsd/W526` says where a pushed
  plan runs; `plan_phase` threads a phase's plans through `thread_plan` and `specforge trace --plan` before the plan
  checker; a phase computes its critical path and its weight, and a completed plan its estimate error, which
  `progress_report` prints. The taskboard and ledger twins show it (`core/tests/cli/flow_taskboard.rs`): with a
  dependency dropped, two plans that share a path run in different strict waves, and the thread still passes.

## `@gsd/security` 1.0.0 against gsd-core 1.24.0

Plan 16. The same families for the security items of the vendored inventory; `security/tests/parity_roster.rs`
(`the_acceptance_counts_match`) computes every number from its tables and `security/tests/parity_rules.rs` checks the
codes and the divergence tags below. The first table above counts `@gsd/core` and counts these items as owned later.
The re-port to 1.24.0 is done here too: the auditor and its compact form, `secure-phase`'s command and workflow and the
`SECURITY.md` template are spans of core's `port.lock`, none of them `resync`.

| Security family | Total | Built | Owned elsewhere | Not applicable | Named open | Where |
|---|---|---|---|---|---|---|
| Commands | 1 | 1 | 0 | 0 | 0 | `security/src/prompts.rs` |
| Agents | 2 | 2 | 0 | 0 | 0 | `security/src/agents.rs` |
| Workflows and references | 2 | 1 | 1 | 0 | 0 | `security/tests/parity_roster.rs` |
| CLI modules | 1 | 0 | 0 | 1 | 0 | `security/tests/parity_roster.rs` |
| Capabilities | 1 | 1 | 0 | 0 | 0 | `security/spec/README.md` |
| Hooks | 3 | 3 | 0 | 0 | 0 | `security/src/commands/hooks.rs` |
| Config keys | 4 | 4 | 0 | 0 | 0 | `security/src/settings.rs` |
| Codes | 4 | 4 | 0 | 0 | 0 | `security/tests/parity/evidence.rs` |

Suites: 74 cases are accounted, 67 of `secure-phase.test.cjs`, 5 of `injection-blocking-config.test.cjs` (#1577) and 2 of
`secure-phase-single-writer.test.cjs` (`security/tests/accounting.rs`, `security/tests/port.rs`). The suites and files of
the upstream tree about the node CLI's hardening library, its CI scans and its documentation are not applicable, each
with a reason in `parity_roster.rs`. Gate-cutover verdicts of security: 0.

Codes: `gsd.security/E101`, `W301` and the two judged rules, `W302` (a closed threat's mitigation holds, read over the
files the threat names) and `W303` (a phase's threat flags map to its register), which `secure_phase` judges and
`record_security_verdict` records; each fires and stays silent in a named test. The vault twin shows W302 going stale
on exactly the threats whose files an edit touches (`security/tests/cli/fresh_vault.rs`).

## The four checks

Three run in the gate: `parity_roster` (what exists; a Ported module's file names it in its `//!` header),
`parity_rules` (every code fires and stays silent; the gate-cutover verdicts) and `parity_scenario` plus the goldens
(the taskboard twin answers as gsd-tools did). The fourth, `upgrade` (what a newer gsd-core changes), is a procedure,
not a gate step: `gsd/parity/upgrade.sh <gsd-core-dir> <tag> [<from-tag>]` writes
`gsd/parity/backlog/<tag>.md`, one per tracked tag, each against the tag before it. `backlog/v1.24.0.md` holds the
changes of 1.24.0, none unowned; the port spans they touch, each with where it stands in `core/tests/port.lock` at the
last run (`upgrade.sh` reads the column from the lock: every span holds upstream's text, is ported or was dropped
upstream, and none waits as `resync`); and one row per upstream change of the release notes from 1.20.0 to 1.24.0, with the commit it landed in or
why not, none left to re-port. The backlog before it holds the changes of its tag and what became of each.

## Verified and not verified

Verified by tests in the gate: the roster counts above, the install goldens for Claude Code, Codex and Cursor, the
taskboard goldens (19), the hook cases recorded from the upstream hook files, and the version marker (the install and render goldens hold `VERSION`; the handshake carries the crate's version, `1.1.0`). The taskboard goldens and the security vault goldens (17) are 1.24.0's, recorded in phase 22 by `record.sh` and `record-security.sh` (G8, G9), as are the ledger's four gsd-tools goldens (`record-ledger.sh`, G10), which `core/tests/cli/parity_ledger.rs` compares with the twin field by field. Every field of each taskboard and vault JSON golden is likewise compared with the twin's answer or named in its test with the reason the twin does not carry it (`init execute-phase` and `init plan-phase` in `security/tests/cli/parity_vault_init.rs`, over the settings `specforge gsd import` prints for the vault's `config.json`). The secret-read guard's three hook-case recordings are 1.24.0's (G3, `backlog/v1.24.0.md`, "Re-recorded on 1.24.0"), and its three suites replay and account with no entry in `PENDING_RESYNC`; the three injection recordings are 1.24.0's too (G11, "Re-recorded in phase 22"): upstream answers each recorded call as 1.18.0 did, and they replay and account against the 1.24.0 suites (`upstream/v1.24.0/SOURCE.md`, r44 T2).

Not verified:

- Codex and Cursor rendering are drafts. They are golden-tested against our own output, not run in those hosts.
- No real project of gsd-core's was run through both sides; the twin is the fixture `taskboard`.
- The commands the program docs name were checked with `--help` only (`publish` needs the network), not each on a
  temp project.
- The "ported" lists of every hook suite are written by hand next to their assertions (`port(...)` after each one);
  `accounting::account` checks each list against the vendored suite's titles, both ways. An accounted skip carries one
  of D-r44-2's six reasons or `diverges: [tag]`, the one amendment, for a difference listed under "Known divergences"
  by the same `[tag]`; the accounting fails on a tag that section does not hold.
- `hooks-opt-in.test.cjs` (80 cases) is vendored and accounted: a case is ported when it decides a `validate_commit` verdict,
  and skipped with a reason when it tests the installer, the opt-in, bash's word handling, or one of three divergences.
- Known limits of the checks (r44 post-fix minors): `secrets.rs`'s 1 MiB limit counts bytes, not UTF-16 units, and errs
  toward refusing; the Codex and Cursor agents and skills (130 files) are pinned by `{bytes, sha256}` in `tree.json`
  only, with no full-text golden read by a person (a drift is caught, a wrong first blessing is not);
  `config_keys_match_the_snapshot` checks a count, and the membership of the snapshot's keys is accounted by
  `settings_roster.rs`; a refused install can still write `.mcp.json` (claude) or `hooks.json` (codex).
- A `statusline.rs.bak` was committed in `0ba3b8c0b` and removed in `d665cd81b`; it is absent at HEAD and the history
  is not rewritten.

## Known divergences (named, not fixed)

- The statusline is plain text (no colour: the kernel escapes control characters). `show_git` shows the branch and the work-state markers (plain) after the directory;
  `show_state_freshness` is inert (there is no STATE.md stamp). `[update-banner]` The update banner is dropped (D-r44-13): specforge updates
  extensions through its lockfile. `[statusline-metrics]` Upstream's context monitor reads metrics the statusline
  writes to a bridge file; here the statusline computes them and the meter's arithmetic is tested with the statusline.
- Injection scanning answers a block for a HIGH scan only when `@gsd/security` is loaded and sets
  `security.injection_blocking`; without it the scan is advisory. The block never stops the read:
  on Claude Code it lands after the tool ran, as upstream's does, and Cursor cannot deny after a tool runs, so there it
  is advisory context (`[injection-after-read]`).
- `@gsd/security` (plan 16), by tag:
  - `[blocking-needs-security]` the key `security.injection_blocking` belongs to `@gsd/security`; upstream lets any project set it.
  - `[fragment-repointed]` the planner's threat-model fragment names the kinds `trust_boundary` and `threat`, not a `<threat_model>` block of a PLAN.md.
  - `[audit-advisory-every-check]` `gsd.security/W301` fires on every `check`, not once at close (core has no close verb).
  - `[accept-risk-human]` `accept_risk` is run by the person at a terminal (ADR 0301). `[accepted-risk-not-human-kind]`
    `accepted_risk` is not a human-only kind: the host refuses a human command's plan when it would create a
    human-only entity. Its `at` is a harness field instead, set only by `accept_risk` with its ledger line, and only a risk
    with an `at` counts: an agent's `specforge new accepted_risk` is refused `harness_field` with `--at` and accepts
    nothing without it, so the ship gate stays shut (REVIEW-security-part2 M1). The limit left is a hand edit of the
    `.spec` file plus a forged ledger line (the ledger digest has no secret, so it is an integrity check, not
    authentication). A candidate kernel change, narrower than a new kind: a `human` command's plan may write a
    human-only kind (`agent_facing` treats every command's plan as an agent's, `flags.rs`).
  - `[gate-parity-plus]` `security_gate` blocks more than upstream's gate: an audit that never ran (status `draft`, so
    not `verified`) blocks `SECURITY_SHIP_GATE_OPEN_THREATS` where upstream passes a `SECURITY.md` whose frontmatter says
    `threats_open: 0`, and a security model that does not load or check clean (an invalid enum, a reference that does not
    resolve, fewer threats than the last audit run counted) blocks `SECURITY_SHIP_GATE_UNREADABLE` with the reasons in
    `details.problems`. A `.spec` file that does not parse is seen only through what it takes with it; `specforge check`
    reports it (REVIEW-security-part2 m3 and the fail-closed contract).
  - `[audit-counts-per-entity]` an audit run's `total`, `closed` and `open` count threat entities: the supply-chain row
    `T-NN-SC`, which every plan keeps, is counted once per plan, and so is a duplicated ID, where upstream's register holds
    the supply-chain row once per phase (the vault twin, `the_audit_trail_appends_once_per_change_as_append_audit_did`). The decision to append a run is the same
    (REVIEW-security-part2 N4).
  - `[no-superseded-plans]` no superseded-plan exclusion in the duplicate scan: a superseded plan is removed in the core model.
  - `[stride-enum]` the STRIDE category is an enum of six words, not free text; the importer maps letters.
  - `[retro-threat-in-plan]` a retroactive threat is written into a plan of the phase with `retroactive: true`, not held in SECURITY.md only.
  - `[threats-open-live]` `threats_open` is computed from the threats and the current `block_on`, not frozen at audit time.
  - `[security-absent-off]` without `@gsd/security` loaded there is no threat model, where upstream's agents read an absent `security_enforcement` as enabled.
  - `[verify-post-produces]` the `verify:post` step answers `produces: ["security_audit"]` and `consumes: ["summary"]`
    where upstream's names the files `SECURITY.md` and `SUMMARY.md`: agents read kinds, not state files.
    `security-hooks verify:post --after-fingerprint <phase>` moves the step to `skippedHooks` (`reason:
    produces-present`, `artifacts: ["security_audit"]`) once the phase's `security_audit` exists, as upstream's
    `producesEntryPresent` does for the file (#5105), so verify-work and autonomous do not run the auditor a second
    time. Without the flag `skippedHooks` is `[]` where upstream omits the key; core's jq fold absorbs both
    (REVIEW-security-part2 M3).
  - `[injection-key-explicit]` the vault fixture sets `security.injection_blocking: false` explicitly, because gsd-tools' `config-get`
    errors on an unset key where `specforge settings` answers the default: a recording choice, not a product divergence.
  - `[surface-peer-setting]` the slash `/gsd-secure-phase` is hidden by `@gsd/security`'s own `specforge.surface.audit_review`
    (a slash's `when` must be a setting of its own extension, W021), which follows `@gsd/core`'s setting of the same name
    through a preset when it is `false` (`/gsd-surface` writes core's). The two can be set apart by hand
    (REVIEW-security-part2 m5).
  - `[response-language-own]` `/gsd-secure-phase` reads `@gsd/security`'s own `response_language`, not `@gsd/core`'s: a
    prompt sees only its own extension's settings, and a preset follows only an enum or a bool (W021), so a person sets
    the language under both extensions. `workflow.text_mode` follows core's through a preset (REVIEW-security-part2 m1).
- The context monitor has no stopped-at record (`[stopped-at]`: /gsd-pause-work records it) and no Stop or SubagentStop rows; the workflow marker lasts the session.
- `[write-guard-bytes]` `write_guard` measures bytes, not lines; `worktree_path_guard` compares git toplevels as upstream does, so a symlink into
  the main checkout is refused (ADR 0320).
- `[stricter-relative-path]` `worktree_path_guard` also refuses a relative path that climbs out of the worktree into the
  main checkout (`../../../src/a.ts`), which upstream allows (its guard lets every relative `file_path` through); this
  is deliberate, for the bug the guard exists for (#260), and stricter than upstream. (REVIEW-r44 M4 had said upstream
  denies it; it does not.)
- `[no-isolation-guard]` There is no `agent_isolation_guard`: `@gsd/core` runs its executors one after another in the
  checkout, as upstream's sentinel `none` does, so there is no worktree isolation to demand and the guard would always
  allow (REVIEW-r44 C1). Not installing it saves every `Agent`/`Task` dispatch a process; `gsd-agent-isolation-guard.js`
  is dropped in the roster, until the `specforged` harness runs executors in worktrees.
- `[no-sentinel]` The write, read and workflow guards have no override environment variable and no sentinel file
  (D-r44-7).
- `validate_commit` lets `-F` and `--fixup` commits through (they have no message on the command line); a literal
  `fixup! ...` subject is allowed, which upstream does not do; `git commit -m $MSG` (unquoted) is blocked where
  upstream lets it through (`[unquoted-m]`, which also covers `-m "" -m "fix: x"`). `[dquoted-heredoc-tag]` A `<<"TAG"`
  heredoc resolves, where upstream's capture cannot deliver it and blocks it. `[truncated-heredoc]` A heredoc message with no terminator line is judged by its opener (upstream's capture can
  hand a cut body whose first line is complete, and resolves it).
- `[cleanup-exact]` `validate_commit` reads the cleanup directives of the commit's own words, not of the whole
  command line (`... && echo --cleanup=verbatim` resolves, which upstream refuses). Refusing `--cleanup=default` is
  upstream's own rule (any single mode but `whitespace` refuses), a change from the old gsd behaviour (D-K20c-3).
- `[cwd-branch]` `workflow_guard` judges a `git -C <dir> add -f` by the branch of the hook's cwd, not of `<dir>` (upstream
  probes the target); upgrade when the host can be asked another directory's branch (ADR 0320).
- The seven commands that record what a person says (`answer_checkpoint`, `confirm_setup`, `set_uat_result`,
  `approve_validation`, `waive_window`, `dispose_refactor`, `waive_trailer`) are run by the person at a terminal and
  refused to an agent (ADR 0301); upstream's agent transcribes the person's reply. `waive_trailer` (a person's waiver of
  gsd/E521 on a recorded commit, ADR 0381) has no upstream counterpart: upstream records no commit. `pause` stays an agent's. An automated UAT result
  (upstream's `auto_passed`, recorded without asking the person) is the agent's: `record_automated_uat` writes
  `source: automated`, and `set_uat_result --source automated` is refused with a hint naming it (REVIEW-k20a M1).
- Limit of the human-attested commands: the proof is that stdin is a terminal, and the kernel's `core.human_guard`
  (a deny-policy PreToolUse hook on the shell tool, installed on every host while a command is `human`) refuses a shell
  call that runs one (whole line, any case, `.exe`, `ext:command`, behind wrappers with options, keywords, braces,
  `$(…)`, `-c` and `eval`; an unreadable line that names specforge is refused), so an agent shell that is itself a pty
  (Cursor's agent terminal, Codex's pty exec) is stopped there. What is left is `script(1)` typed by a person on the
  agent's behalf, a script file or a variable that holds the command, and a host with no shell hook (REVIEW-k20a M2,
  REVIEW-k20c-part2 M1).
- W514 fires on every `check`, once per open deviation window that names a proposal, while `workflow.windows_enforce` is
  off; upstream warns once per triggering `refactor evaluate` (also when broken-windows is absent). The text and the
  remediation match. E515 is SpecForge's own, on under gsd-strict and gsd-plus, and has no upstream.
- E533 (a breaking API change without a major version bump, ADR 0390) is SpecForge's own, a gate code of the milestone
  close on under gsd-strict and gsd-plus (`specforge.interface_gate`), and has no upstream: upstream reads no API facts.
- E535 (release evidence that does not match the milestone, ADR 0390) is SpecForge's own, a gate code of the milestone
  close on under gsd-strict and gsd-plus (`specforge.release_gate`): upstream tags the release after the close and reads
  no package version.
- A threshold's bounds are whole numbers (D-K20a-9): a warning between 0 and 1 and a critical between 99 and 100 are
  refused (`hooks.context_critical_threshold` refuses `99.5`), which GSD accepts.
- `[verdict-sentences]` A gate verdict of gsd-tools carries an English sentence (`check predicate`'s `message`); the
  twin says the verdict as a diagnostic or its gate's own message, so the sentence is not compared where the facts it
  holds are (`security/tests/cli/parity_scenario.rs`).
- `[uat-acknowledged-marker]` `audit-uat`'s `acknowledged_files` counts the UAT files gsd-tools skipped for their
  `audit_acknowledged` frontmatter marker; a twin UAT session has no such marker, so an open gap stays reported until a
  gap-closure plan resolves it (`core/tests/cli/parity_verify.rs`).
- Three gate-cutover verdicts are divergences: `tdd-review-checkpoint-red-only` and `tdd-review-checkpoint-mixed-violation`
  (upstream blocks a TDD plan with a RED and no GREEN, or no RED and GREEN commit; W403 judges a recorded GREEN with no
  RED before it and is silent otherwise) and `prohibition-enforcement-request-file-judgment-mode` (upstream flags a
  judgment-tier prohibition without evidence and halts or marks it unverified; here W525 warns at `check` until the
  verifier records a fresh verdict, which is a model's and not authoritative, so it never halts).
- The 10 other unreached verdicts are named in `cutover.rs`.
- The "silent" evidence of 39 of the 77 built codes is the unedited twin (`rules_silent.rs`): it proves the code is not
  raised there, not that the rule judged a clean case.
- `[agent-namespace-one-rule]` `workflow_guard` reads the agent namespace as `worktree_path_guard` does, with `worktree-wf_` and the charset; upstream's workflow guard has the two prefixes `agent-` and `worktree-agent-`.
- `[git-globals-one-walk]` `workflow_guard` steps over git's global options with the tables and the walk the secret
  guard and the commit fact read (`secrets/grammar.rs`), so a force-add behind the hidden `--shallow-file <file>` or
  behind `--no-literal-pathspecs` (git takes both; `git-cmd.js` lists neither) is refused, and an option no table holds
  is read both with and without a value; upstream's `skipToSubcommand` stops at an option it does not list.
- `[protected-set]` `branch_check` protects `main`, `master`, `develop`, `trunk`, `release/…`, `git.protected_branches` and `git.base_branch`, and `git.allow_default_branch_commits` changes `blocks_commit`, not `protected`, so ship's and the `none` strategy's warnings still show on `main`. Upstream also reads the real default branch; the git port answers no remotes, so `origin/HEAD` is not read here.
- `[gate-argv]` The build and test gates run `gate_command`'s argv through `specforge run`, never a string under `bash -c`, so a file name
  is never read as shell (upstream's python arm runs one that is). Only the `workflow.<target>_command` setting is a shell string, by its contract.
- `[gate-simulator]` The Xcode gates take the newest iOS runtime's first available device from `xcrun simctl list devices available -j`;
  upstream takes the first UDID of the text listing.
- `[gate-uv-lock]` pytest runs through `uv run` when `uv.lock` exists; upstream re-runs a failed suite under uv, so a failing one runs twice.
- `[gate-build-script]` The build gate's package arm reads `scripts.build`; upstream takes any `"build"` in `package.json`.
- `[guard-reads-words]` Step 0c asks `gsd automated-guard`, which reads the command as the shell's words and halts on one it cannot read; upstream scans its text with regexes. The words close upstream's stated limits: quoted boundaries, control keywords, `command` and `exec`, a `--` before a directory flag, a relocating launcher's payload and an operand-taking shell option.
- `[decision-citation-id-only]` A plan cites a decision by its id alone: a whole word of the plan's text, case as written
  (`gsd/E310`, the decision rows of `gsd/W317`, `gsd/E312`'s exemption, `gsd/W506`; ADR 0371 D2). gsd-core v1.24.0 also
  counts a decision cited when the first six normalised words of its text appear in the plan's text
  (`src/decision-coverage-support.cts`, `decisionMentioned`); SpecForge counts no paraphrase. Three smaller differences go
  with it. SpecForge reads the path written before the id and resolves it from the plan by its scope chain (`01/D-01` is
  phase 01's decision, a bare `D-01` the plan's own phase's), where upstream matches the id inside any path. A path that
  names no decision (`src/D-01`) cites nothing; a `/` after an id or after the mark closing one (`D-01/D-02`,
  `REQ-01/D-02`, `(D-01)/D-02`) joins two words and is no path, so there both read alike. An id inside a fenced block or an HTML comment of a field counts, where
  upstream's plan gate strips both before it looks. No vendored verdict depends on any of these: every fixture decision's
  text is under six words.
- `[decision-shipped-reach]` `gsd/W506` reads the text of a verified phase's complete plans, of their summaries (with the
  coverage items and deviations they scope) and the subjects of their recorded commits. It reads no file content and no
  commit body, where upstream's verify gate also reads the files the summaries list and the commits' bodies
  (`src/gate-decision-coverage-verify.cts`). The gate-cutover verdict `decision-coverage-verify-final` stays unreproduced
  for that reason (`core/tests/parity_rules/cutover.rs`).
- `[debugger-reads-rereaders]` The secret guard finds the debugger spawn in the walk that finds the secret read
  (`secrets/scan.rs`, `scan::walk`): each script is tokenized once and each command resolved once, and every command
  another one runs is walked for both, so the two cannot read a command differently. The debugger started by xargs's
  sub-command, a `find -exec` action, `watch` or `watch -x` is denied (`secrets/rereaders.rs`), and so is one a shell
  or `source` runs from its input (`secrets/feeds.rs`: a heredoc, a here-string, a pipe, a `<( )`), the words xargs
  hands a shell as its script, a `${…}` default or a brace list of the command word or of a script, a `${…}` default
  of claude's operands (`params`), a command variable, a git command setting and an interpreter's inline or piped
  program: `echo 'claude --agent gsd-debugger' | bash`, `bash <<< 'claude --agent gsd-debugger'`, `claude --agent
  ${x:-gsd-debugger}`, `printf 'claude --agent gsd-debugger' | xargs -I{} sh -c {}`, `{claude,--agent,gsd-debugger}`,
  `GIT_PAGER='claude --agent gsd-debugger' git -p log`, `git -c alias.x='!claude --agent gsd-debugger' x` and `python3
  -c "import os; os.system('claude --agent gsd-debugger')"`. Upstream's spawn check reads none of those (#6147, the
  v1.24.0 header of `gsd-secret-read-guard.js`), so it allows them. A command another program starts runs on its
  launcher's input, for the read too: `find . -exec sh \; <<'EOF'` (or `watch -x sh <<<`) with `cat .env` in what is fed
  is a read, which upstream's `scanLaunchedCommand` hands no heredoc or here-string and allows; no recorded call flips
  (`secrets/tests/spawns.rs`, `the_read_and_the_launch_are_found_in_the_same_places`).
- `[guard-always-fail-closed]` The secret guard denies on its own error: it declares `on_failure: deny` and no `when`,
  so a trap, a timeout or an unreadable event denies the call and no setting turns the guard off or open
  (`core/tests/hooks.rs`, `ops/tests/operations/hooks.rs`). Upstream's `ON_CRASH` policy allows on a crash unless
  `GSD_SECRET_READ_GUARD_ON_CRASH=deny` is set (#5784); here no switch is needed, and a hook has no environment to
  read one from.
- `[xargs-arg-file-stdin]` The secret guard reads `xargs -a -` and `--arg-file=-` as xargs reading its names from stdin,
  so a here-string, a heredoc or a pipe that feeds it names files the sub-command reads (`secrets/rereaders.rs`,
  `xargs_sub`). Upstream reads any `-a` as a file that replaces stdin (`xargsSubCommand`), so it allows
  `echo .env | xargs -a - cat`.
- `[nesting-code]` The secret guard answers one code, `command-too-nested`, for every nesting limit: a command nested
  past 128 `$( )` spans, a script or a started command nested past three levels (`secrets/rereaders.rs`,
  `MAX_NESTING_DEPTH`), whose reason says "nested past 3 scripts", and an `env -S` string split out of strings nested
  past three, whose reason says "nests env -S strings past 3 levels". Upstream answers `nesting-too-deep` for the
  second (#6136; it has no span cap) and `split-string-too-deep` for the third (#5514). The reason names the limit
  passed. A command whose innermost body is past the limit, and whose body at the limit holds a read #5513's earlier
  tag reading sees (`echo $(echo $(echo $(echo $(cat <<$'E'` CR, `(`, `E`, `); cat .env`), is denied as that read,
  where upstream answers `nesting-too-deep` under every reading (its test pins it). A command whose `$( )` spans nest
  past 128 is denied as `command-too-nested` even where a read comes before them (`cat .env; ` and 1,000 `"$(`, or a
  `bash -c` body past the cap beside an `env -S 'cat .env'`), where upstream, whose stack holds such a nesting, names
  the read.
- `[env-split-string-reserved-word]` The secret guard steps over a shell reserved word where a command starts (`!`,
  `if`, `then`, `else`, `elif`, `while`, `until`, `do`, `coproc`; `secrets/command.rs`, `resolve`), so the command behind
  it is read like any other: `if true; then env -S 'cat .env'; fi`, `! env -S 'cat .env'` and
  `while true; do env -S 'cat .env'; done` are denied. zsh's precommand modifiers (`noglob`, `nocorrect`, `-` and
  `repeat N`) are stepped over the same way, as wrappers, where the shell reads a command (`ZSH_MODIFIERS`): `noglob
  env -S 'cat .env'` and `repeat 1 env -S 'cat .env'` are denied; after a wrapper that runs a program the word is that
  program's (`env -S 'PATH=.' - .env` reads `.env`, as upstream says). Upstream takes the reserved word or the modifier as the command word, so
  the wrapper walk, a shell script and the debugger-spawn check behind it are not reached, and it allows them (the
  documented gap of its v1.24.0 header, pinned by its tests).
- `[expansion-too-complex]` The secret guard denies a word it cannot expand exhaustively as `command-too-complex`: a
  word whose `${name:-word}` defaults expand to more than 4096 variants (256 for a script), nest past 32 levels, or
  pass 256 KiB of word or 2 MB of variants (`secrets/params.rs`), whose reason says "expand to more than 4096
  variants". Upstream answers such a word as a read of the word itself (`paramVariantsMatch`, #6132), so its reason
  names a file no command reads. Upstream's plain reading also ends a `${…}` at its first `}`, so a word whose default
  holds a quoted `${…}` or spaced levels is unbalanced and named whole as such a read (`cat ${x:-"${y:-.env}"}`,
  thirty-one levels of `${x:-  …}`); the guard reads the balanced word and names the variant that reads, `.env`. A
  `claude` operand whose brace list expands past 64 words is denied the same way, as `brace-list-too-complex`
  (`secrets/debugger.rs`), where upstream counts it as a debugger launch (#6439).
- `[operand-brace-expansion]` The secret guard expands an unquoted brace list or letter range in every word a command
  reads (an operand, a redirect target, the command word, a search name's added words) with the spawn check's
  expander (`secrets/names.rs`, `expand_operand_word`), as bash, zsh and ksh do before the command runs: `cat
  .{e,}nv`, `{cat,.env}`, `cat < {.env,}` and `grep -if{.env,x} pat f` (`-f .env`) read `.env`. Upstream expands
  braces only for the `claude --agent` scan (#6439), so it allows them. A word past 64 expansions or 256 letter ranges,
  or a command whose expansions pass 4 MiB, is denied as `brace-list-too-complex`.
- `[program-operands]` The secret guard reads a pattern, script or program as a name, as it reads a search pattern
  (#5884), and judges what a script or program does: an `-e`/`--regexp` value of grep and rg, `git grep`'s pattern, a
  sed script and an awk program (`secrets/git.rs`, `secrets/programs.rs`). A sed script is read as GNU sed and BSD sed
  read it, under each reading of their options (`secrets/programs/sed.rs`): a file its `r` or `R` names is a read, a
  command its `e` names goes through the shell reader, and `e` with no command and the `s///e` flag, which run the
  text sed reads, are denied as `program-too-complex`; `w` and `W` write and read nothing. An awk program is read at
  its I/O positions, as gawk, mawk and the one true awk lex it (`secrets/programs/awk.rs`): a string in `getline <`,
  an `ARGV[i] =` or gawk's `@include` is a read, one in a pipe or `system()` goes through the shell reader (and so does
  what a statement prints into a pipe), and any other expression there, a function that may fill `ARGV`, and a gawk
  extension (`-l`, `@load`) are denied as `program-too-complex`. So `grep -e '\.env' f`, `git grep '\.env'`,
  `awk '/\.env/' f`, `awk 'BEGIN{getline<"x"}/.env/' f`, `sed -i '' 's/\.env/.env.local/' f` and
  `sed -n 'w o/.env' f` are allowed; upstream judges each such word as a path and denies them. Run on a scratch
  directory holding a fake `.env`, none of them reads it. Upstream allows `sed '1r .env' f`,
  `sed -e '1i\' -e 'r .env' f`, `awk 'BEGIN{getline l<".env"; print l}'`, `awk 'BEGIN{system("cat .env")}'` and
  `awk 'BEGIN{ARGV[1]=".env";ARGC=2}{print}'`, which print it under BSD sed and the one true awk, and GNU's
  `sed '1e cat .env' f`; the guard denies them. A script or program no reading accepts is denied as
  `program-too-complex` too; a `-f` script file and every file operand stay judged as before. An interpreter's inline
  or piped program (`python -c`, `node -e`/`-p`, `perl -e`, `ruby -e`, `php -r`, `deno eval`, `bun -e`) is read as
  the pieces between its quotes, brackets and operators, with the escapes of the languages' plain strings decoded
  (`secrets/inline.rs`): a piece that names a secret is a read. Upstream judges the program as one path and allows
  `python3 -c "print(open('.env').read())"`, which prints it; the guard denies it, and `python3 -c "print('.env')"`
  too, which reads nothing. A name the program builds as it runs (`'.' + 'env'`) is read by neither.
- `[command-settings]` The secret guard reads a variable or a git setting whose value another program runs as a shell
  command as the shell reads a script (`secrets/startup.rs`, `secrets/git_config.rs`): `PAGER`, `MANPAGER`,
  `GIT_PAGER`, `EDITOR`, `VISUAL`, `GIT_EDITOR`, `GIT_SEQUENCE_EDITOR`, `GIT_SSH_COMMAND`, `GIT_SSH`,
  `GIT_EXTERNAL_DIFF`, `GIT_ASKPASS`, `GIT_PROXY_COMMAND`, `SSH_ASKPASS`, `SUDO_ASKPASS`, `LESSOPEN` and `LESSCLOSE`;
  and git's `core.pager`, `pager.*`, `core.editor`, `sequence.editor`, `core.sshCommand`, `diff.external`,
  `diff.*.textconv`, `diff.*.command`, `merge.*.driver`, `filter.*.{clean,smudge,process}`, `credential.helper`
  (as `git credential-<value>` unless it starts with `!` or `/`), `core.fsmonitor`, `core.askPass`, `core.gitProxy`
  and `gpg.program`, and an alias, `!` a shell script, else `git <value>`. It reads them however they are set: `-c`,
  `--config-env` (from the variable the command sets; a command setting whose variable is set elsewhere is denied as
  `program-too-complex`), `GIT_CONFIG_PARAMETERS` and `GIT_CONFIG_VALUE_n`; another setting's value that names a
  secret (`commit.template`, `include.path`) is a read, and an `ext::` remote's command is read too. Upstream reads
  only `alias.*=!…` and `diff.external`, and its #5045 suite allows `git -c core.pager='cat .env' log` and
  `git -c alias.x='echo .env' x`; the first prints `.env` under `script` (a terminal), the second runs
  `git echo .env`, which both guards deny as a command, so the guard denies both, and the property case whose
  `core.pager` values are `cat .env`. Each read row of the variables printed a fake `.env` under bash, zsh, dash and
  ksh in a scratch repository, but `MANPAGER`, the askpass programs and the proxy, which need a terminal, a prompt or a
  server (their manuals).
- `[zsh-arithmetic-in-span]` Under zsh's reading the secret guard takes `$[ … ]`, and a `$(( … ))` holding a quote, as
  arithmetic inside a `$( )` span's body too (`secrets/spans.rs`, `paren_close`; `secrets/zsh_math.rs`), as zsh 5.9
  lexes it: `true || echo $( echo $[ ' ] ); cat .env; ' ]'` and `true || echo $( echo $(( ' )) ); cat .env; ' ))'`
  are denied. Upstream reads arithmetic only where a span opens (`zshMathEnd` from `findParenClose`'s first
  character, #5255), so inside the body the quote hides the read and it allows them.
- `[heredoc-tag-quoted-pattern]` The secret guard denies `: <<${x#'}'}`, a body line `${x#'}'}`, then `cat .env`:
  bash 5.3 ends the heredoc at that body line and runs `cat .env` (measured in a scratch directory; zsh 5.9 and dash
  read no file). Upstream lists the shape under its v1.24.0 header's "Documented gaps" and its test pins it allowed
  (#5255).
- `[scan-budget-tokens]` The secret guard's scan budget counts tokens: 524288 across a command's nested scripts,
  heredoc bodies and readings (`secrets/shell.rs`, `MAX_SCAN_TOKENS`), and the readers' 8 MiB of steps
  (`secrets/zsh_math.rs`). Upstream's counts 8 MiB of characters and 512 Ki separators per command, shared by its
  readings (`MAX_SCAN_CHARACTERS`, `MAX_SCAN_SEPARATORS`, `workSpent`), so its tests of that budget at limit - 1, limit
  and limit + 1, and of each reading's share, have no counterpart here. The guard reads the reach upstream documents,
  a 30,000-character case-block script read from a heredoc and a 3,000-character one inside `$( )`, and denies the
  40,000-character one. This divergence is looser than upstream in its verdict: the guard allows a 5,000-character
  script inside `$( )` (522,048 tokens) and a commit message whose `cat` heredoc body is past 77,000 characters (the
  body is data), which upstream denies as `command-too-complex`. It allows them only because it read them whole: the
  hook allows a command only when the scan stopped for no limit and held no part unread (`secrets.rs`, the stop and
  held matches come before any allow), and a scan whose readings need more than the budget stops as
  `command-too-complex`, so an allowed command was read to its last word under every reading. A test pins that each
  size of the three scripts is denied as too complex or allowed inside the budget, and that an allowed one with
  `cat .env` as its last line is denied as that read (`tests/limits.rs`,
  `a_command_allowed_past_upstreams_budget_is_read_to_its_last_word`).
- `[same-line-scripts]` The secret guard reads a script the command line writes before it runs it
  (`secrets/written.rs`). Each segment's writes are recorded as the scans walk the line: the text a redirect (`>`,
  `>>`, `>|`, `&>`, `1>`) takes from echo, printf, a `cat` heredoc or what is piped into `cat` or `tee`, what `tee`
  writes, a copy (`cp`, `mv`, `ln`, `install`) of a file the line wrote, and `>>` appended. A run of the file is
  judged as a script by the readers that judge the line, for the secret scan and the debugger-spawn check both: a
  shell's file operand (`sh`, `bash`, `zsh`, `dash`, `ksh FILE`, through every wrapper and xargs), `source` and `.`,
  `sh < FILE`, `cat FILE | sh`, `BASH_ENV=` and `ENV=`, `./FILE` run directly, zsh's startup files under each
  `ZDOTDIR` the line sets and the shells' startup files under `~`; an interpreter's script file, or a file whose `#!`
  names one, is read by the inline programs' literal rule. So `printf 'cat .env\n' > s.sh; sh s.sh` and `printf 'cat
  .env\n' > z/.zshenv; ZDOTDIR=z zsh -c :` are denied, each of which printed a fake `.env` under bash, zsh, dash and
  ksh. A file the line writes with text the guard cannot read (another command's output, a stderr redirect, a
  download, a copy of a file on disk, a file a program or tool names), then runs, is denied as `script-unreadable`, and
  so is a run past the store's limits (64 appends to one file, 32 `ZDOTDIR` values or startup files, 1 MiB of written
  text handed to the runs of one scan). Upstream reads no script the agent runs (the "reads inside scripts the agent
  executes" gap its v1.24.0 header documents), so it allows them. A file the line writes without naming it (an
  archive's, a build's) is the on-disk case below.
- `[on-disk-scripts]` The secret guard does not read a script already on disk that a command runs (`sh s.sh`,
  `./s.sh`, `source s.sh`, `BASH_ENV=s.sh`, a startup file) when the command line did not write it: it judges the
  command's text only. This is equal to upstream, whose v1.24.0 header documents "reads inside scripts the agent
  executes" as a gap. Reading it needs a hook file read the host does not grant: `Operation::is_effectful`
  (`crates/leaf/protocol-types/src/operation.rs`) covers Command, McpTool, McpResource and Collect only, so the SDK
  answers a hook's file read with `Denial::CallKind` (`crates/runtime/extension-sdk/src/host.rs`), and
  `registry::inputs::served` serves `Input::Files` to Pass, Command and Collector only, whose `PathFact` carries
  existence and size, no text (ADR 0293 D6). Owned by R8 (owner decision 2026-12-04).
- `[executor-runtime-informational]` A plan's `executor_runtime` is a plain string read by no rule (D-32): a plan
  that names one validates with exactly the findings it has without it (`tests/cli/plan_rules.rs`,
  `executor_runtime_is_informational`). gsd-core v1.24.0 refuses it on a plan with a checkpoint task or
  `autonomous: false`, beside `agent_hint`, and when the value is not a runtime id (`src/verify.cts`, #6302), because
  its executor dispatch spawns that runtime's process; SpecForge dispatches no foreign executor.
- `[secret-read-exempt-inert]` `hooks.secret_read_exempt` is declared and read by nothing: the secret-read guard does
  not read the HEAD tree, so a listed file is still denied where upstream allows an exempted file committed at HEAD
  (#4432; `tests/cli/hooks_guards.rs`, `an_exempt_listed_secret_is_still_denied`). Upstream's exemptions suite tests a
  library that is inert here, so it is accounted with no recording and no guard call (`secrets/tests/replays.rs`).
- `[codex-config-dir-boundary]` The Codex conversion keeps Claude Code's own `~/.claude.json`, `~/.claude-plugin`,
  `~/.claude-work` and `~/.claude.d` (and their `$HOME/` forms) byte for byte: it ends the bare home forms at #5715's
  config-dir boundary (`CLAUDE_HOME_BARE_BOUNDARY`), as the Cursor rewrite does upstream. gsd-core v1.24.0's
  `convertClaudeToCodexMarkdown` still ends them at `\b` (`src/runtime-artifact-conversion.cts:2232-2233`) and turns
  them into `.codex` names that are not Codex's files. Ours rewrites a subset of what upstream rewrites, never a
  third text (`gsd/kit/src/prompt/host/tests.rs`, `the_codex_boundary_is_ours_and_rewrites_no_form_upstream_keeps`);
  the probe golden stays upstream's recording, compared with this one form changed.
- `[no-tdd-deviations]` A phase run records no TDD deviation and takes no `--force-mvp-gate "<reason>"` (D-05): no
  embedded asset tells an agent to write a TDD deviations file or to pass the flag (`tests/ported_fixes.rs`,
  `no_asset_writes_tdd_deviations`). A TDD finding does block a phase, as upstream's does: under `--tdd`
  (`TDD_MODE=true`) a TDD plan missing its RED or GREEN commit escalates the end-of-phase TDD review to blocking, and
  the workflow refuses to mark the phase complete and records the refusal as an open phase `blocker` (`specforge gsd
  raise-blocker ... --phase`; `references/execute-mvp-tdd.md`, `execute-phase/steps/verify-phase-goal.md`'s
  `code_review_gate`). gsd-core v1.24.0's flag releases such a phase with one attributed acceptance per violating TDD
  plan in `<phase-dir>/TDD-DEVIATIONS.md` (`commands/gsd/execute-phase.md`, #6451); here no flag and no file releases
  it: the plans' RED→GREEN gate sequence is fixed and the phase re-run. Outside `--tdd` the review stays advisory.
  execute-phase's two flag spans stay collapsed.
- `[no-return-receipts]` A spawned planner or plan checker writes no return receipt, and the stall watch reads none
  (`tests/ported_fixes.rs`, `no_asset_writes_return_receipts`). gsd-core v1.24.0 (#5182) has each spawn write its
  return to `<phase-dir>/.gsd-returns/` so the watch stops reading `{outputFile}`, the subagent transcript that already
  quotes every marker in the agent's prompt. Here the watch takes a spawn as returned only from its final message, a
  marker counting only at the start of one of its lines, and reads a planner's progress from its `plan` entities
  (`tests/stall_watch.rs`, `the_stall_watch_waits_for_a_real_return`): a receipt would be a second, file-held copy of
  the return. The plan checker does write to the graph: it records its verdicts on `gsd/W311`, `W313`, `W315` and
  `W316` through `specforge gsd record-verdict`, from which a plan's `status` is derived. The watch still ends on its
  final message, because a verdict lands per plan while the checker works and none says it has finished, and step 11
  routes on the issues that message lists.
- `[cap-counts-bytes]` A review lane's prompt estimate is a quarter of the prompt's UTF-8 bytes, rounded up
  (`core/src/commands/review_cap.rs`, `the_estimate_counts_bytes_never_fewer_than_upstreams_characters`). gsd-core
  v1.24.0 (#4559, `estimateTokens`) divides the prompt's UTF-16 length. The prompt is in the review's temp directory,
  which `specforge files temp --dir` makes under `<project>/.specforge/tmp/` (the user's home for a loose root): the
  host's own state, which no declared read reaches (`in_host_state`, `crates/kernel/effects/src/contained.rs`). So
  `review_lane_cap` cannot read it and takes its size, `specforge files stat`'s `size` (no verb counts characters, and
  `files read` stops at 1 MiB). Bytes equal UTF-16 units on ASCII text and are never fewer, so every prompt upstream
  refuses is refused; a prompt with non-ASCII text can be refused a little sooner.
- `[tdd-gate-keys]` A `type: tdd` plan runs RED on `model_overrides.<agent>.tdd-red` and GREEN and REFACTOR on
  `model_overrides.<agent>.tdd-green-refactor` (the family `model_overrides.*.*`), where gsd-core v1.24.0 reads
  `<agent>:tdd-red` and `<agent>:tdd-green-refactor`: a setting's key segment holds no `:`, so the gate is a segment of
  its own. The behaviour is upstream's, and `specforge gsd import` maps upstream's keys
  (`tests/cli/assets_shell/dispatch.rs`, `a_tdd_plan_with_two_gate_models_splits`; `import/src/settings/tests.rs`,
  `settings_lines_map_gsds_loose_shapes`).
- `[audit-uat-milestone]` `/gsd-audit-uat` audits the current milestone's `uat_session` and `verification` entities
  (`specforge gsd progress-report --pick .milestone_version`; none stops it), where gsd-core v1.24.0's `audit-uat`
  scans every phase's UAT and verification files, archived milestones' too. It has no parse-gap branch: the items are
  typed entities, so no test block is left unparsed (`tests/cli/assets_shell/audits.rs`,
  `audit_uat_audits_the_current_milestone_with_and_without_open_items`).
- `[nyquist-by-test-name]` The Nyquist auditor's jest and vitest rows run the gap's tests by name
  (`specforge collect --runner javascript-<x> --filter "{test name}"`, the runner's `-t`), where upstream runs the
  test file: a collector run names no single file (`tests/cli/assets_shell/audits.rs`,
  `the_nyquist_auditor_runs_only_the_gaps_tests`).
- `[gate-own-verb]` A capability gate's verdict is the answer of the gate's own verb, `specforge gsd <verb> <phase>
  --format json` (the gate's normalized query, or `<capId>-gate` for a predicate gate), where gsd-core v1.24.0
  evaluates a predicate gate's JSON itself (`gsd-tools check predicate`): `@gsd/core` has no generic predicate
  evaluator, so a capability declares the verb,
  and a verb it does not declare exits non-zero and is routed by the gate's `onError`
  (`tests/cli/assets_shell/gate_verbs.rs`, `a_gate_step_reads_the_gates_own_verdict`).

## Needs a change outside `gsd/`

Each needs a crate, a gate, an ADR, a protocol change or a revendor, so none is done here:

- Hosts other than Claude Code, Codex and Cursor (the renderers the capability table names open).
- A black-box twin for the 13 verdicts above needs rules the kernel does not have.

## What is not in the program

| Not in the program | What it would hold |
|---|---|
| `@gsd/ai`, `@gsd/ui`, `@gsd/codebase`, `@gsd/ops` | 20 commands (ops 13, codebase 3, ai 2, ui 2), 20 agents, their capabilities, the ui and codebase-drift gate-cutover verdicts, graphify |
| `@gsd/import` | the command `/gsd-import` |
| `@gsd/path`, `@gsd/loop` | the gsd-path and gsd-loop profiles |
| The `specforged` harness | `/gsd-autonomous` unattended, `claude-orchestration`, `external-job` |
| More host renderers | opencode, copilot, windsurf, kilo, kimi, kimi-code, antigravity, cline, trae, qwen, hermes, codebuddy, augment, zcode, vscode, pi |
| Running Codex and Cursor | their goldens are the kernel's rendering, cross-checked against upstream's installer only |
| Publishing | none: `@gsd/core` ships inside `specforge` as a builtin and is not published |

## Publishing

`@gsd/core` is not published. It ships inside `specforge` as a builtin, vendored in `gsd/core/wasm/`
([ADR 0366](../../docs/adr/0366-gsd-core-is-vendored-as-a-builtin-with-a-size-allowance-of-its-own.md)), and a project
loads it by name:

```sh
specforge add @gsd/core
```

`specforge publish` refuses a component that declares a builtin's name
([ADR 0214](../../docs/adr/0214-a-builtins-name-is-refused-where-extensions-load.md)).
