# X3 is a gate row, and the tree with one planted old name proves it can fail

**Status:** accepted (2026-12-07, round R7 (v1.8), Phase 23). **Carries out**
[ADR 0394](0394-the-starter-set-retires-and-every-project-that-loads-it-has-one-fate.md) D11. **Mirrors**
[ADR 0393](0393-x2-is-a-floor-every-real-test-reaches-and-only-tests-count.md) D8 (the X2 negative control). No
protocol or SDK change comes with D1 to D7, and no blob input moves for them. **Amended** 2026-12-07 after the phase
review, by the owner's decisions on its ten findings: the row counts the real tree before its control, the control
plants in memory instead of on a copy, the hook reads the staged blobs, a symlink is its link text, the CHANGELOG
entry follows D11's pathspec into directories, and the exclusion of the check's own source is dropped (D1, D3, D5).
**Amended** 2026-12-07 by the owner's decision on review IN-03: D8 adds the kind attribute `never_inferred` to protocol
2.3.0 and the SDK, carried by the milestone's fifth re-vendor
([ADR 0396](0396-gsd-core-1-24-0-is-re-ported-and-re-vendored.md) D5, ab00740b9). **Amended** 2026-12-07 by the
owner's decision on the v1.8 audit's W1 ("Close both now"): D9 puts every infer surface on one predicate.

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
(`gate/src/steps.rs`), which hands `x3::judge` the tracked list and a read closure, and writes
`<target>/gate/x3.log`. Every place that lists the rows names it: the pinned list snapshot
(`gate/src/checks/snapshots/gate__checks__tests__the_list_is_pinned.snap`), the `specs` shard's `checks:` line of
`.github/workflows/ci.yml` and its `sharded` guard, which fails on a row no shard runs. `cargo gate full` has 24 rows
(25 entries; `builtins-verify` stays bootstrap-only).

