# Parity suite

**Status: the four checks are built (r44); three run in the gate (the roster, the rules: every code and the 171 gate-cutover verdicts, and the scenario over the taskboard twin) and the upgrade is a procedure (`upgrade.sh`); [ACCEPTANCE.md](ACCEPTANCE.md) counts what they cover.** What makes "1:1 with GSD, version by version" a check rather than a hope.

| Check | Proves |
|---|---|
| roster | every command, agent, hook, capability and config key of the tracked gsd-core is contributed by one `@gsd/*` extension or listed as not applicable with a reason |
| scenario | a scripted scenario, recorded once from real gsd-core (`record.sh`) and replayed on SpecForge `@gsd/core` (profile `gsd-compat`), yields the same answers: the recorded goldens are compared with the twin's, derived values included (nothing runs real gsd-core in the gate) |
| rules | every rule in [rules.md](../core/spec/rules.md) fires on its fixture and stays silent on its counterpart |
| upgrade | for a new gsd-core release, the diff of its inventory manifest, `capability.json` files, templates, prompts and gate modules against the tracked one, written as a parity backlog |

`tracks` (the crate's `[package.metadata.gsd] tracks = "gsd-core@<version>"` and the handshake keyword `tracks:gsd-core@<version>`) moves only when roster, scenario and rules pass on that version. The fixture projects and
the version matrix live here.

## What is here

| Path | What |
|---|---|
| `upstream/v1.24.0/` | the tracked release's configuration roster, frozen so the roster check runs offline ([SOURCE.md](upstream/v1.24.0/SOURCE.md)); `core/tests/settings_roster.rs` reads it |
| `fixtures/taskboard/` | a small Node CLI with a GSD 1.18.0 `.planning/`: three phases and an inserted `02.1`, phase 1 executed, verified and run through UAT, phase 2 discussed, researched and planned; its three plans and the two summaries of phase 1 are in the twin's `spec/plans.spec` |
| `goldens/taskboard/` | what `gsd-tools` answers over that fixture: `roadmap analyze`, `phase-plan-index 1` and `2`, `state json`, `progress json`, `validate health`, `check.verify-context-drift 2` and `check.decision-coverage-plan` of phase 2; the plan verdicts of r37: `verify.plan-structure` of each plan, `check.verify-command-paths` and `check.verify-failure-directions` of phases 1 and 2, `check.gap-analysis-plan-post` of phases 1 and 2; `audit-uat` (r39), and `junit.xml`, what the fixture's own `npm test` reports (r38), with the machine's paths and timings normalised |
| `fixtures/vault/`, `goldens/vault/` | the hand-written security fixture: a phase with a threat model, an audit and an accepted risk, its `specforge-harness` ledger for the hand-written H fields, what gsd-tools answered over it (hooks, config, threat IDs, the gate) and `junit.xml`, what its own `node --test` reports; `security/tests/cli/parity_scenario.rs` compares the twin with them and with `.planning/` (its truths and summaries) |
| `record.sh` | re-records the goldens |
| `fixtures/ledger/`, `goldens/ledger/` | the GSD A/B's Rust fixture, whose CI is red: phase 1 verified, then a quick task that breaks the test of one truth; `rust-test.xml` (the red nextest run) and `rust-test-before-quick.xml` (the run the verifier saw), recorded by `record-ledger.sh`, which also records `roadmap analyze`, `progress json`, `state json` and `validate health` when `GSD_CORE_DIR` names a built gsd-core; `core/tests/cli/parity_ledger.rs` compares the twin with those four gsd-tools 1.24.0 goldens field by field (each field compared or named with the reason the twin does not carry it) and holds it to `.planning/`, its eight verdicts fresh over the run before the quick task and over the red run too (no truth names a test), where `gsd/W408` reports the failing test on `01-02-SUMMARY`'s deliverable |
| `upstream/v1.24.0/gate-cutover/` | 171 verdicts of gsd-core's own gate-cutover fixtures (decision coverage, verify command paths, failing directions, post-planning gaps), copied unchanged; `core/tests/projects/gate_cutover/` is their SpecForge twin |

The taskboard's `verify-command-paths` and `verify-failure-directions` goldens are intentionally empty: every taskboard task has a bare `<verify>`, so there is no `<automated>` command to probe, and the comparison proves only that no blocker is reported. The E320 and E507 proof is the gate-cutover verdicts (`gate_cutover_plan_verdicts_reproduce`), whose blocker and missing rows are matched one for one. Adding an `<automated>` task to the taskboard would move other goldens, so it is not done.

The goldens are data: nothing runs gsd-tools in CI. `core/tests/cli/parity_roadmap.rs` compares the SpecForge twin in
`fixtures/taskboard/spec/` with `goldens/taskboard/roadmap-analyze.json`, `REQUIREMENTS.md` and `ROADMAP.md`. `core/tests/cli/parity_plans.rs` compares the twin's plans' waves, `autonomous`, dependencies, files and task counts with `phase-plan-index`, checks the plan verdict goldens against the twin's findings, and reproduces the gate-cutover verdicts on `core/tests/projects/gate_cutover/`. `core/tests/cli/parity_discuss.rs` compares the twin's contexts, decisions, discussion log and research with phase 2's `CONTEXT.md`, `DISCUSSION-LOG.md`, `RESEARCH.md`, PROJECT.md's Key Decisions and the two context goldens.

What `parity_roadmap.rs` compares: the phases `roadmap analyze` lists (number, name, goal, `depends_on`, requirements), every v1
and v2 requirement with its tier, and the `Out of Scope` rows with their reasons. What it does not: computed values (a
requirement's or phase's `status`, the progress percentages, `STATE.md`), which r38 derives and `parity_state.rs` compares. The twin's
milestone `v1.0` is synthetic: the fixture's GSD project is milestone-less (`"milestones": []`) and a SpecForge phase needs a
milestone to sit in; the test asserts both so a change to either is noticed.

`core/tests/cli/parity_state.rs` (r38) compares what execution derives: per phase, the plan and summary counts and the status label with `progress-json.json` (every phase equal: the twin carries the verifier's seven E501 verdicts on phase 01, committed in `fixtures/taskboard/spec/plans.spec` and `specforge-harness` by `GSD_BLESS=1 cargo test the_twin_holds_its_verifier_verdicts`, which records them over the twin's collected tests, so they are fresh with or without a collect; stripped of them, phase 01 is `Executed` where gsd-tools says `Complete`), the totals and the plan-based percent, and the counts of `state-json.json` that equal `milestone.progress` (`total_phases`, `total_plans`, `completed_plans`, and `completed_phases` 1 and `percent` 25). `core/tests/cli/parity_verify.rs` (r39) compares the twin's UAT (`spec/verify.spec`: three tests, one gap) with `audit-uat.json` and `01-UAT.md`: the one `issue` test by name and expected text, its gap's truth and reason, and the totals, parsed from the file's `## Summary`. One difference is named, not hidden: the session's status is `partial` where the file and the golden say `complete` (the file's writer set it when the run finished; the twin's is computed, and its one gap is open with no root cause). The verification is an equality: `01-VERIFICATION.md` says `passed`, `3/3` (the verifier merges the roadmap's two success criteria with the plans' must-haves, as `agents/gsd-verifier.md` says), and so does the twin; stripped of its verdicts it is `pending`, `0/3`.

`parity_state.rs` also compares each twin summary and deliverable with the `SUMMARY.md` frontmatter, and, after `collect --runner node-test --no-run --report goldens/taskboard/junit.xml`, each check's computed status with the SUMMARY's `status: pass`.

`core/tests/cli/parity_scenario.rs` (r44) is the scenario check: its `SCENARIO` table names, for each of the 19 goldens of `goldens/taskboard/`, the one test that compares the twin with it and the text that test reads it by. `every_taskboard_golden_is_compared_once` fails when a golden is added, removed or left unread, or when a named test is deleted or stops reading its golden; a golden that several tests read (`progress-json.json`) is named once, by its main comparison.

`core/tests/cli/parity_thread.rs` (build-plan R1) is the requirement thread, SpecForge's own: gsd-tools has no such command, so its golden is `core/tests/golden/trace/taskboard-TASK-01.txt` and `parity_scenario` does not list it. On a copy of the twin it commits `package.json` and `src/tasks.js` under a subject that names no plan, with the trailer `Gsd-Task: 01-01/T1`, then runs the exit, `specforge collect --yes && specforge trace TASK-01` (or, where node does not run, collects the recorded `junit.xml` through `collect --runner node-test --no-run` and the commit through `--runner gsd-git`), and compares the one line `trace` prints with the golden. The commit's sha is the one varying part: its 12-digit name is replaced by `<sha>`, and no other run of 12 hex digits may be left. The same file pins the rest of the thread: the bare twin checks green (`check_exact(&[])`, with no `code/W102`: no truth names a test), a failing test that the coverage item's check names prints the requirement `(failed)` and is reported by `gsd/W408` while TR1's verdict stays fresh, and the commit's `linked_by` is `Gsd-Task`.

`upgrade.sh <gsd-core-dir> <tag> [<from-tag>]` (r44) is the upgrade check. It extracts the inventory manifest, capability ids and config manifest of `<tag>` and of `<from-tag>` (default: the tracked tag; name the previous one to re-write a backlog after `tracks` has moved: a `<from-tag>` equal to `<tag>` is refused), the list of files changed between them (`git diff --name-status`) under the watched paths and the suites the snapshot copies (`upstream/<tracked>/tests/*.test.cjs`), and both tags' copies of each changed or deleted prompt under `agents/`, `commands/` and `gsd-core/`, then runs `core/tests/upgrade.rs`'s `write_the_backlog`, which writes `backlog/<tag>.md`: one row per change, with its family, the upstream path and the table of `@gsd/core` it lands in (`ROSTER`, `AGENTS`, `HOOK_ROSTER`, the asset table, `NOT_EMBEDDED`, `MODULES`, the README capability table, `spec/settings.md`, `GATE_CUTOVER`, and `upgrade.rs`'s `NOT_IN_MANIFEST` for the router, the config manifests, the hook registration, the section manifest and the unembedded templates), the files of `gsd/core/src` whose header cites the path, the files of `gsd/` that port a copied suite, or `unowned`; and the `core/tests/port.lock` spans each changed prompt touches. A `src/**/*.cts` and its built `gsd-core/bin/lib/**/*.cjs` are the same `MODULES` item. It needs git and cargo, not the network, and reads the checkout without writing to it. Its other tests run offline on the vendored snapshot: the diff of the tracked tag against itself is empty, every path a header cites is in the snapshot, and `core/tests/declaration.rs` requires `tracks` to name the one vendored directory, so moving it fails the build until every check reads the new snapshot.

### Re-recording

```sh
(cd ~/Projects/OpenSource/gsd-core && git archive v1.24.0 | tar -x -C /tmp/gsd-core-1.24.0)
(cd /tmp/gsd-core-1.24.0 && npm ci --ignore-scripts && npm run build:lib)
GSD_CORE_DIR=/tmp/gsd-core-1.24.0 gsd/parity/record.sh
git diff --exit-code gsd/parity/goldens
```

The recipe needs node 24 or later (the tag's `engines.node`). The script refuses a `GSD_CORE_DIR` that is not 1.24.0, runs the verbs on a copy of the fixture that is its own git
repository (so `validate health` does not report the machine's worktrees), runs the fixture's `npm test` (node's JUnit
reporter) for `junit.xml`, and normalises timestamps, hashes, paths and timings, so a second run changes nothing.

### Recorded tool reports

`record-reports.sh` records the reports the fixtures' report packs read, into `goldens/<fixture>/reports/`: `cargo
gate`'s dogfood check collects taskboard, ledger and vault with every pack each one detects from these files, with
`--no-run --report`, and fails when a collect answers a Warning or an Error (ADR 0393 D9). Nothing runs the tools in
the gate. Re-record by hand on a machine with Docker, then review the diff:

```sh
gsd/parity/record-reports.sh                  # or name fixtures: taskboard vault ledger
git diff --exit-code gsd/parity/goldens
```

Each tool runs in a `--platform linux/amd64` container of the image below, pinned by digest, on a copy of the fixture's
tracked files at `/project`, copied in and out by tar streams (no volume); the fixtures are never touched, and one
holding an uncommitted or untracked file is refused. Each fixture's `reports/` is replaced as a whole. Only c8 itself
is pinned: npm resolves its dependency tree at record time. A leading `SF:/project/` in an LCOV becomes `SF:`, and
the SBOM's `serialNumber` and `metadata.timestamp` become `urn:uuid:00000000-0000-0000-0000-000000000000` and
`1970-01-01T00:00:00Z`, so a re-run on the same tools gives the same bytes (the ledger's five reports were recorded
twice and compared). `scenario`'s count skips `goldens/taskboard/reports/`.

| Fixture | File | Tool | Image | Command |
|---|---|---|---|---|
| taskboard | `javascript-coverage.lcov` | c8 12.0.0, node v26.13.1 | `node:26-bookworm-slim@sha256:0042e17d232a87a2cd485be1da7900fca4d10a4ad11b29e9285da1d2e54798c9` | `npx --no -- c8 --reporter=lcovonly --reports-dir=.specforge/reports/javascript-coverage npm test` |
| vault | `javascript-coverage.lcov` | c8 12.0.0, node v26.13.1 | `node:26-bookworm-slim@sha256:0042e17d232a87a2cd485be1da7900fca4d10a4ad11b29e9285da1d2e54798c9` | `npx --no -- c8 --reporter=lcovonly --reports-dir=.specforge/reports/javascript-coverage npm test` |
| ledger | `rust-coverage.lcov` | cargo-llvm-cov 0.9.2, cargo-nextest 0.9.146, rustc 1.99.1 | `rust:1.99.1@sha256:8a4e90c7946b74626488b1446f712c0fe0ed1a596cbd3d871684bc9c5433ae07` | `cargo llvm-cov nextest --workspace --ignore-run-fail --lcov --output-path <file>` (the red-by-design test fails; coverage is still written) |
| ledger | `rust-lint.jsonl` | clippy 0.1.99 (rustc 1.99.1) | `rust:1.99.1@sha256:8a4e90c7946b74626488b1446f712c0fe0ed1a596cbd3d871684bc9c5433ae07` | `cargo clippy --workspace --all-targets --message-format=json` (standard output) |
| ledger | `rust-sbom.cdx.json` | cargo-cyclonedx 0.5.10 | `rust:1.99.1@sha256:8a4e90c7946b74626488b1446f712c0fe0ed1a596cbd3d871684bc9c5433ae07` | `cargo cyclonedx --format json --spec-version 1.5 --all-features --override-filename rust-sbom.cdx` (the pack's argv; the tool appends `.json`); `serialNumber` and `timestamp` fixed |
| ledger | `rust-osv.json` | osv-scanner 2.7.1 | `ghcr.io/google/osv-scanner:v2.7.1@sha256:a70ffffc2bfd33482953e5d6b64c6fcdb30239717a07b0f0d3ab2859ce3e4cde` | `osv-scanner scan source --lockfile Cargo.lock --format json --output-file <file>` (sends `ledger 0.1.0` to osv.dev) |
| ledger | `rust-api.txt` | cargo-public-api 0.52.0, nightly-2025-11-22 (rustc 1.93.0-nightly 27b076af7) | `rust:1.99.1@sha256:8a4e90c7946b74626488b1446f712c0fe0ed1a596cbd3d871684bc9c5433ae07` | `RUSTUP_TOOLCHAIN=nightly-2025-11-22 cargo public-api --color never -ss` (standard output) |

### To track a newer release

As the earlier moves did it, the latest to 1.24.0 (round R7, `backlog/v1.24.0.md`):

1. **The backlog first.** `upgrade.sh ~/Projects/OpenSource/gsd-core <tag>` writes `backlog/<tag>.md` against the
   tracked tag; every `unowned` row is new work (a missing roster row, an upstream path `locate` cannot place). Its
   section "Port spans the tag changes" names each `core/tests/port.lock` row (asset, upstream lines, kept or own, group)
   whose upstream lines a changed or deleted prompt's diff touches (`port_map::changed`): the re-ports of step 4.
2. **The version, once.** The release is the one literal `gsd_kit::tracked_version!()` (`kit/src/lib.rs`); `tracks` in
   `core/Cargo.toml` and `security/Cargo.toml` and the version check of `record.sh`, `record-security.sh` and `record-ledger.sh` follow it
   (`core/tests/declaration.rs` requires `tracks` to name the one vendored directory).
3. **The move, in one commit.** Rename `upstream/v<old>` to `upstream/v<new>` and re-vendor its files with
   `git show "<tag>:<path>"` (SOURCE.md names each), bump the pins (`tracks`, the attribution headers, the roster rows
   the backlog names, the settings keys), and re-bless the goldens that move only by the version. Re-bless the port
   lock with `GSD_BLESS=resync` on `port::the_port_lock_maps_every_asset`: each asset span whose upstream text moved
   becomes `resync`, and the unmoved spans keep their groups (ADR 0332 D6). That commit puts `#[ignore]` on
   `port::no_span_waits_for_resync`. An upstream test suite whose cases moved goes into `PENDING_RESYNC`
   (`core/tests/common/pending.rs`, suites only: an asset path there fails), with `#[ignore]` on
   `pending_resync_is_empty` (`core/tests/port_workflows.rs`); nothing else is ignored.
4. **The re-ports.** Each re-port edits its asset and re-blesses the lock with `GSD_BLESS=1`: its `resync` rows leave,
   and each new own span takes a computed group or a reviewed one in its group cell. A suite's re-port takes it off
   `PENDING_RESYNC`; behaviour changes are ported test first. The commit that leaves no `resync` row and an empty list
   removes the `#[ignore]`s; a branch is not merged to main while one is there.
5. **Re-record** the taskboard goldens (above), the security goldens (`record-security.sh`), the ledger goldens (`record-ledger.sh`) and the hook cases
   (`record-hook-cases.cjs`) on the new tag. These run upstream under node; review the diff of the goldens.
6. **Close the backlog.** `upgrade.sh <dir> <tag> <old-tag>` (the optional third argument is the tag to diff from,
   needed once `tracks` names the new tag) re-writes `backlog/<tag>.md`; it must have no `unowned` row. A re-write
   keeps what the file holds from `## Beyond the manifest` to its end and, once `tracks` names the new tag, step 1's
   port spans in place of the new ones, whose lock lines no longer match the diff (`write_the_backlog`, `diff::kept`),
   so a re-run loses neither. It renders their last column from the lock as it is at the run: the rows that hold the
   lines each span became at the new tag, through a patience diff of the two tags' files (`spans::section`), read as
   `holds` (all kept), `ported` (with each own row's group) or `waits` (a `resync` row is left); after the re-ports
   no span waits. Append by hand what each upstream change meant and where it landed, and what stays open
   (`backlog/v1.24.0.md`, from "Beyond the manifest").

### How the taskboard was made

Every verb that writes a `.planning/` file was run for real (`config-new-project`, `phase insert`, `scaffold phase-dir`,
`phase complete`, `verification fingerprint`, `commit`), and the narrative files a workflow's agents would write
(`PROJECT.md`, `REQUIREMENTS.md`, the plans, summaries, verification report and UAT) follow gsd-core's templates but were
written by hand: the workflows need a model session, which a recording script cannot run. The goldens are therefore
`gsd-tools` over a faithful `.planning/`, not a transcript of `/gsd-new-project`.

Phase 2's `02-CONTEXT.md`, `02-DISCUSSION-LOG.md` and `02-RESEARCH.md` (round r36) follow the v1.18.0 templates and were also written by hand: `workflow.research` is false in the fixture's config, so the research stands for a run of `/gsd-plan-phase 2 --research`. `02-01-PLAN.md` cites `D-01`..`D-03`, so the decision-coverage golden records 3 of 3 covered (GSD's blocking plan-phase gate passes). `gsd/E310` (r37) counts, as GSD does, every trackable `D-NN` of the phase's CONTEXT (a decision with `origin context`), not the `settled` ones; the twin's plan cites all three, so it is clean, and the twin's context, decisions and deferred idea stay as they are (any edit moves the committed `context_pack` digest and its ledger line).

## Known limits of the checks (r44 review)

- `upgrade.sh` does not extract the 86 capability-declared config keys, so a change to one shows only as a changed
  file. `upgrade_diff_of_the_tracked_release_is_empty` compares the snapshot with itself; a real extraction of the tag
  was compared once by hand.
- A "Reproduced" row passes when a test of that name contains the row's name, comments included; the pinned totals
  merge Reproduced and ByConstruction. The scenario check's needles are substrings. `GSD_BLESS=1` also rewrites
  `fixtures/taskboard/spec/*` in `parity_verify.rs`.
- The silent evidence of 38 of the 61 built codes is the unedited twin (`rules_silent.rs`), which does not set up the
  code's precondition.
- Three rows are analogues rather than reproductions: `verify-schema-drift-env-skip` goes through a setting,
  `decision-coverage-plan-context-absent` deletes decisions, and the four `decision-coverage-verify-*` rows say "not
  built in r44" though the verified phase now exists. `verify-context-drift-no-context-md` is reproduced: a phase with
  research and no context records the pack of its empty sections.
- `install_hosts.rs` normalises any `@gsd/core@<x>` to `VERSION`; the version itself is pinned in `declaration.rs` and
  `main.rs`.
