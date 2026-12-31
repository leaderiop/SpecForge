# Quick Reference

One page to look things up: the CLI, the configuration file, the five structural keywords, and every entity kind,
field and relation the builtin extensions declare. Those builtin kinds are a starter set, not SpecForge's own: the
core knows only `spec`, `ref`, `use`, `define` and `defaults`, and a project's extensions decide every other kind
([extension model](extension-model.md)). For more, see the [entity model](entity-model.md); for one kind's full
schema, run `specforge schema --kind <kind>`.

---

## CLI Commands

```bash
# Project lifecycle
specforge init                       # scaffold a new project
specforge check                      # validate .spec files
specforge check --strict             # promote warnings to errors
specforge check --since origin/main  # judge field history against the merge-base with a revision
specforge harness gc                 # rewrite specforge-harness canonically (--dry-run prints the diff)
specforge check --severity error     # show only errors (the exit code still counts everything)

# Graph access (for agents and humans)
specforge export --format=context    # token-efficient context for an agent
specforge export --format markdown --scope <id> --depth 1   # a review document for people who sign
specforge query <id> --depth 2       # multi-resolution neighborhood query
specforge query <id> --format context --include-coverage   # an agent's slice with coverage
specforge query <id> --kinds plan --pick '.nodes[kind=plan].id'   # one value per line, no jq: .key [n] [] [<key>=<value>] (ADR 0325)
specforge query <id> --kinds plan --pick '.nodes[kind=plan].id' --count   # also --first N, --last N, --join SEP (ADR 0325 D8)
specforge check --pick '.[code=E003].message'      # check, settings and export take --pick too
specforge settings --pick '.extensions[].settings[name=<setting>].value'
specforge query <id> --depth 1 --pick '.nodes[fields.result=issue].id'   # a dotted key; true, 2 and null match as JSON
specforge query <id> --kinds commit --pick '.nodes[kind=commit]' --fields fields.hash,fields.subject   # one row per item, its cells raw and separated by 0x1f (read: IFS=$'\x1f' read -r hash subject; a cell holding a newline refuses); an extension command's answer too: --pick '.items[]' --fields id,slug
specforge trace <id>                 # its thread along its kind's route (human text), else its chain (json)
specforge trace <id> --partial       # a route's thread even when incomplete, `no <step>` where it falls short
specforge trace <id> --route <name>  # along the named route (`<extension>/<route>`); no <id>: its start kind's
specforge trace <id> --reach         # the traceability chain, whatever route starts at its kind
specforge trace --in <id> --route <name>  # every start entity within <id>: its scope and one reference away
specforge trace --plan plan.json     # check an agent plan (AgentPlan JSON) against the graph
specforge context <route> <id>       # the pack a context route declares for <id>: its core whole, then its allowance
specforge context <route> <id> --pick .digest  # the pack's digest, recomputable from what it served
specforge context <route> <id> --record <entity>  # record the pack on <entity>; a moved pack is its route's stale code
# MCP: specforge.context { route, subject, max_tokens?, format? }; the resource specforge://context/<id>?role=<route>
specforge search <text> [--kinds k,..]  # entities by id, title or text (specforge.search)
specforge refs <id> [--direction both]  # what references it (specforge.find_references)
specforge diff                       # nodes and edges changed from HEAD to the working tree
specforge diff <rev>                 # changed from a revision to the working tree
specforge diff <a>..<b>              # changed between two revisions (<a>...<b> is refused)
specforge diff <rev> --kind plan --kind task   # only nodes of these kinds, and edges with an end of one
# MCP: specforge.diff {"range": "<a>..<b>", "kinds": ["plan"]}; a pass reads the same change as its `delta` input
specforge schema                     # emit the Graph Protocol schema
specforge model                      # render the logical data model
specforge outline                    # render the extension architecture
specforge stats                      # project statistics
specforge explore [<id>]             # starting points, hubs and unconnected entities
specforge review [<id>]              # entities that count and that nothing proves, around an entity (or the whole project)
specforge infer-guide [<kind>]       # what to look for in code to write a kind's entities

# Judged rules: what a judge reads before it records a verdict (ADR 0290)
specforge query <id> --inputs <rule> [--cite <entity>] [--cite-file <path>] [--cite-test <name>]   # inputs, digests, state, basis
# MCP: specforge.verdict_inputs { entity, rule, cite_entities?, cite_files?, cite_tests? }; the verdict is recorded by a command's set_verdict

# Editing entities (no hand-written .spec): each edit is checked, then written all or nothing (E080)
specforge new requirement <id> "<title>" --in <file> --category "…" --tier v1   # a new entity; its kind's fields are flags (new <kind> --help lists them)
specforge new artifact <id> "<title>" --in <file> --plan <plan> --field path=src/a.rs   # --field NAME=VALUE sets any field, even one named like an option
specforge set <id> <field> <value>   # set a field; `field.entry` edits one entry of a block field
specforge set <id> --title "<title>" # change the header title
specforge unset <id> <field>         # remove a field
specforge link <id> <field> <target> # add a reference (on the relation's owning side); unlink removes it
specforge delete <id> [--unlink-references]  # delete an entity (and, with the flag, every reference to it)
# Every edit takes --dry-run (print the diff, write nothing), --revision <sha256:..|absent> (refuse the write if the file has changed: stale_revision) and --format json.
# MCP: specforge.edit takes a list; each item may name a revision. An extension's writing command takes --dry-run too.

# Extension commands (ADR 0008): every one takes --path, --format human|json and --host
specforge <ext> <command> [args] [--format json]   # also `specforge <ext>:<command>`
specforge <ext> <command> [args] --pick .<field>   # one value of the command's own JSON answer per line, no jq (ADR 0325); a prompt takes no --pick

# Extension prompts and gates (ADR 0291): a workflow an extension contributes, and a command refused while a check fails
specforge prompt <ext>.<prompt> [arguments] [--host claude-code|codex|cursor] [--format json]   # also `specforge <ext> <prompt>` when no command has the name
# MCP: prompts/list lists them after the core five; specforge.prompt { name, arguments | argv, host? } renders any prompt. A gated command or prompt is refused gate_failed (exit 1) with the failing diagnostics.

# Ports for people and agents (ADR 0339): JSON by default, --pick for one value, the project's effects ceiling applies
specforge files stat <path>...                      # kind, size, modified_ms, or exists:false
specforge files list src --glob '*.tsx' --pick '.entries[0].path'   # honours .gitignore (--no-ignore, --hidden, --kind, --depth)
specforge files list . --glob '*.ts' --glob '!dist' --lines --pick .lines   # `!glob` leaves out; --lines: each file's lines, total
specforge files search 'TODO|FIXME' src -i          # {matches:[{path,line,column,text}],missing,unread}: ripgrep's engine
specforge files search -F "$path" f -C 2 --and-not '^\s*//'   # literal; before/after context; leave out a second pattern
specforge files search -U 'Y.*X|X(.*\n){0,5}?.*Y' f   # a Y line within 5 lines after an X line (-v inverts, end_line)
specforge files search -l 'login' src --pick '.files[0]'   # the files that match; --counts: each file's count
specforge files search -q 'P' f; specforge files search --none 'P' f   # verdict by exit 0/1, 2 when missing or unread
cmd | specforge files search -q '[0-9]+ passed' -   # `-` is stdin, read only when typed (--hidden, --no-ignore too)
specforge files read f --pick .text                # {path,text,bytes,lines,truncated}, 1 MiB at most
specforge files temp --suffix .json --pick .path   # a new 0600 file under .specforge/tmp (--dir for a directory)
specforge files temp --dir --name gsd-handoff --pick .path   # one stable path, made when missing, kept when there
specforge files mkdir|copy|move|remove ...         # {changed:[...]}; never a root, the host's state or a credential file
specforge files digest <file>... --text "$PWD"     # {digests:[{path,sha256,bytes}]}
specforge run --deadline 10s -- cargo test         # output and exit pass through; 124 deadline, 127 not found, 126 cannot start
specforge run --format json -- git status         # {argv,exit,outcome,stdout,stderr,duration_ms,truncated}
specforge run --which node npx                     # where the runner finds each program
specforge wait --for 30s --url http://localhost:3000   # 0 when it answers (any status), 124 at the deadline (ADR 0342)
specforge wait --for 0 --changed 'src/**/*.rs' --since "$T" --pick .reason   # changed | deadline; --match RE --in FILE
specforge git repo --pick .top                     # the repository, read in process: no git program runs
specforge git head --pick .branch                  # {sha,branch,detached,unborn,upstream,ahead,behind}
specforge git rev HEAD~1 main:a.txt                # {revs:[{rev,sha,kind,exists,remote_branch}]}
specforge git status --pick '.untracked[]'         # the typed status, plus clean and untracked
specforge git status --except-spec --pick .clean   # --except <path> is read from here; --except-spec is the project's
specforge git repos wk --pick '.repos[clean=false].name'   # the repositories directly in a directory
specforge git config user.name --pick .value       # {key,value,values}
specforge git log main..HEAD --pick .count         # {count,commits:[{sha,parents,author,subject,body,trailers}]}
specforge git diff --base main --pick '.files[].path'  # -- <path>… filters; --staged, --worktree, --patch
specforge git diff --base main --pick '.files[spec_only=false].path'  # each file: spec, spec_only, spec_removed
specforge git merge-base main HEAD --pick .sha     # {sha}
specforge git show HEAD:spec/a.spec --pick .text   # {sha,bytes,binary,text}
specforge git branches [--remote]                  # {branches:[{name,sha,current,upstream,ahead,behind}]}
specforge git worktrees                            # {worktrees:[{path,branch,sha,main,locked,current}]}
specforge git clone <dir> <new-dir>                # {top,branch,sha}: a local repository, no hook, no remote
specforge git remotes --pick '.remotes[0].path'    # {remotes:[{name,url,push_url,host,path}]}: owner/repo
specforge git commit --add spec -m 'feat: x'       # {sha,branch,parents,files}: hooks run; --all, --remove, --no-verify
specforge git branch create|delete NAME            # {name,sha}: --at REV; delete --force for unmerged commits
specforge git switch [--create] NAME               # the head answer; a changed file is never overwritten
specforge git tag NAME [-m MSG] [--at REV]         # {name,sha}: annotated with -m
specforge git worktree add|remove|prune DIR        # add --branch B [--create]; remove --force with changes
specforge git merge B [--ff-only|--no-ff]          # {sha,fast_forward,conflicts:[{path,kind}]}: conflicts exit 1
specforge git reset [--soft|--hard --yes] REV      # {sha,mode}; --hard over changes needs --yes
specforge git restore [--staged] [--source REV] P  # {restored}
specforge git stash push|pop|list                  # push -m M -u: {sha}, null when nothing changed; pop [N]; {stashes:[{index,message,sha}]}
specforge git cherry-pick|revert REV               # as merge: the new sha, or the conflicts (exit 1)

# Extensions & registry
specforge extensions                 # list enabled builtins and installed extensions
specforge add @code/core             # enable a builtin, or install @scope/name@version from a registry
specforge add <spec> <spec>...       # several at once: one change, all or nothing
specforge remove <name>              # disable a builtin, drop an entry, or uninstall an extension
specforge extensions search <query>  # search registries
specforge publish                    # publish an extension to a registry
# There is no built-in registry: list yours under "registries" in specforge.json
# (see registry-trust.md); without one, add/update/extensions search/publish fail with E063.

# Writing your own extension (your own kinds, fields, edges, rules, commands)
specforge extension init             # scaffold an extension crate written with the SDK
specforge extension build            # build its WebAssembly component
specforge extension validate         # load the component and report its declaration's problems
specforge add ./path/to/ext.wasm     # load it in a project

# Tooling
specforge format                     # format .spec files
specforge migrate                    # bring .spec files to the current format: titles, and repeated reference lists moved into `defaults`
specforge collect                    # run the test runners (with your approval) and record what they prove
specforge grants                     # what the extensions may make the host do here, and this machine's approvals; approve, revoke, --store
specforge grants approve --root workspaces --at ~/gsd-workspaces   # name a root on this machine, for every project's verbs (no extension's); revoke --root <name> --machine
specforge doctor                     # health-check installed extensions and the files install wrote into a host; also names a detected collector's missing tool (cargo-llvm-cov, Kani, ...) with its install line
specforge install claude-code        # write the extensions' agents, skills, slash commands and hooks into a host (codex, cursor too); --check, --dry-run, --force
specforge uninstall claude-code      # remove exactly what install wrote
specforge mcp                        # start the MCP server (stdio); specforge.edit applies a list of typed edits
specforge explain E001               # explain a diagnostic code
```

