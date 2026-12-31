# gsd-core 1.24.0 is re-ported and re-vendored, and the gsd suite runs in three parts

**Status:** accepted (2026-12-06, round R7 (v1.8), Phase 22). **Amends**
[ADR 0395](0395-the-gsd-suite-tests-its-source-and-tracks-gsd-core-v1-24-0.md) Consequences (the `ci` job's
timeout is 40 minutes again, and its `gsd-crates` cache bullet is superseded: D6),
[ADR 0375](0375-ci-caches-are-keyed-once-each-job-has-a-time-budget-and-windows-runs-a-named-subset.md) D1 (the gsd
saver `gsd-crates` becomes `gsd-native` and `gsd-cli`: D6) and D3 as ADR 0395 amended it (`ci` back to 40 minutes,
the gsd shard in three parts whose budgets are local estimates until the first CI run: D6) and
[ADR 0393](0393-x2-is-a-floor-every-real-test-reaches-and-only-tests-count.md) D2 (each gsd part writes and uploads
its JUnit report under its own directory, and dogfood needs all three: D6) and
[ADR 0343](0343-a-gsd-block-calls-only-specforge.md) D9 (a person's fence is the one the step displays, not one "run
these yourself" introduces: D1). **Keeps**
[ADR 0366](0366-gsd-core-is-vendored-as-a-builtin-with-a-size-allowance-of-its-own.md) D3 and
[ADR 0373](0373-gsd-core-is-vendored-on-a-pinned-rustc-with-its-load-and-size-measured.md) D3 (the allowance and the
total budget are the measured sizes rounded up to the next 100,000 B, at the vendoring commit: D5) and
[ADR 0394](0394-the-starter-set-retires-and-every-project-that-loads-it-has-one-fate.md) D10, D13, D17 and D22 (an
extension may declare its starter, the upgrade tracks gsd-core v1.24.0 as ADR 0395 amended D13,
`gsd-behavior-verifier` is a roster row of `@gsd/ui`, and one re-vendor carries every guest edit, with a reserve
run for a guest defect the review finds, here two, and a fourth for a dependency's advisories: D4, D1, D7, D5), and
a fifth, in phase 23, for the kind attribute [ADR 0397](0397-x3-is-a-gate-row-and-a-planted-copy-proves-it-can-fail.md)
D8 adds. No protocol or SDK change comes with this decision.

## Context

ADR 0395 moved `@gsd/core`, `@gsd/import` and `@gsd/security` to gsd-core v1.24.0 in one commit (`9454556df`) and left
the rest to phase 22: 580 `resync` rows of `gsd/core/tests/port.lock` (585 of the backlog's spans in v1.19.0's
numbering), three suites in `PENDING_RESYNC` with two `#[ignore]`s waiting for them, 21 text re-ports the adoption map
names, the taskboard, vault, ledger and injection recordings, and the one re-vendor that turns `builtins` green. On
the way the owner added four rules: every re-ported span calls only `specforge` (D-35, 2026-12-03), wasmtime moves to
51.x (D-36, 2026-12-05), the migrated projects check as a gate row (D-37) and re-ports commit by family (D-38). The
gsd shard's source build had pushed the `ci` job to 45 minutes (ADR 0395); phase 22 splits the shard instead.

## D1. The re-port's end state: no span or suite waits

- **The lock.** `gsd/core/tests/port.lock` holds no `resync` row (580 at the move). Each re-ported asset was re-blessed
  with `GSD_BLESS=1` in its own or its family's commit, every own span holding a computed group or a reviewed one; a
  span whose v1.24.0 change belongs to a capability `@gsd/core` lacks stays collapsed as `relic` (D7).
  `port::no_span_waits_for_resync` runs with no `#[ignore]` and passes.
- **The suites.** `PENDING_RESYNC` (`gsd/core/tests/common/pending.rs`) is the empty slice: the statusline,
  context-monitor and worktree-safety suites are accounted on v1.24.0's cases (`12269b128`, `e42100d22`, `65dccf6e3`),
  and `port_workflows::pending_resync_is_empty` runs with no `#[ignore]` (`65dccf6e3`). No test in the repository
  waits for the re-port.
- **The text re-ports.** The 21 entries of the adoption map phase 22 owned, the four bugs first (`git reset --hard`
  twice, `--base origin/main`, `${WS:+--workstream "$WS"}`, "plan-phase starts execution"), each landed test first; the
  backlog's hand section cites the commits of each (`gsd/parity/backlog/v1.24.0.md`, "Beyond the manifest": the
  round's `21-backlog.py` sets each row's disposition from its landed files). No row is left to re-port.
- **New answers in Rust**, where a span needed one to call only `specforge` (D-35): `specforge gsd review-lane-cap`
  refuses a review lane whose prompt exceeds its context cap (`4a18e8707`), `specforge gsd version-at-least` compares a
  program's version with a minimum (`f1cc525a4`), and a plan carries the computed field `summarized`, true exactly when
  a summary names it (`9a1378158`).
- **The recordings.** G5 to G11 re-recorded the taskboard, vault and ledger goldens and the three injection hook-case
  recordings on v1.24.0 under node v24.21.0, outside the repository (`d71c833c4`, `e442f7d61`, `e64a84338`).
- **The backlog closes from its scripts.** `gsd/parity/upgrade.sh <clone> v1.24.0 v1.19.0` (G12) re-writes the
  manifest part: 478 changes, none unowned. Its port-span section keeps the first run's spans (their lines are
  v1.19.0's) and now renders their last column from the lock at each run: the rows that hold the lines each span
  became at v1.24.0, through a patience diff of the two tags' files (`gsd/core/tests/upgrade/spans.rs`, `e1bbebc1f`).
  At the move the column was written once, as `phase 22: resync`, and a re-run copied it. G12 ran three times: before
  the renderer, after it (111 spans holding upstream's text and 493 ported, `9558b7389`), and after the review taught
  the renderer to follow a run of lines upstream moved and to name text upstream dropped (`542e389df`). The third run
  (`57deb724f`) stands every span: 103 hold upstream's text, 495 are ported and 6 read `deleted: upstream dropped it at
  v1.24.0`; none waits and none has no row, and the count test fails a span that does
  (`doc_counts::a_backlog_span_left_unsettled_fails_the_count`). `upgrade.sh` refuses a from-tag equal to the tag it
  compares and a spans section with no heading to replace, and a from-tag file that is missing stops the run naming
  the tag and the asset.
- **The review's fixes.** The phase's code review found defects that were fixed before the second and third re-vendors
  (D5), each test first. The specforge-only scan (D-35) reads every place a step can tell the agent to run a program:
  `text` and untagged fences, indented code, shell blocks escaped inside a dispatched prompt, a prose run after a cue
  ("run `<cmd>`") and a shell comment's run; a fence stays the person's only when the line above it says
  display/show/print/present, "not run" or "never run", or heads an anti-example (`8e1f27bbc`, amending ADR 0343 D9).
  `record-review` refuses a refused lane whose estimate is not over its cap (`662d1f2b3`);
  `workflow.inline_plan_threshold` is bounded 0 to 10 (`94863197a`); `specforge git rev` names no remote branch for a
  revision expression or `HEAD` (`90ff01941`). Executor routing resolves a plan's `agent_hint` against
  `workflow.agent_hint_routing` and the runtime's installed agent files, falling back to `gsd-executor`; the TDD gate
  split reads `model_overrides.<agent>.tdd-red` and `.tdd-green-refactor`, so `@gsd/core` has 13 setting families and
  lists 236 settings; `--gaps-only` selects the gap-closure plans (`0649267e1`). `/gsd-audit-uat` audits the current
  milestone (`2f4c27239`); every capability gate runs its own verb, `specforge gsd <verb> <phase>` (`0c24239d2`); the
  `decision` kind gains `autonomous`, the mark smart discuss sets on what it decided alone (`2f20230a8`); a RED record
  is the agent's `target.json` and the test runner's own answer, `red-run.json` (`55896d87c`). The stall watch says
  the plan checker records its W311, W313, W315 and W316 verdicts, and still waits for its final message, since none
  marks its end (`cd9b8d0fd`). D7 names the divergences among them.

## D2. Thirteen network-git lines stay, each owned and named

Every other line of `gsd/core/tests/common/pending_tools.txt` was answered in phase 22 (68 rows at the start, 13 at
the close; `port_tools::a_shell_block_calls_only_specforge` and `rendered_lines::a_rendered_prompt_calls_only_specforge`
hold the list both ways). What stays reaches a remote, which the `Git` port does not: gix has no push, libgit2's https
needs OpenSSL on Linux, and credentials would need the Http port's secret model (ADR 0339 D6). The building block that
retires all thirteen is a network transport in that port, push and fetch with the Http port's secrets, which `specforge
git push` and `specforge git fetch` would then serve; until it exists each line is the agent's own git, run as the
workflow says. All thirteen are `@gsd/core`'s: the four assets are its embedded workflows and the three prompts render
them.

| Asset | Command | What it does | Owner | Retired by |
|---|---|---|---|---|
| `gsd-core/workflows/complete-milestone/steps/git-tag.md` | `git push origin v[X.Y]` | pushes the milestone tag | `@gsd/core` | the `Git` port's push |
| `gsd-core/workflows/execute-phase.md` | `git fetch --quiet origin "$DEFAULT_BRANCH"` | refreshes the default branch before the base check (#2916) | `@gsd/core` | the `Git` port's fetch |
| `gsd-core/workflows/quick.md` | `git fetch --quiet origin "$DEFAULT_BRANCH"` | the same, for a quick task | `@gsd/core` | the `Git` port's fetch |
| `gsd-core/workflows/ship.md` | `git push origin ${CURRENT_BRANCH}` | pushes the branch to ship | `@gsd/core` | the `Git` port's push |
| `gsd-core/workflows/ship.md` | `git push --set-upstream origin ${CURRENT_BRANCH}` | pushes a branch with no upstream yet | `@gsd/core` | the `Git` port's push |
| `gsd-core/workflows/ship.md` | `git push origin ${CURRENT_BRANCH}`, after the ship note | pushes the ship note (`track_shipping`) | `@gsd/core` | the `Git` port's push |
| `gsd-core/workflows/ship.md` | `git push origin ${CURRENT_BRANCH}`, after a recovery | pushes the recovered branch (`track_shipping`) | `@gsd/core` | the `Git` port's push |
| `prompt:execute_phase` | `git fetch --quiet origin "$DEFAULT_BRANCH"` | execute-phase.md's fetch, rendered | `@gsd/core` | the `Git` port's fetch |
| `prompt:quick` | `git fetch --quiet origin "$DEFAULT_BRANCH"` | quick.md's fetch, rendered | `@gsd/core` | the `Git` port's fetch |
| `prompt:ship` | `git push origin ${CURRENT_BRANCH}` | ship.md's branch push, rendered | `@gsd/core` | the `Git` port's push |
| `prompt:ship` | `git push --set-upstream origin ${CURRENT_BRANCH}` | ship.md's upstream push, rendered | `@gsd/core` | the `Git` port's push |
| `prompt:ship` | `git push origin ${CURRENT_BRANCH}`, after the ship note | ship.md's ship-note push, rendered | `@gsd/core` | the `Git` port's push |
| `prompt:ship` | `git push origin ${CURRENT_BRANCH}`, after a recovery | ship.md's recovery push, rendered | `@gsd/core` | the `Git` port's push |

## D3. wasmtime 51.0.1 and serde_json 1.0.157 close the advisories against the locks

`crates/runtime/component` links `wasmtime` and `wasmtime-wasi` 51.0.1 (the root `Cargo.lock`), with `wat` pinned
`=1.263.0` so the fixtures' hand-written wat parses the same on every build (`bffc948f0`). Fourteen advisories against
49.0.7 (published 2026-12-04) made `audit` red; 51.0.1 clears all fourteen and moves zstd to 0.14.5, so the fourteen
zstd ignores of `.cargo/audit.toml` went too. The host runs with the component model and the cache, fuel and epoch on,
no call hooks, no host resources and no re-entry. The async component model, which wasmtime turns on by default, was on
until `2d3d3d0cf` set `concurrency_support(false)`: a third-party component could reach it, so the two advisories
against it were observable until 51.0.1 fixed them, and the feature is now refused at load
(`crates/runtime/component/tests/async_component_model.rs`). From `dbb2f0dec` the eleven WebAssembly proposals no
builtin uses (threads, gc, exceptions, function references, tail calls, multi-memory, memory64, relaxed SIMD, extended
constants, wide arithmetic, stack switching) are off too (`UNUSED_PROPOSALS`), each refused at load
(`tests/wasm_proposals.rs`); every builtin still loads. Of the rest, one advisory is observable, and it has a test
seen red on 49.0.7 and green on 51.0.1.

| RUSTSEC | What | Observable through our host | Held by |
|---|---|---|---|
| 2026-0646 | component self-instantiation with resources panics the host | yes, any third-party component loaded and called | `a_component_exported_from_a_nested_instance_gets_concrete_resource_tables` (`crates/runtime/component/tests/nested_instance.rs`) |
| 2026-0638 | LICM hoists unmetered work under fuel | in principle (fuel on), but it changes time per fuel unit, not a count | the root-lock audit |
| 2026-0648 | zero-sized list elements charge no hostcall fuel | no: no import or export of ours has such a list | the root-lock audit |
| 2026-0641 | stale exit FP in `resource.drop` with call hooks | no: needs `Store::call_hook` | the root-lock audit |
| 2026-0636 | call-hook error in `table.grow` | no: needs `Store::call_hook` | the root-lock audit |
| 2026-0633 | non-exported module of a component instantiated | no: we never instantiate an internal module | the root-lock audit |
| 2026-0642 | stale stack limit on re-entry | no: no host function re-enters wasm | the root-lock audit |
| 2026-0643 | host resource destructor swallows a trap | no: no `LinkerInstance::resource` destructor | the root-lock audit |
| 2026-0635, 2026-0647 | async component model | yes until `2d3d3d0cf`: wasmtime's default turned it on, so a third-party component reached it; 51.0.1 fixes both, and the feature is off since (`concurrency_support(false)`) | the root-lock audit; `async_component_model.rs` refuses a component that uses it |
| 2026-0634, 2026-0637 | Cranelift overflow on huge functions | only past 2^24 spillslots | the root-lock audit |
| 2026-0639 | missing Spectre guards on `memory.copy/fill` | only with explicit bounds checks (not our default) | the root-lock audit |
| 2026-0640 | invalid roots from `OwnedRooted` downcasts | no: host GC API unused | the root-lock audit |

The root-lock audit lists all fourteen ids on the 49.0.7 lock and none on 51.0.1. The fuel counts and every latency
test stayed as they were; wasmtime 51 turns Cranelift LICM off when fuel is on (the 0638 fix), a few percent per call.
`extensions/checks/Cargo.lock` moved from the yanked `pin-project-lite` 0.2.17 to 0.2.19 (`81ec32648`), so `audit` is
green on every lock.

Three more wasmtime advisories (published 2026-12-17) made `audit` red on 51.0.1; the lock moved to 51.0.2, which fixes
all three. None is reachable through our host: 2026-0692 is in Winch, and the engine compiles with Cranelift;
2026-0693 needs the gc proposal, refused at load; 2026-0691 needs a nested entry on an async fiber, and no call is
async. `git2` moved from 0.21.0 to 0.22.0 (libgit2 2.0.0) for 2026-0706, in `DiffBinaryFile::data()`, which
`crates/adapters/git` does not call.

On 2026-12-07 the advisory database added two advisories against serde_json below 1.0.157, which 38 of the 40 locks
held (1.0.149, 1.0.151 or 1.0.154), and `audit` was red again. By the owner's decision (2026-12-07, "Raise to 1.0.157 +
re-vendor") every one of the 38 moved to 1.0.157 with `cargo update -p serde_json --precise 1.0.157` in its own
directory, with no ignore, no manifest change and no other package moved, in the fourth re-vendor's commit
(`5a01c00e8`, D5), since 25 of those locks are blob inputs. `audit` is green on every lock from that commit on.

| RUSTSEC | What | Observable through our host | Held by |
|---|---|---|---|
| 2026-0649 | a `RawValue` deserialized from a `Map` skips JSON validation | no: our one `RawValue` (`RawGraph`, protocol-types) is built by `RawValue::from_string`, which validates, and is only serialized | the audit of every lock |
| 2026-0650 | parsing a `Value` from untrusted input can overflow the stack | in principle: the host and the guests parse JSON they did not write | the audit of every lock |

## D4. `@gsd/core` declares the starter `init` writes (TEACH-01)

`gsd/core/src/starter.spec` (642 B) is declared by `c.starter_template(include_str!("starter.spec"))`, the SDK's
existing method (`ecd7a06fd`): the `spec` block and one `project` entity, `this-project`, whose five required fields
hold placeholders, and a comment naming `specforge check` and `specforge gsd smart-entry`. It holds no `phase`, and
`{project}` and `{version}` stand only inside strings. `specforge init --extensions @gsd/core` writes it, and the written
project checks with no diagnostic under the default profile and `gsd-compat` once the scaffold is committed (before a
first commit the kernel notes `I204` whatever a project holds). Three tests hold it: natively,
`the_starter_holds_every_required_project_field` (`gsd/core/tests/starter.rs`) checks the template's declarations and
that it fills each required `project` field, and runs no check; through the source binary, `starter::` in the CLI
suite writes the project, commits it and checks it under both profiles; on the vendored blob,
`gsd_core_writes_its_declared_starter` (`crates/surfaces/cli/tests/init.rs`) does the same. Bare `init` keeps the
structural starter. The guide's hello-spec walkthrough shows it from the vendored binary's own output (`2b9425da2`).

## D5. Five re-vendors carry the re-port, the review's fixes, the serde_json raise and the kind attribute, and the sizes follow the rule

The builtins were re-vendored on linux/amd64 with rustc 1.99.1, from a plain clone (docs/agents/revendor.md), in
`deb46837c`. A first Docker run (on `40dd5da79`) was not landed: its blob failed
`remedy_wording::no_declared_description_names_a_bare_flag` (`--version` in `version_at_least`'s argument); the
description was reworded in its own commit (`415f6d3c2`) and the second run, from a fresh clone of that commit,
landed. Only `gsd_core.wasm` and `gsd_import.wasm` changed bytes; the 24 other committed blobs came out
byte-identical, and 23 of them moved only their `inputs.json` (`fixtures/test-component` moved nothing).

The phase's code review then fixed guest defects, and by the owner's decision (2026-12-06, "Fix all, re-vendor
again") those edits landed through a second re-vendor, the reserve run ADR 0394 D22 kept for a guest defect the
review finds, `94d4048e8`: one warm Docker run (1,329 s, exit 0, the first
attempt) from a fresh clone of `feccacb7f`. Again only `gsd_core.wasm` and `gsd_import.wasm` changed, with their
`inputs.json`; the other 24 blobs came out byte-identical. The `builtins` check stayed red from the first guest fix to
that commit.

The review's fixes left one guest sentence false: the stall watch said the plan checker records nothing in the graph,
though it records its W311, W313, W315 and W316 verdicts. By the owner's decision (2026-12-07, "Fix + third
re-vendor") its fix (`cd9b8d0fd`) landed through a third re-vendor, `416222747`: one warm Docker run (2,048 s, exit 0,
the first attempt) from a fresh clone of `cd9b8d0fd`. Only `gsd_core.wasm` changed, with its `inputs.json`; the other
25 blobs came out byte-identical. The `builtins` check was red from `cd9b8d0fd` to that commit.

The serde_json raise (D3) changed the locks of 25 committed blobs, so by the owner's decision (2026-12-07, "Raise to
1.0.157 + re-vendor") the raised locks and their blobs landed in one commit, a fourth re-vendor, `5a01c00e8`: one warm
Docker run (1,526 s, exit 0, the first attempt) from a fresh clone of `99ddf3df1` with the 38 raised locks. The 25
blobs that link serde_json changed bytes, each with its `inputs.json`; `fixtures/test-component`, which does not, moved
only its `inputs.json`. No declaration snapshot, no vocabulary and no lock changed in the run. The `builtins`
check was green from that commit to phase 23's.

In phase 23 the owner closed review IN-03 by a kind attribute (2026-12-07, "Add the attribute now"): a kind declares
`never_inferred` (ADR 0397 D8), a protocol and SDK addition that is an input of every SDK blob, so it landed with its
blobs in one commit, a fifth re-vendor, `ab00740b9`: one warm Docker run (1,236 s, exit 0, the first attempt) from a fresh
clone of `5d5afd75a` with the change staged. The 25 blobs that link the SDK changed bytes, each with its `inputs.json`;
`fixtures/test-component`, which does not, moved nothing. One declaration snapshot moved,
`crates/runtime/component/tests/declarations/gsd_core/describe_entities.json`, by 27 added `"never_inferred": true`
lines; no vocabulary and no lock changed. The fixture rehearsal (`--bin`) and arm B's preflight ran on its binary, each
exit 0 with no new fixture diagnostic. The `builtins` check is green from that commit on.

| Blob | Before (phase 21) | `deb46837c` | `94d4048e8` | `416222747` | `5a01c00e8` | `ab00740b9` |
|---|---|---|---|---|---|---|
| `gsd/core/wasm/gsd_core.wasm` | 5,759,902 B | 6,073,195 B | 6,083,257 B | 6,083,449 B | 6,087,362 B | 6,087,733 B |
| `gsd/import/wasm/gsd_import.wasm` | 1,543,970 B | 1,545,025 B | 1,545,530 B | 1,545,530 B | 1,549,350 B | 1,549,701 B |
| the 19 extension blobs | | | 15,572,917 B | 15,572,917 B | 15,639,271 B | 15,648,469 B |
| the 21 builtins `BUILTINS` lists | 22,876,789 B | 23,191,137 B | 23,201,704 B | 23,201,896 B | 23,275,983 B | 23,285,903 B |

ADR 0366 D3's rule, applied as ADR 0373 D3 does, at each re-vendor commit: 6,083,257 B rounded up to the next
100,000 B is still 6,100,000 B, the allowance `ALLOWANCES` names for `gsd_core.wasm` (`gate/src/blob_size.rs`,
16,743 B of headroom); 23,201,704 B moved `TOTAL_BUDGET` from 23,200,000 B (set at `deb46837c`) to 23,300,000 B
(`crates/runtime/component/tests/blob_size.rs`, 98,296 B of headroom), in `94d4048e8`, after the size test failed
first on the old budget. At `416222747`, 6,083,449 B and 23,201,896 B round up to the same two values, so neither
constant moved (16,551 B and 98,104 B of headroom); the measured sizes in their comments and in
`spec/governance/constraints.spec` moved in that commit. At `5a01c00e8`, 6,087,362 B and 23,275,983 B round up to
the same two values again (12,638 B and 24,017 B of headroom), and the comments and `constraints.spec` moved with
them. At `ab00740b9`, 6,087,733 B and 23,285,903 B still round up to 6,100,000 B and 23,300,000 B (12,267 B and 14,097 B
of headroom), and the comments and `constraints.spec` moved with them. The first re-vendor commit also flips init's starter test (D4), adds E325 to `GSD_CORE_LANDS` (ADR 0392),
and, by the owner's leave (2026-12-06), lets the SDK's golden test build the vendored handshake:
`crates/runtime/extension-sdk/tests/golden.rs` is a test, not a blob input, and the SDK's `inputs.json` hashes are
unchanged.

SC4 (D-37) is a gate row: `cargo gate full --only specs` exits 0 with 0 errors on the gate's projects (the repository
spec, `integrations/rust` and `examples/{todo-app,shop,roadmap,marketing}`), and each frozen parity fixture
(`gsd/parity/fixtures/{taskboard,ledger,vault}`) gives no diagnostic the phase's start did not (their recorded upstream
states: vault 8 E024, 6 gsd/E501 and 3 E002, ledger 2 gsd/E501). Both held on the vendored binary, and `seed.py
preflight` (arm B) and `preflight --arm Bv1` gave every fixture its baseline. On the second re-vendor's binary the
fixture rehearsal (`--bin`) and arm B's preflight ran again, and once more on the third's, the fourth's and the
fifth's: each exit 0, with no new fixture diagnostic.

## D6. The gsd shard runs in three parts, and `ci` is back at 40 minutes

The gate's `gsd` check runs a named part when `GATE_GSD_PART` is set (`f0f82a0a5`): `native` runs both clippy runs and
every test binary but `cli`, with no wasm and no source `specforge`; `cli` builds the three wasm and the source
`specforge` and runs the `cli` binaries of the nextest partition `GATE_TEST_PARTITION` names. Unset, the check runs
whole, as `cargo gate full` does locally. A partition outside the `cli` part is an error that names the part it got
(the whole check or `native`), and the check's trigger covers `gate/src/gsd.rs`, `gate/src/steps.rs` and
`.github/workflows/ci.yml` (`c5bde9dfd`). Each part writes its JUnit report under a directory of its own, locally as on
CI: `junit-gsd-native`, `junit-gsd-cli-1`, `junit-gsd-cli-2`, the whole check keeping `junit-gsd` (`abbde1a6c`).

CI's `ci` job has three gsd entries, each uploading its report as the artifact of the same name, which dogfood reads as
the gsd set (`4b28ab1a2`): once one gsd part's report is there, dogfood requires all three and names a missing one
(`b4b5485ac`). The parts save two cache keys: `gsd-native`, and `gsd-cli`, which the two cli halves build alike, so cli
1/2 saves it and cli 2/2 only restores it (`cache-restore-only`), one saver per key as ADR 0375 D1 requires
(`ca5c6d792`). The job's timeout is 40 minutes (`1ac4e3a55`).

The budgets are estimates from local runs, not ADR 0375 D3's reading, which takes a job's slowest cold wall time seen
on CI: no part has run on CI yet. Each is one cold local run of `cargo gate full --only gsd` on an empty
`CARGO_TARGET_DIR` (macOS, 12 CPUs, at `4b28ab1a2`), scaled to CI. A runner's fixed overhead O (the clock, the
checkout of the whole history, the toolchain and its wasm32 target, the cache restore, install-action, the zsh
package) does not shrink with the check, and each of the three runners pays it: O = 180 s, itself an estimate, since
no CI step timing could be read without the network. The old single entry took 1,605 s on CI for 695 s locally (ADR
0395), so the check alone runs (1,605 - 180) / 695 = 2.05 times slower on CI. A budget is (O + cold local x 2.05) x
1.25, rounded up to a whole minute, under the cap of 40 x 60 - 300 = 2,100 s (`ca5c6d792`):

| Part | Cold local | O + x 2.05 | x 1.25 | Budget |
|---|---|---|---|---|
| native | 107 s | 399.4 s | 499.2 s | 540 s |
| cli 1/2 | 456 s | 1,115.0 s | 1,393.7 s | 1,440 s |
| cli 2/2 | 547 s | 1,301.5 s | 1,626.9 s | 1,680 s |

The first CI run of the three parts owes ADR 0375 D3's reading: its cold wall time of each part, times 1.25, rounded
up to a minute, replaces that part's estimate in `ci.yml` and in this table, and that run is recorded here. Until then
a slow runner can fail a budget step with no code change, which is a budget to re-read, not a timeout to raise.

That run is CI 52921946946 (2026-12-31, on `e097dc688`), every cache cold. cli 1/2 passed its tests in 1,555 s and failed
its estimate; cli 2/2 took 1,365 s. Times 1.25, up to a minute, their budgets are now 1,980 s and 1,740 s, under the
same cap of 2,100 s. native stopped at a lint after 80 s, so its 540 s is still the estimate, and the next run owes its
reading. The same run took the specs shard to 2,074 s of 2,040 s: `published-schemas` built the tests of `specforge-ops`
there for two tests of two seconds. The lint shard, 400 s of its 1,440 s, runs that check now.

The next two runs, CI 52944881534 and 52949303292, cold too, were slower on the same tests: cli 1/2 took 1,058 s and
1,671 s, cli 2/2 1,553 s and 2,024 s. By the slowest of the three both are at the cap, 2,100 s. native took 243 s and
252 s, so its reading is owed no more; it keeps 540 s, above the formula's 360 s, for runners vary by more than a quarter.
cli 2/2 is 76 s under its cap at its slowest: once more past it, the cli tests are cut in three.

Amended the same day, before a third miss: the cli tests run in three thirds, `cli 1/3`, `cli 2/3` and `cli 3/3`, so the
shard has four parts, `junit-gsd-cli-3` is the fourth report dogfood requires, and cli 1/3 saves the `gsd-cli` key the
other two only restore. Each third still pays the whole build, 1,012 s of that slowest run. Its tests dealt in three by
nextest's count partition, at the pace of that runner, take 721 s, 581 s and 556 s, so the slowest third is expected at
about 1,730 s cold, 370 s under the cap. That is an estimate from the log of CI 52949303292. The thirds keep the cap,
2,100 s, as their budget, and their first cold runs read them.

The caches are weighed, not measured. ADR 0375 put main's steady state at about 7.63 GB of its 10 GB reading of the
cap with one gsd key, before ADR 0395 added the source binary's tree to it; the split saves two (`gsd-native` and
`gsd-cli`), so the steady state stays under the cap only while the added key and that growth hold less than about
2.37 GB together. Neither key's size is known: no main run has saved them, and a local target directory is not what
rust-cache keeps. The first main run after the merge records both keys' sizes and the repository's total here; a total
over the cap is answered there, by one key the gsd parts share.

The two cli halves list the same tests on every run (767 and 765, disjoint, the 1,532 cli tests together). The gate
tests hold the three entries, the seven cache savers (`lint`, `gsd-native`, `gsd-cli`, `specs`, `build`,
`effect-plane`, `windows-subset`), the artifacts and `("ci", 40)` (`the_timeouts_are_the_decided_ones`). The check names change: `Check list (gsd)` becomes `Check list (gsd native)`,
`Check list (gsd cli 1/2)` and `Check list (gsd cli 2/2)`. `main` has no branch protection today, so no required check
breaks at the merge; protection added later names the three.

## D7. The divergences phase 22 names

Each is a bullet under "Known divergences (named, not fixed)" in `gsd/parity/ACCEPTANCE.md` with its test:

- `[no-tdd-deviations]` A phase run records no TDD deviation and takes no `--force-mvp-gate` (`tests/ported_fixes.rs`,
  `no_asset_writes_tdd_deviations`): under `--tdd` a TDD plan missing its RED or GREEN commit blocks the phase as an
  open phase `blocker`, as upstream's review blocks it, and no flag or file releases it: the plans' gate sequence is
  fixed and the phase re-run.
- `[no-return-receipts]` A spawned planner or plan checker writes no `.gsd-returns/` receipt; the stall watch takes a
  spawn as returned only from its final message (`no_asset_writes_return_receipts`,
  `the_stall_watch_waits_for_a_real_return`). The checker's W311, W313, W315 and W316 verdicts land per plan while it
  works, so none marks its end.
- `[cap-counts-bytes]` A review lane's prompt estimate is a quarter of its UTF-8 bytes, never fewer than upstream's
  UTF-16 units, so every prompt upstream refuses is refused
  (`the_estimate_counts_bytes_never_fewer_than_upstreams_characters`): the prompt is under `<project>/.specforge/tmp/`,
  the host's own state, which no declared read reaches (`in_host_state`).
- `[tdd-gate-keys]` The TDD gate models are `model_overrides.<agent>.tdd-red` and `.tdd-green-refactor`, upstream's
  `<agent>:tdd-red` keys with the gate as a segment of its own (a key segment holds no `:`); `specforge gsd import`
  maps them (`a_tdd_plan_with_two_gate_models_splits`).
- `[audit-uat-milestone]` `/gsd-audit-uat` audits the current milestone's typed entities, so it has no parse-gap
  branch (`audit_uat_audits_the_current_milestone_with_and_without_open_items`).
- `[nyquist-by-test-name]` The Nyquist auditor's jest and vitest rows filter by test name: a collector run names no
  single file (`the_nyquist_auditor_runs_only_the_gaps_tests`).
- `[gate-own-verb]` A capability gate runs `specforge gsd <verb> <phase>` (`<capId>-gate` for a predicate gate):
  `@gsd/core` has no generic predicate evaluator (`a_gate_step_reads_the_gates_own_verdict`).
- `[verdict-sentences]` A gate verdict's English sentence is not compared where the facts it holds are
  (`security/tests/cli/parity_scenario.rs`).
- `[uat-acknowledged-marker]` A twin UAT session has no `audit_acknowledged` marker, so an open gap stays reported until
  a gap-closure plan resolves it (`core/tests/cli/parity_verify.rs`).

A span whose v1.24.0 change belongs to a capability `@gsd/core` does not have (worktree isolation, return receipts,
the external-job harness) stays collapsed under the reviewed group `relic`, with the reason in its commit body.
`gsd-behavior-verifier`, new in v1.24.0, stays a row of the Agents table of `gsd/core/contributions/README.md`, owned
by `@gsd/ui` (ADR 0394 D17); no asset embeds it.

## Consequences

The next upgrade starts from a closed tracking of gsd-core v1.24.0:

- `port.lock` has no `resync` row and `PENDING_RESYNC` is empty, so its move re-blesses with `GSD_BLESS=resync` from a
  clean lock and puts the two `#[ignore]`s back only for its own re-port (parity README, steps 3 and 4).
- Its backlog's port-span column says where each span stands at every `upgrade.sh` run, so the re-port's progress
  is read from the file, not written into it.
- `pending_tools.txt` holds the thirteen network-git rows of D2 and no other; a re-port adds no row.
- The committed `gsd_core.wasm` has 12,267 B under its allowance and the builtins 14,097 B under `TOTAL_BUDGET`: the
  next re-vendor that grows `@gsd/core` measures both again by the rule (D5), in its own commit.
- The `ci` job runs the gsd shard in three parts within 40 minutes; a cold part past its budget is re-measured by ADR
  0375 D3, or split further with `--partition`, never answered by a longer timeout.
- `builtins` is green from the fifth re-vendor commit (`ab00740b9`) on: a guest edit after it makes `builtins` red
  until the next one.
