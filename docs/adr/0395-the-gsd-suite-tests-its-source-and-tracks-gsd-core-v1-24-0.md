# The gsd suite tests its source, and gsd-core v1.24.0 is tracked on that proof

**Status:** accepted (2026-12-02, round R7 (v1.8), Phase 21). **Amends**
[ADR 0373](0373-gsd-core-is-vendored-on-a-pinned-rustc-with-its-load-and-size-measured.md) D5 (the gate builds
`@gsd/core`'s wasm to load it in the suite's binary: D1),
[ADR 0391](0391-gsd-import-reads-a-planning-folder-once-into-one-edit-plan.md) D12 (`@gsd/import`'s committed blob is
what `builtins` judges, and the suite runs its source build: D1) and
[ADR 0375](0375-ci-caches-are-keyed-once-each-job-has-a-time-budget-and-windows-runs-a-named-subset.md) D3 (the `ci`
job's timeout is 45 minutes, for the gsd shard's source build: Consequences) and
[ADR 0394](0394-the-starter-set-retires-and-every-project-that-loads-it-has-one-fate.md) D13 and D22 (the upgrade
tracks gsd-core v1.24.0, and the re-vendor list carries its changes: D3). **Keeps**
[ADR 0366](0366-gsd-core-is-vendored-as-a-builtin-with-a-size-allowance-of-its-own.md) (the shipped binary embeds the
committed blob, under its allowance), [ADR 0214](0214-a-builtins-name-is-refused-where-extensions-load.md) (E028 stays
whole) and ADR 0375 D3's rule for a budget.

Consequences amended by [ADR 0396](0396-gsd-core-1-24-0-is-re-ported-and-vendored-once.md): the `ci` job's timeout is
40 minutes again, because the gsd shard runs in three parts, each within its own budget (D6); the bullet on the new
`gsd-crates` cache entry is superseded, since the parts save `gsd-native` and `gsd-cli` in its place, and `gsd-cli`
holds the source binary's tree (D6); the re-port this ADR left to phase 22 is done (D1).

## Context

Since 6cd048a37 (`feat(builtins)!: @gsd/core is a vendored builtin, loaded by name, ...`) the `@gsd/core` CLI suite
drove a `specforge` that embeds the committed blobs of `@gsd/core` and `@gsd/import`. A guest edit reached the suite
only after a re-vendor (`cargo run -p xtask --bin revendor`, on the pinned rustc of ADR 0373 D1, under Docker for a
byte-identical blob), so between a guest commit and its re-vendor the suite tested the last vendored component, and a
test that compares a source value (`gsd_kit::tracked_version!()`, `gsd_core::build().declaration()`) with the binary's
output mixed two builds. At gsd-core 1.19.0 the harness still loaded a source-built `GSD_CORE_WASM` as a file entry,
which is how the 1.19.0 move could re-bless its goldens in one commit.

Tracking gsd-core v1.24.0 moves the tracked version, the snapshot and every ported header in one commit, and phase 21
lands about thirty guest commits before the single re-vendor of phase 22. Each of them has to be proven by the CLI
suite on the commit under test, with no `#[ignore]`.

## D1. The suite drives `specforge` built on the source wasm of `@gsd/core` and `@gsd/import`

- `specforge-component` has a non-default feature `source-builtins`, forwarded by `specforge-cli`
  (`source-builtins = ["specforge-component/source-builtins"]`). Under it, the two named rows of `BUILTINS` take
  `include_bytes!(env!(..))` of `SPECFORGE_SOURCE_GSD_CORE_WASM` and `SPECFORGE_SOURCE_GSD_IMPORT_WASM` (absolute
  paths) instead of `<crate>/wasm/<artifact>`. A missing variable is a compile error, never a fallback to the blob. The
  `in` rows (every other builtin) are unchanged.
- `compile_error!` stops the feature in any build without `debug_assertions`: a release never carries it.
- The gate's `gsd` check builds the release wasm of `@gsd/core`, `@gsd/import` and `@gsd/security` from `gsd/` in one
  cargo call, then `specforge` with that feature under the custom profile `gsd-source` (`inherits = "test"`, defined in
  the root `.cargo/config.toml`), always with `-p specforge-cli`, never `--workspace`. `SPECFORGE_BIN` is
  `target/gsd-source/specforge`; `GSD_SECURITY_WASM` stays.
