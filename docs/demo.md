# Demo script

A 12-minute walkthrough of what SpecForge does: knowledge written as a spec,
checked like code, handed to an agent as a small graph, refused when an edit
breaks a rule, and proven by the project's own tests. Steps 1 to 5 run on
`examples/shop`, a shopping cart with one spec file and one Rust file: two
`@gsd/core` requirements, proven through `@code/core` and the Rust packs
(`@rust/cargo`, `@rust/source`, `@rust/test`). Step 6 shows the same engine on
a product launch, `examples/roadmap`, to make the point that SpecForge is not
tied to software. Every output below was recorded from a real run; a long
output is cut at a `…` line, and the project's directory is shortened to
`…/examples/shop`.

## Before the demo

- Install the binary (about 10 minutes): `cargo install --path crates/surfaces/cli`.
- `@rust/test` runs the tests with `cargo-nextest`: have it on the `PATH`.
- Warm the demo crate so the tests don't compile on stage:
  `cd examples/shop && cargo test -q`.
- To show the approval prompt, make sure the project isn't approved yet:
  `specforge grants revoke @rust/test` in `examples/shop`, or run the
  demo with `SPECFORGE_CONSENT_FILE="$(mktemp -d)/consent.json"` (a store directly in `/tmp` is
  refused: another user could write it).
- Start from the committed `examples/shop`: both of its requirements have a
  test, and step 5 adds one that has none.

## 1. The spec (1 minute)

`cd examples/shop` and open `spec/cart.spec`. Point at:

- entities are typed: two `requirement` blocks, each with its `text`, `category`
  and `tier`;
- nothing in the file says whether a requirement is proven: SpecForge computes
  that from the tests;
- `src/lib.rs` holds the cart and three tests, each naming the requirement it
  proves.

## 2. Checked like code (1 minute)

```console
$ specforge check
0 errors, 0 warnings, 0 infos
```

Change `CART-01`'s `tier v1` to `tier v4` and check again:

```console
$ specforge check
[E061] Error: field 'tier' of requirement 'CART-01' is declared enum (v1, v2, out_of_scope), but was given v4
    ╭─[ spec/cart.spec:16:12 ]
    │
 16 │   tier     v4
    │            ─┬
    │             ╰──
    │
    │ Help: use one of: v1, v2, out_of_scope
────╯
1 error, 0 warnings, 0 infos
  E061 (1)
```

Undo the typo. `specforge format` keeps the files in one layout.

## 3. What an agent gets (2 minutes)

```console
$ specforge export --format context
{"schema_version":"1.0.0","nodes":[{"id":"CART-01","kind":"requirement","title":"An item enters the cart once","fields":{"category":"Cart","proof":"not_run","status":"pending","text":"Adding a named item puts it in the cart once; an empty name is refused","tier":"v1"},"computed":["proof","status"]},{"id":"INVARIANT-01","kind":"requirement","title":"An item is in the cart at most once","fields":{"category":"Invariant","proof":"not_run","status":"pending","text":"Adding a name already in the cart is refused: every item name is in the cart at most once","tier":"v1"},"computed":["proof","status"]},{"id":"shop","kind":"spec","title":"shop","fields":{"version":"0.1.0"}}],"edges":[]}
```

About 700 bytes for the whole project: every entity's fields, with `proof` and
`status` marked as computed, instead of an agent reading files to reconstruct
them. `proof` is `not_run`: no test has run yet.

A person who signs the specification reads a document, not JSON.
`specforge export --format markdown` writes one section per entity:

```console
$ specforge export --format markdown
# Specification

3 entities.

## requirement `CART-01` — An item enters the cart once

`spec/cart.spec:13`

**Fields**

| Field | Value |
|---|---|
| text | Adding a named item puts it in the cart once; an empty name is refused |
| category | Cart |
| tier | v1 |
| proof | not_run *(computed)* |
| status | pending *(computed)* |
…
```

An edit goes through the same checks before anything is written, and a
computed field cannot be written at all:

```console
$ specforge set CART-01 tier v4
error[E080]: the edit would leave the project with 1 error it does not have; nothing was written
  error[E061]: field 'tier' of requirement 'CART-01' is declared enum (v1, v2, out_of_scope), but was given v4
    help: use one of: v1, v2, out_of_scope
$ specforge set CART-01 proof proven
error[computed_field]: 'proof' of requirement is computed by a pass of @gsd/core and is never written
```

An agent editing over MCP gets the same refusals. With Claude Code:
`claude mcp add specforge -- specforge mcp $PWD`, then ask "which requirements
does the cart have, and which are proven?". The agent answers from the graph
through SpecForge's MCP tools.

## 4. Proven by the tests (3 minutes)

Open `src/lib.rs`: each test names the requirement it proves.

```rust
#[specforge_test(requirement = "CART-01")]
fn rejects_an_empty_name() { ... }
```

