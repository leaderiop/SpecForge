# Entity Model

What you get from this page: how SpecForge represents what you know (things, their links, the rules they obey)
and why none of it is built into the core. If you only remember one thing: **SpecForge's core has no domain.**
Every kind of thing it knows about, a requirement, a phase, an SOP, a campaign, comes from an extension.

## The core knows five keywords

The grammar knows exactly five structural keywords
([`crates/kernel/common/src/structural.rs`](../crates/kernel/common/src/structural.rs)):

| Keyword | What it is |
|---------|------------|
| `spec` | The project's root entity (it names the project; it configures nothing: [spec](entities/spec.md)) |
| `ref` | A link to something outside the graph: `ref gh.issue:42 "..."` ([ref](entities/ref.md)) |
| `use` | An import of another `.spec` file |
| `define` | Reserved; registers nothing (W143) |
| `defaults` | Field values every block of one kind in a file starts with: `defaults requirement { category "Payments" }` |

Two of them, `spec` and `ref`, become graph nodes. Everything else you write, `requirement PAY-01 "..." { ... }`,
`phase 01 "..." { ... }`, is a block whose keyword an **extension** declares. The parser reads any
`keyword id "title" { ... }` block the same way; the loaded extensions decide which keywords are kinds, which fields
each kind has, which fields are links to which other kinds, and which rules apply. A keyword no loaded extension
declares is E024.

So the question "what entity types does SpecForge have?" has no fixed answer. It has the kinds your project's
extensions declare. Change the extensions and the vocabulary changes, with no change to SpecForge itself.

## The builtin kinds

SpecForge ships builtin extensions so a project has a vocabulary on day one: the GSD spec framework (`@gsd/core`), the
code-fact base (`@code/core`) and its Rust and JavaScript packs, and the generic value checkers (`@specforge/checks`).
None of them is part of the core; a project loads only the ones its `specforge.json` lists. The kinds an author writes
number 61, declared by `@gsd/core`. Two more builtins declare kinds a collector writes, never an author:

| Extension | Kinds it declares | For |
|-----------|-------------------|-----|
| `@gsd/core` | `project`, `requirement`, `milestone`, `phase`, `workstream`, `retrospective`, `lesson`, `methodology`, `context`, `decision`, `deferred_idea`, `phase_spec`, `locked_req`, `interview`, `edge`, `spec_prohibition`, `discussion`, `research`, `finding`, `stack_choice`, `pattern`, `pitfall`, `dont_hand_roll`, `open_question`, `source`, `package_audit`, `plan`, `task`, `checkpoint`, `truth`, `artifact`, `key_link`, `prohibition`, `disposition`, `review`, `review_concern`, `revision_conflict`, `user_setup`, `plan_start`, `summary`, `deliverable`, `deviation`, `commit`, `pause`, `handoff`, `blocker`, `quick_batch`, `verification`, `verify_gap`, `override`, `human_item`, `uat_session`, `uat_test`, `uat_gap`, `validation`, `validation_row`, `wave0_item`, `manual_check`, `milestone_audit`, `broken_window`, `refactor_proposal` | The GSD spec framework: project, requirements, roadmap, plans, execution, verification ([catalogue](../gsd/core/README.md)) |
| `@code/core` | `test`, `test_run`, `item`, `package`, `coverage`, `api_item`, `static_finding`, `dependency`, `vulnerability` (collector-written) | Code facts the language packs collect: tests, items, packages, reports |
| `@specforge/checks` | `check_outcome` (collector-written) | The outcome of a value check, when published |

With the two structural node kinds that makes 2 + 61 = 63 entity kinds in a project that loads `@gsd/core`. The
language packs declare no kinds: each collects facts of `@code/core`'s kinds. The
[extension inventory](extension-inventory.md) lists what each builtin declares, and `specforge schema --kind <kind>`
prints any kind a project loads.

A pharma team, a marketing team or a team using another spec framework writes its own extension and gets its own
kinds: `sop`, `batch_record`, `campaign`, `audience`. See the [extension model](extension-model.md).

```bash
specforge init                                         # structural core (spec and ref), plus the code packs of a Cargo or JavaScript project it finds
specforge init --extensions @gsd/core                  # the GSD kinds, with their peer @specforge/checks
specforge add @code/core                               # add a builtin
specforge add ./my-kinds.wasm                          # or your own extension, as a .wasm file
specforge remove @code/core
specforge extensions                                   # what is enabled and loaded
```

## Anatomy of an entity

```spec
milestone v1.0 "Card payments" {
  goal "Take card payments online"
}

phase 01 "Charges" {
  milestone        v1.0
  slug             "charges"
  goal             "A customer can pay by card"
  requirements     [PAY-01, PAY-02]
  success_criteria ["A test card is charged", "A declined card shows an error"]
}

requirement PAY-01 "Charge a card" {
  text     "A customer can pay an order by card"
  category "Payments"
  tier     v1
}
```