- No committed `*.wasm` and no `wasm/inputs.json` changes. The committed blobs stay what the shipped binary embeds and
  what the `builtins` check judges (byte equality with the pinned Linux build); between a guest commit and the next
  re-vendor that check is the one that fails, as before.

The reason: every CLI test then sees the commit under test, so a guest change is proven end to end in its own commit,
and nothing in a release build, the shipped manifest or the runtime gains a way to load another `@gsd/core`: the
variant is another compilation of the same table.

## Rejected

- **A runtime override** (an environment variable or a flag that loads a component file in place of the embedded
  builtin of the same name). Builtin consent is keyed by name (`Provenance::Builtin` is `KeyedBy::Builtin`,
  `crates/kernel/effects/src/consent.rs:28`), so a component loaded with builtin provenance would inherit every
  approval the user gave the shipped one; loaded as a third party it is what E028 refuses, a file entry that declares
  a builtin's name (`crates/runtime/installed/src/load.rs:194`). Either way the shipped binary would gain the path.
- **A second `[[bin]]`** (`specforge-source` with `required-features`). It changes the shipped manifest that
  `cargo binstall` reads, and the suite would need a copy step to find a binary named `specforge` beside it.

## Consequences

- A cold target builds the `gsd-source` dependency tree once: measured 242 s for the CLI and 64 s for the three wasm
  while planning (macOS, 12 CPUs); this change's first `gsd-source` build took 188 s on the same machine. Warm, a guest
  edit rebuilds the wasm it touches (17 s for all three) and the component and its dependents (30 s).
- At the switch, on 8cc646ce8, no CLI test and no golden moved: the source build answered as the committed blobs did.
- The gsd CI shard's budget and the `ci` job's timeout follow ADR 0375 D3. Nothing of this change runs on CI before
  it merges, so the shard's cold time is estimated from cold local runs of `cargo gate full --only gsd` on an empty
  `CARGO_TARGET_DIR` (gate and every crate cold; macOS, 12 CPUs; 2026-12-03): 695 s on the commit before (the plain
  `specforge` and `@gsd/security` only) and 820 s with this change, a ratio of 1.1799. ADR 0375's cold 1,605 s for the
  shard times that ratio is 1,893.7 s; 1.25 times that is 2,367.1 s, rounded up to a whole minute 2,400 s. That is
  over the 2,100 s cap of a 40-minute timeout, so the `ci` job's timeout becomes 45 minutes (45 x 60 - 300 = 2,400 s),
  and the gate test `the_timeouts_are_the_decided_ones` holds `("ci", 45)`. This amends ADR 0375 D3's list of
  timeouts for `ci` only. Warm, the local `gsd` check took 587 s before and 431 s after (the binary was already built).
- A tool that builds with every feature fails to compile without the two variables: rust-analyzer with
  `rust-analyzer.cargo.features = "all"` is the common case. That is the guard working. A developer leaves
  `rust-analyzer.cargo.features` at its default, or lists the features it needs without `source-builtins`; one who
  wants the editor on the source suite sets `rust-analyzer.cargo.extraEnv` with the two variables pointing at built
  wasm. No tracked file but the gate's own build turns every feature or `source-builtins` on (a workflow, script,
  cargo config or manifest anywhere), held by the gate test `no_build_turns_on_source_builtins`.
- `[profile.gsd-source]` lives in the root `.cargo/config.toml`, not in the root `Cargo.toml`, because round R7 (v1.8)
  keeps that manifest unchanged until its phase 22 re-vendor. A profile defined there
  with `inherits = "test"` builds into `target/gsd-source/` and keeps `[profile.test.package."*"]` (dependencies at
  opt-level 3, wasmtime above all). The `gsd` check triggers on that file.
- CI caches the new profile directory without a new path: `target/gsd-source` is a profile directory of `. -> target`,
  and rust-cache keeps any target subdirectory holding `build`, `.fingerprint` or `deps`. Its key hashes every
  workspace `Cargo.toml` and the root `.cargo/config.toml`, so main's first run after this change saves a new
  `gsd-crates` entry that holds the source binary's tree.
- A test that compares a source value with the binary's output now compares two readings of the same commit, so the
  version bump of the v1.24.0 tracking moves them together, and the `@gsd/core` CLI goldens move with the source.

## D2. The owner's rule decides each choice: the most correct path, whatever it costs

The owner, 2026-12-02: "always take the clean solution not the simplest ... take the most correct path ... we don't
care about the complexity". Phase 21 applied it to every choice, not only to D1's:

