# The Rust Integration Vision

> **Status.** This essay predates [ADR 0002](../../../docs/adr/0002-test-runner-extensions.md) and the Rust packs
> that replaced its mechanism ([ADR 0348](../../../docs/adr/0348-a-collector-declares-a-config-file-and-the-rust-packs.md)):
> `@rust/cargo`, `@rust/source` and `@rust/test` record a project's packages, items and tests as `@code/core`
> facts, and a test names the entity it proves with the `#[specforge_test]` attribute. Passages about mechanism are
> updated to match; the argument is unchanged. See the [Rust facts guide](../../../docs/guides/rust-facts.md).

## Why This Exists

SpecForge compiles human intent into a validated typed entity graph. `@gsd/core` gives that graph its vocabulary: a
project, its requirements, milestones, phases, plans and the truths a plan must make hold. But a graph of declared
intent without proof of implementation is a wish list. The graph needs to know what is tested, what passes, and what
is broken.

The Rust packs close the loop. They bridge the gap between what the spec says the system should do and what the test
suite proves it actually does. Rust was the first language SpecForge integrated, and it set the pattern for every
integration that followed.

This document is the vision for that integration. Not a roadmap. Not a technical specification. A statement of
conviction about what the Rust integration must be, why it matters, and what world it helps build.

---

## The Traceability Loop

Rust's compiler is the best static verifier in mainstream systems programming. Borrow checker, lifetime analysis, exhaustive pattern matching, trait coherence — by the time `cargo build` succeeds, entire categories of bugs are structurally impossible. This is precisely why traceability matters *more* for Rust, not less.

The bugs that survive `rustc` are behavioral. The function compiles, the types align, the lifetimes check out — and it returns the wrong answer. The retry policy compiles with exponential backoff but caps at the wrong ceiling. The event handler compiles with the correct signature but swallows errors silently. The parser compiles against the grammar but rejects valid input on an edge case.

Rust's type system creates a false summit. Teams that climb it feel safe. They shouldn't. The gap between "compiles" and "correct" is where every production incident lives, and it is exactly the gap that spec traceability closes.

### A thread, not a checkbox

Traceability is not binary. A requirement is not "tested" or "untested." `@gsd/core` follows each requirement's
thread and computes how far it reaches, in the requirement's `proof` field:

**Declared.** A requirement exists in a `.spec` file and sits in a phase. This is intent. Someone thought hard enough
about refunds to write "A refund returns the whole amount paid." Zero proof that anything works. But this alone is
valuable — an agent reading this spec knows what the system *should* do, which is more than a codebase with no specs
provides.

**Named.** A test says which requirement it proves: `#[specforge_test(requirement = "PAY-02")]`. Someone connected
intent to implementation, in the test itself, where the link can't rot when files move. But a link is still a claim,
not evidence — the test might be `#[ignore]`d, or never run in CI.

**Run.** `specforge collect` runs nextest and records every test's last status as a `@code/core` fact. Now we know
which named tests ran, and which requirements no test names at all.

**Passing.** Of the tests that ran, some pass and some fail. The graph now carries proof: one requirement is
`proven`, one `failed`, one has `no_test`. Three requirements, three different states, three different actions
required.

