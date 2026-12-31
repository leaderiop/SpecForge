# An extension contributes agents, skills, slash commands and hooks, rendered into each host by install

**Status:** accepted (2026-10-28, architecture round 33, plan K9). Extends [ADR 0010](0010-operations-reach-the-registry-through-a-port.md)
(a second port, the host renderer), [ADR 0012](0012-one-extension-declaration.md) (four surface item kinds),
[ADR 0013](0013-typed-extension-calls.md) (two typed calls), [ADR 0037](0037-the-sandbox-is-limits-the-host-enforces.md)
(a hook gets facts, never a capability), [ADR 0084](0084-a-crates-layer-is-its-folder.md) (the adapters layer gains
`specforge-hosts`), [ADR 0097](0097-an-extension-commands-name-is-judged-by-its-route.md) (host names are one
namespace), [ADR 0289](0289-an-extension-writes-through-an-edit-plan-the-host-applies.md) (a hook's plan, the locked
journaled write) and [ADR 0291](0291-an-extension-contributes-mcp-prompts.md) (a slash command is the host binding of a
prompt). Takes extension protocol 1.10.0, shared with K8. Extended by [ADR 0306](0306-install-refuses-an-unusable-specforge-json-and-uninstall-removes-only-what-install-created.md) (install refuses an unusable specforge.json; uninstall removes only what install created). Extended by [ADR 0317](0317-when-names-several-settings.md) (`when` names several settings; a command is told its host). Extended by [ADR 0320](0320-a-hook-is-told-git-facts-and-the-real-path-of-what-its-tool-names.md)-[0324](0324-a-hook-runs-without-a-compile-and-a-deny-hook-fails-closed-without-the-binary.md) (K20c: a hook's git facts, real paths, `file_changed`, hosts, other extensions' settings, no compile, a fail-closed line).
Amended by [ADR 0337](0337-the-ports-protocol-is-2-0-0-inputs-are-one-list-and-effects-are-journaled.md): the keys a command, prompt or hook declared to be served are `Input` variants (`inputs`).
Extended by [ADR 0334](0334-engine-tools-are-one-catalogue-below-the-surfaces.md) (`specforge:` tool classes, resolution, the generated SpecForge tools section).

## Context

A workflow reaches an agent through its host: a Markdown agent, a skill, a slash command, a hook entry and the MCP
server's entry in the host's project files. Those files were written by hand or by a node installer that copied one
vendor's text, so they drifted from the project's extensions, from their settings and from each other. Guards that must
run before a write ran as one script per host. An agent could write a `.spec` file with the host's own Write tool and set
a value that only a command computes or only a person writes (ADR 0287, ADR 0289).

## Decision

- **D1. An extension declares four kinds in its surfaces**: `agents`, `skills`, `slash_commands` and `hooks`. Metadata
  is declared; an agent's or skill's body is written by one `render__` export, called only by install, with the host,
  the variant and the settings in hand (describe runs on every load, and a body may be a megabyte). A slash command has
  no body of its own: it is the host binding of one of the extension's prompts or commands, named `<short>-<route>`, a
  trampoline to that target's own surface, so the workflow has one source and the host holds no stale copy. Tools are
  host-neutral classes (`read`, `write`, `edit`, `shell`, `search`, …, `mcp:<server>/<glob>`) that each adapter maps;
  a model is a tier or a `setting:` naming one. The registry fails closed as for prompts: a contribution it cannot serve
  is W021 and dropped, and a host name claimed twice is E039.
- **D2. A host is a file format, never a domain.** `specforge install <host>` renders the contributions through a
  port, `HostRenderer`, that `specforge-hosts` implements (adapters layer) for Claude Code, Codex and Cursor. The adapters
  know layouts, config merges and hook protocols, and no word of any extension. Install writes project-local files only
  (`.claude/`, `.codex/`, `.cursor/`, `.mcp.json`): the contributions come from the project's lock, so a global install
  would serve one project's versions to every project. What a host cannot take is reported `not_rendered`, never written.
  The Claude Code layout and protocol follow its documentation; the Codex and Cursor ones could not be verified when this
  was written and are documented as such.
- **D3. Install owns exactly what it marked.** A file it writes carries a marker line with its host, source and the
  digest of the rest. A config entry (JSON or TOML) carries no marker line of its own, so it is owned by a mark and a
  place: a hook command ends with the comment `# specforge-install` (the hook command line of a TOML entry carries it
  too), and the MCP server is the entry named `specforge` of the host's server table, in the hook table or server table
  install itself merges into. A user's hook or server whose command merely mentions `specforge` is not owned and is
  never changed or removed; uninstall strips only what it marked, and removes a config file only if nothing else is left
  in it and install created it. Install never follows a link: a link where it would write or remove, or in the path to
  it, is refused. An unmarked file is never written, moved or removed (`foreign_file`); a marked file edited since is refused
  (`edited_file`) unless forced. The plan is compared with the disk file by file and entry by entry, refusals are
  reported together and nothing is written, and the write is one change under the write lock and the journal (ADR 0289):
  idempotent, all or nothing, uninstall the same plan against a tree that renders nothing. `doctor` reports a marked
  file edited since and an install stale against the project.
