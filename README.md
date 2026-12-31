<p align="center">
  <img src="assets/readme/hero.svg" width="100%" alt="SpecForge. Turn your team's expertise into rules your AI can't skip. AI drafts, SpecForge checks, you sign.">
</p>

<p align="center">
  <a href="#see-it-in-60-seconds">See it in 60 seconds</a> ·
  <a href="#the-five-parts">How it works</a> ·
  <a href="#what-you-can-build-with-it">What you can build</a> ·
  <a href="docs/README.md">Docs</a>
</p>

**SpecForge turns what your organisation knows into rules your AI can't skip.**

You write down your things, how they link, and the rules they must obey. SpecForge compiles that into one typed,
checked graph. People and AI agents read it and change it through standard protocols (CLI, MCP, LSP), and a
change that breaks a rule is refused, whoever made it.

It works for software specs, product plans, quality procedures, or any field with rules worth checking. SpecForge
doesn't know your field until you install an extension that teaches it.

## The problem

AI can now do real work: write code, draft a launch plan, prepare a batch record. What it works from is the weak
part.

The knowledge that should guide it sits in places nothing enforces:

- **Documents and specs in prose** (PRDs, Markdown specs, policies, brand guides). An agent can misread a rule
  or skip it, silently. Nothing checks that the document is complete or that its parts agree.
- **Wikis and decks** drift away from reality, and nothing breaks when they do.
- **Traceability** (which requirement has a test, which procedure has an approval, which campaign has a source
  for its claim) is a spreadsheet someone updates by hand, until they stop.
- **Every session starts from zero.** The agent re-reads dozens of files to rediscover what you meant, and still
  guesses.

The more work you give to AI, the worse this gets. It produces faster than anyone can review.

This isn't a problem with the model. It's a problem with where your rules live.

## The idea: hard skills, not soft skills

There are two ways to teach an AI how your organisation works.

A **soft skill** is advice placed in the AI's context: a prompt, a Markdown spec, a policy PDF, a skill file. It
helps, but it's prose. The AI may follow it, or not.

A **hard skill** is a rule a program enforces. The AI can't skip it, because the check fails and says why.

|  | Soft skill<br>prompt, Markdown spec, policy, skill file | Hard skill<br>SpecForge extension |
|---|---|---|
| Lives in | The AI's context window, as prose | A compiler, as code |
| Can the AI ignore it? | Yes, silently | No: the check fails |
| Same verdict twice? | Not always | Always. There's no AI inside |
| Knows what's missing? | No | Yes: broken links, unenforced rules, unproven promises |
| Shared how? | Copied between files | Versioned and installed, like a library |

**SpecForge is an engine for hard skills.** Think of it as a type checker for what your organisation means.

## The five parts

| Part | What it is | In plain words |
|---|---|---|
| **Extensions** | WASM packages that declare entity kinds, their fields and links, the rules that judge them, and commands | The "apps": they teach SpecForge a domain |
| **The graph** | Every entity and link, compiled from small `.spec` files in your repository | The "memory": one source of truth |
| **Validation** | The extensions' rules plus structural checks, on every compile and every edit | The "referee": a change that breaks a rule is refused, whoever made it |
| **Surfaces** | CLI, MCP, LSP with a VS Code extension, and a package registry | The "doors" people and agents come in through |
| **AI models** | Claude or any other agent, driving SpecForge from outside, mostly over MCP | The "brain": bring your own |

<p align="center">
  <img src="assets/readme/extensions.svg" width="100%" alt="Extensions plug into the SpecForge core, which parses, links and checks and knows no domain: the GSD framework, code facts, the Rust packs, the JavaScript packs, value checks, and your own, such as pharma quality, medical devices or safety cases.">
</p>

