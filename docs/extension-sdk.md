# Extension SDK

> The SDK is `crates/runtime/extension-sdk`: a `ContributionsBuilder` you fill in a `Contributions` impl, the
> `#[extension]` attribute that names the extension, and `component_guest!`, which serves it as a `wasm32-wasip2`
> component exporting the `specforge:bridge` world. The working example is `fixtures/greet-extension/`, built in
> CI and pinned by `crates/runtime/component/tests/greet_sdk.rs`.
>
> `call(name, export-name, input) -> result<list<u8>, string>` dispatches `__handshake` / `__describe` from the
> builder, every declared surface and operation to the handler declared with it, and any other export name to the
> guest's `handler`. A guest reaches an effect only through the `specforge:host` ports: see
> [Capabilities and host ports](#capabilities-and-host-ports).

## Overview

An extension is how SpecForge learns a domain: it declares the entity kinds a project may write, their fields
and links, the rules they must obey, and the commands and MCP tools that answer questions about them. The
compiler itself knows none of these; the builtin extensions (`@gsd/core`, `@code/core`, the `@rust/*` and `@javascript/*`
packs and `@specforge/checks`) are written with this same SDK. For the method of
designing a domain before writing one, see [Model your domain](guides/model-your-domain.md).

An extension is a Rust crate compiled to `wasm32-wasip2`, depending on `specforge-extension-sdk` alone (`component_guest!` brings its own bindings).
The SDK provides:

- **Protocol types** -- re-exported from `specforge-protocol-types`, shared with the host
- **One attribute**, `#[extension]`, which names the extension
- **Builders** that declare every contribution with the handler that answers it
- **`component_guest!`**, which serves the declaration as a wasip2 component
- **`testing`** -- a runtime-free mock host
- **`host`** -- the five `specforge:host` ports a command, an MCP tool or resource and a collector may call (see [Capabilities and host ports](#capabilities-and-host-ports))

There are no hand-written JSON manifests and no export registration: the declaration the builder builds is what the
host loads and what `specforge publish` uploads (ADR 0012).

## Extension Structure

An extension is a standalone Rust crate with its own `Cargo.toml`, anywhere on disk; `specforge extension init`
scaffolds one:

```
my-ext/
  Cargo.toml          -- cdylib, depends on specforge-extension-sdk
  .cargo/config.toml  -- pins wasm32-wasip2
  src/
    lib.rs            -- the Contributions impl and component_guest!
```

The builtin extensions live in this repository's `extensions/` directory: `checks` (`@specforge/checks`), and the
family packs at `extensions/<family>/<pack>` (`code/core` is `@code/core`, `rust/test` is `@rust/test`,
`javascript/vitest` is `@javascript/vitest`, ...); `@gsd/core` lives in `gsd/core`. Each keeps its declaration in
`src/` and its committed build in `wasm/`.

### Cargo.toml

```toml
[package]
name = "my-ext"
version = "1.0.0"
edition = "2024"

[lib]
crate-type = ["cdylib"]

[dependencies]
specforge-extension-sdk = "0.3.0"
```

That is an outside author's crate. `specforge extension init` writes this dependency line, in a crate that
is a workspace of its own (`[workspace]`), so it builds inside another cargo workspace. A builtin in
`extensions/` names the SDK by path instead, `../../` up from `extensions/checks` and `../../../` up from a family
pack such as `extensions/rust/test`:

```toml
specforge-extension-sdk = { path = "../../../crates/runtime/extension-sdk" }
```

### Building against an unreleased SDK

A specforge built after its last release names an SDK version crates.io does not have yet, and
`specforge extension build` says so (E040). Build against the SDK of the checkout that specforge was built from,
in a `.cargo/config.toml` beside the crate or in any directory above it:

```toml
[patch.crates-io]
specforge-extension-sdk = { path = "/path/to/SpecForge/crates/runtime/extension-sdk" }
```

The crate's `Cargo.toml` stays as `extension init` wrote it, so it builds against crates.io unchanged once that
version is released. The patch applies only to the version the crate names; this is how the repository's own test
builds a scaffold.

### Compile Target

Extensions compile to `wasm32-wasip2`:

```bash
cargo build --target wasm32-wasip2 --release
```

The output `.wasm` file is what the host loads at runtime. `specforge extension init` scaffolds a
`[profile.release]` (opt-level `z`, fat LTO, one codegen unit, strip) that makes it about half the default size;
stripping drops function names from trap frames, so remove the table to debug.

## Authoring Experience

You describe what the extension contributes with the builder, each contribution with the function that answers it. The SDK serves `__handshake` and `__describe` from the declaration and routes every declared export (`cmd__*`, `mcp__*`, `__pass_*`, `collect__*`, `validate__*`, the migration hook) to its handler.

### Complete Example

This is the `greet` fixture (`fixtures/greet-extension/src/`), built in CI:

```rust
//! What the greet extension declares, authored entirely with the SpecForge
//! extension SDK. Kept apart from the component glue (`lib.rs`) so the
//! host's tests can serve the same declarations in process
//! (`crates/runtime/component/tests/greet_sdk.rs` includes this file) and
//! check both runtimes answer alike.

use specforge_extension_sdk::prelude::*;

#[specforge_extension_sdk::extension(
    name = "@sdk/greet",
    version = "0.1.0",
    short = "greet",
    description = "Friendly greetings"
)]
pub struct Greet;

/// The greeting styles.
const STYLES: Vocabulary = Vocabulary::new(&["warm", "formal"]);

impl Contributions for Greet {
    fn contribute(c: &mut ContributionsBuilder) {
        c.kind("greeting", |k| {
            k.description("A friendly greeting").testable(false);
            k.field("style", |f| {
                f.vocabulary(&STYLES).required();
            });
        });
        c.rule("E901", |r| {
            r.check(CheckKind::FieldValueConstraint);
            r.target_kind("greeting");
            r.field("style");
            r.constraint(|fc| {
                fc.kind(ConstraintKind::Matches);
                fc.pattern("^(warm|formal)$");
            });
            r.severity(ValidationSeverity::Error);
            r.message_template("greeting '{id}' has unknown style");
        });
        c.code("E901", |d| {
            d.title("Unknown greeting style")
                .explanation("A greeting's style is `warm` or `formal`: set it to one of them.");
        });
        c.command("hello", |cmd| {
            cmd.title("Say hello")
                .description("Greet someone, warmly")
                .arg("name", |a| {
                    a.string().required().description("Who to greet");
                })
                .handler(|call| {
                    let name = call.str("name").unwrap_or_default();
                    let greeting = format!("Hello, {name}!");
                    call.render(&serde_json::json!({ "greeting": greeting }), |out| {
                        out.push_str(&greeting);
                        out.push('\n');
                    })
                });
        });
        c.pass("styles", |p| {
            p.run(|input: &PassInput| {
                input
                    .entities
                    .iter()
                    .filter(|e| e.kind == "greeting")
                    .map(|e| {
                        let style = e.fields.get("style").map_or("none", String::as_str);
                        PassDiagnostic::new(
                            "G900",
                            PassSeverity::Info,
                            format!("greeting '{}' is {style}", e.id),
                        )
                        .with_entity(&e.id)
                    })
                    .collect::<Vec<_>>()
            });
        });
        c.collector("greet-test", |k| {
            k.input_format("greet-lines")
                .report("greet-report.txt")
                .collect(|input: &CollectInput| {
                    // One line per test: `<greeting id> <passed|failed|skipped>`.
                    let entity_results = input
                        .reports
                        .iter()
                        .flat_map(|report| {
                            report
                                .content
                                .lines()
                                .filter_map(|line| line.split_once(' '))
                                .map(move |(id, status)| (report, id, status.trim()))
                        })
                        .map(|(report, id, status)| {
                            let status = serde_json::from_value::<TestStatus>(
                                serde_json::Value::String(status.to_string()),
                            )
                            .map_err(|_| {
                                format!(
                                    "{}: '{status}' is not passed, failed or skipped",
                                    report.path
                                )
                            })?;
                            Ok(CollectEntityResult {
                                entity_id: id.to_string(),
                                test_results: vec![TestResult {
                                    name: format!("greets_{id}"),
                                    status,
                                    verify: None,
                                    duration_ms: None,
                                }],
                            })
                        })
                        .collect::<Result<Vec<_>, String>>()?;
                    Ok(CollectOutput {
                        entity_results,
                        unlinked: Vec::new(),
                        plan: None,
                        facts: Vec::new(),
                        warnings: Vec::new(),
                    })
                });
        });
    }
}

/// The extension's contributions, as its guest builds them per call.
pub fn build() -> ContributionsBuilder {
    specforge_extension_build()
}
```

`lib.rs` serves it:

```rust
mod contributions;

specforge_extension_sdk::component_guest!(build = contributions::build);
```

`#[extension]` generates `specforge_extension_build()`; `build` hands it to `component_guest!`. An extension that also serves exports with no builder (a category given with `raw_category`, say) passes `handler = <fn(&str, &[u8]) -> Option<Result<Vec<u8>, String>>>`.

### Extension-Level Attributes

`#[extension]` is the one attribute the SDK has. It names the extension; the contributions are declared on the builder in `Contributions::contribute`.

| Attribute | Required | Description |
|-----------|----------|-------------|
| `name` | yes | Scoped package name (e.g., `@gsd/core`) |
| `version` | no | Semantic version (default: the crate's `CARGO_PKG_VERSION`) |
| `short` | no | The name the extension's commands are routed by: `specforge <short> <command>` on the CLI, `specforge.<short>.<id>` over MCP. Lowercase kebab case (`[a-z][a-z0-9-]*`), checked at compile time; absent, the name's last segment (`@rust/cargo` is `cargo`). On the wire, the handshake's `ext_short`. |
| `description` | no | One line a package registry shows for the extension (the handshake's `description`) |

Everything else the handshake carries is set on the builder: `c.starter_template(..)`, `c.theme_color(..)`, `c.migration_hook_handler(export, |input| ..)`, `c.command_prefix(..)` and `c.providers()` (it implements configured providers), `c.peer(..)` and `c.optional_peer(..)` (a peer requirement), and `ExtensionMeta`'s `c.meta.keywords` and `c.meta.sandbox_policy`. The declaration the builder builds (`ContributionsBuilder::declaration`) is exactly what the host loads and what `specforge publish` uploads (ADR 0012).

`ExtensionMeta::sandbox_policy` declares the extension's limits, `SandboxPolicy { max_execution_ms, max_memory_mb }`: at most 30000 ms and 512 MB, the ceiling when unset. A component is granted no capability whatever it declares (see Sandbox in the [protocol doc](extension-protocol.md)).

A peer requirement is a builder call, `c.peer(name, range)`, or `c.optional_peer(name, range)` for a peer the extension works without:

```rust
c.peer("@code/core", "^1.0"); // a SemVer requirement; anything else is E073
```

`specforge add` and `init` enable a required peer that is a builtin along with your extension; a required peer that is not installed, or an installed one at a version your range does not accept (a builtin's included), refuses the install with E027, as `specforge check` would report it.

## Contribution Surface Reference

Every contribution is a builder call. The SDK adds the matching Wasm exports and metadata descriptors.

| Builder call | Declares | Category |
|---|---|---|
| `c.kind(name, \|k\| ..)` | an entity kind; `k.field(..)` its fields | `entities` |
| `c.edge(label, \|e\| ..)` | an edge type (`source_kind`, `target_kind`, DOT style) | `edges` |
| `c.shared_field(name, \|f\| ..)` | a field every kind of the extension has | `shared_fields` |
| `c.enhance(kind, \|e\| ..)` | fields and verify kinds on another extension's kind | `enhancements` |
| `c.rule(code, \|r\| ..)` | a declarative rule, or a custom one with `r.validate(..)` | `validation_rules` |
| `c.command(id, \|cmd\| ..)` | a CLI command (also an MCP tool) and its handler | `surfaces` |
| `c.prompt(id, \|p\| ..)` | an MCP prompt (also `specforge prompt`) and the handler that renders it | `surfaces` |
| `c.mcp_tool(..)`, `c.mcp_resource(..)` | an MCP tool or resource and its handler | `surfaces` |
| `c.collector(name, \|k\| ..)` | a test collector and its handler | `collectors` |
| `c.pass(name, \|p\| ..)` | a compiler pass and its handler | `passes` |
| `c.feature_flag(name, default, description)` | a bool setting of that name users set in `specforge.json` | `settings` |
| `c.setting(name, \|s\| ..)` | a typed setting: `bool()`, `integer()`, `number()`, `string()`, `enum_values(..)`, `string_list()`, `block()`, `block_list()`, `default(..)`, `describe(..)`, `gates(..)`, `gates_when_on(..)`, `keys(..)` for a family | `settings` |
| `c.preset(source, \|p\| ..)` | what each value of an enum or bool setting presets and raises: `p.when(value, \|e\| e.set(..).raise(..))` | `settings` |
| `c.secret(name, env, description)` | a secret read from an environment variable | `settings` |
| `c.code(code, \|d\| ..)` | a diagnostic code the extension reports: `title(..)`, `explanation(..)`, `docs(..)` (an `http(s)` URL), `machine()`, `once_complete()` or `while_open()` (its owner state), `settled_later()` (a later step of the authoring settles it: a write that creates its subject, or under it, and alters nothing held there adds no error by it, ADR 0385), `facts(&[..])` (the collected kinds it judges, which `specforge doctor` reads, ADR 0389) | `codes` |
| `c.route(name, \|r\| ..)` | a route `specforge trace` follows from a kind: `start(..)`, `step(name, via, \|s\| ..)`, annotations | `routes` |
| `c.context(name, \|r\| ..)` | a context route a role reads one entity through: `subject(..)`, `agent(..)`, `budget(..)`, `core(name, selector)`, `enrich(name, selector)`, `settings(..)`, `record(field, subject)`, `record_suggesting(field, subject, help)`, `stale(code)` | `contexts` |
| `c.peer(name, range)`, `c.optional_peer(name, range)` | a peer requirement | handshake |
| `c.providers()` | it implements configured providers | handshake |

## Builder reference

### Kinds

`c.kind(name, |k| ..)` declares a DSL keyword the core grammar parses. `KindBuilder` methods:

- `description(..)`, `keyword(..)` (the DSL keyword, default the name)
- `testable(bool)`, `singleton(bool)`, `supports_verify(bool)`, `incremental(bool)`
- `open_fields(bool)` -- unknown fields are accepted
- `has_body_parser()` -- declares that the kind's body carries syntax of its own; the core grammar reads every body and reports its parse errors whatever the flag says
- `contract_target()`, `declares_types()`, `scoped_by(field)`, `verify_kinds(&[..])`, `inference_guide(..)`
- `never_inferred()` -- an agent never identifies the kind's entities by inference from a codebase, each a record of the work as it is done; the MCP infer workflow's step 2 leaves the kind out (protocol 2.3.0, ADR 0397 D8)
- `collected(&["js"])` -- a kind a collector writes (ADR 0327): `writer: "collector"` and the `schemes` its ids start with (`js:pkg/a.test.js#adds`); its entities are a collector's `facts`, never written in a `.spec` file
- LSP and DOT metadata, requested by the host only where it needs them: `semantic_token(..)`, `lsp_icon(..)`, `dot_shape(..)`, `dot_color(..)`, `dot_fillcolor(..)`
- `field(name, |f| ..)` -- a field of the kind

### Fields

`FieldBuilder` declares a field: `field_type(FieldType::..)` (or `number()`), then `required()`, `description(..)`, `edge(label)`, `target_kind(..)`, `inverse_of(..)` (the name the target kind reads the relation by; never a field of the target kind, and never two kinds linking each other: both are W162), `normative()`, `exempts_obligations()`, `headline()`, `proof_role(..)`, `derived_from(..)`, `target_kinds(&[..])` (a reference names any of several kinds), `minimum(n)` and `maximum(n)` (inclusive bounds: an `integer`'s whole numbers, a `number`'s decimals, `.minimum(Decimal::parse("0.05")?)`), `member(name, |m| ..)` (a field of a `block` or `block_list`, declared as a field is), `enum_list(&V)` (a list of a vocabulary's values, each once), and the checks its values pass (ADR 0336, see [Value checkers](#value-checkers)): `check(checker)`, `check_with(checker, args)`, `any_of([CheckRef::named(..), ..])` and `file(Root::Spec)`, the `file` check of `@specforge/checks` with that root. When they run may follow the holder's owner state (ADR 0350): `planned()` checks the values once the owner is complete (a file the owner will create), `while_open()` only while it is pending (a file it will delete); the kind or a scope ancestor declares `complete_when` (W199 otherwise). Who writes the field is declared too (ADR 0287): `computed()` (a compute pass gives the value; one written by hand is E082), `harness()` (a command's plan sets it and the host records it in `specforge-harness`; E083 without a line), `immutable()` (a value that differs from its git baseline is E084) and `append_only()` (a list that rewrites its baseline's items is E085; a kind's `append_only()` makes removing an entity E085). A pass declares `compute()` and `computes(&["kind.field"])` to answer `PassOutput.values` (`PassValue { entity, field, value }`), and `baseline(&["kind"])` for the kinds it reads as `previous`. `vocabulary(&V)` declares the field an `enum` of a `Vocabulary` (`const V: Vocabulary = Vocabulary::new(&[..]).absent_as(..)`): its values, in order, and the value an absent field counts as; the host refuses another value (E061). It is the only way to declare an enum. A field's type is declared, not inferred:

| `FieldType` | Holds |
|---|---|
| `String` | a quoted string |
| `Integer` | a whole number |
| `Number` | an exact decimal, `0.25`, `1.5e3`, of at most 15 significant digits; declare it with `number()`, read it with `PassEntity::number` / `GraphNode::number` (a `Decimal`) |
| `Bool` | `true` or `false` |
| `Date` | one calendar day, `YYYY-MM-DD`, written bare |
| `Enum` | one of its vocabulary's values (declared with `vocabulary`) |
| `Identifier` | one word from an open set, written bare |
| `StringList` | a list of quoted strings |
| `Reference` | one entity id; creates an edge |
| `ReferenceList` | a list of entity ids; creates one edge per id |
| `EnumList` | a list of its vocabulary's values, each once (declared with `enum_list`) |
| `Block` | a block of entries; with `member(..)`, of typed members |
| `BlockList` | a list of blocks with the same `member(..)`s |

### Vocabularies

A closed set of values a field takes is declared once, as a `const`:

```rust
const STATUS: Vocabulary = Vocabulary::new(&["draft", "live", "retired"]).absent_as("draft");
const LIVE: &str = STATUS.member("live");
```

- `Vocabulary::new(values)`: the values in order; empty, an empty value or a repeat is a compile error in a `const`.
- `absent_as(value)`: what an absent field counts as; it becomes the field's `default_value`. A non-member is a compile error.
- `values()` and `absent()`: read both; `values()` is what an arg's `one_of(..)` takes.
- `member(value)` and `index(value)`: name a value (a misspelt one does not compile) and its place in the order.
- `position(value)`, `contains(value)` and `read(written)`: a sort's rank, membership, and a field read as its written value or else its absent one.

One `const` per vocabulary; the field declaration, the list filters, the passes and the rules that name a value all read it. `field_type(FieldType::Enum)` panics: an enum is declared with `vocabulary`.

### Edges

`c.edge(label, |e| ..)` with `EdgeBuilder`: `description(..)`, `source_kind(..)`, `target_kind(..)`, `edge_style(..)` (`solid`, `dashed`, `dotted`), `edge_color(..)` (hex), `edge_arrowhead(..)`. A field with `edge(label)` and `target_kind` creates the edge; `c.edge` declares one with no field, which the model draws only when both kinds are given.

### Declarative rules

`c.rule(code, |r| ..)` with `RuleBuilder`: `check(CheckKind::..)`, `target_kind(..)`, `edge_type(..)`, `field(..)`, `severity(ValidationSeverity::..)`, `message_template(..)` (placeholders `{id}`, `{kind}`, `{value}`, `{allowed}`: a `one_of` constraint's values), `target_extension(..)` and `constraint(|fc| fc.kind(ConstraintKind::..).pattern(..).values(&[..]))`. The checks:

| `CheckKind` | Reads |
|---|---|
| `NoIncomingEdges`, `NoOutgoingEdges`, `NoEdges` | the entity's edges (optionally only `edge_type` edges); the outgoing ones also read a written reference that does not resolve as a link (ADR 0232) |
| `MissingFieldWhenFlagSet`, `MissingRequiredField` | `field` (required) |
| `FieldValueConstraint` | `field` and a `constraint`: `NonEmpty`, `OneOf` with `values`, or `Matches` with a `pattern` |
| `CycleDetection` | `edge_type` (required) |
| `Custom` | the rule's own function (below) |
| `ConditionalFieldRequired` | `field`, and a `WhenFieldEquals` constraint |
| `VerifyKindAllowlist` | the `constraint` values |
| `NoVerifyStatements` | the entity's `verify` statements |

### Custom rules

A `check: "custom"` rule is declared with the function that decides it
([ADR 0013](adr/0013-typed-extension-calls.md)). The SDK routes the rule's
`wasm_function` export (`validate__<code lowercased>` unless set) to it,
decoding the protocol's `ValidatorContext` and encoding its
`ValidatorVerdict`:

```rust
c.rule("W901", |r| {
    r.check(CheckKind::Custom)
        .target_kind("greeting")
        .message_template("{kind} '{id}' greets no one")
        .validate(|context: &ValidatorContext| {
            // Inspect context.entity, context.referenced, context.declared_types.
            ValidatorVerdict::Pass
        });
});
```

A custom rule without `validate` panics when the extension is built, so a rule
that would never fire cannot ship. Each `context.entity.fields` entry's
`value` is the field's text, always a string ([Field text](#field-text)).

### Commands and their args

`c.command(id, |cmd| ...)` declares a CLI command with the function that answers it: the SDK
generates its `cmd__*` export (`cmd__<prefix>_<id>` under `command_prefix`) and its surface
descriptor, and routes the export to the handler. The CLI runs it as `specforge <short> <id with _ as
->`, MCP as the tool `specforge.<short>.<id>`.

| Builder call | Description |
|-----------|-------------|
| `cmd.title(..)` | The one-line title help lists it under |
| `cmd.description(..)` | Its long help and its MCP tool's description |
| `cmd.category(..)` | A CLI grouping |
| `cmd.arg(name, \|a\| ..)` | Declares an arg (below) |
| `cmd.handler(\|call\| ..)` | The function answering it: `CommandCall` in, `CommandOutput` out |
| `cmd.input(Input::files(name, FileReadSpec::field("kind.field").text()))` | Project files the host reads for the call (ADR 0293, ADR 0337): `call.files(name)` holds their facts and, with `.text()`, their text capped at 64 KiB (`.text_up_to(bytes)`: at `bytes`, at most 4 MiB (`TEXT_MAX_CEILING_BYTES`), the read's budget the larger of 1 MiB and four times it); `FileReadSpec::glob("src/**/*.rs")` names files by pattern. `cmd.input(Input::State)` asks for the extension's state |

A command's `call.now()` is the host's clock when it was called, `YYYY-MM-DDTHH:MM:SSZ` (RFC 3339, UTC, seconds; protocol 1.11.0, ADR 0294), the same instant as `call.today()`; a hook's `call.now()` and a writing collector's input carry it too. A prompt and a pass are not told the time. A command's `call.nonce()` is 32 lowercase hex digits of the host's entropy, fresh per call (ADR 0341): draw a command's random values from it, deterministically, so a test pins them as it pins the clock. It is randomness, not a secret; only a command is told one.

A command's `call.host()` is the host that called it (`claude-code`, `codex` or `cursor`, when known; protocol 1.13.0, ADR 0318): on the command line it is `--host <host>`, which the host adds to every extension command, so a command declares no arg of that name. After `cmd.input(Input::State)` (a command or a prompt), `call.state()` holds the extension's `StateView` (ADR 0310). `Trigger` and `TriggerKind` are in the prelude, and `Settings::number(key)` reads a number setting.

An arg is a string unless its builder says otherwise:

| Arg builder | On the wire | Read with |
|-----------|------------------|-----------|
| `a.string()` (default) | `"string"` | `call.str(name)` |
| `a.path()` | `"path"` | `call.str(name)` |
| `a.flag()` | `"bool"`: `--name`, `false` unless set | `call.flag(name)` |
| `a.integer()` | `"integer"` | `call.integer(name)` |
| `a.count()` | `"integer"` with `"minimum": 0` | `call.count(name)` |
| `a.one_of(&[..])` | `{"enum": {"values": [..]}}` | `call.str(name)` |
| `a.required()` | `"required": true`: positional on the command line | |
| `a.default_value(..)` | `"default_value"`: what an absent arg is, on every surface | |
| `a.description(..)` | its help and its MCP property's description | |

The host and the SDK read args by one rule (`specforge_protocol_types::command_args`, ADR 0017): both
surfaces send the export the args normalized (declared defaults applied, an unset flag `false`, each
value its declared type), and refuse a missing required arg, a value of another type or below its
minimum, or an undeclared arg before the export runs, as one `INVALID_INPUT` object on the command line, `invalid_input` naming the arg over MCP; `CommandCall`
runs the same rule on what it receives. The builder panics on a declaration the host would refuse (an
arg named `path`, `format` or `help`, two args spelling one option such as `all_kinds` and `all-kinds`,
a flag or required arg with a default, a default its type refuses) and on a required flag or an empty
`one_of`, so the extension's first test finds it.

An MCP tool's `input_schema` may not declare `path`, as a property or a required name: `path` names
the project, the host's call target reads it from every MCP call and takes it out before the tool's
export sees it (`specforge_protocol_types::tool_input`, ADR 0239). The builder panics on such a tool,
as on a command arg named `path`, so the extension's first test finds it.

### Host contributions

An extension contributes agents, skills, slash commands and hooks to the agent hosts (protocol 1.10.0, ADR 0292).
`specforge install <host>` writes them into the host's project files; see
[Installing into a host](guides/installing-into-a-host.md) and [Writing a hook](guides/writing-a-hook.md).

```rust
c.agent("flow-planner", |a| {
    a.description("Plans a phase")
        .tools(&["read", "write", "mcp:context7/*"])
        .model("setting:models.planner")
        .variant("compact")
        .variant_setting("context_profile");
});
c.skill("flow-context", |s| { s.description("Load the phase context"); });
c.slash_prompt("plan_phase", |s| { s.tools(&["read", "agent"]); });
c.hook("write_guard", HookEvent::PreTool, |h| {
    h.description("Refuses a write that shrinks a file")
        .tools(&["write"])
        .on_failure_deny()
        .handler(|call| Ok(HookOutput::allow()));
});
// One handler writes the body of every agent and skill, for the host and variant it is asked for.
c.render(|call| Ok(format!("# {}\n", call.id())));
```

A `tools` list names SpecForge's own tools as engine tool classes (ADR 0334): `specforge:trace`, a group such as
`specforge:navigation`, or a command as `specforge:<short>.<command>`. The catalogue they name is
`specforge_extension_sdk::engine_tools` (`ENGINE_TOOLS`, `parse_class`). An agent that names no `specforge:` class gets
the read and navigation tools, the edit and output tools when it holds `write` or `edit`, and the extension's own
commands. An extension whose agents play roles keeps its own table of the classes each role needs and builds each
agent's `tools` from it; the host knows no role. A hook takes no `specforge:` class.

`agent`, `skill` and `hook` panic on a name already declared, so the extension's first test finds it. A hook builder
has `tools`, `paths`, `timeout_ms`, `on_failure_deny`, `input` (`Graph`, `State`, `git()`, `setting(..)`), `writes`
and `when`; its handler
receives the host's facts (`call.facts()`) and `call.plan()` builds an edit plan the way a writing command does. The
extension reads and patches its state through `HookInput.state` and `HookOutput::with_state`.

### Prompts and gates

A prompt is a workflow an agent follows (ADR 0291, protocol 1.10.0). It is declared with typed arguments, the codes
that gate it, the steps it asks of the agent and the handler that renders its messages; the host adds one message of
its own (the prompt's version, a digest of yours, the attribution and each step with its gate now):

```rust
c.prompt("plan_phase", |p| {
    p.title("Plan a phase")
        .description("Plan the phase, then check the plans")
        .arg("phase", |a| { a.reference("phase").required(); })
        .arg("depth", |a| { a.integer().minimum(1).maximum(3); })
        .gate("E901").subject("phase")                    // refused gate_failed while E901 fails in the phase
        .step("plan", |s| { s.title("Write the plans").command("record_plan"); })
        .step("check", |s| { s.title("Check the plans"); })
        .attribution(Attribution { upstream: "gsd-core".into(), path: "workflows/plan-phase.md".into(),
            version: "1.18.0".into(), license: "MIT".into(), copyright: "Copyright (c) 2026 Open GSD".into() })
        .handler(|call| {
            let phase = call.str("phase").unwrap_or_default();   // a reference arrives as its full path
            Ok(PromptOutput::user(format!("Plan {phase} for the host {:?}", call.host())))
        });
});
```

`PromptCall` reads the typed arguments (`str`, `bool`, `integer`, `list`), `host()` (`claude-code`, `codex` or
`cursor` when known), `cwd()`, `today()` and, after `p.input(Input::Graph)`, `graph()`, after `p.input(Input::State)`,
`state()`, and after `p.input(Input::SlashCommands)`, `slash_commands()` (the project's served slash commands). `p.when("setting")` serves
the prompt only while a bool setting of the extension is not false; call it again to require another (all must be on).
`a.rest()` makes a string argument the free-text tail; an argument that is not `required()` and is the `subject` is
optional, and the handler answers `PromptOutput::user(..).with_subject(path)` for the entity it picked. An argument is `string`, `integer`, `bool`, `date`,
`string_list`, `one_of(..)`, `many_of(..)`, `reference(kind)` or `reference_list(kind)`; there is no path argument.
A step runs a `command(id)` of the extension, an `agent(id)` or a `prompt(id)`, or nothing.

A command is gated the same way: `cmd.gate("E902").subject("phase")` refuses the call `gate_failed` before the handler
runs while the code fails in the subject's scope (the project, with no subject). A pass declared `guard()` names the
codes it answers at a gate with `p.reports(&["E903"])`, and reads `PassInput.trigger` to tell a gate from a write.
A prompt is not a contract: the agent may ignore a step, and only a gate refuses ([guide](guides/gating-a-workflow.md)).

### Writing commands and collectors

An extension never writes files. A command that records what a person says declares `cmd.human()` (it writes, and the host runs it only for a person at a terminal, ADR 0301). A command that imports history recorded outside the spec declares `cmd.imports()` (it writes, and its plan is judged for host errors only: an extension's rule error about authored entities lands and `check` reports it, a first-party one such as E016 or one judging collected facts such as `code/E101` refuses, ADR 0392; `@gsd/import` does). A command declares `cmd.writes()` and answers an edit plan the host checks, judges
and applies all or nothing ([the wire](extension-protocol.md#writing), ADR 0289):

```rust
c.command("record", |cmd| {
    cmd.writes()                                   // the host adds --dry-run; no arg may take that name
        .arg("phase", |a| a.required())
        .handler(|call| {
            let mut plan = call.plan();            // each op takes its file's revision from this call
            let phase = call.str("phase").unwrap_or_default();
            plan.title("Record a phase")
                .set(phase, "status", "done")
                .append(phase, "checks", json!({"status": "pass"}));
            Ok(CommandOutput::ok("").with_plan(plan.finish()))
        });
});
```

A judged rule is declared with `r.judged("judge", |j| { j.outcomes(..).passing(..); j.target("kind", |t| { t.input("name", "selector"); }) })` inside `c.rule(..)`
and a field a verdict sets with `field.verdict()` (ADR 0290, [guide](guides/judged-rules.md)); a field the host's
record of a context route's pack sets is declared with `field.context()`, which also declares its block of `route`,
`digest` and `max_tokens`, the cap a read stated (ADR 0356, ADR 0386); a command's `GraphNode`
lists its `judgements`, and `set_verdict` takes the `basis` the command read through `specforge query --inputs`. The judge is an agent
of the extension or a declared peer, or `"prompt:<id>"`, a prompt of the extension itself (protocol 1.11.0, ADR 0295);
the prompt's rendered payload lists the rules it judges under `judged`.

`PlanBuilder` has one method per op: `create`, `set`, `unset`, `append`, `remove`, `link`, `unlink`, `retitle`,
`add_verify`, `remove_verify`, `delete`, `rename`, `set_verdict(Verdict { .. })` and `record_context(entity, route,
max_tokens)` (the host computes the pack and writes the record, ADR 0356). A collector declares `k.writes()`
and builds with `PlanBuilder::for_collect(input)`, answering `CollectOutput.plan`. If the files changed since the
call read them, the host refuses the plan `stale_revision` and writes nothing; the caller runs the command again. The
plan is the call's whole write: a handler that also touches the disk itself is outside the host's checks, its lock
and its journal.

Who may write is declared on the vocabulary: `human()` on a kind or a field (only a person writes it; an extension's
plan and the agent surfaces get `human_only`), `harness()` and `computed()` as above, and `guard()` on a pass (it
runs when a write is judged, reads the project before the write as `previous`, and its error diagnostics refuse the
write, E080).

### Collectors

A test-runner extension declares a collector with `c.collector(name, ...)`
in `contribute` ([ADR 0002](adr/0002-test-runner-extensions.md)). This is `@rust/test`'s, without its environment,
filter, install line and facts input:

```rust
c.collector("rust-test", |k| {
    k.input_format("junit-xml")
        .detect_files(&["Cargo.toml"])               // project-root files that select it
        .run(&[                                      // declares its process capability
            "cargo-nextest", "nextest", "run", "--workspace",
            "--tool-config-file", "specforge:{config}", "--profile", "specforge",
        ])
        .config("nextest.toml", NEXTEST_TOML)        // written before the run; `{report}` in it is the report path
        .report(".specforge/reports/rust-test.xml")  // file, directory or glob, inside the project
        .answers(&["test", "test_run"])              // the collected kinds whose facts it answers
        .collect(collect);                           // the handler
});
```

`.run(argv)` declares the collector's `process` capability, named after it, and names it; an extension that
declares its capabilities itself (`c.capability(Capability::process("tests").argv(..).why(..))`) names one with
`k.capability("tests")`. `specforge collect` runs that command in the project root, in the caller's environment less
credentials, after the user approves it once for the project: the question shows the command, its config file's text and
each file the run is told or writes, and says that a file at the report is replaced. A collector's name and report hold
only letters, digits, `.`, `_`, `-` (and `/` in a report, `*` and `?` in a glob); another is refused (W021). A command
that puts `{report}` or `{config}` in a shell script, or has a shell read a config that names `{report}`, does not run
in a directory whose own path the shell would read as code there (E045): put the placeholder in double quotes, which
hold all but `$`, a backquote, `"` and `\\`, or keep it an argument by itself, which holds any. The command learns the absolute report path from `{report}` in its argv
or its config file, and then runs with `SPECFORGE_REPORT` removed from its environment; a command that names it
neither way gets it as `SPECFORGE_REPORT` instead, set over any value the caller exported (a test binary's runner
integration writes there, ADR 0068). It then reads the report (the file, or every
`*.json` file directly inside the directory) and calls the extension's
`collect__<name>` export (`-` becomes `_`), which the SDK routes to the
handler declared with `k.collect`, a pure function from [`CollectInput`] to
[`CollectOutput`] (or the reason it could not read the report): test results
([`TestResult`]) grouped by entity, each with a
[`TestStatus`] (`passed`, `failed` or `skipped`; any other value cannot be built, and a handler that meets one
in a report answers its `Err`), plus the tests the report doesn't link
(`unlinked`), which the host links by naming convention when it can. With `capture_stdout()`, the command's output still
reaches the user's terminal, and the host also keeps it (in
`<name>.stdout.txt` inside a report directory) and passes it as
`CollectInput::stdout`. `k.input(Input::files(name, FileReadSpec::glob("package.json").text()))` declares a project
file the collector reads, as a command's `files` input does: its input's `files[name]` holds the facts (and, with `.text()`, the
capped text; `.text_up_to(bytes)` raises the 64 KiB cap to at most 4 MiB), read by the host after the run. The guest never runs anything itself.

A report may also be a glob over project files the tool writes itself (`.report("**/rust-sbom.cdx.json")`, ADR
0389): after each run the host reads every match modified since the run started (with `--no-run`, every match),
walked as an `Input::files` glob is (build output such as `target/` and `node_modules/` skipped unless the glob names
it, no link entered, at most 20,000 entries), and removes nothing first. The glob's last segment is a literal file
name: `.report("**/*.json")` panics in the SDK and a raw declaration of one is E030, so a glob never reads every file
of a kind. A report's files hold at most 64 MiB together (what a captured output may hold), past which the collect is
E045. Such a command is told no path: `{report}` in its argv or config, or `capture_stdout()`, beside a glob is E058,
and `SPECFORGE_REPORT` is not set.

A handler may also answer `facts` (protocol 1.15.0, ADR 0327), the entities it observed, each of a kind its
extension declares `collected(..)`:

```rust
let mut output = CollectOutput { entity_results: vec![], ..Default::default() };
output.facts.push(Fact::new("test", "js:pkg/a.test.js#adds").title("adds").field("file", "pkg/a.test.js"));
```

`k.answers(&["package"])` lists the collected kinds whose facts it answers (ADR 0345 D3): a fact of a kind it does not
list is refused (E116). `k.input(Input::facts(&["package"]))` asks for facts: the collector runs after the collectors
that answer those kinds, and `CollectInput::facts` holds what they answered, admitted and sorted by kind and id; a kind
no collector of the collect answers is served from the recorded stores. A cycle of such collectors is E119.

A collector with neither `.run(..)` (or `.capability(..)`) nor `.report(..)` reads through its ports (ADR 0345 D2):
`specforge collect` calls it under a run and a no-run alike, with no report and no approval, and it reads what it needs
with `host::fs`, `host::git` or `host::syntax`, its extension declaring the capability that grants it:

```rust
c.capability(
    Capability::fs("source")
        .roots(&["project"])
        .ops(&[FsAccess::Read, FsAccess::Walk])
        .call_kinds(&[Operation::Collect])
        .why("parse the project's source"),
);
c.collector("rust-items", |k| {
    k.answers(&["item"]).collect(|_| {
        let parsed = host::syntax::parse(&request).map_err(|e| format!("{e:?}"))?;
        Ok(items(&parsed))
    });
});
```

`k.input(Input::CheckOutcomes)` makes it a reader of the checks' outcomes (ADR 0336), its evidence
`CollectInput::check_outcomes`: it needs no command and no report, is never detected, and runs when `--runner` names it or
under `checks.publish`.

`CollectInput::cwd` holds the project root for every collector, so a handler can name a report's files from the
root.

### Value checkers

A checker reads one value of a field that names it, and may ask the host to look at the world for it (ADR 0336). Its two
phases are pure: `plan` answers from the text, findings or probes, and `judge` from what the probes answered. Neither
performs an effect, and the host contains every path before a guest hears about it.

```rust
c.code("E901", |d| { d.title("A dead page").explanation("The page does not answer."); });
c.capability(Capability::http("links").hosts(&["*.example.com"]).why("check that the docs answer"));
c.checker("page", |k| {
    k.applies_to(&["string"])
        .scope("links")                     // the capability its probes use; none: a pure checker
        .codes(&["E901"])                   // every code a finding may carry, each catalogued
        .value(ValueForm::Url)              // for the editor only: document links
        .plan(|item: &CheckItem| {
            PlannedItem::probes(vec![Probe::HttpHead { url: item.text.clone(), redirects: 0 }])
        })
        .judge(|item: &CheckItem| {
            let dead = item.outcomes.iter().any(|o| o.class != OutcomeClass::Ok);
            dead.then(|| CheckFinding::new("E901", format!("{} does not answer", item.text)))
                .into_iter()
                .collect()
        });
});
c.kind("service", |k| {
    k.keyword("service");
    k.field("docs", |f| { f.field_type(FieldType::String).check("page"); });
});
```

`arg(name, |a| ..)` declares an argument, as a setting declares its form; none may be named `severity`, since a gentler
reading is another code the checker lists. `root_arg(name)` says which argument names a bare path's default root.
`when(setting)`, called once per setting, switches the checker with bool settings of the extension: while one is false the
checker is not called, sends no probe and adds no scope to W170; a setting's `gates(&[..])` lists the codes it silences.
`check` names the extension's own checker by its name and another extension's as `@acme/x:name`, a declared peer. See
[Category: checkers](extension-protocol.md#category-checkers) for the phases, the probes and the codes the host reports.

### Compiler passes

A pass is declared in `contribute` with `c.pass(name, |p| ...)`, whose
builder sets `after`, `before` and `phase`, and with the function that runs
it, `p.run(...)`: it receives the [`PassInput`] snapshot and answers its
diagnostics, bare (`Vec<PassDiagnostic>`) or with a summary
([`PassOutput`], whose `summary` keys join the pass's report). The SDK routes
the `__pass_<name>` export to it. A pass without `run` panics when the
extension is built.

```rust
c.pass("unused_greetings", |p| {
    p.after("resolve").phase("check").run(|input: &PassInput| {
        input.entities.iter()
            .filter(|e| e.kind == "greeting" && e.incoming_edge_count == 0)
            .map(|e| PassDiagnostic::warning("W902", format!("{} is never used", e.id))
                .with_entity(&e.id))
            .collect::<Vec<_>>()
    });
});
```

`#[compiler_pass]` is gone (it was deprecated): the function it wrapped is the handler `p.run`
takes, so `#[compiler_pass(name = "x")] fn f(…)` becomes `c.pass("x", |p| { p.run(f); })`. A pass declared with `p.phase("check")` runs with every
compile (`specforge check`, watch, the LSP and MCP), after the graph checks:
its diagnostics are the compile's, with the codes and severities it returns,
and `specforge check` exits 1 on its errors. Check passes run in their
after/before order; a trap or malformed answer is E028. Any other phase, or
none, runs the pass only under `specforge analyze`, which skips check passes.

A pass may declare `p.input(Input::files(name, FileReadSpec::field("plan.files_modified")))` or `FileReadSpec::glob(..)`
(add `.text()` for the
file's text, at most 64 KiB; `.root(Root::Spec)` for a field whose bare paths start at the spec root) and receives the facts
under `input.files[name]` (protocol 1.11.0, ADR 0293): `{path, entity?, exists, bytes?, lines?, digest?, text?, error?}`,
and `truncated` on a glob that matched over 2000 files. A file the host reads is a check input, so the pass runs again
when it changes. `p.input(Input::Tests)` makes a check, compute or guard pass receive the recorded test report as `test_results`
(an analyze pass always does); with no report recorded the host reports I205 once, and E045 for one it cannot use.
Limit: the git baseline (`previous`) a compute pass is given is computed without the test report, so a value a compute pass
with the `tests` input derives from tests is unknown in `previous` and known now; compare such a value against `previous` only for
fields the pass does not derive from tests.

`p.input(Input::facts(&["test"]))` makes a pass's `entities` hold the facts of those collected kinds beside the
authored entities (ADR 0353); a pass that declares none is sent no fact. `p.input(Input::delta(&["item"]))` (protocol
2.3.0, ADR 0376) makes it receive `input.delta`, a `DeltaPayload`: what changed of those kinds since the base the host
names. `delta.base` is a `DeltaBase`: `None`, `Revision { id }` (the merge-base's sha under `check --since`) or
`Previous` (a long-lived session's last completed check, or the project before the write for a guard pass).
`delta.nodes` lists each changed `DeltaNode` (`kind`, `id`, `change` a `DeltaChange`, and for a modified node the
`fields` and `aspects` that changed with the digests `before` and `after`), `delta.added_edges` and
`delta.removed_edges` the `DeltaEdge`s with an end of a named kind. The content stays in `entities`. Base `None` is the
empty graph, every node of the named kinds `Added`, so a pass that works only on what changed is correct on a cold run.
The prelude exports these types:

```rust
c.pass("changed", |p| {
    p.phase("check").input(Input::delta(&["item"])).run(|input: &PassInput| {
        let Some(delta) = &input.delta else { return Vec::new() };
        delta.nodes.iter()
            .filter(|node| node.change != DeltaChange::Removed)
            .map(|node| PassDiagnostic::warning("W903", format!("{} changed", node.id)).with_entity(&node.id))
            .collect::<Vec<_>>()
    });
});
```

`input.delta` is `None` only for a pass that does not declare the input; a declared delta with nothing changed is
`Some`, its base and no node or edge. A delta input declared twice, naming no kind or a kind no loaded extension
declares is W021.

A pass receives `PassInput`: `entities` (each with its `title`, the title its header writes, `None` for a fact written
without one (protocol 2.3.0,
[ADR 0387](adr/0387-a-phase-is-named-by-its-title-alone-and-a-pass-reads-each-entitys-title.md)), its field texts by
name ([Field text](#field-text)), edge counts, span, `testable`, and `owes_none`: it
owes no obligations of its own, decided by the host's one obligation rule), `edges`, `test_results` (the recorded test report as [`TestResults`]; `TestResults::of(id)` lists an entity's tests) and `proved_claims` (always absent for a
check pass), and `previous`: when the pass names kinds in
`.baseline(&[..])`, the project at the git commit `HEAD` names (under `check --since <rev>`, the merge-base, the
commit a `revision` delta base names), for those kinds
(`previous.revision`, `previous.entities["<id>"].kind` / `.fields["<field>"]`;
references are their targets' full paths and computed values are included),
else `None`. Give a
diagnostic the entity it is about with `PassDiagnostic::with_entity(id)`: with
no span of its own, the host attaches that entity's.

### Field text

Every field an entity writes has exactly one text, the same for a declarative
rule (what `field_value_constraint` matches and `{value}` interpolates), a
custom rule (`ValidatorField.value`, always a JSON string) and a compiler pass
(`PassEntity.fields`) ([ADR 0019](adr/0019-one-entity-snapshot-per-compile.md)):

| Field value | Text |
|---|---|
| string, identifier, date | as written |
| integer, boolean | its literal (`42`, `true`) |
| list (`["a", b]`, `[1, true]`) | items' texts joined by `", "` |
| variant list, type union (`string \| string[]`) | members joined by `" \| "` |
| expression group (`expr { a < 10ms, b > 5 }`) | each expression's display form, joined by `", "` |
| block (`ensures { done "…" }`) | its keys joined by `", "` |

A written empty list or block is present with the text `""`, so
`missing_required_field` does not fire on it and `non_empty` does. No written
field is left out and no value is `null`. A name written twice in one block
is E081: every rule, pass and custom validator sees its first entry, once.

A joined list cannot be split back when an item itself contains the joiner:
`["a, b", "c"]` is `"a, b, c"`. Since protocol `1.11.0` (ADR 0294) a pass's
`PassEntity.values[name]` and a validator's `ValidatorEntity.values[name]` hold every
`string_list`, `reference_list` and `enum_list` field as an array of its items
(`["a, b", "c"]`, `[]` for a written empty list), beside the joined text in `fields`.

This is protocol `1.1.0`; under `1.0.0` a validator received `null` for variant
lists, mixed lists, expressions and type unions, and a pass did not receive
them or empty variant lists and blocks. See the version table in
[extension-protocol.md](extension-protocol.md#protocol-versions).

### The migration hook

The hook `specforge migrate` calls before it writes the migrated files is
declared with its handler, `c.migration_hook_handler(export, |input:
&MigrationInput| ...)`: it receives the format versions and the names of the
files the migration will rewrite; its `Err` refuses the migration and nothing
is written.

### Settings

A setting is a typed value a user sets in `specforge.json` under the extension's name (ADR 0288):

```rust
c.setting("tdd_mode", |s| { s.bool().default(false).describe("Require a test first").gates(&["T201"]); });
c.setting("models.*", |s| { s.enum_values(&["opus", "sonnet"]).keys(&[&["planning", "execution"]]); });
c.preset("profile", |p| { p.when("strict", |e| { e.set("tdd_mode", true).raise("T202", ValidationSeverity::Error); }); });
c.secret("api_key", "MY_API_KEY", "The service key");
```

A dotted name or a family (`*` segments) has a type, an optional default and the codes it gates: while a bool setting is false, those codes are reported by no source. A preset maps each value of an enum or bool setting (the extension's own, or a peer's as `@ext:name`) to settings it sets and codes it raises, never lowers. `c.feature_flag(name, default, description)` is a bool setting. A secret is never written in `specforge.json` (E087); the extension is told only whether its variable is set.

A handler reads them with `Settings::current()`: `bool(name)`, `string(name)`, `integer(name)`, `get(name)`, `under(prefix)` for a family's keys and `secret_set(name)` (in a command, a tool, a resource or a prompt, whose text should not depend on it; a pass or validator always reads `false`, as its result must not depend on the machine). A call without a value gets the declared default. A tool's arguments never hold them. `specforge settings` lists what a project resolves them to, `specforge settings set <extension> <name> <value>` and `unset` write one into `specforge.json` after the same check the load makes (a secret is refused, ADR 0296), and `specforge schema --config` writes the project's `specforge.json` schema with them typed.

### Routes

A route is the thread `specforge trace` prints from an entity of its start kind (protocol 1.15.0, ADR 0330). Each
step selects entities from the previous step (or from the start, or a named earlier step) with selector steps, the
judged rules' grammar without its head:

```rust
c.route("requirement-thread", |r| {
    r.start("requirement")
        .description("A requirement's thread: its plans, tasks, their commits and the code items they changed, the plans' truths, and its summaries' coverage items")
        .field("proof")
        .annotate(|a| { a.of("<test.names").field("status"); })
        .step("plan", "<plan.requirements", |s| { s.label("plan"); })
        .step("task", "<task.plan", |_| {})
        .step("commit", "<commit.task", |s| { s.from_step("task").field("linked_by"); })
        .step("item", ".items_changed", |_| {})
        .step("truth", "<truth.plan", |s| { s.from_step("plan").judgement("E901"); })
        .step("deliverable", "<deliverable.requirement", |s| {
            s.from_start().label("deliverable").field("checks.ref");
        });
});
```

`<plan.requirements` selects the plans whose `requirements` names the entity, `.items_changed` the entities its
`items_changed` names. A step's `label` prints before each match's name (`plan 01-01`). An annotation prints a field of the match
(`field`), a field of the entities `of` selects from it (`<test.names` on the start: the status of the tests that name it), or its judgement by a judged rule of
the extension (`judgement`, printed `verified, fresh`); `absent` prints when there is nothing. The route (for its start
entity) and each step share `field`, `judgement` and `annotate` through the `Annotates` trait, in the prelude. `default_route()` marks
the route followed when several start at one kind. The builders don't check the route: the host's registry does,
against the loaded kinds, when the extension loads.

## Capabilities and host ports

A guest has no capability of its own: no file, socket, environment or clock beyond WASI's empty ones. It reaches an
effect only through the five `specforge:host` ports, and a call is answered from what the host decided before it
started, so nothing ever prompts mid-call.

**Declare** what the extension uses. A capability names one port and its scope, and says why, in words a person
approves on this machine:

```rust
c.capability(
    Capability::http("links")
        .hosts(&["*.example.com"])
        .methods(&[HttpMethod::Head])
        .why("check that the links the specs write answer"),
);
c.capability(Capability::fs("reports").roots(&["project"]).why("read the coverage reports"));
c.capability(Capability::git("history").why("compare a file with its last commit"));
c.capability(
    Capability::process("tests")
        .argv(&["cargo", "test"])
        .call_kinds(&[Operation::Collect])
        .why("run the project's tests"),
);
```

**Call** a port. A guest imports only the interfaces it calls, and importing one that no capability backs refuses the
load (E089):

```rust
let response = host::http::send(&HttpRequest { method: "HEAD".into(), url, ..Default::default() })?;
let report = host::fs::read("project", "target/report.json", 0)?;
let branch = host::git::branch()?;
let parsed = host::syntax::parse(&SyntaxRequest {
    source: SyntaxSource::Worktree { root: "project".into() },
    files: SyntaxFiles::Glob("src/**/*.rs".into()),
    language: "rust".into(),
    query: "(function_item name: (identifier) @name) @definition.function".into(),
})?;
```

| Port | Functions | Call kinds that may use it |
|------|-----------|----------------------------|
| `host::http` | `send` | command, MCP tool and resource, collector |
| `host::fs` | `stat`, `read`, `walk` | command, MCP tool and resource, collector |
| `host::git` | `locate`, `commit`, `merge_base`, `tree`, `sizes`, `blobs`, `branch`, `status` | command, MCP tool and resource, collector |
| `host::process` | `run` | collector |
| `host::syntax` | `parse` | command, MCP tool and resource, collector |

`host::syntax::parse` reads source with the host's tree-sitter reader (ADR 0344): `rust`, `typescript` or `tsx`, under
a named root (`SyntaxSource::Worktree`) or at a commit (`SyntaxSource::Revision`), named paths or a glob. The query
follows the tags convention: one role capture per pattern, `@definition.<kind>` or `@reference.<kind>`; every other
capture not starting with `_` is answered (`SyntaxMatch::captures`), on anonymous nodes too; text predicates are
evaluated and general ones refused. Each `SyntaxFile` is `Parsed { matches, errors }` or `NotParsed { reason }`
(`deadline`, `too_large`, `missing`, `unreadable`, `denied`, `capped`), in the order asked; a match's `parent` is the
index of the innermost match holding it, and a `SyntaxPoint` is `byte` (from 0), `line`, `col` and `byte_col` (from 1).
An answer marked `truncated` hit the answer cap: ask the rest again. An `fs` capability backs the import (a `git` one
at a revision); the host caches each file's answer by grammar, query and digest, so a second parse of unchanged files
costs nothing.

Every other call kind (a pass, a validator, a hook) is answered `Denial::CallKind` and nothing runs. Those kinds get
what they need as the call's input.

**What a guest can't do**, whatever it asks:

- see a secret: the host attaches a capability's `secret_header` to the requests it permits, and the secret never
  shows in an answer. A program a guest runs inherits no declared secret, and nothing of the host's environment but
  what a program needs to work and the names its capability's `.env(&[..])` declares;
- open the private-address opt-in, or set a program's variable its capability does not declare;
- read a file the host withholds (credentials), from disk or at a commit.

**What it gets back:** `Err(HostError::Denied(..))` for a request outside its grant (reported to the person as E090, and
to the guest as `Denial::Scope`), `Err(HostError::Failed(..))` with a stable class for a port that failed, and an answer
held to a quarter of the guest's memory, which says `truncated` when it was cut. A port's time does not count against
the guest's `execution_ms`; it is bounded by the port's own deadline and 600 s across one call.

**Test** with `testing::serve`, which puts a fake host on the thread for the length of a call. A port nobody overrode
answers `Denial::CallKind`, as it does for a call kind no port is for:

```rust
use specforge_extension_sdk::testing::{InProcessHost, serve};

struct Fake;
impl InProcessHost for Fake {
    fn git_branch(&self) -> Result<String, HostError> {
        Ok("main".to_string())
    }
}

let branch = serve(std::rc::Rc::new(Fake), || host::git::branch());
assert_eq!(branch.unwrap(), "main");
```

## Building and Testing

### Build

```bash
cd my-ext
cargo build --release          # .cargo/config.toml pins --target wasm32-wasip2
```

The output `.wasm` file is at `target/wasm32-wasip2/release/my_ext.wasm`.

`specforge extension validate` reports the protocol version the built component speaks (`protocol` under `--format json`).

### Test

An extension is tested natively (`cargo test`, no wasm build) at three depths:

- **Its logic**: plain unit tests of the functions its handlers call.
- **Its declaration**: `specforge_extension_sdk::testing::MockHost` pins the handshake and describe
  wire JSON (`assert_handshake`, `assert_describe`), and `testing::call_every_command` runs every
  declared command with every arg set, which catches a handler reading an arg its command does not
  declare (a panic here, E028 in the host); `testing::call_every_command_with` also feeds every command
  an explicit `now`, a `nonce` (32 zeros when none is given) and the `files` of the reads it declares (`CommandFeed`).
- **Its commands, as the host calls them**: `specforge_wasm::testing::InProcessRuntime` (feature
  `testing`) serves the extension's `ContributionsBuilder` through the guest's own routing
  (`Served`, what `component_guest!` calls), and `ExtensionCalls::run_command` calls a command
  exactly as the CLI and MCP do: the typed `CommandInput` (the graph as the host renders it), the
  strictly decoded `CommandOutput`, a failure as E028.

```toml
[dev-dependencies]
specforge-extension-sdk = { version = "0.3.0", features = ["testing"] }   # MockHost, call_every_command
```

`specforge-wasm`'s `InProcessRuntime` and `specforge-test` are not published: a test in this
repository takes them by path; an extension outside it tests its
declaration with `MockHost` and `call_every_command`, and its commands through
`specforge extension build` and `validate`. The in-repository harness looks like this:

```rust
use specforge_protocol_types::{CommandEvidence, CommandFormat, CommandInput, RawGraph};
use specforge_test::prelude::*;
use specforge_wasm::{ExtensionCalls, testing::InProcessRuntime};

#[specforge_test(requirement = "count_widgets")]
fn an_empty_graph_has_no_widgets() {
    let runtime = InProcessRuntime::new().with(crate::specforge_extension_build);
    let input = CommandInput {
        args: serde_json::Map::new(),
        cwd: "/p".into(),
        format: CommandFormat::Json,
        today: "2026-10-08".into(),
        graph: RawGraph::new(r#"{"nodes":[],"edges":[]}"#.into()).unwrap(),
        evidence: CommandEvidence::None,
    };
    let out = ExtensionCalls::new(&runtime)
        .run_command("@acme/widgets", "cmd__widgets_count", &input)
        .unwrap();
    assert_eq!((out.exit_code, out.stdout.as_str()), (0, "{\"count\":0}"));
}
```

The in-process runtime runs the guest unsandboxed, in the test's process: the sandbox, the deadline
and the component's stack are proven only through the component runtime (`specforge-component`'s
tests of the vendored blob). A host-side test (of the host, or of how it reads an extension) uses
the same runtime and loads the declaration with `specforge_wasm::protocol::load_declaration`;
answers no SDK guest gives (a trap, bytes that do not parse) are given with `answer_raw`.

### Install

`specforge add` copies the component into the project and registers it in `specforge.json`. Name the crate
directory (its `target/wasm32-wasip2/release` component) or the `.wasm` file:

```bash
specforge add ./my-ext
specforge add ./my-ext/target/wasm32-wasip2/release/my_ext.wasm
```

A builtin is added by name, and a published extension by name and version from a configured registry
([registry trust](registry-trust.md)):

```bash
specforge add @code/core
specforge add @you/my-ext@0.1.0
```

## Enhancement-Only Extensions

Extensions that contribute no entity kinds of their own -- only enhancements to other extensions' entity kinds -- follow the same structure and declare zero kinds:

```rust
use specforge_extension_sdk::prelude::*;

#[specforge_extension_sdk::extension(name = "@acme/gherkin", short = "gherkin")]
struct Gherkin;

impl Contributions for Gherkin {
    fn contribute(c: &mut ContributionsBuilder) {
        c.peer("@gsd/core", "^1.0");
        c.peer("@specforge/checks", "^1.0");
        c.enhance("requirement", |e| {
            e.field("gherkin", |f| {
                f.field_type(FieldType::StringList)
                    .description("BDD scenario files")
                    .file(Root::Spec);
            });
        });
    }
}
```

An enhancement's fields are your extension's. If the kind's extension may be absent, declare it with `c.optional_peer(..)`: the host then skips the enhancement silently instead of reporting I004.

Running Cucumber and mapping its results would be a separate runner extension with a collector; see [Collectors](#collectors).

## Related Documentation

- [Extension Protocol](extension-protocol.md) -- the wire protocol this SDK implements
- [Extension Inventory](extension-inventory.md) -- the builtin extensions
- [Extension Model](extension-model.md) -- the broader extension architecture (extensions, providers, renderers)
- [Entity Model](entity-model.md) -- entity kinds, edge types, and validation rules

> 📖 New to extension authoring? Follow the step-by-step tutorial:
> **[Extending SpecForge — Zero to Production](guides/extending-specforge.md)**.