- **D4. A hook is a function called on a host event.** Each hook is one host entry that runs
  `specforge hook <short>.<id> --host … --event …`, whose flags repeat the declaration so a non-matching event exits
  before anything is loaded. The sandbox grants no file system, so the host computes the facts a guard needs (paths with
  their size and place in the spec root, a shell command's words, a commit's message) and sends the graph and the state
  only when declared. A declared timeout is the call's budget; a trap, a timeout or a malformed answer applies the hook's
  `on_failure` (`allow` by default, `deny` for a guard) with E028. A plan a hook answers goes through the edit-plan step
  with the hook as its origin; a refused plan is a deny on a pre event and a notice otherwise. The adapter maps the
  neutral answer to the host's protocol.
- **D5. A hook or command keeps small state the host writes.** Per extension, per project and per session, JSON objects
  under `.specforge/state/` of at most 64 KiB, read when declared and patched with JSON merge patches the host applies
  after any plan, as one journaled change under the write lock (never through a link); a patch over the cap is refused
  whole, and the plan the command applied stands, the refusal reported beside it. Sessions untouched for 30 days go at the
  next write. State is never project truth: no rule reads it and a compile never depends on it.
- **D6. Every install wires `core.spec_guard`**, the host's own hook, on a host's Write or Edit of a `.spec` file
  (on Codex and Cursor also the patch tools `apply_patch` and `ApplyPatch`, read from their `*** Update File:` and
  `*** Add File:` sections; the shape of that input is the one the hosts document and is a draft, like the rest of
  those two hosts). A patch is read from a patch tool's own input alone, a header however it is spaced, a hunk found as
  Codex finds it; the text of a write or an edit is never read as a patch, and where an input can be read more than one
  way each reading is judged and any deny denies (amended 2026-12-24). It fails closed: an event over 4 MiB or not the host's JSON is denied. It judges the file as the write would leave it, as a hand edit: a computed value (E082), a harness value with no ledger
  line (E083) or a kind or field only a person writes is denied, naming the entity, the field and the tool; any other new
  error is context for the agent. It is a boundary of the host's tools, not of the file system. There is no new judging
  mode: the compiled project's `edited` and a comparison of the human-only entities of the two graphs are enough.

## Rejected

Bodies in describe: heavy on every load. A manifest of what install wrote: one more file to merge, lost per clone when
git-ignored; a marker travels with the file. A global install. One dispatcher entry per event: per-hook timeouts and
failure policies are the host's own and a host shows which hook denied (the upgrade if many hooks per tool call prove
slow). Denying every raw `.spec` write: it would block prose, comments and layout the typed tools do not cover.
Reading a commit message from a `-F` file: the file is not a project file, so the host reads no message from it.

## Consequences

Four declaration lists and two exports (`render__`, `hook__<id>`), a host port and a crate of adapters, `install`,
`uninstall` and `hook` commands, a state store, a core hook, two doctor findings and a protocol minor shared with ADR
0291. An older host ignores the new keys and installs nothing. A project whose extensions contribute nothing to a host
declares and runs as it did. Codex and Cursor output is a draft until it has run in those hosts: their tests compare
with goldens the adapters wrote, not with a run of the host. A host that cannot find `specforge` on its PATH (a GUI
launch) runs no hook at all, the spec guard among them, and says so in its own way only; install writes the bare command
name, and `doctor` does not check the host's PATH.

## Amendment (2026-11-07): the shell-word reader lives in the guest wire

D4's facts stay the host's: a hook gets a shell command's words from the host and reads no command text itself. The
reader they come from is `specforge_protocol_types::shell`, in the crate host and guest both compile, because a guest
now reads command text that no hook event carries: `automated_guard` and the verify-path grounding read a plan's
`<automated>` commands, and follow a nested `bash -c '…'`, which a host input of one argument would not reach. One
reader on both sides keeps a hook's facts and a command's judgement from disagreeing about what a line runs, and adds
nothing to the wire.

It holds what a word is and what ends one: a redirect ends the word before it and is no part of a command's words
(`Segment::redirects` holds each redirect's descriptor, operator and target), and a command substitution stays in its
word and is read beside it (`Segment::substitutions`), to a bound. It has no dependency, and its tests sit out of line.

An edit to it stales every builtin blob (ADR 0050): the reader is an input of each one, so the change re-vendors
([docs/agents/revendor.md](../agents/revendor.md)).