What the row reads depends on its reach. At hook reach it judges what the commit holds: `steps::staged_blobs` lists
the index with `git ls-files -s -z` (the index git names, a hook's `GIT_INDEX_FILE` included) and reads every stage-0
blob with one `git cat-file --batch`; a gitlink holds no blob of this repository and is left out. An unstaged hit in a
file the commit does not touch no longer blocks the commit, and a staged hit edited away in the working tree no longer
passes it. `quick`, `full` and `ci` read the checkout (`git ls-files -z` and `steps::checkout_bytes`), as `doc-links`
does. Either way a tracked symlink is its link text, never followed, as `git grep` reads it: in the index its blob is
the link text already, and in the checkout `checkout_bytes` returns `read_link`'s bytes for a link, a regular file's
contents, and nothing for anything else. A link out of the tree is never opened, and a link to `/dev/zero` or a FIFO
cannot hang the hook.

The reason: a count the gate reads at every commit cannot regress unnoticed, and it costs no build; a hook that judges
the working tree would judge a commit nobody is making.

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

The reason: the control needs only a read closure over the same count (D5), and every rule is pinned by a test of
the gate's own code.

## D3. The exclusions are one named list, each entry with its reason

`x3::EXCLUDED` holds seven entries in the gate's `Pattern` syntax, each with its reason: `docs/adr/**`,
`docs/research/**`, `spec/research/**`, `fixtures/old-spec/**`, `**/CHANGELOG*/**` and `evaluation/gsd-ab/**` (D11's
six), plus the check's literal tests by path, `gate/src/x3/tests.rs`, which name the seven. D11's "negative-control
fixture" names nothing: the control plants in memory (D5), so no tracked fixture exists.

The check's own source, `gate/src/x3.rs`, is not excluded. It keeps the forms (`NAME_FORM`, `PATH_FORM`) apart from
the names (`RETIRED`) and joins them only at run time, so it spells no old name; its exclusion removed 0 files and
would only have hidden a later real hit there. D11's intent, that the check's own spelling does not count, holds by
construction, and the row proves it at every run.

`**/CHANGELOG*/**` excludes a path any segment of which starts with `CHANGELOG`: a changelog file in any directory, the
root's included, and every file under a `CHANGELOG*` directory such as `a/CHANGELOG.d/x.md`. That is D11's pathspec
`:(exclude)**/CHANGELOG*`, whose `*` has no glob magic and so spans `/`, plus its prose, "CHANGELOG files", for the root
`CHANGELOG.md` the pathspec would miss. 0 such files are tracked today.

The log prints each entry with the number of files holding a hit it removes (at 810d1ae8a: `docs/adr/**` 46,
`spec/research/**` 31, `fixtures/old-spec/**` 84, `gate/src/x3/tests.rs` 1, the others 0), so nothing hides behind an
entry. `the_exclusion_list_is_pinned` pins the list, and `each_exclusion_removes_its_paths_and_no_near_path` proves
each entry removes its paths (`a/CHANGELOG.d/x.md` included) and no near one: `docs/adrx/`, `docs/researchx/`,
`spec/researchx/`, `fixtures/old-spec.md`, `xCHANGELOG.md`, `a/xCHANGELOG.md`, `evaluation/gsd-abx/`,
`gate/src/x3/tests.rsx`, `gate/src/x3/other.rs` and `gate/src/x3.rs` all still count. A new entry is a reviewed edit
of that list and of this ADR, never a fix.

## D4. The output names each file, line and extension

`x3::judge` counts the real tree first, and `x3::lines` opens the log: `X3 = n (f files; name form p pairs, path form
adds q)`, the census's line, then one `file:line extension` line per hit, then the exclusion lines; the control's lines
follow (D5). At X3 > 0, `x3::verdict` fails naming the first 10 pairs (`x3::PAIRS_NAMED`) as `file (extension)` and
"and k more (the log lists all)", as `x2::floor` does, and that error comes first, before any control failure, so a
real regression reads as one. `the_log_names_the_count_each_hit_and_what_each_exclusion_removes`,
`the_verdict_names_ten_pairs_and_how_many_more` and
`a_real_hit_is_reported_first_and_the_control_still_passes_each_plant` pin the shapes.

## D5. The tree with one planted old name must read exactly one pair more

After the real count, `x3::control` runs the same `x3::count` over the same tracked list plus one path,
`x3::CONTROL_FILE` (`x3-negative-control.md`, outside every exclusion), whose bytes the read closure serves from
memory: one plant's line. Every tracked path reads as in the real count. `x3::plants` builds three plants at run time
from `x3::RETIRED`, so no tracked file holds them: the name form alone, the path form alone, and both forms on one
line. For each, the planted count must hold exactly the real count's pairs plus (`x3-negative-control.md`,
`software`) (`x3::control_verdict`); the log then gets `negative control passed: <form>`, and a failure, naming the
pairs missing from or added to that set, joins the row's error. One plant alone would pass a matcher that ignores a
form (`a_count_that_misses_a_form_fails_that_plant`). Because the control compares against the real pairs, it holds
on a tree with real hits too, so a regression is reported as itself while the control still runs.

Nothing is written. The planted file exists only in the closure, so there is no shared copy under `<target>/gate` to
race between two gate runs, no 85 MB written per commit, and no state of a tracked file (deleted, read-only, binary)
can break the control. A tracked `x3-negative-control.md` is the one case the control refuses, with an error naming
it, since the plant would hide that file's bytes (`a_tracked_control_file_is_a_clear_error`).

The control runs at every run of the row, the pre-commit hook's included. Unlike X2's (ADR 0393 D8) it needs no built
binary, so it carries no `#[ignore]`. The run function's tests drive `steps::x3` on a temporary repository:
`the_row_reports_a_real_hit_by_file_and_line_and_writes_nothing_but_its_log` (the target dir is never made),
`at_hook_reach_the_row_reads_the_staged_bytes_and_elsewhere_the_checkout` (a staged-against-working difference both
ways) and `a_symlink_is_read_as_its_link_text_and_never_followed` (a link naming `extensions/software` counts by its
text; links to `/dev/zero` and out of the tree are not read). Measured warm on this machine, two runs each: before
these amendments, at ce66bf748, `cargo gate full --only x3` took 5.3 and 5.9 s wall and `cargo gate hook --only x3`
6.5 and 5.7 s; after, at 810d1ae8a, 4.3 and 4.1 s, and 3.8 and 3.9 s.

## D6. The near misses outside both forms

Two examples of `CommittedBlob::key` named a retired blob without either form: `CONTEXT.md` and
`crates/runtime/component/src/committed.rs` now name `specforge_checks`, a builtin that ships (c4afa00d2). The infer
workflow's step 2 listed retired kinds in fixed text; it now lists the kinds the served project installs that an agent
may create, rendered from the payload's `installed_kinds` less each kind only a person writes (ADR 0289), and with none
it says to add an extension (`crates/surfaces/mcp/src/prompts/infer.rs`, 9b9fecb4c, 1890727c2), so it cannot go stale
again. Since D8 it lists only the kinds an agent infers from the codebase (97ab67c36).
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

