# X3 is a gate row, and a copy of the tree with one planted old name proves it can fail

**Status:** accepted (2026-12-07, round R7 (v1.8), Phase 23). **Carries out**
[ADR 0394](0394-the-starter-set-retires-and-every-project-that-loads-it-has-one-fate.md) D11. **Mirrors**
[ADR 0393](0393-x2-is-a-floor-every-real-test-reaches-and-only-tests-count.md) D8 (the X2 negative control). No
protocol or SDK change comes with this decision, and no blob input moves.

## Context

ADR 0394 D11 defined X3, the (file, extension) pairs over tracked text files that still name one of the seven retired
extensions (`software`, `governance`, `formal`, `product`, `testing`, `cargo-test`, `vitest`), gave the census command
and left the check, its negative control and the paths of both to phase 23. The census read 1,324 pairs in 625 files at
231d88863, the milestone's start: the name form `@specforge/<name>` gave 1,294 pairs in 608 files and the path form
`extensions/<name>` added 30 pairs in 17 files. Phases 15 to 22 brought the count to 0 by hand; without a row, nothing
stops a later commit from naming one of the seven again. This ADR records how the gate counts X3 at every run and how
it proves the count can fail.

## D1. `x3` is a gate row that runs at every commit

`x3` is an entry of `CHECKS` (`gate/src/checks.rs`) right after `root-layout`, the other row that reads the whole
tracked tree: `Reach::Hook`, `Trigger::Always`, `compiles: false`, no `after`. Its run function is `steps::x3`
(`gate/src/steps.rs`), which reads `tracked_paths` (`git ls-files -z`) and the working tree, as `doc-links` does, and
writes `<target>/gate/x3.log`. Every place that lists the rows names it: the pinned list snapshot
(`gate/src/checks/snapshots/gate__checks__tests__the_list_is_pinned.snap`), the `specs` shard's `checks:` line of
`.github/workflows/ci.yml` and its `sharded` guard, which fails on a row no shard runs. `cargo gate full` has 24 rows
(25 entries; `builtins-verify` stays bootstrap-only).

The reason: a count the gate reads at every commit cannot regress unnoticed, and it costs no build.

## D2. The matcher is Rust over the tracked list and judges each occurrence on its own

`x3::hits_in` (`gate/src/x3.rs`) applies D11's byte rule: `@specforge/` or `extensions/`, one of `x3::RETIRED`, then
a byte outside `[A-Za-z0-9_-]` or the line's end. A `\r` ends a name, so a CRLF file counts. Each occurrence is judged
on its own: two adjacent names are two occurrences, where the census command's `git grep -o` consumes the delimiter
after the first and can only find fewer. A file holding a NUL in its first 8,000 bytes (`x3::BINARY_PROBE`) is binary
and never counts, what `git grep -I` does; `.gitattributes` sets no binary attribute. A pair is (file, extension):
both forms of one extension in one file are one pair, two extensions are two pairs (`Count::pairs`). The matcher is one
pass over the file's bytes with a `\n` counting lines; no form or name holds a `\n`, so the reading is the per-line
rule's. No dependency is added (the gate has no regex crate).

Each rule has a literal test in `gate/src/x3/tests.rs`: `each_form_of_a_retired_name_is_a_hit`,
`a_surviving_or_longer_name_is_no_hit` (`@specforge/checks`, `@specforge/software-x`, `extensions/testing_x`),
`a_name_at_the_line_end_or_before_a_carriage_return_is_a_hit`, `each_occurrence_is_judged_on_its_own`,
`two_extensions_are_two_pairs_and_both_forms_of_one_are_one`, `a_nul_in_the_first_8000_bytes_skips_the_file` and
`the_retired_list_is_the_seven_of_adr_0394`.

The reason: a plain copy of the tree is enough for the control (D5), and every rule is pinned by a test of the gate's
own code.

## D3. The exclusions are one named list, each entry with its reason