## Configuration

Projects are configured via **`specforge.json`** (like `tsconfig.json`):

```json
{
  "$schema": "https://specforge.dev/schema/specforge.json",
  "extensions": [
    "@specforge/checks",
    "@gsd/core"
  ],
  "name": "payments",
  "spec_root": "spec",
  "version": "0.1.0"
}
```

An extension's settings go under `settings`, by extension name (`"settings": {"@acme/ext": {"tdd_mode": true}}`); `specforge settings` lists what they resolve to, `specforge schema --config` writes the file's JSON Schema with them typed, and the editor completes and checks them. `specforge settings set <extension> <name> <value>...` writes one after the check the load makes (a list takes every remaining word, a block `--value-json`) and `unset` removes it; a secret is never written there, nor by `set`.

`"facts": {"retain": 8}` bounds how many superseded fact stores a collector keeps under `.specforge/facts-history/` (1 to 100, default 8), so `specforge diff <rev>` still serves an older revision's facts.

`specforge init --extensions @gsd/core` creates this for you (`@gsd/core` brings its peer `@specforge/checks`); `specforge add` / `specforge remove` edit the `extensions` list afterwards.

---

## File defaults

A file states a kind's shared fields once (ADR 0149): `defaults <kind> { <field> <value> … }`.

1. It sits at the top level, before the file's first block (else E078), once per kind; it takes no title, `verify` or `method`.
2. It applies to every block of that kind in the same file: not another kind, file or importer.
3. A block that writes a field keeps its own value whole; `requirements []` says "none".
4. A default sets a field the kind declares (else E077, not applied).
5. A block field equal to its default, and a default no block takes, is W161. A typed edit never writes one.
6. `defaults` is reserved: never a kind, E013 as an id.
7. The graph holds the resolved value; its spans stay the default's, so diagnostics, references and rename point at the default's line.

```
defaults requirement {
  category "Authentication"
  tier     v1
}

requirement AUTH-01 "Sign in with email" {
  text "A user signs in with email and password"
}

requirement AUTH-02 "Reset a password" {
  text "A user resets a forgotten password by email"
}
```

`specforge migrate` hoists the reference lists a file's blocks repeat, for the fields their kind declares, into its defaults.

---

## Entities

The five structural keywords belong to the core grammar and exist in every project:

| Keyword | Node | What it is |
|---------|------|------------|
| `spec` | yes | The project's root entity: `spec "name" { version "0.1.0" }`. It configures nothing; configuration is `specforge.json` ([spec](entities/spec.md)) |
| `ref` | yes | An outside resource, id `scheme.kind:identifier`, title required: `ref gh.issue:42 "..."`. Prose cites it as `[gh.issue:42]`; only a kind that declares a `refs` field links it, and no builtin kind does, so a ref is W012 ([ref](entities/ref.md)) |
| `use` | no | An import of another `.spec` file |
| `define` | no | Reserved; registers nothing (W143) |
| `defaults` | no | A file's shared field values for one kind (above) |

