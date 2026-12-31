# The host owns every effect through one effect plane

**Status:** accepted (2026-11-03, ports round, plan 01). Plan 01 writes D1, D3 and D5; plan 02 writes D2 and D6
(grants, consent, secrets); plan 04 writes D4 (the faces extensions use) and the E089 of D5. **Supersedes exact
sentences only:** in [ADR 0002](0002-test-runner-extensions.md) "Execution", "extensions stay pure wasm with no
process, file or network access" and the sentence that rejects a guest-side `exec` host import; in
[ADR 0037](0037-the-sandbox-is-limits-the-host-enforces.md) D5, only the clause "and no extension needs it (an analyzer
is handed each file's content)". **Amends** ADR 0037 D1 (no capability beyond the `specforge:host` ports a grant
binds), [ADR 0079](0079-the-smt-solver-is-one-port-that-analyze-and-doctor-take.md) D4,
[ADR 0125](0125-collects-machine-is-one-port-the-caller-passes.md) D1 and D5,
[ADR 0145](0145-the-session-reads-sources-through-the-disk-the-surface-hands-it.md) D3 and D4 and
[ADR 0287](0287-who-writes-a-field-is-declared.md) D6. Builds on
[ADR 0326](0326-a-host-refuses-a-guest-of-a-newer-protocol-minor.md) D1a/D1b (the load seam).
Amended by [ADR 0345](0345-the-syntax-import-and-collectors-that-read-answer-and-are-served-facts.md) (D4: a fifth port, `syntax`, granted on the fs and git read scopes; D5: a `syntax` import is backed by an `fs` or a `git` capability).
Amended by [ADR 0348](0348-a-collector-declares-a-config-file-and-the-rust-packs.md) (D2.1: a `process` capability may carry one config file the host writes before the run, and its argv the `{config}` placeholder).
The Windows leg of CI also runs a named subset beside the effect plane's tests ([ADR 0375](0375-ci-caches-are-keyed-once-each-job-has-a-time-budget-and-windows-runs-a-named-subset.md) D4).

## Context

- **A guest has no I/O.** Its world imports nothing and its WASI context grants nothing (ADR 0037 D1).
- **Extensions get I/O two bespoke ways:** declared reads the host serves (ADR 0293, ADR 0320), and a collector argv
  the host runs after consent (ADR 0002, ADR 0125).
- **The host spawns through three runners.** One of them, the collector's, has no deadline and no output cap: a test
  command that never ends keeps `specforge collect` alive forever.
- **The host reaches git through a process-global default.** `History` had a `static DEFAULT` that every surface
  installed and every reader fell back to.
- **The only HTTP client lived inside the registry adapter**, on webpki roots only.
- **Six path resolvers** decided "inside the project" each their own way. E016 decided nothing: it accepted `..`,
  absolute paths, links out and case variants, and its did-you-mean listed any directory on the machine.
- **What comes next needs more.** The serves-itself programme needs git, HTTP and files with nothing installed; value
  checkers need HTTP, git reads and contained files.

## D1. One effect plane, four ports

Every effect the host performs on behalf of anyone goes through `kernel/effects` (`specforge-effects`): an extension,
a check, a CLI verb or the host's own baseline. It has four ports, each an object-safe trait the caller passes:

| Port | Requests | Adapter (pure Rust, compiled in) |
|---|---|---|
| `Process` | run an argv in a directory, with a deadline, env changes, stdin and an output cap | `adapters/process` (`specforge-process`): the one runner. It resolves a bare program name through PATH's absolute entries only (a relative or empty entry is skipped, and a program found only there is refused, naming the remedy), × PATHEXT on Windows (the request's own when it sets them), starts the program in its own process group or a Job, kills that group or Job past the deadline or the output cap (and on the host's SIGINT or SIGTERM), caps output at 64 MiB per stream, and reads CRLF as LF in text mode. A program that exits cleanly leaving a child holding its output is not killed: its output is read for a short grace, then returned. The environment is the parent's with the request's variables, minus a secret deny-list applied last (`*_TOKEN`, `*_SECRET`, `*_PASSWORD`, `*_KEY`, `*_CREDENTIALS`, `AWS_*`, `GOOGLE_APPLICATION_CREDENTIALS`; ADR 0360 D13 extends it and adds the credential filter for a requested program), so a request cannot put a secret back |
| `Http` | method, URL, headers (sensitive ones redacted), body, body cap, timeout, redirect count, private-address opt-in | `adapters/http` (`specforge-http`): reqwest 0.13 with `ring` and the platform verifier. On Linux the webpki roots are extra anchors, never a retry after a rejection. System and env proxies, every redirect re-checked and followed by hand, the destination's resolved-address class checked (never a proxy's own host), outcome classes normalised across OSes |
| `Fs` | stat, read, walk under a **named root** | `adapters/fs` (`specforge-fs`): std::fs behind `Contained` |
| `Git` | the nine History reads (`locate`, `commit`, `merge_base`, `files`, `tree`, `sizes`, `blobs`, `branch`, `status`), moved unchanged | `GitCli` (`specforge-git`), run through the `Process` port |

- **Behind a proxy.** The client judges a destination's name on this machine before sending, but the proxy resolves it: a name that does not resolve here, resolves differently there or changes between the two is the proxy's to refuse, and no client can close that. The proxy's own host is judged as the destination's is: each hop asks the caller's
  policy (`Redirects::through_proxy`), and a grant permits it as a host the request reaches (ADR 0339 D2), so a
  proxy on a host the grant does not reach is `denied` before anything is sent. A guest's capability that lists hosts
  must list its user's proxy.
- **Wire types.** Requests and outcomes are serde types in `protocol-types/src/effects.rs`. The host computes a
  canonical digest over them (`specforge_effects::digest`: sorted keys, sensitive header values redacted), so no
  guest blob gains a hash.
- **One path containment.** `Contained` replaces the six resolvers. A path is contained in the root it names
  (`spec`, `project` or a named root), not in the project; `"<root>/rest"` names the root inside the string. It checks
  lexically (an absolute path or a `..` that climbs is **E094**), then for real, hop by hop (a link that lands outside
  is **E094**), and compares each name with the directory listing (a case variant is **W174** on every OS). A
  backslash in a spec's text is read as `/` and reported (**W175**): a spec is read alike on every OS. In a path a person
  typed, a guest asks for or the disk listed it is a separator on Windows alone (`Contained::on_disk`): elsewhere
  `logs\out` is a file of that name, never `logs/out`. An unknown `<name>` is **E095**. It applies the ADR 0293 D3a
  credential deny-list. A suggestion is only ever drawn from a parent `Contained` holds.
- **A `spec_root` outside the project** (ADR 0145 D4) is its own root: `spec`-rooted paths are contained in it, and
  `Roots` flags it as outside, so a grant can treat it as an outside root.
- **Composition.** Callers pass `Ports` from the composition root (the CLI, the LSP, the MCP server, the hook). The
  History `static DEFAULT` is deleted: with no git port given, no git is asked. `common::process`,
  `ProcessMachine`'s spawn and `extension_authoring`'s raw `output()` become calls on `Process`.
- **The limits of a port call.**

  | Port | Limit | Value |
  |---|---|---|
  | process | deadline ceiling, for any process a request or an extension asks for | 600 s |
  | process | deadline ceiling of the host's own `extension build` | 30 min |
  | process | output cap | 64 MiB per stream |
  | http | connect | 5 s |
  | http | total per request | 10 s by default, held to a 60 s ceiling |
  | http | redirects | at most 5 |
  | http | body ceiling | 64 MiB |

  - Time inside a host import does not count against the guest's epoch deadline: `Store::epoch_deadline_callback`
    re-arms it, and the port's own deadline bounds the import.
  - An effectful call of a guest that imports a port runs on a fresh instance, not under the extension's mutex.
  - An answer copied into a guest is held to a quarter of its `max_memory_mb` (`http::guest_body_cap`).

