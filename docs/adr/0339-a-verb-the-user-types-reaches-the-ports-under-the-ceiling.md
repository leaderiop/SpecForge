# A verb the user types reaches the ports under the ceiling

**Status:** accepted (2026-11-04, ports round, plan 08). Builds on
[ADR 0335](0335-the-host-owns-every-effect-through-one-effect-plane.md) D4, whose third face this is, and
[ADR 0337](0337-the-ports-protocol-is-2-0-0-inputs-are-one-list-and-effects-are-journaled.md) D3 and D4 (the journal and
the modes). **Amends** [ADR 0300](0300-a-compute-pass-at-the-baseline-reads-the-files-the-commit-holds.md) D5: under the
gix adapter a blob a partial clone lacks reads `unreadable` on every machine.

## Context

- GSD's shell blocks, people and agents reach files, programs, URLs and history through `find`, `mktemp`, `timeout`,
  `command -v`, `curl`, `gh` and `git`. Each is a program to install, behaves differently on each OS (macOS ships no
  `timeout`), and answers text a script parses with `sed`.
- The effect plane already has the four ports, their pure-Rust adapters, the effects ceiling, the journal and the modes.
  Extensions reach them through declared inputs and granted imports. Nothing let a person reach them.
- The host itself ran the git program for every history read, so with no git on `PATH` every read was W164 and
  `check --since` misreported (08-D2).

## D1. Four core verbs

`specforge files`, `specforge run`, `specforge http` and `specforge git` each perform one port's effects for whoever
types them. The CLI is thin (ADR 0029): each verb is one operation in `specforge_ops::verbs`, which a later surface
could reuse. There are no MCP tools for them: an agent on MCP has its host's own tools, and MCP approves nothing
(ADR 0335 D2).

A core command's name is never an extension's route: `specforge_common::structural::CORE_COMMANDS` lists them, and an
extension whose short name is one of them and declares commands or prompts is E114 (the CLI routes none of them; MCP
still serves its commands).

## D2. The user grant

A verb the user types is the user's own act. Its grant is `Grant::user(ceiling)`: every port, every request, approved,
with no call kind's gate, and only the project's effects ceiling narrowing it (hosts, schemes, methods, roots, ops, or a
whole port `off`). A request outside it is refused before any effect, with the ceiling's words (exit 1).

- **Roots.** A path argument is read from the current directory, as a shell user expects, then held to `Contained`:
  `project`, `spec`, the named roots of `specforge.json`, and the verb-only root `temp`. A path in no root is refused.
  A named root, or a spec root, that resolves outside the project is reachable only once this machine approved it
  (`specforge grants approve --root <name>`); until then it is refused like a path in no root.
- **The host's own state.** `.specforge/` stays withheld from every root. `temp` is its own root,
  `<project>/.specforge/tmp/` (a loose root's under the home directory, as its journal is), made owner-only on first
  use, so `files temp` and `files remove` work there and nowhere else in it. No guest's roots hold `temp`, and no
  project may name a root `temp` (E109).
- **A file with more than one name** is not read through the port ([ADR 0146](0146-a-file-with-more-than-one-name-is-not-read-through-a-bound.md)'s amendment): its other name may be
  withheld or outside every root.
- **Addresses.** The private-address rule binds what a repository names, not the URL the user types: a typed
  `http://localhost:11434/…` is the user's target, so only the ceiling applies (`Private::TypedOrigin`). A redirect is
  the server's choice: a hop to another origin is held to the public rule, so a typed public URL that redirects to
  `169.254.169.254` or `127.0.0.1` is refused, while a typed loopback URL may redirect within its own origin. Each
  redirect is asked of the grant again, and a redirect from `https` to `http` is never followed.
- **Proxies.** The adapter honours the environment's and the system's proxies (ADR 0335), and a caller limited to the
  verbs can set `HTTP_PROXY`; the proxy sees what an `http` request carries, and answers for its server. So its host
  passes the same grant and ceiling as the URL's (`Verbs::permit_proxy`, asked by the adapter before each hop through
  `Redirects::through_proxy`): a project whose ceiling lists hosts must list the proxy's, or the request is refused
  (E090) with that remedy and nothing is sent. Taking no proxy from the environment was the other choice; it would
  cut off every machine whose only way out is a proxy, which ADR 0335 supports.
- **Secrets.** `http --secret <extension>:<name>` names a secret an extension declares (ADR 0288). The host reads its
  variable and attaches it as `Authorization: Bearer …`, on `https` and to the typed URL's host only, never on a
  redirect elsewhere. The value is never printed, never journaled, and outside the request's digest.
- **Environment.** `run` gives the program the user's whole environment and the terminal's stdin: the secret deny-list
  protects against argv a repository declares, and a typed argv is the user's.

## D3. Journal and modes

`http` and `run --format json` perform through the effects journal in the mode `--effects` names; the default is
`online`, and `auto` is `online`, since the user grant needs no approval.

- A record is keyed by who asked, the user, so a verb is never answered an extension's record, nor an extension the
  user's.
- `cached` answers a `GET` from a fresh record, else performs. A request that asks for something to happen (any method
  but `GET`, any program) is never answered from a fresh record: a day-old answer would say it happened.
- `replay` answers only from the journal, expired records included, and a miss refuses (exit 1). A replayed answer
  equals the live one, except the secret-carrying headers, which no record holds.
- `run` without `--format json` passes its program's output through. It is journaled for audit, as ADR 0337 D3 keeps
  a process run: its argv's digest and how it ended, with no output, so no record answers it again and it refuses
  `cached` and `replay` as a usage error (exit 2).
- A typed command may carry a token, so no record of `run` holds its argv in clear: the record shows it as the
  SHA-256 and length of its NUL-joined words, and a captured run's kept answer holds no argv; a replay puts back the
  argv it was asked, which is the record's by its digest.
- `files` and `git` take `--effects` as every verb does, and perform in every mode: their effects are local reads and
  writes, which ADR 0337 D3 never journals and D4 performs in `replay` too. So a `files` write keeps no record, and
  `replay` with an empty journal performs a read rather than refuse it: ADR 0337 decides both. The answer's `effect`
  says the read or write was performed (no digest, `from_journal: false`).
- A loose root (no `specforge.json`) journals under the user's home, as ADR 0337 puts it.

## D4. The answer

- **JSON first.** `files`, `http` and `git` print one JSON document by default; `--pick` prints the values at a path
  (ADR 0325 D6), and with `--fields` one row per item (D7; not on `http`); `--format human` is a short listing for people and refuses `--pick` (exit 2). A refusal is the CLI's
  JSON error document (ADR 0029). Insta snapshots pin each answer's shape.
- **Every answer says its effect.** A JSON answer ends with `effect: {digest, observed_at, from_journal}`: the
  request's record digest in the effects journal, when the answer was observed (its record's time when the journal
  answered) and whether it did. `files`, `git` and `run --which` are local, so their `digest` is null, `from_journal`
  false and `observed_at` now.
