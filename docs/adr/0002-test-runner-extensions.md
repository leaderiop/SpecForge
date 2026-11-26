# Tests belong to extensions: `@specforge/testing` plus one extension per test runner

**Status:** accepted. Amended by [ADR 0094](0094-obligations-are-an-entitys-own-member.md) (placement of `verify` statements; W158 for W020). Amended by [ADR 0125](0125-collects-machine-is-one-port-the-caller-passes.md) (Execution: the command and the consent store are one port the caller passes; every refusal that needs no run comes before any command runs). Amended by [ADR 0280](0280-invariant-is-governances-and-formal-needs-no-software.md) (invariant's owner is governance; `init` enables governance with software). Amended by [ADR 0327](0327-a-collectors-facts-are-read-only-entities-recorded-by-digest.md) (Linkage: a spec file may cite a test fact), with [ADR 0329](0329-code-core-holds-test-facts-and-their-ids.md) (how `@code/core` judges a cited one).
Amended by [ADR 0335](0335-the-host-owns-every-effect-through-one-effect-plane.md) (Execution: two sentences superseded; every spawn goes through the one `Process` port).

Amended by [ADR 0394](0394-the-starter-set-retires-and-every-project-that-loads-it-has-one-fate.md):
`@specforge/testing`, `cargo-test` and `vitest` retire, with the coverage analysis, its A-codes and W004/W009; test
linkage is `requirement` plus `@code/core` test facts, and init accompanies nothing (D5, D6, D10, D20).

Test concepts are spread across the core compiler today. `verify` is core grammar. The `analyze`
coverage pass, the `specforge-report.json` shape and the `collect` normalizer are hard-coded to
`verify`/`tests` field names and to the Rust integration's `target/specforge/*.json` output.
`@specforge/software` marks five kinds testable and owns W004/W009. `collect --collector` is only a
label: nothing is auto-detected, no extension is invoked, and the user must run the test runner
separately and in exactly the way SpecForge expects. That breaks the zero-domain-core rule, and it
makes "which runner, which report, which linkage" a core concern instead of an extension's.

We move all test vocabulary out of core and out of `@specforge/software`:

- **`@specforge/testing`** (runner-agnostic builtin) owns the `verify` statement field and its
  kinds, testability of kinds, W004/W009, the coverage analysis (A001/A002/A011–A014; A011 was later dropped as a duplicate of W003, and A015/A016 added) and the
  normalized test-result format. Core keeps `verify [kind] "..."` only as reserved syntax, like
  `method`: every meaning comes from the registry, and on a kind no extension made testable
  `verify` is an unrecognized field (W020). A fully generic `keyword [ident] "string"` statement was
  considered and rejected: its bare form `verify "..."` is indistinguishable from an ordinary string
  field before the registry exists, so the parser, resolver, formatter and editor tooling would all
  need registry-aware merging for no user-visible gain.
- **One extension per test runner** (`@specforge/cargo-test` and `@specforge/vitest` first;
  `@specforge/pytest`, `@specforge/jest` later) peer-depends on `@specforge/testing` and contributes
  a *collector*: how to detect the runner, the command that runs it, and a `collect__<runner>`
  export that maps the runner's native report to entity results. Several runners can be enabled in
  one project without field conflicts, because none of them adds fields of its own.

**Execution.** This supersedes "SpecForge never executes tests" (README, `docs/vision/README.md`,
`docs/vision/north-star.md`). The compiler still never executes anything, and extensions stay pure
wasm with no process, file or network access. What changes is that a runner extension may
*declare* one command in its manifest, and `specforge collect` runs it on the extension's behalf.
The user sees the exact command and consents once per project; consent is keyed by extension and
command, so a changed command re-prompts, and `--yes` covers CI. The host then hands the report
bytes to the extension's pure `collect__<runner>` export. This is the pattern `prove` already
uses to run z3. We rejected a guest-side `exec` host import: it would open a real hole in the
sandbox and need a new permission model, and nothing requires the guest to choose the command at
runtime. `collect --no-run` parses an existing report without running anything.

**Linkage.** A test states which entity (and optionally which `verify` obligation) it proves, in
the runner's own idiom: vitest test metadata, and in Rust the `#[specforge_test(behavior = "…",
verify = "…")]` attribute, which now registers the test itself instead of requiring a separate
`#[test]`. Spec files carry no test paths, so they don't rot when tests move. The spec-side
`tests [...]` field is retired: linkage is whatever the collected results prove, which also
removes the "declares verify obligations but no tests linkage" advisory that fired even after a
successful `collect`.

**Amendment (2026-11-02, ADR 0327).** A spec file may cite a test fact by a scheme reference
(`proof ["js:pkg/file.test.js#name"]`): a collector writes the fact, and the citation does not rot silently,
because `@code/core`'s E101, W102 and I402 report a reference no fact holds. "Spec files carry no test paths" now
means "no path a tool can't check". [ADR 0329](0329-code-core-holds-test-facts-and-their-ids.md) says how: a
reference whose owner is still pending is not checked, and one no store of its scheme was collected for is W102.

**Consequences.** This is a breaking change for any project that uses `verify`: it must enable
`@specforge/testing`, which `init` does whenever it enables `@specforge/software`. This repository's
own corpus and roughly 3,000 annotated tests migrate with it. Rust's stable libtest has no JSON
output, so `@specforge/cargo-test` keeps reading the per-test report that the attribute writes,
rather than nextest JUnit.

**Where the coverage rule lives** is amended by [ADR 0004, D2-f](0004-architecture-migration-decisions.md):
it is the pure crate `specforge-coverage`, owned by `@specforge/testing` and linked both by its Wasm
`coverage` pass and by host surfaces, which compute coverage status with no extension input (P2 in
`provide_mcp_coverage_tool`, `spec/behaviors/mcp-tools.spec`).

## Amendment (architecture round 11, plan 07)

- **Execution.** Consent to run a collector's command is the operation's `Asking`: `--yes` is `Yes`, MCP is
  `Nobody`, the CLI's terminal is the `Asker` ([ADR 0110](0110-who-can-be-asked-is-one-value-handed-to-an-operation.md)).
  The consent store is still read first.

## Amendment (2026-11-03, ports round, [ADR 0335](0335-the-host-owns-every-effect-through-one-effect-plane.md))

- **Superseded:** "extensions stay pure wasm with no process, file or network access". The host owns every effect
  through one effect plane of four ports (`Process`, `Http`, `Fs`, `Git`); a later decision of the round lets an
  effectful call reach them, granted.
- **Superseded:** "We rejected a guest-side `exec` host import: it would open a real hole in the sandbox and need a new
  permission model, and nothing requires the guest to choose the command at runtime." The permission model is the
  effect plane's grant; the collector's declared command still runs on the extension's behalf, now through the one
  runner, held to a deadline and an output cap.