`specforge new` wrote each block, with a second requirement `PAY-02` beside `PAY-01` (`new phase --help` lists
the fields), and `specforge check` reads the project with `0 errors` (outside a git repository it adds the info
I204: nothing is judged against history).

- **Keyword** (`phase`): the kind, declared by an extension (`@gsd/core`).
- **Id** (`01`): unique within its scope, whatever the kind (E002, W060): the entity its kind's scope field names, or the project; its path is its scope's path and its name (`v1.0/03/D-01`). 2 to 60 characters (E014),
  made of words of letters, digits and `_`, joined by single `-` or `.` (`PAY-01`, `v1.0`, `01`, `D-01`). An id may not be a structural keyword or any declared kind (E013).
- **Title** (`"Charges"`): required (E076). It is the one label every surface shows. `specforge migrate` writes
  missing titles.
- **Fields**: `name value` lines. The kind's declaration says which names exist (W020 otherwise), each one's type,
  and which are required (E006): a phase without `slug` is refused. `milestone v1.0` scopes the phase, so its path
  is `v1.0/01`; `requirements` links it to the two requirements.
- **Statements**: `verify "..."` lines, a test obligation, on a kind that accepts them. No `@gsd/core` kind does
  (W158): there a test names the requirement it proves, and a runner pack records the run.

### Who writes a field

A field is written by the author unless its extension says otherwise (ADR 0287):

| Writer | Value comes from | Checked by |
|---|---|---|
| author (default) | the `.spec` text | the usual rules |
| `computed` | a compute pass, held beside the graph and never written to a file | E082 when written by hand |
| `harness` | a command's plan, recorded by a line in `specforge-harness` | E083 when no line records it |

