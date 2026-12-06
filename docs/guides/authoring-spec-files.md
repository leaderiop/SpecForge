# Authoring `.spec` Files — Zero to Hero

By the end of this tutorial you can write `.spec` files, read every diagnostic the compiler
gives you, and build a small project whose graph an AI agent can read and change safely.

This is the **tutorial**. Three companion guides go deeper once you've finished:

- **[Cookbook](spec-cookbook.md)** — task-oriented recipes ("how do I model X?").
- **[Best Practices](spec-best-practices.md)** — principles and named anti-patterns.
- **[Troubleshooting](spec-troubleshooting.md)** — diagnostic codes and how to fix them.

And for looking things up: **[Quick Reference](../quick-reference.md)** (cheat sheet) and
**[Entity Model](../entity-model.md)** (full field/edge/diagnostic reference).

> 💡 **Every `spec` block in this guide parses**, and a test holds it to that
> (`crates/kernel/parser/tests/guide_spec_blocks.rs`). Acts I and II build one small project you can type along; the
> blocks of Act IV are excerpts of [`examples/roadmap/`](../../examples/roadmap/), and the Rust test in Act III is from
> [`examples/todo-app/`](../../examples/todo-app/): open either and run `specforge check` to see them compile together.
> Every command output shown was printed by `specforge` in a scratch directory; a long one is shortened where it says so.

---

## Table of contents