## D8. A kind says whether an agent infers its entities, and @gsd/core marks its workflow records

Amended by the owner's decision on review IN-03 (2026-12-07, "Add the attribute now"). Step 2 of the infer workflow
(D6) still listed every kind an agent may write, so in a project that loads `@gsd/core` it sent an agent to identify
commits, pauses, handoffs and UAT sessions in source code; a writer could not tell them apart (1890727c2), since a
record an agent writes through a command is not human-only. The declaration now says so:

- **The protocol.** `EntityKindDescriptor::never_inferred` (`crates/leaf/protocol-types/src/lib.rs`): an agent never
  identifies entities of the kind by inference from a codebase. It is `false` and left off the wire unless set, an item
  of protocol 2.3.0 (`version.rs`) with no bump, as an addition to the current minor is; a pre-2.3 or unmarked kind
  reads `false`.
- **The SDK.** `KindBuilder::never_inferred()` sets it. `KindBuilder` moved whole to its own module
  (`crates/runtime/extension-sdk/src/builders/kind.rs`), since `builders.rs` stood at the 800-line cap of the
  `file-size` row; its API did not change. gsd kit's `Kind::never_inferred()` passes it through `declare`.
- **The criterion.** A kind is a workflow record when each entity records an act of the work (an event, a session, a
  run, a round) or what that act met or found. Its subject is the work's history, so no source file holds it and an
  agent never identifies one by inference from a codebase. A kind that states something about the project, its product
  or its intended work stays inferable.
- **The 27 records** `@gsd/core` marks (`gsd/core/src/kinds/`), pinned by `the_workflow_records_are_never_inferred`
  (`gsd/core/tests/declaration.rs`):

| Kind | File | Why it is a record |
|------|------|--------------------|
| `plan_start` | execute.rs | when `start_plan` opened a plan: an event, recorded once |
| `summary` | execute.rs | what a plan's execution did when it ended |
| `deliverable` | execute.rs | a summary's coverage item: part of that run's record |
| `deviation` | execute.rs | an issue met while executing, an append-only log row |
| `pause` | execute.rs | the record `/gsd-pause-work` writes for a handoff |
| `handoff` | execute.rs | what the next session needs (`.continue-here.md`): a session note |
| `blocker` | execute.rs | a blocker met while working (STATE.md Blockers): the work's state, not the code's |
| `quick_batch` | execute.rs | a batch of quick tasks run together: a run |
| `commit` | commit.rs | a git commit recorded from the repository's history by the collector |
| `review` | review.rs | a cross-AI review round of a phase's plans |
| `review_concern` | review.rs | a concern a review round raised (append-only) |
| `revision_conflict` | review.rs | a conflict a plan revision reported |
| `disposition` | plan.rs | a review finding and what the plan did about it (an append-only ledger row) |
| `interview` | spec.rs | one round of a phase spec's interview (append-only) |
| `discussion` | discuss.rs | a phase's discussion log: the options weighed in a session |
| `verification` | verify.rs | what a phase's verifier run found |
| `verify_gap` | verify.rs | a truth that verifier run found failed or partial |
| `override` | verify.rs | a person's acceptance of a verifier result (also human-only) |
| `human_item` | verify.rs | a check the verifier run listed for a person |
| `uat_session` | uat.rs | a user acceptance session |
| `uat_test` | uat.rs | one check in that session, with the person's result |
| `uat_gap` | uat.rs | what a UAT test found wrong |
| `milestone_audit` | audit.rs | what an audit of a milestone found |
| `retrospective` | learning.rs | a look back at a finished milestone |
| `lesson` | learning.rs | a lesson learned from the work |
| `refactor_proposal` | windows.rs | the refactor trigger's proposal; its scores are harness values only that command writes |
| `package_audit` | research.rs | the outcome of a researcher's legitimacy audit; its verdict is never written by hand |

- **The 34 left inferable**, statements about the project, its product or its intended work: `project`, `requirement`,
  `milestone`, `phase`, `workstream`, `methodology`, `context`, `decision`, `deferred_idea`, `phase_spec`, `locked_req`,
  `edge`, `spec_prohibition`, `research`, `finding`, `stack_choice`, `pattern`, `pitfall`, `dont_hand_roll`,
  `open_question`, `source`, `plan`, `task`, `checkpoint`, `truth`, `artifact`, `key_link`, `prohibition`, `user_setup`,
  `validation`, `validation_row`, `wave0_item`, `manual_check`, `broken_window`.
