# The starter set retires, and every project that loads it has one fate

**Status:** accepted (2026-11-26, round R7 (v1.8), Phase 15); D23 added 2026-12-07 (the v1.8 audit), its update bullet 2026-12-08. **Amends**
[ADR 0002](0002-test-runner-extensions.md) (testing, cargo-test and vitest retire, with the coverage analysis, its
A-codes and W004/W009; init accompanies nothing: D5, D6, D10, D20),
[ADR 0004](0004-architecture-migration-decisions.md) D2-f (the shared coverage crate retires and only `Status` moves
into `specforge-common`: D5),
[ADR 0216](0216-a-coverage-status-says-whether-its-entity-counts.md) (`Standing::status` answers from the standing
alone, with no verdict; the coverage row's summary and proof columns retire: D5),
[ADR 0280](0280-invariant-is-governances-and-formal-needs-no-software.md) D1 and D3 (governance and formal retire;
init no longer enables governance with software: D10, D20),
[ADR 0364](0364-the-software-kinds-are-dropped-and-a-census-gives-every-old-kind-its-fate.md) D2 (absorb reads 22
old kinds: D2), D4 (the census test reads the convert and hand-author allowlist and retires with absorb: D2, D20) and
its Consequences (a recorded SHA, not a tag: D20),
[ADR 0367](0367-the-self-spec-sample-retires-at-the-swap-and-absorb-stays-while-the-old-builtins-ship.md) D2 (its
trigger is met at phase 20: D20),
[ADR 0369](0369-the-builtin-vocabulary-maps-a-kind-keyword-to-every-builtin-that-declares-it.md) D3 (one builtin
set: D20),
[ADR 0372](0372-the-converter-gives-every-old-kind-one-fate-and-writes-gsds-ids.md) D1 (22 kinds, then the table goes
with absorb: D2),
[ADR 0373](0373-gsd-core-is-vendored-on-a-pinned-rustc-with-its-load-and-size-measured.md) D7 (the starter-set rules
end with `Family::Old`: D20),
[ADR 0374](0374-the-root-spec-runs-on-gsd-core-and-its-tests-name-requirements.md) D8 (a text-only corpus with no
project file: D3) and D9 (its premise ends and each project it lists has a fate: D20, D21) and
[ADR 0375](0375-ci-caches-are-keyed-once-each-job-has-a-time-budget-and-windows-runs-a-named-subset.md) D4 (the Windows subset no longer runs absorb: D20). **Keeps**
[ADR 0372](0372-the-converter-gives-every-old-kind-one-fate-and-writes-gsds-ids.md) D5 (the in-force decision rule
stands for conversion by hand; only its enforcement goes with absorb: D7). No protocol, SDK or guest-input change
comes with this decision; the protocol's coverage wire fields stay until a later protocol bump.

## Context

- At 231d88863 the seven starter extensions, `@specforge/software`, `@specforge/governance`, `@specforge/formal`,
  `@specforge/product`, `@specforge/testing`, `@specforge/cargo-test` and `@specforge/vitest`, hold 18,700 lines of
  Rust under `extensions/<name>/` (software 720, governance 511, formal 2,669, product 13,832, testing 321,
  cargo-test 370, vitest 277), 7 committed blobs of 5,114,899 B together, 87 diagnostic codes the catalog lists as
  theirs and 112 pinned declaration files (16 in each `crates/runtime/component/tests/declarations/specforge_<name>/`).
- `git ls-files '*specforge.json'` lists 35 manifests at 231d88863, and 25 of them name a retired extension. absorb,
  really run on each of the 25, exits 0 on 11 and 2 on 14: 10 sources report errors (old-spec's E013 among them) and
  4 stop on a kind with no fate or a required value no rule fills.
- At 231d88863, 332 tracked `.rs` files under `crates/` name a retired extension: 311 test-bearing and 21 host
  source. Each test-bearing file has one class: delete-with-kind 8, rebase-surviving 223, rebase-fake 80 (43 of them
  tagged text, 7 parse-only). Each of the 96 snapshots maps to a test file, and a second-order set of 41 files (29
  under `crates/`, 12 outside it) reaches the old set without naming it. The per-file triage lives in the census, not
  in this ADR.
- X3 (D11) reads 1,324 (file, extension) pairs in 625 files at 231d88863. The name form alone gives 608 files and
  1,294 pairs; the path form adds 17 files and 30 pairs.
- Two X3 hits sit in surviving blob inputs: `crates/leaf/protocol-types/src/declaration.rs` lines 207 and 234, an
  input of all 21 surviving blobs, and `extensions/javascript/vitest/src/lib.rs` line 16, an input of one.
- The owner settled the round on 2026-11-25: the `videos/` spec sources are deleted, not migrated; the 18
  `specforge-*` skills are deleted, not rewritten; the gsd-core upgrade is inside v1.8, after the retirement; the
  examples follow O1 and coverage O5; init follows O10; every other default from O1 to O19 is accepted as written; no
  git tag is made. On 2026-11-26 the owner added two things: each amended ADR gets a one-line pointer to this one, in
  the same commit, and X3 counts the path form `extensions/<name>` as well as the name form.
- The measured facts live in the census: the gitignored
  `.planning/phases/15-decisions-census-and-x3-definition/15-CENSUS.md`, its copy `15-CENSUS.md` in the round folder
  `gsd/beyond-parity/r7/` of the planning folder, and the read-only script `census.py` beside it, which each later
  phase re-runs at its start to show drift.

## D1. Shop and todo-app stay, regulated-process goes, and one roadmap example replaces two (O1)

- `examples/shop` is converted: absorb runs as the driver (it keeps 1 of 3 entities at 231d88863), then the project
  is completed by hand on `@gsd/core` and `@code/core`.
- `examples/todo-app` is kept and hand-authored. At 231d88863 absorb stops on it (a `property`, a kind with no fate
  yet); with D2's formal fates it keeps 5 of 29 entities (17%), so it is never called converted by script.
- `integrations/rust/spec` is converted (absorb keeps 13 of 31 entities). Its manifest then moves up to
  `integrations/rust/specforge.json` with `spec_root` `spec`, beside the Cargo workspace it describes, as the root
  project's `specforge.json` sits beside `spec/`: `@rust/cargo` finds a project's packages from its root, and has
  no setting that points elsewhere, so from `spec/` its tests could prove no requirement.
- `examples/regulated-process` is deleted: its point, limits an SMT solver checks, retires with formal.
- `examples/product-launch` and `examples/spec-driven-method` are replaced by one real `@gsd/core` roadmap example,
  built like `gsd/parity/fixtures/taskboard`, and both originals are deleted.

Every converted or authored project checks with 0 errors. D21 gives every manifest's row.

The reason: every example must load only builtins that ship after phase 20, and one roadmap example on `@gsd/core`
shows what the two product examples showed, on kinds that ship.

## D2. The five formal kinds are dropped whole, and the census test reads an allowlist (O2)

absorb's table gains five `Dropped` rows, `property`, `axiom`, `protocol`, `refinement` and `process`, each dropped
whole and ledgered with its reason (formal retires and no `@gsd/core` kind holds it), so absorb reads 22 old kinds.
The host `prove` pass stays dormant. A redesign of the z3 route is out of scope (`todos/0001`).

The census test (MIG-01) reads D21's convert and hand-author allowlist: `examples/shop`, `examples/todo-app` and
`integrations/rust/spec` (now the project `integrations/rust`, D1). `examples/product-launch`, the CLI fixtures that
hold errors by design and `fixtures/old-spec` still stop the run, as intended: their rows in D21 are delete, re-base
and text-only, and none of them is converted.

**Amends** ADR 0364 D2. It read: "Each is ledgered with its reason. absorb reads the four kinds so that none is skipped
unrecorded: it reads 17 old kinds, where it read 13 at the baseline." It now reads: absorb reads 22 old kinds; the
five formal kinds are dropped whole and each is ledgered with its reason.

**Amends** ADR 0364 D4. It read: "Its test lands with the conversion. Before the swap it reads the whole-spec run.
After the swap it reads absorb's fixture projects under `xtask/tests/fixtures/`, which must hold every old kind." It
now reads: the test reads the convert and hand-author allowlist of ADR 0394 D21, and it is deleted with absorb (D20).

**Amends** ADR 0372 D1. It read: "The 17 old kinds each have one entry in the converter's table." and "absorb reads
every authored entity of the source; an entity of a kind with no fate stops the run." It now reads: the 22 old kinds
each have one entry in the table: six convert, and the other sixteen, the five formal kinds among them, are dropped
whole; an entity of a kind with no fate still stops
the run; the table is deleted with absorb (D20).

The reason: todo-app holds a `property`, and without a fate absorb stops on it before any write; a census test over
every manifest would fail on projects that are never converted.

## D3. `fixtures/old-spec` is a text-only corpus (O3)

`fixtures/old-spec` keeps its 200 `.spec` files byte-identical; its `specforge.json` goes (phase 17), and it is not
converted. The tests that compiled it as a project get these fates (the census's old-spec loaders table):

- `crates/app/ops/tests/operations/migrate.rs:117`, the frozen-spec migrate test, is deleted;
- the `crates/app/ops/tests/operations/finder_references.rs:49` test is deleted;
- `crates/session/project/tests/scopes.rs:129` is reduced to parse-only;
- the LSP token_agreement test, through `OLD_PROJECT` at `crates/surfaces/lsp/tests/main.rs:72`, is reduced to
  parse-only.

The other loaders the census lists (`crates/app/ops/src/authoring/format/edits.rs`, the parser's `expr/tests.rs`,
`testing.rs` and `lex.rs`, the tree-sitter `recovery.rs`, `gate/src/checks.rs` and its tests) read the `.spec` text
or path only and stay. The parser, formatter and tree-sitter corpus tests need no registry: the census found that
`specforge_parser::testing::corpus()` reads `.spec` text only, reads no manifest and builds no registry, and the 200
files of `fixtures/old-spec` alone meet its floor of 200. `CORPUS_ROOTS` keeps `fixtures/old-spec`. The formatter
tests pick corpus files by position, so a phase that changes `examples/` or `integrations/` compares the suites
before and after.

**Amends** ADR 0374 D8. It read: "`fixtures/old-spec/` holds the pre-swap spec's 200 `.spec` files under `spec/` and
its project file, never edited." and "The gate checks it as no project." It now reads: `fixtures/old-spec/` holds the
200 `.spec` files under `spec/`, byte-identical and never edited, and no project file; the gate checks it as no
project.

The reason: no registry can resolve the old kinds once the blobs are gone, so a test that compiles the corpus as a
project cannot be re-pointed; the corpus is there for its syntax, which needs no registry.

## D4. Re-based fixtures use `@gsd/core` `requirement`, and host unit tests use fakes (O4)

The 15 CLI fixtures and the VS Code sample are re-based, never converted, on `@gsd/core`'s `requirement`. Host unit
tests use in-process `declaring(...)` fakes. Assertions on W001 to W010, W123 and I048 are deleted with their kind.
E007 (a module cycle) is retargeted to `gsd/E102`. The census's triage classes (delete-with-kind 8, rebase-surviving
223, rebase-fake 80) and its per-test notes for class-mixed files are the per-file plan for phases 17 and 18; every
class is heuristic, so each delete-with-kind and class-mixed file is read before a test is deleted.

The reason: a black-box fixture needs a kind that ships, and `requirement` is the one every converted project uses; a
host unit test needs no blob at all.

## D5. The host side of coverage retires, and only `Status` moves to `specforge-common` (O5)

Retired: the coverage pass (`COVERAGE_PASS`, `@specforge/testing:coverage`), its five testing A-codes (A001, A002,
A014, A015, A016), `analyze --min` and the `crates/leaf/coverage` crate (`specforge-coverage`), with its tests and its
golden vectors `tests/fixtures/coverage-cases.json`. A010 is not among them: it belongs to core's `contracts` pass
(`crates/app/ops/src/analysis/builtin_passes.rs`) and stays. The host no longer proves anything from recorded tests.
The protocol's wire fields `supports_verify`, `testable` and `exempts_obligations` stay until a later protocol bump,
because a `protocol-types` change rebuilds every blob; so do `PassEntity`'s `testable`, `owes_none`, `verify_kinds`
and `verify_texts`, which the host still fills. Proof coverage is X2 (ADR 0393) plus `requirement.proof`.

`coverage_status` keeps its five values on read views, because the kept `testable` flag still feeds it. With no proof
rule, an entity's status comes from its standing alone, through `Standing::status()`, which takes no verdict:

- `not_testable` when its kind is not testable;
- `exempt` when its kind is testable and it owes no obligations and declares none;
- `uncovered` otherwise: it counts, and nothing on the host proves it.

This is what the retired rule answered with no recorded report (an empty verdict is `uncovered`), so a project that
never ran `collect` sees the same statuses. `covered` and `partial` are never emitted again; they stay in the
read-view schema until the later protocol bump. At 231d88863 no surviving builtin marks a kind `testable`, sets
`supports_verify` or adds `verify_kinds` through an enhancement (their pinned declarations under
`crates/runtime/component/tests/declarations/`), so after phase 20 every entity of a project on the shipped builtins
reads `not_testable`. Only an extension that sets the kept `testable` flag can produce `exempt` or `uncovered`.

Each public item of `crates/leaf/coverage` has one fate:

| Item | Fate | What replaces each use |
|---|---|---|
| `Status`, with `Status::counts` and its serde names | moves to `specforge-common`, as `specforge_common::coverage::Status` | `impl Shape for Status` (`kernel/common` `shape.rs`) names the local type; `pipeline/emitter` (`brief.rs`, `context.rs`, `emit.rs`, `json.rs`, `EmitOptions::coverage`) and every import of `specforge_project::coverage::Status` read it from `specforge-common` |
| `Counting`, with `counts`, `exempt` and `status` | deleted; its rule folds into `Standing` (`pipeline/registry` `snapshot/standing.rs`), its only surviving caller, which already holds the three facts | `Standing::counts()` keeps its rule (testable, and owes or declares obligations); `Standing::status()` answers as above; `Standing::counting()` goes |
| `Verdict`, with `Verdict::of`, `is_proven` and the crate-private `Verdict::status` | deleted | `Standing::status(&Verdict)` becomes `Standing::status()`; the readers below stop reading a verdict |
| `Entity`, with `Entity::risk`, `From<&PassEntity>`, `obligations`, `counting` and `counts_toward_coverage` | deleted | its callers retire: `assess`, the formal, product and testing guests, and `EntitySnapshot::coverage_entities` (`snapshot/wire.rs`), which goes with its only caller; the registry test that builds one (`snapshot/tests/standing.rs`) asserts on `Standing` instead |
| `assess`, `Assessment`, `Summary` (with `proof_pct`), `Finding`, `Severity`, `Funnel`, `RiskGrading`, `RiskTally`, `TestResultsSummary`, `PROPERTY_VERIFY_KIND` | deleted | their callers retire: the testing guest's pass, `ProjectCoverage::compute`, and the `--min` gate in `analysis/analyze.rs`, which parses the pass summary as `Summary` |

Its users outside the crate:

- `kernel/common`, `pipeline/emitter`, `pipeline/registry` and `session/project` drop their `specforge-coverage`
  dependency; the formal, product and testing guests go with phase 20.
- `ProjectCoverage` (`crates/session/project/src/coverage.rs`) is deleted, with `compute`, `verdict`, `verdicts`,
  `summary`, `statuses` and `is_unverified`, and so is `ProjectView::coverage()`. `statuses` becomes
  `EntitySnapshot::statuses()` in `pipeline/registry`, each entity's `Standing::status()`, which export and query read
  for `coverage_status` and `EmitOptions::coverage`. `is_unverified` becomes `Standing::counts`, which the trace
  prompt's `unverified` list reads.
- `TestReport`, `ReportedEntity`, `ReportedTest`, `ReportError`, `REPORT_FILE`, `ReportRead` and `read_report` stay
  in `specforge-project`, because the report is not the coverage rule: `collect` writes `specforge-report.json`, and
  a judged rule's `test(..)` input, a pass's `tests` input (`PassInput::test_results`), `analyze` and I205/E045 still
  read it. `RecordedCoverage` keeps only its report memo, and `Recorded` only its `report`.
- The read views read no verdict, and none reads the report for coverage, so none fails on an unusable report (E045)
  for coverage's sake:
  - inspect's `EntityCoverage` keeps `status` and loses `verdict` and `recorded`; MCP inspect's `coverage_status` and
    the LSP hover's coverage line read it, and the hover drops its "obligations proven" part;
  - the coverage view (`read::coverage`, MCP `specforge.coverage`, the review prompt) keeps its status filter and its
    rows' `entity_id`, `kind`, `status`, `declared` and `obligations`, both read from `Standing`; `proven`,
    `unproven`, `linked`, `evidence_collected` and the outcome's `summary` go. The view and its MCP tool stay, because
    removing a tool changes every host install golden; that waits for the later protocol bump;
  - stats counts `testable_count`, `declared_count` and `declared_pct` from the standings, and `proof_pct` goes with
    `--min`.

The census's coverage-users table lists 7 Cargo dependents of `specforge-coverage` (4 host crates: `kernel/common`,
`pipeline/emitter`, `pipeline/registry`, `session/project`; 3 retired guests: formal, product, testing) and 27 source
uses outside the crate, 24 of them in host crates.

**Amends** ADR 0004 D2-f. It read: "The coverage rule is a **shared pure crate, `specforge-coverage`, owned by
`@specforge/testing`**, linked by the Wasm pass and the host surfaces". It now reads: `Status` lives in
`specforge-common`; the shared crate, the project-wide rule and the per-entity proof rule retire with the pass, and the
host computes no coverage from recorded tests.

**Amends** ADR 0216. Its D1 read: "The coverage rule answers one status per entity, `Counting::status(&Verdict)`", and
its D2: "Every reader writes it, asked through `Standing::status` (the coverage row, inspect's coverage) or
`ProjectCoverage::statuses`". It now reads: `Standing::status()` answers one status per entity from its standing alone,
`not_testable`, `exempt` or `uncovered`, with no verdict; every reader asks it, and `EntitySnapshot::statuses()`, the
same answer for every entity, replaces `ProjectCoverage::statuses` for export nodes and `EmitOptions::coverage`. The
coverage row's summary and proof columns, the hover's report error (D4) and the A-codes are gone.

**Amends** ADR 0002's coverage paragraphs. It read: "`@specforge/testing` (runner-agnostic builtin) owns the `verify`
statement field and its kinds, testability of kinds, W004/W009, the coverage analysis (A001/A002/A011–A014 ...)" and
"Where the coverage rule lives ... it is the pure crate `specforge-coverage`, owned by `@specforge/testing` and linked
both by its Wasm `coverage` pass and by host surfaces". It now reads: the coverage analysis, its five A-codes (A001,
A002, A014, A015 and A016) and W004/W009 retire with `@specforge/testing`; no shipped builtin declares `verify`; test
linkage is `requirement` plus `@code/core` test facts and the `@rust/test` and `@javascript/*` packs.