---

Every other kind, field and relation below is generated from the surviving builtins' declarations, builtin by
builtin: first the kinds a collector of `@code/core` or `@specforge/checks` writes (never typed in a `.spec`
file), then the `@gsd/core` kinds; the language packs (`@rust/*`, `@javascript/*`) declare none. `specforge schema --kind <kind>` prints one kind as
your project loads it. A relation is written on its owning field only; the other side is derived (`query` shows it as incoming edges, `trace` as upstream).

<!-- relations:begin (generated: SPECFORGE_BLESS=1 cargo nextest run -p specforge-cli -E 'test(the_quick_reference_relations_are_generated)'; never edit by hand) -->
### api_item
> @code/core — One public entry of an API snapshot, written by an api pack's collector (ADR 0388): api:rust:<crate>::<path> (cargo public-api, a trait-impl member ...::<Type as Trait>::m), api:js:<package>::<name path> (api-extractor), the id holding no line, order nor source file (collector-written)

Optional: `accepted_signature`, `accepted_tag`, `accepted_visibility` (enum: public, crate, restricted, private), `change` (enum: added, unchanged, changed, narrowed, removed), `item`, `kind` (enum: module, function, method, field, struct, enum, union, trait, type, const, static, macro, class, interface, variable, namespace, variant, reexport, extern_crate, other), `path`, `signature`, `tag`, `visibility` (enum: public, crate, restricted, private)
Writes: `item` → item (`api_of`)

### coverage
> @code/core — What a coverage report (LCOV) says of one item, written by a coverage pack's collector (ADR 0388): cov:<item id> for the innermost item holding the report's lines, cov:@<file> for what no item of a file holds (code/W104) (collector-written)

Optional: `branches_found`, `branches_hit`, `file`, `functions_found`, `functions_hit`, `item`, `lines_found`, `lines_hit`
Writes: `item` → item (`covers`)

### dependency
> @code/core — One component of a CycloneDX bill of materials, written by an SBOM pack's collector (ADR 0388): dep:<package id>/<purl without qualifiers and subpath>, or dep:<package id>/@<[group/]name[@version]> for a component with no purl (code/W106); one fact per id, a purl listed twice merged (collector-written)

Optional: `direct`, `name`, `package`, `purl`, `scope` (enum: required, optional, excluded), `version`
Writes: `package` → package (`dependency_of`)

### item
> @code/core — A definition a source pack read (ADR 0347): every definition one path reaches is one item, cited by its id, rust:<crate>::<module path>::<name> or js:<package>/<file>::<name>[.<member>] (collector-written)

Optional: `attrs`, `doc`, `file`, `kind`, `names`, `package`, `signature`, `test_id`, `visibility` (enum: public, crate, restricted, private)
Writes: `package` → package (`in_package`), `test_id` → test (`runs_as`)
Written on the other side (derived, never a field here): api_item `item` (`api_of`), coverage `item` (`covers`), static_finding `item` (`found_in`), commit `items_changed` (`CommitItemsChanged`), requirement `satisfied_by` (`RequirementSatisfiedBy`)

### package
> @code/core — A package a manifest pack read (ADR 0347): pkg:cargo/<name>, pkg:cargo/<name>#<dir> or pkg:npm/<name>, a purl without its version (collector-written)

Optional: `depends_on`, `edition`, `engines`, `features`, `name`, `path`, `rust_version`, `targets`, `version`
Writes: `depends_on` → package (`uses_package`)
Written on the other side (derived, never a field here): dependency `package` (`dependency_of`), item `package` (`in_package`), static_finding `package` (`found_in_package`), vulnerability `package` (`affects`)

### static_finding
> @code/core — One result of a SARIF run (a lint or static analysis finding), written by a lint pack's collector (ADR 0388): sarif:<tool>/<rule>#<file>:<line>, #<file> with no line, neither with no location, ~2 on a repeat in document order (collector-written)

Optional: `file`, `item`, `level` (enum: error, warning, note, none, unknown), `line`, `message`, `package`, `rule`, `tool`
Writes: `item` → item (`found_in`), `package` → package (`found_in_package`)

### test
> @code/core — A test a runner ran, written by its runner pack's collector (ADR 0329): cite it by its id, js:<package>/<file>#<suite > … > name> or rust:<nextest binary id>#<test path> (collector-written)

Optional: `binary`, `file`, `name`, `names`, `package`, `status` (enum: passed, failed, skipped), `suite`
Written on the other side (derived, never a field here): item `test_id` (`runs_as`), test_run `test` (`run_of`)

### test_run
> @code/core — The run of a test (ADR 0329): run:<test id>, with the status the run gave it (collector-written)

Optional: `duration_ms`, `status` (enum: passed, failed, skipped), `test`
Writes: `test` → test (`run_of`)

### vulnerability
> @code/core — One OSV record of an osv-scanner report, written by a vulnerability pack's collector (ADR 0388): vuln:<package id>/<OSV id>, one fact per project package the scanned lockfile belongs to and OSV id, the versions of one dependency merged; severity critical, high, medium, low, else unknown (code/W107) (collector-written)

Optional: `aliases`, `osv_id`, `package`, `purl`, `severity` (enum: critical, high, medium, low, unknown), `summary`, `version`
Writes: `package` → package (`affects`)

### check_outcome
> @specforge/checks — What one check said of one value (ADR 0336), written by the checks collector: check:<entity>/<field>#<item>@<checker> (collector-written)

Optional: `checker`, `codes`, `digest`, `entity`, `field`, `item`, `observed_at`, `outcome`, `status` (enum: passed, failed, skipped)

### artifact
> @gsd/core — A file the plan provides (GSD must_haves.artifacts)

Required: `path`, `plan`, `provides`
Optional: `contains`, `exports`, `min_lines`, `state` (enum: present, missing, too_short, lacks_contains, lacks_export, unchecked)
Writes: `plan` → plan (`ArtifactPlan`)

### blocker
> @gsd/core — A blocker or concern that stops or slows the work (GSD STATE.md Blockers/Concerns)

Required: `text`
Optional: `gate`, `phase`, `plan`, `raised`, `resolved`
Writes: `gate` → task (`BlockerGate`), `phase` → phase (`BlockerPhase`), `plan` → plan (`BlockerPlan`)
Written on the other side (derived, never a field here): handoff `blockers` (`HandoffBlockers`)

### broken_window
> @gsd/core — A defect left in the code, open until it is fixed or waived (GSD WINDOWS.md)

Required: `description`, `kind` (enum: stub, todo, fixme, skipped_test, lint_warning, unmet_truth, unrun_verify, deviation), `phase`
Optional: `file`, `fixed_at`, `line`, `milestone`, `recorded_at`, `refactor`, `status` (enum: open, waived, fixed), `waiver`
Writes: `milestone` → milestone (`BrokenWindowMilestone`), `phase` → phase (`BrokenWindowPhase`), `refactor` → refactor_proposal (`BrokenWindowRefactor`)

### checkpoint
> @gsd/core — A checkpoint of a plan: a point where a human verifies, decides or acts (GSD <task type="checkpoint:*">)

Required: `kind` (enum: human_verify, decision, human_action, tdd_review), `plan`, `resume_signal`
Optional: `action`, `after`, `answer`, `auto_select`, `decision`, `gate` (enum: blocking, blocking_human, advisory), `how_to_verify`, `instructions`, `options`, `verification`, `what_built`
Writes: `after` → task (`CheckpointAfter`), `plan` → plan (`CheckpointPlan`)