Each level is a strict subset of the one before it. Everything passing was run. Everything run was named. Everything
named was declared. But the converses are all false, and the gaps between levels are where the work lives. With plans
and a git history, the thread reaches further: a plan's tasks, the commits that did them, and the code items those
commits changed (the requirement's computed `satisfied_by`).

### Compounding value

Each `specforge collect` run records a point-in-time snapshot: which tests ran, which passed, which requirements no test names. That snapshot alone enriches the graph — an agent reading it knows the current state of every requirement, which is more than any amount of source code scanning provides.

The facts are filed under the commit they were collected at. New requirements get added over time, and each
collection maps the growing spec surface against the growing test surface. The graph carries the current state of
that mapping — complete, structured, and queryable.

None of the current-state information exists in source code or test files alone. It exists only in the feedback loop between spec declarations and test results. The graph is a memory that the codebase itself doesn't have.

This is the compounding thesis: **traceability data appreciates.** The first collection is overhead. The fiftieth is infrastructure.

### The agent self-correction loop

An AI agent is asked to finish the payments phase. Without traceability, it reads the source code, maybe finds some tests, guesses at intent, and produces a patch. Success rate: the industry baseline of roughly 30%.

With the traceability graph, it reads:

```
$ specforge trace PAY-01 --partial
PAY-01 (proven) (passed) → no plan → no deliverable
$ specforge trace PAY-02 --partial
PAY-02 (failed) (failed) → no plan → no deliverable
$ specforge trace PAY-03 --partial
PAY-03 (no_test) → no plan → no deliverable
```

The agent doesn't start from scratch. It starts from a map with marked safe zones, known hazards, and gaps. It can
fix the failing refund first (highest confidence fix), write the missing test for rounding before any claim of
correctness, and leave the proven path alone (risk of introducing bugs exceeds benefit).

Without traceability, every agent interaction is stateless — a fresh attempt against an opaque codebase. With traceability, every interaction builds on every previous one. The graph carries forward what worked, what failed, and what was never tried.

**This is what "traceability is a feedback loop, not a report" means in practice.** It is not a dashboard for humans to glance at quarterly. It is a structured memory that makes every subsequent AI interaction more accurate than the last.

---

## The Developer Journey

### Five minutes to proof

A Rust developer finishes reading a blog post about SpecForge. They are skeptical. They have seen traceability tools before — heavyweight, enterprise, requiring months of buy-in before delivering anything. They give it five minutes.

```bash
cd payments
specforge init --extensions @gsd/core
```

A `specforge.json` file appears. `init` finds the `Cargo.toml` and enables the Rust packs beside `@gsd/core`:

```json
"extensions": [
  "@specforge/checks",
  "@gsd/core",
  "@code/core",
  "@rust/cargo",
  "@rust/source",
  "@rust/test"
]
```

The developer writes what the service must do — something real from their codebase:

```spec
requirement PAY-01 "Reject a bad amount" {
  text     "A payment of zero or less is refused"
  category "Payments"
  tier     v1
}

requirement PAY-02 "Refund in full" {
  text     "A refund returns the whole amount paid"
  category "Payments"
  tier     v1
}

requirement PAY-03 "Round to the currency" {
  text     "An amount is rounded to its currency's precision"
  category "Payments"
  tier     v1
}

milestone v1.0 "Payments 1.0" {
}

phase 01 "Validation" {
  milestone        v1.0
  slug             "validation"
  goal             "Payments are validated and refunded"
  requirements     [PAY-01, PAY-02, PAY-03]
  success_criteria ["A bad amount is refused", "A refund is whole"]
}
```

They already have tests for this. Nobody remembers which requirement each test covers. The developer renames nothing.
They add one dev-dependency, `specforge-test`, and in place of `#[test]` they say what each test proves:

```rust
#[specforge_test(requirement = "PAY-01")]
fn rejects_a_negative_amount() {
    assert!(validate_payment(-100).is_err());
}
```

One attribute is the only ceremony. They run:

```bash
specforge collect            # runs cargo-nextest once they approve the command
specforge trace PAY-03 --partial
```

And there it is. Two requirements have a test that names them. One does not. `PAY-03 (no_test)` stares back at them
in the terminal, impossible to ignore.

That is the moment. Not when they installed the tool. Not when they wrote the spec. The moment they saw a gap they did not know existed — in a codebase they thought they understood — in under five minutes.

### Progressive enhancement without rewrites

The journey from a first attribute to a checked plan is a gradient, not a migration.

**Day 1: One attribute.** The developer adds one dev-dependency, `specforge-test`, and writes
`#[specforge_test(requirement = "PAY-01")]` instead of `#[test]` — or above `#[tokio::test]`, `#[rstest]`,
parameterized tests, property tests. The proc macro composes: it registers the test itself, and defers to a runner
attribute that already does.

**Day 7: Plans and truths.** The phase gets a plan, and the plan the truths it must make hold. A test names a truth
the same way it names a requirement, and an explicit truth is verified by a passing test that names it.

**Day 30: CI gates.** Two lines in GitHub Actions:

```yaml
- run: specforge collect --yes
- run: specforge check --strict
```

**Day 90: Living documentation.** Every requirement's thread is in the graph on every PR. Reviewers see which
requirements the PR moves, and which tests it turns red.

At no point does the developer rewrite anything. Day 1 annotations still work on day 90. Each phase adds capability on top of the last. The migration cost between phases is zero because there is no migration — only addition.

### Team adoption path

SpecForge does not require organizational buy-in to deliver value. One developer, one spec file, one `specforge collect` — and the value is visible. The path is organic. One developer starts writing requirements for the code they own. A colleague notices in a PR and asks what they are. The colleague writes requirements for their module. A tech lead notices that PRs with proven requirements are higher quality. They propose adding the collect step to CI.

This is not a rollout plan. It is an adoption pattern. The difference matters. Rollout plans have timelines and executive sponsors. Adoption patterns have a first user who found it useful and a second user who saw the first user's results. SpecForge bets on the latter because that is how every enduring developer tool has spread.

---

## Agents That Know What's Tested

### The blind agent problem

Today, every AI coding agent starts blind.

Ask an agent to fix `create_user`. It opens the source file. It reads the function signature, the imports, maybe some comments. It scans surrounding files for context. It consumes 40,000 tokens on discovery alone — and still does not know the answer to the only question that matters: what is this function supposed to do, and which parts of that contract are already verified?

The agent does not know that `create_user` serves three requirements. It does not know that two of them have passing tests. It does not know that the third — email uniqueness — has a failing test in `tests/user.rs`. It does not know any of this because none of it is structured.

So the agent guesses. Maybe it gets the email validation right. Maybe it breaks the password hashing that was already working. Three round-trips to accomplish what should have been a single, targeted fix.

This is not a model quality problem. GPT-5 will not fix it. Claude 7 will not fix it. The problem is structural: the agent lacks a compiled, validated representation of what the code is supposed to do and how much of that contract is currently fulfilled. No amount of intelligence compensates for missing information.

### The informed agent

Now consider the same task with Rust traceability data in the graph.

The agent runs `specforge query <requirement> --depth 1` and receives a structured response: the requirement, its
computed `proof`, the phase that holds it, and every test that names it, each with its file, its binary and its last
status. The fields of the test `rust:payments#tests::rejects_a_negative_amount`:

```json
{"binary":"payments","file":"src/lib.rs","name":"rejects_a_negative_amount","names":["PAY-01"],"package":"payments","status":"passed","suite":["tests"]}
```

The agent does not touch what is proven. It reads the failing test, reads the requirement that defines the expected
behavior, and produces a targeted fix. One round-trip. One fix. Nothing broken.

The graph does not make the agent smarter. It makes the agent informed. Intelligence without information produces hallucinations. Intelligence with structured, validated, up-to-date information produces correct results.

### Token efficiency

Context windows are finite. Every token spent on discovery is a token not spent on reasoning.

A blind agent understanding the test state of twenty requirements consumes 40,000-60,000 tokens on file scanning. The
same agent with graph access runs one query per requirement, or one `specforge trace` of the phase. The payload fits in
a few thousand tokens. Complete — no missed files, no misinterpreted names, no discovery overhead.

Token efficiency is agent efficiency. Agent efficiency is first-attempt accuracy. First-attempt accuracy is the entire point.

---

## The First of Many

The Rust packs are not just a plugin. They are the canonical answer to the question: how does a language-specific
integration work in the SpecForge ecosystem? The JavaScript packs (`@javascript/source`, `@javascript/node-test`,
`@javascript/vitest` and the rest) follow the same pattern, and every later language will.

### Rust as the reference implementation

Rust's test infrastructure is among the most constrained. libtest has no reporter plugin API. `#[test]` is a compiler lang item that cannot be hooked. JSON output has been unstable since 2018. Multiple test binaries fragment results across a workspace.

If the SpecForge integration model works cleanly under these constraints, it works everywhere. Python's pytest has rich plugin hooks. TypeScript's vitest has custom reporters. Go's `testing` package emits structured JSON natively. Every one of these is strictly easier than Rust.

This is why Rust goes first. Not because it is the most convenient target, but because it is the hardest. A pattern forged against Rust's constraints will never break against Python's flexibility.

The reference implementation establishes four things that every subsequent integration must provide:

1. **Packs that read the project:** its manifests into `package` facts, its source into `item` facts, each run of
   its test runner into `test` facts. The user runs `specforge collect` — detection picks the packs — and the facts
   land in the graph.
2. **An annotation mechanism** (proc macro, a tag in the test's name, decorator) that explicitly names the entity a
   test proves.
3. **One id per test**, the runner's own, shared by the source reader and the runner pack, so the link read from the
   source and the status read from the report meet on the same fact.
4. **No test paths in `.spec` files.** Linkage lives in the tests, so it survives refactors.

### One fact schema

`@code/core` is language-agnostic by design. A Rust project produces the same `test` facts as a JavaScript project:
an id, a file, a package, the entities the test names, its last status. It does not care whether the runner was
cargo-nextest, `node --test` or vitest.

**The fact schema is the contract, not the collection mechanism.** Collection is language-specific and messy, so each
runner gets its own small pack that runs it and maps its native report. What comes out the other side is clean,
uniform, and universal. A polyglot monorepo with two languages runs both runners; `specforge collect` records their
facts in one graph. A requirement's `proof` does not know or care which language produced which result.

### Linkage lives in the test

Spec files carry no test paths: a path in a `.spec` file rots the moment a test moves, so linkage lives in the test
itself. The annotation varies by language:

| Language   | How a test names its entity |
|------------|-----------------------------|
| Rust       | `#[specforge_test(requirement = "PAY-01")]`, read by `@rust/source` |
| JavaScript | a `[gsd:<id>]` tag in the test's name, read by `@javascript/node-test` and the JUnit packs |

Each is the idiomatic way to attach metadata in its language. The pattern is the same; the syntax respects each ecosystem's conventions.

### The polyglot future

A team with a Rust backend and a TypeScript frontend enables both `@rust/test` and `@javascript/node-test`.
`specforge collect` runs both and records their facts in one graph. One thread per requirement. One CI gate. The
backend team and the frontend team see the same spec graph and prove the same requirements.

This is not a convenience feature. It is the architectural consequence of making the fact schema language-agnostic. The moment you decouple the schema from the collection mechanism, polyglot traceability becomes free.

---

## Rust-Native by Design

### Working WITH Rust, not against it

Every design choice respects Rust's constraints. No unstable features required. No custom test harness. No `build.rs` magic. The proc macro composes with existing test attributes. The collection reads nextest's own JUnit report.

The Rust integration requires zero unstable features. It does not require nightly. It does not replace `cargo test` or
`cargo-nextest`. It provides a proc macro that takes the place of `#[test]` and says which spec entity each test
proves; `@rust/source` reads that attribute from the source, and `@rust/test` reads each test's status from nextest's
JUnit report. The integration is a thin observation layer over machinery that already works.

### The proc macro philosophy

`#[specforge_test(requirement = "PAY-01")]` replaces `#[test]`: it registers the test and links it in one attribute, so the two can't drift apart (ADR 0002). Next to a runner attribute it steps aside. This is how Rust works. `#[tokio::test]` wraps to provide an async runtime. `#[rstest]` wraps for parameterized fixtures. `#[traced_test]` wraps for tracing output. Each is a layer, not a takeover. They compose because none claims ownership of the test lifecycle.

SpecForge's macro is one more layer, and the link it carries is read without running anything: `@rust/source` parses
the file with SpecForge's own parser, finds the attribute, and records the named entity in the test item's `names`.

### Minimal dependency footprint

`specforge-test` is a dev-dependency only: it never reaches a release build. Rust developers are allergic to bloated
dependency trees. This one earns its weight.

### Workspace-aware by default

`@rust/cargo` reads every `Cargo.toml` with cargo's own manifest model, workspace inheritance included, and
`@rust/test` runs nextest over the whole workspace. A test's id is nextest's binary id and test path, so one crate or
fifty crates, the pipeline is identical. Workspace complexity is invisible to the user.

### What we do NOT do

No custom test harness. No unstable features. No `build.rs` injection. No nightly requirement. No reimplementation of `cargo test`. No mandatory runtime. The boundary is clear: SpecForge observes your tests and maps them to your specs. It does not modify your tests or replace your test infrastructure. When `specforge collect` runs nextest, it runs exactly the command the pack declares, after you approve it — your runner, your config layered under its own, your output. The line does not move.

---

## CI That Validates Intent

A green build means tests pass. It says nothing about whether those tests cover what you specified.

A project can have 100% code coverage — every line executed, every branch taken — and no proven requirement. Every requirement in the `.spec` files can be unproven. The build is green. The graph is red. Nobody knows because nobody is checking.

### The two-stage pipeline

**Stage 1: Test Execution and Collection** (`specforge collect --yes`) — Expensive. Compilation and tests take
minutes. The command that runs is the one `@rust/test` declares.

**Stage 2: Spec Validation** (`specforge check --strict`) — Under one second. Validates references, detects orphans,
checks graph consistency, and runs `@gsd/core`'s rules over the requirements and plans with the facts just collected.

Expensive work first, then the cheap gate that reads it.

### Proof as a first-class metric

"Every v1 requirement is proven" is a stronger statement than "87% of lines were executed." The first tells you that what you said the system should do has been verified. The second tells you that 87% of your code was touched during testing — which includes error handlers, logging statements, and utility functions. Both metrics matter. But requirement proof is the one that answers the question stakeholders actually ask: "does the system do what we said it should do?"

---

## An Extension, Not a Feature

### Why Rust knowledge does NOT belong in the compiler core

It would take an afternoon to hardcode Rust collection into the CLI. It would also be the first crack in the architecture. The moment Rust-specific logic enters the compiler core, the compiler knows something about a language. These are facts about Rust, not facts about specification graphs. They do not belong in the core.

There is no "pragmatic Phase 1" exception. `specforge collect` is generic: it asks the enabled packs for their
collectors, runs the command a collector declares (only after the user approves it for the project), and passes the
report to the collector's pure Wasm export. Every fact about Rust — the manifests, the module tree, the command, where
the report lands, how to read it — lives in the Rust packs. The core knows none of it.

### The pack pattern

Each Rust pack is small by design. `@rust/cargo` declares one collector that reads manifests and runs nothing.
`@rust/source` declares one that walks each target's module tree. `@rust/test` declares one with the file that
selects it (`Cargo.toml`), the command (`cargo-nextest nextest run --workspace ...`), the config file it writes, the
report location, and a pure function that maps the JUnit report to `test` facts. None declares an entity kind: the
kinds are `@code/core`'s. They sit at the boundary between a language ecosystem and the SpecForge graph.

The host runs the command; the pack only reads bytes. The fact schema is a contract. The pack honors one side. The core honors the other. Neither reaches across.

### Peer composition

`@rust/test` requires its peers, and `specforge add @rust/test` enables them:

- **`@rust/source`** reads each test's item and the entity its attribute names
- **`@rust/cargo`** gives the items their packages
- **`@code/core`** declares the fact kinds and checks every reference a spec writes to them

`@gsd/core` takes `@code/core` as an optional peer: loaded, a requirement's computed values read the collected tests.
The runner produces data; the extensions give that data meaning in the graph — clear inputs, clear outputs, no shared
mutable state.

### Commands stay generic

The core CLI contains structural graph operations — `init`, `check`, `export`, `query`, `trace`, `format`, `stats`, `analyze` — and `collect`, which is generic in the same way `analyze` is: `analyze` runs whatever passes extensions contribute, `collect` runs whatever collectors they contribute. Neither knows a language.

This follows Principle 2 exactly. Terraform's core has `init`, `plan`, `apply`, `destroy` — structural operations on
infrastructure state. All cloud knowledge lives in providers. All test-runner knowledge lives in the packs.
`specforge collect` with no argument matches each collector's detection files (`Cargo.toml` → the Rust packs,
`package.json` → the JavaScript ones) and runs every collector the project uses; `--runner` picks one.

### Separate release cycle

The proc macro crate evolves independently of the compiler. When `custom_test_frameworks` stabilizes, the Rust packs update. The compiler does not know this happened. When a new test runner appears, it gets its own pack. The compiler does not know this happened. The compiler's release cycle is governed by graph protocol evolution, not by the release schedules of `rustc` or `cargo`.

### The extension test

Principle #7's test: "Could this be an extension instead?" Apply it: does it require changes to the parser grammar? No. The graph engine? No. The resolver? No. The validator? No. Every answer is no. The extension boundary is not a compromise — it is the natural boundary.

If tomorrow someone builds Zig packs, they follow the same pattern. Zero compiler changes. That ordinariness is the point.

---

## Start Where You Are

### Low-friction entry

One dev-dependency, one attribute in place of `#[test]`, one `specforge collect`. No custom harness, no build script, no nightly.

### The spectrum of precision

A test can name the requirement it covers, or a truth of the plan that delivers it. Critical requirements get
explicit truths a named test must keep passing; the rest can start coarse. No all-or-nothing.

### Retroactive adoption

An existing Rust project with 500 tests can adopt SpecForge without renaming anything. Write a few .spec files, swap `#[test]` for `#[specforge_test(...)]` on the tests that prove them, run `specforge collect`. The existing tests gain traceability without changing what they test.

### The ratchet

Teams start with a handful of proven requirements. Each sprint, they add a few more. A requirement once proven that
turns red shows up as `failed` on the next collect. Regression is visible. Progress is durable. This is how real
adoption works — not a mandate from above, but a rising floor, enforced by CI, driven by the natural rhythm of
development.

### One file is enough

A single `spec/requirements.spec` file with three requirements already gives an AI agent more information than 20 pages of README. The minimum viable spec is tiny. The maximum is unbounded.

---

## What Nobody Else Does

### The six-layer moat

No existing tool provides all six capabilities:

1. A specification language with compiler validation
2. Requirements, plans and truths as checked entities in the spec
3. Linkage from spec entities to actual tests, written in the tests
4. Consumption of test results for pass/fail proof
5. A traceability thread per requirement (declared → named → run → passing)
6. Designed for AI agent consumption

TRLC gets layer one. Serenity BDD gets layers four and five. Allure gets layer four. DOORS/Jama/Polarion cover layers one through five, behind a GUI, behind a six-figure contract. No tool provides all six. SpecForge does.

### The feedback loop advantage

Allure produces beautiful reports. And they are endpoints. They do not feed back into anything. SpecForge's traceability feeds back into the graph, making the next agent task more accurate. Reports do not compound. Feedback loops do.

### Developer-first, not enterprise-first

DOORS costs $10,000 per seat. Polarion requires a dedicated administrator. SpecForge is one binary. No account. No license key. A developer can go from zero to a validated spec graph in sixty seconds, alone, without asking anyone for permission.

### The standard play

The fact schema is open. If a new Rust test framework writes JUnit, a pack reads it. The moat is the standard, not the tool. Ten compilers producing the same graph schema is success. The value is in the shared contract that an ecosystem forms around.

---

## Strengthening the Standard

### Test traceability as a graph primitive

Every entity in the graph has two kinds of relationships: structural and operational. Structural relationships describe intent — a requirement sits in a phase. Operational relationships describe reality — a requirement has four tests, three pass. Both belong in the graph because agents need both to do their jobs.

A test's `names` edge and its status are not metadata. They are graph state. An agent reading the graph sees them the
same way it sees edge labels and field values — as structured, typed, queryable data.

### Multi-language graph consistency

A polyglot project's graph holds Rust tests and JavaScript tests. Both are the same `test` kind with the same fields. Both reach a requirement the same way. The graph schema doesn't know or care about the source language. This is what a standard means.

### The network effect

Every language pack that produces `@code/core` facts makes every other pack more valuable. Every AI agent that learns to read test facts from the graph benefits from all language integrations simultaneously. The flywheel accelerates with each new integration.

The graph without test facts is a blueprint. The graph with them is a living system. Standards win when they describe living systems.

---

## What This Is NOT

**Not a test framework.** `cargo test` and `cargo-nextest` run tests. SpecForge's compiler never executes anything; `specforge collect` runs the one command `@rust/test` declares, after you approve it, and reads the results. The boundary is absolute.

**Not a code coverage tool.** Requirement proof and code coverage are orthogonal. Both matter. Both should be measured. They answer different questions. The Rust test pack measures proof — "did we test what the spec says?" — not code coverage — "did our tests touch all the code?"

**Not a Rust framework.** The Rust packs do not change how you write Rust code, structure your crates, or organize your tests. They observe what you already do and map it to your specifications.

**Not the last language integration.** It is the first. And the pattern it establishes — packs that read the project, an in-test annotation, one fact schema — scales to every language an AI agent will ever need to understand.

---

*The Rust packs close the loop between what the spec says and what the tests prove. The graph remembers. The agent reads. The system improves. Every test run makes the next agent task more accurate. This is not a feature. It is the mechanism by which structured intent becomes verified reality.*
