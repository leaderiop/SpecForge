# todo-app: requirements proven by Rust tests

A small task app, specified as `@gsd/core` requirements, with the Rust tests that prove them attached. Each
test names the requirement it proves; a nextest run of those tests turns each requirement `proven`, `failed` or
`no_test`. For other examples, see the [examples index](../README.md).

Extensions (`specforge.json`): `@specforge/checks`, `@code/core`, `@gsd/core`, `@rust/cargo`, `@rust/source` and
`@rust/test`.

## Layout

```
spec/project.spec    # the spec block and every requirement (FEATURE-01, INVARIANT-01/02, PERFORMANCE-01, TASK-01..03)
spec/decisions.spec  # the decision D-01 (SQLite for local storage)
tests/               # a tiny task model (tests/src/task.rs) and the tests that call it (tests/src/tasks.rs)
junit.xml            # a real nextest run of those tests, its uuid, timestamps and times normalized
```

`junit.xml` is a snapshot, not a run anything repeats: re-record it with `cargo nextest run` when a test is added,
renamed or removed.

## A test names a requirement

```rust
use specforge_test::prelude::*;

#[specforge_test(requirement = "TASK-01")]
fn empty_title_is_rejected() {
    // ...
}
```

A test that proves several requirements stacks one attribute per requirement. A requirement no test names
stays `no_test` (here FEATURE-01 and PERFORMANCE-01).

## Try it

```bash
cd examples/todo-app
specforge check                                        # 0 errors, 0 warnings
specforge collect --runner rust-cargo                  # the crate from tests/Cargo.toml
specforge collect --runner rust-source                 # the tests and the requirements they name
specforge collect --runner rust-test --report junit.xml  # the committed results
specforge export --format graph --kinds requirement    # each requirement's computed `proof`
specforge trace TASK-01 --partial                      # TASK-01's thread: proof, then plan and deliverable
```

`specforge trace TASK-01` alone refuses an incomplete thread: no plan covers these requirements yet, so it
names what is missing and points at `--partial`.

Without `--report`, `specforge collect --runner rust-test` runs nextest itself, after you approve the command
once, and reads the report it writes.