- The suite proves each guest commit on its own source (D1) instead of an `#[ignore]` per test the move would break,
  and the version bump stays in the move instead of moving to phase 22.
- The secret guard's hook cases were re-recorded on v1.24.0 inside the phase (G3, D3) instead of replaying the old
  recording until phase 22, so each false-positive fix of v1.24.0 landed test first against upstream's own answers.
- Every call of the v1.24.0 recordings whose answer differed was closed or named: 108 differing calls and 88
  accounting problems went to 0, with the stricter calls decided by a real bash 5.3 and zsh 5.9 run in a scratch
  directory (3 of 4 were false positives and were fixed; the fourth reads a file and is `[heredoc-tag-quoted-pattern]`).
- Nothing found on the way was deferred: zsh's arithmetic inside a span, the `${x:-W}` variants of the feeds, zsh's
  precommand modifiers, and the host pin of a signed commit read with `log.showSignature` (`crates/adapters/git`) each
  landed in the phase.

## D3. `@gsd/core`, `@gsd/import` and `@gsd/security` track gsd-core v1.24.0

The three extensions track gsd-core v1.24.0 (tag `v1.24.0`, upstream commit
9302bb79b05978f2f061cbaf0cfe4e9929dac960). It amends [ADR 0394](0394-the-starter-set-retires-and-every-project-that-loads-it-has-one-fate.md)
D13, which named v1.23.0: v1.24.0 was the latest release when phase 21 was planned (2026-11-29), and tracking it whole
costs the same one re-vendor (D22 of that ADR).

- **The move** is one commit (`9454556df`): the snapshot `gsd/parity/upstream/v1.24.0` (its SOURCE.md names the tag,
  the commit and a sha256 per file), `gsd_kit::tracked_version!()` and the three `tracks = "gsd-core@1.24.0"`, every
  ported header, the roster and settings rows the backlog names, `gsd/E325` and `gsd/W326`
  (upstream's baseline rules B1 and B2), the port lock re-blessed once with `GSD_BLESS=resync`, and the backlog.
- **The guard suites are re-recorded.** G3 ran upstream's secret-guard suites once under node v24.21.0 on a
  `git archive` of the tag with `npm ci --ignore-scripts`, outside the repository, and vendored three recordings
  (4,339, 121 and 381 calls); `secret-read-exemptions.test.cjs` spawns no guard, so it has none. Upstream's oracle of
  the `$'…'` decoders (1,200 words measured on bash and zsh) is vendored beside them. All three guard suites replay
  and account with no entry in `PENDING_RESYNC`.
- **The backlog closes** (`gsd/parity/backlog/v1.24.0.md`): 478 changes and none unowned; each of the 384 entries of
  the release notes from 1.20.0 to 1.24.0 has a row with the commit it landed in or why not; each port span the
  changes touch says where it stands.
- **Phase 22 holds the rest**: the re-port of the 580 `resync` rows of `port.lock` (585 of the backlog's spans, in
  v1.19.0's numbering, map onto them), the three suites still in `PENDING_RESYNC`
  (`gsd-statusline`, `perf-317-context-monitor-fs`, `worktree-safety`) with the two `#[ignore]`s that wait for them,
  the re-recording of the taskboard, vault and ledger goldens, and the one re-vendor that makes `builtins` green.

## D4. The guard's divergences are named, each with its test

A divergence is a bullet `- [tag]` under "Known divergences (named, not fixed)" in `gsd/parity/ACCEPTANCE.md`; an
accounted skip names it as `diverges: [tag]`, and the accounting fails on a tag that section does not hold. Phase 21
names these, and its review fixes named `[operand-brace-expansion]`, `[program-operands]`, `[command-settings]`,
`[same-line-scripts]`, `[on-disk-scripts]` and `[codex-config-dir-boundary]`, each in ACCEPTANCE with its test:

- `[guard-always-fail-closed]` The secret guard denies on its own error and no setting turns it off or open, where
  upstream's `ON_CRASH` allows a crash unless an environment variable says deny (`core/tests/hooks.rs`,
  `the_secret_guard_fails_closed_with_no_switch`).
- `[debugger-reads-rereaders]` The spawn check reads every command a re-reader runs (`find -exec`, xargs's
  sub-command, `watch`), where upstream's reads none (`secrets/tests/rereaders.rs`,
  `find_exec_xargs_and_watch_run_their_command`).
