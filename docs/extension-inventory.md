# Extension Inventory

What you get from this page: the catalogue of the extensions that ship with SpecForge, and exactly what each one
declares. They are the GSD spec framework (`@gsd/core`, with `@gsd/import`), the code-fact base `@code/core` with its
Rust and JavaScript packs, and `@specforge/checks`, the generic value checkers. None of them is part of the core, a
project loads only the ones it lists in `specforge.json`, and your own extensions use the same SDK
([extension model](extension-model.md)).

`@gsd/core` declares every kind an author writes, and the edges between them. `@code/core`, the first builtin of a
family (ADR 0328), declares the collector-written kinds of code facts: tests and their runs, items, packages and the
report kinds ([ADR 0329](adr/0329-code-core-holds-test-facts-and-their-ids.md),
[ADR 0347](adr/0347-item-and-package-facts-and-ids-a-scip-symbol-maps-into.md)). The language packs declare no kinds:
each collects facts of `@code/core`'s kinds from a Rust or JavaScript project
([ADR 0348](adr/0348-a-collector-declares-a-config-file-and-the-rust-packs.md)). `@specforge/checks` declares the
generic value checkers, which any field's `checks` can name
([ADR 0338](adr/0338-one-foundation-extension-holds-the-generic-value-checkers.md)), and one collector-written kind,
`check_outcome`, which its `checks` collector publishes when named or under `checks.publish`.

The counts on this page are read from the builtins' pinned declarations
(`crates/runtime/component/tests/declarations/`); a test holds the At a glance table to them, one row per builtin.

## At a glance

| Extension | Kinds | Edge types | Peers |
|-----------|-------|------------|-------|
| `@gsd/core` | 61 | 117 | `@code/core` (optional), `@specforge/checks` (required) |
| `@gsd/import` | 0 | 0 | `@gsd/core` (required), `@gsd/security` (optional) |
| `@code/core` | 9 (collector-written) | 11 | none |
| `@specforge/checks` | 1 (collector-written) | 0 | none |
| `@rust/cargo` | 0 | 0 | `@code/core` (required) |
| `@rust/source` | 0 | 0 | `@code/core` (required), `@rust/cargo` (required) |
| `@rust/test` | 0 | 0 | `@code/core` (required), `@rust/source` (required) |
| `@rust/coverage` | 0 | 0 | `@code/core` (required), `@rust/source` (required) |
| `@rust/lint` | 0 | 0 | `@code/core` (required), `@rust/source` (required) |
| `@rust/deps` | 0 | 0 | `@code/core` (required), `@rust/source` (required) |
| `@rust/api` | 0 | 0 | `@code/core` (required), `@rust/source` (required) |
| `@rust/proof` | 0 | 0 | `@code/core` (required), `@rust/source` (required) |
| `@javascript/source` | 0 | 0 | `@code/core` (required) |
| `@javascript/node-test` | 0 | 0 | `@code/core` (required) |
| `@javascript/vitest` | 0 | 0 | `@code/core` (required), `@javascript/source` (required) |
| `@javascript/jest` | 0 | 0 | `@code/core` (required), `@javascript/source` (required) |
| `@javascript/playwright` | 0 | 0 | `@code/core` (required), `@javascript/source` (required) |
| `@javascript/coverage` | 0 | 0 | `@code/core` (required), `@javascript/source` (required) |
| `@javascript/lint` | 0 | 0 | `@code/core` (required), `@javascript/source` (required) |
| `@javascript/deps` | 0 | 0 | `@code/core` (required), `@javascript/source` (required) |
| `@javascript/api` | 0 | 0 | `@code/core` (required), `@javascript/source` (required) |

Extensions load after the peers they declare; extensions with no peer between them keep the order
`specforge.json` lists them in (ADR 0041). A required peer must be loaded (E027); an optional one, when loaded,
must be in the declared version range.

## In progress and not started

| Family | State |
|--------|-------|
| `@gsd/*` (the GSD spec framework modelled as extensions) | `@gsd/core` and `@gsd/import` are vendored builtins and `@gsd/security` is built from `gsd/`; the rest are not started ([gsd/README.md](../gsd/README.md)) |
| BMAD, OpenSpec, SpecKit | Not started |