## D2. A grant is what is declared, gated, under the ceiling and approved

What an extension may make the host do is its **grant**, decided once per extension and environment
(`specforge_effects::Grant`, pure over its inputs): the intersection of what it declares, what the call kind's gate
allows, what the project's effects ceiling leaves, and what this machine approved.

- **D2.1 Declared.** An extension declares its **capabilities** in a describe category, `capabilities`: each a
  **scope name** (a word, unique in the extension), a required `why`, the call kinds it is for (none: every kind the
  gate allows its port) and one port scope: `http` (schemes, methods, hosts listed or `from_values`, an optional
  `secret_header`), `fs` (roots and ops: stat, read, walk, write), `process` (an argv template and a deadline) or
  `git` (read, write). A collector with a command names its `process` capability (`capability`); the SDK's
  `.run(argv)` declares that capability for it. A bad capability is W021 and grants nothing. `Operation`, the call
  kind, is a wire type. What a person approves of a `process` scope is its words, not the program they find: a bare
  name is looked up in `PATH`'s absolute entries at each run and a relative one from the project root, so another file
  put there runs under the same approval, as it would from a shell. An approval trusts the extension's command on this
  machine; it is no check of the machine's programs or of the project's own scripts.
- **D2.2 Gated.** A fixed table of the host says which ports each call kind may use: a pass, validator or hook reads
  files and git; a prompt, render, scan or migrate reads files; collect may use every port; a command every port but
  process; an MCP tool or resource reads files and git and may use http; handshake and describe none.
- **D2.3 Under the ceiling.** `effects` in `specforge.json` can only narrow (`"off"` removes a port; an object keeps
  what it lists), and `roots` names extra roots beside the built-in `spec` and `project`, each resolved once per load
  to its canonical target, inside or outside the project. What is not used as written is E109 at its key; each
  capability the ceiling narrows is W171 at the narrowing key. There is no per-extension ceiling: ADR 0288's `gates`
  switch an extension's family off.