```console
$ specforge collect
@rust/test wants to run this command in …/examples/shop:
  cargo-nextest nextest run --workspace --no-tests=warn --tool-config-file specforge:{config} --profile specforge
and runs in the caller's environment less credentials (reads CARGO_*,RUSTUP_*,RUSTC,RUSTC_*,RUSTFLAGS)
and takes a filter as -E {filter}
and reports to .specforge/reports/rust-test.xml, which it reads as {report}; a file there is replaced
and writes .specforge/reports/rust-test.nextest.toml, which it reads as {config}:
  [profile.specforge]
  fail-fast = false
  
  [profile.specforge.junit]
  path = "{report}"
  store-success-output = false
  store-failure-output = false
Allow it for this project? [y/N] y
…
rust-test: 6 fact(s) stored, no test results (1 report file(s) read)
I214: collector 'rust-source' read 1 source files: 1 parsed, 0 from the syntax cache
report unchanged
```

SpecForge never runs anything by itself: the runner pack declares the command,
and you approve it once per project (`specforge grants` lists what each
extension may do). The tests and their runs are now facts in the graph:

```console
$ specforge trace CART-01 --partial
CART-01 (proven) (passed) → no plan → no deliverable
$ specforge trace INVARIANT-01 --partial
INVARIANT-01 (proven) (passed) → no plan → no deliverable
```

`proof` is `proven`: a passing test names the requirement. The rest of the
thread (the plan and the deliverable that carry it) is what a `@gsd/core`
project adds as it plans its phases; the shop has none, so `--partial` prints
what there is.

## 5. Close the gap (2 minutes)

Add a requirement nothing tests yet:

```console
$ specforge new requirement CART-02 "The cart keeps the order items were added in" --text "Listing the cart gives the items in the order they were added" --category Cart --tier v1 --in spec/cart.spec
--- spec/cart.spec
+++ spec/cart.spec
@@ -15,3 +15,9 @@
   category "Cart"
   tier     v1
 }
+
+requirement CART-02 "The cart keeps the order items were added in" {
+  text     "Listing the cart gives the items in the order they were added"
+  category "Cart"
+  tier     v1
+}
wrote 1 file(s)
$ specforge collect
…
     Summary [   0.008s] 3 tests run: 3 passed, 0 skipped
…
$ specforge trace CART-02 --partial
CART-02 (no_test) → no plan → no deliverable
```

The spec promises the order; no test proves it. Add the test at the end of the
`tests` module:

```rust
#[specforge_test(requirement = "CART-02")]
fn keeps_the_order() {
    let mut cart = Vec::new();
    add(&mut cart, "pear").unwrap();
    add(&mut cart, "apple").unwrap();
    assert_eq!(cart, ["pear", "apple"]);
}
```

```console
$ specforge collect
…
        PASS [   0.008s] (4/4) shop tests::keeps_the_order
────────────
     Summary [   0.008s] 4 tests run: 4 passed, 0 skipped
…
I209: facts are filed under 'e0544d912ccaaf036d434257b534e1483d2a3732-dirty': the tree has changes git does not hold at HEAD
  hint: commit, then collect again, to file them under the commit
report unchanged
$ specforge trace CART-02 --partial
CART-02 (proven) (passed) → no plan → no deliverable
```

Every requirement is backed by a passing test. A failing test turns the
requirement's `proof` to `failed`; I209 says the facts belong to an uncommitted
tree until you commit and collect again.

## 6. Same engine, another field (2 minutes)

Nothing above is built into SpecForge: `requirement`, `proof` and the
requirement thread come from `@gsd/core` and `@code/core`. Without a code pack,
`@gsd/core` holds a product launch: `examples/roadmap` is a desk lamp's
requirements, milestone, phases and decisions, with no code.

```console
$ cd ../roadmap
$ specforge check
0 errors, 0 warnings, 0 infos
$ specforge trace SALES-01 --partial
info[I210]: route 'gsd/requirement-thread' skips annotation 'status' of the start: kind 'test' is not loaded
  = help: install it with: specforge add @code/core
info[I210]: route 'gsd/requirement-thread' skips step 'item': kind 'item' is not loaded
  = help: install it with: specforge add @code/core
SALES-01 (not_run) → no plan → no deliverable
```

The same rules guard this field. Take the requirement out of the phase that
delivers it, and the edit is refused before anything is written:

```console
$ specforge unlink 03 requirements SALES-01
error[E080]: the edit would leave the project with 1 error it does not have; nothing was written
  error[gsd/E101]: requirement 'SALES-01' is in no phase
    help: add 'SALES-01' to the requirements of the phase that delivers it
```

## Afterwards

`git checkout examples/shop/spec/cart.spec examples/shop/src/lib.rs` restores
the shop for the next run.

## Keep out of a demo (for now)

- Windows: not verified yet.
- pytest projects: no runner pack yet (cargo-nextest, vitest, jest, Playwright
  and `node --test` are supported).
- A browser screen for business users, or a live connection to a CRM or a
  quality system: neither exists yet (AG-UI and HTTP surfaces are planned).
- Proof other than test results (a signed review, an executed procedure):
  future work.
