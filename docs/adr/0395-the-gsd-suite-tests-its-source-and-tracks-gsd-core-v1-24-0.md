# The gsd suite tests its source, and gsd-core v1.24.0 is tracked on that proof

**Status:** accepted (2026-12-02, round R7 (v1.8), Phase 21). **Amends**
[ADR 0373](0373-gsd-core-is-vendored-on-a-pinned-rustc-with-its-load-and-size-measured.md) D5 (the gate builds
`@gsd/core`'s wasm to load it in the suite's binary: D1),
[ADR 0391](0391-gsd-import-reads-a-planning-folder-once-into-one-edit-plan.md) D12 (`@gsd/import`'s committed blob is
what `builtins` judges, and the suite runs its source build: D1) and
[ADR 0375](0375-ci-caches-are-keyed-once-each-job-has-a-time-budget-and-windows-runs-a-named-subset.md) D3 (the `ci`
job's timeout is 45 minutes, for the gsd shard's source build: Consequences). **Keeps**
[ADR 0366](0366-gsd-core-is-vendored-as-a-builtin-with-a-size-allowance-of-its-own.md) (the shipped binary embeds the
committed blob, under its allowance), [ADR 0214](0214-a-builtins-name-is-refused-where-extensions-load.md) (E028 stays
whole) and ADR 0375 D3's rule for a budget.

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
  wasm. No build path in `gate/`, `.github/`, `xtask/` or `.cargo/` turns every feature on, held by the gate test
  `no_build_turns_on_every_feature`.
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

The decisions of the v1.24.0 tracking are added to this ADR when the phase closes.