The reason: the read views keep a field the kept wire flag still feeds, so `Status` must outlive the crate;
`pipeline/emitter` and `pipeline/registry` sit below `session/project`, so `specforge-common` is the lowest home all of
them reach. Nothing else moves, because nothing else keeps a caller once the pass and the guests are gone.

## D6. The 87 codes move to `RETIRED` (O6)

The 87 codes the retired extensions own (product 39, formal 32, software 8, testing 7, governance 1) move to
`RETIRED` in `crates/leaf/diagnostics/src/lib.rs`, in the deletion commit (D20); a retired code is never reused. Core
remedy texts that name an old extension are rewritten, and the diagnostics doc is re-blessed.

**Amends** ADR 0002 for W004/W009. It read: "`@specforge/testing` (runner-agnostic builtin) owns ... W004/W009". It
now reads: W004 and W009 are retired codes; no builtin owns them.

The reason: a code a user once saw must never mean something else, and the catalog's two-way check needs every row
to have a live owner or a `RETIRED` entry.

## D7. The 13 dropped decision fields stay dropped (O7)

**Keeps** ADR 0372 D5, which reads: "A decision is in force when its status is `accepted` and it carries no
`superseded_by`. It writes `text`, `rationale`, `settled true` and `origin project`. Every other decision is dropped
whole, `docs/adr/` named as its record."