- Untrusted text a human listing prints (a file name, a commit subject, a response) passes `remedy::printable`. JSON
  escapes control characters itself. A string `--pick` reaches prints exact into a pipe or a file, which a script
  reads, and through `remedy::printable_lines` (newlines and tabs kept) when stdout is a terminal, so a response body or
  a commit subject sends no escape sequence to it.
- Paths print with `/`, relative to the current directory when under it, else absolute.
- **`run` passes through.** Its program's stdin, stdout and stderr are the terminal's and its exit is the program's.
  The program leads its own process group (so a deadline ends its whole tree), and on a terminal that group is made
  the terminal's foreground, so a program that reads the terminal itself gets its input and Ctrl-C reaches it. With
  no `--deadline` a run is held to 24 h, the most; `--help` and the captured answer's `deadline_ms` say so.
  A deadline is **124**, a program not found **127** and one that cannot start **126**, the POSIX shell's numbers, so
  blocks that tested GNU `timeout`'s 124 keep working on every OS. `--format json` captures
  `{argv, exit, outcome, stdout, stderr, duration_ms, deadline_ms, truncated}` instead, with a null stdin, and exits 0 once it
  answers: the program's exit is the answer's `exit`. A capture holds 64 MiB of each stream (past it the program is
  stopped, `output_capped`) and the answer keeps 1 MiB of each (`truncated`). `--pick` implies `--format json`, so a
  picked run is a captured one, and `--help` says so. `run --in <dir>` runs it in a
  directory held to the roots as a typed path is, with `PWD` naming it, so its record names the directory too. `run --which` answers
  where the runner's resolver (PATH's absolute entries, and PATHEXT on Windows) finds each program, and runs nothing.
- `http` answers `{method, url, ok, status, outcome, final_url, headers, content_type, bytes, body, json, truncated}`:
  `outcome` is the class the journal writes (`ok`, `status:404`, `capped`), `bytes` how many body bytes came. It exits
  0 when any HTTP answer arrived (a 404 is `ok: false`), 1 when unreachable or refused. `--no-redirects` follows none:
  the 3xx is the answer (`outcome: redirect:limit`, its `location` kept). ADR 0337 D3 journals no redirect class, so
  `replay` never answers one.

## D5. History through gix

The `Git` port's adapter reads through gix: the git program is never run by the host, so history reads work with no
git installed. `GitCli` is deleted, with no shim.

- A repository is opened per call, isolated from `GIT_DIR`, `GIT_WORK_TREE` and the other variables that would point
  the host at another repository; locating one refuses where either names another (ADR 0352).
- No lazy fetch. A blob a partial clone lacks reads `unreadable` on every machine, so ADR 0300 D5's `GIT_NO_LAZY_FETCH`
  and its git 2.44 clause no longer apply.