- `[nesting-code]` Every nesting limit answers one code, `command-too-nested` (`secrets/tests/nesting.rs`,
  `a_script_nested_past_three_levels_is_denied`; `tests/cli/hooks_guards.rs`, `a_script_nested_four_deep_is_denied`).
- `[env-split-string-reserved-word]` A reserved word or a zsh precommand modifier in front of `env -S` hides nothing,
  where upstream takes it as the command word and allows (`secrets/tests/env_split.rs`,
  `a_reserved_word_before_env_split_string_hides_nothing`).
- `[secret-read-exempt-inert]` `hooks.secret_read_exempt` is declared and exempts nothing, as no hook reads the HEAD
  tree ([ADR 0394](0394-the-starter-set-retires-and-every-project-that-loads-it-has-one-fate.md) D14;
  `tests/cli/hooks_guards.rs`, `an_exempt_listed_secret_is_still_denied`).
- `[executor-runtime-informational]` A plan's `executor_runtime` is read by no rule and never refused, as nothing here
  dispatches a foreign executor (`tests/cli/plan_rules.rs`, `executor_runtime_is_informational`).
- `[xargs-arg-file-stdin]` `xargs -a -` reads its names from stdin, so what feeds it names the files read
  (`secrets/tests/feeds.rs`, `a_here_string_fed_to_xargs_is_its_input`).
- `[expansion-too-complex]` A word past 4,096 variants or 32 levels of `${name:-word}`, and a `claude --agent` brace
  list past 64 words, is denied as too complex where upstream names the word (`secrets/tests/braces.rs`,
  `a_parameter_default_is_judged_with_and_without_its_word` and `a_brace_list_after_agent_names_the_debugger`).
- `[zsh-arithmetic-in-span]` zsh's `$[ … ]` and a quoted `$(( … ))` are arithmetic inside a `$( )` body too, as zsh
  lexes them (`secrets/tests/ansi_c.rs`, `a_quote_in_zsh_arithmetic_hides_no_read`).
- `[heredoc-tag-quoted-pattern]` `: <<${x#'}'}`, that line, then `cat .env` is denied: bash 5.3 runs the read, which
  upstream's test pins allowed (the accounted skip in `secrets/tests.rs`).
- `[scan-budget-tokens]` The scan budget counts tokens (`MAX_SCAN_TOKENS`, raised to 524,288 in phase 21) where
  upstream counts characters and separators, so its budget-unit cases have no counterpart; the reach upstream
  documents is read (`secrets/tests/limits.rs`, `a_script_of_upstreams_documented_reach_is_scanned`). It is looser
  than upstream in its verdict, and only where it read the whole command: past upstream's budget the guard allows a
  command only when its scan stopped for no limit and held no part unread, and a scan whose readings need more than
  the token budget stops as `command-too-complex` (`ff45681a1`; `secrets/tests/limits.rs`,
  `a_command_allowed_past_upstreams_budget_is_read_to_its_last_word`, sweeps three scripts across the budget).

The reason: a stricter answer than upstream's is kept only where a real shell reads the file, and every difference is
written where the accounting can hold it to its tag.

## D5. A hook's stdin has a deadline, and a subagent's hook reads no session

- **The stdin deadline** (`ad3e51653`): `specforge hook` reads stdin on a thread and waits 3 s, upstream's stdin
  timer (#5784; `STDIN_DEADLINE`, `crates/surfaces/cli/src/hook.rs`). Past it the event is unreadable and the hook's
  own `on_failure` answers: a deny for the secret and spec guards, given as exit 0 with the host's deny JSON, the
  answer every hook deny takes.
- **Subagent events** (`7b17b68a8`, `0be4ff691`): a Claude Code or Codex hook input carrying `agent_id` is a
  subagent's. The hosts adapter gives it no session (the parent's `session_id` is not read), marks it on the ops
  port's `HostHookEvent` (`subagent`), and ops drops its state patch silently, so a subagent neither reads nor writes
  the parent's session state (#6360). No protocol type changes; Cursor reads as before. The workflow guard, which
  reads the session's `/gsd-` marker, is silent on an input with no session (D-23).

## Consequences of the tracking

- `UPG all` (round R7's checker of phase 21) reads 0 at the phase head: the version, the backlog, the settings, the
  codes, the divergences, the guard recordings, the tags and the frozen paths.
- Until phase 22's re-vendor the `builtins` check fails on the stale committed blobs, as D1 says; `audit` fails only
  on `extensions/checks/Cargo.lock` (a yanked `pin-project-lite`), which the same re-vendor moves.