The rule stands as the convention for completing todo-app's and shop's decisions by hand. Once absorb is deleted
(D20), no code enforces it. Revisit it only if todo-app's decisions need a field folded into `rationale`.

The reason: the rule is right for a hand conversion too; only the code that held it goes.

## D8. The `specforge-test` report writer goes in a later round (O8)

The runtime report writer of `integrations/rust/specforge-test` (`atexit.rs`, which writes `specforge-report.json`)
stays for now: the macro grammar stays, the writer is dropped in a later round, and nothing replaces the old
cargo-test collector. `integrations/rust/specforge-test/tests/schemas_test.rs`
(`the_recorded_report_example_matches_its_schema`), which validates
`integrations/rust/specforge-test/tests/fixtures/specforge-report.json` (moved there from `fixtures/todo-app` in phase
20), is checked when the attributes are rewritten.

The reason: the attribute grammar is what the annotated tests carry, and rewriting it belongs with the attributes'
own change; dropping the writer in this round would widen the round for no reader.

## D9. `evaluation/tasks.json` retires (O9)

`evaluation/tasks.json` retires: 9 of its 10 tasks name an expected entity id that no declaration in their fixture
holds, and the tenth (`spec-find-orphans`) names none. Measured at 139cdf636, whose tree differs from 231d88863 only
under `docs/adr/`: each `expected_entities` id was matched against the `<kind> <id>` declarations of the tracked
`.spec` files under the task's fixture (`examples/todo-app` for tasks 1 to 4, `spec/` for the six whose fixture is the
repository root). `registries_populated` appears only in prose, and `behavior`, task 10's id, is a software kind name,
not an entity. `evaluation/gsd-ab/**` is never touched.