`x3::EXCLUDED` holds eight entries in the gate's `Pattern` syntax, each with its reason: `docs/adr/**`,
`docs/research/**`, `spec/research/**`, `fixtures/old-spec/**`, `**/CHANGELOG*` and `evaluation/gsd-ab/**` (D11's six),
plus the check's own two files by path, `gate/src/x3.rs` and `gate/src/x3/tests.rs`, which D11 asked phase 23 to name.
D11's "negative-control fixture" names nothing: the control plants at run time (D5), so no tracked fixture exists.

`**/CHANGELOG*` is read as the prose of D11 says, "CHANGELOG files": a changelog in any directory, the root's included.
D11's pathspec `:(exclude)**/CHANGELOG*` would miss a root `CHANGELOG.md`; 0 are tracked today, so the readings agree
on the tree.

The log prints each entry with the number of files holding a hit it removes (at 02a527746: `docs/adr/**` 46,
`spec/research/**` 31, `fixtures/old-spec/**` 84, `gate/src/x3/tests.rs` 1, the others 0), so nothing hides behind an
entry. `the_exclusion_list_is_pinned` pins the list, and `each_exclusion_removes_its_paths_and_no_near_path` proves
each entry removes its paths and no near one (`docs/adrx/`, `fixtures/old-spec.md`). A new entry is a reviewed edit of
that list and of this ADR, never a fix.

## D4. The output names each file, line and extension

`x3::lines` writes the log: first `X3 = n (f files; name form p pairs, path form adds q)`, the census's line, then
one `file:line extension` line per hit, then the exclusion lines. At X3 > 0, `x3::verdict` fails naming the first 10
pairs (`x3::PAIRS_NAMED`) as `file (extension)` and "and k more (the log lists all)", as `x2::floor` does.
`the_log_names_the_count_each_hit_and_what_each_exclusion_removes` and `the_verdict_names_ten_pairs_and_how_many_more`
pin both shapes.

## D5. A copy of the tree with one planted old name must fail the same count

Before counting the tree, `steps::x3_control` copies the tracked files with `checked_tree::copy_tracked` into
`<target>/gate/x3-control` and appends a line to the copy's `README.md` (`x3::CONTROL_FILE`, tracked and outside every
exclusion). `x3::plants` builds three plants at run time from `x3::RETIRED`, so no tracked file holds them: the name
form alone, the path form alone, and both forms on one line. Each runs on a fresh copy of the file and must read X3 = 1
with an error naming `README.md (software)` (`x3::control_verdict`); the log then gets `negative control passed: <form>`,
and a failure is the row's error. One plant alone would pass a matcher that ignores a form.

The control runs at every run of the row, the pre-commit hook's included, before the real count. Unlike X2's (ADR 0393
D8) it needs no built binary, so it carries no `#[ignore]`. Measured at 02a527746: the copy is 6,429 files and about
85 MB, and a warm `cargo gate full --only x3` takes 5 to 6 s (7.4 s wall); the first per-line matcher took 20 s.

## D6. The near misses outside both forms

Two examples of `CommittedBlob::key` named a retired blob without either form: `CONTEXT.md` and
`crates/runtime/component/src/committed.rs` now name `specforge_checks`, a builtin that ships (c4afa00d2). The infer
workflow's step 2 listed retired kinds in fixed text; it now lists the kinds the served project installs, rendered from
the payload's `installed_kinds` (`crates/surfaces/mcp/src/prompts/infer.rs`, 9b9fecb4c), so it cannot go stale again.
The bare runner id `cargo-test` in test data stays: a runner id names no extension, and those tests cover the report
merge ADR 0394 D8 retires in a later round. D11 keeps its two forms; no third form is added.

## D7. X3 is 0 at the head, and the migrated projects check clean

X3 reached 0 with no fix commit in phase 23: the row's first reading, on the tree committed as 02a527746, was
`X3 = 0 (0 files; name form 0 pairs, path form adds 0)`, against the census's 1,324 pairs in 625 files at 231d88863.
D11's census command, with the check's own two files excluded, gives the same empty pair set.

The projects ADR 0394's "every migrated project" names are the six of the `specs` row (`gate/src/repo.rs` `PROJECTS`:
`.`, `integrations/rust`, `examples/todo-app`, `examples/shop`, `examples/roadmap`, `examples/marketing`), which hold
the converted and hand-authored rows and the self-spec, plus the VS Code sample, checked clean on a temporary copy by
`examples::the_vscode_sample_checks_clean`. The re-based CLI fixtures hold errors by design and are judged by their own
tests.

## Consequences

- Every commit copies the tracked tree once (about 85 MB) in the hook; the row's time is 5 to 6 s warm.
- X3 cannot regress unnoticed: a commit naming one of the seven in either form, outside the list, fails its hook.
- A new exclusion amends `x3::EXCLUDED`, its pinned test and this ADR in one commit.

## Rejected

- **A `git grep` shell-out in the row:** a second matcher outside the gate's tested code, and the control copy would
  need a repository of its own, since `copy_tracked` copies no repository metadata.
- **A tracked control fixture:** it would itself be an old name in the tree, and need an exclusion of its own.
- **The control only at `full`:** the hook would trust a count nothing proved could fail.