- [Act I — Orientation](#act-i--orientation)
  - [What SpecForge is (and is not)](#what-specforge-is-and-is-not)
  - [The mental model: the graph is the product](#the-mental-model-the-graph-is-the-product)
  - [The five-minute win](#the-five-minute-win)
- [Act II — Core concepts](#act-ii--core-concepts)
  - [Anatomy of a `.spec` file](#anatomy-of-a-spec-file)
  - [Your first real entity, end to end](#your-first-real-entity-end-to-end)
  - [The edit → check → fix loop](#the-edit--check--fix-loop)
  - [Cross-linking: turning entities into a graph](#cross-linking-turning-entities-into-a-graph)
  - [Editing without a text editor](#editing-without-a-text-editor)
- [Act III — A tour of the builtin extensions](#act-iii--a-tour-of-the-builtin-extensions)
  - [Which kind should I use?](#which-kind-should-i-use)
  - [`@gsd/core`](#gsdcore)
  - [`@code/core` and the language packs](#codecore-and-the-language-packs)
  - [`@specforge/checks`](#specforgechecks)
- [Act IV — The worked project](#act-iv--the-worked-project)
- [Act V — Mastery](#act-v--mastery)

---

# Act I — Orientation

## What SpecForge is (and is not)

SpecForge turns what you know about a domain — its things, how they relate, and the rules they
must obey — into **one typed, validated graph**. You write that knowledge in `.spec` files. The
compiler checks it and serves it to people and AI agents through the CLI, MCP and the LSP.

**The language is domain-free; the kinds you write come from your extensions.** The grammar knows
only five structural keywords: `spec`, `ref`, `use`, `defaults` and the reserved `define`. Every
other keyword — `requirement`, `milestone`, `phase`, `decision` — exists only because an installed
extension declares it, with its fields, its links and its rules.

This tutorial uses **`@gsd/core`**, the builtin that describes a project the way the GSD method plans it:
the project, its requirements, milestones and phases, the decisions taken, and the plans, commits and
verifications that deliver them. Beside it, **`@code/core`** and its language packs (`@rust/*`,
`@javascript/*`) collect facts from your code and tests, and **`@specforge/checks`** checks values such as
paths, URLs and dates. They ship with SpecForge, but they are a starter set, not the base: a clinic, a
marketing team or a GxP quality unit would install other extensions and write other kinds the same way —
see [Model your domain](model-your-domain.md).

If you've used these tools, the analogy helps — but note the difference:

| Like… | …in that | Unlike, because SpecForge… |
|-------|----------|----------------------------|
| **Gherkin/Cucumber** | structured, human-readable intent | builds a *typed graph*; tests stay in your test runner |
| **TypeSpec / Protobuf** | a compiled schema language | takes its vocabulary from extensions, not a fixed schema |
| **Terraform HCL** | declarative, validated, version-controlled | describes knowledge for people and agents, not infrastructure to apply |

**SpecForge is NOT:**

- ❌ a code generator — agents produce the work; SpecForge gives them the facts and refuses changes that break the rules.
- ❌ a test framework — it *reads* tests and their results. The compiler never runs anything; `specforge collect` runs a runner's declared command only with your consent.
- ❌ a documentation format — the value is the *compiler*, not prose with conventions.

Here's the smallest meaningful `.spec` file in a project with `@gsd/core`. You'll understand every line by
the end of Act II:

```spec
requirement TASK-01 "Create a task" {
  text     "A user can create a task with a title"
  category "Tasks"
  tier     v1
}
```

## The mental model: the graph is the product

This is the single most important idea in the guide.

> 💡 **Mental model.** You are not writing documents. You are declaring **nodes** (entities,
> like a requirement or a phase) and **edges** (references between them, like a phase that
> *delivers* a requirement). The compiler assembles them into a graph, validates it, and serves
> it. **An agent's accuracy is proportional to how well-connected that graph is.**

From the project's [principles](../vision/principles.md):

> **Structure is a spectrum, not a binary.** "One entity in a `.spec` file is better than
> zero." You never need full coverage to get value.

> **Validation is the value.** "What separates SpecForge from a fancy comment format is the
> compiler." It catches dangling references, requirements no phase delivers, cycles, and
> contradictions — every error caught at compile time is a round-trip saved with an agent.

The practical consequence, which we'll repeat throughout: **maximize edges.** An entity whose
reference fields are filled in is far more valuable than one with only prose. The references
*are* the product.

## The five-minute win

> ⏱️ **~5 minutes.** Goal: create a project and see a validated graph. Don't try to understand
> everything yet — just get green output.

```bash
# 1. Create and enter a project directory
mkdir hello-spec && cd hello-spec

# 2. Scaffold a project with the extension whose kinds you will write
specforge init --extensions @gsd/core
```
```
Initialized project 'hello-spec' at …/hello-spec
  .gitattributes
  .gitignore
  spec/hello.spec
  specforge.json

Next steps:
  specforge check    # validate your spec files
  specforge export   # export the graph
```

`init` writes `specforge.json`, which lists `@specforge/checks` and `@gsd/core` (`@gsd/core` needs
`@specforge/checks`, so `init` adds it), the starter `spec/hello.spec` that `@gsd/core` declares (the
`spec "hello_spec"` block and the project's one `project` block, `this-project`, whose values are placeholders for
your own words), and a `.gitattributes` line for the harness ledger GSD's commands keep. Without `--extensions`, `init` enables
what it detects: in a Rust crate it writes `@code/core`, `@rust/cargo`, `@rust/source` and `@rust/test`, and in a
directory with nothing to detect it enables nothing.

```bash
# 3. Validate the starter spec
specforge check
```
```
info[I204]: not in a git repository: nothing is judged against history
0 errors, 0 warnings, 1 info
  I204 (1)

hint: run `specforge explain <code>` for details on any diagnostic code
```

`I204` is advice, not a problem: `@gsd/core` judges some fields against your history (a requirement's
`defined` date never changes once committed), and there is no repository yet. In a repository, the first commit becomes
the baseline and the info goes away (`specforge explain I204`).

```bash
# 4. Export the graph an agent would read
specforge export --format context
```
```
{"schema_version":"1.0.0","nodes":[{"id":"hello_spec","kind":"spec","title":"hello_spec","fields":{"version":"0.1.0"}},{"id":"this-project","kind":"project","title":"hello_spec","fields":{"constraints":[{"kind":"other","what":"A limit the work must respect","why":"Why the limit holds"}],"context":"Who it is for, and why it is built now","core_value":"The one thing that must work when everything else is cut","name":"hello_spec","what":"What this project is, in one sentence","windows_fixed":0,"windows_open":0,"windows_total":0,"windows_waived":0},"computed":["windows_fixed","windows_open","windows_total","windows_waived"]}],"edges":[]}
```

`specforge init` scaffolds, `specforge check` validates, `specforge export` emits the graph. Three commands, and
you have a validated project.

> ✅ **Checkpoint:** you have a project that compiles. Now let's understand what you wrote.

---

# Act II — Core concepts

## Anatomy of a `.spec` file

Every entity has the same shape, whatever extension declares its kind:

```text
keyword  name  "Optional Title"  {
  field  value
}
```

Annotated:

```spec
requirement TASK-01 "Create a task" {
//  │          │          │
//  │          │          └─ optional title (string); auto-derived from name if omitted
//  │          └─ entity name: unique within its scope (a requirement is named by its GSD id)
//  └─ keyword: which kind of entity (declared by an installed extension, here @gsd/core)

  text "A user can create a task with a title"
//  │    └─ a string value
//  └─ field key
}
```

**Field values** take the form their field's declared type asks for:

```spec
requirement TASK-01 "Create a task" {
  text     "A user can create a task with a title"  // string: text, quoted
  category "Tasks"                                  // string
  tier     v1                                       // enum: one word from the field's set, bare
  defined  2026-11-28                               // date: bare
}

phase 01 "Tasks" {
  milestone        v1.0                             // reference: one entity, bare
  slug             "tasks"
  goal             """
    A user can create a task.
    Multi-line text is triple-quoted; indentation is stripped sensibly.
  """
  requirements     [TASK-01, TASK-02]               // reference list: graph EDGES, compiler-checked
  success_criteria ["A created task appears in the list", "An empty title is refused"]  // string list
}
```

> 💡 The field's **declared type** decides both what a value references and how it is written:
> words and references bare, text quoted. `specforge format` writes every value so, and
> `specforge check` warns (W159) on the other form (ADR 0147).
> Every item of a `reference_list` field (and the value of a `reference` field) must resolve to
> a real entity of the kind the field names, or you get an error. A `string_list` field's items are
> opaque quoted strings. Reference fields build the graph; string lists don't.
>
> A field may also hold a block with declared members, or a list of such blocks, one `{ ... }` item a line, no
> commas. A project's `constraints` is one:
>
> ```spec
> constraints [
>   { kind budget what "At most 60,000 EUR until 2026-12-31" why "the approved budget" }
>   { kind timeline what "Pre-orders open before 2026-09-01" why "the retail sell-in" }
> ]
> ```
>
> `specforge set <id> 'constraints[0].why' 'a new reason'` changes one member, and the MCP `specforge.edit`
> tool's `append` and `remove` add and drop an item.

`specforge schema --kind <kind>` lists every field of a kind with its type, and `specforge new <kind> --help` prints
one flag per field. A field marked `"writer": "computed"` in the schema (a requirement's `proof`, a phase's
`status`) is the compiler's to write, never yours.

**Comments** are line-only (`//`). References resolve across the whole project, so `use` is
optional: it records that a file depends on another (an `imports` edge), and a path that names no
file is E025.

```spec
use "requirements"                         // import a file (the .spec extension is implicit)
```

**File defaults** state a field once for every block of one kind in the same file:

```spec
defaults requirement {
  category "Tasks"
  tier     v1
}

requirement TASK-03 "List open tasks" {
  text "A user can list the tasks that are not done"
}
```

A block that writes the default's value again gets W161 ("restates its file's default; delete the line").

## Your first real entity, end to end

Let's build something real and watch the compiler help us. In the `hello-spec` project, ask for a
requirement without its category:

```bash
specforge new requirement TASK-01 "Create a task" \
  --text "A user can create a task with a title" --tier v1 --in spec/requirements.spec
```
```
error[E080]: the edit would leave the project with 1 error it does not have; nothing was written
  error[E006]: requirement 'TASK-01' is missing required field 'category'
```

The edit is refused and nothing is written: `category` is required (`specforge new requirement --help` lists
`--category`, `--tier` and `--text`, the three a requirement needs). Add it:

```bash
specforge new requirement TASK-01 "Create a task" \
  --text "A user can create a task with a title" --category "Tasks" --tier v1 --in spec/requirements.spec
```
```
--- spec/requirements.spec
+++ spec/requirements.spec
@@ -0,0 +1,5 @@
+requirement TASK-01 "Create a task" {
+  text     "A user can create a task with a title"
+  category "Tasks"
+  tier     v1
+}
wrote 1 file(s)
```

Now give it a milestone and a phase that delivers it:

```bash
specforge new milestone v1.0 "First release" --goal "A user can keep a task list" --in spec/v1.0.spec
specforge new phase 01 "Tasks" --milestone v1.0 --slug tasks --goal "A user can create a task" \
  --requirements TASK-01 \
  --success_criteria "A created task appears in the list" --success_criteria "An empty title is refused" \
  --in spec/v1.0.spec
```

`spec/v1.0.spec` now holds:

```spec
milestone v1.0 "First release" {
  goal "A user can keep a task list"
}

phase 01 "Tasks" {
  milestone        v1.0
  slug             "tasks"
  goal             "A user can create a task"
  requirements     [TASK-01]
  success_criteria ["A created task appears in the list", "An empty title is refused"]
}
```

Run `specforge check`: `0 errors, 0 warnings, 1 info` (the `I204` from before).

Notice the edges: the phase's `milestone v1.0` places it in the milestone, so its full id is `v1.0/01`, and its
`requirements [TASK-01]` says this phase delivers `TASK-01`. The graph now *knows* which phase delivers the
requirement and which release holds the phase.

## The edit → check → fix loop

The core skill isn't memorizing fields — it's reading diagnostics and iterating. **Break it on
purpose:** open `spec/v1.0.spec` and misspell the requirement the phase lists:

```spec
phase 01 "Tasks" {
  milestone        v1.0
  slug             "tasks"
  goal             "A user can create a task"
  requirements     [TSAK-01]          // typo!
  success_criteria ["A created task appears in the list", "An empty title is refused"]
}
```

```bash
specforge check
```
```
[E003] Error: unresolved reference 'TSAK-01' in entity 'v1.0/01'
   ╭─[ spec/v1.0.spec:9:21 ]
   │
 9 │   requirements     [TSAK-01]
   │                     ───┬───
   │                        ╰─────
   │
   │ Help: did you mean 'TASK-01'?
───╯

[gsd/E101] Error: requirement 'TASK-01' is in no phase
   ╭─[ spec/requirements.spec:1:1 ]
   │
 1 │ ╭─▶ requirement TASK-01 "Create a task" {
   ┆ ┆
 5 │ ├─▶ }
   │ │
   │ ╰───────
   │
   │     Help: add 'TASK-01' to the requirements of the phase that delivers it
───╯

info[I204]: not in a git repository: nothing is judged against history
2 errors, 0 warnings, 1 info
  E003 (1)
  I204 (1)
  gsd/E101 (1)

hint: run `specforge explain <code>` for details on any diagnostic code
```

Read it like a pair programmer: **code** (`E003`), **message** (unresolved reference),
**span** (file, line and column), **help** (the likely fix). One typo gives two errors: the core's `E003`
(a reference names nothing) and `@gsd/core`'s `gsd/E101` (once a project has phases, every v1 requirement sits in
exactly one). A code with a prefix comes from the extension that owns it. Fix the typo, re-run, get `0 errors`.
That loop — *edit → check → read → fix* — is how you author specs, and it is the same loop an AI
agent runs over MCP.

> 💡 Run `specforge explain E003` for a full description of any diagnostic code. The
> compiler reports **all** errors at once (it doesn't stop at the first), so you can fix in
> batches. (`E001` is a parse/syntax error; `E003` is an unresolved reference.)

**Severity levels:**

| Level | Example | Meaning |
|-------|---------|---------|
| Error | `E003`, `gsd/E101` | Blocks compilation. Must fix. |
| Warning | `W159`, `gsd/W103` | A likely problem (a value in the wrong form, a phase with one success criterion). Doesn't block. |
| Info | `I204` | Advice. Always reported; `--severity info` shows only it. |

Use `specforge check --strict` in CI to treat warnings as errors.

## Cross-linking: turning entities into a graph

A pile of unconnected entities is barely better than prose. The leap to *graph* happens
when entities reference each other. Ask for a requirement's neighborhood:

```bash
specforge query TASK-01 --depth 1
```

It answers one line of JSON (shortened here) holding the requirement, the phase that lists it and the edge between
them:

```
{"format_version":"2.0", … "nodes":[{"id":"TASK-01","kind":"requirement","title":"Create a task","file":"spec/requirements.spec","line":1,"fields":{"category":"Tasks","proof":"not_run","status":"pending","text":"A user can create a task with a title","tier":"v1"},"computed":["proof","status"]},{"id":"v1.0/01","kind":"phase", … }],"edges":[{"source":"v1.0/01","target":"TASK-01","label":"requirements"}]}
```

Two fields you never wrote appear: `status` and `proof`, listed under `computed`. `@gsd/core` computes them from the
graph: `proof` says how far the requirement's thread reaches (a plan, its tasks, a commit, a passing test). Follow
that thread with `trace`:

```bash
specforge trace TASK-01 --partial
```
```
info[I210]: route 'gsd/requirement-thread' skips annotation 'status' of the start: kind 'test' is not loaded
  = help: install it with: specforge add @code/core
info[I210]: route 'gsd/requirement-thread' skips step 'item': kind 'item' is not loaded
  = help: install it with: specforge add @code/core
TASK-01 (not_run) → no plan → no deliverable
```

The thread stops at "no plan": no plan delivers `TASK-01` yet. Plans, tasks and commits appear when GSD runs on the
project (its commands record them), and the two `I210` infos say the thread would also read tests and code items
once `@code/core` is loaded (Act III). That neighborhood — a few KB — is what an agent reads instead of searching
your files.

## Editing without a text editor

You can also change the graph with typed edits, which check the result before they write. Add a second requirement
to phase 01:

```bash
specforge new requirement TASK-02 "Complete a task" \
  --text "A user can mark a task done" --category "Tasks" --tier v1 --in spec/requirements.spec
```
```
error[E080]: the edit would leave the project with 1 error it does not have; nothing was written
  error[gsd/E101]: requirement 'TASK-02' is in no phase
    help: add 'TASK-02' to the requirements of the phase that delivers it
```

A new v1 requirement must sit in a phase, and the phase cannot list a requirement that does not exist yet. So
create it as `v2`, link it, then set its tier; each step leaves the project valid:

```bash
specforge new requirement TASK-02 "Complete a task" \
  --text "A user can mark a task done" --category "Tasks" --tier v2 --in spec/requirements.spec
specforge link v1.0/01 requirements TASK-02
specforge set TASK-02 tier v1
specforge link v1.0/01 requirements NO-SUCH-01
```
```
error[E080]: the edit would leave the project with 1 error it does not have; nothing was written
  error[E003]: unresolved reference 'NO-SUCH-01' in entity 'v1.0/01'
```

Each accepted edit prints its diff and `wrote 1 file(s)`; the last one is refused and nothing is written (E080).
The MCP tool `specforge.edit` applies the same edits for an agent, several at once, all or nothing, so an agent
writes `TASK-02` and links it in one call — see [Connect an agent](connect-an-agent.md).

> ✅ **Checkpoint:** you can author linked entities and self-correct from diagnostics.
> You're past "config file" and into "graph." Now let's meet the builtin vocabulary.

---

# Act III — A tour of the builtin extensions

Three families ship with SpecForge. **`@gsd/core`** declares every kind an author writes: 61 of them, from the
project and its requirements to plans, tasks, verifications and audits. **`@code/core`** declares the facts a
language pack collects from your code and tests (9 kinds, never written by hand), and **`@specforge/checks`**
declares the checkers a field's values pass. This tour goes deep on the `@gsd/core` kinds a project starts with,
then shows what the other two add. `specforge model` lists the kinds, fields and links of whatever extensions *your*
project enables, and `specforge schema --kind <kind>` one kind's fields.

## Which kind should I use?

| You're describing… | Use | Required fields (`specforge new <kind> --help`) |
|--------------------|-----|------------------------------------------------|
| The project: what it is, its core value, its constraints | **project** (one per repository) | `name`, `what`, `core_value`, `context`, `constraints` |
| One thing the project must do, named by its id | **requirement** | `text`, `category`, `tier` |
| A release that groups phases | **milestone** | none |
| A step of a milestone that delivers requirements | **phase** | `milestone`, `slug`, `goal`, `success_criteria` |
| A choice and why it was made | **decision** | `text`, `origin` |
| What a phase's discussion settled before planning | **context** | `boundary` |
| An idea kept for later | **deferred_idea** | `phase`, `text`, `origin` |
| A phase's verification | **verification** | `phase` |

The other kinds — `plan`, `task`, `summary`, `commit`, `uat_session`, `milestone_audit` and the rest — appear when GSD
runs on the project: its commands and collectors record them, with verdicts and hashes you never type. The
[entity model](../entity-model.md) shows how they connect.

If none fits, the answer is not to bend one: install or write an extension that declares the
kind you need ([Extending SpecForge](extending-specforge.md)).

> 💡 **One concept per entity.** "Create a task and email the user" is *two* requirements. If
> you're tempted to cram, split instead — see the [God-entity anti-pattern](spec-best-practices.md#the-god-entity).

Each subsection below follows the same shape: **use when → minimal example → key fields →
links to.** The examples continue the `hello-spec` project of Act II, and they check together (with a
`docs/task-model.md` in place, the path the `context` example cites).

## `@gsd/core`

### project

**Use when:** stating once what the project is. A repository holds one (`gsd/E108` refuses a second), and `init`
already wrote it in `spec/hello.spec`: fill in its values instead of adding another.

```spec
project this-project "Tasks" {
  name          "Tasks"
  what          "A task list for one person, kept on their own machine"
  core_value    "A user never loses a task"
  context       "A side project: the user works offline, from the command line"
  key_decisions [D-01]
  constraints   [
    { kind tech_stack what "One binary, no server" why "it must run offline" }
  ]
}
```

**Key fields:** `core_value` (the one thing that must work), `constraints` (blocks of `kind`, `what`, `why`; `kind`
is one of `tech_stack`, `timeline`, `budget`, `dependencies`, `compatibility`, `performance`, `security`, `other`),
`out_of_scope`, `key_decisions`.

**Links to:** the project decisions in `key_decisions`.

### requirement

**Use when:** naming one thing the project must do, by its id (`TASK-01`, `SALES-02`). `tier` says when: `v1`,
`v2` or `out_of_scope`.

```spec
requirement TASK-03 "List open tasks" {
  text     "A user can list the tasks that are not done"
  category "Tasks"
  tier     v1
  defined  2026-11-28
}

requirement SYNC-01 "Sync across devices" {
  text     "Tasks sync between a phone and a laptop"
  category "Out of Scope"
  tier     out_of_scope
  reason   "The app works offline by design"
}
```

**Key fields:** `text` (one testable sentence), `category` (the heading it sits under), `tier`, `reason` (required
when `out_of_scope`: without it the edit is refused with `gsd/E105`, "requirement 'SHARE-01' is out of scope but
gives no reason"), `defined` (a date that never changes once committed).

**Links to:** nothing; a phase lists it, and its computed `proof` and `satisfied_by` read the plans, commits and
tests that reach it.

### milestone and phase

**Use when:** cutting the work into releases (`milestone`) and the steps that deliver them (`phase`). A phase is
named by its number and scoped by its milestone, so phase `02` of milestone `v1.0` is `v1.0/02`.

```spec
phase 02 "Lists" {
  milestone        v1.0
  slug             "lists"
  goal             "A user can see what is left to do"
  depends_on       [01]
  requirements     [TASK-03]
  success_criteria ["Done tasks are not listed", "An empty list says so"]
}
```

**Key fields:** `goal`, `requirements` (every v1 requirement sits in exactly one phase, `gsd/E101`),
`success_criteria` (2 to 5 observable behaviours, `gsd/W103`), `depends_on` (the phases that come first), `slug`
(the phase directory's name, `02-lists`). A milestone needs no field; `goal` and `target_features` say what it is for,
and its `progress`, `state` and `stats` are computed from its phases.

**Links to:** phase → milestone, requirements, phases it depends on.

### decision

**Use when:** recording a choice and why. A decision is scoped by the project or by a phase, so two `D-01`s can
live side by side: the project's, and phase 01's.

```spec
decision D-01 "SQLite for local storage" {
  text      "Use an embedded SQLite database file"
  rationale "One user, offline, durable storage without a server"
  origin    project
  outcome   pending
}

decision D-01 "A title is one line" {
  phase  v1.0/01
  area   "Titles"
  text   "A task title is one line of at most 200 characters"
  origin context
}
```

**Key fields:** `text`, `origin` (`project`, `context`, `summary`, `checkpoint`: where it was recorded), `outcome`
(`good`, `revisit`, `pending`), `rationale`, `phase` (a phase decision), `reversibility` (`reversible`, `costly`,
`one_way`).

**Links to:** its phase or plan; the project's `key_decisions` links back.

### context and deferred_idea

**Use when:** writing down what a phase's discussion settled before anyone plans it (`context`, named
`01-CONTEXT`), and the ideas it pushed out of scope (`deferred_idea`).

```spec
context 01-CONTEXT "Tasks context" {
  phase           v1.0/01
  gathered        2026-11-28
  boundary        "Create and complete tasks from the command line; no sync and no sharing"
  canonical_refs  [
    { topic "The task model" paths ["docs/task-model.md"] }
  ]
  reusable_assets ["src/task.rs"]
}

deferred_idea DI1 "Share a list" {
  phase  v1.0/01
  origin discussion
  text   "Share a task list with another person"
  why    "v2: the app is for one person"
}
```

**Key fields:** `boundary` (what the phase does and does not do), `canonical_refs` (the documents a planner must read;
`gsd/E201` asks for them), `discretion`, `specifics`, `patterns`, `reusable_assets`, `integration_points`. Each path of
`canonical_refs` must exist: a missing one is `E016`, the `@specforge/checks` file checker at work (below).

**Links to:** its phase.

## `@code/core` and the language packs

`@code/core` holds **facts**: tests, test runs, code items, packages, coverage, API entries, static findings,
dependencies and vulnerabilities. Its kinds are **collected, never written**: a language pack's collector reads your
code, tests and reports, and `specforge collect` stores what it finds. Run `init` in a Rust crate and it enables the
Rust packs it detects:

```bash
specforge init
```
```
Initialized project 'tasks-rs' at …/tasks-rs
  .gitattributes
  .gitignore
  spec/hello.spec
  specforge.json

Next steps:
  specforge check    # validate your spec files
  specforge export   # export the graph
  specforge collect  # run the tests and record what they prove
```

`specforge.json` lists `@code/core`, `@rust/cargo`, `@rust/source` and `@rust/test`; `specforge add @gsd/core` then
adds the planning kinds (`enabled builtin @specforge/checks (required by @gsd/core)`, `enabled builtin @gsd/core`).
In a JavaScript project `init` detects the `@javascript/*` packs the same way.

A test says which requirement it proves. In Rust, with the `specforge-test` crate, an attribute names it; this test
is from [`examples/todo-app/tests/src/tasks.rs`](../../examples/todo-app/tests/src/tasks.rs):

```rust
#[specforge_test(requirement = "TASK-01")]
fn empty_title_is_rejected() {
    let mut tasks = Tasks::default();
    assert_eq!(tasks.create(""), Err(InvalidTitleError));
    assert_eq!(
        tasks.create("  \t "),
        Err(InvalidTitleError),
        "whitespace only"
    );
    assert!(tasks.with_status(Status::Open).is_empty());
}
```

A JavaScript test names its entity with a `[gsd:<id>]` tag in the test's name. Then collect, one runner at a time
(here in a copy of `examples/todo-app`, outside any git repository, with the nextest report the example commits):

```bash
specforge collect --runner rust-cargo
specforge collect --runner rust-source
specforge collect --runner rust-test --report junit.xml
```
```
rust-cargo: 0 entities, 0 passed, 0 failed, 0 skipped (0 report file(s))
  facts: 1 stored
I209: facts are filed under 'worktree': the project is in no git repository
  hint: commit, then collect again, to file them under the commit
report unchanged
rust-source: 0 entities, 0 passed, 0 failed, 0 skipped (0 report file(s))
  facts: 19 stored
I214: collector 'rust-source' read 3 source files: 3 parsed, 0 from the syntax cache
I209: facts are filed under 'worktree': the project is in no git repository
  hint: commit, then collect again, to file them under the commit
report unchanged
rust-test: 0 entities, 0 passed, 0 failed, 0 skipped (1 report file(s))
  facts: 14 stored
I209: facts are filed under 'worktree': the project is in no git repository
  hint: commit, then collect again, to file them under the commit
report unchanged
```

The facts are stored beside the project, not written into your `.spec` files. What changes is the requirement's
computed `proof`, which now reads the tests that name it:

```bash
specforge export --format graph --pick '.nodes[fields.proof=no_test].id'
```
```
FEATURE-01
PERFORMANCE-01
```

```bash
specforge trace TASK-01 --partial
```
```
TASK-01 (proven) (passed) → no plan → no deliverable
```

`TASK-01` is `proven` (its tests passed); `FEATURE-01` and `PERFORMANCE-01` are `no_test`, because no test names
them. A requirement's `satisfied_by` is computed the same way: the code items the recorded commits of its plans'
tasks changed. You never write either field: `specforge set TASK-01 proof proven` is refused
(`'proof' of requirement is computed by a pass of @gsd/core and is never written`), and a file that writes one gets
`E082`. The
[Rust facts](rust-facts.md), [JavaScript facts](javascript-facts.md) and [node test facts](node-test-facts.md) guides
cover each pack, and [report facts](code-report-facts.md) the coverage, lint, dependency and API packs.

## `@specforge/checks`

`@specforge/checks` declares the generic **checkers** a field's values pass: files, formats (`semver`, `email`,
`iso_date`, …), check digits, links, git refs, structured files, media and package registries. `@gsd/core` requires
it, and its own fields already use one: a `context`'s `canonical_refs` paths and a plan's `files_modified` declare the
`file` checker, which is why a missing path above is `E016`.

A project attaches more checks to any declared field in `specforge.json`:

```json
"checks": {
  "fields": {
    "context.reusable_assets": ["file"]
  }
}
```

Now every reusable asset a context names must exist:

```
[E016] Error: 'src/task.rs' does not exist under <project>
    ╭─[ spec/project.spec:49:21 ]
    │
 49 │   reusable_assets ["src/task.rs"]
    │                     ─────┬─────
    │                          ╰───────
────╯
```

A name that is no `kind.field` of a loaded extension is `W019`. A check's result can also be kept as a fact: with
`"publish": true` beside `fields`, each outcome becomes a `check_outcome` (the one kind `@specforge/checks` declares),
with its `status` (`passed`, `failed`, `skipped`) and `outcome` (`ok`, `status:404`, …). The
[extension inventory](../extension-inventory.md#specforgechecks) lists every checker and its arguments.

> ✅ **Checkpoint:** you know the builtin vocabulary and can pick the right kind. Time to read
> something complete.

---

# Act IV — The worked project

> ⏱️ **~20 minutes.** We read a complete project one layer at a time: the launch of **Halo**, a desk lamp, kept
> as a checked roadmap. It is [`examples/roadmap/`](../../examples/roadmap/), `.spec` only, on `@specforge/checks`
> and `@gsd/core` with no code pack: SpecForge outside software. Every block below is copied from it unchanged; copy
> the example somewhere and run each command there to follow along.

We'll read it in the order a project is planned: **project → requirements → milestone and phases → decisions and
discussion → verification**.

### Step 1 — The project

`specforge.json` declares the extensions:

```json
{
  "name": "roadmap",
  "version": "1.0.0",
  "spec_root": "spec",
  "extensions": [
    "@specforge/checks",
    "@gsd/core"
  ]
}
```

`spec/project.spec` holds the one `project` block: what the launch is, the value it must keep, the budget it lives
within, and the two project decisions it rests on.

```spec
project halo "Halo" {
  name          "Halo"
  what          "The launch of Halo, a desk lamp that warms its light through the day and is set with one dial"
  core_value    "A buyer understands the lamp in five seconds, online or on a shelf"
  context       "Retail partners want proof of demand before they order, and 40,000 existing customers read the newsletter, so pre-orders open on our own store six weeks before the retail sell-in"
  key_decisions [D-01, D-02]
  constraints   [
    {
      kind budget
      what "At most 60,000 EUR of paid media and samples until 2026-12-31"
      why  "the approved launch budget"
    }
  ]
}
```

A block list item may span several lines, as `constraints` does here.

### Step 2 — Requirements (`spec/requirements.spec`)

Seven requirements: five `v1`, one `v2`, one out of scope. Each is one testable sentence under a category:

```spec
requirement SALES-01 "Pre-order with a ship week" {
  text     "The online store takes pre-orders and shows the ship week the logistics plan confirms"
  category "Sales"
  tier     v1
  defined  2026-07-02
}

requirement SALES-02 "Announce to the newsletter" {
  text     "The newsletter announces the pre-orders to existing customers on the day they open"
  category "Sales"
  tier     v1
  defined  2026-07-02
}
```

The out-of-scope one says why, as `gsd/E105` asks:

```spec
requirement APP-01 "A companion app" {
  text     "The lamp can be set from a phone app"
  category "Out of Scope"
  tier     out_of_scope
  reason   "The lamp's promise is one dial and no account"
  defined  2026-07-02
}
```

### Step 3 — Milestone and phases (`spec/v1.0.spec`)

One milestone, `v1.0`, and three phases that deliver every v1 requirement exactly once (`gsd/E101`). The milestone
needs no field:

```spec
milestone v1.0 "Halo launch" {
}
```

Phase 03 depends on phase 01 (the product must exist before it is sold) and delivers both sales requirements:

```spec
phase 03 "Pre-orders open" {
  milestone        v1.0
  slug             "preorders-open"
  goal             "Pre-orders open on the web store and the newsletter announces them"
  depends_on       [01]
  requirements     [SALES-01, SALES-02]
  success_criteria [
    "The store page is live and takes pre-orders",
    "The ship week on the page matches the logistics plan",
    "The newsletter goes out the day pre-orders open",
  ]
}
```

`RETAIL-01` is `v2` and sits in no phase: a later milestone will hold it.

### Step 4 — Decisions and a phase's discussion (`spec/discuss.spec`)

The project's two decisions come first:

```spec
decision D-01 "Pre-orders open online before retail" {
  text      "Pre-orders open on our own store six weeks before the retail sell-in"
  rationale "Retail partners want proof of demand, and the pre-order numbers become the sell-in deck's main argument"
  outcome   pending
  origin    project
}
```

Then what phase 03's discussion settled before planning: its context, a decision scoped by the phase (a second
`D-01`, which is `v1.0/03/D-01` from outside), and an idea pushed to v2.

```spec
decision D-01 "Pre-orders close at 80% of the first run" {
  phase  v1.0/03
  area   "Stock"
  text   "Pre-orders close by themselves at 80% of the confirmed first production run, so the ship week never slips"
  origin context
}
```

```spec
deferred_idea DI1 "A retail display stand" {
  phase  v1.0/03
  origin discussion
  text   "A counter stand that shows the daylight shift in stores"
  why    "v2, RETAIL-01"
}
```

The file also holds `03-CONTEXT` (the phase's boundary, its canonical refs and its patterns) and
`03-DISCUSSION-LOG`, whose `entries` record each area discussed, the options and the one chosen.

### Step 5 — Verification (`spec/verify.spec`)

```spec
verification 01-VERIFICATION "Phase 01 verification" {
  phase v1.0/01
}
```

Its status, score and gaps are computed when GSD's verifier records its verdicts; the block only says that phase 01
has one. Final validation:

```bash
specforge check
```
```
info[I204]: not in a git repository: nothing is judged against history
0 errors, 0 warnings, 1 info
  I204 (1)

hint: run `specforge explain <code>` for details on any diagnostic code
```

### See what an agent sees

```bash
specforge stats
```
```
Entities: 20
  context: 1
  decision: 4
  deferred_idea: 1
  discussion: 1
  milestone: 1
  phase: 3
  project: 1
  requirement: 7
  verification: 1
Edges:    18
Unconnected: 2
Declared: 0% of 0 testable
Diagnostics: 0 errors, 0 warnings, 1 info
```

The two unconnected entities are `APP-01` and `RETAIL-01`, the requirements no phase holds (`specforge explore`
names them). Follow one requirement's thread:

```bash
specforge trace SALES-01 --partial 2>/dev/null
```
```
SALES-01 (not_run) → no plan → no deliverable
```

(`2>/dev/null` hides the two `I210` infos you met in Act II: this example loads no code pack.) And read a computed
value straight from the graph:

```bash
specforge export --format graph --pick '.nodes[kind=milestone].fields.progress'
```
```
{"percent":0,"phases":3,"phases_complete":0,"plans":0,"plans_complete":0}
```

`specforge export --format context` gives the whole graph an agent reads (about 8 KB of JSON here), and
`specforge query SALES-01 --depth 1` its neighborhood: the requirement and phase 03, which delivers it. There is no
plan, task or commit in this example: they appear when GSD runs on the project, recorded by its commands, and each
requirement's thread then reaches past "no plan" — to the tests that prove it once a code pack is loaded, as
`examples/todo-app` showed in Act III.

> ✅ **Checkpoint:** you've read a complete, validated, multi-entity project.

---

# Act V — Mastery

You can now author and validate real specs. To go from competent to expert:

- **[Best Practices](spec-best-practices.md)** — the prescriptive rules (maximize edges,
  one-concept-per-entity, naming) and **named anti-patterns** with fixes.
- **[Cookbook](spec-cookbook.md)** — copy-paste recipes for common modeling tasks.
- **[Troubleshooting](spec-troubleshooting.md)** — every common diagnostic code, what
  triggers it, and how to fix it.
- **[Model your domain](model-your-domain.md)** — the same method for kinds that are not software.
- **[Connect an agent](connect-an-agent.md)** — let Claude or any MCP client read and edit the graph.
- **[Rust facts](rust-facts.md)** and **[JavaScript facts](javascript-facts.md)** — the code packs, and the tests that
  prove requirements.
- **[Field history in CI](ci-field-history.md)** — judge immutable and append-only fields against a branch's base.
- **[Quick Reference](../quick-reference.md)** & **[Entity Model](../entity-model.md)** —
  the full field/edge/diagnostic reference of record.

And the commands you'll lean on as you author:

```bash
specforge check --strict             # CI gate: warnings become errors
specforge check --severity error     # only the errors (the exit code still counts everything)
specforge check --severity info      # only the info-level advice
specforge explain E006               # what does a code mean?
specforge new <kind> --help          # the fields of a kind, one flag each
specforge schema --kind <kind>       # the same fields, with their types, as JSON
specforge trace <id> --partial       # an entity's thread along its kind's route
specforge query <id> --depth 2       # neighborhood at a zoom level
specforge model                      # the kinds, fields and links your extensions declare
specforge format                     # auto-format .spec files
```

Welcome to hero status. The most expensive token is the one spent discovering what should
have been specified — and now you know how to specify it.
