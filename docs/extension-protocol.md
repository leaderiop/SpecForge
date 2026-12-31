# Extension Protocol

The Extension Protocol is how an extension teaches SpecForge a domain. SpecForge's compiler knows no domain: the grammar has five structural keywords (`spec`, `ref`, `use`, `defaults` and the reserved `define`), and every other kind a project writes — the builtin `requirement` and `phase` of `@gsd/core` as much as a third party's `procedure` or `campaign` — enters through this protocol. An extension is a Wasm component; it declares itself, and the host reads that declaration from the binary, never from a file beside it.

Most authors never see the wire: the [extension SDK](extension-sdk.md) builds the declaration and serves every call from Rust ([tutorial](guides/extending-specforge.md)). This page is the reference underneath, for the host's side and for a guest written in another language.

## Overview

Extensions are Wasm components that the host loads, interrogates, and invokes at runtime. The protocol has three phases: **handshake**, **describe** and **operate**; the host may drop and reload an extension at any time (see [Reloading extensions](#reloading-extensions)). The host drives all interactions. Extensions never call the host: they answer the call they are given, with the input it carries.

This design upholds Principle 2 (the compiler knows nothing about your domain) by ensuring that all domain vocabulary enters the compiler through a single, uniform protocol. The host does not know what an extension will contribute until it asks.

```
Host                                Extension (.wasm)
 |                                        |
 |-- load wasm binary ------------------>|
 |                                        |
 |-- __handshake(host_version) --------->|
 |<-- name, version, protocol_version, --|
 |    peer_dependencies, sandbox_policy   |
 |                                        |
 |-- __describe("entities") ------------>|
 |<-- entity kind descriptors ------------|
 |                                        |
 |-- __describe("edges") --------------->|
 |<-- edge type descriptors --------------|
 |                                        |
 |-- __describe("validation_rules") ---->|
 |<-- validation rule descriptors --------|
 |                                        |
 |   ... every declared category, once    |
 |                                        |
 |-- (register contributions) ---------->|  (internal)
 |                                        |
 |-- cmd__validate(args) --------------->|  (on demand)
 |<-- result -----------------------------|
 |                                        |
 |-- (reload: specforge.json changed) -->|  (from the top)
```

## Discovery Protocol

### Handshake

The handshake is the first call the host makes after loading a Wasm binary. It establishes identity, compatibility and the extension's metadata.

**Export:** `__handshake`

**Input:**

```json
{ "host_version": "2.3.0" }
```

**Output** (`specforge_protocol_types::HandshakeResponse`):

```json
{
  "protocol_version": "2.3.0",
  "name": "@gsd/core",
  "version": "1.1.0",
  "peer_dependencies": [
    { "name": "@code/core", "version": "^1.0", "optional": true },
    { "name": "@specforge/checks", "version": "^1.0", "optional": false }
  ],
  "sandbox_policy": null,
  "ext_short": "gsd",
  "description": "GSD in SpecForge: project, roadmap, plans, execution, verification and their checks",
  "keywords": ["tracks:gsd-core@1.24.0"]
}
```

Peer dependencies are SemVer ranges read as Cargo reads them; one rule judges them against the loaded versions (E027; a range that is not SemVer is E073, ADR 0041). Extensions load in `specforge.json` order, except that each loads after its peers. A cycle among **required** peers is one E027 naming its extensions. **Optional** peers are only a preference: extensions may name each other as optional peers, and the host adds the optional edges after the required ones in name order, skipping any that would close a cycle. A rule on another extension's kind that this one works without uses the rule's `target_extension` (see "Category: validation_rules"), not a peer.

`protocol_version`, `name`, `version`, `peer_dependencies` and `sandbox_policy` are required on the wire (`sandbox_policy` may be `null`: the extension then runs under the host's ceiling; see Sandbox). The others are optional and omitted when absent:

- `starter_template`: the text of the starter `.spec` file `specforge init` writes for a project that enables the extension, `{project}` standing for the project's entity id and `{version}` for its version, each filled in escaped as the inside of a `.spec` string (write them between quotes). When several enabled extensions declare one, `init` uses the first listed in `specforge.json`. SDK: `ContributionsBuilder::starter_template`.
- `migration_hook`: the export `specforge migrate` calls before it writes the migrated files, with their names. SDK: `ContributionsBuilder::migration_hook`.
- `theme_color`: the hex colour (`#rgb`, `#rrggbb` or `#rrggbbaa`) the `model` and `outline` diagrams draw the extension in; grey otherwise. SDK: `ContributionsBuilder::theme_color`.
- `ext_short`: the short name that routes the extension's commands, `specforge <ext_short> <command>` on the CLI and `specforge.<ext_short>.<id>` over MCP. Lowercase kebab case (`[a-z][a-z0-9-]*`); a malformed one is E030, and none of the extension's commands, prompts, slash commands and hooks is routed. Absent, it is the name's last segment (`@rust/cargo` is `cargo`), held to the same form once something is routed under it. SDK: `#[extension(short = "...")]`, checked at compile time.
- `description` and `keywords`: what a package registry shows for the extension. `specforge publish` uploads them with the rest of the declaration. SDK: `#[extension(description = "...")]`, `ExtensionMeta::keywords`.
- `providers`: `true` when the extension implements configured providers (a `specforge.json` `providers` entry may name it; W118 otherwise). SDK: `ContributionsBuilder::providers`.

What an extension contributes is what it declares in the describe categories; nothing on the handshake says it (ADR 0050).

The host checks `protocol_version`: a major version other than its own fails the extension's load (E088, saying which side is behind), and so does a newer minor of its major (E088, see Protocol Versions); one that is not semver fails the handshake (E028); its handshake's `sandbox_policy` limits every later call into it (see Sandbox).

### Describe

After the handshake, the host calls `__describe(category)` once for each category it reads, always, in this order: `entities`, `edges`, `shared_fields`, `enhancements`, `validation_rules`, `surfaces`, `collectors`, `passes`, `feature_flags`, `codes`, `settings`, `routes`, `capabilities`, `checkers`, `contexts` (`specforge_protocol_types::DECLARED_CATEGORIES`). Together with the handshake they are the extension's **declaration** (`specforge_protocol_types::ExtensionDeclaration`, ADR 0012): the host loads it once per environment load (`specforge_wasm::protocol::load_declaration`) and nothing describes a category again. A guest whose handshake `protocol_version` is older than 1.7 is not asked for `codes`, and one older than 1.8 is not asked for `settings` (the host compares `(major, minor)` as numbers); each loads with none. An extension answers every supported category, `[]` when it contributes nothing to it; the SDK does.

A category whose answer fails or doesn't parse as its descriptors fails the extension's load (E028), naming the category. An item key a descriptor doesn't define is ignored and reported (W138), naming the extension, the category, the item and the key.

Every string of a handshake or describe answer is one of three things (`specforge_wasm::protocol::words` lists each member):

- **A value**: what a program or the extension itself is given. A capability's `argv`, `filter` and config `template`, a `default` or `default_value`, an allowed value (`enum_values`, an arg's `values`, `complete_when.values`, `constraint.values`), a rule's `constraint.pattern`, a check's `args`, a preset's picked keys and settings, `input_schema`, `output_schema` (what names a property in them is a name), and `starter_template`. It is kept exactly as it was declared: a two-line `sh -c` script runs as two lines, and a regular expression written over several lines matches as written. One is refused (E028, naming the field): an allowed value or a default of an entity's field that holds a control or a bidirectional character other than a tab or a line break, since no `.spec` file can hold it. Where the host shows one it masks a credential and escapes a control character, there and only there. A value shown masked (`‹masked›`, and `‹masked› (2)` beside another) cannot be sent back: what a caller was shown is not the value, and the refusal says so. So an allowed value or a default that reads as a credential is one no caller can pick from what it is shown: declare none. In a schema, a reference into its own document (`#…`) is exact; one to another document is a URL the host never fetches, and is shown as text.
- **A name**: what the host looks up, matches, routes or writes in a file another program reads. An id, a kind, a field, an edge label, a category, an export, a code, a setting's key, a tool class, a path, a glob, a host, an environment variable, a version. It is exact, and one that holds a control or a bidirectional character fails the load (E028), naming the item and the member.
- **A word**: what a person or a model reads. A title, a description, a message, an install line, an attribution. A credential's shape in it is masked and each control or bidirectional character is written as its escape (`\u{1b}`), never stripped, so it acts on no terminal; a line break reads `\n`, and a space where a host's front matter holds the word (the title and description of a command or a prompt, the description of an agent or a skill, an `argument_hint`).

Two answers are read as sent: a command's `stdout`/`stderr` and an MCP tool's or resource's answer, which are the extension's own output.

**Export:** `__describe`

**Input:**

```json
{
  "category": "entities"
}
```

**Output:**

```json
{
  "category": "entities",
  "items": [ ... ]
}
```

`items` is an array of the category's descriptors.

### Describe Categories

| Category | What it returns | Read by the host |
|----------|----------------|--------------------------|
| `entities` | Entity kind descriptors (keyword, fields, LSP and DOT metadata) | Always |
| `edges` | Edge type descriptors (label, source/target kind, visual style) | Always |
| `shared_fields` | Field descriptors every kind of the extension gets (a kind's own field of the same name wins) | Always |
| `enhancements` | Fields and verify kinds added to other extensions' entity kinds | Always |
| `validation_rules` | Declarative and custom validation rule descriptors | Always |
| `surfaces` | One descriptor of the CLI commands, MCP tools and MCP resources, or none | Always |
| `collectors` | Test result collector descriptors | Always |
| `passes` | Compiler pass descriptors with ordering constraints | Always |
| `feature_flags` | Feature flag descriptors, each read as a bool setting (below) | Always |
| `codes` | The extension's diagnostic code catalog (protocol 1.7.0) | Always, from a guest of 1.7 or later |
| `settings` | Typed settings, presets and secrets (protocol 1.8.0) | Always, from a guest of 1.8 or later |
| `routes` | The routes `specforge trace` follows from a kind (protocol 1.15.0) | Always, from a guest of 1.15 or later |
| `capabilities` | What the extension may make the host do, each on one port under a scope name (ADR 0335 D2, protocol 2.0.0) | Always, from a guest of 2.0 or later |
| `checkers` | The value checkers it declares, which a field's `checks` name (ADR 0336, protocol 2.0.0) | Always, from a guest of 2.0 or later |

### Inputs (2.0.0, ADR 0337)

What a pass, command, prompt, hook or collector needs the host to read for it before the call, it declares as one list,
`inputs`, of tagged items. Each item names its kind in `input`; the host serves what the call's kind is served and
nothing else:

| `input` | Keys | Served to | The call's input carries |
|---|---|---|---|
| `files` | `name`, `field` or `glob`, `root`?, `text`?, `text_max`? | pass, command, collector | `files`, the facts (and capped text) under `name` (see "File reads" under [Category: passes](#category-passes)) |
| `tests` | | pass | `test_results`, the recorded test report |
| `state` | | command, prompt, hook | `state`, the extension's state |
| `graph` | | prompt, hook | `graph` |
| `slash_commands` | | prompt | `slash_commands` |
| `git` | `status`?, `when`? | hook | `git`; with `"status": true` its typed `status`, `{"branch": {"oid"?, "head"?, "upstream"?, "ahead", "behind"}, "entries": [{"kind", "path", "orig_path"?, "index"?, "worktree"?}]}`; `when` names a bool setting the facts are collected under |
| `setting` | `extension`, `name` | hook | `other_settings["<extension>:<name>"]` |
| `check_outcomes` | | collector | `check_outcomes`, each checked value's outcome (see [Category: collectors](#category-collectors)) |
| `facts` | `kinds` | pass, collector | a pass's `entities` hold the facts of those collected kinds beside the authored entities, and a pass that declares none is sent no fact (ADR 0353); a collector's `facts`, the admitted facts of those collected kinds, sorted by kind and id: those the collectors that ran before it in this collect answered, else the stores `specforge-harness` records (ADR 0345 D3, see [Category: collectors](#category-collectors)) |
| `delta` | `kinds` | pass | `delta`, what changed of those kinds since a base the host names: the changed nodes and the edges with an end of one of them, never their content (2.3.0, ADR 0376 D6, see [Category: passes](#category-passes)); a pass that declares none is sent no `delta` |

An input the call's kind is not served, a second `tests`, `state`, `graph`, `slash_commands`, `git`, `check_outcomes`,
`facts` or `delta` input, a `facts` input with no kind or naming a kind no loaded extension declares
`writer: "collector"`, a `delta` input with no kind or naming a kind that is neither a core node kind nor declared by a
loaded extension (authored or collector-written), or a `setting` that names the call's own extension (read it with
`Settings::current`) or no extension and setting, is W021 and served empty; the call is kept. A `facts` or `delta`
kind that only an optional peer the project does not load declares is no W021: it is inert, and nothing of it is
sent. A key no input defines is W138. Protocol 1.x spelled these as `reads`,
`reads_tests`, `reads_state`, `reads_graph`, `reads_slash_commands`, `reads_git`, `reads_git_status`, `git_when` and
`reads_settings`; a 2.0.0 host reads none of them.

```json
"inputs": [
  { "input": "files", "name": "sources", "glob": "src/**/*.rs", "text": true },
  { "input": "state" },
  { "input": "git", "status": true, "when": "statusline.show_git" }
]
```

### Category: entities

Returns entity kind descriptors. Each descriptor declares a kind, its fields, and metadata for LSP and DOT rendering.
The example is `@gsd/core`'s `requirement`, cut to a few of its keys and two of its fields, at the values its pinned
declaration holds; `@gsd/core` leaves `keyword` unset (the kind is its `name`), and the LSP and DOT keys too.

```json
{
  "category": "entities",
  "items": [
    {
      "name": "requirement",
      "description": "A requirement, named by its GSD id such as AUTH-01 (GSD REQUIREMENTS.md)",
      "testable": false,
      "singleton": false,
      "supports_verify": false,
      "verify_kinds": [],
      "has_body_parser": false,
      "open_fields": false,
      "fields": [
        {
          "name": "text",
          "field_type": "string",
          "required": true,
          "description": "the description after the ID"
        },
        {
          "name": "tier",
          "field_type": "enum",
          "enum_values": ["v1", "v2", "out_of_scope"],
          "required": true,
          "description": "v1, v2 or Out of Scope (upstream: the heading it sits under)"
        }
      ]
    }
  ]
}
```

`testable`, `supports_verify` and `verify_kinds` (the kinds a `verify` statement may name) stay on the wire until a
later protocol bump (ADR 0394 D5); no surviving builtin sets them, so they take effect only for a third party's kind.

A kind may add `"scoped_by": "<field>"` (protocol 1.7.0, ADR 0284): the name of one optional `reference` field with a target kind. The target kind then opens a scope, an entity's name is unique within its scope, and its id is its scope's path and its name (`v1.0/03/D-01`). A pass's `PassEntity.id` and edge ends are such paths, so a pass that keys its own tables by id keeps working unchanged.

Optional flags, `false` and omitted from the wire unless set (ADR 0007): on
a kind, `contract_target` (a reference field that targets the kind is a
contract obligation, A010) and `declares_types` (its entity ids are the type
names custom validators receive as `declared_types`) and `never_inferred` (2.3.0, ADR 0397 D8: an agent never
identifies its entities by inference from a codebase, since each is a record of the work as it is done; the MCP infer
workflow's step 2 leaves the kind out); on a field, `normative`
(the review document quotes it whole), `headline` (the context export lifts it, as its field text, to the
node's top level; with `normative`, it is the statement MCP `inspect` reports
as `contract`) and `exempts_obligations` (an entity that sets it owes no
`verify` obligations). `exempts_obligations` stays until a later protocol bump (ADR 0394 D5); no surviving builtin sets it or
`contract_target`.

Field types (`specforge_protocol_types::FieldType`): `string`, `integer`, `number` (an exact decimal of at most 15
significant digits, 2.2.0, ADR 0361),
`bool`, `date` (one calendar day, `YYYY-MM-DD`, written as a string), `enum` (values in `enum_values`), `enum_list` (a list of those values, each once), `identifier` (one word from an open set, written bare), `string_list`, `reference`,
`reference_list`, `block` and `block_list` (protocol 1.7.0, ADR 0285). The host also reads the `_type`-suffixed
spellings (`string_type`, ...) and `boolean`; an unknown type drops the
field with W019. Every host output names a field type by these names — the
Graph Protocol schema and exports, the published JSON Schema, the model,
hover and E061; the older spellings are read, never written (ADR 0034).

What a field takes and what is written for it (ADR 0064): `string` takes text, a bare word, a date, a type
union or an `expr { }` group, and is written as a string (a group as its conjuncts, one per line); `enum` one of
its `enum_values`; `identifier` one word (letters, digits and `_`, starting with a letter or `_`), written as a string; `integer` and `bool` their JSON scalars; `number` one decimal word (`0.75`, `-0.25`, `1.5e3`), written as a JSON number (an integer when whole and within `u64`, `100` never `100.0`), E061 for a word that is no decimal, more than 15 significant digits or a value outside binary64's normal range; `date` one calendar day, `YYYY-MM-DD`, written as a string (a quoted day is read as the day); `reference` one id, written as a string;
`string_list` and `reference_list` a list (a single value is stored as a one-item list; a list is stored as written), written as an
array of strings; `enum_list` a list of its `enum_values` (a word twice is E061), written as an array of strings; `block` a block, written as an object of its entries, and, when the field declares `members`, an object of those members; `block_list` a list of blocks, `[ { phase 02 provides "x" } { .. } ]` (commas optional, `specforge format` writes none), written as an array of objects. Anything else is E061.

A field of 1.7.0 may also declare: `members`, the fields of a `block` or of each `block_list` item (field descriptors themselves, nested to any depth; a member may not declare `derived_from`); `target_kinds`, the kinds a `reference` or `reference_list` may name (a union, exclusive with `target_kind`; a scope field names one kind); and `minimum` and `maximum`, an `integer`'s inclusive bounds (E061 outside them); a `number`'s bounds (2.2.0) are decimals, compared exactly, and a bound its type cannot read (a fraction on an `integer`, more than 15 significant digits on a `number`) is W021 and dropped. A field whose values name files carries a check on `@specforge/checks:file` (`checks`, below) with the root its paths start from. A member is addressed by its declared path, `requires.phase`; the edge a reference member writes is labelled by it. A pass's `PassEntity.values` and a validator's `ValidatorEntity.values` carry a field that declares members as structured JSON, keyed by field name, while `fields` keeps its text.

A field of 2.0.0 may also declare `checks` (ADR 0336), the checks its values pass, run in order (see
[Category: checkers](#category-checkers)): `{"checker": "<name>", "args": {..}}`, or `{"any_of": [..]}`, one level deep,
which passes when one branch yields no error. A bare name is the extension's own checker; another extension's is written
`@acme/x:<name>`, and that extension must be a declared peer (W019). A check of an optional peer that is not loaded is
inert: the schema and the hover say so. The value stays plain in its field type's form: nothing about a check is written
in a `.spec` file. A `.spec` path may name its root, `"<root>/rest"` (`spec`, `project` or a root `specforge.json` names).
A field of 1.8.0 may also declare who writes it (ADR 0287): `writer`, `"computed"` (a compute pass gives the value; a value written by hand is E082) or `"harness"` (a command's plan sets it and the host records it in `specforge-harness`; a value with no line there is E083); `immutable` (a value that differs from its git baseline is E084; unset at the baseline, it may be set once); and `append_only` (a list that rewrites its baseline's items is E085). A kind may declare `append_only` too: an entity of it that the baseline holds and the project does not is E085. A field nested under `members` declares the same. A `computed` or `harness` field is never completed or offered by an editor, and a computed value is shown marked `computed`. `lifecycle_field` on a kind is read and ignored. A field of 2.1.0 may declare `writer: "context"` (ADR 0356 D9): only the host's record of a context route's pack writes it, a block of exactly `route` (string), `digest` (string) and `max_tokens` (integer; the cap the read stated, absent when it stated none) (any other shape, or one on a member, is W021 and the writer dropped); a typed edit of it from any origin is refused `context_field`, the ledger records it as a harness value (E083 without its line), and no entity, judged input or pack section digest reads it. A field, a block member or a kind of 1.9.0 may declare `writer: "human"` (ADR 0289): only a person writes it, and an extension's plan, the MCP tools and a non-interactive CLI are refused `human_only`; a `required` field of a kind that is not human-only is W021, since an agent could then create no entity. A set, unset or link of an existing human-only entity is refused the same way, and so is an agent's delete of an entity holding a value a person wrote (a human-only field, or a block member declared human); computed and harness values are not checked on delete (ADR 0298).

A field of 2.0.0 that declares `checks` may also declare `checks_while` (ADR 0350): `"complete"`, its checks wait
until its holder's owner is complete (`complete_when`, its kind's or its nearest scope ancestor's; a **planned** value,
whose row says `planned` meanwhile and whose written path form alone is read: E094, E095, W175), or `"pending"`, they
run only while the owner is pending (a **while-open** value, whose row says `closed` once the owner is complete). Owner
state is read on the merged snapshot, after the compute passes. A gated value is no judged input. A word other than
these two, a field with no check, or a kind with no `complete_when` along its scope chain is W199: the gate is dropped
and the checks run on every value.

**A collector-written kind (ADR 0327, 1.15.0).** A kind may declare `writer: "collector"` and `schemes`, the
prefixes of its ids (`"schemes": ["js"]` for ids such as `js:pkg/a.test.js#name`): its entities are a collector's
`facts`, never written in a `.spec` file (E115), and the kernel names no such kind. A kind's writer other than
`human` or `collector`, `schemes` on a kind no collector writes, a scheme that is no lowercase name or one a
configured provider registers are W021 and dropped; a collected kind left with no scheme is W021 too. A field that
declares `writer: "collector"` is W021 and loses its writer: a collector writes whole entities.
A collector-written kind may also name `result`, the `enum` field holding a fact's result, its values test statuses
(`passed`, `failed`, `skipped`; ADR 0329 D3): what a reader of a reference to the fact takes as the fact's own result
(`@code/core`'s `test` names `status`). On a kind no collector writes, naming a field the kind does not declare or one
that is no `enum`, or an enum with another value, it is W021 and dropped.

**When a kind's entities are complete (ADR 0329 D4, 1.15.0).** A kind may declare `complete_when`, `{"field",
"values"}`: its entities are complete while `field` holds one of `values`, and pending otherwise, unwritten included. A
`field` that is no `enum` field of the kind, or a value outside its `enum_values`, is W021 and the declaration is
dropped. A pass reads it as `PassEntity.pending` (below).

How a value is written in `.spec` follows the type (ADR 0147): `enum`, `identifier`, `reference` and each `reference_list`
item bare; `string` and each `string_list` item quoted. `specforge format` writes it and `check` warns W159 on the other form. A command's
`graph` input, the exports and MCP carry exactly these forms.

### Category: edges

Returns edge type descriptors. Each descriptor declares a labeled relationship between entity kinds.

```json
{
  "category": "edges",
  "items": [
    {
      "label": "PhaseRequirements",
      "source_kind": "phase",
      "target_kind": "requirement"
    }
  ]
}
```

The example is `@gsd/core`'s, a phase's requirements. `description`, `edge_style`, `edge_color` and `edge_arrowhead`
are optional; `@gsd/core` sets none of them.

### Category: shared_fields

Returns the field descriptors every entity kind of the extension gets; a kind's own field of the same name wins.

```json
{
  "category": "shared_fields",
  "items": [
    {
      "name": "tags",
      "field_type": "string_list",
      "description": "Freeform labels"
    }
  ]
}
```

### Category: enhancements

Returns field enhancements that add fields to entity kinds owned by other extensions. This is the mechanism for cross-extension composition. The example is a third party's `@acme/equipment` adding a field to `procedure`, a kind of another third party's extension.

```json
{
  "category": "enhancements",
  "items": [
    {
      "target_kind": "procedure",
      "fields": [
        {
          "name": "instruments",
          "field_type": "reference_list",
          "edge": "ProcedureUsesInstrument",
          "target_kind": "instrument",
          "description": "Instruments this procedure uses"
        }
      ]
    }
  ]
}
```

### Category: validation_rules

Returns both declarative rules (pattern-based, evaluated by the host) and custom rules (Wasm-backed, evaluated by calling extension exports). The example is two rules of the `@example/marketing` extension ([`examples/marketing/extension/src/lib.rs`](../examples/marketing/extension/src/lib.rs)).

```json
{
  "category": "validation_rules",
  "items": [
    {
      "code": "E901",
      "severity": "error",
      "message_template": "campaign '{id}' targets no audience",
      "check": "no_outgoing_edges",
      "target_kind": "campaign",
      "edge_type": "CampaignTargetsAudience"
    },
    {
      "code": "E903",
      "severity": "error",
      "message_template": "campaign '{id}' ends ({value}) before it starts",
      "check": "custom",
      "target_kind": "campaign",
      "wasm_function": "validate__e903"
    }
  ]
}
```

A rule's code is described in the `codes` category, not on the rule.

The host credits the fields to the answering extension and reads the kind's owner from its kind registry (ADR 0096).

Check kinds (`specforge_protocol_types::CheckKind`). The descriptor stays flat
and string-typed on the wire; the host's registry build turns each rule into a
typed rule (`specforge_registry::rules`, ADR 0020) and checks its shape against
this table. A rule missing what its check **requires** (or with an unknown
check) is **W112** and is not registered. A property its check does **not read**
is **W147**: the rule is registered without it. `field` is never W147: every
check's message reads it as the default `{field}`, and its text as the default
`{value}`. `{allowed}` is the values of a `one_of` constraint (on
`field_value_constraint` or `verify_kind_allowlist`), joined by `, `; any other
check leaves it as written.

A rule of `check: "judged"` (1.9.0, ADR 0290) holds while a fresh `verdict` of its `judge` says so, instead of computing
anything. The `judge` is a word naming an agent of the extension or of a declared peer, or, since 1.11.0 (ADR 0295),
`prompt:<id>`, a prompt of **the rule's own extension** (a prompt of a peer is not a judge); any other judge is W112.
A rendered prompt then lists the rules it judges under `judged` in its payload. Its `judged` descriptor is `{judge, outcomes, passing, targets: [{kind, inputs: [{name, selector}], unless_set, judged_while}],
values, outcome_fields}`; an entity that writes an `unless_set` field owes no verdict, and since 2.2.0 (ADR 0362) a
target's `judged_while` (`complete` or `pending`, an owner state) judges an entity only in that owner state, read on
the merged snapshot after the compute passes, which still read every judgement; the kind or a scope ancestor declares
`complete_when`, and the rule binds no `values` or `outcome_fields` of that kind (W112 otherwise); selectors are `self`, `Kind`, `.field`, `<Kind.field`, `file(..)` and `test(..)`
([guide](guides/judged-rules.md)); since 2.1.0 a kind may carry a field filter, `Kind[field=value|…]`, keeping only
the entities whose authored string, enum, bool or integer field holds one of the values (ADR 0356 D13). The host evaluates it after the graph build and before the compute passes: a
`PassEntity` then carries its `judgements` (`{rule, state, passed, outcome?, at?, changed?, files?}`, gated rules
absent), a graph node and a baseline entity (`PassBaselineEntity`) the same, and a `V` field (`writer: "verdict"`)
takes the outcome or a `values` member of a fresh verdict. `verdict <rule> <outcome> { judge model at cited
cited_tests inputs findings values }` is a member of an entity's block, written through `set_verdict`; W168 is a
verdict that cannot be read, I205 test inputs not judged, E082 a `V` field written by hand and E083 a verdict with no
ledger line.

| Check | Fires when | Requires (W112 when missing) | Reads | W147 when set |
|-------|------------|------------------------------|-------|---------------|
| `no_incoming_edges` | no edge points at the entity (only edges of `edge_type`, from its source kind, when set) | — | `edge_type` | `constraint`, `wasm_function` |
| `no_outgoing_edges` | the entity points at nothing: no field writes a reference (resolved or not; one that does not resolve is E003, reported alone) and no edge leaves it (only `edge_type`'s fields and edges, to its target kind, when set) | — | `edge_type` | `constraint`, `wasm_function` |
| `no_edges` | no edge points at the entity and it points at nothing (as `no_outgoing_edges`) | — | — | `edge_type`, `constraint`, `wasm_function` |
| `missing_field_when_flag_set` | `field` is absent (when `field` is `verify`, the entity's `verify` statements; an entity owing none is exempt) | `field` | `field` | `edge_type`, `constraint`, `wasm_function` |
| `missing_required_field` | `field` is absent | `field` | `field` | `edge_type`, `constraint`, `wasm_function` |
| `field_value_constraint` | `field`'s value breaks the constraint | `field`; a constraint `non_empty`, `one_of` with values, or `matches` with a `pattern` that compiles | the constraint | `edge_type`, `wasm_function`; `pattern` on `non_empty`/`one_of`; `values` on `non_empty`/`matches` |
| `conditional_field_required` | `field` is absent or empty while the field named by `constraint.pattern` holds one of `constraint.values` | `field`; `constraint.pattern` and non-empty `constraint.values` | constraint kind `when_field_equals` | `edge_type`, `wasm_function`; any other constraint kind (read as `when_field_equals`) |
| `cycle_detection` | the entity sits on a cycle of `edge_type` edges, following every field that writes it | `edge_type` | `target_kind` (unset: every authored entity) | `constraint`, `wasm_function` |
| `verify_kind_allowlist` | a `verify` kind is not in `constraint.values` | a constraint with non-empty `values`; a target kind that accepts `verify` | constraint kind `one_of` | `edge_type`, `wasm_function`; `pattern`; any other constraint kind (read as `one_of`) |
| `no_verify_statements` | a testable entity declares no `verify` obligations (or does not write `field` when it names another obligation field) | a target kind that accepts `verify` (for `verify` statements) | `field` (default `verify`) | `edge_type`, `constraint`, `wasm_function` |
| `custom` | the rule's `wasm_function` export answers `fail` | `wasm_function` | — | `edge_type`, `constraint` |

A rule with no `target_kind` judges every authored entity and no fact (ADR 0353): a rule over a collector's kind names
it. A check kind outside this table is W112, and the rule is not registered. `file_exists`, the
host's file rule before ADR 0336, names `@specforge/checks:file` in its W112: a field whose values name files carries
that check.

Constraint kinds (`specforge_protocol_types::ConstraintKind`): `non_empty`,
`one_of` and `matches` (regex in `pattern`) for `field_value_constraint`;
`when_field_equals` (condition field in `pattern`, triggering values in
`values`) for `conditional_field_required`; `one_of` for
`verify_kind_allowlist`. Any other kind on a `field_value_constraint` rule
drops the rule with W112.

References resolve against the loaded registries. A rule whose target kind or
edge type no loaded extension declares reports nothing (it belongs to an
extension that is not installed); an edge type resolves through the edge
registry only, never as a field name. A target kind or edge type that neither
the extension, its declared peers nor the rule's `target_extension` declare is
**W021** (anything goes while a named peer is not loaded).

`target_extension` (optional, protocol `1.1.0`) names the extension whose kind
or edge type a rule is about when that is neither the declaring extension nor
one of its declared peers: a rule on another extension's kind that this one
works without. No peer dependency is needed (a peer orders extension loading
and pins a version range). While the named extension is not loaded, that rule
alone is inert and costs no W021; loaded but without the kind or edge type, it
is W021. With no `target_extension`, a kind only a non-peer extension declares
is W021 suggesting it. A `custom` rule's function is probed once at load
(W112 when it cannot answer); a function that fails on real entities during a
check is **W148**, once per rule, its data listing every entity that was not
checked.

### Category: surfaces

Returns CLI command, MCP tool, and MCP resource descriptors. CLI commands auto-promote to MCP tools. Each surface declares its arguments and export name.

```json
{
  "category": "surfaces",
  "items": [{
    "commands": [
      {
        "id": "validate",
        "title": "Run validation",
        "description": "Run product validation rules",
        "category": "analysis",
        "export": "cmd__validate",
        "args": [
          { "name": "target", "arg_type": "string", "required": true, "description": "The entity to validate" },
          { "name": "profile", "arg_type": { "enum": { "values": ["default", "strict"] } }, "default_value": "default", "description": "Lint profile" },
          { "name": "limit", "arg_type": "integer", "minimum": 0, "description": "Report at most this many" },
          { "name": "details", "arg_type": "bool", "description": "Show each finding" }
        ]
      }
    ],
    "mcp_tools": [
      {
        "name": "acme.model",
        "description": "Generate entity model",
        "category": "visualization",
        "export": "mcp__acme_model",
        "input_schema": { "type": "object", "properties": { "format": { "type": "string" } } }
      }
    ],
    "mcp_resources": [
      {
        "uri_template": "specforge://ext/acme/{kind}",
        "name": "entity_list",
        "description": "List entities by kind",
        "mime_type": "application/json",
        "export": "mcp__entity_list"
      }
    ]
  }]
}
```

A command arg declares `name`, `arg_type` (`"string"`, `"path"`, `"bool"`, `"integer"`, or
`{"enum": {"values": [..]}}`), and optionally `required`, `default_value` (a string, read as the arg's
type), `description` and `minimum` (the least value of an integer arg: `0` for a count; a host or guest
that does not know the field ignores it). The host reads the declaration by one rule, the SDK's too
(`specforge_protocol_types::command_args`, ADR 0017):

- **Refused declarations.** A command with an arg named `path`, `format` or `help` (the host's own
  options), two args whose names spell one option (`all_kinds`, `all-kinds`), a flag or a required arg
  with a default, or a default its type refuses, runs on no surface: the CLI refuses it (exit 2) and MCP
  serves no tool for it (I017). The SDK refuses to build such an extension.
- **Refused MCP tools.** An explicit MCP tool whose `input_schema` declares `path` (a property or a
  required name) is not served (I017): `path` is the call target's, taken out of every call before the
  tool's export or schema check sees it (ADR 0239). The host and the SDK read one rule
  (`specforge_protocol_types::tool_input`): the SDK refuses to build such an extension.
- **Normalized args.** Both surfaces send a `cmd__` export the same args for the same input: every
  declared arg the caller set, as its type (an integer or a flag may come as the string a command line
  gives); an absent arg its default; an unset flag `false` (a flag is never required). A missing
  required arg, a value of another type or below the minimum, or an undeclared argument is refused
  before the export runs, as one `{"code": "INVALID_INPUT", "message", "suggestion"?}` object on the
  command line and as `invalid_input` naming the arg over MCP.
- **The MCP tool** of a command is `specforge.<short>.<id>`; its `inputSchema` states each arg's type,
  values, minimum, default and description, `required` lists the required args that are not flags, and
  `additionalProperties` is `false`.

- **Human-attested (1.12.0, ADR 0301).** A command may declare `human: true` (it must `writes`, else W021 and it is
  dropped): it records what a person says, so the host runs it only for a person at a terminal. An MCP call, and the
  command line without a terminal, are refused `human_only` before the export runs, `--dry-run` included. A 1.11 host
  ignores the key.
- **Importing (2.3.0, ADR 0392).** A command may declare `imports: true` (it must `writes`, else W021 and it is
  dropped): it imports what was recorded outside the spec, so the host judges its plan for host errors only. An
  extension's rule error about authored entities that the plan adds (`gsd.security/E101`: a code in the extension's
  namespace, listed in its own `codes`, whose entry declares no `facts`) is written and `check` reports it. Every other
  error still refuses the plan (E080): a first-party code, the host's or a `@specforge/*` builtin's (E016 of a path's
  value check), and one that judges the records against collected facts (`code/E101`). A host that does not know the
  key ignores it.
- **Inputs and the clock (ADR 0293, ADR 0294, ADR 0337).** A command may declare `files` and `state` inputs (see
  [Inputs](#inputs-200-adr-0337)); its input then carries `files`, and it always carries `now`, the host's clock.
- **Gates (1.10.0, ADR 0291).** A command may declare `gates`, local codes of its extension, and `subject`, the
  name of one of its args (a `reference`'s entity scopes the gates; absent, the project). Before the export runs
  the host evaluates the gate in the subject's scope: a gated code fails while the project holds an error of that
  code on the subject, or on an entity the subject scopes. A code a bool setting gates off (`gates` on the
  setting) never fails the gate. The call is refused `gate_failed` (kind `precondition_failed`) with
  `data.failing`, the errors, and `data.gates`, each code's `{code, off, passes}`; on the command line it is
  `error[gate_failed]` and exit 1, over MCP the tool's error. A refusal writes nothing and calls no export. A guard
  pass that declares `reports: ["E903"]` (the codes it can answer) runs at a gate too, and receives
  `PassInput.trigger`, `{"kind": "gate", "command", "subject"}`; absent, the pass reads a write. A pass that only
  checks a write answers nothing at a gate.

MCP serves each tool name and resource URI once: the core ones, then explicit tools and resources in
extension load order, then the commands. A contribution not served under its name (an explicit tool
named as a core tool, a resource whose URIs a core resource serves, a command whose tool name is taken)
is reported with I017. A resource template may use any scheme; its read failing (a trap, an answer that
is not `{content, mime_type}`) is a JSON-RPC internal error whose `data` is an McpError carrying E028.

### Body syntax

Extensions cannot contribute grammars or body parsers (ADR 0004, D5-a, ADR 0050). A kind whose
body carries syntax of its own may set `has_body_parser` on its entity descriptor; the flag changes
nothing in the compiler: the core grammar reads every body and every parse error in it is reported.

**Host contributions (1.10.0, ADR 0292).** A `surfaces` item may declare four lists, each skipped when empty. They
describe files written into an agent host's project directory by `specforge install <host>`; the host itself
(Claude Code, Codex, Cursor) knows no extension's domain, only file formats.

| List | Item | What install writes |
|---|---|---|
| `agents` | `id` (kebab-case), `description`, `tools` (host-neutral classes), `model`, `effort`, `color`, `variants` and `variant_setting`, `when`, `attribution` | one agent file per host; its body is the `render__` export's |
| `skills` | `id`, `description`, `tools`, `argument_hint`, `when`, `attribution` | one skill per host; its body is the `render__` export's |
| `slash_commands` | exactly one of `prompt` or `command` (an id of the extension), `argument_hint`, `tools`, `effort`, `when`, `attribution` | a skill named `<short>-<route>` that holds a trampoline: it calls the prompt or command through its own surface |
| `hooks` | `id` (snake_case), `description`, `event`, `tools`, `paths`, `timeout_ms` (5 s unless set), `on_failure` (`allow` or `deny`), `inputs` (`graph`, `state`, `git`, `setting`), `writes`, `when`, `hosts`, `export` (`hook__<id>`) | one entry in the host's hook configuration that runs `specforge hook <short>.<id>` |

A `tools` item is a class, not a host's tool name: `read`, `write`, `edit`, `shell`, `search`, `web_fetch`,
`web_search`, `ask_user`, `agent`, `skill`, `todo`, or `mcp:<server>/<tool>` (each ASCII letters, digits, `_`, `-` and
`.`; `*` in the tool is any run of them). Each host's adapter maps a class to its
own names. An agent, skill or slash command names SpecForge's own tools as engine tool classes (2.1.0, ADR 0334):
`specforge:<tool>` (a row of `specforge_protocol_types::engine_tools::ENGINE_TOOLS`), `specforge:<group>` (`reads`,
`navigation`, `edits`, `output`, `setup`) or `specforge:<short>.<command>` (a command of a loaded extension that is
neither human-attested nor refused). Install resolves them; one that names no `specforge:` class gets the read and
navigation tools, the edit and output tools when it holds `write` or `edit`, and its extension's own commands, and a
slash command also gets the tool its trampoline calls. Each installed agent and skill body lists its tools in a
generated `## SpecForge tools` section. `model` is `heavy`, `standard`, `light` or `inherit`, or `setting:<name>` whose value is one of them (or,
for Codex, a model id); `effort` is `minimal`, `low`, `medium`, `high`, `max` or `inherit`, or `setting:<name>`. A
`when` names a bool setting of the extension, or a list of them (1.13.0, ADR 0317): while any is false the agent, skill, slash command or hook is not
rendered, and a hook is a no-op. A hook `event` is `pre_tool`, `post_tool`, `pre_commit`, `user_prompt`,
`session_start`, `stop`, `subagent_start`, `subagent_stop`, `pre_compact` or `statusline`; only `pre_tool`,
`post_tool` and `pre_commit` take `tools` and `paths`, and `{spec_root}/**` in a path names the spec root. A path holds
letters, digits and `-_./*?{}@=+,~`: a host's shell runs the hook with it, on Windows too, and `?` matches any other
character. A command's id and its argument names are an ASCII letter, then letters, digits, `_` and `-`.

A host name is one namespace per project: an agent id, a skill id and a slash command's `<short>-<route>` claimed
twice are E039, and the later claimant is not rendered. A contribution the registry refuses (an unknown tool class,
a `specforge:` class naming no engine tool, group or command an agent may run, `mcp:specforge/<tool>`, a `specforge:`
class on a hook, `tools` on an event that takes none, a `timeout_ms` over the sandbox ceiling, a `when` that is no
bool setting) is W021 and dropped; the rest of the declaration is kept.

`render__` is called once per agent and skill and host with a `RenderInput` (`kind`, `id`, `host`, `variant`,
`today`) and answers a `RenderOutput` (`body`): the body without the host's frontmatter or marker.

`hook__<id>` receives a `HookInput` and answers a `HookOutput`. The input carries what a sandboxed guest cannot read
for itself, computed by the host: the host's event (`event`, `host`, `cwd`, `today`, `now`, `session`), the tool (`class`, the
host's `name`, its `input`), one `PathFact` per path the tool names (`path`, `in_project`, `in_spec_root`, `exists`,
`bytes`, a write's `new_bytes`), a shell tool's command as `shell` words, the `commit` a `pre_commit` fires on
(`message`, `amend`), the `prompt` of a `user_prompt`, the tool `response` of a `post_tool`, the `status` of a
`statusline`, and, when declared, the `graph`, the `revisions` of a hook that `writes`, and the `state`. The output
carries the neutral answer (`decision`: `allow`, `deny` or `ask`, with a `reason`; `context`; `notice`; `statusline`),
an edit `plan` of a hook that declares `writes` (checked and applied by the host as any plan, with the hook as its
origin; a plan the host refuses becomes a deny on a pre event and a notice otherwise), and a `state` patch. A trap, a
timeout or a malformed answer applies the hook's `on_failure` and reports E028. `now` (1.11.0, ADR 0294) is the host's
clock at the call, `YYYY-MM-DDTHH:MM:SSZ`: RFC 3339, UTC, seconds, a literal `Z`. It is the same instant as `today`, which
is its date; an input without one omits the key.

**Hook members of 1.14.0 (ADR 0320-0324).** `hosts` (ADR 0322) limits the hosts a hook is installed on (`claude-code`,
`codex`, `cursor`; none: all). A `git` input (ADR 0320) sends `git`: the `toplevel`, `git_dir`, `branch` and, with
`"status": true`, the typed `status` of the repository the `cwd` is in, and, for an out-of-project path, its
`toplevel` and `in_git_dir`; every `PathFact` carries its `real` path. A shell tool's command also arrives as `commands`
(split at control operators) and a commit's `cleanup` lists its cleanup modes. The event `file_changed` (ADR 0321)
names the files it watches in `paths` (file names, not globs) and carries what happened as `change` (`change`, `add`,
`unlink`); only Claude Code wires it. A `setting` input (ADR 0323), `{"input": "setting", "extension", "name"}` of
another extension, sends its value in `other_settings` under `<extension>:<name>`; one naming the hook's own extension
is W021, served empty, and the hook is kept. A hook whose `on_failure` is `deny` is installed with a line that denies (exit
2) when `specforge` is not on the host's PATH (ADR 0324). Every installed line carries the policy (`--on-failure`),
which answers for a hook that was refused or whose extension did not load, or whose project's `specforge.json` is missing
or refused: a `deny` hook denies a `pre_tool` or a `pre_commit` and says why, but for a write of that `specforge.json`
alone, and lets every other event through. An event is judged by each project it touches (its files' own, its folder's
when it names none, and the one whose line runs), and any deny denies.

**State (1.10.0, ADR 0292).** A hook, command or prompt that declares the `state` input is sent `state`:
`{"project": {…}, "session": {…}}` (`session` only when the host names one; a CLI command has none). It answers a
`state` of `{"project": <patch>, "session": <patch>}`, JSON merge patches (RFC 7396). The host applies them after any
plan, under the write lock, into `.specforge/state/<extension>/project.json` and `sessions/<id>.json`, each an object
of at most 64 KiB; a patch that would exceed it is refused whole and reported (a notice for a hook, a
`state_refused` error for a command), and the state is unchanged. A session untouched for 30 days is removed at the
next write. State is never project truth: no rule reads it, a compile never depends on it, and `check` never sees it.

**Prompts (1.10.0, ADR 0291).** A `surfaces` item may declare `prompts`: workflows an agent follows, served as MCP
prompts `specforge.<short>.<id>`, as `specforge prompt <short>.<id>` and as `specforge <short> <id>` (an id's `_` is
spelled `-`) when the extension has no command of that name. A prompt is routed under the same `(short name, name)` as
a command, commands first; a prompt whose name is taken is E039 and runs on no surface.

```json
{
  "prompts": [{
    "id": "plan_phase",
    "title": "Plan a phase",
    "description": "Plan the phase, then check the plans",
    "export": "prompt__plan_phase",
    "args": [
      { "name": "phase", "field_type": "reference", "target_kind": "phase", "required": true },
      { "name": "depth", "field_type": "integer", "minimum": 1, "maximum": 3 },
      { "name": "mode", "field_type": "enum", "enum_values": ["fast", "slow"] }
    ],
    "gates": ["E901"], "subject": "phase",
    "steps": [
      { "id": "plan", "title": "Write the plans", "command": "record_plan" },
      { "id": "check", "title": "Check the plans" }
    ],
    "when": "workflow.research",
    "attribution": { "upstream": "gsd-core", "path": "workflows/plan-phase.md", "version": "1.18.0",
                     "license": "MIT", "copyright": "Copyright (c) 2026 Open GSD" }
  }]
}
```

- **Arguments** are typed like fields: `field_type` is `string`, `integer` (with `minimum` and `maximum`), `bool`,
  `date`, `enum` (with `enum_values`), `string_list`, `enum_list`, `reference` or `reference_list` (with
  `target_kind`, or kinds as `a|b`); never `path`. A caller's value is read by its type (a word `2` is an integer,
  `a,b` a list) and admitted by the form every field of that type is admitted by; a reference is resolved by
  `Graph::find` (a short form is accepted) and the export is sent its full path. An argument named `help`,
  `settings`, `secrets`, `host` or `argv` is the host's (`path` and `format` are too, until a prompt declares them, 1.13.0), and a name is snake_case. Defaults fill an absent argument; an absent
  optional argument (or one given as `null` or `""`) is absent; on a command line a double-quoted run is one word and a
  quoted `--x` is a value, `--name=value` and `--` (the rest are positional) are read, and an unclosed quote is refused; a bool is not defaulted to `false`.
- **Entry gate.** `gates` and `subject` are a command's: the prompt is refused `gate_failed` before its export runs
  while a gated code fails in the subject's scope.
- **Steps** are the order the agent works in. A step runs a `command` of this extension (or `<peer>:<id>` of a
  declared peer), an `agent`, a sub-`prompt`, or none (the agent does it). The host renders a command step as its MCP
  tool and CLI line with the state of its gate now. A prompt is not a contract: an agent may skip a step, and only a
  command's own gate refuses.
- **`when`** names a bool setting of the extension, or a list of them (1.13.0, ADR 0317); while any is false the prompt is neither listed nor served.
- **A `graph` input** sends the export the graph, as a command's, with its computed values and judgements (ADR 0299). Absent, a workflow reads through tools.
- **A `slash_commands` input** (1.13.0, ADR 0316) sends the export `slash_commands`, the list an install writes (`when` applied, sorted by name), so a router lists what the project serves.
- **A tail and a picked subject (1.13.0, ADR 0314).** One `string` argument may declare `rest: true`, never the subject: a word no positional slot takes goes to it, joined by one space (given by name and by words it is "given twice"; an unknown `--option` is refused; after a `--` among the prompt's words every word is a tail word). On the command line the first `--` is the host's: it reads `--path`, `--format` and `--host` only before it, removes it, and hands everything after it to the prompt, whose own boundary is a second `--`; a prompt's `path` or `format` argument is given after the first `--`. A subject that is not `required` is positional; absent, the host calls the export first and the answer's `subject` must be the path of an entity of the subject's kinds (else E028), and the gate then runs for it. A given subject wins. Prompts are read-only (ADR 0291), so the export runs before the gate.
- **Rendering.** The `prompt__` export receives `PromptInput` and answers at least one message. The host appends one
  message of its own: the prompt as `@ext@version:id`, a `sha256:` digest of the export's message texts, the
  attribution, the subject's full path and each step with its tool, command line and gate. `specforge.prompt` returns
  the export's messages and that message as `payload`.
- **Attribution** says where ported text came from (`upstream`, `path`, `version`, an SPDX `license`, `copyright`); it
  is rendered with the prompt.
- **Refused declarations.** A prompt or a gated command the registry cannot serve as declared is dropped whole, with
  one W021 naming it and the first reason (an unknown gated code, a `subject` that is no reference argument of the
  command or prompt, an argument of a type a prompt does not take, a reserved or repeated name, a `when` that is no
  bool setting, a step that names nothing, a default its type refuses). A step's `agent` and an empty attribution are
  dropped alone. An older host ignores `prompts`, `gates` and `subject` (W138 for the keys), so a gated command runs
  ungated there.

### Category: collectors

Returns the test-result collectors a runner extension contributes
([ADR 0002](adr/0002-test-runner-extensions.md)): the project-root files that
select it (`auto_detect.file_patterns`, last segment may use `*`; with `auto_detect.repository`, any git repository the
project is in, at its top or below), the `process`
capability whose command `specforge collect` runs once this machine approves it (`capability`, a name from the
extension's `capabilities`; `{report}` in its `argv` or its config expands to the absolute report path, through a link with a plain name where
the project's own path holds more than letters, digits, `/`, `.`, `_` and `-` (ADR 0348 D3); a command
told the path no such way gets it as `SPECFORGE_REPORT`, set over any value the caller's environment holds, for a
runner integration to write to, and a command told it through `{report}` runs with `SPECFORGE_REPORT` removed from
its environment, so a value the caller exported never reaches it; none for a collector
that only reads a report), where the
report lands (`report`, a file or directory inside the project; default
`.specforge/reports/<name>.json` for a collector with a `capability`), whether the host also keeps the command's
standard output (`capture: "stdout"`, for runners whose results only appear
there; W021 on a collector with no `capability`), the project files it reads (`files` inputs, as a pass's: see
[Inputs](#inputs-200-adr-0337)), the collected kinds whose facts it answers (`answers`, ADR 0345 D3), and the pure
export that maps the report to entities.

```json
{
  "category": "collectors",
  "items": [
    {
      "name": "rust-test",
      "input_formats": ["junit-xml"],
      "export": "collect__rust_test",
      "auto_detect": { "file_patterns": ["Cargo.toml"], "env_vars": [] },
      "capability": "rust-test",
      "report": ".specforge/reports/rust-test.xml",
      "answers": ["test", "test_run"]
    }
  ]
}
```

The host calls the export with a `CollectInput`, `{"reports": [{"path",
"content"}], "stdout"?, "files"?}` (`stdout` only when the collector captures it; `files`, the facts of the files
its `files` inputs name, by read name, read after the run from the plain disk and absent when it declares none), and
reads a `CollectOutput`, `{"entity_results": [{"entity_id", "test_results":
[{"name", "status", "verify"?, "duration_ms"?}]}], "unlinked"?: [{"name",
"path", "status"}], "warnings"?: ["<line>"]}` (each test a `TestResult`; each `warnings` line, about an entry the
collector read but could not use, is one W203 naming the collector, escaped, at most 100 per collector and then one
counting the rest, protocol 2.3.0, ADR 0389), with `status` a `TestStatus`:
`passed`, `failed` or `skipped`, the one vocabulary of the collect wire, the
recorded test report and a pass's test results. `entity_results`, each test's
`name` and its `status` are required, and a status outside the three is not a
`CollectOutput`: an answer without them is E028 naming the collector, never
empty results or a skipped test.
`unlinked` lists tests the report doesn't link to an entity (`path` is the
test's name split into segments, its own name last); the host links them by
naming convention when it can (`entity_id__obligation_slug`, or a module
named after an entity).

A collector of 1.15.0 may also answer `facts` (ADR 0327), the entities it observed, each of a kind its extension
declares `writer: "collector"`, with an id under one of the kind's `schemes`:

```json
{ "entity_results": [],
  "facts": [{ "kind": "test", "id": "js:pkg/a.test.js#adds", "title": "adds",
              "fields": { "file": "pkg/a.test.js", "status": "passed" } }] }
```

`facts` is absent when it observed none. `cwd`, the project root, is in every collector's input from 1.15.0 on (a
writing collector's only before), so a collector can name a file by its path from the root. The host stores the
facts in `.specforge/facts/<key>/<collector>.json` under HEAD's sha (`<sha>-dirty` for a dirty tree, `worktree` with
no commit: I209) and records their digest in `specforge-harness` (`<collector> facts:<key> <digest>`, one line per
collector); a fact of a kind no loaded extension declares a collector writes, or an id in none of its kind's
`schemes`, is E116 and none of that collector's facts is stored. An answer with facts and no test results writes no
`specforge-report.json`.

**Retained stores (ADR 0376 D5).** A collect that files a collector's facts under a new key does not delete the store
it supersedes: it moves it to `.specforge/facts-history/<seq>-<key>/<collector>.json`, `<seq>` a six-digit number one
above the highest archived (a store has no clock), and keeps at most `facts.retain` archived stores per collector
(`specforge.json`, 1 to 100, default 8; a value outside them is E069 and the default applies), pruning the oldest. The
session never serves an archived store, so it raises no W191 or W192. A snapshot at a revision (`specforge diff`, the
merge-base of `check --since`) serves a collector's facts from the store the ledger line at that revision records:
the live store or an archived one under the line's key, newest first, and only one whose sha256 equals the line's
digest. A store that is there and differs is W191 (a note of the diff); with none, the diff says the facts were not
collected at that revision and still compares the spec entities. It never runs a collector for a past revision.

**Answers and the facts input (ADR 0345 D3).** A collector lists in `answers` every collected kind it answers facts
of; a fact of a kind it does not list is E116 like any other refused fact, and an `answers` kind no loaded extension
declares `writer: "collector"` is W021. A collector whose `facts` input names a kind another selected collector answers
runs after it, and its `CollectInput.facts` holds the admitted facts that collector answered; a kind no collector that
ran answers is served from the stores `specforge-harness` records. Between collectors no such edge orders, declaration
order holds. A collector never waits on itself: a kind it both reads and answers orders nothing, and unless a
collector that ran before it answered that kind, it is served the kind from the recorded stores, its own last answer
among them. Collectors whose inputs and answers form a cycle are E119: the registry build reports it, and `collect`
refuses a selection holding one before anything runs.

**Collectors that read through their ports (ADR 0345 D2).** A collector with no `capability`, no `report` and no
`check_outcomes` input reads what it needs itself, through the `fs`, `git` and `syntax` ports its extension's
capabilities grant (see [Host ports](#host-ports)). `collect` calls it under a run and a no-run alike, with no report,
records `ran: false`, never asks an approval for it (those ports read) and never reports E045 for want of evidence. A
`--report` run naming it is E058 ("reads no report").

A collector that declares the `check_outcomes` input (ADR 0336) reads the checks' outcomes: `check_outcomes` holds one
`{"entity", "field", "item", "value", "checker", "status", "outcome"?, "observed_at"?, "from_cache", "codes"?}` per
checker per checked value, `status` being `passed`, `failed` or `not_run`. It is no test runner: it is out of detection
and of the single-runner fallback, and it runs when `specforge collect --runner` names it or, on a plain `collect`, when
`checks.publish` is true in `specforge.json`, and never with `--reports`. The rows are its evidence, so it needs no
command and no report and is never E045 for want of one; its `facts` go the way above. Since a passing check writes
nothing by itself, this is the only way an outcome becomes a fact.

### Category: passes

Returns compiler pass descriptors. A pass may declare ordering constraints (`after`, `before`) relative to the built-in resolve phase and other passes.

`phase: "check"` makes the pass part of every compile: it runs after the
graph checks, and its diagnostics join the compile's (`specforge check`,
watch, the LSP, MCP). Passes with any other phase, or none, run only under
`specforge analyze`. The `__pass_<name>` export receives a `PassInput`
(`{"entities", "edges", "test_results"?, "proved_claims"?, "previous"?, "files"?, "fact_stores"?, "delta"?}`;
`test_results` is the recorded test report as `TestResults`, `{"runner"?,
"results": {"<id>": {"tests": [TestResult]}}}`, sent to an analyze pass and, since 1.11.0, to a check, compute or guard
pass that declares the `tests` input (ADR 0293: with no report recorded the host reports I205 once, with one that
cannot be used E045; a pass that does not declare it is sent none, as before);
each entity is `{"id", "kind", "title"?, "fields", "incoming_edge_count",
"outgoing_edge_count", "span"?, "testable", "owes_none", "verify_kinds",
"verify_texts"}`, `title` the title its header writes (2.3.0, ADR 0387; absent, never `null`, for a fact written
without one), `owes_none` meaning it owes no obligations of its own, decided by the host from the registries;
`incoming_edge_count` and `outgoing_edge_count` count the edges from and to other entities, an edge from the entity to
itself in neither). `entities` holds the authored entities and, from 2.0.0 (ADR 0353), the facts of the kinds the
pass's `facts` input names: a pass that declares none is sent no fact, and `edges` holds the edges whose two ends it is
sent; the edge counts stay the graph's. An entity's `id`, and an edge's `source` and `target`, are entity paths: a
scope's path and a name (`v1.0/03/D-01`), or the name alone in the project scope; a name never holds `/`. `testable`, `owes_none`, `verify_kinds` and
`verify_texts` stay until a later protocol bump (ADR 0394 D5); no surviving builtin kind is testable or accepts `verify`.
The host re-keys `test_results` by path: a key written as a path, a rooted path or a unique short form reaches its
entity (ADR 0284). A pass answers host diagnostics, bare or as
`{"diagnostics", "summary"}` (a `PassAnswer`). A diagnostic may carry
`"entity": "<id>"`; with no `span`, the host attaches that entity's.
`fact_stores` (1.15.0, ADR 0327) lists the fact stores the session served, one `FactStore` `{"collector", "key",
"held", "facts"}` per store file, by its path: the collector and the key it is filed under, the kinds of the facts it
holds by the scheme of their ids (`held`, 2.0.0, ADR 0347 D9: `{"js": ["test"]}`, replacing `schemes`) and how many it
holds; it is absent when none was served (no collector-written kind is loaded, no store is
recorded in `specforge-harness`, or none is on disk: a fresh clone). A pass reads it to tell a reference no fact holds
from one no store was served for. A `PassEntity` carries `unheld` (1.15.0, ADR 0327 D6), each reference it writes in
a fact scheme that names no fact, `{"field", "id", "span", "kinds", "history"}` (`span`, where it is written, inside its
quotes, from ADR 0329 on; `kinds`, 2.0.0, ADR 0347 D9, the collected kinds of its scheme its field admits, sorted;
`history`, 2.0.0, ADR 0352 D2, `true` when its field is declared `writer: "harness"` and `immutable`, absent otherwise):
no edge and no core diagnostic, absent when there is none; a pass decides what an unheld reference means: history when
it says so (what held when the harness wrote it, never missing), else missing when a served store holds one of its
`kinds` in its scheme, uncollected otherwise. A `PassEntity` carries `dangling` (2.0.0, ADR 0346 D4), each reference a fact holds that names no entity,
one of another kind or several, `{"field", "id", "span", "reason", "actual"?, "did_you_mean"?, "candidates"?}`
(`span` is the name span its collector recorded): no core diagnostic, absent when there is none; a pass sent the fact is
sent it, and the extension declaring the entity's kind is the one that judges it. A `PassEntity` carries `pending: true` (1.15.0, ADR 0329 D4) while its owner is not complete: its kind's
`complete_when` does not hold, or, when its kind declares none, the nearest scope ancestor's whose kind declares one
does not; it is absent otherwise, and decided on the snapshot the passes read, computed values included. A pass of 1.8.0 declares `baseline`, the kinds whose git baseline it reads as `previous`, and `computes`, the `kind.field` names it gives values for. `phase: "compute"` makes the pass run before the checks: its `PassOutput.values`, `[{"entity", "field", "value"}]`, are held beside the graph (never written to a file) and read by the rules, the check passes and every surface, the `graph` a command, a prompt, a hook or a writing collector receives included (as `fields`, with the judgements beside them; ADR 0299, no protocol change); a value for a field that is not declared `computed` is W165. A pass of 1.9.0 may run in `phase: "guard"`: it runs only when a write is judged, receives the project before the write as `previous`, and its error diagnostics refuse the write (E080); it answers no values.

**The delta (2.3.0, ADR 0376 D6, D7).** A check, compute, guard or analyze pass that declares the `delta` input
(`{"input": "delta", "kinds": ["item"]}`) is sent `delta`, a `DeltaPayload` `{"base", "nodes"?, "added_edges"?,
"removed_edges"?}`: what changed of the kinds it names since a base the host names, never their content, which stays in
`entities`. A pass that declares none is sent no `delta` key, so its input is the bytes it was before 2.3.0. `base` is
`{"kind": "none"}`, `{"kind": "revision", "id": "<40-hex sha>"}` or `{"kind": "previous"}`, and the host picks it:
`specforge check --since <rev>` and the MCP `specforge.validate` with `since` take the merge-base of the revision and
HEAD, resolved before any pass runs, so each pass runs once; a long-lived session (the LSP, MCP, `watch`) takes the
graph of its last completed check, which it holds only while a loaded pass declares the delta; a guard pass takes the
project before the write; anything else, a session's first check and the first after a reload included, has base
`none`. Base `none` is the empty graph: every node of the named kinds is `added`, so a pass written to process only
what changed is correct on a cold run, only slower. `nodes` holds one `DeltaNode` per changed node of a named kind,
sorted by kind then id as bytes: `{"kind", "id", "change", "fields"?, "aspects"?, "before"?, "after"?}`, `change`
being `added`, `removed` or `modified`. A modified node names the fields whose value changed, the `aspects` that
changed besides them (`title`, `methods`, `obligations`, `verdicts`, `edges`) and the digests of its content at the
base and now (`before`, `after`, `sha256:<64 hex>`); an added node carries `after`; a removed node only its kind and
id. A node whose kind changed is its old kind removed and its new kind added. `added_edges` and `removed_edges` hold
each changed edge (`{"source", "target", "label"}`, sorted by source, target then label) with an end of a named kind.
An empty list is absent: a delta with nothing changed is its base alone, which tells "nothing changed" from "not
sent". Facts are graph nodes, so a fact of a named collected kind changes like an authored entity. The host takes the
delta once per check, only when a loaded pass declares it, and restricts it per pass to the kinds that pass names.

**File reads (1.11.0, ADR 0293).** A pass, a command or a collector may declare `files` inputs, each
`{"input": "files", "name", "field"?, "glob"?, "root"?, "text"?, "text_max"?}`: the project files it wants the host to read, because
a guest has no file system. Exactly one of
`field` (`kind.field` or `kind.field.member`: the paths the entities of that kind write there, each scalar's text or each
item of a list) or `glob` (project-relative, `/`-separated; `*`, `?` and a `**` segment, at most four of them; never `..` or an absolute path).
`name` is a word, unique among the owner's reads. `root` (a root's name, default `project`) says where a field's
bare paths start and is for a field read only. `text: true` asks for the file's text as well as its facts.
`text_max` (2.3.0, ADR 0390 D3; only with `text`) is the most text of one file the read sends, in bytes, instead of
64 KiB, at most 4 MiB (4194304); the read's text budget is then the larger of 1 MiB and four times it. A
malformed read (neither or both of `field` and `glob`, a repeated name, a field no loaded extension declares, a glob
that is absolute, climbs with `..`, has an empty segment or has more than four `**` segments, `root` on a glob, a
`text_max` that is zero, over 4 MiB or without `text`) is W021 from the registry build, and that read is served empty: the pass is kept.

The input then carries `files`, `{"<name>": {"facts": [FileFact], "truncated"?: true}}`. A `FileFact` is `{"path",
"entity"?, "exists", "bytes"?, "lines"?, "digest"?, "text"?, "error"?}`, one per (entity, path) sorted by `(entity, path)`
(a glob: by `path`): `path` is project-relative and normalised, `entity` is the entity whose field named it, `exists`
follows links, `bytes`, `lines` and `digest` (`sha256:` over the CRLF-normalised bytes, the digest judged rules use) are
present for a regular file that was read, and `text` is the UTF-8 file when the read asks for it. `error` says why text
or facts are missing: `too_large` (text over 64 KiB, or over the read's `text_max`), `not_utf8`, `unreadable`, `outside_project`, `denied` (a text read of
a file that looks like a credential: `.env`, `.env.*`, `.envrc`, `*.pem`, `*.key`, `id_rsa*`, `id_ed25519*`, `id_ecdsa*`,
`id_dsa*`, everything under `.ssh/` but `*.pub`, `known_hosts` and `config`, `.npmrc`, `.netrc`, `.pgpass`, `.pypirc`,
`.dockercfg`, `.docker/config.json`, `.kube/config`, `.git-credentials`, `credentials*`, `.git/config`; the fact has `exists` and no text, digest or bytes, and the file is still a check input),
`budget` (a read sends
at most 1 MiB of text in all, or four times its `text_max` when that is more, in path order); a path that does not exist is `exists: false`, not an error. `truncated` is set when a glob
matched more than 2000 files or walked more than 20,000 entries. A glob never enters `.git`, `.specforge`, `.svn`,
`.next`, `.venv`, `dist`, `node_modules`, `target` or `vendor` unless a literal segment names it, and does not descend
into a directory reached through a symlink. A file whose real path (every symlink resolved) leaves the project is
`outside_project`, as is an absolute path, even one under the root; the check and the read are two calls, so a link
swapped between them is read. No cap is a diagnostic: the pass sees `error` and `truncated` and reports with a code of its own. A
file the host reads is a check input: editing it, creating an absent one or adding a file under a globbed directory
re-runs the checks (a command and an analyze pass read once). A pass or command that declares nothing is sent no `files`.

**List items (1.11.0, ADR 0294).** A field of type `string_list`, `reference_list` or `enum_list` is in `values` as a
JSON array of its items' texts (`["a, b", "c"]`, `[]` for a written empty list), beside the joined text in `fields` that
a 1.10 guest reads. A pass's `PassEntity.values` and a validator's `ValidatorEntity.values` carry the same.
`previous` (compute and check passes that name kinds in `baseline`) is the
git baseline of those kinds, `{"revision", "entities": {"<id>": {"kind",
"fields": {...}}}}`; it is absent with no baseline (not in a git repository, no
commit yet). Its computed values are those the commit's files give: a compute
pass's declared reads see the files the commit holds (ADR 0300). See
[Operate](#operate) for every operation's input and answer.

```json
{
  "category": "passes",
  "items": [
    {
      "name": "waves",
      "phase": "compute",
      "computes": ["plan.wave", "plan.autonomous", "plan.strict_wave"]
    },
    {
      "name": "scan_check",
      "phase": "check",
      "inputs": [{ "input": "files", "name": "modified", "field": "plan.files_modified", "text": true }]
    }
  ]
}
```

### Category: feature_flags

Returns feature flag descriptors. Each flag declares allowed values and a default. The host reads a flag as the bool setting of its name and default ([Category: settings](#category-settings)), so `"settings": {"<extension>": {"<flag>": true}}` in `specforge.json` sets it.

```json
{
  "category": "feature_flags",
  "items": [
    {
      "name": "warning_level",
      "values": ["default", "strict"],
      "default": "default",
      "description": "Controls which warnings are emitted"
    }
  ]
}
```

### Category: settings

Returns typed settings, presets and secrets (protocol 1.8.0, ADR 0288). `specforge.json` sets a setting under `"settings": {"<extension>": {"<name>": value}}`; a feature flag is a bool setting. Each item is told apart by `kind`:

```json
{
  "category": "settings",
  "items": [
    {"kind": "setting", "name": "tdd_mode", "field_type": "bool", "default": false, "gates": ["T201"]},
    {"kind": "setting", "name": "models.*", "field_type": "enum", "enum_values": ["opus", "sonnet"], "keys": [["planning", "execution"]]},
    {"kind": "preset", "source": "profile", "values": {"strict": {"settings": {"tdd_mode": true}, "severities": {"T202": "error"}}}},
    {"kind": "secret", "name": "api_key", "env": "MY_API_KEY"}
  ]
}
```

A name is dotted, or a family with `*` segments. `field_type` is a field type of this document; `default` absent means unset. `gates` (a bool setting only) lists local codes reported by no source while it is false, and `gates_when_on` (1.12.0, ADR 0305) those reported by no source while it is true; a code in both is W021. A `field_type` of `number` (1.12.0) is an exact decimal of at most 15 significant digits within `minimum` and `maximum`, as a kind's `number` field is (2.2.0, ADR 0361). A preset follows an enum or bool setting of the extension, or a peer's (`@ext:name`); each value sets `settings` and raises `severities`, never lowers one. A secret is read from the environment variable `env`, never from `specforge.json`: a guest is told only whether it is set. An item of a kind the host does not know costs that item (W021), not the category.

`specforge settings set <extension> <name> <value>` and `unset` (protocol 1.11.0, ADR 0296; the MCP tool `specforge.settings_set`) write one declared setting into `specforge.json`, admitted by its `field_type` as the load admits it, and never a secret (E087); an `unset` also removes a key the load reports (a misspelt setting, a committed secret). The host writes the text of the file in place, as one journalled change, so the rest of it is as the author left it. An extension declares nothing for it.

### Category: codes

Returns the extension's diagnostic code catalog (protocol 1.7.0, ADR 0286): one entry per code the extension's rules and passes report. `code` is the extension's own code, `[EWI]` and three digits, never qualified (the host adds the extension's namespace). `title` and `explanation` are required; `docs` (optional) is an absolute `http(s)` URL. `machine` (optional, protocol 2.0.0, ADR 0337 D7) is `true` when this machine decides the code's finding (its approvals, its network or its effects journal), not the project: the diagnostic carries `machine`, `--strict` never promotes it and the gate's warning baseline never counts it. `reported_while` (optional, protocol 2.2.0, ADR 0363) is `complete` or `pending`, an owner state (ADR 0329 D4): a finding of the code on an entity speaks only while the entity's owner is in that state, read after the compute passes, and the host drops it otherwise; a typed edit that moves the entity into that state reveals the finding, which is no error the edit adds (E080). Another word is E030. `settled_later` (optional, protocol 2.3.0, ADR 0385) is `true` when a later step of the authoring settles the code's finding (an open question a later answer resolves, a phase's requirement the rest of its plans hold): a typed edit whose plan creates the finding's subject, or an entity under it, and alters nothing the project held there (sets, unsets, links, unlinks, deletes or moves nothing at or under the subject) adds no error by it (E080); an edit that creates neither, one that also alters what the subject held, and a migration still do. Its severity does not change: `check`, `--strict` and every gate read it, and the edit lists it among the findings it reports. `facts` (optional, protocol 2.3.0, ADR 0389) lists the collected fact kinds the code judges (the kinds whose facts its passes read to raise it): `specforge doctor` names the codes no finding can speak for when no collector answers those kinds. Absent for a code about authored entities; a kind no extension declares is never matched.

```json
{
  "category": "codes",
  "items": [
    {
      "code": "E901",
      "title": "Requirement not mapped",
      "explanation": "Every v1 requirement maps to exactly one phase.",
      "docs": "https://gsd.dev/codes#e101"
    }
  ]
}
```

SDK: `c.code("E901", |d| { d.title(..).explanation(..).docs(..); })`; `.machine()` marks a machine code; `.once_complete()` and `.while_open()` write `reported_while`; `.settled_later()` writes `settled_later`; `.facts(&["coverage"])` writes `facts`.

### Category: routes

Returns the routes `specforge trace` follows (protocol 1.15.0, ADR 0330). A route starts at an entity of its `start`
kind and goes through ordered `steps`; `trace` prints the thread it finds instead of the generic reach.

```json
{
  "category": "routes",
  "items": [
    {
      "name": "requirement-thread",
      "description": "A requirement's thread: its plans, tasks, their commits and the code items they changed, the plans' truths, and its summaries' coverage items",
      "start": "requirement",
      "annotations": [
        {"field": "proof"},
        {"field": "status", "of": "<test.names"}
      ],
      "steps": [
        {"name": "plan", "via": "<plan.requirements", "label": "plan"},
        {"name": "task", "via": "<task.plan"},
        {"name": "commit", "via": "<commit.task", "from": "task", "annotations": [{"field": "linked_by"}]},
        {"name": "item", "via": ".items_changed"},
        {"name": "truth", "via": "<truth.plan", "from": "plan", "annotations": [{"judgement": "E901"}]},
        {"name": "deliverable", "via": "<deliverable.requirement", "from": "start", "label": "deliverable",
         "annotations": [{"field": "checks.ref"}]}
      ]
    }
  ]
}
```

- `name` is kebab case, unique among the extension's routes; the host qualifies it by the extension's short name
  (`gsd/requirement-thread`). `default: true` marks the route followed when several start at one kind.
- A step's `name` is a word, unique in the route and never `start`. `from` is `start` or an earlier step's name;
  absent, the previous step (the start for the first). `via` is selector steps, the judged rules' grammar without a
  head (`<kind.field` reads the entities of `kind` whose `field` names it, `.field` the entities its `field` names;
  several hops in one step are allowed). Each entity of `from` gives its matches, in id order.
- `label` is the word printed before each match's name (`plan 01-01`).
- An annotation (on the route, for the start, or on a step) has exactly one of `field` and `judgement`, and an optional
  `absent` printed when there is nothing to print. `field` is a field (or `block.member`) of the entity, or of the
  entities `of` (selector steps) picks from it; `judgement` is a judged rule's code, the extension's own (`E901`) or
  qualified (`gsd/E901`), printed as its outcome and freshness (`verified, fresh`).

The host checks each route once, when the extension loads, against every loaded kind, field and judged rule. A
route that cannot be followed (a kind or field it names is not loaded or declared, a `via` crosses a field that is not
a reference or is computed or written by a verdict, an annotation reads a field a reached kind lacks or a judgement no
judged rule makes on it) is E118, and is not registered. A start, step or annotation that reaches a kind of an optional
peer the project does not load is skipped without a diagnostic at load (a step skipped takes the steps that go on from it); a trace that follows the route says so, an I210 notice beside it. Several routes from one kind with not exactly one `default` is W195; the first in load order is followed.

SDK: `c.route("requirement-thread", |r| { r.start("requirement").step("plan", "<plan.requirements", |s| { s.label("plan"); }); })`.

### Category: capabilities

Returns what the extension may make the host do (ADR 0335 D2): each capability names a scope, says `why`, the call
kinds it is for (`call_kinds`, the operations' wire names such as `collect`, `command` or `pass`; empty: every kind
the host's gate allows for its port) and what it reaches on one `port`:

```json
{
  "category": "capabilities",
  "items": [
    { "name": "rust-test", "why": "run the command whose report the collector 'rust-test' reads",
      "call_kinds": ["collect"], "port": "process",
      "argv": ["cargo-nextest", "nextest", "run", "--workspace", "--no-tests=warn",
               "--tool-config-file", "specforge:{config}", "--profile", "specforge"] },
    { "name": "links", "why": "check that the links the specs write answer", "port": "http",
      "schemes": ["https"], "methods": ["HEAD", "GET"], "hosts": { "list": ["*.example.com"] } },
    { "name": "vendor-docs", "why": "read the vendored docs", "port": "fs", "roots": ["vendor"], "ops": ["stat", "read"] },
    { "name": "history", "why": "read the history of the specs", "port": "git", "ops": ["read"] }
  ]
}
```

- `http`: `schemes` (`http`, `https`; empty: both), `methods` (empty: any), `hosts` (`{"list": [...]}` of
  `example.com` or `*.example.com`, or `"from_values"`: the hosts the project's values name), an optional
  `secret_header`, and an optional `max_bytes`: the most body one answer keeps (default 1 MiB), at most 16 MiB and a
  sixteenth of the extension's `max_memory_mb`, for a capability that lists its hosts. A capability whose only call
  kind is `check_values` shows its `POST` as `POST (query)` when a person approves it.
- `fs`: `roots` (`spec`, `project` or a root `specforge.json` names; empty: `spec` and `project`) and `ops` (`stat`,
  `read`, `walk`, `write`).
- `process`: `argv` (the program, then its arguments), an optional `deadline_ms`, held to the host's ceiling, and an
  optional `config` (`name`, one segment ending `.toml` or `.json`; `template`, at most 16 KiB): the file the host
  writes to `.specforge/reports/<collector>.<name>` before a collector's run, `{report}` in it replaced by the report's
  absolute path escaped for a quoted TOML or JSON string, and `{config}` in the argv its absolute path, both through a
  link with a plain name where the project's own path is not plain (ADR 0348). A
  person approves the template with the command, and with it each file the collectors that name the capability are told
  or write (the report, the config file, the kept output): a changed one is asked again. An argv naming `{report}` or `{config}` is the host's alone to run:
  a guest's `process_run` is never admitted by it. An optional `filter` (2.2.0, ADR 0360) lists the arguments the host
  appends after `argv` only when a caller passes a filter (`specforge collect --filter`): `{filter}` in exactly one of
  them, once, is the caller's text, one argument in the program's own syntax. It is approved with the command (one
  approval covers any filter text), a capability declaring one admits no guest request, and its `call_kinds` are
  exactly `collect`. The host refuses a filter text that is empty, over 16 KiB, starts with `-` or holds a control
  character, before any command.
- `git`: `ops` (`read`, `write`).

`name` is a scope name (`[a-z][a-z0-9-]*`), unique in the extension; approvals and `specforge grants` name it. A
capability that is not sound is W021 and grants nothing: one whose name, `argv`, `filter`, `env`, config, hosts, roots or
secret header holds text that reads as a credential (an approval shows it masked, so what a person approves would not
be what runs; an extension needs no key in its declaration), one a refused collector names, a name that is no scope name or is repeated, no `why`, an
empty `argv`, an http capability with no host, a host that is no host or `*.`-prefixed host, a scheme other than
`http` or `https`, a `write` whose `call_kinds` are empty or name a kind other than `collect` and `command`, a `POST`
or a `max_bytes` on `from_values` hosts, a `max_bytes` over 16 MiB or a sixteenth of the memory, a `config` whose
name or template is not sound, whose `call_kinds` are not exactly `collect` or whose argv does not name `{config}`
once, `{config}` without a `config`, an argv element holding two placeholders, `{filter}` in the argv, or a
`filter` whose arguments do not hold `{filter}` exactly once, name `{report}` or `{config}`, or whose `call_kinds` are
not exactly `collect`; so is a collector whose `name` holds a character other than an ASCII letter, a digit, `.`, `_` or
`-`, or whose `report` holds one other than those and `/` (and `*` and `?` in a glob): both are in paths that fill
`{report}` and `{config}`, so either could be code in a script, and the collector is not run or read; so is one whose
`capability` names no `process` capability the extension declares, one whose `install` line is empty, over 200
bytes or not printable, and one whose `requires` (the other programs its command runs, which doctor looks up on
PATH) names something that is no bare program name. An unknown `port` fails the
category (E028).

SDK: `c.capability(Capability::http("links").hosts(&["*.example.com"]).why("check links"))`; a collector's
`k.run(&["cargo", "test"])` declares the process capability named after the collector and names it, `k.config(name,
template)` puts a config on it and `k.install(line)` sets the collector's install line.

### Category: checkers

Returns the value checkers the extension declares (ADR 0336). A checker reads one value of a field that names it, and
may ask the host to look at the world for it; it never looks itself:

```json
{
  "category": "checkers",
  "items": [
    { "name": "url", "applies_to": ["string", "string_list"], "scopes": ["links"], "codes": ["E901", "W901"],
      "value": "url", "description": "The URL answers" }
  ]
}
```

- `name` is `snake_case`, unique in the extension and qualified by it, so two extensions may each have a `url`.
- `applies_to` lists the field types it reads (`string`, `string_list`, `identifier`, `date`, `integer`).
- `args` are field descriptors, in the forms settings declare theirs. None may be named `severity`: a gentler reading is
  an enum argument that selects another code, and both are in `codes` (ADR 0026 D3).
- `scopes` are the capabilities its probes use, by scope name; none: a pure checker.
- `codes` lists every code a finding of it may carry, each catalogued. A finding with another is W150, and is kept.
- `when` names a bool setting of the extension, or a list of them (ADR 0317's shape): while any is false the checker is
  not called, sends no probe and adds no scope to W170. A `when` that is no bool setting is W189.
- `value` (`text`, `url`, `path`) and `root_arg` (the argument that names a bare path's default root) are for the editor,
  which offers paths and document links on the declaration, never on a checker's name. They change no check.

A checker or a check the host cannot run is W189 and is dropped (`specforge explain W189` lists every case: an argument
named `severity`, a scope with no capability, a code the catalogue lacks, args the checker refuses, a field its values are
not authored in). A check naming an unknown checker is W019. `specforge.json` may attach checks to a declared field, after the field's own: `"checks": {"fields":
{"<kind>.<field>": ["<checker>", {"checker": "..", "args": {..}}]}, "publish": false}`, where a short name resolves when
exactly one loaded extension declares it.

**The values phase** runs first in a compile, before judged rules, compute passes, registry checks and passes, because a
judged verdict digests each checked value's outcome class. It makes one `__check_values` call per extension per phase:

1. **Plan.** `{"phase": "plan", "items": [CheckItem]}`, where a `CheckItem` is `{"id", "checker", "entity", "field",
   "item", "text", "args"}`. For each it answers `{"items": [{"id", "findings", "probes"}]}`: findings from the text
   alone, or the probes it needs.
2. **Probes.** The host drops the probes of later checks on a value a plan already found an error on, refuses a probe
   outside the checker's `scopes` (E090), contains every path itself and reports a refusal on the value (E094, E095,
   W174, W175), so a guest never gets an answer about a path outside its root. It deduplicates the rest and performs them
   through the effect plane, under the capability's grant and the compile's effects mode.
3. **Judge.** `{"phase": "judge", "items": [..]}` carries the values whose probes all ran, each with `outcomes`:
   `[{"probe", "class", "data", "observed_at", "from_cache"}]`. It answers findings. A finding is `{"code", "message",
   "help"?, "at"?}`, and `at` is a byte range inside the text; the host places it on the value's span.
4. **More rounds.** A judge may answer `probes` instead, with a `carry` (any JSON): the host performs them as in step 2,
   under the same run's budget, and asks the judge again with every round's `outcomes` in order and the `carry` handed
   back. A value runs at most three rounds of probes (the plan's and two more); a judge asking in the third is E028
   naming the checker, once per checker per run, and its value is not judged. Each round is memoised like the others.

| Probe | Keys | Port |
|---|---|---|
| `fs.stat` | `root`, `path` | Fs |
| `fs.read` | `root`, `path`, `range` (a prefix held to 64 KiB, any other range to 1 MiB; a file of any size) | Fs |
| `fs.walk` | `root`, `path`, `glob` | Fs |
| `fs.digest` | `root`, `path`: the whole file's SHA-256 and length, read in chunks until the run's deadline (asked as a read) | Fs |
| `http.head` | `url`, `redirects` (held to 5, each under the grant); a 405 or 501 is asked once more as a GET | Http |
| `http.get` | `url`, `range` (held to 1 MiB, or the capability's `max_bytes`) | Http |
| `http.post_query` | `url`, `json_body` (JSON, at most 16 KiB): to a host the capability lists, never redirected or retried; its answer is read whole, up to the capability's `max_bytes` | Http |
| `http.tls` | `host`, `port` | Http |
| `dns.resolve` | `host` | Http |
| `git.object` | `rev` | Git |
| `git.ref` | `name` | Git |
| `git.file` | `rev`, `path` (from the repository's top; no `.`, `..` or leading `/`) | Git |
| `git.tracked` | `root`, `path` | Git |

A `range` is one object on both reads: `{"kind": "whole", "max"}` (from the start, no `Range` header), `{"kind": "prefix",
"len"}`, `{"kind": "suffix", "len"}` (the last bytes) or `{"kind": "span", "offset", "len"}`. A read answers where its bytes
`start` and the whole's length (`length` for a file, `total_len` for a body when the server said it). A 206 answer says
where in `Content-Range`; a 200 to a prefix is its first bytes; a 200 to a suffix or a span is sliced when the whole body
is within the cap, else its class is `range:ignored`; a 416 keeps its `status:416`.

A probe's `root` is the default of a bare path and its `path` the text as written: only the host reads a `<root>/` prefix
and decides where a path may lead. A `root` that is no root's name (`[a-z][a-z0-9_-]*`) is a malformed answer.

A probe not performed (offline, a `cached` miss, not approved, over budget) leaves its value **not judged**: it counts
toward one I206 per checker and W170 for the scopes it needed, and a judged verdict over the entity digests `unknown`
(I207). None of the three fails `--strict`. A trapped or malformed answer is E028, once per extension per run, and its
values are not judged. A checker's plan and judgement are memoised in memory and in `.specforge/effects/checks/`, by its
extension's origin version, the checker, its args and the text; a run with fresh records calls neither the guest nor the
network.

Each checked value's outcome is shown by `inspect`, the LSP hover, and an export asked with `--with-checks`; the schema
shows `SchemaField.checks` and `specforge extensions` each extension's checkers.

SDK: `c.checker("url", |k| { .. })`, `f.check("url")`.

### Category: contexts

Returns the context routes a role reads (protocol 2.1.0, ADR 0356). A context route serves one entity of its `subject`
kind as a pack: its core sections whole, its enrich sections in declared order within a token allowance, with a
digest (`specforge context <route> <entity>`, the MCP tool `specforge.context`,
`specforge://context/{+entity_id}?role=<route>`).

```json
{
  "category": "contexts",
  "items": [
    {
      "name": "executor",
      "description": "What an executor reads of the plan it runs",
      "subject": "plan",
      "agent": "gsd-executor",
      "budget": 6000,
      "sections": [
        {"name": "plan", "selector": "self", "tier": "core"},
        {"name": "body", "selector": "self<task|truth.plan", "tier": "core"},
        {"name": "decisions", "selector": "self.phase<decision.phase", "tier": "enrich"},
        {"name": "instructions", "selector": "file(\"CLAUDE.md\", \"AGENTS.md\")", "tier": "enrich"}
      ],
      "settings": ["plan_check"],
      "records": [{"field": "plan.context_pack", "subject": "self", "suggestion": "gsd start-plan {entity}"}],
      "stale": "W900"
    }
  ]
}
```

- `name` is kebab case, unique among the extension's context routes; the host qualifies it by the extension's short
  name (`gsd/executor`). Context routes and trace routes are separate namespaces.
- `budget` is the route's enrich allowance (ADR 0386): the tokens of enrich sections a pack may add beyond its core
  when the read states no cap; positive for a route with an enrich section, 0 for one of core sections only. The host
  does not bound a core: a read that states no cap serves it whatever it costs, so a route keeps its core selectors
  as narrow as its role needs, and a pack reports what it cost as `budget.estimated_tokens`. `agent` is an agent of
  the extension's own: the host appends a `## Context` section to its body on every host.
- A section's `name` is a word, unique in the route and never `settings`. `selector` is the judged rules' grammar with
  its head: an entity chain (`self<task.plan`, `decision`), `file(..)` or `test(..)`. `tier` is `core` (absent: core)
  or `enrich`. At least one section is core.
- `settings` names settings of the extension's own; the pack carries their values. A secret is not a setting.
- `records` (ADR 0356 D10) names the fields the route's pack is recorded in: `field` is `kind.field`, a field of the
  extension's own written `context`; `subject` is an entity chain from `self` that reaches exactly the route's subject
  kind from the recording kind; `suggestion` is an optional help line, `{entity}` replaced by the record's entity.
  `stale` is a code the extension catalogues, which a record whose pack has moved raises. A route declares both or
  neither.

A pack keeps the subject and every core section whole. A read that states no cap fits the enrich sections to the core
and the allowance; a read that states one (`max_tokens`) caps the whole pack, and a core above it is E062 naming the
route. The pack serves enrich sections whole in declared order, keeps the most connected entities of the first that
does not fit, lists what it cut, and renders the cap it was fitted to as `budget.budget_tokens`; it shows no
context-written field. Its digest covers the sections served, each digested as a judged input of the same selector.

The host checks each route once, when the extension loads. One that cannot be served (a name not kebab case or taken,
no core section, a section name not a word, repeated or `settings`, a selector that does not parse, leaves the
project or does not type-check from the subject kind, a subject kind not loaded, a setting the extension does not
declare, a budget of 0 with an enrich section or a positive one without, a record or stale code that cannot hold) is
E123 and is not registered. A context-written field needs no check for its owner gate (`checks_while`): its staleness
is its check.

A record is written by the host (`record_context`, below; `specforge context <route> <subject> --record <entity>`).
On each check, every record of a route that names `stale`, when its field's owner gate admits the owner's state, is
evaluated again in the context format under the budget its read had: the cap the record holds (`max_tokens`, written
only when the read stated one), or else the core whole and the route's allowance. A pack whose digest moved, a record
that reaches no subject or several, or a core above a stated cap is one finding of the route's stale code at the
field, its severity by its letter (a record that states no cap is never stale for its size, ADR 0386 D6), with the record's `suggestion` (`{entity}`, `{subject}` and `{route}` filled in). The extension's settings
raise and gate it as any of its codes. A project that holds no record evaluates no pack. A subject kind of an optional peer the project does not load
drops the route without a diagnostic; a section that reaches one is skipped and listed in the pack's `skipped`. An
`agent` the extension does not declare, or one an earlier route binds, is E124: the binding is dropped, the route kept.

SDK: `c.context("executor", |r| { r.subject("plan").agent("gsd-executor").budget(6000).core("plan", "self").enrich("decisions", "self.phase<decision.phase"); })`.

## Operate

Once the declaration is loaded, the host calls an extension's exports on
demand, each through one call of the bridge `call(name, export, input)` with a
JSON input, reading a JSON answer ([ADR 0013](adr/0013-typed-extension-calls.md)).
Every input and answer is a type of `specforge_protocol_types` (module
`calls`), the same definitions the SDK re-exports, so a Rust guest built with
the SDK cannot answer the wrong shape; a guest in another language reads the
table below and the goldens in `crates/runtime/wasm/tests/wire/`.

Every call but the handshake and describe also carries the extension's own `settings` (a JSON object of its effective values by name, a family's keys written out; omitted when it has none) and, to a command, an MCP tool, a resource or a prompt of an extension that declares a secret, `secrets` (each declared secret's name, `true` when its environment variable is set, never the value), added at the end of the input object. A prompt export that puts presence into its messages makes them (and the `digest` in its payload) differ between a laptop and CI, so a prompt keeps it out of its text. A pass, validator, collector or migration is not told (nor is a gate's guard pass): whether a variable is set is the machine's, so a result that depended on it would differ between CI and a laptop with nothing in the project to explain it. Another extension's settings are never sent, a client's `settings` or `secrets` argument of an MCP tool is dropped, and an explicit tool's input schema may not declare `settings` or `secrets` (I017). The SDK reads them with `Settings::current()`, which falls back to each declared default.

| Operation | Export | Input | Answer |
|---|---|---|---|
| Handshake | `__handshake` | `HandshakeRequest` `{"host_version"}` | `HandshakeResponse` |
| Describe | `__describe` | `DescribeRequest` `{"category"}` | `DescribeResponse` `{"category", "items"}` |
| Command | the command's `export` (`cmd__<id>`) | `CommandInput` `{"args", "cwd", "format", "today", "now"?, "nonce"?, "host"?, "graph", "revisions"?, "files"?}`; `graph` carries computed values and judgements (ADR 0299); `cwd` is the project root, absolute and canonical; `now` is `YYYY-MM-DDTHH:MM:SSZ` (1.11.0, ADR 0294); `nonce` is 32 lowercase hex digits of the host's entropy, fresh per call (2.0.0, ADR 0341); and `files` holds the command's `files` inputs (1.11.0, ADR 0293); `host` (1.13.0, ADR 0318) is `claude-code`, `codex` or `cursor` when known | `CommandOutput` `{"exit_code", "stdout"?, "stderr"?, "plan"?}` |
| Prompt | the prompt's `export` (`prompt__<id>`) | `PromptInput` `{"args", "cwd", "today", "graph"?, "host"?, "slash_commands"?}`; `graph` carries computed values and judgements (ADR 0299); `args` are typed, a reference its full path; `host` is `claude-code`, `codex` or `cursor` when known; `slash_commands` (1.13.0, ADR 0316) are the project's served slash commands `{"name", "extension", "prompt"?, "tool"?, "cli"}`, sent to a prompt that declares the `slash_commands` input | `PromptOutput` `{"messages": [{"role": "user" or "assistant", "text"}], "subject"?}`, at least one message; `subject` (1.13.0, ADR 0314) is the full path of the entity picked when the caller gave none |
| MCP tool | the tool's `export` (`mcp__<name>`) | the JSON its `input_schema` describes | the JSON its `output_schema` describes |
| MCP resource | the resource's `export` (`mcp__<name>`) | `McpResourceRequest` `{"uri"}` | `McpResourceContent` `{"content", "mime_type"}` |
| Compiler pass | `__pass_<name>` | `PassInput` | `PassAnswer`: `[PassDiagnostic]` or `{"diagnostics", "summary"?}` |
| Collector | the collector's `export` (`collect__<name>`) | `CollectInput` (a writing collector: `{"reports", "stdout"?, "cwd", "today", "now"?, "graph", "revisions"}`; `graph` carries computed values and judgements, ADR 0299) | `CollectOutput` (`{"entity_results", "unlinked"?, "plan"?, "facts"?, "warnings"?}`) |
| Value checks | `__check_values` | `CheckValuesInput` `{"phase", "items"}` (see [Category: checkers](#category-checkers)) | `CheckPlan` `{"items"}` |
| Custom validator | the rule's `wasm_function` (`validate__<code>`) | `ValidatorContext` `{"entity", "referenced", "declared_types", "primitives"}` | `ValidatorVerdict` `{"verdict": "pass"}` or `{"verdict": "fail", "field"?, "value"?}` |
| Migration hook | the handshake's `migration_hook` | `MigrationInput` `{"from", "to", "files"}` | not read |

The wire rules, on both sides:

- **Absent, never null.** An optional field that is unset is left out (the
  host leaves out a collect input's `stdout`, a pass input's `test_results`,
  `proved_claims` and `previous`, an entity's `span`), and an absent optional
  field reads as its default.
- **Strict on shape, lenient on unknown fields.** A required field is required:
  a command answer without `exit_code`, a resource answer without `mime_type`,
  a collected test without `name` or with a status outside `passed`,
  `failed` and `skipped` is not that type. A field the reader does
  not know is ignored, so a newer peer may add one.

Every failure of a call is E028, in one shape: `<operation> <export>() of
'<extension>' trapped: <kind>: <message>` (the export trapped, ran out of time
or fuel, or the guest does not route it: `guest_error: unknown export
'<export>'`), `... answered output that is not a <Type>: <reason>`, or `... is
not loaded`, with the suggestion to report it to the extension's author. What
the failure costs is the operation's: a check pass's is a compile error, an
analyze pass's an E028 finding of that pass (the analysis fails), a command's
its error (exit 1; under `--format json` one `{code, message, suggestion}`
object on stderr), an MCP tool's or resource's a structured MCP error, a
collector's the `collect` error, a custom validator's the
probe's W112 at load, a migration hook's a failure line that refuses the
migration (nothing is written).

With the SDK, every one of these exports is declared together with its
handler (`ContributionsBuilder::command`, `mcp_tool`, `mcp_resource`, `pass`
with `run`, `collector` with `collect`, `rule` with `validate`,
`migration_hook_handler`); the SDK decodes the input and encodes
the answer. See [the SDK guide](extension-sdk.md).

## Writing

A command or collector of 1.9.0 may declare `writes: true` (ADR 0289). It does not write files: it answers an
**edit plan**, and the host checks it, plans it with the typed edit engine, judges it as one edit and applies it all
or nothing, under the project's write lock and a write journal (a write interrupted by a crash is put back by the
next one; W167 reports one that is waiting). Only a command or collector that declares `writes` may answer a plan
(`undeclared_write` otherwise).

A writing command's input also carries `revisions`, `{"<file>": "sha256:<hex>" | "absent"}` for the project's
sources, and every `graph` node carries its `file`. A writing collector is sent `cwd`, `today`, `now`, `graph` and
`revisions` beside the report. A collector's plan is applied after its report is written, and judged against the project with that report (ADR 0297). A `set_verdict` in such a plan has its `basis` checked against that project too: one whose entity's inputs the report changed is refused as stale. The command answers `CommandOutput.plan`, a collector `CollectOutput.plan`:

```json
{
  "title": "Record 03-02",
  "ops": [
    {"op": "set", "entity": "03-02", "field": "status", "value": "done", "revision": "sha256:9f2c..."},
    {"op": "append", "entity": "03-02", "field": "checks", "value": {"status": "pass"}, "revision": "sha256:9f2c..."},
    {"op": "create", "kind": "decision", "id": "D-9", "title": "Use X", "file": "spec/d.spec", "revision": "absent"}
  ]
}
```

| `op` | Fields besides `revision` |
|---|---|
| `create` | `kind`, `id`, `title`, `file`, `fields`?, `verify`? (`[{"kind"?, "text"}]`) |
| `set`, `append` | `entity`, `field` (a path: `status`, `completion.at`, `checks[0].status`), `value` |
| `unset` | `entity`, `field` |
| `remove` | `entity`, `field`, `index` |
| `link`, `unlink` | `entity`, `field`, `target` |
| `retitle` | `entity`, `title` |
| `add_verify`, `remove_verify` | `entity`, `kind`?, `text` |
| `delete` | `entity`, `unlink_references`? |
| `rename` | `entity`, `to` (the move record is written with the ledger) |
| `set_verdict` | `entity`, `rule`, `outcome`, `judge`, `model`, `findings`?, `cited`? (`{"entity"}`, `{"file"}` or `{"test"}`), `values`?, `basis`? |
| `record_context` | `entity`, `route`, `max_tokens`? (2.1.0, ADR 0356 D11): the host derives the route's subject from the entity by its record, computes the pack under `max_tokens` as a cap (absent: its core and the route's allowance, ADR 0386) over the project the plan is applied to, and writes the route, the digest and the stated `max_tokens`, when there is one, in the record's field with its ledger line. A command, collector or hook of the route's extension (or of one naming it a peer) may ask |

Ops apply in order, each over the texts the ones before it left. An op's `revision` is the revision of the file it
writes, as the call received it (`absent` for a file that is not there yet); an op with none is `invalid_plan`. If the
file has changed since the compile the call read, the whole plan is refused `stale_revision` and nothing is written:
the command reads again and answers a new plan. A `set_verdict` has no file revision; its `basis` names the inputs
the judgement read, and any that changed is `stale_revision` with `inputs`.

A plan is refused, with nothing written, by one of these codes (the CLI prints `error[<code>]` and exits 1; MCP puts
the code in `data.code`):

| Code | The plan |
|---|---|
| `invalid_plan` | has an op that is not well formed (the message names its number, from 1) |
| `undeclared_write` | comes from a command or collector that does not declare `writes` |
| `human_only` | writes a kind, field or member declared `writer: "human"` |
| `computed_field` | writes a `computed` value |
| `harness_field` | sets a `harness` value its origin may not set |
| `context_field` | sets a `context` value: only the host's record of its route writes one (ADR 0356) |
| `stale_revision` | names a file revision that is not the file's now |
| `not_judged`, `verdict_refused` | writes a verdict for a rule the host does not judge, or one it refuses (`reason`: `kind`, `outcome`, `origin`, `judge`, `value`, `cite`) |
| `record_refused` | records a context pack the host refuses (`reason`: `unknown_route`, `not_recorded`, `origin`, `no_subject`, `several_subjects`, `budget`; the CLI's `--record` adds `subject_mismatch`) |
| `E080` | would leave the project with an error it does not have now (a guard pass counts; a judged rule's finding does not, ADR 0297) |

The host adds `--dry-run` to a writing command (it prints the diff and writes nothing), so a writing command declares
no arg of that name. A writing command's MCP tool is a mutation and reports the files it wrote.

## Host ports

The host drives the conversation: it calls exports on the component. Since protocol 2.0.0 a guest can call back, for
one thing only: an effect, through the five ports of the WIT package `specforge:host@0.1.0`
(`crates/runtime/extension-sdk/wit/host.wit`; ADR 0335 D4). Everything else it needs comes as the call's input.

| Interface | Functions | Answers |
|-----------|-----------|---------|
| `specforge:host/http@0.1.0` | `send` | an answer of any status; redirects are followed by the host, each hop granted again |
| `specforge:host/fs@0.1.0` | `stat`, `read`, `walk` | reads under a named root (`spec`, `project`, or one `specforge.json` names) |
| `specforge:host/process@0.1.0` | `run` | one program, its argv as a capability declares it, in the project's directory |
| `specforge:host/git@0.1.0` | `locate`, `commit`, `merge-base`, `tree`, `sizes`, `blobs`, `branch`, `status`, `log`, `diff` | reads of the project's own repository: `log` its typed commits (trailers, epoch seconds), `diff` its changed files with typed line ranges (`hunks`); a withheld file's text is in neither, nor a worktree file's the call's fs grant does not read (ADR 0352) |
| `specforge:host/syntax@0.1.0` | `parse` | source files parsed by the host's reader with the guest's query, inside the fs grant (git's at a revision): each file's matches and syntax errors, or why it was not parsed |
| `specforge:host/types@0.1.0` | | `host-error`: `denied(call-kind)`, `denied(scope)`, `failed{class, message}` |

**The syntax port (ADR 0344, ADR 0345 D1).** A `request` names where to read (`worktree(root)` under a named root, or
`revision(commit)` of the project's repository), the files (`paths` or a `glob`), the `language` (`rust`,
`typescript`, `tsx`; another is `failed{no_grammar}`) and a tree-sitter `query`. The query follows the tags convention:
each pattern has exactly one role capture, `@definition.<kind>` or `@reference.<kind>` (`kind` a word), never optional
or repeated; every other capture not starting with `_` is answered, on named and anonymous nodes alike; only the text
predicates (`#eq?`, `#match?`, `#any-of?` and their negations) are evaluated, and a general predicate such as `#strip!`
is refused. A query the reader refuses is `failed{invalid_query}`, its message naming the row and column. Each file
answers `parsed{matches, errors}` or `not-parsed(reason)`, in the order asked: a match carries its `role`, `kind`,
`span`, the index of its innermost enclosing match as `parent`, and its captures (`name`, `text` cut at 4096 bytes on a
character boundary with `cut`, `span`); a point is `byte` (from 0), `line`, `col` (characters) and `byte-col` (from 1).
A file is not parsed past its 5 s deadline (`deadline`), over the fs port's 64 MiB ceiling (`too-large`), when it does
not exist (`missing`), cannot be read (`unreadable`), is one the fs port refuses to read (`denied`: withheld, a link
out of the root, a second name) or would pass the answer's cap (`capped`,
and `truncated`). The answer counts the files `parsed` now and answered from the cache (`cached`, under
`.specforge/cache/syntax/`, keyed by grammar, query and file digest, pruned after 30 days untouched). A deadline, a
file too large or unreadable is W196, a file parsed with syntax errors I211, each once per call. An `fs` or a `git`
capability backs the import; a path outside the fs grant is `denied(scope)` and E090.

**Who may call what.** Only an effectful call kind reaches a port: a command, an MCP tool or resource, and a collector.
`process` is a collector's alone. Any other kind (a pass, a validator, a hook, ...) is answered `denied(call-kind)` and
nothing runs. The call kinds are the gate of ADR 0335 D2.2.

**Denials.** A request outside the extension's grant is answered `denied(scope)` and nothing runs. The person gets E090
for the gate, the declaration or the ceiling. One that lacks this machine's approval is `denied(scope)` with no E090.
Nothing prompts mid-call: a caller settles the approvals before the call, and MCP answers from stored approvals only.

**What a request can't say.** There is no field for the private-address opt-in or a secret: the host attaches a
capability's `secret_header` itself, and no answer shows it (ADR 0288). A program starts from an empty environment plus
what any program needs to work (`PATH`, `HOME`, the locale, the temp directory, the Windows system variables) and the names
its process capability's `env` declares. A declared name may end in `*` after a namespace prefix (2.2.0, ADR 0360: a
letter, then letters, digits or `_`, at least 4 characters ending `_`; `CARGO_*`): the program inherits every variable
with that prefix; another prefix is W021. A prefix is inherit-only. A guest setting any name its capability does not
declare exactly is `denied(scope)` and E090, and a variable a declared secret names is never passed, even when named.
A collector's command, which the host runs, keeps the caller's environment instead of starting empty. Every one of
these programs goes through one credential filter, whatever it declares: a secret's name (ending `_TOKEN`,
`_AUTHTOKEN`, `_AUTH`, `_SECRET`, `PASSWORD` (`PGPASSWORD` too), `_PASSWD`, `_PWD` (never `PWD` or `OLDPWD`), `_PAT`,
`_KEY` or `_CREDENTIALS`, or starting `AWS_`, any case) and a
cargo credential provider (`CARGO_REGISTRY_CREDENTIAL_PROVIDER`, `CARGO_REGISTRIES_<NAME>_CREDENTIAL_PROVIDER`,
`CARGO_REGISTRY_GLOBAL_CREDENTIAL_PROVIDERS`, `CARGO_CREDENTIAL_*`) are withheld, and a URL in any variable it inherits passes
without its user and password (`http://user:pass@proxy:8080` is `http://proxy:8080`; a user alone is removed under an
HTTP scheme, kept as `ssh://git@host`'s account; the user information runs to the authority's last `@`, so
`postgres://user:pa#ss@db/x` is `postgres://db/x`). A proxy written without a scheme (`user:pass@proxy:8080` in a
variable ending `_PROXY`, never `NO_PROXY`) is cleaned the same way. A value that is not Unicode and may hold one is
withheld. A `git` revision or path can't be an option or
climb out of the repository, and a file the disk withholds is withheld at a commit too.

**Effects mode.** A port call's `http` and `process` requests run in its run's mode (`online`, `auto`, `cached`,
`replay`; ADR 0337 D4); `fs`, `git` and `syntax` are local reads every mode performs. A CLI extension command and `specforge collect`
default to `online`, and take `--effects`. An MCP tool of an extension with an http or process capability, and MCP `collect`,
take an `effects` argument, default `cached`; an MCP resource read stays `cached`. So does a dry run, unless it asked for
`replay`. A request the mode does not perform fails with class `not_performed`, and one `replay` has no record of with
class `not_in_journal`. A record is its asker's: keyed by the extension, the capability and the name of the secret it
attaches. Only a `GET` is answered from a fresh record; outside `replay`, any other method is never.

**Answers.** Every byte payload is held to a quarter of the guest's memory (`max_memory_mb`), and says `truncated` when
it was cut, so an answer can't trap the guest. A listing that can't say so fails with class `capped`. In a request `0`
asks for the most the call may have, and every cap and deadline is held to the port's ceiling.

**Time.** A port's time doesn't count against `max_execution_ms`. A request is held to the port's deadline and to 600 s
across all of one call's requests; a spent budget fails with class `deadline`.

**Imports.** A guest imports only the interfaces it calls, so one that calls no port imports none and needs no capability.
An extension that imports a port no capability of it backs is not loaded: E089, naming every such port. An `fs` or a
`git` capability backs `syntax`.

**Versioning.** `specforge:host@0.1.0` is what protocol 2.0.0 links; a guest that imports another version of it is E088.

### Protocol Versions

The protocol version is semver (`specforge_protocol_types::PROTOCOL_VERSION`). The host loads every
guest of its major version built for its own minor or an older one, and sends its own version as
`host_version` in every handshake request. A guest of a newer minor, or of a newer major, is refused with E088,
naming the extension and both versions (ADR 0326): it may declare what this host would drop, so it needs a
specforge at least as new. A guest of an older major is E088 too, with the remedy to install or rebuild it for the
host's major (ADR 0326 D1b). Since 2.0.0 (ADR 0337) every 1.x guest is such an older major: it declared its inputs
as the `reads*` keys, which a 2.0.0 host no longer reads, so it is refused with E088 rather than loaded with its
inputs unserved. `specforge --version` names the protocol a binary speaks
(`specforge 0.3.0 (9229143f5, protocol 2.3.0)`). A guest built with the SDK declares the SDK's version in
its handshake and its registry manifest.

The minor moves when a payload changes in a way every older guest survives: a field added, removed or
given a new meaning. The major moves only when an older guest could no longer be decoded
or answered.

| Version | What it guarantees |
|---------|--------------------|
| `1.0.0` | The baseline: the handshake, describe and operate payloads of this document. |
| `1.1.0` | A validation rule's optional `target_extension` (ADR 0020). Field text (ADR 0019): every field an entity writes has one text, the same in a pass's `PassEntity.fields`, a validator's `ValidatorField.value` and what declarative rules match (see "Field text" in `extension-sdk.md`). A written field is present even when empty (`""`). A validator's field `value` is always a string (a variant list, mixed list, expression or type union was `null`). `PassEntity.exempt` follows the host's one obligation rule: a `no_verify_statements` rule without a target kind obliges every kind that accepts `verify` statements (an entity of a kind that accepts none is exempt). |
| `1.2.0` | The declared categories are the only describe categories (`fields`, `grammars`, `body_parsers` are gone); the handshake request carries only `host_version`; the handshake response carries `providers` and no `contribution_flags`; a pass's `PassEntity` says `owes_none` where it said `exempt` (ADR 0050). A 1.2 host loads every 1.x guest and ignores an older guest's flags; a 1.1 host cannot read a 1.2 guest's handshake. |
| `1.3.0` | An enhancement declares no `edge_types`: an edge type is declared once, in `edges` (an enhancement's fields name it as their `edge`). A 1.3 host reports a 1.2 guest's enhancement `edge_types` key as W138 and ignores it (ADR 0060). |
| `1.4.0` | A recorded test is one `TestResult` with a `TestStatus`: `passed`, `failed` or `skipped`, decoded strictly on the collect wire (a collector's other status is E028), and a pass's `test_results` carry the same, `duration_ms` included (they said `pass`/`fail`). A 1.3 pass that reads `test_results` misreads 1.4 values (ADR 0069). |
| `1.5.0` | An entity's `verify` statements are no field text (ADR 0094): a pass's `PassEntity.fields` and a validator's `ValidatorField` carry no `verify` entry, so a field named `verify` is never overwritten; a pass reads the statements in `verify_kinds` and `verify_texts`, and the graph a command gets may carry a node-level `verify`, which a guest ignores. A 1.4 guest that read `fields["verify"]` loses it. An enhancement names no `source_extension`: the host credits its fields to the answering extension and reads the kind's owner from its kind registry (ADR 0096); a 1.5 host reports a 1.4 guest's key as W138 and ignores it. |
| `1.6.0` | A field's `field_type` may be `date` (ADR 0234), and a validator's `primitives` include `date`; a 1.5 host drops a `date` field with W019. (`identifier`, ADR 0147, came under 1.5.0 without a bump.) |
| `1.7.0` | An entity kind may declare `scoped_by`, the single `reference` field naming the entity its entities are scoped by (ADR 0284): a name is unique within its scope, and an entity's id is its scope's path and its name (`v1.0/03/D-01`), so a pass's `PassEntity.id` and edge ends may hold `/`; a 1.6 host ignores the key, and ids stay flat. An extension catalogs its codes (`codes`, ADR 0286); a guest older than 1.7 is not asked for the category and loads with none. A validation rule's `description` (added under 1.6.0 without a bump, ADR 0278) is gone, superseded by `codes`; a guest that still sends it loads, and the key is W138. A field's `field_type` may be `enum_list` or `block_list`, and a field may declare `members` (the typed fields of a `block` or of each `block_list` item, themselves field descriptors), `target_kinds` (a union of entity kinds a reference may name), integer `minimum` and `maximum`, and a file field's `file_base` (`spec` or `project`; ADR 0285). A pass's `PassEntity.values` and a validator's `ValidatorEntity.values` carry the structured value (`{"a": ..}`, `[{..}, ..]`) of every field that declares members, keyed by field name; `fields` keeps the text. A 1.6 host drops the new types with W019 and ignores the new keys. |
| `1.8.0` | A field and a block member may declare `writer` (`computed` or `harness`), `immutable` and `append_only`, and a kind `append_only` (ADR 0287): E082 a hand-written computed value, E083 a harness value with no line in `specforge-harness`, E084 an immutable value that differs from its git baseline, E085 an append-only list or kind that rewrites it. A pass may declare `baseline` and `computes`, phase `compute` runs it before the checks, and `PassOutput.values` gives it computed values (W165 for a field that is not computed). `previous` is the git baseline of the kinds `baseline` names, not the build cache (`specforge-cache.json` and `check --cache` are gone). `lifecycle_field` is ignored. An extension may declare the `settings` category (ADR 0288): typed settings, presets and secrets, and an older guest is not asked for it. A 1.7 host ignores the new keys. |
| `1.9.0` | A rule may be `check: "judged"` with a `judged` descriptor, an entity may hold `verdict` statements, a field may declare `writer: "verdict"`, and `PassContext.judgements`, `GraphNode.judgements` and `PassBaselineEntity.judgements` carry each judged rule's state (ADR 0290); `set_verdict` takes `values` and `basis`. A command or collector may declare `writes` and answer an edit `plan` the host checks and applies (ADR 0289); a writing command's input carries `revisions`, a graph node its `file`, and a writing collector the graph, `cwd`, `today` and `revisions`. A kind and a field may declare `writer: "human"`, and a pass `phase: "guard"`. A 1.8 host ignores the new keys. |
| `1.10.0` | A `surfaces` item may declare `prompts` (a `PromptDescriptor`: typed `args`, `gates`, `subject`, `steps`, `when`, `reads_graph`, `attribution`) served as MCP prompts, `specforge prompt` and `specforge <short> <id>`, rendered by a `prompt__<id>` export (`PromptInput`, `PromptOutput`) with a host message appended (ADR 0291). A command may declare `gates` and `subject`: the host refuses the call `gate_failed` while a gated code fails in the subject's scope. A pass may declare `reports`, the codes it answers at a gate, and `PassInput.trigger` says whether it is asked to judge a write or a gate. A 1.9 host ignores the new keys, so a gated command runs ungated there. A `surfaces` item may also declare `agents`, `skills`, `slash_commands` and `hooks`, written into a host's files by `specforge install` (ADR 0292): the `render__` export writes an agent's or skill's body (`RenderInput`, `RenderOutput`), a `hook__<id>` export answers a host event (`HookInput`, `HookOutput`), and a command, hook or prompt that declares `reads_state` is sent, and may patch, its extension's state (`StateView`, `StatePatch`). A 1.9 host ignores the new keys and installs nothing. |
| `1.11.0` | A pass or a command may declare `reads` (`name`, `field` or `glob`, `base`, `text`) and its input then carries `files`, the facts and capped text of the project files it names; a pass may declare `reads_tests` to be sent the recorded test report at compile (ADR 0293). A pass's `values` and a validator's carry every `string_list`, `reference_list` and `enum_list` field as an array of its items, and a command's, a collector's and a hook's input carries `now`, `YYYY-MM-DDTHH:MM:SSZ` (ADR 0294). A judged rule's `judge` may be `prompt:<id>`, a prompt of its own extension (ADR 0295). `specforge settings set` and `unset` write the settings an extension declares (ADR 0296). A 1.10 host ignores the new keys, so a guest that needs a file gets none there. |
| `1.12.0` | A command may declare `human` (ADR 0301): the host runs it only for a person at a terminal. A setting may declare `gates_when_on` and be of type `number` (ADR 0305). A judgement a pass is sent carries `cited_tests`, the tests its verdict cites (ADR 0304). A 1.11 host ignores `human`, `gates_when_on` and `cited_tests`, and drops a `number` setting (W019). |
| `1.13.0` | A `when` may name several settings, all of them on (ADR 0317). A prompt argument may be the free-text tail (`rest`) and a prompt's subject optional, the export then answering the `subject` it picked (ADR 0314); a prompt may declare `reads_slash_commands` and is sent `slash_commands` (ADR 0316); a command is sent the `host` that calls it (ADR 0318). A rendered step carries its `agent` (host-side, ADR 0313). A 1.12 host ignores `host`, `slash_commands`, `reads_slash_commands`, `rest` and a picked `subject`, and refuses the `surfaces` declaration of a guest that writes a `when` list (a 1.12 `when` is one string, and a list fails the whole category: `DescribeFailed`), so such a guest needs a 1.13.0 host; a `when` of one name is still a string. |
| `1.14.0` | A hook may declare `hosts`, `reads_git`, `reads_git_status`, `git_when` and `reads_settings`, its input carries `commands`, `git`, `change`, `other_settings`, each path's `real` (and `toplevel`, `in_git_dir`), a commit's `cleanup`, and the event `file_changed` (ADR 0320-0324). A 1.13 host reports each new key as W138 (it installs a `hosts`-limited hook everywhere), and refuses the whole `surfaces` category of a guest that declares a `file_changed` hook (`HookEvent` is a closed enum there: `DescribeFailed`), so such a guest needs a 1.14.0 host. `HookEvent` decodes an unknown event as `Unknown` from 1.14.0 on, so a newer guest's new event costs a 1.14 host that one hook (W021), not the category. |
| `1.15.0` | A collector answers `facts`, the entities it observed (ADR 0327): each a `Fact` (`kind`, `id`, optional `title`, `fields`) of a kind that declares `writer: "collector"` and its `schemes`, the prefixes of its ids; a field that declares `writer: "collector"` is W021. Every collector's input carries `cwd`, the project root (a writing collector's only before). A collector may declare `reads` and its input then carries `files` (ports plan 00). A guest of another major is E088, saying which side is behind, and so is a component importing a host port this specforge does not provide (ADR 0326 D1a/D1b). A pass is sent `fact_stores`, the fact stores the session served. A reference in a fact scheme that names no fact is unheld, not E003: a `PassEntity` lists it under `unheld`. A kind may declare `complete_when`, a pass entity carries `pending`, and an unheld reference its `span` (ADR 0329). A collector-written kind may name its facts' `result` field (ADR 0329). An extension may declare `routes`, the steps `specforge trace` follows from a kind (ADR 0330). A 1.14 host ignores `facts` and `schemes` (W138) and reads a `collector` kind writer as nobody's; a guest older than 1.15 is not asked for `routes`. |
| `2.0.0` | ADR 0337 (the ports round). A command, MCP tool or resource and a collector may call the five `specforge:host@0.1.0` ports (see [Host ports](#host-ports)), `syntax` parsing source with a tags query (ADR 0344, ADR 0345 D1). A pass, command, prompt, hook or collector declares what the host serves it as one tagged list, `inputs`: `files` (a `FileRead`), `tests`, `state`, `graph`, `slash_commands`, `git` (`status`, `when`) and `setting` (`extension`, `name`), replacing `reads`, `reads_tests`, `reads_state`, `reads_graph`, `reads_slash_commands`, `reads_git`, `reads_git_status`, `git_when` and `reads_settings` (see [Inputs](#inputs-200-adr-0337)); an input its call kind is not served, or a second one of a kind served once, is W021 and served empty. A hook's `git.status` is a typed `GitStatus` (`branch` with `oid`, `head`, `upstream`, `ahead`, `behind`; `entries` with `kind`, `path`, `orig_path`, `index`, `worktree`), not porcelain text. A `codes` entry may declare `machine` (`CodeDescriptor.machine`, see [codes](#category-codes)): its finding is this machine's, never promoted by `--strict` nor counted by the gate's warning baseline. A 1.x guest is E088 (older): its keys would be W138 and its inputs unserved. An extension declares `capabilities` (a describe category, see [capabilities](#category-capabilities)): what it may make the host do, each on one port under a scope name (ADR 0335 D2), and a collector names the process `capability` it runs instead of carrying `run`. An extension declares `checkers` (a describe category, see [checkers](#category-checkers)), a field its `checks`, and the host calls `__check_values` in a values phase that runs first (ADR 0336); `CollectInput` gains `check_outcomes`, for a collector declaring that input, and `facts`, for a collector declaring a `facts` input (`kinds`); a collector declares `answers`, the collected kinds whose facts it answers, which order the collect (E119 for a cycle) and admit its facts (E116 otherwise); a collector with no `capability` and no `report` reads through its ports (ADR 0345). A `Fact` carries `at` (a list of `FactLocation`: where it is written, a project-relative file, 1-based lines, 1-based byte columns, end exclusive) and `named_at` (field → id → places: where each name it holds is written); a `PassEntity` carries `dangling` (`DanglingReference`: `field`, `id`, `span`, `reason` `unresolved` \| `ambiguous` \| `mistyped`, `actual`, `did_you_mean`, `candidates`), a fact's references that name no entity, the wrong kind or several: sent to every pass, judged by the extension declaring the holder's kind (ADR 0346). An `UnheldReference` carries `kinds`, the collected kinds of its scheme its field admits, and a `FactStore` carries `held` (scheme → the kinds of its facts), replacing `schemes` (ADR 0347 D9). `CommandInput` gains `nonce`, 32 lowercase hex digits of the host's entropy, fresh per call (ADR 0341); a pass, prompt, hook or collector is not told one. A field may declare `checks_while`, `complete` or `pending` (ADR 0350), and a check row's status (`CheckOutcome.status`) may be `planned` or `closed`. The source scanners' describe category and their operation (and its request and response types) are gone: source code reaches the graph as the `item` facts a source pack collects (ADR 0199). A `process` capability may declare one `config` (`ProcessConfig`: `name`, `template`): the host writes it to `.specforge/reports/<collector>.<name>` before the run, `{report}` expanded and escaped for a quoted string, and `{config}` in the argv names it; a `CollectorDescriptor` may declare `install`, the line said when its program is not found (ADR 0348). The git port answers `log` (a `log-query` of commit ids and paths from the repository's top: typed commits, their trailers and each signature's `name` and `seconds` (never an email address nor the signer's offset), as many as the answer holds, `truncated` past it or past the host's counted walk, which leaves no `count`; a pickaxe never reads a withheld file and is refused a withheld path) and `diff` (a `diff-query` from a commit or the empty tree to a commit, the index or the worktree, with `hunks`, a file's changed line ranges, and `renames`, searched by the host's rules: a file past the bytes the host reads for one diff says `truncated` and counts no lines; each `file-change` says `withheld` and then carries no `patch` nor `hunks`: a withheld name, or, against the worktree, a file the call's fs grant does not read) (ADR 0352). A collector's `auto_detect` may declare `repository`: it is detected when the git port locates the project root in a repository, git's ceilings kept, so a project in a subdirectory of its repository is (ADR 0352 D4). An `UnheldReference` carries `history` when its field is one the harness writes once (`writer: "harness"` and `immutable`): a pass reads it as what held then, never a missing fact (ADR 0352 D2). |
| `2.1.0` | A contribution's `tools` may name the engine's tools (ADR 0334): `specforge:<tool>` (`specforge:trace`), `specforge:<group>` (`specforge:reads`, `navigation`, `edits`, `output`, `setup`) and `specforge:<short>.<command>`, an extension command run as `specforge <short> <command>`. An unknown one, a human-attested or refused command, `mcp:specforge/…` and any `specforge:` class on a hook are W021. `specforge_protocol_types::engine_tools` is the catalogue they name. An extension declares `contexts`, the fifteenth describe category, read last: for one entity of a subject kind, the ordered sections a role reads, each a named selector, core or enrich (ADR 0356). A selector kind may carry a field filter, `kind[field=value|…]` (ADR 0356 D13). A context route may record its pack in a `context` field (`records`) and name the code a stale record raises (`stale`, ADR 0356 D10); an edit plan's `record_context` asks the host to record it (D11). A 2.0.0 guest still loads. |
| `2.2.0` | A kind field or a block member may be `number` (ADR 0361): an exact decimal of at most 15 significant digits, written as one decimal word (`0.75`, `-0.25`, `1.5e3`), carried as a JSON number (an integer when whole and within `u64`) in the graph and a `FieldJson`; a pass entity carries a top-level number field as its canonical text in `fields` (`PassEntity::number` reads it) and a number member of a typed block as a JSON number in `values`; E061 refuses a word that is no decimal, has more digits or lies outside its bounds. A `number` field's `minimum` and `maximum` are decimals, compared exactly; a bound its type cannot read is W021 and dropped. `Decimal`, `GraphNode::number` and `PassEntity::number` read one. A judged target may declare `judged_while`, `complete` or `pending` (ADR 0362): an entity in the other owner state owes no verdict, decided on the merged snapshot after the compute passes; the SDK writes it with `once_complete()` and `while_open()`. A `codes` entry may declare `reported_while`, `complete` or `pending` (ADR 0363): its findings speak only on an entity in that owner state, and a typed edit that moves the entity into it reveals one rather than adding it (E080); the SDK's `CodeBuilder` writes it with `once_complete()` and `while_open()`. A `process` capability may declare `filter` (`ProcessScope.filter`): the arguments the host appends after `argv` only when a caller passes a filter (`specforge collect --filter`), `{filter}` in exactly one of them, approved with the command; no guest request is admitted on such a scope (ADR 0360). A declared `env` name may end in `*` after a namespace prefix (a letter, at least 4 characters, ending in `_`): the program inherits every variable with that prefix, and no guest sets a variable through it (ADR 0360). A program a guest runs and a collector's command the host runs go through one credential filter: a secret's name (now also `_AUTHTOKEN`, `_AUTH`, `PASSWORD` without its `_`, `_PASSWD`, `_PWD`, `_PAT`) and a cargo credential provider are withheld, and a URL's user and password, or a scheme-less proxy's, are removed (ADR 0360). A collector's command told its report path through `{report}` in its argv or config runs with `SPECFORGE_REPORT` removed from its environment, a value the caller exported included; one told it no other way gets it set to its report path over the caller's (ADR 0360). A 2.1.0 guest still loads; a 2.2.0 guest is refused by a 2.1 host (E088, newer). |
| `2.3.0` | A pass may declare the `delta` input (`kinds`, ADR 0376 D6; the SDK's `Input::delta(&["item"])`): its `PassInput` then carries `delta` (`DeltaPayload`), what changed of those kinds since a base the host names, and a pass that declares none is sent no `delta`. The payload names its `base`: `none`, the empty graph, so every node of the named kinds is `added` and a pass written for changes is correct on a cold run; `revision` with the full sha of the commit it is taken against (`check --since` and the MCP `validate` with `since`: the merge-base); or `previous`, the graph of a long-lived session's last completed check (ADR 0376 D7). `nodes` lists each changed node (`DeltaNode`: `kind`, `id`, `change` `added`, `removed` or `modified`), sorted by kind then id: a modified node names the `fields` and `aspects` (`title`, `methods`, `obligations`, `verdicts`, `edges`) that changed and its content digests `before` and `after` (`sha256:<64 hex>`), an added node its digest `after`, a removed node only its kind and id; a node whose kind changed is its old kind removed and its new kind added. `added_edges` and `removed_edges` list the edges with an end of a named kind. An empty list is absent, so a delta with nothing changed is its base alone. The full content stays in `entities`. A delta input declared twice, naming no kind or a kind no loaded extension declares is W021, as the `facts` input is. A `codes` entry may declare `settled_later` (ADR 0385; the SDK's `CodeBuilder::settled_later()`): a typed edit whose plan creates a finding's subject, or an entity under it, and alters nothing the project held there adds no error by a finding of that code (E080), and its severity does not change. A pass entity carries `title` (ADR 0387), the title its header writes, as a command's `GraphNode` does; absent for a fact written without one. A `codes` entry may declare `facts`, the collected kinds it judges, a collector may declare `requires`, the other programs its command runs beside its argv's first, which `specforge doctor` looks up on PATH, and a collector's output may carry `warnings`, each reported as W203 (ADR 0389); a host that does not know them ignores them. A file read may declare `text_max` with `text` (ADR 0390 D3; the SDK's `FileReadSpec::text_up_to(bytes)`): the most text of one file it is sent, in bytes, instead of 64 KiB, at most 4 MiB, its text budget then the larger of 1 MiB and four times it; zero, over 4 MiB or without `text` is W021 and the read is served empty. A command may declare `imports` (ADR 0392; the SDK's `CommandBuilder::imports()`, which also declares `writes`): the host writes an extension's rule error about authored entities its plan adds and refuses a first-party one (E016 included) and one that judges collected facts (`code/E101`), and a host that does not know the key ignores it. A kind may declare `never_inferred` (ADR 0397 D8; the SDK's `KindBuilder::never_inferred()`): an agent never identifies its entities by inference from a codebase, since each is a record of the work as it is done, and the MCP infer workflow's step 2 leaves the kind out; it is `false` and left off the wire unless set. A 2.2.0 guest still loads; a 2.3.0 guest is refused by a 2.2 host (E088, newer). |

A host of `1.1.x` still loads a `1.0.0` guest and hands it the `1.1.0` values it knows; a host of
`1.0.x` refuses a `1.1.0` guest (E088), and every host refuses a guest of another major (E088). A newer patch of the
host's minor loads.

### Sandbox

An extension runs with no WASI capability: its component's WASI context preopens no directory, passes
no environment, arguments or stdin, discards stdout and stderr, and refuses sockets and name
lookup. An effect comes only through a granted port ([Host ports](#host-ports)). What else it needs it is handed in each call's input (a
command the graph, a pass or command that declares `files` inputs the facts and capped text of exactly the project files it
names, read by the host: the one thing a declaration does grant, so `specforge extensions` and `specforge doctor` list
every declared read, a text read withholds files that look like credentials, and a file whose real path leaves the
project is refused). No other declaration grants more access (ADR 0037, ADR 0293). No text an extension supplies acts on
the user's terminal either: the host reads a handshake, describe, pass or validator answer, and a
call's failure text, printable where it reads them (ADR 0244); a command's output and an MCP tool's
or resource's answer are the extension's own and are written as answered.

**Imports.** A guest imports only `wasi:*` and the `specforge:host` interfaces its host provides (from 2.0.0
`specforge:host/{types,http,fs,process,git}@0.1.0`; none at 1.x). The host checks this before it instantiates the
component (ADR 0326 D1a): an unknown `specforge:host` port is E088, naming the port, its version and the host's protocol,
and an interface that is neither is E028 naming it. A port no capability of the extension backs is E089 at load.

The handshake's `sandbox_policy` declares limits, which the host enforces on every call:

```json
{ "max_execution_ms": 5000, "max_memory_mb": 256 }
```

| Limit | Ceiling (and value when undeclared) | Enforced by | A call past it |
|-------|-------------------------------------|-------------|----------------|
| `max_execution_ms` | 30000 | epoch interruption on guest time (a port's time doesn't count), checked every 10 ms; never before the budget | traps `deadline_exceeded` |
| `max_memory_mb` | 512 | a limit on the instance's linear memory | traps `memory_limit_exceeded` |
| (fuel, not declared) | a fixed instruction budget, whole for every call | fuel metering | traps `fuel_exhausted` |

A declared limit above its ceiling is held to it. A call that traps on a limit fails with E028
naming the limit, and the extension's next call gets a fresh instance under the same limits. A
`sandbox_policy` key other than the two limits that asks for something (`network_access: true`, a
non-empty `allowed_paths`, which older SDKs wrote), a surface's `sandbox` override, and a limit
above its ceiling are W153 at load: an effect is a declared capability (see the capabilities category).

## Reloading extensions

The LSP and the MCP server keep a project loaded between requests. When `specforge.json`,
`specforge.lock` or an extension's module changes on disk, they load the environment again from the
first step (ADR 0159): every extension is loaded, handshaken and described afresh, the registries are
rebuilt, and the extensions' MCP tools and resources are registered again. Subscribed MCP clients
hear what changed, as a diagnostics delta. The CLI loads the
environment once per command.

There is no partial, typeless mode. While an extension is not enabled or does not load:

- An entity whose keyword no loaded extension declares is **E024** (unknown entity kind); a failed
  load is **E028**.
- A reference field that targets a kind no enabled extension declares, an enhancement of such a kind,
  or an `@scope/name` import of a known extension that isn't installed is **I004** (extension not
  installed).
- Its rules, passes, commands, MCP tools and resources are simply absent.

Install it again (`specforge add`) and the next load restores all of it.

## Lifecycle Summary

```
  .wasm component
        │
        v
  LOAD ──> __handshake(host_version)      name, version, protocol_version,
        │                                 peers, sandbox_policy, providers
        v
  __describe(category), each once        entities, edges, shared_fields, enhancements,
        │                                 validation_rules, surfaces, collectors,
        │                                 passes, feature_flags, codes, settings
        v
  REGISTER                               KindRegistry, FieldRegistry, EdgeRegistry
        │
        v
  OPERATE (on demand)                    cmd__*, prompt__*, mcp__*, __pass_*, collect__*,
        │                                 validate__*, migration hook
        v
  RELOAD when specforge.json, specforge.lock or a module changes: from LOAD
```

## Wasm Export Naming Conventions

All extension exports follow a strict naming convention that the host uses to dispatch calls:

| Prefix | Purpose | Example |
|--------|---------|---------|
| `__handshake` | Protocol handshake | `__handshake` |
| `__describe` | Category description | `__describe` |
| `cmd__` | CLI command execution | `cmd__health` |
| `prompt__` | MCP prompt rendering | `prompt__plan_phase` |
| `render__` | The body of an agent or skill (one export for all) | `render__` |
| `hook__` | A host hook's answer (ADR 0292) | `hook__write_guard` |
| `mcp__` | MCP tool or resource execution | `mcp__model` |
| `__pass_` | Compiler pass | `__pass_waves` |
| `__check_values` | Value checks, both phases, one export per extension | `__check_values` |
| `collect__` | Collector execution | `collect__rust_test` |
| `validate__` | Custom validation logic (a rule's `wasm_function`) | `validate__port_methods` |
| (any name) | Migration hook (the handshake's `migration_hook`) | `migrate_acme` |

## Design Principles

The Extension Protocol embodies two SpecForge principles:

**Principle 2 (zero domain knowledge in core):** The host never hardcodes knowledge of what extensions will contribute. It discovers everything through `__handshake` and `__describe`.

**Principle 7 (extensions over built-ins):** The protocol is the sole mechanism for adding domain vocabulary. There is no alternative path that bypasses it.

**Principle 8 (seconds to value):** The declaration is read once per environment load, the handshake and one `__describe` call per declared category, and nothing describes a category again; the operations that follow call only the exports they need.
