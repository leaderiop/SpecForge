# Examples

SpecForge turns what an organisation knows (its things, how they relate, the rules they must obey)
into one typed, validated graph. Extensions teach it a domain. These projects show the same engine
on different domains. Each one compiles with zero errors.

| Example | Domain | Extensions | What it shows |
|---|---|---|---|
| [todo-app](todo-app/) | software product | `@specforge/checks`, `@gsd/core`, `@code/core`, `@rust/cargo`, `@rust/source`, `@rust/test` | a task app specified as requirements, with Rust tests that name the requirement each proves and their results collected back into the graph |
| [shop](shop/) | software (minimal) | `@specforge/checks`, `@gsd/core`, `@code/core`, `@rust/cargo`, `@rust/source`, `@rust/test` | the smallest loop: two requirements and the Rust tests that name them |
| [roadmap](roadmap/) | product launch | `@specforge/checks`, `@gsd/core` | a team launching a desk lamp: requirements, a milestone and its phases, decisions, a discussion and a verification; no code |
| [marketing](marketing/) | marketing | a custom `@example/marketing` extension | a domain no shipped extension covers, taught by a project's own extension |

## Run one

Build the CLI from this repository, then run it from the example's folder:

```bash
cargo build --release -p specforge-cli
cd examples/roadmap
../../target/release/specforge check      # 0 errors, 0 warnings
../../target/release/specforge stats      # entity and edge counts
../../target/release/specforge trace SALES-01 --partial
```

Every project has the same layout: a `specforge.json` naming its extensions, a `spec/` folder of
`.spec` files and a `.gitignore` for the files SpecForge writes.
