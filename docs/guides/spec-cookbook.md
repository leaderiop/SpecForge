# SpecForge Cookbook

Task-oriented recipes for common modeling problems. Each recipe is a goal, a
copy-paste-ready snippet, and the result. The recipes use the kinds the builtin extensions
declare: `@gsd/core` for planning work, `@code/core` with the language packs for facts about code, and
`@specforge/checks` for value checks; for kinds of your own, see
[Model your domain](model-your-domain.md). For a guided introduction, start with the
**[zero-to-hero tutorial](authoring-spec-files.md)**; for principles, see
**[best practices](spec-best-practices.md)**.

> 💡 Every snippet here is checked with `specforge check`: together they make one project, a command-line task
> list started with `specforge init --extensions @gsd/core`, and, with an empty `docs/task-model.md` the context
> names, it checks with 0 errors. References resolve across the whole project; the `use` lines record which files
> a file depends on.

## Contents

- [Plan a milestone and its phases](#plan-a-milestone-and-its-phases)
- [Write a requirement and put it in a phase](#write-a-requirement-and-put-it-in-a-phase)
- [Record a decision with its rationale](#record-a-decision-with-its-rationale)
- [Track a requirement to a test](#track-a-requirement-to-a-test)
- [Attach a check to a field](#attach-a-check-to-a-field)
- [Organize a multi-file project with imports](#organize-a-multi-file-project-with-imports)
- [Add a builtin](#add-a-builtin)

---

## Plan a milestone and its phases

**Goal:** cut the work into a release (`milestone`) and the steps that deliver it (`phase`).

A phase is named by its number and scoped by its milestone, so phase `02` of milestone `v1.0` is `v1.0/02`.
Each phase lists the requirements it delivers and the phases that come first.

```spec
milestone v1.0 "First release" {
  goal "One person manages their tasks from the command line"
}

phase 01 "Tasks" {
  milestone        v1.0
  slug             "tasks"
  goal             "A user creates and completes tasks"
  requirements     [TASK-01, TASK-02]
  success_criteria [
    "A new task appears in the list",
    "A completed task shows as done",
  ]
}

phase 02 "Lists" {
  milestone        v1.0
  slug             "lists"
  goal             "A user can see what is left to do"
  depends_on       [01]
  requirements     [TASK-03]
  success_criteria ["Done tasks are not listed", "An empty list says so"]
}
```

> A phase has 2 to 5 `success_criteria` (`gsd/W103`), and depends on earlier phases only: a later one or a
> cycle is `gsd/E102`. A milestone needs no field; its `progress`, `state` and `stats` are computed from its
> phases.

---

## Write a requirement and put it in a phase

**Goal:** name one thing the project must do, and say when.

```spec
requirement TASK-01 "Create a task" {
  text     "A user MUST be able to create a task with a one-line title"
  category "Tasks"
  tier     v1
  defined  2026-12-01
}

requirement TASK-02 "Complete a task" {
  text     "A user MUST be able to mark a task done"
  category "Tasks"
  tier     v1
  defined  2026-12-01
}

requirement TASK-03 "List open tasks" {
  text     "A user MUST be able to list the tasks that are not done"
  category "Tasks"
  tier     v1
  defined  2026-12-01
}

requirement SHARE-01 "Share a list" {
  text     "A user can share a task list with another person"
  category "Sharing"
  tier     v2
}

requirement SYNC-01 "Sync across devices" {
  text     "Tasks sync between a phone and a laptop"
  category "Out of Scope"
  tier     out_of_scope
  reason   "The app works offline by design"
}
```

`tier` says when: `v1` now, `v2` later, `out_of_scope` never (with a `reason`, else `gsd/E105`). Put each `v1`
requirement in the `requirements` of exactly one phase, as the phases above do: once a phase exists, a `v1`
requirement no phase lists is `gsd/E101`. A `v2` requirement waits for a later milestone.

---

## Record a decision with its rationale

**Goal:** document *why* a choice was made, and how hard it is to undo.

A decision is scoped by the project or by a phase, so the project's `D-01` and phase 01's `D-01` live side by
side. The project lists its key decisions:

```spec
project tasks "Tasks" {
  name          "Tasks"
  what          "A command-line task list for one person"
  core_value    "Adding a task takes one command"
  context       "People who live in a terminal want a task list that never leaves it"
  key_decisions [D-01]
  constraints   [
    {
      kind tech_stack
      what "Runs offline, with no server"
      why  "One person, one machine"
    }
  ]
}

decision D-01 "SQLite for local storage" {
  text          "Use an embedded SQLite database file"
  rationale     "One user, offline, durable storage without a server"
  origin        project
  outcome       pending
  reversibility costly
}

decision D-01 "A title is one line" {
  phase         v1.0/01
  area          "Titles"
  text          "A task title is one line of at most 200 characters"
  origin        context
  reversibility reversible
}
```

> `origin` says where it was recorded (`project`, `context`, `summary`, `checkpoint`); `outcome` is `good`,
> `revisit` or `pending` once you can judge it; `reversibility` is `reversible`, `costly` or `one_way`.

---

## Track a requirement to a test

**Goal:** connect a requirement to the tests that prove it (the core value loop).

There are three layers:

1. **Intent** — the requirement's `text` says what must hold.
2. **Linkage** — each test names the requirement it proves, in its runner's idiom; the spec carries no test
   paths. A Rust test with the `specforge-test` crate takes an attribute (this one is from
   [`examples/todo-app/tests/src/tasks.rs`](../../examples/todo-app/tests/src/tasks.rs)); a JavaScript test puts
   a `[gsd:TASK-01]` tag in its name.
   ```rust
   #[specforge_test(requirement = "TASK-01")]
   fn empty_title_is_rejected() {
   ```
3. **Proof** — load `@code/core` and your language's packs (`specforge init` in a Rust crate enables
   `@code/core`, `@rust/cargo`, `@rust/source` and `@rust/test`). `specforge collect` records what the tests
   prove, and the requirement's computed `proof` reads it.

```bash
specforge collect                        # run each detected collector and record the facts
```

In a copy of `examples/todo-app`, with the nextest report the example commits, one collector at a time (the test
runner reads the code items the source collector stores, so it comes last):

```bash
specforge collect --runner rust-cargo
specforge collect --runner rust-source
specforge collect --runner rust-test --report junit.xml
specforge trace TASK-01 --partial        # the requirement's thread, with its proof
```
```
TASK-01 (proven) (passed) → no plan → no deliverable
```

A requirement no test names reads `no_test`. You never write `proof` or `satisfied_by`: they are computed, and
a file that writes one gets `E082`. The [Rust facts](rust-facts.md), [JavaScript facts](javascript-facts.md) and
[node test facts](node-test-facts.md) guides cover each pack.

> The compiler never runs anything: runner packs declare their command,
> and `collect` runs it on their behalf. See
> [principles §5](../vision/principles.md) on traceability as a feedback loop.

---

## Attach a check to a field

**Goal:** make a field's values pass a checker: a path that exists, a format, a link that answers.

`@specforge/checks` declares the checkers, and `@gsd/core` already uses one: each path of a context's
`canonical_refs` must exist.

```spec
context 01-CONTEXT "Tasks context" {
  phase           v1.0/01
  gathered        2026-12-01
  boundary        "Create and complete tasks from the command line; no sync and no sharing"
  canonical_refs  [
    { topic "The task model" paths ["docs/task-model.md"] }
  ]
  reusable_assets ["src/task.rs"]
}
```

Until `docs/task-model.md` exists, `specforge check` reports
`[E016] Error: 'docs/task-model.md' does not exist under <project>`.

Attach a checker to any other declared field in `specforge.json`:

```json
"checks": {
  "fields": {
    "context.reusable_assets": ["file"]
  }
}
```

Now a reusable asset that does not exist is an error:

```
[E016] Error: 'src/task.rs' does not exist under <project>
```

> A name that is no `kind.field` of a loaded extension is `W019`. The
> [extension inventory](../extension-inventory.md#specforgechecks) lists every checker and its arguments.

---

## Organize a multi-file project with imports

**Goal:** split a growing spec across files and wire them with `use`.

Organize **by subject**, as [examples/roadmap](../../examples/roadmap/) does, and record with `use` what each
file depends on:

```
spec/
  project.spec          # the project and its decisions
  requirements.spec     # every requirement
  v1.0.spec             # the milestone and its phases; imports requirements
  discuss.spec          # each phase's context, decisions and deferred ideas
```

```spec
// v1.0.spec
use "requirements"                          // full import (the .spec extension is implicit)
use { TASK-01, TASK-02 } from "requirements"   // selective import
use * as reqs from "requirements"           // namespace import
```

> ⚠️ Imports must form a DAG: a circular `use` chain is `W113`. A `use` path that names no
> file is `E025`. A reference to an entity no file declares is `E003` (unresolved reference),
> with or without a `use`.

---

## Add a builtin

**Goal:** bring more vocabulary into a project.

```bash
specforge add @code/core                # the facts about code: tests, runs, items, …
specforge add ./my-ext                  # a local extension: its crate directory or a .wasm file
specforge extensions                    # list what's enabled and loaded, with each one's kinds
specforge remove @code/core             # uninstall (use --force if depended upon)
```

This edits the `extensions` array in `specforge.json`. New entity kinds become available
immediately on the next `specforge check`, and the LSP and MCP server reload them on their own.
A registry package (`@scope/name@1.0.0`) needs a registry configured; see
[registry trust](../registry-trust.md).

---

**See also:** [tutorial](authoring-spec-files.md) · [best practices](spec-best-practices.md)
· [troubleshooting](spec-troubleshooting.md) · [quick reference](../quick-reference.md).
