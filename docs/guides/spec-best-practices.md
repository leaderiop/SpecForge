# SpecForge Best Practices

Prescriptive guidance for writing high-value `.spec` files, plus the named anti-patterns to
avoid. This assumes you've worked through the
**[zero-to-hero tutorial](authoring-spec-files.md)**.

The throughline: **the graph is the product, and validation is the value.** A spec is good
in proportion to how well-connected and how validated it is — not how much prose it
contains.

The principles hold for any extension's kinds. The examples use `@gsd/core`'s planning kinds
(`requirement`, `milestone`, `phase`, `decision`) and `@code/core`'s facts about code, because every
project can load them; read "requirement" as "the kind that states what must hold" in your own domain — a
procedure step, a campaign goal, a treatment.

---

## Best practices

### 1. Maximize edges

**Do:** fill in every reference field that legitimately applies — a phase's `milestone`,
`depends_on` and `requirements`, a decision's `phase`, a project's `key_decisions`.

**Why:** edges are what an agent traverses. A phase with its milestone, the phase before it and
the requirements it delivers gives an agent a rich neighborhood; a phase with a goal and no edges
gives it a sentence. Two specs with identical prose but different edge density produce very
different agent accuracy.

```spec
// ✅ rich — the agent can traverse to the milestone, the phase before it and the requirements
phase 02 "Done" {
  milestone        v1.0
  slug             "done"
  goal             "A user completes and deletes tasks"
  depends_on       [01]
  requirements     [TASK-02, TASK-03]
  success_criteria [
    "A completed task shows as done",
    "A deleted task is gone from every list",
  ]
}
```

### 2. Write requirements in RFC 2119

**Do:** use MUST / MUST NOT / SHOULD / MAY in a requirement's `text`, and write a phase's
`success_criteria` as things a person can observe.

**Why:** these words have precise, shared meaning for humans *and* agents. "The app
should probably validate" is ambiguous; "the app MUST reject an empty title" is testable.

### 3. One concept per entity

**Do:** split "create a task and notify the assignee" into two requirements, `TASK-01` and
`NOTIF-01`, each in the phase that delivers it.