- **D2.4 Approved.** File and git reads inside the project need no approval; `http`, `process`, a file or git write
  need a **capability approval** per project, extension, provenance and scope name, builtins included; a named root
  outside the project needs a **root approval** per project, keyed by its canonical target and shared by every
  extension. An approval stores the scope as the ceiling narrowed it and covers any narrower grant; a wider one asks
  again. A builtin's approval is keyed by its name and meets only a builtin load; a third-party extension's (a `.wasm`
  file entry's included) by its blob's digest, so a new blob asks again. Every approval a run needs is settled before
  its first effect (`specforge_ops::settle::settle`): `--yes` approves for this run and stores nothing, a terminal is
  asked once per scope or root and a yes is stored, nobody to ask (MCP, `--format json`) means stored approvals only.
  Only the scopes a run uses are asked for (collect: the selected collectors' commands).
- **D2.5 The store.** The approvals live in the user's **consent store**, `~/.specforge/consent.json` (versioned,
  outside every project, so a cloned repository cannot approve its own effects), behind the `Consent` port
  (`specforge_ops::consent::UserConsent`; `testing::MemoryConsent`). Every change is read, changed and written under a
  sidecar lock, privately and atomically (ADR 0193). A store that cannot be read or parsed, that a newer specforge
  wrote, that lies inside the project (`SPECFORGE_CONSENT_FILE` there, or a home that is the project or lies in it), or
  that belongs to another user or is writable by group or others, or whose directory is (Unix; Windows has no such
  mode, ADR 0178), is never written over and approves nothing: W186.
  People read and change it with `specforge grants` (`list`, `--store`, `approve`, `revoke`); doctor lists each
  capability's grant and the named roots.
- **D2.6 Provenance.** The load hands the runtime each extension's provenance (builtin, or a third party and its
  blob's digest), and the approval key is built from it.
- **D2.7 Denied.** A request the gate, the declaration or the ceiling refuses is E090 and is never asked about. One
  that needs an approval this machine has not given is the caller's to say: collect's E059 (naming
  `specforge grants approve`), or W170 for the scopes a run here uses unapproved (doctor, `specforge grants`).

## D3. Every effect has a record

- **The record.** Each performed effect yields an `EffectRecord`: the canonical request (`EffectRequest`: process,
  http or fs) and its digest, the `Outcome` (its class and its digest), `observed_at` and `ttl_s`.
- **The outcome class** is normalised across operating systems and displays as one string: `ok`, `status:404`,
  `exit:1`, `signal`, `deadline`, `capped`, `missing`, `denied`, `outside`, `not_found`, `cannot_start`,
  `unreachable:{dns|connect|tls|timeout|reset|proxy|refused_address}`, `redirect:{limit|downgrade|refused}`. Any TLS
  rejection is `unreachable:tls` on every OS. A request sent through a proxy (the client's, the system's or the
  environment's) that makes no connection is `unreachable:proxy`: the proxy refused the connection, asked for
  authentication or refused the `CONNECT`. A destination the proxy cannot reach is therefore `unreachable:proxy` over
  `https` (its `CONNECT` is refused) and the proxy's answer, a status, over `http`.
- **Where records live, and how a run reads them,** is the journal's ADR (the protocol 2.0.0 round); this ADR fixes
  only the record's shape.

## D4. An extension has two faces for effects: declared inputs and granted imports

A call gets what its kind is served as **declared inputs** (ADR 0337), or asks for an effect through a **granted
import**: the four ports of one WIT package, `specforge:host@0.1.0`, shipped in the SDK and read by the host through
the workspace.

- **Every instance links `http`, `fs`, `process` and `git`, and their `types`, whatever its grant.** What one call may
  do is decided per call, not by what was linked or bound at load: one extension runs a pass and a command.
- **A port session decides each request** (`specforge_wasm::PortSession`), made per call from its kind, what its
  caller lent (`PortCall`: the effects, the local ports, the roots, the grant) and its limits. Both runtimes use the
  same session, so the in-process one answers as the component one does.
- **A pure kind is answered `denied(call-kind)`** and nothing runs: only a command, an MCP tool or resource and a
  collector may call a port. A request the grant refuses is answered `denied(scope)`, and E090 is reported to the
  person for the gate, the declaration or the ceiling; one nobody approved is `denied(scope)` with no E090, since a
  stored approval is all it lacks. Nothing prompts mid-call: a caller settles the extension's approvals before the
  call, and MCP answers from stored approvals only.
- **What only the host may set never comes from a guest.** A WIT request has no field for the private-address opt-in
  or an attached secret, and the session clears both whatever a Rust value in process holds. No answer has a field
  for a secret (ADR 0288). **A program a guest runs starts from an empty environment** plus a fixed list a program needs
  to work (`PATH`, `HOME`, the locale, the temp directory, the Windows system variables) and the names its process
  capability declares (`env`). A name list of what to keep out could not hold: `BASH_ENV`, `GIT_SSH_COMMAND` and
  `CARGO_TARGET_*_RUNNER` choose what an approved command runs, and `DATABASE_URL` holds a secret by no name of it. A
  guest setting a name its capability does not declare is `denied(scope)` and E090, so the approval line and its digest
  cover every name, and another name asks again. The secret removal stays last: no variable a declared secret names, of
  any extension, is passed, even when a capability names it. A program the host itself runs keeps the parent's
  environment less the deny-list. `git` reads the project's own repository only: a guest
  names no place, its revisions and paths can be neither an option nor a climb, and a file the disk withholds is
  withheld at a commit too. **The host's own state is withheld whole:** no `fs` request of any op reaches a path with
  a `.specforge` component, at the project root or under a named root, and a walk never enters one, a glob naming it
  or not. The effects journal lives there and holds other extensions' answers, and a project read needs no approval.
- **An answer is held to a quarter of the guest's memory**, and says `truncated`, so a port's answer can't trap the
  guest. A listing that has no way to say so fails `capped`.
- **A port's time is not the guest's.** Epoch interruption counts guest time only (ADR 0037 D3); a request is held to
  the port's own deadline and to 600 s across all of one call's requests (the port budget), and a spent budget is
  `Failed{class: "deadline"}`. Fuel counts guest instructions only, so a work budget neither spends on a port nor
  bounds one.
- **An effectful call of a guest that imports a port runs on its own instance, outside the extension's lock.** A long
  port call does not stop the extension's passes, and two such calls run concurrently, each in its own memory. A guest
  that imports none (every builtin) keeps its shared instance, and is lent nothing.
- **A lent call runs in its run's mode (ADR 0337 D4).** A person who ran a command or `collect` asked for that run, so
  it is `online` unless `--effects` says otherwise; an agent's call over MCP is `cached` unless its `effects` argument
  says otherwise; a resource read, the hook, watch and the LSP stay `cached`. `Effects` holds what `cached` and `replay`
  need and no port, and fs and git are local reads every mode performs.
- **A lent record is its asker's.** It is keyed by the extension, the capability and the name of the secret attached
  (`Effects::serve_lent`): under `cached` or `replay`, an extension never reads another's answer, which may have been
  authenticated, and no guest reads a host-run check's.
- **Only a request that asks for nothing to happen answers again,** whoever asks it: a guest, a host-run check or the
  user. That is a `GET` or a `HEAD`, a name's addresses, a handshake, and a POST whose capability declares it a query
  (ADR 0338 D12: an http capability whose only call kind is `check_values`, whose hosts it lists and whose methods
  include POST; the grant carries it as a typed flag, `Granted::queries`, never read back from the approval line). Any
  other request asked for something to happen, and a record 24 hours old cannot say it did: outside `replay`, it is
  never answered from a fresh record. `cached` answers it `not_performed`, and `auto` performs it again when granted.
  `replay` answers from the record, since it performs nothing and the caller asked for the past. A process has no
  fresh record at all (ADR 0337 D3).
- **A replay answers what the live call answered.** A lent record's payload is one line saying what the guest was
  told (status, headers, final URL, how a program ended) and then the bytes, so a replay is the same answer. The one
  difference is by design: a response header that carries a secret is not kept, because the journal holds none. The
  digest is taken before the port budget clamps a request's time, so spending the budget doesn't change it.
- **A refused guest costs the host a bounded list.** One call keeps 32 denials, each with at most 256 bytes of the
  request, then a line saying how many more. It reports them on every exit, so a guest that traps can't hide one.
- **The LSP never runs a port on a worker.** It makes no effectful call: a port it reached would be `denied(call-kind)`.

## D5. The load seam reads imports first

The host lists a component's imports before it instantiates it (`Component::component_type().imports`), as ADR 0326
D1a/D1b shipped: `imports::admit` checks them against `HOST_PORTS`, empty until the guest-imports plan links the
ports. An unknown `specforge:host` interface or another protocol major is E088; an import outside `wasi:*` and
`specforge:host` is E028.

A guest imports only what it calls: `wit-component` encodes only the functions a core module imports, and the linker
drops an extern nothing calls, so an extension built against the four ports that calls none imports none and needs no
capability. A test holds every committed builtin to it, so a toolchain that keeps an unused import fails there first.
An extension that imports a port no capability of it backs is not loaded (E089, naming every such port): read in
`load_declaration`, after the declaration, since `admit` runs on names before there is one. A capability with no
import is legitimate.

## D6. A secret rides as a header the host attaches

- An `http` capability may name `secret_header {header, secret, scheme?}`: a secret the extension declares (ADR
  0288). The grant resolves it to the secret's environment variable and holds it with the hosts the capability lists;
  the granted Http port sets it on the request it permits, outside the request's wire form and digest. No guest names
  or sees a value.
- The Http adapter decides each hop again: the header (`<scheme> <value>`, or the bare value) is attached only to an
  `https` hop whose host the capability lists, its value read from the environment at send time and marked
  sensitive; a redirect elsewhere or off `https` carries nothing, and an unset variable sends nothing.
- A `secret_header` on a `from_values` capability or one whose schemes allow `http` is W021: a value written in a
  spec would otherwise choose where the token goes. Records, diagnostics and error messages name the header, never
  its value.

## Rejected

- **Granting standard WASI** (preopens, `socket_addr_check`, `wasi:http`). Preopens hand real directories to
  third-party code, address checks cannot express host names and rebinding defeats them, and the kernel would hold no
  typed request it could record.
- **One resolver per layer.** E016 lives in `pipeline` and cannot see `app`; that is why three copies existed. The
  kernel holds the resolver over a `Lookup` seam (canonical path, link target, directory names), which the registry's
  `Disk` and the real file system both answer.
- **Moving the registry's `Disk` into the kernel now.** `Disk` stays the session's recorded read seam; the `Fs` port is
  the effect port; `Contained` serves both.
- **Containing every path in the project.** A spec-rooted field could then reach any project file by `..`, and
  `<project>/` would mean nothing.
- **Permissions in `sandbox_policy`.** ADR 0037 removed them; capabilities are extension-wide declarations, like
  `settings`, and the handshake keeps identity and limits.
- **Approval by a digest of the scope.** A digest cannot tell a narrower scope from another: narrowing the ceiling
  would ask again.
- **Treating an unusable consent store as empty.** The next approval would write over every approval it held.
- **A per-extension ceiling.** ADR 0288's `gates` already switch an extension's family off.
- **Per-port cargo features on the SDK.** A feature an author forgets is E089 or a link error, and it buys nothing the
  linker doesn't already do. If a toolchain stops pruning, the builtins' test fails first and the features come then.
- **JSON bytes through one host function** (the bridge's shape). It would hide a field change from both load checks;
  typed WIT records give link-time checking and real types in other languages, at the cost of one conversion per side.
- **A second copy of the WIT in the host crate**, kept in step by a test. The host reads the SDK's file.
- **Binding the grant at load** (like `apply_settings`). The call kind is per call.
- **A fresh instance for every effectful call.** A builtin that imports no port would pay per-call instantiation for
  nothing.
- **Setting the deadline again after each import.** An import gets the host state, not the store; wasmtime's epoch
  callback is the documented hook, and it keeps the trap as it is.
- **Failing an answer past its cap.** A collector that reads a long log wants the head, and `truncated` says so.
- **A process runner kept in `common` as a fallback.** Two runners would again disagree on deadlines; the runner is an
  adapter and the composition root passes it (ADR 0079 D2, ADR 0125 D2).

## Consequences

- One runner bounds every spawn. A collector stopped at the deadline (600 s) or the output cap is reported under
  E045 with the reason.
- E016 no longer answers for a path outside its root: such a path is E094, and a project that reached outside a root
  turns red until it names `<project>/…` or a named root. No shim.
- Linux reports W174 where only a case variant exists, instead of E016; macOS and Windows report W174 instead of
  passing.
- The registry client sends through the `Http` port; reqwest moves to 0.13 and the platform verifier, so corporate CAs
  work.
- Every surface builds one `Ports` and passes it down; tests build one from the `testing` fakes.
- `~/.specforge/collector-consent.json` is no longer read: a collector's command is approved again, as its
  extension's `process` capability, and kept in `consent.json`. A `.wasm` file entry's approval is asked again after
  each rebuild (its digest changed).

## What would reopen it

- A guest that needs a socket or a protocol the four ports cannot express.
- A measured need for async (concurrent effects inside one call).
- A consent store that is not a file (a keychain), or approvals a team shares.

## Amendment (2026-11-06, machine roots)

D2.3's named roots belong to one project's file, and D2.4 approves each per project, so a directory shared by every
project cannot be "approved once": a repository with no `specforge.json` has no file to name it in, and a committed
home path names one machine. So D2.3 gains a **machine root**, a root the user names on this machine.

- **Named by being typed.** `specforge grants approve --root <name> --at <dir>`. Typing it is the approval; no project
  is compiled, so it runs from any directory. `<name>` is a word, not `spec`, `project` or `temp`. `<dir>` is read from
  the current directory, a leading `~/` (or `~` alone) as the home directory, `~user/` refused; it is made when missing,
  with its parents, then canonicalized.
- **What it may not be.** The home directory, a directory that holds it, a filesystem root, or a directory that is, holds
  or lies in the host's own state or the consent store's directory: a root there could write the store that approves it.
  Nor, judged after links and before anything is made, one that is or lies in a hidden directory of the home (`~/.x…`, and
  `~/Library` and `~/AppData`, which hold the same things on macOS and Windows): `--at ~/.config/gh` would have `files read`
  print a token, and no list of credential names keeps up with the tools a machine has. Nor a directory of the system:
  `/etc`, `/usr`, `/bin`, `/sbin`, `/var`, `/private`, `/System`, `/Library`, `/opt`, `/lib`, `/lib64`, `/boot`, `/dev`,
  `/proc`, `/sys`, `/run`; on Windows `Windows`, `Program Files`, `Program Files (x86)`, `ProgramData`. A home can lie in one
  (`/var/lib/ci`, a macOS temporary home under `/private`), so what is under the home is judged only as the home's. So `/tmp`
  is refused on macOS, where it lands in `/private`, and not on Linux.
- **Kept in the store.** D2.5's store holds it (store version 2) with its canonical target, replacing one of the same
  name. A version 1 store reads with no machine roots and is written back as 2, so an older specforge refuses to write
  over it (W186) and never drops one. `specforge grants revoke --root <name> --machine` drops it; revoking a project
  keeps it.
- **Reached by `files` and `git` only.** Every project's `specforge files` and `specforge git` reach it, `--in`, `worktree
  add` and `remove` and a local `clone` among them, under that project's ceiling: an `fs.roots` list that omits
  its name refuses it (E090), and one that names it keeps it. `run --in` and `http`'s body file are refused there, unless
  a root of the project also holds the path: the approval was for a place to keep repositories, not to run programs or
  send files from. `specforge run` typed from a directory in one is that directory's own affair. `specforge grants` and
  MCP's `specforge.doctor` show its name and target: a name is no content, and no verb reads through them. No extension's grant reaches it: a capability's root is a project's root, D2.3 and D2.4
  unchanged, and `reachable_roots` does not list it. It is a verb root, as `temp` is ([ADR
  0339](0339-a-verb-the-user-types-reaches-the-ports-under-the-ceiling.md) D2).
- **A project's own wins.** A root the project names with the same name, reachable there, keeps the name. A stored target
  that no longer lands where it was approved (it became a link) is not reached; a store that cannot be used adds none.
- **Judged again when read.** The store is a file, and being written does not make an entry good: every machine root is
  judged at load by the check `approve` uses, one function for the verbs and the listing, so `approved` is what a verb
  does. A forged entry (a target of `/`, the home, `.specforge`; a name of `spec`) reaches nothing, and `grants` and
  `doctor` say W186 for it; a verb stays silent, as it does for a store it cannot use, and refuses the path.
- **A store that is a link approves nothing,** in every mode, W186: nor does one reached through a `.specforge` that is a
  link. A symlinked dotfile store costs that convenience; its file could be a repository's. A home reached by a link is
  not judged, that is how many machines spell one.
- **The loose home stays.** `HOME` set to a repository with a committed `.specforge/consent.json` and no `specforge.json`
  is the user's store: no project surrounds it to judge it by, and whoever sets `HOME` already chooses what runs. A home
  that holds `specforge.json` is refused (D2.5).
- **Rejected.** `~/` in `specforge.json`'s `roots` with approvals keyed by target: every source repository a block runs
  in must name it, a loose root never can, the directory must exist before load (E109), and the home path is committed.
  A root an extension declares: a protocol bump and a re-vendor, and a non-GSD source repository still reaches nothing.