- No program a repository's config names runs on a read. The adapter drops every filter driver (`filter.<x>.clean`,
  `smudge`, `process`) and diff driver (`diff.<x>.textconv`, `command`) from the config it opens, so neither a
  committed or cloned config nor a global LFS install runs through `sh` on `status`, a worktree diff or a hook's facts.
  gix has no fsmonitor, and no network here, so `core.fsmonitor`, `core.sshCommand` and credential helpers run nothing.
  A read records nothing either, so `core.safecrlf` fails no status, as in git (2026-12-25); a write still keeps it.
  The cost: a file whose clean filter changes its bytes (an LFS file, a custom filter) reads as modified once its stat
  changes, where git, running the filter, sees it clean.
- A hook's status is given up after 1.5 s (ADR 0320): its facts carry no status rather than keep the host waiting.
- `status` keeps R1's meaning (ADR 0327 D3): dirty is a tracked change, a conflict or an untracked file, never an
  ignored one. The adapter fills the typed `GitStatus` and renders no porcelain text.
- The verbs' extra answers (log, diff, refs, worktrees, remotes, config) live beside the port, not in the protocol: no
  guest calls them.
- Writes use gix where the spike below shows it covers them, and vendored libgit2 (`git2`) for the rest: C at build
  time, nothing to install (S-D1, S-D2). `git commit` runs the repository's `pre-commit`, `prepare-commit-msg`,
  `commit-msg` and `post-commit` hooks through the Process port, as git runs them (what each is handed, and what is
  taken of its work: the 2026-12-25 amendment). It refuses when a hook exists that cannot run, or when the configuration
  asks to sign.

### The S2 spike

What gix 0.84.0 answers for each operation the blocks run, measured by the spike's tests
(`crates/adapters/git/tests/history/spike.rs`, one test per row; an ignored test names the gap). Under U1 (a), a row
marked git2 goes to vendored libgit2.

| Operation | Adapter | What gix has |
|---|---|---|
| locate (`rev-parse --show-toplevel`, `--git-dir`, `--git-common-dir`) | gix | `discover`, `workdir`, `git_dir`, `common_dir`, `is_shallow` |
| rev-parse forms (`HEAD~1`, `HEAD^`, a short sha, `<rev>:<path>`, a branch) | gix | `rev_parse_single` |
| status, dirty | gix | `status` (tree→index and index→worktree), `is_dirty` |
| log, `rev-list --count`, trailers | gix | `ancestors`, `message_raw` |
| diff tree to tree, with patch text | gix | `diff_tree_to_tree`, imara-diff's unified diff |
| diff base to worktree or index | gix | `status` with another head tree |
| merge-base | gix | `merge_base` |
| show `<rev>:<path>` | gix | `rev_parse_single`, the blob's bytes |
| branches, upstream, ahead and behind | gix | `local_branches`, `remote_branches`, `remote_tracking_ref_name` |
| worktree list | gix | `worktrees`, a linked worktree opened |
| remotes | gix | `remote_names`, `find_remote`, its URL's host and path |
| config | gix | `config_snapshot` |
| index add and remove | git2 | the index file's entries, written; no worktree-to-index pipeline (ignore rules under a directory, filters), so `git add <dir>` is libgit2's |
| commit with identity | gix | `commit` (identity from config), its branch's loose ref; the index's tree is written by libgit2 |
| signing detected | gix | `commit.gpgsign` read; gix signs nothing, so the verb refuses |
| hooks invoked | host | gix runs none: the host runs them through the Process port |
| branch create and delete | gix | `reference`, `delete` |
| tag (annotated) | gix | `tag` |
| switch | git2 | gix moves `HEAD` but checks out only into an empty directory |
| worktree add and remove | git2 | gix lists and opens worktrees, and creates none |
| merge, fast-forward | gix | a ref move after `merge_base`; the files are libgit2's safe checkout |
| merge, three-way and conflicts | git2 | gix's `merge_commits` gives the tree and the conflicts, and writes no index or file |
| reset `--soft` | gix | a ref move |
| reset `--mixed` | git2 | gix writes the index from the tree with no stat data, so every file reads changed until hashed; libgit2 keeps it |
| reset `--hard`, restore | git2 | no checkout over an existing worktree |
| stash | git2 | gix reads and writes no `refs/stash` |
| cherry-pick, revert | git2 | gix's `merge_trees` gives the tree, and writes no index or file |

## D6. Out of scope

- Network git (push, fetch, clone, pull): gix has no push, libgit2's https needs OpenSSL on Linux, and credentials
  would need the Http port's secret model. Those rows stay with the agent's own git.
- `@git/core` (O9): GSD's commits stay entities its collector writes (ADR 0289 D4).

## Consequences

- A block runs on any OS with only `specforge` installed, for the files, programs, URLs and history reads it needs.
- Every core command added later is one more name an extension cannot take (E114); the CLI's tests keep the list
  equal to the clap tree.
- The verbs widen what a project's `effects` ceiling governs: a ceiling that switches a port off refuses the verb too.

## Amendment (2026-11-05, git verbs for GSD's blocks)

`specforge git` grows the verbs and flags GSD's shell blocks used the git program for, so 119 of the 142 git rows of
GSD's ledger now call only specforge (107 once the review below put 12 back). The same rules hold: gix first, vendored libgit2 where gix writes nothing, every
path held to the roots, a write refused unless gix trusts the git dir, hooks run only as git runs them.