## @gsd/core

The GSD spec framework, vendored from `gsd/core`: project, requirements, milestones, phases, plans, tasks, decisions,
research, execution, verification, UAT and validation, with GSD's checks as rules and its commands, agents, prompts
and hooks as contributions. Its catalogue, kind by kind, is [gsd/core/README.md](../gsd/core/README.md), and the
[entity model](entity-model.md) shows a project written with it. It requires `@specforge/checks`, which
`specforge init --extensions @gsd/core` adds beside it, and takes `@code/core` as an optional peer: loaded, a
requirement's computed values read the collected commits and tests, and a `[gsd:<id>]` tag in a test's name names the
entity the test proves.

## @gsd/import

`@gsd/import` imports a GSD project: it reads the project's `.planning/` folder once into one edit plan that writes
`spec/gsd/`. It declares no kinds, requires `@gsd/core` and takes `@gsd/security` as an optional peer.

## Language packs

Each pack declares no kinds and one collector per report it reads: the files that select it, the command
`specforge collect` runs (after you approve it, or with `--yes`), where the report lands, and a pure mapping from the
report into `@code/core` facts.

| Pack | Runs or reads | Writes |
|------|---------------|--------|
| `@rust/cargo` | every `Cargo.toml`, with cargo's own manifest model; runs nothing | `package` |
| `@rust/source` | each cargo target's module tree, with the host's parser | `item` |
| `@rust/test` | `cargo-nextest` and its JUnit report | `test`, `test_run` |
| `@rust/coverage` | `cargo llvm-cov` and its LCOV report | `coverage` |
| `@rust/lint` | `cargo clippy` and its JSON diagnostics | `static_finding` |
| `@rust/deps` | `cargo-cyclonedx` (a CycloneDX BOM) and `osv-scanner` | `dependency`, `vulnerability` |
| `@rust/api` | `cargo public-api` | `api_item` |
| `@rust/proof` | Kani; each proof harness is a test | `test`, `test_run` |
| `@javascript/source` | every `package.json` and the source files its package owns, with the host's parser; runs nothing | `package`, `item` |
| `@javascript/node-test` | `node --test` and its JUnit report | `test`, `test_run` |
| `@javascript/vitest` | vitest | `test`, `test_run` |
| `@javascript/jest` | jest with jest-junit | `test`, `test_run` |
| `@javascript/playwright` | Playwright | `test`, `test_run` |
| `@javascript/coverage` | c8 around `npm test`, and its LCOV report | `coverage` |
| `@javascript/lint` | ESLint with its SARIF formatter | `static_finding` |
| `@javascript/deps` | `cyclonedx-npm` and `osv-scanner` | `dependency`, `vulnerability` |
| `@javascript/api` | api-extractor | `api_item` |

The report packs read a standard report (LCOV, SARIF, CycloneDX, OSV, an API snapshot) through the reader libraries
the `@code/core` section names. A test names the entity it proves:

| Pack | Detected by | How a test names its entity |
|------|-------------|-----------------------------|
| `@javascript/node-test` | `package.json` | a `[gsd:<id>]` tag in the test's name ([guide](guides/node-test-facts.md)) |
| `@javascript/vitest` | `vitest.config.*` | a `[gsd:<id>]` tag in the test's name, read from its JUnit report as node-test reads it |
| `@javascript/jest` | `jest.config.*` | a `[gsd:<id>]` tag in the test's name, read from its JUnit report as node-test reads it |
| `@javascript/playwright` | `playwright.config.*` | a `[gsd:<id>]` tag in the test's name, read from its JUnit report as node-test reads it |
| `@rust/test` | `Cargo.toml` | `#[specforge_test(<kind> = "<id>")]` puts the entity in the test's `names` ([guide](guides/rust-facts.md)) |
| `@rust/proof` | `Cargo.toml` | a harness takes the `names` `@rust/source` reads on its function, as a `@rust/test` test does |

## @code/core