- **The host's rule.** `KindRegistryEntry::not_inferred` (`crates/pipeline/registry/src/registries/kind.rs`) is `None`:
  the kind declares no `never_inferred` and is not human-only (ADR 0289: an agent's create is refused), nor, since D9's
  amendment, collector-written. Step 2 keeps a kind
  only when it holds, and a keyword the registry does not know stays listed (`crates/surfaces/mcp/src/prompts/infer.rs`,
  97ab67c36). Its texts: "Identify entities of the installed kinds an agent infers from the codebase (...) using their entity
  kind guides", and with none, "Identify entities: no installed kind is one an agent infers from the codebase; add an
  extension that declares one to specforge.json, then ask for this workflow again". In the golden project
  (`@specforge/checks` and `@gsd/core`) step 2 names these 34 kinds, where it named 60
  (`the_infer_workflow_leaves_out_the_workflow_records`, `the_workflow_names_the_kinds_an_agent_infers`).
- **The blobs.** The attribute and the 27 marks reached the committed blobs through the milestone's fifth re-vendor,
  ab00740b9 ([ADR 0396](0396-gsd-core-1-24-0-is-re-ported-and-re-vendored.md) D5), in the commit that changed them.
- **What stays.** The payload's `installed_kinds`, LSP completion and `specforge schema` still name every installed
  kind. The infer overview, file, kind and plan scopes and `specforge infer-guide` follow D9.

## D9. Every infer surface reads one predicate, and names what it leaves out

Amended by the owner's decision on the v1.8 audit's W1 (2026-12-07, "Close both now"). D8 put step 2 of the infer
workflow on the attribute, and the other infer surfaces still listed every kind: in a `@gsd/core` project
`specforge infer-guide` and the MCP overview gave 61 guides, the 27 workflow records among them, while step 2 named
34, so an agent that followed the guide was told to infer commits and pauses from source code. Every surface that
tells an agent which kinds to identify now asks one predicate, read once into the guide:

- **The predicate.** `KindRegistryEntry::not_inferred()` (`crates/pipeline/registry/src/registries/kind.rs`) answers
  `None` when an agent infers the kind, `Some(NotInferred::Declared)` when it declares `never_inferred` (D8), else
  `Some(NotInferred::HumanOnly)` when only a person writes it ([ADR 0289](0289-an-extension-writes-through-an-edit-plan-the-host-applies.md)),
  else `Some(NotInferred::Collected)` when a collector writes its facts (`writer: collector`, never typed in a spec
  file: E115). The declaration is asked first, then the writer, so `override`, both declared and human-only, is
  `Declared`. No surface keeps a second list or a second test.
- **A collector's kind (amended 2026-12-08, the phase review's first warning).** The guide first left a collected kind
  out with a filter of its own, so the overview named it nowhere and its kind scope told an agent to infer facts a
  spec file may never hold. `Collected` is the predicate's third reason; the guide marks every registered kind and
  drops none.
- **The guide.** `KindGuide::not_inferred` (`crates/app/ops/src/read/infer/guide.rs`) holds the reason, and
  `KindGuide::why_not_inferred()` says it in words: "records of the work, written by their extension's commands"
  (`Declared`), "only a person writes them" (`HumanOnly`) or "facts a collector writes with `specforge collect`, never
  a spec file" (`Collected`). The overview's document (`GuideDocument`) keeps in `kinds` the guides of the kinds an agent infers and
  lists the others, right after it, in `not_inferred` as `{kind, extension, why}` in guide order, left out when empty.
  The kind document (`KindGuideDocument`) carries `not_inferred`, the why, right after `kind`, left out for an inferred
  kind. `InferenceGuide::kinds` keeps every kind.