### commit
> @gsd/core — A git commit that names a task or a plan, recorded from the repository's history

Optional: `at`, `created`, `deletions`, `descends_from`, `files`, `hash`, `insertions`, `items_changed`, `linked_by` (enum: Gsd-Task, title), `plan`, `subject`, `task`, `type`, `waiver`
Writes: `descends_from` → commit (`CommitDescendsFrom`), `items_changed` → item (`CommitItemsChanged`), `plan` → plan (`CommitPlan`), `task` → task (`CommitTask`)

### context
> @gsd/core — A phase's or a quick plan's context: its boundary, canonical references and discretion (GSD NN-CONTEXT.md, <quick_id>-CONTEXT.md)

Required: `boundary`
Optional: `canonical_refs`, `discretion`, `gathered` (date), `integration_points`, `patterns`, `phase`, `plan`, `reusable_assets`, `specifics`, `status` (enum: gathering, ready_for_planning)
Writes: `phase` → phase (`ContextPhase`), `plan` → plan (`ContextPlan`)

### decision
> @gsd/core — A decision, named D-01 within its phase or the project (GSD CONTEXT.md, PROJECT.md Key Decisions)

Required: `origin` (enum: context, project, summary, checkpoint), `text`
Optional: `area`, `autonomous`, `outcome` (enum: good, revisit, pending), `phase`, `plan`, `rationale`, `reversibility` (enum: reversible, costly, one_way), `settled`
Writes: `phase` → phase (`DecisionPhase`), `plan` → plan (`DecisionPlan`)
Written on the other side (derived, never a field here): handoff `decisions_made` (`HandoffDecisionsMade`), open_question `resolved_by` (`OpenQuestionResolvedBy`), project `key_decisions` (`ProjectKeyDecisions`), research `user_constraints` (`ResearchUserConstraints`), summary `key_decisions` (`SummaryKeyDecisions`)

### deferred_idea
> @gsd/core — An idea deferred out of a phase (GSD CONTEXT.md <deferred>)

Required: `origin` (enum: discussion, execution), `phase`, `text`
Optional: `status` (enum: open, resolved), `why`
Writes: `phase` → phase (`DeferredIdeaPhase`)

### deliverable
> @gsd/core — A thing a plan delivers and how it is checked (GSD SUMMARY coverage)

Required: `description`, `human_judgment`, `summary`
Optional: `checks`, `rationale`, `requirement`
Writes: `requirement` → requirement (`DeliverableRequirement`), `summary` → summary (`DeliverableSummary`)

### deviation
> @gsd/core — A deviation from the plan, or an issue met while executing it (GSD SUMMARY)

Required: `kind` (enum: deviation, issue), `summary`, `text`
Optional: `files`, `rule`
Writes: `summary` → summary (`DeviationSummary`)

### discussion
> @gsd/core — A phase's discussion log: the options weighed and the choices made (GSD NN-DISCUSSION-LOG.md)

Required: `phase`
Optional: `checkpoint`, `entries`
Writes: `phase` → phase (`DiscussionPhase`)

### disposition
> @gsd/core — A review finding and what the plan did about it (GSD Review Dispositions Ledger)

Required: `feedback`, `outcome` (enum: addressed, deferred), `plan`, `round`
Optional: `concern`, `reason`
Writes: `concern` → review_concern (`DispositionConcern`), `plan` → plan (`DispositionPlan`)