The core grammar knows five structural words: `spec`, `ref`, `use`, `define`, `defaults`. Every other word in a
spec (`requirement`, `milestone`, `phase`, `decision`, `test`) and every rule ("a v1 requirement sits in exactly one
phase", "a phase has 2 to 5 success criteria") exists only because an extension declares it.

These extensions ship inside the binary, as a starter set:

| Extension | What it declares |
|---|---|
| `@gsd/core` | The GSD spec framework: project, requirements, milestones, phases, plans, tasks, decisions and verification, with GSD's checks as rules |
| `@gsd/import` | Imports an existing GSD project's `.planning/` folder into `spec/gsd/`, once |
| `@code/core` | Facts about your code: packages, items, tests and test runs, coverage, findings, dependencies. `specforge collect` writes them, never you |
| `@rust/*` (cargo, source, test, coverage, lint, deps, api, proof) | Read a Rust project and its tools' reports into `@code/core` facts |
| `@javascript/*` (source, node-test, vitest, jest, playwright, coverage, lint, deps, api) | The same for a JavaScript project |
| `@specforge/checks` | Value checks on fields (a file exists, a digest matches, …), each decided by a cross-industry standard |

Turn one on with `specforge add @code/core`. The full list is in the
[extension inventory](docs/extension-inventory.md). To teach SpecForge your own field, see
[Extending SpecForge](docs/guides/extending-specforge.md) and the [extension SDK](docs/extension-sdk.md).

## What you can build with it

- **Software spec frameworks.** GSD ships as `@gsd/core`: requirements, milestones, phases and plans are checked
  entities instead of Markdown files, and with `@code/core` and a language pack each test names the requirement it
  proves. Methods like BMAD, OpenSpec and SpecKit are a vocabulary plus rules too, so each can become an
  extension; they are not started.
- **Product planning.** Requirements, milestones and phases in one checked roadmap that an agent can report from
  ("which requirement is in no phase?"); the [roadmap example](examples/roadmap/) is one. Personas, channels,
  campaigns and claims can be added with your own extension.
- **Regulated industries.** Pharma (GxP), medical devices, safety cases: procedures, deviations and approvals
  with the rules an auditor expects, in version control and checked in CI. The AI drafts, the rules check, a
  qualified person signs. You write this extension yourself today; none ships yet.
- **Your own domain.** Any business with entities and rules worth checking. SpecForge can be the product you use,
  or the harness the business runs on: extensions as its domain, the graph as its memory, AI models as its
  workers.

The [use cases](docs/vision/use-cases.md) say what works today and what is roadmap for each, and
[examples](examples/README.md) has projects you can run.

## See it in 60 seconds

No agent needed. Install, plan a first release with the GSD vocabulary (`@gsd/core`), then try to break it:

```bash
curl -fsSL https://raw.githubusercontent.com/leaderiop/SpecForge/main/install.sh | sh
mkdir launch-plan && cd launch-plan
specforge init --extensions @gsd/core          # requirements, milestones, phases and their rules
specforge new requirement AUTH-01 "Sign in" --in spec/requirements.spec --tier v1 --category Authentication --text "A user signs in with email and password"
specforge new milestone v1 "First release" --in spec/roadmap.spec --goal "People can sign in"
specforge new phase 01 "Sign-in" --in spec/roadmap.spec --milestone v1 --slug sign-in --goal "A user can sign in" --requirements AUTH-01 --success_criteria "A user signs in with email and password" --success_criteria "A wrong password is refused"
specforge check                                # 0 errors
specforge review                               # Findings: none
```

Each `new` prints the lines it writes. Outside a git repository, `check` also notes `info[I204]`: nothing is
judged against history.

**Now try to break it.** Add a requirement for the next version and leave out its category:

```bash
specforge new requirement AUTH-02 "Reset password" --in spec/requirements.spec --tier v2 --text "A user resets a lost password by email"
```

```text
error[E080]: the edit would leave the project with 1 error it does not have; nothing was written
  error[E006]: requirement 'AUTH-02' is missing required field 'category'
```

The edit is refused and nothing is written: `@gsd/core` says every requirement has a category. Give it one, and the
same edit goes through:

```bash
specforge new requirement AUTH-02 "Reset password" --in spec/requirements.spec --tier v2 --category Authentication --text "A user resets a lost password by email"
```

An agent makes the same edits over MCP, and gets the same refusals. Hand-written files get the same check from
`specforge check`, with a did-you-mean when a name is misspelled.

A reviewer reads. A check resolves. Errors always fail the check; warnings fail it too with
`specforge check --strict`, which is what you run in CI.

## Use it with your agent

**1. Install.** SpecForge is a single binary with no dependencies.

```bash
curl -fsSL https://raw.githubusercontent.com/leaderiop/SpecForge/main/install.sh | sh
```

<details>
<summary>Other ways to install</summary>

```bash
# Homebrew (once the tap is published)
brew install leaderiop/tap/specforge

# Prebuilt binary via cargo-binstall
cargo binstall --git https://github.com/leaderiop/SpecForge specforge-cli

# From source (stable Rust toolchain)
git clone https://github.com/leaderiop/SpecForge && cd SpecForge
cargo install --path crates/surfaces/cli
```

Prebuilt archives for macOS, Linux and Windows are on the [Releases page](https://github.com/leaderiop/SpecForge/releases).

</details>

**2. Create a project.** In a Cargo or JavaScript project, plain `specforge init` finds it and turns on its code
packs (`@code/core` with `@rust/*` or `@javascript/*`), and its test runner when that is cargo-nextest or vitest
(`@rust/test`, `@javascript/vitest`). For jest, Playwright or `node --test`, add the runner yourself:
`specforge add @javascript/jest` (or `@javascript/playwright`, `@javascript/node-test`). For the planning vocabulary
(requirements, milestones, phases), add `@gsd/core`:

```bash
specforge init --extensions @gsd/core
```

This writes a `specforge.json` and a first file in `spec/`, with the packs of the project it finds as well.

**3. Connect your agent.** SpecForge speaks [MCP](https://modelcontextprotocol.io), so any MCP client can read,
query and edit the graph. Use an absolute path:

```bash
claude mcp add specforge -- specforge mcp /path/to/your/project
```

In Cursor, one click adds it for the open project (`${workspaceFolder}`):

[![Add SpecForge to Cursor](https://cursor.com/deeplink/mcp-install-dark.svg)](https://cursor.com/en/install-mcp?name=specforge&config=eyJjb21tYW5kIjoic3BlY2ZvcmdlIiwiYXJncyI6WyJtY3AiLCIke3dvcmtzcGFjZUZvbGRlcn0iXX0%3D)

<details>
<summary>Other MCP clients</summary>

```json
{
  "mcpServers": {
    "specforge": { "command": "specforge", "args": ["mcp", "/path/to/your/project"] }
  }
}
```

</details>

**4. Ask your agent.** For example:

> Write the requirements for the feature I described in `spec/`, then a phase that delivers them. Validate it with
> the SpecForge tools and fix every error before you show it to me.

**5. Read the result yourself.**

```bash
specforge check     # is the graph consistent?
specforge review    # what is still unproven?
```

**6. Link your proof.** For software, each test names the requirement it proves. Follow the
[Rust](docs/guides/rust-facts.md) or [JavaScript](docs/guides/javascript-facts.md) facts guide, then run
`specforge collect`. It asks once before running your test command, records what each test proves, and
`specforge trace` shows each requirement as `proven`, `failed` or `no_test`.

## Do I have to learn a new language?

You'll want to **read** it, because the graph is what you approve. You rarely need to **write** it: your agent
writes and fixes the files, or edits them through `specforge new`, `set` and `link`, and the check tells it when
it's wrong.

It's built to be easy to read. Each block is one thing, with a kind, a name, a title, and fields, like a
filled-in form:

```spec
requirement AUTH-01 "Sign in" {
  text     "A user signs in with email and password"
  category "Authentication"
  tier     v1
}
```

To write specs by hand, start with the [authoring tutorial](docs/guides/authoring-spec-files.md), the
[worked example](examples/todo-app/) and the [roadmap example](examples/roadmap/).

## Surfaces

| Surface | Status | What it's for |
|---|---|---|
| CLI (`specforge`) | Shipped | Check, query, export, typed edits, CI |
| MCP server (`specforge mcp`) | Shipped | AI agents read, query and edit the graph |
| LSP + [VS Code extension](integrations/vscode/) | Shipped | Diagnostics, completion, navigation and formatting while you type |
| Package registry (`add`, `extensions search`, `publish`) | Shipped | Install and share extensions ([trust model](docs/registry-trust.md)) |
| AG-UI | Planned | Agent-driven screens for people who don't use an editor |
| HTTP | Planned | Other applications reading and changing the graph |

Not built yet, so not claimed: connections to outside systems (a CRM, an issue tracker, a quality system), and
proof beyond test results. Extensions are pure WASM today: no files, no network.

## How is this different from…

| You already use | It's good at | What SpecForge adds |
|---|---|---|
| Specs, PRDs and policies in Markdown | Describing intent for people and agents | The same intent as `.spec` files whose structure is checked. Broken references, missing pieces and unproven promises fail the check |
| `CLAUDE.md`, `AGENTS.md` | Working rules for the agent: conventions, commands, style | Nothing to replace. Keep those rules there; what must be true lives in SpecForge |
| Tests | Proving the code does something | Saying *which* promise each test proves, and which promises have no test at all |
| Issue trackers, roadmap tools | Tracking work in progress | A checked model of what must exist and how it links, that an agent can query |
| Requirements and quality tools (DOORS, Polarion, eQMS) | Traceability for regulated teams | Plain text in your repository, checked in CI, readable by agents, extensible by you |
| Generators | Producing code or documents from a model | Nothing. SpecForge never writes your code or your documents. Your agent does, from knowledge SpecForge has checked |

## What SpecForge is not

- **Not an AI.** It makes no model calls. It's a deterministic compiler, written in Rust. The AI is yours.
- **Not a generator.** It checks knowledge. Your agent produces the work.
- **Not a test framework.** Your tests stay in `cargo test` or vitest. SpecForge runs them only after you approve
  the command, and records what they prove.
- **Not only for software.** Software is one of its biggest uses, not its definition.

## Learn more

- **[Vision](docs/vision/README.md)**: why SpecForge exists, its [principles](docs/vision/principles.md), the
  [north star](docs/vision/north-star.md) and the [use cases](docs/vision/use-cases.md).
- **[Authoring tutorial](docs/guides/authoring-spec-files.md)**: writing `.spec` files from zero, with a
  [cookbook](docs/guides/spec-cookbook.md), [best practices](docs/guides/spec-best-practices.md) and
  [troubleshooting](docs/guides/spec-troubleshooting.md).
- **[Extending SpecForge](docs/guides/extending-specforge.md)**: teach it your field, with the
  [extension SDK](docs/extension-sdk.md).
- **[Rust facts](docs/guides/rust-facts.md)** and **[JavaScript facts](docs/guides/javascript-facts.md)**:
  record a project's packages, items and tests, and link tests to the entities they prove.
- **[Quick reference](docs/quick-reference.md)**: every command, entity kind and diagnostic code on one page.
- **[Architecture](ARCHITECTURE.md)**, **[the crate map](crates/README.md)** and **[Contributing](CONTRIBUTING.md)**:
  how SpecForge is built, what each crate owns, and how to work on it.
- **[Documentation hub](docs/README.md)**: everything else.

## License

Licensed under either of [Apache License, Version 2.0](LICENSE-APACHE) or [MIT license](LICENSE-MIT) at your option.