The reason: a task set that names missing ids measures nothing, and the A/B tree is pinned.

## D10. init enables detected packs and a test runner, and accompanies nothing (O10)

`specforge init` enables the detected language packs plus `@rust/test` or `@javascript/vitest`, with no accompany
rule: `plan.accompany(...)` in `crates/app/ops/src/authoring/init.rs:243-246` goes. Bare `init` stays structural
(`STRUCTURAL_STARTER`). `@gsd/core` gains a `starter_template` of about 600 B in the single re-vendor (D22),
gate-tested against the vendored blob: 0 errors and no `phase` entity. If that test fails, init falls back to
`STRUCTURAL_STARTER`.

**Amends** ADR 0280 D3. It read: "`init` enables governance with software" and "A project created with software keeps
the invariants it could write before (U4 = a)." It now reads: init enables the detected packs plus a test runner and
accompanies nothing; no builtin it enables needs a peer added for it.

**Amends** ADR 0002's accompany text. It read: "it must enable `@specforge/testing`, which `init` does whenever it
enables `@specforge/software`." It now reads: init enables no `@specforge/*` starter extension; a test runner pack is
enabled because the language was detected.

The reason: the extensions init accompanied are deleted, and a starter that loads `@gsd/core` must check clean
against the blob that ships.

## D11. X3 counts every tracked file that still names one of the seven (O11)

X3 counts (file, extension name) pairs over tracked text files where a file names one of the seven by the name form
`@specforge/<name>` or the path form `extensions/<name>`, followed by a character that cannot continue a name, or the
line end. A name-form and a path-form hit of one extension in one file are one pair; a file naming two extensions is
two pairs. The census runs exactly this:

```
git grep -I -n -o -E '(@specforge/|extensions/)(software|governance|formal|product|testing|cargo-test|vitest)([^A-Za-z0-9_-]|$)' -- . ':(exclude)docs/adr/**' ':(exclude)docs/research/**' ':(exclude)spec/research/**' ':(exclude)fixtures/old-spec/**' ':(exclude)**/CHANGELOG*' ':(exclude)evaluation/gsd-ab/**'
```

Excluded: `docs/adr/**` (45 files today), `docs/research/**` (0), `spec/research/**` (30), `fixtures/old-spec/**`
(85), CHANGELOG files (0) and `evaluation/gsd-ab/**` (0), and the X3 check's own source and its negative-control
fixture, which phase 23 names by path when it creates them. The three entries that match 0 today are kept so a later
file there does not count. `@specforge/checks` is not retired and does not match.

Not excluded, and cleaned in their phases: the VS Code snippet file `integrations/vscode/snippets/specforge.json`,
`assets/readme/extensions.svg`, `.github/workflows/release.yml`, the scripts, the VS Code TypeScript, the self-spec
prose and `gsd/core/tests/projects/real-size/spec/*`. Binary files never count (`-I`, so the blobs do not); the pattern
is ASCII.