- **Every verb.** `--in <dir>` runs it as `git -C <dir>` does, held to the roots like a typed path.
- **Reads.** `repo` names the prefix and the superproject; `remotes` names each remote's default branch (its
  `refs/remotes/<r>/HEAD`); `status` names its tracked paths beside the untracked ones; `submodules` lists what
  `.gitmodules` declares; `rev --sorted` orders commits by commit date and `--stdin` reads more revisions; `log` takes
  `--grep`, `--since`/`--after`, `--until`/`--before`, `--no-merges`, `-S`, `--reverse`; `diff` takes `--merge-base`,
  `--stat` and `--shortstat`, and its answer totals `added` and `removed`.
- **Writes.** `add` (`-A`, `--except`), `rm` (`-r`, `--cached`, `-f`, `--ignore-unmatch`), `restore` (`-S`/`--staged`
  with `-W`/`--worktree`, `--ours`, `--theirs`), `cherry-pick`/`revert` `-n`, `--quit`, `--abort`, `commit -C <rev>`
  and `commit -- <path>…`, `merge --squash` and `--no-commit`, `hook run <name> [--ignore-missing] -- <arg>…`,
  `worktree lock [--reason]` and `unlock`, and `init [<dir>]`.
- **Where they differ from git.**
  - `--in` stands for `-C`, and `submodules` is its own verb rather than `submodule status`.
  - `--grep` takes a Rust regex; there is no `-E` and no basic regex.
  - `diff --stat` prints numstat lines and git's summary line, not histograms; gix writes an added file's hunk header
    as `@@ -1,0 +1,n @@` where git writes `-0,0`.
  - `add --except <path>` stands for the negative pathspec `:!<path>`.
  - `--abort` refuses a sequencer the git program started (a `sequencer/` directory); `--quit` forgets the pick
    and removes the sequencer. `--abort` also refuses, as `reset --merge` does, a path with unstaged changes.
  - `rm` has no `-q`: its human listing is the only output.
  - `rm` and `restore` take a pathspec with magic (`:(glob)**/*.spec`), matched by gix, only from the
    repository's top: git reads one from the current directory.
  - `commit -- <path>` records an untracked path too, and is refused during a merge.
  - `merge --squash` writes `SQUASH_MSG` without git's `Date:` line.
  - `init` names its branch `main` whatever a system or global `init.defaultBranch` says, and never re-initialises:
    on an existing repository it answers `created: false`.
  - `log -S` past its `--max` stops at the first further commit it keeps: `count` is `null`, `truncated` true.
  - `worktree remove`, like `worktree add`, is held to the roots.
- **What stays.** Push, fetch, `ls-remote` and `remote show` reach a remote (D6). The ledger's `D git` heading says so
  for its rows. (Reworded by an amendment below: the workspace workflows and the worktree pin moved to the verbs.)

## Amendment (2026-11-05, files search on ripgrep's crates)

`specforge files search` grows grep's shapes on ripgrep's own library crates, so GSD's agents and gates search through
specforge instead of the grep program. The rules of D1-D4 hold: every byte is read through the `Fs` port, each typed
path is held to the roots, the host's own state stays withheld.

- **The engine.** A file the port read is searched by `grep-searcher` (`Searcher::search_slice`, never `search_path`,
  which would open files past the port) with a `grep-regex` matcher: Rust regex syntax, `-i`, `-F` (literal),
  `-U` (multiline; without it the line terminator is `\n` and a pattern that needs one is refused by the library),
  CRLF lines read without their `\r`, and under `-U` a CRLF line is searched as it is, so `.*\n` crosses its `\r`. A
  file is binary by git's rule: a walked one is skipped and is not `unread`, as `grep -I` skips it or every repository
  with a PNG would fail a gate; a typed one is `unread`, because it was named and not judged. Versions are exact
  (`grep-searcher =0.1.17`, `grep-regex =0.1.14`, `grep-matcher =0.1.9`), named in `crates/app/ops/Cargo.toml`.
- **Globs** are the `ignore` crate's overrides, judged in the walk's `filter_entry`: gitignore semantics, so a glob
  with a `/` matches the path below the listed directory and one without a name at any depth, and `!glob` leaves out a
  file or a whole directory, on `files list` as on `files search`. An empty glob and a bare `!`, which a shell's unset
  variable writes, are refused.
- **Flags.** `-F`, `-v`, `-U`, `-A/-B/-C <N>`, `--and-not <re>` (repeatable: a reported line, or multiline match, it
  matches is left out; context is kept), `-l` (the files that match), `--counts` (each file's count of matching lines,
  every file typed by name listed even at 0), `-q` and `--none` (verdicts by exit), `--hidden`, `--no-ignore`, and `-`
  for standard input. `-l`, `--counts`, `-q` and `--none` exclude each other and the context flags; `-q` and `--none`
  print nothing, so they take no shape of an answer: no `--pick` and its shapes, no `--format`, no `--max`.