**Why:** small entities are individually testable, independently traceable, and
reusable. Big ones can't be proven precisely and bloat every query that touches them. See
the [God-entity anti-pattern](#the-god-entity).

### 4. Prove every requirement with a test

**Do:** load `@code/core` and the runner pack of your language (`@rust/test`, `@javascript/vitest`), and
let each test name the requirement it proves: `#[specforge_test(requirement = "TASK-01")]` on a Rust test.
`specforge collect` runs the tests and records which requirements they prove; `specforge trace TASK-01 --partial`
prints the requirement's computed `proof`, as in `TASK-01 (proven) (passed) → no plan → no deliverable`. Its
values are `proven`, `failed`, `no_test`, `not_run`, `no_commit` and `no_task`. Without `--partial`, a
requirement no plan delivers yet prints only `incomplete thread (no plan, no deliverable)`.

**Why:** the test's link is the proof layer of traceability. A requirement's `satisfied_by` and `proof`
are computed from it; you never write them (writing either is E082). A requirement with no test reads
`no_test`, which tells an agent exactly what is left to prove. `verify` lines on a requirement prove
nothing: its kind accepts none (W158). The [tutorial's `@code/core` section](authoring-spec-files.md#codecore-and-the-language-packs)
walks the whole loop on a real crate.

### 5. Use enum values exactly

**Do:** check the allowed set before writing a value: `specforge schema --kind <kind>` lists
each field's values (a requirement's `tier` takes `v1`, `v2` or `out_of_scope`).

**Why:** a value outside a field's vocabulary is an error (`E061`) and degrades the
graph's queryability. `tier later` is not the same node-state as `tier v2` to a
consumer.

### 6. Link, don't duplicate

**Do:** reference a decision from the project's `key_decisions` and a requirement from its phase's
`requirements` instead of restating them.

**Why:** the graph deduplicates meaning. One `D-01` decision referenced by the project and
cited by its phases is one source of truth; restatements in each phase's goal drift apart and
can't be traced.

### 7. Name for humans, identify for machines

**Do:** follow the kind's identifier convention and add a title: a requirement is
`<CATEGORY>-<NN>` (`TASK-01`), a phase is its number (`01`) with a `slug`, a decision is `D-<NN>`.

**Why:** identifiers are the graph's primary keys; they appear in every query an agent reads.
A requirement's prefix names its category at a glance; a bare counter (`R1`, `R2`) carries no meaning.

### 8. Organize files by subject, wire with `use` where it helps

**Do:** keep the project in one file, the requirements in another, and one file per milestone
with its phases, as [examples/roadmap](../../examples/roadmap/) does.

**Why:** references resolve across the whole project, so a predictable layout is what makes specs
navigable; a `use` line records that one file depends on another (an `imports` edge).

### 9. Adopt progressively

**Do:** start with the project and a handful of requirements. Add phases when you plan, decisions
when you make them, tests when you build.

**Why:** [Principle 1](../vision/principles.md) — "structure is a spectrum." You never
need comprehensive coverage to get value. One requirement in its phase already beats a page of
prose.

### 10. Treat the compiler as a pair programmer

**Do:** run `specforge check` constantly; fix warnings, don't suppress them; read the
info-level advice it always reports (`--severity info` shows only it) periodically; use
`--strict` in CI.

**Why:** every diagnostic fixed at author time is a round-trip saved with an agent later.

---

## Anti-patterns

Each is named so you can recognize and discuss it.

### The God entity

**Looks like:** one requirement whose text describes a whole workflow ("create the task,
validate the assignee, send an email, update the dashboard, and log an audit event").

**Why it's wrong:** no single test can prove it, every query that touches it drags in
unrelated concerns, and it can't be split across the phases that really deliver its parts.

**Do instead:** one requirement per observable capability, each in its phase and proven by its own
test.

### The unreferenced node

**Looks like:** a v1 requirement no phase lists — flagged by `gsd/E101` once the project has a
phase.

**Why it's wrong:** an unconnected node is invisible to graph traversal, so it adds zero
value to an agent and usually signals a missing edge.

**Do instead:** connect it (the phase that delivers the requirement should list it) — or delete
it. An unreferenced node is either a missing edge or dead weight.

### The prose-only requirement

**Looks like:** `requirement R1 "User thing" { text "handles the user thing" }` — no category, no tier,
no phase, no test.

**Why it's wrong:** it's a comment with extra syntax. It triggers `E006` (the required
`category` and `tier` are missing), and gives an agent nothing to traverse and nothing to prove.

**Do instead:** add the category and tier, list it in the phase that delivers it, and write the
test that proves it. If you can't say what would prove it, the requirement is unfinished.

### Stringly-typed values

**Looks like:** `tier p1`, `tier later` — values outside the field's enum.

**Why it's wrong:** consumers can't reason about an unknown state; it is an error
(`E061`) and breaks status-based queries and rollups.

**Do instead:** use the canonical enum value (`v1`, `v2`, `out_of_scope`). If the enum
genuinely lacks a state you need, that's an extension concern — don't smuggle it in as a
string.

### Quoted references

**Looks like:** `requirements ["TASK-01"]` — a *string* where a *reference* was meant.

**Why it's wrong:** the file no longer reads as the graph it is: a reader can't tell a reference from
an opaque value. The compiler warns (`W159`: "write it bare, as requirements [TASK-01]").

**Do instead:** drop the quotes for entity references: `requirements [TASK-01]`, or run
`specforge format`, which writes every value in its field's form. Reserve quotes for opaque values
(`success_criteria ["…"]`).

### Reinventing vocabulary

**Looks like:** forcing a concept into a kind that doesn't fit — a marketing campaign written as a
`requirement`, its budget and audience buried in the `text`.

**Why it's wrong:** you lose validation, edges, and queryability that a real entity kind
provides.

**Do instead:** use the right kind an installed extension declares, or — if the concept is
genuinely new — declare it in an extension of your own ([Model your domain](model-your-domain.md),
[Extending SpecForge](extending-specforge.md), the [marketing example](../../examples/marketing/)).
[Principle 7](../vision/principles.md): extensions over built-ins, always.

---

**See also:** [tutorial](authoring-spec-files.md) · [cookbook](spec-cookbook.md) ·
[troubleshooting](spec-troubleshooting.md) · [vision principles](../vision/principles.md).