Today's value at 231d88863: 1,324 pairs in 625 files, of which the name form gives 1,294 pairs in 608 files and the
path form adds 30 pairs in 17 files. The target is 0. The gate prints each `file:line`. The check and a negative
control that runs it on a copy holding one old name land in phase 23 (precedent: ADR 0393 D8).

This is broader than O11's "manifests plus Rust literals", and the owner accepted it: loads in `release.yml`, scripts
and the VS Code TypeScript count, which makes the teaching and host-source cleanups checkable by machine.

The reason: a name left in a workflow, a script or an editor extension breaks at run time exactly like one left in a
manifest.

## D12. The `videos/` spec sources are deleted outside git, from an approved list (O12)

The owner approves, in phase 19, the exact list the census records: 41 paths under the main checkout's untracked
`videos/` (15 `specforge.json` and 26 `.spec`, `node_modules` excluded). The deletion happens outside git and deletes
only those paths (no `git clean`); rendered media and recorded outputs (`check.txt`, `evidence/*.json`) stay. The
census's search found no composition that reads them at render time (0 reader lines, 0 lines that run the specforge
binary), and a render of one short before and after the deletion confirms it.
`shorts/08-hard-skill-60s/source/spec/specforge.json` loads no retired extension and is on the list by the
spec-source rule: every spec source goes, not only those that load the seven.

The reason: `videos/` is untracked, so git cannot undo a wrong deletion; an exact, approved list is the only guard.

## D13. The upgrade targets gsd-core v1.23.0, after the retirement (O13)

`@gsd/core`, `@gsd/security` and `@gsd/import` track gsd-core v1.23.0 (upstream commit
e3dcca27e73c3b50d9063192f67fc159769c9f9a) inside v1.8, after the retirement: retire first, upgrade second. The
deletion frees the blob budget, and the upgrade's one re-vendor carries every guest edit (D22). Anything newer than
v1.23.0 is the next round's backlog.

The reason: upgrading first would raise the size budget only for the deletion to lower it again, and would need a
second re-vendor.

D13 amended by [ADR 0395](0395-the-gsd-suite-tests-its-source-and-tracks-gsd-core-v1-24-0.md): the upgrade tracks
gsd-core v1.24.0 (upstream commit 9302bb79b05978f2f061cbaf0cfe4e9929dac960), still after the retirement and in the
same one re-vendor (D3).

## D14. `hooks.secret_read_exempt` is declared and fails closed (O14)

`hooks.secret_read_exempt` is declared and fails closed. A host capability to read the HEAD tree is a named
follow-up that needs a kernel ADR.

The reason: a secret-read guard that cannot check an exemption must refuse, not allow.

## D15. Baseline notation B1/B2 is a static check with two codes (O15)

Baseline notation B1/B2 is ported as a static check with two codes: an error for B1 and a warning for B2. `--replay`
is not applicable.

The reason: SpecForge checks the spec it compiles; it replays no run.

## D16. `executor_runtime` is informational, and the harness keys do not apply (O16)

`executor_runtime` on `plan` is declared informational. `workflow.cross_runtime_execution` and `execute.models.*`
are not applicable, because there is no `specforged` harness. There is no user-global `~/.gsd/defaults.json` layer.

The reason: a key only a harness reads has no reader here, and a user-global layer would make a project's check
depend on the machine.

## D17. `gsd-behavior-verifier` and the deep-verify keys belong to `@gsd/ui` (O17)

`gsd-behavior-verifier` and the deep-verify keys are owned by `@gsd/ui`, as a row in the ownership table only.

The reason: they sit outside `@gsd/core`'s scope, so the ownership table records where they go and nothing is
ported for them in this round.

## D18. Running upstream code is a step the owner runs or approves (O18)

Running upstream code (`upgrade.sh`, the record scripts, `record-hook-cases.cjs`, node 24, `npm ci`) is a named step
the owner runs or approves each time. Upstream is cloned outside the repository.

The reason: those steps execute code from outside the repository and install packages, so each run is a decision.

## D19. The A/B fixture pins hold (O19)

The A/B fixture pins hold. Any `tasks.json` change is asked first (precedent `267e859ce`). `evaluation/gsd-ab/**`
stays at 1.19.0.

The reason: the A/B measures one fixed tree; a change to it is a new experiment, not an upgrade.

## D20. The seven are deleted in one commit, the builtins become one set, and absorb goes

Phase 20 deletes, in one commit: `extensions/<the seven>`, their builtin rows, their 7 blobs, the 112 pin files,
`spec/extensions/<the seven>` and the requirements that commit orphans. In the same commit it regenerates the
vocabulary (`revendor --vocabulary`), moves the 87 codes to `RETIRED` (D6), re-measures `TOTAL_BUDGET` to 22,900,000
(and phase 22's re-vendor commit re-measures it again), and lowers the pinned gate literals (`BUILTIN_CRATES` 26 to
19). It needs no Docker run: `builtins` passes untouched, because no surviving blob input moves.

`Family`, `Family::ALL` and `load_family` fold into `load_builtins`. E026 (the first registration wins) stays, with no
family split.

ADR 0367 D2's trigger is met at phase 20: every tracked project is then converted, re-based, deleted or text-only
(D21). absorb, its fixtures, its `windows-subset` CI step and its gate tests go in that commit.

**Old set last present at:** `807d271e23775ffdcac1883a896babef91427854`

That is the parent of phase 20's deletion commit, the last commit with the old set present. No git tag is made (owner rule). Merging with `--merge` keeps that commit on main, so absorb stays runnable
from it.