Independently, a field may be `immutable` (E084 when its value differs from the git baseline, `HEAD`, or the
merge-base with `check --since <rev>`; unset at the baseline, it may be set once) or `append_only` (E085 when a
list rewrites its baseline's items), and a kind may be `append_only` (E085 when an entity of it is removed).
`specforge harness gc` rewrites the ledger canonically; a rename or a scope move re-keys its lines and records
`<new> moved:<old>`, so a moved value stays recorded and its history follows it. A move back drops the record it
would carry onto its own name.

### Field types

Extensions declare each field with one of thirteen types (`specforge_protocol_types::FieldType`):

| Type | Value | Checked |
|------|-------|---------|
| `string` | quoted text, or `"""` text over several lines | |
| `integer` | a whole number | E061 outside its bounds |
| `number` | `0.75`, `1.5e3`: an exact decimal | E061 outside its bounds or beyond 15 significant digits |
| `bool` | `true` / `false` | |
| `date` | one calendar day, `2026-06-30`, written bare | |
| `enum` | one of the values the field lists | E061 otherwise |
| `enum_list` | `[low, high]`, words the field lists | E061 for another word or a repeat |
| `identifier` | one bare word from an open set | |
| `string_list` | `["a", "b"]` | |
| `reference` | one entity id | must resolve (E003), to the right kind (E022) |
| `reference_list` | `[id, id]` | each must resolve (E003), to the right kind (E022) |
| `block` | a nested `{ ... }` block; with declared members, each is read by its own type | read by the extension's passes; E061 and E006 per member |
| `block_list` | `[ { a 1 } { a 2 } ]`, a list of blocks with the same declared members | E061 and E006 per member of each item |

A reference may name any of several kinds (`target_kinds`), and an integer or a number may be bounded (`minimum`, `maximum`).
A field can also declare an `edge` (its references become typed graph edges), `required`, `checks` (the checks each
value passes, such as `@specforge/checks:file`: each value is a path that must exist under the root it names),
`normative` (it states what the entity promises; the review document quotes it
whole) and `headline` (it is the entity's one-line statement). The core knows none of
these fields by name: it reads the flags. A field may also declare `checks`, the checks its values pass (ADR 0336). The
value stays plain, a URL a string; the extension's checker reads it, and may ask the host to look at the world for it.
`specforge.json` `checks` attaches more to a declared field. `inspect`, the hover and `export --with-checks` show each
value's outcome; a value whose check could not run is not judged, and nothing goes red for it. `specforge model` renders the declared vocabulary of a project
([model docs](model/README.md)); the [quick reference](quick-reference.md) lists every builtin field and relation.

### A relation is written on one side

Each relation has an owning field: a phase lists the requirements it delivers (`requirements`); the requirement does
not list its phase. The other side is derived: `specforge trace` and the queries walk it. Writing the other side's
name is E079, which names the owning field to use instead: `phase 01` in `PAY-01` is

```text
[E079] Error: field 'phase' on requirement 'PAY-01' is the other side of phase.requirements: a relation is written on its owning side only
   │ Help: remove 'phase' here and write 'requirements [PAY-01]' on each phase it lists
```

### References across extensions

A reference field may point at a kind another extension declares: `@gsd/core`'s `requirement.satisfied_by` lists
`@code/core` `item`s, the code a requirement's commits changed. `@code/core` is an optional peer: a project that does
not load it still checks, and a reference to `item` is I004 advice (the kind is missing), not an error. With
`satisfied_by` written in `PAY-01` of the project above, `specforge check` says

```text
[I004] Advice: reference 'rust:payments::charge' in field 'satisfied_by' of 'PAY-01' targets kind 'item', which no enabled extension provides
   │ Help: enable the extension that declares 'item' with `specforge add @code/core`, or drop the field
```

Load it and the reference is checked like any other: after `specforge add @code/core` the same line is `code/W102`
until a collect has written the `rust` `item` facts. This field is `computed` (its pass fills it from the collected
commits), so the check also reports E082 for the line: delete it and let the pass write the value.

## Edge types

The builtin extensions declare these edge types. Each is written by the field the [quick reference](quick-reference.md)
names.

### @gsd/core Edges (117)

Some of them, each written by the field it names:

| Edge Type | From | To | Written by |
|-----------|------|----|------------|
| `PhaseMilestone` | phase | milestone | `phase.milestone` |
| `PhaseDependsOn` | phase | phase | `phase.depends_on` |
| `PhaseRequirements` | phase | requirement | `phase.requirements` |
| `DecisionPhase` | decision | phase | `decision.phase` |
| `ResearchPhase` | research | phase | `research.phase` |
| `PlanPhase` | plan | phase | `plan.phase` |
| `PlanDependsOn` | plan | plan | `plan.depends_on` |
| `PlanRequirements` | plan | requirement | `plan.requirements` |
| `TaskPlan` | task | plan | `task.plan` |
| `SummaryPlan` | summary | plan | `summary.plan` |
| `CommitTask` | commit | task | `commit.task` |
| `VerificationPhase` | verification | phase | `verification.phase` |
| `BlockerPhase` | blocker | phase | `blocker.phase` |
| `MilestoneAuditMilestone` | milestone_audit | milestone | `milestone_audit.milestone` |
| `RequirementSatisfiedBy` | requirement | item | `requirement.satisfied_by` |

The [quick reference](quick-reference.md) lists every one, generated from the declarations.

### @code/core Edges (11)

| Edge Type | From | To | Semantics |
|-----------|------|----|-----------|
| `run_of` | test_run | test | A run of a test |
| `names` | any | any | An entity a test or an item says it proves or implements |
| `in_package` | item | package | The package an item is defined in |
| `uses_package` | package | package | A project package a package depends on |
| `runs_as` | item | test | The test a function runs as |
| `covers` | coverage | item | The item a coverage fact reports on |
| `api_of` | api_item | item | The item an API snapshot's entry is the API of |
| `found_in` | static_finding | item | The item a static finding lies in |
| `found_in_package` | static_finding | package | The package a static finding lies in, when no item holds it |
| `dependency_of` | dependency | package | The project package a dependency is a component of the BOM of |
| `affects` | vulnerability | package | The project package a vulnerability affects |

## Validation

Each rule belongs to the extension that declares it and runs only when that extension is loaded; core adds the
structural checks every kind gets (references resolve, ids are unique, required fields are present, values have
their declared types, blocks have titles). Every code, its meaning and its owner (`core` or the emitting
extension) is in [diagnostics.md](diagnostics.md), generated from the `specforge explain` catalog. A
third-party extension's code is its namespace and a code it lists in its own `codes` catalog
(`example.marketing/E903`); `specforge explain example.marketing/E903` answers it in a project that loads the
extension.

## What belongs in the graph

Put something in the graph when it has links worth checking: when other things depend on it, point at it, or
must agree with it. Long narratives with no links (a pitch, a research note) gain nothing from being entities.
Some views are never written by hand: `specforge trace`, `specforge export` and `specforge model` derive them from
the graph.

## Design principles

1. **No domain in the core.** All vocabulary comes from extensions. If a new domain needed a compiler change, the
   design would have failed.
2. **Every kind earns its place.** Each answers a question no other kind answers.
3. **References are checked.** Ids are typed and resolved on every compile; a reference to a kind whose extension
   is not loaded is advice (I004), not a failure.
4. **One source for each relation.** It is written on its owning side; the other side is derived.
5. **Start small.** Begin with the structural core or one extension; add extensions as the project grows.