- **The CLI.** `specforge infer-guide` prints the inferred kinds' guides, then one line per reason, `Not inferred from
  a codebase (<why>): k1, k2, ...`, before `Spec directory:`. The kind view of a kind no agent infers opens with
  `Agents do not infer '<kind>' entities from a codebase: <why>.` and still shows its guide, so its entities can be
  read. The JSON is the document.
- **The MCP prompt.** The overview's instruction adds that the kinds under `not_inferred` are not inferred from a
  codebase and none of their entities are created from code. The kind scope of such a kind opens with the same
  statement and asks for no inference; an inferred kind keeps its instruction. The file scope lists only the kinds an
  agent infers; step 2 reads the guide's mark instead of asking the registry itself.
- **The plan.** The inference plan's kind priorities hold only the kinds an agent infers.
- **The pin.** `the_guide_and_the_workflow_name_the_same_kinds` (`crates/surfaces/cli/tests/infer_kinds.rs`): on a
  project enabling `@gsd/core`, the CLI guide's `kinds`, step 2, the prompt's overview and file scope name the same
  34 kinds in the same order and the plan the same set, `requirement` among them, and the CLI's and the overview's
  `not_inferred` name the same 27 records. `the_guide_of_a_collected_kind_says_agents_do_not_infer_it` pins
  `@code/core`'s `coverage` on the CLI overview, the CLI kind view and the prompt's kind scope;
  `not_inferred_reads_the_declaration_then_the_writer` pins the order. The goldens 24, 25_infer_kind_commit (new), 29,
  30, 32 and 33 and the CLI's `infer_guide_fx1_human` show the split; golden 24 and `infer_guide_fx1_human` also name
  the collected kinds of their projects (`check_outcome` in golden 24); golden 34 did not move.
- **What stays.** `InferenceGuide::kinds` names every kind, and so do `specforge schema` and the registry snapshot
  digest: they describe the schema, not what an agent infers. The LSP's keyword completion and the workflow payload's
  `installed_kinds` name every kind a spec file writes: each leaves a `Collected` kind out itself, as it did when the
  guide dropped it (`a_collected_kind_keyword_is_documented_by_no_guide`, `the_workflow_names_the_kinds_an_agent_infers`).
  Refusing to create an entity of a kind no agent infers is not part of D9: the workflow commands write those entities
  through the same create path.
- **The commits.** f6023a45e; the collector's reason 2b0913349.

## Consequences

- The hook reads every staged blob once into memory and counts the tree four times there (the real count and three
  plants); nothing is written, and the row's time is about 4 s warm.
- X3 cannot regress unnoticed: a commit naming one of the seven in either form, outside the list, fails its hook.
- A new exclusion amends `x3::EXCLUDED`, its pinned test and this ADR in one commit.
- A guest that adds a record kind declares it `never_inferred`, and step 2 cannot list it; a pre-2.3 or unmarked kind
  reads `false` and stays listed (D8).
- A surface that lists kinds for an agent reads `KindGuide::not_inferred`, so a kind marked once is left out, and
  named with why, on every one of them (D9).

## Rejected

- **A `git grep` shell-out in the row:** a second matcher outside the gate's tested code, and the control copy would
  need a repository of its own, since `copy_tracked` copies no repository metadata.
- **A tracked control fixture:** it would itself be an old name in the tree, and need an exclusion of its own.
- **A copy of the tree on disk for the control** (this ADR's first reading, from dogfood's pattern): 85 MB written per
  commit into one shared, unlocked directory, which two concurrent gate runs could race, and a control that a deleted,
  read-only or binary README.md broke; it ran before the real count and demanded X3 = 1, so a real hit read as a
  broken control.
- **Reading the working tree in the hook:** an unstaged hit would block an unrelated commit and a staged hit edited
  away would pass; the hook would judge a tree nobody commits.
- **Following symlinks:** a link to a device would hang the hook, and a link out of the tree would count bytes git
  does not track.
- **The control only at `full`:** the hook would trust a count nothing proved could fail.
- **A host list of gsd kind names for step 2:** it names an extension's kinds in the host, and goes stale when a guest
  changes (D8).
- **The writer alone** (1890727c2): a record an agent writes through a command is not human-only, so the writer cannot
  tell it apart from a kind an agent infers (D8).
- **A kind category enum:** one bool answers the one question the host asks; an enum would carry values no reader
  reads (D8).
- **A list of the kinds a surface hides:** a second source of the answer, which a guest cannot change (D9).
- **The guide's own filter of collected kinds** (its first reading, f6023a45e): a second test beside the predicate,
  which left the overview silent and the kind scope wrong for a collector's kind (D9).
- **A filter written in each surface:** one predicate per surface drifts, as step 2 and the guide did (the audit's
  W1) (D9).
- **Dropping the other kinds with no word:** an agent that asks for one would see nothing explain the gap (D9).