Running absorb from it: check the commit out beside the working tree with `git worktree add <dir> <SHA>`, run
`cargo run -p xtask --bin absorb -- --from <project> --to <target>` inside `<dir>` (its builtins and its absorb are the
old set's), then remove the checkout with `git worktree remove <dir>`.

**Amends** ADR 0369 D3. It read: "A family is one of two sets, defined by name" and "Each of the 11 `load_builtins(`
call sites loads one set, or states why it loads all." It now reads: there is one set of builtins, every
`load_builtins(` call site loads it, and E026 is unchanged.

**Amends** ADR 0373 D7. It read: "These hold for the fourteen `@specforge/*` starter-set builtins (`Family::Old`)." It
now reads: its starter-set rules held while `Family::Old` existed, and they end with it.

**Amends** ADR 0367 D2. It read: "The old builtins and absorb are deleted when the last tracked project that loads an
old builtin is gone, the test fixtures included". It now reads: absorb is deleted with the old builtins at phase 20,
and it runs from the commit recorded here.

**Amends** ADR 0364's Consequences. It read: "The ledger, with the tagged pre-swap commit, is their record." It now
reads: the ledger, with the commit recorded here, is their record.

**Amends** ADR 0374 D9. It read: "They stay (ADR 0367 D2, D3), because tracked projects still load the old
builtins." It now reads: its premise ends at phase 20; every project it listed has its fate in D21, except
`xtask/tests/fixtures/links`, which was already gone at 231d88863.

**Amends** ADR 0280 D1. It read: "`@specforge/governance` declares `invariant`". It now reads: governance and formal
are deleted; an invariant converts to a `requirement`
([ADR 0370](0370-gsd-core-holds-exactly-gsd-cores-kinds-and-fields.md)).

**Amends** ADR 0002. It read: "One extension per test runner (`@specforge/cargo-test` and `@specforge/vitest` first;
`@specforge/pytest`, `@specforge/jest` later) peer-depends on `@specforge/testing`". It now reads: testing, cargo-test
and vitest are deleted; the test runner packs are `@rust/test` and the `@javascript/*` packs, which need no
`@specforge/testing`.

**Amends** [ADR 0375](0375-ci-caches-are-keyed-once-each-job-has-a-time-budget-and-windows-runs-a-named-subset.md) D4. It read: "On `windows-latest`, `ci.yml` runs three named steps", the third
`Windows subset: absorb` (`cargo nextest run --no-fail-fast -p xtask --bin absorb --test absorb_e2e`), with a
Windows-only nextest override for `binary_id(xtask::absorb_e2e)`. It now reads: the `windows-subset` job runs two
named steps, `checked_tree` and `USERPROFILE beside HOME`; the absorb step and its override are deleted with absorb.

The reason: six invariants tie to the same moment (the catalog in both directions, the orphaned self-spec
requirements, the pinned declarations, the size budget, the builtin rows and the gate literals), so the deletion is
one atomic commit, and everything that can land earlier does.

## D21. Every tracked old-kind manifest has one fate

The dispositions come from real absorb runs at 231d88863; the convert and hand-author rows are D2's census-test
allowlist. The table names each manifest where it was at 231d88863; the converted Rust integration's now sits at
`integrations/rust/specforge.json` (D1).

| Manifest | Retired extensions named | absorb at 231d88863 | Disposition |
|---|---|---|---|
| `crates/surfaces/cli/tests/fixtures/coverage/fx1/specforge.json` | formal, product, software, testing | exit 2: 1 stop(s) before any write: property no_lost_login | re-base |
| `crates/surfaces/cli/tests/fixtures/navigation/cyc/specforge.json` | software | exit 2: the source reports 2 error(s): E006 x2 | re-base |
| `crates/surfaces/cli/tests/fixtures/navigation/nav/specforge.json` | governance, software | exit 2: the source reports 3 error(s): E003, E006 x2 | re-base |
| `crates/surfaces/cli/tests/fixtures/navigation/port/specforge.json` | software | exit 0: kept 0 of 2; dropped whole 2 (port 1, type 1) | re-base |
| `crates/surfaces/cli/tests/fixtures/navigation/rn/specforge.json` | governance, software | exit 2: the source reports 1 error(s): E006 | re-base |
| `crates/surfaces/cli/tests/fixtures/parity/body_parser_type/specforge.json` | software, testing | exit 0: kept 0 of 1; dropped whole 1 (type 1) | re-base |
| `crates/surfaces/cli/tests/fixtures/parity/clean/specforge.json` | software, testing | exit 0: kept 0 of 2; dropped whole 2 (behavior 1, type 1) | re-base |
| `crates/surfaces/cli/tests/fixtures/parity/delete_file/specforge.json` | software, testing | exit 2: the source reports 1 error(s): E006 | re-base |
| `crates/surfaces/cli/tests/fixtures/parity/exclude/specforge.json` | software, testing | exit 0: kept 0 of 1; dropped whole 1 (behavior 1) | re-base |
| `crates/surfaces/cli/tests/fixtures/parity/import_cycle/specforge.json` | software, testing | exit 0: kept 0 of 2; dropped whole 2 (behavior 2) | re-base |
| `crates/surfaces/cli/tests/fixtures/parity/missing_import/specforge.json` | software, testing | exit 2: the source reports 1 error(s): E025 | re-base |
| `crates/surfaces/cli/tests/fixtures/parity/product_cycle/specforge.json` | product, software, testing | exit 2: the source reports 2 error(s): E007 x2 | re-base |
| `crates/surfaces/cli/tests/fixtures/parity/spec_root_set/specforge.json` | software, testing | exit 2: the source reports 1 error(s): E003 | re-base |
| `crates/surfaces/cli/tests/fixtures/parity/unknown_extension/specforge.json` | software, testing | exit 2: the source reports 1 error(s): E028 | re-base |
| `crates/surfaces/cli/tests/fixtures/read_views/rv1/specforge.json` | software, testing | exit 0: kept 0 of 6; dropped whole 6 (behavior 3, type 3) | re-base |
| `examples/product-launch/specforge.json` | governance, product | exit 2: 2 required value(s): phase v1.0.0/01 goal; phase v1.0.0/02 goal | delete |
| `examples/regulated-process/specforge.json` | formal, governance, software | exit 2: 5 stop(s) before any write: process batch_lifecycle; process deviation_handling; property certified_before_shipped; property every_batch_decided; protocol qa_qp_handover | delete |
| `examples/shop/specforge.json` | cargo-test, governance, software, testing | exit 0: kept 1 of 3; dropped whole 2 (behavior 1, type 1) | convert |
| `examples/spec-driven-method/specforge.json` | governance, product, software, testing | exit 0: kept 5 of 18; dropped whole 13 (behavior 3, channel 1, deliverable 1, journey 1, milestone 2, module 1, persona 1, term 3) | delete |
| `examples/todo-app/specforge.json` | cargo-test, formal, governance, product, software, testing | exit 2: 1 stop(s) before any write: property no_lost_completion | hand-author |
| `fixtures/old-spec/specforge.json` | cargo-test, formal, governance, product, software, testing | exit 2: the source reports 1 error(s): E013 | text-only |
| `integrations/rust/spec/specforge.json` | cargo-test, formal, governance, product, software, testing | exit 0: kept 13 of 31; dropped whole 18 (behavior 5, decision 1, event 2, milestone 1, port 3, type 6) | convert |
| `integrations/vscode/test/fixtures/sample-project/specforge.json` | software, testing | exit 2: the source reports 1 error(s): E004 | re-base |
| `xtask/tests/fixtures/absorb-sample/specforge.json` | governance, product, software | exit 0: kept 6 of 24; dropped whole 18 (behavior 2, decision 1, failure_mode 2, journey 2, persona 2, term 9) | delete |
| `xtask/tests/fixtures/absorb/old/specforge.json` | formal, governance, product, software, testing | exit 0: kept 17 of 40; dropped whole 23 (behavior 1, channel 2, decision 5, deliverable 2, event 1, failure_mode 2, journey 2, milestone 1, module 1, persona 1, port 1, ref 1, term 2, type 1) | delete |

