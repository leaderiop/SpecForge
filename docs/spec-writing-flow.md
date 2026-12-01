# Spec writing flow

A writing order for a project on `@gsd/core`, with `@code/core` and a language pack for proof. It is one method among
many: SpecForge itself has no writing order, because it has no domain. Another extension set implies its own order;
a quality team starts from procedures.

It is the order of the [authoring guide](guides/authoring-spec-files.md)'s worked project, with plans added:
**project → requirements → milestone and phases → plans → decisions → verification and proof**. Each step only
references what earlier steps declared, so `specforge check` stays free of errors as you go. Run it after every step. The
codes below are the ones `specforge check` printed while this order was followed in a scratch project made with
`specforge init --extensions @gsd/core,@code/core`.

```
 project ─► requirements ─► milestone, phases ─► plans ─► decisions ─► verification, proof
 spec       requirement     milestone            plan      decision     verification
 project                    phase                task                   (tests, through @code/core)
                                                 truth
                                                 artifact
```

Cross-cutting: a `ref` names an outside resource (an issue, a design, a document) that prose can cite as
`[gh.issue:42]`. No `@gsd/core` or `@code/core` kind declares a `refs` field (writing one is W020), so each ref in such
a project is W012 and fails `specforge check --strict`; see [ref](entities/ref.md). Run `specforge new <kind> --help`
for a kind's fields, or `specforge schema --kind <kind>` for its whole schema.

---

## 1. Project: what is this, and what must it never lose?

- `spec`: the project's identity and version. Extensions are listed in `specforge.json`, not in the spec.
- `project`: its `name`, what it is (`what`), its `core_value`, the `context` it starts from and its `constraints`.

**Checkpoint:** `specforge check` passes. A required field left out is E006. A `@gsd/core` project outside a git
repository also reports I204 (nothing is judged against history); `check` still exits 0.

## 2. Requirements: what must be true for the user?

- `requirement`: one testable statement (`text`), its `category` and its `tier` (`v1`, `v2` or `out_of_scope`).

**Checkpoint:** a tier outside the list is E061; an out-of-scope requirement without a `reason` is gsd/E105.

## 3. Milestone and phases: in which order does it ship?

- `milestone`: a release, such as `v1.0`.
- `phase`: one step of a milestone, with its `goal`, its `success_criteria` (2 to 5), the phases it `depends_on`
  and the `requirements` it delivers.

**Checkpoint:** once any phase exists, every v1 requirement sits in exactly one phase, or gsd/E101 names it; a phase
with one success criterion is gsd/W103; a phase naming a requirement that does not exist is E003.

## 4. Plans: how is a phase built?

- `plan`: one unit of work in a phase, with its `type`, `objective`, `files_modified` and the `requirements` it
  delivers.
- `task`, `truth`, `artifact`: a plan's steps, what a user observes when it is done, and the files it produces. A
  task's `verify` is a list of blocks, each a command and the way it fails:

```spec
task T1 "Write add" {
  plan   01-01
  type   auto
  action "Write add"
  done   "add works"
  files  ["src/notes.rs"]
  verify [ { automated "cargo test" fails_when "add drops the note" } ]
}
```

A bare `verify "cargo test"` line is not this field: it is read as a verify statement, which no `@gsd/core` kind
accepts (W158), and the task still has no verify.

**Checkpoint:** a plan that names no requirement is gsd/E302, and the requirement it leaves out is gsd/E301 (and
gsd/W317 lists the gap); a plan with no truth or no artifact is gsd/W309; an `auto` task missing its `files` or any
verify (`verify`, `verify_text` or `verify_human`) is gsd/E303; a `verify` block with no `fails_when` is gsd/E507.
Paths a plan or task names are checked once it completes (I213 counts them until then). The plan's
judged rules (gsd/W311, gsd/W313, gsd/W315, gsd/W316) stay warnings until a judge records a verdict: see
[judged rules](guides/judged-rules.md).

## 5. Decisions: what was chosen, and why?

- `decision`: the choice (`text`), its `rationale`, its `outcome` and where it was recorded (`origin`); the project
  lists its key decisions in `key_decisions`.

**Checkpoint:** a decision without `origin` is E006.

## 6. Verification and proof: is it done, and does a test show it?

- `verification`: a phase's verification report.
- Proof comes from the code: with `@code/core` and a runner pack, a test names what it proves
  (`#[specforge_test(requirement = "NOTE-01")]` in Rust, a `[gsd:NOTE-01]` tag in a node test's name), and
  `specforge collect` runs the tests. A requirement's `proof` is computed, never written: it says how far the
  requirement's thread reaches (`no_task`, `no_commit`, `not_run`, `no_test`, `failed`, `proven`).

```console
$ specforge trace NOTE-01 --partial
NOTE-01 (no_commit) → plan 01-01 → T1 → no commit → TR1 → no deliverable
```

**Checkpoint:** `specforge trace` shows each requirement's thread; the [demo](demo.md) runs the whole loop to
`proven` on `examples/shop`. `specforge check --strict` turns every warning into an error, so it passes once the
judged rules have their verdicts.

---

## Iterate

The order is a first pass, not a rule. Writing plans reveals missing requirements; writing decisions reveals
constraints. Go back, add them, and check again. A relation is always written on the field that owns it (a phase
lists its requirements; the requirement reads its phase back), and `specforge trace <id>` shows the other side. An
edit made with `specforge new`, `set` or `link` is refused before anything is written when it would add an error
(E080), so a step that needs two blocks at once, such as two phases sharing the v1 requirements, is written in the
file and then checked.

## What the check catches along the way

| Code | What it catches | From |
|---|---|---|
| E003 | A reference to something that doesn't exist | core |
| E006 | A required field left out | core |
| E061 | A value outside the field's list | core |
| E080 | An edit command that would add an error; nothing is written | core |
| I204 | A project outside a git repository: nothing is judged against history | core |
| I213 | Paths checked only once their plan or task completes | core |
| gsd/E105 | An out-of-scope requirement without a reason | `@gsd/core` |
| gsd/E101 | A v1 requirement in no phase | `@gsd/core` |
| gsd/W103 | A phase with fewer than 2 or more than 5 success criteria | `@gsd/core` |
| gsd/E301, gsd/E302, gsd/W317 | A phase requirement in no plan; a plan naming no requirement; the gaps left open | `@gsd/core` |
| gsd/W309 | A plan with no truth or no artifact | `@gsd/core` |
| gsd/E303 | An `auto` task missing its `files` or any verify (`verify`, `verify_text`, `verify_human`) | `@gsd/core` |
| gsd/E507 | A task's `verify` command with no `fails_when` | `@gsd/core` |
| gsd/W311, gsd/W313, gsd/W315, gsd/W316 | A plan's judged rules with no verdict yet | `@gsd/core` |

`specforge explain <code>` prints the full text of any code; [diagnostics.md](diagnostics.md) lists them all.