- **The answer.** `{matches: [{path, line, end_line?, column, text, before?, after?}], files?, counts?, count,
  truncated, missing, unread, effect}`: `count` is the length of the list the mode answers, `end_line` only under `-U`,
  `before`/`after` only with context (a line between two close matches is the earlier match's `after`), `missing`
  and `unread` always. `unread` is `[{path, why}]`, `why` one of `denied`, `ceiling`, `too_large`, `past_budget`,
  `binary`, `not_a_file`, `walk_bound`, `unreadable`, and `truncated` is true on any partial read. A file is judged
  whole up to 64 MiB, typed or walked, or it is `unread`; a hard link or a withheld name a walk meets is `denied` and
  the walk goes on. A typed path that does not exist is listed in `missing` and the search goes on; a path outside every root,
  the host's state or a ceiling refusal still refuses the whole search (exit 1).
- **Exits.** A JSON answer exits 0. `-q` exits 0 on a match, else 2 when a typed path is missing or anything is
  `unread`, else 1; `--none` exits 1 on a match, else 2 on the same, else 0; a refusal under either exits 2 with
  `error[CODE]` on stderr and nothing on stdout. So a negative gate cannot pass on a file it could not read, as
  `! grep -q` does, and a shell keeps the third answer only if it reads the code: `-q … && echo yes` flattens 2 into
  no, so GSD's blocks `case` on `$?` with a "could not read" arm.
- **Standard input** is read only when `-` is typed, once, at most 64 MiB; past that, a read error or binary bytes make
  `<stdin>` `unread` and `truncated` true, as a file's would; its path is `<stdin>`. A search never waits on an open stdin it was not told to read.
- **Three small answers.** `files read <file>` answers `{path, text, bytes, lines, truncated}` through one capped read
  (1 MiB), the text as UTF-8 with invalid sequences replaced; a directory is `invalid_input`, a missing file
  `file_not_found`. `--format human` prints the file's bytes exactly, as `cat` would, or refuses
  (`precondition_failed`, exit 1, nothing printed) a file larger than one read, one that is not UTF-8, and one holding
  a character a terminal acts on: never a cut or altered copy with exit 0. `files list --lines` adds each file's `lines` and their total. `files temp --name <n>` answers
  `<temp root>/<n>`, the same path every call: made (a file, or with `--dir` a directory, owner-only) when missing,
  kept when it exists with that kind, refused when it exists with the other kind or is a link. `lines` counts the
  `\n` bytes, plus one for a last line with no newline (which `wc -l` does not count).
- **Proximity.** "a Y line within N lines after an X line" (`grep -A N X | grep Y`) is one multiline regex,
  `-U 'Y.*X|X(.*\n){0,N}?.*Y'`: the first branch is Y before X on X's own line, which the `grep` pair also found; the
  second is lazy, so it ends at the nearest Y, and `.` never crosses a line. `[ \t]` keeps a part on its line where `\s`
  would match `\n`.
- **Where it differs from ripgrep.** Per-file counts are `--counts`, not `-c` (`--count` is `--pick`'s shape, ADR
  0325 D8); `--and-not` and `--none` are not ripgrep's; there is no implicit standard input, no `-e`, no PCRE2; a
  missing path is listed, not an error; a glob never whitelists: it judges what the walk reached, so `--glob '.env'`
  does not bring back a hidden or ignored name, where ripgrep's overrides would.
- **A walk's reach.** A typed directory is walked as `files list` walks it: hidden names and what `.gitignore` names
  are left out unless `--hidden` and `--no-ignore` ask for them, as in ripgrep and unlike `grep -r`, which read them.
  A typed directory `.gitignore` names is still walked. So a `--none` over a directory judges only what it reached,
  and a gate that means every file says so. Under `--hidden`, a withheld name it meets (`.env`) is `unread`, so that
  `--none` exits 2 until a `--glob '!.env'` leaves it out. GSD's two gates that need more ask for it: the verifier's
  phase-declared probes (`--no-ignore`, a phase's files can be gitignored) and the circular-test scan (`--hidden`).
- **Rejected.** A context-plus-second-pattern flag (hand-written, where the library's `-U` says the same) and PCRE2
  lookaround (`grep-pcre2`, C code) for proximity; for line exclusion, leaving agents to filter the JSON by judgement
  (exact counts lost) and PCRE2's `^(?!.*Q).*P`. `--and-not` is a second `grep-regex` matcher the sink asks.

## Amendment (2026-11-06, roots and git)

- **D2's roots** gain the machine roots ([ADR 0335](0335-the-host-owns-every-effect-through-one-effect-plane.md)'s S1
  amendment): `project`, `spec`, the named roots of `specforge.json`, `temp`, and each root this machine named with
  `specforge grants approve --root <name> --at <dir>`. A path in none of them is still refused.
- **`clone <source> <dir>`.** A local clone through vendored libgit2: gix's file transport spawns the `git` program, and
  libgit2 clones a path in process. One more row in the S2 table: `clone (local) | git2`. A source with `://` or git's
  `host:path` form is network (D6), refused before anything is held. The source is held for a read and `<dir>` for a
  write, absent or empty, as `worktree add` holds it. It answers `{top, branch, sha}`. `origin` names the source, as git's
  local clone does. It runs no hook and no filter driver, and it goes through libgit2's transport (`--no-local`), so a link planted under
  the source's `objects/` is not followed and no object gets a second name.
- **`diff`'s files** carry `spec`, `spec_only` and `spec_removed`. One predicate over a repository-relative path: a
  **spec file** is a file under the project's spec root (with the spec root at the project root, a `.spec` file under
  it), or the harness ledger at the project root. A spec root outside the repository makes nothing a spec file. `spec`
  is whether a file's `path` is one, a deletion's own path included; `spec_only` whether its `path` and its `old_path`,
  when it has one, both are; `spec_removed` whether a spec file the base has is gone from the head (a deleted one, or a
  rename whose `old_path` is one). Three flags rather than a chained selector: each answers one question in one `--pick`,
  and says what it means to any reader of the JSON.
- **`status --except <path>`** leaves out an entry at or under the path, as git's `:!<path>` does, from `entries`,
  `tracked` and `untracked`, and `clean` is computed on what is left. Repeatable; the name `add --except` already has.
  It agrees with git on what it judges: files, so an untracked directory is listed by file once a filter is given, and
  a rename's two sides, so the side left stands alone (`D src/b` after a rename into an excepted `spec`). Like git's, the
  path is read from the current directory, though the answer's paths are from the repository's top.
- **`repos <dir>`** answers the directory's direct children that have a `.git` entry, sorted, each `{name, path, clean,
  linked, unreadable}`: `files list` never lists a `.git`, so a prompt would otherwise loop a glob and call a verb per
  child. The directory is held like any path, and a child is read as a verb there would be: a broken `.git`, a redirect
  or a link out of every root reads `unreadable=true` and `clean=false`, so nothing is taken for clean that was not read.
- **`--except-spec`** on `status` and `add` leaves out what `SpecPaths` calls a spec file, whichever directory the verb
  is typed in and however the spec root is configured: `spec` written in a prompt would read `sub/spec` in a
  subdirectory, the wrong directory in a nested project, and everything with the spec root at the project root.
- **Finding a repository.** A `.git` entry on the way up that is no repository stops the search (`Unavailable`), where
  gix goes on upwards: a broken repository must never answer as the one around it. git also stops at a `.git` file it
  cannot use, and goes past an empty `.git/` directory. Here both stop it, and the second is a difference from git held
  on purpose: an empty `.git/` is a repository gone wrong, and a verb answering `clean` for the one around it would hide
  that.
- **A `.git` is judged, not followed.** `fake/.git` = `gitdir: <outside repo>` let `git --in fake show` read that
  repository and `tag` write it: holding the typed path says nothing of where its `.git` leads. So every verb asks
  `Git::leads_to`: a `.git` file or link, a `commondir`, a `core.worktree` and each object alternate (followed to git's
  depth of 5) are honoured only when they lie in a root. A real linked worktree is honoured wherever its repository lies,
  since its git directory is an admin directory of the common one whose `gitdir` file names this `.git` back; a real
  submodule likewise, its `core.worktree` naming this top back. A plant can write neither outside what it reaches. A project
  nested in a repository still finds it upward: a walk redirects nothing, so that repository need not be in a root. An
  alternate outside every root refuses, whichever way the repository was found. `clone` opens its source exactly, with
  no upward search, so a nested project cannot copy the repository around it. **The cost:** `git init --separate-git-dir`
  and `git clone --reference` outside every root are refused until a machine root holds them. **Not judged:** a guest's git
  port and the host's own reads (the hook's facts, a registry checkout), which read only the project's repository. A
  guest's diff against the worktree reads the disk, so its files' text is held to the guest's fs grant instead
  ([ADR 0352](0352-gsd-git-reads-the-host-git-port-and-commits-name-their-items.md)).
- **No verb writes into a `.git`.** `files copy hk .git/hooks/pre-commit`, then any commit, was code execution for a caller
  limited to the verbs, as was `git clone hk .git/hooks`. Every write a verb holds refuses a path with a `.git` component
  in any case, links resolved (`Verbs::located`), and a copy or move of a source named `.git` is refused too, since it
  keeps its name in a directory. A directory that holds a repository is still removed or copied whole: that writes no
  repository a verb could not already run. The git verbs' own writes are the port's and do not pass here.
- **`worktree add`** makes the path's parents, and a second worktree of one directory name takes its own record
  (`name1`), as git does; libgit2 does neither. A new branch needs no identity on the machine: its reflog line takes a
  fallback name, as git's does, where a commit still refuses.
- **What stays.** Only push, fetch, `ls-remote` and `remote show` (D6): new-workspace, remove-workspace and
  worktree-path-safety's pin now call only specforge. Each side of the pin is one reader's spelling (links resolved), so
  aliases such as `/var` and `/private/var` compare equal.

## Amendment (2026-12-24, what a verb takes before it changes anything)

A verb that found a lock half-way had already moved files, a ref or the index, and two commits made at once could take
each other's message. So a verb that writes takes what it needs before its first change and holds it to the end, as git
does, and one that cannot take it refuses with nothing moved.

- **The index.** `index.lock` is made, not looked for: where another git holds it, or the git directory cannot be
  written, nothing has moved. The verb works on a copy beside it (`index.lock.d/index`), which becomes the lock and then
  the index, each in one rename. A verb that is refused, `commit` with its `-a` or paths too, leaves the index as it was.
- **`HEAD` and its branch.** What moves them holds `HEAD.lock` and the branch's own from before the first file is
  written: `commit`, `merge`, `reset`, `cherry-pick`, `revert`, their `--abort`, `stash push`, and `switch` (`HEAD` alone).
  `stash push` asks for `refs/stash.lock` too.
- **`packed-refs`.** A branch, a tag and `switch -c` are made while another git holds `packed-refs.lock`, as in git:
  libgit2 makes them, since gix 0.84 takes that lock to make any ref. Deleting a branch needs it.
- **What git needs no lock for** takes none: `switch -c <branch>` where `HEAD` is, a soft reset, a tag.
- **A refusal for a lock names the lock's path**, and says what to do when no git runs any more.
- **A commit's message is its own.** The hooks are handed `specforge-commit-<pid>-<n>/COMMIT_EDITMSG` in the git
  directory, and what they left of it is what is recorded, or what they left of the repository's own `COMMIT_EDITMSG`
  where they edited only that one and no other commit wrote it (the 2026-12-25 amendment). A plain `commit` gives the index up while its hooks run, so a hook may
  stage, and takes it again before it records; one that stages keeps it, and its hooks are told the copy by
  `GIT_INDEX_FILE`, as in git.
- **Stopped half-way.** SIGINT, SIGTERM, SIGHUP and SIGQUIT take the locks, the copy and the message away, as git's own
  handler does. A verb that has begun to change something ends that first (a commit and its index, a merge's files and its
  ref); a second signal ends it at once. After SIGKILL the locks stay, as git's do, and the refusal names them; a half-written
  object stays under a name `git gc` clears.
- **Staging reads the files it is asked for.** libgit2's `add_all` compares the whole worktree and maps each changed file
  into memory, so a file somebody was saving meanwhile refused the staging, or ended the process with the lock held.
  `add` and `commit` stage file by file, as git does; and a path is a path, not a pattern, so `a[1].txt` no longer takes
  `a1.txt` with it. An entry whose file cannot be compared when the index is written is taken for changed, as in git.
- **A branch checked out in another worktree** is not switched to, as in git: a commit in one would move the other's.

## Amendment (2026-12-24, the one door to a worktree's files)

libgit2's checkout, stash and reset compare the files by themselves: handed a tree, a pattern or "everything", they
delete a repository inside the worktree with its commits, a file taken out of the index, an edit under `skip-worktree`.
So every write to a worktree's files goes through one door of the adapter (`files`), which works out, path by path and
before the first change, what is written, deleted and left, by git's own rules (`unpack-trees`); libgit2 writes each file
in the git directory first, from an index of those files alone, and never in the worktree. A test refuses a call of its
checkout, stash, merge, pick or reset anywhere else, and a write of `std::fs` to the worktree outside the door. The
measure is git 2.54, verb by verb.

- **Left alone whatever a verb asks:** a repository inside the worktree and a submodule, its folder, its `.git` and its
  files, when an entry for it goes; a file the index does not hold; an entry under `skip-worktree`, the file and the
  flag, in a stash too; what lies outside a sparse checkout. git's `restore --source` writes over the last two, and its
  `rm` deletes a submodule: here the first leaves them, and the second takes only the entry out, with `--cached`.
  A folder is such a repository, as in git, where the index holds a commit at it, or holds no file under it and its `.git`
  opens as a repository: a typed path, a listing and a stash ask the one question.
- **Refused, nothing moved,** where git refuses and in three places it does not: a file that would go where a repository
  of its own is, a file or an encoding its attributes send through a program (`filter.<x>.smudge`, `process`,
  `working-tree-encoding`), and a `stash push` that would delete an untracked file it was not asked to set aside.
- **After `reset --hard` the index is its target's tree**, whatever was staged, taken out, announced or in conflict.
- **A stash is made here:** libgit2's takes a file left out of the worktree for deleted. Its commits are git's, so
  either reads the other's.
- **A file is written by its attributes whatever its name:** libgit2 writes a worktree and a clone by name order, so
  `+page.txt` was written before the `.gitattributes` that says how; the attributes are written first here, and those a
  stash takes off are not read.
- **A name is never a pattern, and never another name.** libgit2 is given none: it read `a\b`, `x*` and a name that
  begins another as patterns, wrote nothing for them, and the verb then recorded deletions nobody made. What is typed is
  what the disk and the index spell so, composed on macOS (`core.precomposeUnicode`) as git composes its arguments.
- **An entry in another case** is this file only when the file is as the index has it. An index that holds two names of
  one file on this disk keeps both. As in git, staging changes neither while the file is as one of them has it, and else
  the last alone; `restore` leaves the last on the disk. Two conflicts that are one file here are refused: the disk has
  room for one side's text. A name typed keeps its case, whatever the disk calls the file.
- **Known before the first change:** a path no worktree takes (`.git`, `..`, an absolute one), a link named `.gitmodules`,
  a text the repository lacks, a name this disk refuses. A file is on the disk after the last write or the verb fails,
  before the index is written and before a stash is dropped.
- **A failure in the middle puts every file back**, where git leaves the worktree half done; what cannot be put back is
  kept in `.git/specforge-kept-<n>` and named.
- **A file where the other side has a folder** is a conflict to resolve, under git's names (`a~HEAD`) and stages, with
  git's three ways out; so are two types, and two modes of one added text. `restore --ours` and `--theirs` take a side
  that deleted the file as a deletion. A file the other side renamed is merged where it went, and nothing stands at its
  old name.
- **A new file takes the umask's mode**, 0664 under 002.
- **`restore --staged` before the first commit** is refused, as in git: there is no commit to restore from.
- **Staging passes over what is left out,** and refuses a path that names nothing else. A linked worktree is as sparse
  as the checkout it is made from.
- **A split index** (`core.splitIndex`) is refused by every verb that writes: libgit2 does not read one.

## Amendment (2026-12-25, what a hook is handed, and what is taken of its work)

Measured beside git 2.54: 40 hooks by 11 forms of a commit, a merge that commits, a cherry-pick and a revert.

- **The message.** A hook that edits git's own `COMMIT_EDITMSG` and not the file it was handed is taken at its word, and
  the next hook reads the edit in both. The text of that file is never read once another commit of specforge wrote it, or
  once `HEAD` moved.
- **The index by git's name for it.** `GIT_INDEX_FILE` is `.git/index` for a commit of the index as it stands, relative
  as git's is, so a hook that works in another repository works on that one's; and the absolute path of the commit's own
  index where it stages something itself or is of some paths alone. A hook that breaks that index from another repository
  is refused, where git records the breakage.
- **What is recorded is settled once `pre-commit` has run**, and whether there is anything to record before it: a commit
  of nothing is refused whatever its hook stages, and what a message hook stages is for the next commit. A commit whose
  `HEAD` or `MERGE_HEAD` moved under its hooks is refused.
- **A merge that commits** runs `pre-merge-commit`, `prepare-commit-msg` and `commit-msg` over `MERGE_MSG`, and
  `post-merge` after it, as after a fast-forward and a squash; **a cherry-pick and a revert** run `prepare-commit-msg` and
  `post-commit`. One of these hooks that refuses leaves the operation applied and staged, for `specforge git commit` to
  record or `specforge git reset --hard HEAD` to drop.
- **`--no-verify`** skips `pre-commit` and `commit-msg`, and nothing else.
- **A commit in another encoding than UTF-8.** Its text is written again in UTF-8 by a cherry-pick, a revert and `commit
  -C`. The `encoding` header only claims an encoding: as git, the commit is in it when the whole commit is a text of it,
  and else, where the whole of it is UTF-8, it is UTF-8, whatever the header says. Its author and its message are read in
  the one encoding so found. Bytes that are no text of it are refused there, before the first change: git takes them for
  Latin-1, which is a guess about somebody's name. An encoding that writes its letters in ASCII bytes (ISO-2022, HZ) looks
  like UTF-8 whatever it says: ISO-2022-JP is read, and a text with such a letter in one that cannot be read here is
  refused too, while the same header over plain ASCII is taken. `-n` applies such a commit without its text. What only a person reads
  (a log, a stash's label, the draft of a squash or of `-n`) has such a byte as `\xE9`. A name of the configuration and
  a message git left are UTF-8, or in `i18n.commitEncoding`; every commit made here is in UTF-8.
- **A commit that concludes a cherry-pick** keeps its author; one that concludes it with nothing is refused.
- **`ORIG_HEAD`** is where `HEAD` was before a merge or a reset, for a `post-merge` hook to compare with. A stash and an
  abort end with a reset, so they leave it too, and a new worktree has its own.
- **The reflog.** Each verb leaves the lines git leaves, in git's words and with the start as the person named it, for
  `git switch -` and `HEAD@{n}` read them: one for a reset to where `HEAD` is, and one alone for `switch -c`. A merge's
  says who made it, where git's names its strategy.
- **A checkout's hook.** `switch`, `restore` and `worktree add` run `post-checkout` as git does, in the new worktree for the
  last: the files are checked out, and the verb fails where the hook does. `reference-transaction` and
  `post-index-change`, which watch git's own files and not a person's verb, run for git alone. Where the project lets no
  program run, a verb whose hook runs after its work is refused before it.
- **`core.hooksPath` set to nothing** turns every hook off, as in git.
- **`core.sharedRepository`** gives what a verb makes in the git directory the mode git gives it.