### dont_hand_roll
> @gsd/core — A problem a research says to solve with an existing library (GSD ## Don't Hand-Roll)

Required: `instead`, `problem`, `research`, `why`
Writes: `research` → research (`DontHandRollResearch`)

### edge
> @gsd/core — One edge-coverage row of a phase spec (GSD NN-SPEC.md ## Edge Coverage)

Required: `category` (enum: boundary, adjacency, empty, encoding, ordering, precision, idempotency, concurrency, unclassified), `requirement`, `spec`, `status` (enum: resolved, dismissed, unresolved)
Optional: `reason`, `resolution`, `verification` (enum: explicit, backstop)
Writes: `requirement` → locked_req (`EdgeRequirement`), `spec` → phase_spec (`EdgeSpec`)

### finding
> @gsd/core — A finding of a research (GSD ## Summary, project research files)

Required: `confidence` (enum: high, medium, low), `research`, `text`
Optional: `sources`, `topic` (enum: stack, features, architecture, pitfalls, other)
Writes: `research` → research (`FindingResearch`), `sources` → source (`FindingSources`)

### handoff
> @gsd/core — What the next session needs to continue (GSD .continue-here.md)

Required: `current_state`, `next_action`, `state` (enum: in_progress, blocked, almost_done)
Optional: `blockers`, `completed_work`, `context`, `decisions_made`, `phase`, `remaining_work`, `task`
Writes: `blockers` → blocker (`HandoffBlockers`), `decisions_made` → decision (`HandoffDecisionsMade`), `phase` → phase (`HandoffPhase`), `task` → task (`HandoffTask`)
Written on the other side (derived, never a field here): pause `handoff` (`PauseHandoff`)

### human_item
> @gsd/core — A check only a human can make (GSD human_verification)

Required: `expected`, `test`, `verification`, `why_human`
Optional: `uat`
Writes: `uat` → uat_test (`HumanItemUat`), `verification` → verification (`HumanItemVerification`)

### interview
> @gsd/core — One round of a phase spec's interview (GSD NN-SPEC.md Interview Log)

Required: `perspective` (enum: researcher, simplifier, boundary_keeper, failure_analyst), `question`, `round`, `spec`
Optional: `answer`, `locked`
Writes: `spec` → phase_spec (`InterviewSpec`)

### key_link
> @gsd/core — A wiring between two files the plan creates (GSD must_haves.key_links)

Required: `from`, `plan`, `to`, `via`
Optional: `pattern`, `state` (enum: wired, not_wired, unchecked)
Writes: `plan` → plan (`KeyLinkPlan`)

### lesson
> @gsd/core — A lesson learned (GSD RETROSPECTIVE.md, LEARNINGS.md)

Required: `text`
Optional: `graduated`, `kind` (enum: decision, lesson, pattern, surprise), `retrospective`, `status` (enum: open, deferred, promoted, dismissed), `top`
Writes: `retrospective` → retrospective (`LessonRetrospective`)

### locked_req
> @gsd/core — A locked requirement of a phase spec (GSD NN-SPEC.md)

Required: `acceptance`, `current`, `spec`, `target`
Optional: `shapes`, `text_en`, `traces`
Writes: `spec` → phase_spec (`LockedReqSpec`), `traces` → requirement (`LockedReqTraces`)
Written on the other side (derived, never a field here): edge `requirement` (`EdgeRequirement`), spec_prohibition `requirement` (`SpecProhibitionRequirement`)

### manual_check
> @gsd/core — A behaviour with no automated check (GSD Manual-Only Verifications)

Required: `behavior`, `instructions`, `validation`, `why_manual`
Optional: `requirement`
Writes: `requirement` → requirement (`ManualCheckRequirement`), `validation` → validation (`ManualCheckValidation`)

### methodology
> @gsd/core — A recorded methodology (GSD METHODOLOGY.md)

Required: `name`
Optional: `apply_when`, `diagnoses`, `recommends`

### milestone
> @gsd/core — A milestone: a shippable version of the project (GSD ROADMAP.md, MILESTONES.md)

Optional: `abandoned`, `accomplishments`, `api_breaks`, `branch`, `completion`, `delivered`, `first_commit`, `git_range`, `goal`, `progress`, `release`, `shipped` (date), `state` (enum: planned, in_progress, shipped, abandoned), `stats`, `tag`, `target_features`, `whats_next`, `workstream`
Writes: `workstream` → workstream (`MilestoneWorkstream`)
Written on the other side (derived, never a field here): broken_window `milestone` (`BrokenWindowMilestone`), milestone_audit `milestone` (`MilestoneAuditMilestone`), phase `milestone` (`PhaseMilestone`), retrospective `milestone` (`RetrospectiveMilestone`)

### milestone_audit
> @gsd/core — What an audit of a milestone found (GSD vX.Y-MILESTONE-AUDIT.md)

Required: `milestone`
Optional: `debt_accepted`, `gaps`, `integration` (enum: passed, issues), `nyquist`, `status` (enum: passed, gaps_found, tech_debt), `tech_debt`
Writes: `milestone` → milestone (`MilestoneAuditMilestone`)

### open_question
> @gsd/core — An open question of a research (GSD ## Open Questions)

Required: `question`, `research`, `unclear`
Optional: `known`, `recommendation`, `resolved_by`
Writes: `research` → research (`OpenQuestionResearch`), `resolved_by` → decision (`OpenQuestionResolvedBy`)

### override
> @gsd/core — A human accepts a truth the verifier could not verify (GSD verification override)

Required: `reason`, `truth`, `verification`
Optional: `accepts`, `at` (date), `by`
Writes: `truth` → truth (`OverrideTruth`), `verification` → verification (`OverrideVerification`)

### package_audit
> @gsd/core — A package a research audited for legitimacy (GSD package-legitimacy table)

Required: `package`, `registry`, `research`
Optional: `legitimacy` (enum: legitimate, suspicious, unknown)
Writes: `research` → research (`PackageAuditResearch`)

### pattern
> @gsd/core — An architecture pattern, or an anti-pattern, of a research (GSD ## Architecture Patterns)

Required: `name`, `research`, `what`
Optional: `anti`, `example`, `when`
Writes: `research` → research (`PatternResearch`)

### pause
> @gsd/core — Work paused for a handoff (GSD /gsd-pause-work)

Required: `reason`
Optional: `at`, `by`, `handoff`, `phase`, `plan`
Writes: `handoff` → handoff (`PauseHandoff`), `phase` → phase (`PausePhase`), `plan` → plan (`PausePlan`)

### phase
> @gsd/core — A phase of a milestone, named 03, 03.1 (inserted) or 999.1 (backlog) (GSD ROADMAP.md)

Required: `goal`, `milestone`, `slug`, `success_criteria`
Optional: `backlog`, `branch`, `completed` (date), `critical_path`, `critical_weight`, `depends_on`, `frontend`, `inserted`, `mode` (enum: standard, mvp), `plans_complete`, `requirements`, `status` (enum: not_started, planned, in_progress, executed, needs_review, complete, deferred)
Writes: `depends_on` → phase (`PhaseDependsOn`), `milestone` → milestone (`PhaseMilestone`), `requirements` → requirement (`PhaseRequirements`)
Written on the other side (derived, never a field here): blocker `phase` (`BlockerPhase`), broken_window `phase` (`BrokenWindowPhase`), context `phase` (`ContextPhase`), decision `phase` (`DecisionPhase`), deferred_idea `phase` (`DeferredIdeaPhase`), discussion `phase` (`DiscussionPhase`), handoff `phase` (`HandoffPhase`), pause `phase` (`PausePhase`), phase_spec `phase` (`PhaseSpecPhase`), plan `phase` (`PlanPhase`), refactor_proposal `phase` (`RefactorProposalPhase`), research `phase` (`ResearchPhase`), review `phase` (`ReviewPhase`), revision_conflict `phase` (`RevisionConflictPhase`), uat_session `phase` (`UatSessionPhase`), validation `phase` (`ValidationPhase`), verification `phase` (`VerificationPhase`)

### phase_spec
> @gsd/core — A phase's spec: what it delivers, falsifiably (GSD NN-SPEC.md)

Required: `goal`, `phase`
Optional: `acceptance`, `background`, `constraints`, `context_pack`, `created` (date), `in_scope`, `out_of_scope`, `scores`
Writes: `phase` → phase (`PhaseSpecPhase`)
Written on the other side (derived, never a field here): edge `spec` (`EdgeSpec`), interview `spec` (`InterviewSpec`), locked_req `spec` (`LockedReqSpec`), spec_prohibition `spec` (`SpecProhibitionSpec`)

### pitfall
> @gsd/core — A common pitfall of a research (GSD ## Common Pitfalls)

Required: `avoid`, `goes_wrong`, `name`, `research`, `why`
Optional: `warning_signs`
Writes: `research` → research (`PitfallResearch`)

### plan
> @gsd/core — A plan: the work of one phase in tasks, with its must-haves (GSD NN-MM-PLAN.md)

Required: `files_modified`, `objective`, `type` (enum: execute, tdd)
Optional: `agent_hint`, `autonomous`, `context_pack`, `context_refs`, `coupling_justified`, `depends_on`, `estimate`, `estimate_error`, `estimate_slices`, `executor_runtime`, `files_deleted`, `files_touched`, `gap_closure`, `output`, `phase`, `purpose`, `quick`, `requirements`, `slug`, `status` (enum: draft, checked, ready, executing, complete, halted, blocked), `strict_wave`, `success_criteria`, `summarized`, `verification`, `wave`, `wave0`
Writes: `depends_on` → plan (`PlanDependsOn`), `phase` → phase (`PlanPhase`), `requirements` → requirement (`PlanRequirements`)
Written on the other side (derived, never a field here): artifact `plan` (`ArtifactPlan`), blocker `plan` (`BlockerPlan`), checkpoint `plan` (`CheckpointPlan`), commit `plan` (`CommitPlan`, read here as `commits`), context `plan` (`ContextPlan`), decision `plan` (`DecisionPlan`), disposition `plan` (`DispositionPlan`), key_link `plan` (`KeyLinkPlan`), pause `plan` (`PausePlan`), plan_start `plan` (`PlanStartPlan`), prohibition `plan` (`ProhibitionPlan`), quick_batch `items` (`QuickBatchItems`), research `plan` (`ResearchPlan`), review `plans` (`ReviewPlans`), review_concern `plan` (`ReviewConcernPlan`), revision_conflict `plan` (`RevisionConflictPlan`), summary `plan` (`SummaryPlan`), task `plan` (`TaskPlan`), truth `plan` (`TruthPlan`), uat_gap `resolved_by` (`UatGapResolvedBy`), user_setup `plan` (`UserSetupPlan`), verify_gap `closed_by` (`VerifyGapClosedBy`)

### plan_start
> @gsd/core — When a plan was opened: `start_plan` records it once

Required: `plan`
Optional: `at`, `head`
Writes: `plan` → plan (`PlanStartPlan`)

### prohibition
> @gsd/core — Something the plan must not do (GSD must_haves.prohibitions)

Required: `plan`, `statement`, `verification` (enum: test, judgment)
Optional: `test`
Writes: `plan` → plan (`ProhibitionPlan`)

### project
> @gsd/core — The project: what it is, its core value, context and constraints (GSD PROJECT.md)

Required: `constraints`, `context`, `core_value`, `name`, `what`
Optional: `active`, `customer`, `key_decisions`, `out_of_scope`, `project_code`, `revenue_model`, `success_metric`, `updated`, `validated`, `windows_fixed`, `windows_open`, `windows_total`, `windows_waived`
Writes: `active` → requirement (`ProjectActive`), `key_decisions` → decision (`ProjectKeyDecisions`), `validated` → requirement (`ProjectValidated`)

### quick_batch
> @gsd/core — A batch of quick tasks run together (GSD BATCH.json)

Required: `items`
Optional: `base`, `created`, `eligible`, `status` (enum: open, complete)
Writes: `items` → plan (`QuickBatchItems`)

### refactor_proposal
> @gsd/core — A function whose complexity crossed the refactor threshold (GSD NN-REFACTOR.md)

Required: `phase`, `target_file`, `target_function`
Optional: `baseline`, `candidates`, `delta`, `disposition`, `reasons`, `score`, `status` (enum: proposed, accepted, declined)
Writes: `phase` → phase (`RefactorProposalPhase`)
Written on the other side (derived, never a field here): broken_window `refactor` (`BrokenWindowRefactor`)

### requirement
> @gsd/core — A requirement, named by its GSD id such as AUTH-01 (GSD REQUIREMENTS.md)

Required: `category`, `text`, `tier` (enum: v1, v2, out_of_scope)
Optional: `defined` (date), `proof` (enum: no_task, no_commit, not_run, no_test, failed, proven), `reason`, `satisfied_by`, `shapes`, `status` (enum: pending, in_progress, complete, blocked, gaps_found), `text_en`
Writes: `satisfied_by` → item (`RequirementSatisfiedBy`)
Written on the other side (derived, never a field here): deliverable `requirement` (`DeliverableRequirement`), locked_req `traces` (`LockedReqTraces`), manual_check `requirement` (`ManualCheckRequirement`), phase `requirements` (`PhaseRequirements`, read here as `phase`), plan `requirements` (`PlanRequirements`), project `active` (`ProjectActive`), project `validated` (`ProjectValidated`), summary `requirements_completed` (`SummaryRequirementsCompleted`), validation_row `requirement` (`ValidationRowRequirement`), wave0_item `for` (`Wave0ItemFor`)

### research
> @gsd/core — Research for a phase, a quick plan or the project (GSD NN-RESEARCH.md, <quick_id>-RESEARCH.md, research/*.md)

Required: `confidence` (enum: high, medium, low), `summary`
Optional: `context_pack`, `domain`, `phase`, `plan`, `researched` (date), `responsibility_map`, `user_constraints`
Writes: `phase` → phase (`ResearchPhase`), `plan` → plan (`ResearchPlan`), `user_constraints` → decision (`ResearchUserConstraints`)
Written on the other side (derived, never a field here): dont_hand_roll `research` (`DontHandRollResearch`), finding `research` (`FindingResearch`), open_question `research` (`OpenQuestionResearch`), package_audit `research` (`PackageAuditResearch`), pattern `research` (`PatternResearch`), pitfall `research` (`PitfallResearch`), source `research` (`SourceResearch`), stack_choice `research` (`StackChoiceResearch`)

### retrospective
> @gsd/core — A milestone's retrospective (GSD RETROSPECTIVE.md)

Required: `milestone`
Optional: `built`, `cost`, `inefficient`, `patterns`, `phases`, `plans`, `sessions`, `worked`
Writes: `milestone` → milestone (`RetrospectiveMilestone`)
Written on the other side (derived, never a field here): lesson `retrospective` (`LessonRetrospective`, read here as `lessons`)

### review
> @gsd/core — A cross-AI review round of a phase's plans (GSD NN-REVIEWS.md)

Required: `phase`, `plans`
Optional: `consensus`, `coverage`, `divergent`, `lanes`, `open`, `refused`, `reviewed_at`, `reviewers`, `strengths`, `unchecked`
Writes: `phase` → phase (`ReviewPhase`), `plans` → plan (`ReviewPlans`)
Written on the other side (derived, never a field here): review_concern `review` (`ReviewConcernReview`)

### review_concern
> @gsd/core — A concern a review round raised about a plan (GSD NN-REVIEWS.md concerns)

Required: `review`, `severity` (enum: high, medium, low), `text`
Optional: `actionable`, `drift`, `evidence`, `plan`, `reviewers`, `status` (enum: open, addressed, deferred)
Writes: `plan` → plan (`ReviewConcernPlan`), `review` → review (`ReviewConcernReview`)
Written on the other side (derived, never a field here): disposition `concern` (`DispositionConcern`)

### revision_conflict
> @gsd/core — A conflict a plan revision reported (GSD REVISION_CONFLICT lines)

Required: `conflicts_with`, `dimension`, `phase`, `plan`, `property`
Optional: `alternatives`, `raised`, `resolved`, `status` (enum: open, resolved)
Writes: `phase` → phase (`RevisionConflictPhase`), `plan` → plan (`RevisionConflictPlan`)

### source
> @gsd/core — A source a research cites (GSD ## Sources)

Required: `research`, `tier` (enum: primary, secondary, tertiary), `url`
Optional: `checked`
Writes: `research` → research (`SourceResearch`)
Written on the other side (derived, never a field here): finding `sources` (`FindingSources`)

### spec_prohibition
> @gsd/core — One must-NOT row of a phase spec (GSD NN-SPEC.md ## Prohibitions)

Required: `requirement`, `spec`, `statement`, `status` (enum: resolved, dismissed, unresolved)
Optional: `check_clean_fixture`, `check_kind` (enum: node_test, lint_rule), `check_rule`, `check_target`, `check_violation_fixture`, `reason`, `verification` (enum: test, judgment)
Writes: `requirement` → locked_req (`SpecProhibitionRequirement`), `spec` → phase_spec (`SpecProhibitionSpec`)

### stack_choice
> @gsd/core — A technology a research recommends (GSD ## Standard Stack)

Required: `name`, `purpose`, `research`
Optional: `rejected_because`, `tier` (enum: core, supporting, alternative), `version`
Writes: `research` → research (`StackChoiceResearch`)

### summary
> @gsd/core — What a plan did when it ended (GSD NN-MM-SUMMARY.md)

Required: `one_liner`, `plan`, `requirements_completed`, `status` (enum: complete, halted), `subsystem`
Optional: `actuals`, `affects`, `completed`, `duration`, `files_created`, `files_modified`, `halted_because`, `key_decisions`, `next_readiness`, `patterns_established`, `provides`, `requires`, `started`, `tags`, `tech_added`, `tech_patterns`, `threat_flags`
Writes: `key_decisions` → decision (`SummaryKeyDecisions`), `plan` → plan (`SummaryPlan`), `requirements_completed` → requirement (`SummaryRequirementsCompleted`)
Written on the other side (derived, never a field here): deliverable `summary` (`DeliverableSummary`), deviation `summary` (`DeviationSummary`), uat_session `source` (`UatSessionSource`)

### task
> @gsd/core — A task of a plan (GSD <task>)

Required: `action`, `done`, `plan`, `type` (enum: auto, tdd, tracer)
Optional: `acceptance`, `files`, `precondition`, `read_first`, `reversibility`, `status` (enum: pending, done), `verify`, `verify_human`, `verify_paths`, `verify_text`
Writes: `plan` → plan (`TaskPlan`)
Written on the other side (derived, never a field here): blocker `gate` (`BlockerGate`), checkpoint `after` (`CheckpointAfter`), commit `task` (`CommitTask`, read here as `commits`), handoff `task` (`HandoffTask`), validation_row `task` (`ValidationRowTask`)

### truth
> @gsd/core — A user-observable truth the plan makes true (GSD must_haves.truths)

Required: `plan`, `text`
Optional: `verification` (enum: explicit, backstop)
Writes: `plan` → plan (`TruthPlan`)
Written on the other side (derived, never a field here): override `truth` (`OverrideTruth`), verify_gap `truth` (`VerifyGapTruth`)

### uat_gap
> @gsd/core — What a UAT test found wrong (GSD UAT gap)

Required: `test`, `truth`
Optional: `artifacts`, `missing`, `reason`, `resolved_at`, `resolved_by`, `root_cause`, `severity` (enum: blocker, major, minor, cosmetic), `status` (enum: open, resolved)
Writes: `resolved_by` → plan (`UatGapResolvedBy`), `test` → uat_test (`UatGapTest`)

### uat_session
> @gsd/core — A user acceptance session of a phase (GSD NN-UAT.md)

Required: `phase`, `source`
Optional: `follow_ups`, `started`, `status` (enum: testing, partial, complete, diagnosed), `totals`
Writes: `phase` → phase (`UatSessionPhase`), `source` → summary (`UatSessionSource`)
Written on the other side (derived, never a field here): uat_test `session` (`UatTestSession`)

### uat_test
> @gsd/core — One thing a person checks (GSD UAT test)

Required: `expected`, `session`
Optional: `blocked_by` (enum: server, physical_device, release_build, third_party, prior_phase), `reason`, `reported`, `result` (enum: pending, pass, issue, skipped, blocked), `severity` (enum: blocker, major, minor, cosmetic), `source` (enum: human, automated)
Writes: `session` → uat_session (`UatTestSession`)
Written on the other side (derived, never a field here): human_item `uat` (`HumanItemUat`), uat_gap `test` (`UatGapTest`)

### user_setup
> @gsd/core — A setup step only a human can do: an account, an environment variable, a dashboard setting (GSD user_setup)

Required: `plan`, `service`, `why`
Optional: `dashboard`, `done`, `env_vars`, `local_dev`
Writes: `plan` → plan (`UserSetupPlan`)

### validation
> @gsd/core — How a phase's tasks are sampled by tests (GSD NN-VALIDATION.md)

Required: `phase`
Optional: `approval`, `config_file`, `context_pack`, `framework`, `full_cmd`, `max_latency_s`, `nyquist_compliant`, `quick_cmd`, `status` (enum: draft, validated), `wave_0_complete`
Writes: `phase` → phase (`ValidationPhase`)
Written on the other side (derived, never a field here): manual_check `validation` (`ManualCheckValidation`), validation_row `validation` (`ValidationRowValidation`), wave0_item `validation` (`Wave0ItemValidation`)

### validation_row
> @gsd/core — How one task is verified (GSD Per-Task Verification Map)

Required: `task`, `test_type` (enum: unit, integration, smoke, e2e, manual), `validation`
Optional: `command`, `file`, `file_exists`, `requirement`, `status` (enum: pending, green, red, flaky), `wave`
Writes: `requirement` → requirement (`ValidationRowRequirement`), `task` → task (`ValidationRowTask`), `validation` → validation (`ValidationRowValidation`)

### verification
> @gsd/core — What a phase's verifier found (GSD NN-VERIFICATION.md)

Required: `phase`
Optional: `anti_patterns`, `covered_digest`, `covered_files`, `deferred`, `re_verification`, `scan_partial`, `score`, `status` (enum: pending, passed, gaps_found, human_needed), `verified`
Writes: `phase` → phase (`VerificationPhase`)
Written on the other side (derived, never a field here): human_item `verification` (`HumanItemVerification`), override `verification` (`OverrideVerification`), verify_gap `verification` (`VerifyGapVerification`)

### verify_gap
> @gsd/core — A failed or partial truth a gap-closure plan can name (GSD verification gaps)

Required: `reason`, `truth`, `verification`
Optional: `artifacts`, `closed_by`, `missing`, `status` (enum: open, closed)
Writes: `closed_by` → plan (`VerifyGapClosedBy`), `truth` → truth (`VerifyGapTruth`), `verification` → verification (`VerifyGapVerification`)

### wave0_item
> @gsd/core — A file wave 0 must create before the tasks can be sampled (GSD Wave 0 Requirements)

Required: `kind` (enum: test_stub, fixture, framework_install), `path`, `validation`
Optional: `done`, `for`
Writes: `for` → requirement (`Wave0ItemFor`), `validation` → validation (`Wave0ItemValidation`)

### workstream
> @gsd/core — A workstream: a scope with its own milestones and phases (GSD workstreams)

Required: `purpose`
Optional: `status` (enum: active, complete)
Written on the other side (derived, never a field here): milestone `workstream` (`MilestoneWorkstream`)

### Relations

A relation is written on its owning field only; the other side is derived (ADR 0150).

| Owning field | From | To | Edge type | Extension |
|---|---|---|---|---|
| `api_item.item` | api_item | item | `api_of` | @code/core |
| `coverage.item` | coverage | item | `covers` | @code/core |
| `dependency.package` | dependency | package | `dependency_of` | @code/core |
| `item.package` | item | package | `in_package` | @code/core |
| `item.test_id` | item | test | `runs_as` | @code/core |
| `package.depends_on` | package | package | `uses_package` | @code/core |
| `static_finding.item` | static_finding | item | `found_in` | @code/core |
| `static_finding.package` | static_finding | package | `found_in_package` | @code/core |
| `test_run.test` | test_run | test | `run_of` | @code/core |
| `vulnerability.package` | vulnerability | package | `affects` | @code/core |
| `artifact.plan` | artifact | plan | `ArtifactPlan` | @gsd/core |
| `blocker.gate` | blocker | task | `BlockerGate` | @gsd/core |
| `blocker.phase` | blocker | phase | `BlockerPhase` | @gsd/core |
| `blocker.plan` | blocker | plan | `BlockerPlan` | @gsd/core |
| `broken_window.milestone` | broken_window | milestone | `BrokenWindowMilestone` | @gsd/core |
| `broken_window.phase` | broken_window | phase | `BrokenWindowPhase` | @gsd/core |
| `broken_window.refactor` | broken_window | refactor_proposal | `BrokenWindowRefactor` | @gsd/core |
| `checkpoint.after` | checkpoint | task | `CheckpointAfter` | @gsd/core |
| `checkpoint.plan` | checkpoint | plan | `CheckpointPlan` | @gsd/core |
| `commit.descends_from` | commit | commit | `CommitDescendsFrom` | @gsd/core |
| `commit.items_changed` | commit | item | `CommitItemsChanged` | @gsd/core |
| `commit.plan` | commit | plan | `CommitPlan` | @gsd/core |
| `commit.task` | commit | task | `CommitTask` | @gsd/core |
| `context.phase` | context | phase | `ContextPhase` | @gsd/core |
| `context.plan` | context | plan | `ContextPlan` | @gsd/core |
| `decision.phase` | decision | phase | `DecisionPhase` | @gsd/core |
| `decision.plan` | decision | plan | `DecisionPlan` | @gsd/core |
| `deferred_idea.phase` | deferred_idea | phase | `DeferredIdeaPhase` | @gsd/core |
| `deliverable.requirement` | deliverable | requirement | `DeliverableRequirement` | @gsd/core |
| `deliverable.summary` | deliverable | summary | `DeliverableSummary` | @gsd/core |
| `deviation.summary` | deviation | summary | `DeviationSummary` | @gsd/core |
| `discussion.phase` | discussion | phase | `DiscussionPhase` | @gsd/core |
| `disposition.concern` | disposition | review_concern | `DispositionConcern` | @gsd/core |
| `disposition.plan` | disposition | plan | `DispositionPlan` | @gsd/core |
| `dont_hand_roll.research` | dont_hand_roll | research | `DontHandRollResearch` | @gsd/core |
| `edge.requirement` | edge | locked_req | `EdgeRequirement` | @gsd/core |
| `edge.spec` | edge | phase_spec | `EdgeSpec` | @gsd/core |
| `finding.research` | finding | research | `FindingResearch` | @gsd/core |
| `finding.sources` | finding | source | `FindingSources` | @gsd/core |
| `handoff.blockers` | handoff | blocker | `HandoffBlockers` | @gsd/core |
| `handoff.decisions_made` | handoff | decision | `HandoffDecisionsMade` | @gsd/core |
| `handoff.phase` | handoff | phase | `HandoffPhase` | @gsd/core |
| `handoff.task` | handoff | task | `HandoffTask` | @gsd/core |
| `human_item.uat` | human_item | uat_test | `HumanItemUat` | @gsd/core |
| `human_item.verification` | human_item | verification | `HumanItemVerification` | @gsd/core |
| `interview.spec` | interview | phase_spec | `InterviewSpec` | @gsd/core |
| `key_link.plan` | key_link | plan | `KeyLinkPlan` | @gsd/core |
| `lesson.retrospective` | lesson | retrospective | `LessonRetrospective` | @gsd/core |
| `locked_req.spec` | locked_req | phase_spec | `LockedReqSpec` | @gsd/core |
| `locked_req.traces` | locked_req | requirement | `LockedReqTraces` | @gsd/core |
| `manual_check.requirement` | manual_check | requirement | `ManualCheckRequirement` | @gsd/core |
| `manual_check.validation` | manual_check | validation | `ManualCheckValidation` | @gsd/core |
| `milestone.workstream` | milestone | workstream | `MilestoneWorkstream` | @gsd/core |
| `milestone_audit.milestone` | milestone_audit | milestone | `MilestoneAuditMilestone` | @gsd/core |
| `open_question.research` | open_question | research | `OpenQuestionResearch` | @gsd/core |
| `open_question.resolved_by` | open_question | decision | `OpenQuestionResolvedBy` | @gsd/core |
| `override.truth` | override | truth | `OverrideTruth` | @gsd/core |
| `override.verification` | override | verification | `OverrideVerification` | @gsd/core |
| `package_audit.research` | package_audit | research | `PackageAuditResearch` | @gsd/core |
| `pattern.research` | pattern | research | `PatternResearch` | @gsd/core |
| `pause.handoff` | pause | handoff | `PauseHandoff` | @gsd/core |
| `pause.phase` | pause | phase | `PausePhase` | @gsd/core |
| `pause.plan` | pause | plan | `PausePlan` | @gsd/core |
| `phase.depends_on` | phase | phase | `PhaseDependsOn` | @gsd/core |
| `phase.milestone` | phase | milestone | `PhaseMilestone` | @gsd/core |
| `phase.requirements` | phase | requirement | `PhaseRequirements` | @gsd/core |
| `phase_spec.phase` | phase_spec | phase | `PhaseSpecPhase` | @gsd/core |
| `pitfall.research` | pitfall | research | `PitfallResearch` | @gsd/core |
| `plan.depends_on` | plan | plan | `PlanDependsOn` | @gsd/core |
| `plan.phase` | plan | phase | `PlanPhase` | @gsd/core |
| `plan.requirements` | plan | requirement | `PlanRequirements` | @gsd/core |
| `plan_start.plan` | plan_start | plan | `PlanStartPlan` | @gsd/core |
| `prohibition.plan` | prohibition | plan | `ProhibitionPlan` | @gsd/core |
| `project.active` | project | requirement | `ProjectActive` | @gsd/core |
| `project.key_decisions` | project | decision | `ProjectKeyDecisions` | @gsd/core |
| `project.validated` | project | requirement | `ProjectValidated` | @gsd/core |
| `quick_batch.items` | quick_batch | plan | `QuickBatchItems` | @gsd/core |
| `refactor_proposal.phase` | refactor_proposal | phase | `RefactorProposalPhase` | @gsd/core |
| `requirement.satisfied_by` | requirement | item | `RequirementSatisfiedBy` | @gsd/core |
| `research.phase` | research | phase | `ResearchPhase` | @gsd/core |
| `research.plan` | research | plan | `ResearchPlan` | @gsd/core |
| `research.user_constraints` | research | decision | `ResearchUserConstraints` | @gsd/core |
| `retrospective.milestone` | retrospective | milestone | `RetrospectiveMilestone` | @gsd/core |
| `review.phase` | review | phase | `ReviewPhase` | @gsd/core |
| `review.plans` | review | plan | `ReviewPlans` | @gsd/core |
| `review_concern.plan` | review_concern | plan | `ReviewConcernPlan` | @gsd/core |
| `review_concern.review` | review_concern | review | `ReviewConcernReview` | @gsd/core |
| `revision_conflict.phase` | revision_conflict | phase | `RevisionConflictPhase` | @gsd/core |
| `revision_conflict.plan` | revision_conflict | plan | `RevisionConflictPlan` | @gsd/core |
| `source.research` | source | research | `SourceResearch` | @gsd/core |
| `spec_prohibition.requirement` | spec_prohibition | locked_req | `SpecProhibitionRequirement` | @gsd/core |
| `spec_prohibition.spec` | spec_prohibition | phase_spec | `SpecProhibitionSpec` | @gsd/core |
| `stack_choice.research` | stack_choice | research | `StackChoiceResearch` | @gsd/core |
| `summary.key_decisions` | summary | decision | `SummaryKeyDecisions` | @gsd/core |
| `summary.plan` | summary | plan | `SummaryPlan` | @gsd/core |
| `summary.requirements_completed` | summary | requirement | `SummaryRequirementsCompleted` | @gsd/core |
| `task.plan` | task | plan | `TaskPlan` | @gsd/core |
| `truth.plan` | truth | plan | `TruthPlan` | @gsd/core |
| `uat_gap.resolved_by` | uat_gap | plan | `UatGapResolvedBy` | @gsd/core |
| `uat_gap.test` | uat_gap | uat_test | `UatGapTest` | @gsd/core |
| `uat_session.phase` | uat_session | phase | `UatSessionPhase` | @gsd/core |
| `uat_session.source` | uat_session | summary | `UatSessionSource` | @gsd/core |
| `uat_test.session` | uat_test | uat_session | `UatTestSession` | @gsd/core |
| `user_setup.plan` | user_setup | plan | `UserSetupPlan` | @gsd/core |
| `validation.phase` | validation | phase | `ValidationPhase` | @gsd/core |
| `validation_row.requirement` | validation_row | requirement | `ValidationRowRequirement` | @gsd/core |
| `validation_row.task` | validation_row | task | `ValidationRowTask` | @gsd/core |
| `validation_row.validation` | validation_row | validation | `ValidationRowValidation` | @gsd/core |
| `verification.phase` | verification | phase | `VerificationPhase` | @gsd/core |
| `verify_gap.closed_by` | verify_gap | plan | `VerifyGapClosedBy` | @gsd/core |
| `verify_gap.truth` | verify_gap | truth | `VerifyGapTruth` | @gsd/core |
| `verify_gap.verification` | verify_gap | verification | `VerifyGapVerification` | @gsd/core |
| `wave0_item.for` | wave0_item | requirement | `Wave0ItemFor` | @gsd/core |
| `wave0_item.validation` | wave0_item | validation | `Wave0ItemValidation` | @gsd/core |

Edge types no field writes: `HandoffCompletedWorkTask`, `LessonGraduatedTarget`, `LessonGraduatedUntil`, `MilestoneAuditGapsRequirement`, `MilestoneAuditTechDebtPhase`, `MilestoneCompletionAudit`, `PlanCouplingJustifiedPeer`, `PlanGapClosure`, `SummaryRequiresPhase`, `TaskReversibilitySettledBy`, `UatSessionFollowUpsTest`, `VerificationDeferredAddressedIn`, `VerificationDeferredTruth`, `names`.
<!-- relations:end -->

---

## Validation Codes

Every diagnostic code, with its meaning, owner and fix, is listed in [Diagnostic Codes](diagnostics.md), generated from the catalog that `specforge explain <CODE>` prints.