The neutral base of code facts ([ADR 0329](adr/0329-code-core-holds-test-facts-and-their-ids.md),
[ADR 0347](adr/0347-item-and-package-facts-and-ids-a-scip-symbol-maps-into.md)). Its kinds are written by a pack's
collector, never by hand: a spec cites a fact by its id, and `specforge collect` writes the store the session serves.
It declares no collector. A runner pack (tests), a source pack (items) or a manifest pack (packages) peers it and
mints the facts with the linked `specforge-code-facts` library (`extensions/code/facts`, an extension library,
ADR 0328 D3), so every pack names a fact the same way. The library reads a JUnit report through
`specforge-code-junit` (`extensions/code/junit`), the second extension library. Five more extension libraries read
a standard report into the five report kinds ([ADR 0388](adr/0388-x2-is-the-share-of-test-ids-a-standard-report-saw.md),
[guide](guides/code-report-facts.md)): `specforge-code-lcov` (LCOV coverage), `specforge-code-api` (cargo public-api
and api-extractor snapshots), `specforge-code-sarif` (SARIF 2.1.0), `specforge-code-cyclonedx` (CycloneDX BOMs) and
`specforge-code-osv` (osv-scanner reports). Each is an rlib that links code-facts, linked by the report packs
([ADR 0389](adr/0389-report-packs-run-standard-tools-and-doctor-names-a-missing-one.md)): lcov by `@rust/coverage`
and `@javascript/coverage`, sarif by `@javascript/lint` (`@rust/lint` turns clippy's JSON into findings itself),
cyclonedx and osv by `@rust/deps` and `@javascript/deps`, api by `@rust/api` and `@javascript/api`. A sixth reader, `specforge-code-kani`
(`extensions/code/kani`, Kani's regular output), links nothing and is linked by `@rust/proof` only. Editing a reader
re-vendors the packs that link it.

| Kind | Schemes | Fields |
|------|---------|--------|
| `test` | `js`, `rust` | `package`, `file` (project-relative), `suite`, `name`, `binary` (a Rust test's nextest binary id), `status` (`passed`, `failed`, `skipped`; the kind's `result`), `names` (the entities the test says it proves; edge `names`) |
| `test_run` | `run` | `test` (edge `run_of` to the `test`), `status`, `duration_ms` |
| `item` | `rust`, `js` | `package` (edge `in_package` to the `package`), `file`, `kind` (a list: `function`, `method`, `struct`, …), `visibility` (`public`, `crate`, `restricted`, `private`), `signature` (a digest), `doc`, `attrs`, `names` (edge `names`), `test_id` (edge `runs_as` to the `test` a test function is) |
| `package` | `pkg` | `name`, `version`, `edition`, `rust_version`, `engines`, `features`, `targets`, `path`, `depends_on` (edge `uses_package` to each `package`) |
| `coverage` | `cov` | `item` (edge `covers` to the `item` holding the lines), `file`, `functions_found`, `functions_hit`, `lines_found`, `lines_hit`, `branches_found`, `branches_hit` |
| `api_item` | `api` | `item` (edge `api_of` to the `item`), `path`, `kind` (an item kind, or `variant`, `reexport`, `extern_crate`, `other`), `visibility`, `signature` (verbatim), `tag` (api-extractor's release tag), `change` (`added`, `unchanged`, `changed`, `narrowed`, `removed`; against the committed accepted report), `accepted_signature`, `accepted_tag`, `accepted_visibility` (the accepted entry's, on a changed, narrowed or removed one) |
| `static_finding` | `sarif` | `tool`, `rule`, `level` (`error`, `warning`, `note`, `none`, `unknown`), `message`, `file`, `line`, `item` (edge `found_in` to the innermost `item`), `package` (edge `found_in_package` to the `package`, when no item holds it) |
| `dependency` | `dep` | `package` (edge `dependency_of` to the project `package` the BOM describes), `purl`, `name`, `version`, `scope` (`required`, `optional`, `excluded`), `direct` |
| `vulnerability` | `vuln` | `package` (edge `affects` to the project `package`), `osv_id`, `aliases`, `summary`, `purl`, `version`, `severity` (`critical`, `high`, `medium`, `low`, `unknown`) |

The ids:

| Fact | Id |
|------|----|
| a JavaScript test | `js:<package>/<file>#<suite > … > name>` |
| a Rust test | `rust:<nextest binary id>#<test path>` |
| a Rust item | `rust:<crate segment>::<mod>::…::<name>`, a member's owner written `<Type>` or `<Type as Trait>` |
| a JavaScript item | `js:<package>/<file>::<name>`, a member joined by `.` |
| a test run | `run:<test id>` |
| a package | `pkg:cargo/<name>`, `pkg:cargo/<name>#<dir>` (two of one name), `pkg:npm/<name>` (`@` written `%40`) |
| coverage | `cov:<item id>` for the innermost item holding the lines, `cov:@<file>` for what no item of the file holds |
| an API entry | `api:rust:<crate>::<module>::…::<name>` (a member `…::<Type>::m` or `…::<Type as Trait>::m`, a crate root `api:rust:<crate>`), `api:js:<package>::<name>[.<member>]` |
| a static finding | `sarif:<tool>/<rule>#<file>:<line>`, `#<file>` with no line, neither with no location; `~2`, `~3` on a repeat in document order |
| a dependency | `dep:<package id>/<purl without qualifiers and subpath>`, `dep:<package id>/@<[group/]name[@version]>` with no purl |
| a vulnerability | `vuln:<package id>/<OSV id>` |

`@code/core` 1.4.0 added `change` and the three `accepted_*` fields to `api_item`
([ADR 0390](adr/0390-a-milestone-computes-its-api-breaks-and-release-evidence-and-two-guards-read-them.md) D3). The API
packs read the project's committed accepted report beside the run, never as a report: `@rust/api` cargo-public-api's
`**/public-api.txt`, `@javascript/api` api-extractor's `**/etc/*.api.md` or rush's `common/reviews/api/*.api.md`, each
file up to 4 MiB ([guide](guides/code-report-facts.md#the-accepted-api-side)). With no accepted file a fact carries no
`change`; an entry gone from the code is a fact with `change` `removed`.

An item id never holds `#` and a test id always does, so one scheme carries both; every id parses back to itself, and
a symbol of rust-analyzer's or scip-typescript's SCIP index maps into exactly one. No kind is scoped: a reference
names the fact whole. Its check passes judge the references by the collected kinds their field admits (the kernel
sends them with each unheld reference):

| Code | When |
|------|------|
| `code/E101` | A reference names no fact, and a served store holds facts of a kind its field admits in its scheme; a test or run reference is told the nearest one of the same file or binary. Also a reference a fact holds that nothing answers, when one collector writes both (a run's test, a package's dependency) |
| `code/W102` | A reference names no fact, and no served store holds facts of a kind its field admits in its scheme (a fresh clone, before a collect, or the pack that writes it not run); it names the kind and the pack: `@javascript/node-test` or `@rust/test` for tests, `@rust/source` or `@javascript/source` for items, `@rust/cargo` or `@javascript/source` for packages |
| `code/W401` | An entity that is not pending links a test whose last run failed |
| `code/I402` | A test's or an item's `names` holds a name that is no entity, or the short name of several |
| `code/W104` | A report fact names no item: a `coverage`, an `api_item` of a kind an item can have (not a crate root), or a `static_finding` that names no `package` either |
| `code/W105` | A `static_finding`'s rule or level reads `unknown` |
| `code/W106` | A `dependency` has no `purl` |
| `code/W107` | A `vulnerability`'s severity is `unknown` |

A report id's parts are percent-encoded (`%`, `/`, `#`, `:`, `~`, `@`, `?`, whitespace), so each id parses back to its
parts. The `reports` pass raises `code/W104` to `code/W107` and is sent only the five report kinds, never a pending fact.

An entity is pending while its owner is (its kind's `complete_when`, or its nearest scope ancestor's): its references
are not checked and its failing tests are not reported, so a test not written yet is TDD, not an error.

`@javascript/node-test` is one of its JavaScript runner packs, beside `@javascript/vitest`, `@javascript/jest` and
`@javascript/playwright`, which read their JUnit reports the same way: its collector `node-test`, detected by a `package.json`, runs
`node --test` with the `spec` reporter to standard output and the `junit` reporter to `.specforge/reports/node-test.xml`,
and names each test after the nearest `package.json` with a `name` ([guide](guides/node-test-facts.md)).

The Rust packs write all four kinds ([ADR 0348](adr/0348-a-collector-declares-a-config-file-and-the-rust-packs.md),
[guide](guides/rust-facts.md)), each detected by a `Cargo.toml` and run in fact order: `rust-cargo` (`@rust/cargo`)
reads every `Cargo.toml` with `cargo_toml` into `package` facts and runs nothing, leaving out the manifests under
the project-relative directories its `exclude` setting lists (fixture crates that are no package of the project,
[ADR 0393](adr/0393-x2-is-a-floor-every-real-test-reaches-and-only-tests-count.md)); `rust-source` (`@rust/source`) walks
each target's module tree by rustc's rules and has the host's parser read it into `item` facts, a test function
carrying the id nextest gives it and the entity its `#[specforge_test]` names (a `__guard_only` helper carries none);
`rust-test` (`@rust/test`) runs `cargo-nextest` with a config file the host writes and reads its JUnit report into
`test` and `test_run` facts, an `#[ignore]`d test nextest leaves out, or one a `cfg(...)` false on the host compiles
out, recorded `skipped`. It needs `cargo install cargo-nextest --locked`.

`@javascript/source` writes `item` and `package` facts ([guide](guides/javascript-facts.md)): its collector
`javascript-source`, detected by a `package.json`, runs nothing. It reads every `package.json` into one `package` fact
per named package (`pkg:npm/<name>`, its dependencies on the project's own packages), and has the host's reader parse
each `.ts .mts .cts .tsx .js .jsx .mjs .cjs` file a named package owns, generated output left out, into
`item` facts `js:<package>/<file>::<name>[.<member>]`: what the file or a namespace declares, and the members of its
classes and interfaces, `public` when an importer reaches it. A test file is read for its statically named test calls
only: each is a `function` item with the attribute `test`, and a call node reports as a test case (a skipped one, or
one holding no test call) carries `test_id`, the id `@javascript/node-test` gives it
([ADR 0393](adr/0393-x2-is-a-floor-every-real-test-reaches-and-only-tests-count.md)).

## @specforge/checks

The generic value checkers ([ADR 0338](adr/0338-one-foundation-extension-holds-the-generic-value-checkers.md)): each
decided by a cross-industry standard, attached to a field by its `checks` or by `specforge.json`'s `checks.fields`, and
run in the values phase ([ADR 0336](adr/0336-a-field-declares-the-checks-its-values-pass.md)). A
checker reads only the text and what the host's probes answer; the host contains every path and performs every probe.
Eight bool settings, each on by default, switch the families: a family that is off is not called, sends no probe and
adds no scope to W170, and its setting `gates` the codes only it reports (a code more than one family reports, such as
E103, E016, W176 or W172, is shared, so none gates it).

| Family (switch) | Scope | Checkers and their arguments | Codes |
|-----------------|-------|------------------------------|-------|
| files (`families.files`) | `files` (fs: stat, read, walk) | `file`, `dir`, `glob` (`min`, `max`), `size` (`min`, `max`), `digest` (`<path>@sha256:<hex>`), `encoding` (`bom`, `line_ends`), `line_range` (`<path>:<from>-<to>`); each takes `root` (default `project`) | E016, E096, W176, E103 |
| formats (`families.formats`) | none | `email`, `semver` (`prerelease`), `semver_range`, `spdx` (`deprecated`), `iso_date` (`form`), `iso_duration`, `cron` (`seconds`), `regex`, `uuid` (`version`), `mime`, `bcp47`, `iso3166` (`form`), `iso4217` (`form`), `iana_tz` (`canonical`), `e164`, `ip` (`version`), `cidr` (`strict`), `hostname` (`wildcard`), `port` (`zero`), `hex_color` | E103 |
| digits (`families.digits`) | none | `luhn`, `mod11`, `mod97`, `gtin`, `isbn`, `iban` | E103 |
| links (`families.links`) | `links` (http: HEAD, GET, from the values) | `url` (`schemes`, default `https`; `status`), `url_anchor` (as `url`), `content_type` (`allow`), `redirect` (`hosts`, `*.` wildcards), `tls` (`days`, default 14), `dns` (a host name) | E091, E092, E093, E104, E112, W172, W173, W178, W181, W182, W183, E103 |
| git (`families.git`) | `git` | `commit` (`min_len`, default 7), `ref` (`kind`: `tag`, `branch` or `any`), `file_at` (`<revision>:<path>`), `tracked` (`root`) | E106, W180, E103 |
| structured (`families.structured`) | `files` (fs: read) | `json`, `yaml`, `toml` (a path), `pointer` (`<path>#<json pointer>`; `format`), `markdown_anchor` (`<path>#<heading slug>`); each takes `root` | E097, E098, E016, W176, E103 |
| media (`families.media`) | `files` for a path; `media-remote` (http: GET, https, from the values) for a URL | `image` (`formats`, `max_bytes`, `max_pixels`), `media` (`formats`, `max_bytes`), `svg` (`max_bytes`), `pdf` (`max_bytes`, `max_pages`); each takes `root` | E099, E113, W177, E016, W172, W173, W176, W181, W182, E103 |
| registries (`families.registries`) | `registries` (http: GET and `POST (query)`, https, seven fixed hosts) | `package` (`crates:<name>@<req>`, `npm:<name>@<range>`, `pypi:<name><specifier>`), `advisory` (as `package`), `license_of` (`allow`, SPDX ids), `doi`, `orcid` | E105, W179, E103, W172, W181, W182 |

A links checker reads the answer after at most 5 redirects: only 404 or 410 is an error (E093, or W183 on a field
whose check says `status: "warn"`); 401 and 403 are W182, 429, 5xx and any other status W181, a host that cannot be
reached W172, and a redirect not followed W173. W172, W173, W181 and W182 are the remote's answers, so they are
`machine`. A malformed or relative URL, or one with credentials, is E091 and a scheme outside `schemes` E092, both
never fetched; a HEAD answered 405 or 501 is asked once more as a GET.

The structured checkers read a file of at most 1 MiB under its root and parse it (E097 when it does not, with the
parser's line and column); `pointer` and `markdown_anchor` then look up the fragment, E098 when it names nothing. YAML
and TOML convert to JSON's tree, so one pointer reads all three. JSON Schema is not checked: a schema is a pack's to
bring.

The media checkers read a file's head (`image`, `media`), its whole text up to 1 MiB (`svg`), or a PDF's first 1 KiB
and last 64 KiB, asking a third read of the span its cross-reference names when the page tree sits between. A URL is
read the same way through `media-remote`; a server that ignores the range is W172. A file that is not what the checker
reads is E099, an SVG with a script, an `on*` attribute or a `javascript:` URL is E113, and a file over a limit the
check names is W177; there are no default limits.

The registries checkers ask each identifier's own resolver. `package` reads the ecosystem's index and finds the newest
release its requirement admits, yanked releases left out; `advisory` then POSTs that release to OSV, and `license_of`
reads its record and holds its SPDX expression to `allow`. `doi` asks doi.org's handle API and `orcid` ORCID's public
API. A definite no is E105, an advisory or a licence outside `allow` W179, and an outage, a rate limit or a demand for
credentials W181, W182 or W172, never E105.

The `regex` checker accepts exactly what the kernel's `matches` accepts: one engine, the workspace's `regex`. Domain
identifiers (a national drug code, a jurisdiction's tax number) go in packs built on `specforge-checks-kit`, not here.

It declares one collector-written kind and the collector that writes it:

| Kind | Scheme and id | Fields |
|------|---------------|--------|
| `check_outcome` | `check:<entity>/<field>#<item>@<checker>` | `entity`, `field`, `item`, `checker`, `status` (`passed`, `failed`, `skipped`; the kind's `result`), `outcome` (`ok`, `status:404`, `unreachable:dns`, …), `codes`, `observed_at` (RFC 3339) |

The `checks` collector reads only the `check_outcomes` input, answers `check_outcome` facts, and declares no detection,
command or report: it runs when named (`specforge collect --runner checks`) or, on a plain collect, under
`checks.publish`.

## Related

- [Extension model](extension-model.md): what an extension can declare and how it runs
- [Entity model](entity-model.md): the structural core and the builtin kinds
- [Extension SDK](extension-sdk.md) and [Extension protocol](extension-protocol.md): building one