Totals: re-base 16, convert 2, hand-author 1, delete 5, text-only 1. The 10 tracked manifests that name no retired
extension are out of scope; the census lists each with its reason.

## D22. Guest-input edits wait for the one re-vendor

No guest input changes before phase 21: `crates/leaf/protocol-types/**`, the source of the surviving guests under
`extensions/` and `gsd/`, the extension SDK, `checks-kit`, `gsd/kit` and the hashed tables of the root `Cargo.toml`.
`protocol-types` changes only in phase 22's batch. Phases 16 to 20 append to the running list in the round folder's
`README.md` instead. The list is seeded with the four items the census found: the vitest comment
(`extensions/javascript/vitest/src/lib.rs:16`), the `@gsd/core` `starter_template` (D10), the v1.23.0 changes (D13)
and the two doc comments in `crates/leaf/protocol-types/src/declaration.rs` at lines 207 and 234.

`builtins` passes untouched through phases 15 to 20 and may be red only inside phases 21 and 22. There is exactly one
Docker re-vendor (linux/amd64, plain clone), in phase 22, with a reserve second one only if review finds a guest
defect.

The reason: `declaration.rs` is an input of all 21 surviving blobs, so a single edit to it moves every blob; batching
every guest edit into one re-vendor pays that cost once.

D22 amended by [ADR 0395](0395-the-gsd-suite-tests-its-source-and-tracks-gsd-core-v1-24-0.md): the list's third item
is the gsd-core v1.24.0 changes (D3), and the `@gsd/core` suite proves each phase 21 guest edit on its own commit
through a source build while `builtins` waits for the re-vendor (D1).

D10, D13, D17 and D22 carried out by [ADR 0396](0396-gsd-core-1-24-0-is-re-ported-and-re-vendored.md):
`@gsd/core` declares its starter (D10: D4); the builtins track gsd-core v1.24.0 (D13: D1); `gsd-behavior-verifier`
stays a roster row (D17: D7); one re-vendor (`deb46837c`) carried every guest edit of the re-port and two reserve
runs (`94d4048e8`, `416222747`) the review's guest fixes, a fourth (`5a01c00e8`) the serde_json raise, and a fifth
(`ab00740b9`) the kind attribute `never_inferred` ([ADR 0397](0397-x3-is-a-gate-row-and-a-planted-copy-proves-it-can-fail.md)
D8) (D22: D5).

D11 carried out by [ADR 0397](0397-x3-is-a-gate-row-and-a-planted-copy-proves-it-can-fail.md): the gate row `x3`
(`gate/src/x3.rs`) counts X3 at every commit, the hook over the staged blobs, excluding by path the check's literal
tests (`gate/src/x3/tests.rs`) and reading `**/CHANGELOG*` as any path segment starting with `CHANGELOG`, the root's
included; after the real count, the same count over the tree plus one planted file served in memory must read
exactly one pair more (D1, D3, D5).

## D23. A retired name is E028 that names its fate, and add and init refuse it

Added by the owner's decision on the v1.8 audit's W2 (2026-12-07, "Close both now"). A `specforge.json` that still
named one of the seven got E028 "is enabled in specforge.json but not installed (no specforge.lock entry)" and the help
to install it with the add command, which fails: no registry holds the name (E063 with none configured). A user who
followed the help could not leave the error.

- **One host list.** `specforge_common::retired::RETIRED_EXTENSIONS` (`crates/kernel/common/src/retired.rs`) holds the
  seven in this ADR's order, each with what replaces it and why:

| Bare name | Replaced by | Why (the help's words) | Fate |
|-----------|-------------|------------------------|------|
| software | `@gsd/core` | its requirements are @gsd/core requirements now | D1, D4, D21 |
| governance | `@gsd/core` | an invariant is a @gsd/core requirement now | D20 |
| formal | none | its five kinds were dropped, and no extension holds them | D2 |
| product | `@gsd/core` | a @gsd/core roadmap holds its milestones and phases now | D1 |
| testing | none | the coverage analysis retired with it, and a test runner pack (@rust/test, @javascript/vitest) needs no peer | D5, D20 |
| cargo-test | `@rust/test` | the Rust test runner pack | D10, D20 |
| vitest | `@javascript/vitest` | the vitest test runner pack | D10, D20 |

- **Its layer.** The list lives in the kernel layer because the peer rule (`specforge_common::peers`, E027) reads
  it; every other reader (installed, ops, session/project, the CLI tests) sits above. Its scoped names are built at
  run time (`RetiredExtension::package()`), so X3 (D11) stays 0.
- **The message and its helps.** Every surface says `extension '<package>' was retired in v1.8 (ADR 0394)`. An entry
  of `specforge.json` gets the one edit of that entry (`RetiredExtension::edit(entry)`): `edit specforge.json: remove
  "<entry>" from "extensions" and add "<replacement>" there if it is not there yet, with the peers it requires, which
  check then names (<why>)`, or without a replacement `edit specforge.json: remove "<entry>" from "extensions"
  (<why>)`. The replacement's own required peers are the E027s `check` gives after the edit, each with its install
  remedy (none is retired). A name typed on the command line gets `enable "<replacement>" instead (<why>)` or `nothing
  replaces it (<why>)`. Neither names the add command.
- **The load.** `resolve_named` (`crates/runtime/installed/src/resolve.rs`) answers a retired name after the builtins
  and before the lock, as `LoadProblem::Retired`: a lock entry under it neither loads nor hides the retirement, and an
  unreadable lock does not change the answer. A `.wasm` file entry whose component declares a retired name is refused
  the same way where its declared name is admitted (`FileEntry::admit`, right after the package-name rule): E028
  `extension entry '<entry>' in specforge.json: <message>`, with the edit of that entry. `check`, `doctor`, the MCP
  server's validate and the LSP all load through it.
- **add and init.** `specifier::parse` (`crates/app/ops/src/extension/names/specifier.rs`) refuses a retired package
  E028 with the message and the typed-name help before any lock or registry is read, so `add` and `init
  --extensions` give E028 about the extensions argument, not E063. A local binary (`./x.wasm`, a crate directory)
  whose component declares a retired name, a build from the old tree say, is refused where every install binary is
  read (`Installable::read`, `crates/app/ops/src/extension/candidate.rs`, after the builtin-name rule), with the same
  message and help, and nothing is written: `add` never accepts what the load would refuse. A version written after
  the name is still the retired extension; a near name (another scope, another case, a longer name) is none.
- **update.** `specforge update` (`crates/app/ops/src/extension/update.rs`) answers a selected lock entry under a
  retired name before the registry is opened and before `newer` asks for its versions: the entry is `Failed` with
  E028, the message and the typed-name help, as add gives them, whatever its source. An update whose selected
  registry entries are all retired opens no registry (with none configured it is that E028, not E063), and `update
  <retired name>` gets the same answer. Another entry beside it is still asked and checked, and held back by the
  failure as any failure holds it back; the CLI prints the E028 in text and JSON. No MCP tool runs update.
- **The remedy sweep.** Every other help that renders the add command for a name answers `retired_extension()` first
  where the name can be a retired one: E027's missing peer (`peers::of`, shared by the registry build and the add and
  update gate: the retired message, what to enable instead, or a version of the dependent that does not require it),
  the peer diamond (before any registry is asked for the peer's versions), W166 (settings keyed by a retired name:
  the message, remove its settings, what to enable instead) and the settings command (E028 about the extension
  field, before its "not an enabled extension" refusal). The settings command's `unset` of a setting written under a
  retired name goes through, so W166's "remove its settings" is a command; an emptied object holds no settings and is
  no W166. Only `set`, and an `unset` of a name never written, are refused. The other sites name a builtin, a lock entry or an already parsed specifier, none of
  which can be retired: `the_builtins_hold_every_replacement_and_no_retired_name` keeps the builtins free of retired
  names and every replacement a builtin.
- **The gate's list.** `x3::RETIRED` stays the gate's own, and `the_retired_list_is_the_hosts`
  (`gate/src/x3/tests.rs`) holds it equal to the host list's names, in order, wherever a line puts them, and the
  host's `SCOPE` equal to the scope X3 counts (`x3::NAME_FORM`). The layer rule alone would allow the
  gate to depend on `specforge-common`, but [ADR 0375](0375-ci-caches-are-keyed-once-each-job-has-a-time-budget-and-windows-runs-a-named-subset.md)
  keeps the gate at two dependencies, and the hook's `x3` row compiles nothing of the host.
- **The commits.** 9425decd3, with its end-to-end test `crates/surfaces/cli/tests/retired_extensions.rs`; the local
  binary, the file entry, the settings `unset`, the peers in the edit and the gate's scope 105aa87bf
  (`the_edit_and_the_peers_check_then_names_leave_check_clean` follows the help as written); update 5b1a4323b
  (`a_retired_lock_entry_is_e028_and_no_registry_is_opened_for_it`, on a registry that refuses to open,
  `an_entry_beside_a_retired_one_is_asked_and_the_retired_one_is_not` and
  `update_answers_a_retired_lock_entry_without_a_registry`).

## Rejected

- **Keeping the amended ADRs untouched:** the owner chose one pointer line in each, in the same commit as this ADR.
- **X3 as manifests plus Rust literals only:** it misses `release.yml`, the scripts and the VS Code TypeScript (D11).
- **Excluding the VS Code snippet file from X3:** the teaching phase rewrites it, so it counts until then.
- **A git tag for the old set:** the owner rule forbids tags; the recorded SHA does the same job (D20).
- **Converting `fixtures/old-spec`:** it is a syntax corpus, and conversion would remove the syntax it holds (D3).
- **Deleting `coverage_status` with the pass:** O5 keeps the coverage wire fields, and that field is what they feed
  (D5).
- **Moving `Status` into `session/project`:** `pipeline/emitter` and `pipeline/registry` sit below it (D5).
- **Moving `Verdict`, `Verdict::of` and `Entity` into `specforge-common`:** their only callers, `assess` and the
  retired guests, go, and no shipped builtin marks a kind testable, so a moved proof rule would prove nothing (D5).
- **Keeping `ProjectCoverage` with an always-empty `Verdict`:** it would compute a value with one answer; the standing
  gives the same status with no verdict (D5).
- **Listing ADR 0372 D5 under Amends:** its rule stands; only its enforcement goes (D7).
- **The gate depending on a host crate for the list:** a new edge in gate/Cargo.toml and the root lock, against ADR
  0375's two dependencies, and a host build before every hook run of `x3` (D23).
- **The list in specforge-installed:** the kernel's peer rule could not read it (D23).
- **A lock entry reviving a retired name:** the seven were builtins, never locked, so such an entry can only be a
  squatted name (D23).
- **update refusing the whole run for a retired entry (an error, not a status):** update reports every entry's
  refusal as that entry's status, and the other entries' answers would be lost (D23).
- **Suggesting the replacement through the add command:** the edit is one line of specforge.json, and the add command
  is what the retired name's help must never name (D23).

## Consequences

- Phases 16 to 23 are sized from the census, and each re-runs it at its start to show drift.
- X3 goes from 1,324 pairs in 625 files today to 0 at the milestone head.
- 18,700 Rust lines, 7 blobs (5,114,899 B), 112 pin files and 87 live codes leave at phase 20.
- One Docker re-vendor in the milestone, in phase 22.
- No git tag; the old set's last commit is the SHA D20 records.
- Every later R7 commit that carries out a decision cites ADR 0394 Dn.
