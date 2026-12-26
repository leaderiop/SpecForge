# A hook runs without a compile and a deny hook fails closed without the binary

**Status:** accepted (2026-10-31, kernel round K20c, plan 15). Extends [ADR
0292](0292-an-extension-contributes-agents-skills-commands-and-hooks.md). Takes extension protocol 1.14.0.

## Context

`specforge hook` compiled the whole project for every event, though `hook::run` reads only the registries, settings,
state and, when declared, the graph and revisions. And a line `specforge hook …` exits 127 when `specforge` is not on
the host's PATH; all three hosts treat any non-zero exit but 2 as a non-blocking failure, so the spec guard was
silently skipped.

## Decision

- **D-K20c-8.** `specforge hook` loads the environment, looks the route up in its registries, and builds the view over
  `CompiledProject::unread` when the hook declares neither `reads_graph` nor `writes` and is not `core.spec_guard`;
  otherwise it compiles in that same load. An unreadable event uses `unread` too.
- **D-K20c-9.** A rendered hook whose policy is `deny` (`on_failure: deny`, and `core.spec_guard`) on `pre_tool`,
  `pre_commit` or `user_prompt` fails closed when `specforge` is missing, rendered per host because the hosts do not
  all run `sh`:
  - **Claude Code:** the plain line, and `"onFailure": "block"` on the handler (shell-neutral; it also covers a crash
    and a timeout).
  - **Codex:** `command` is `command -v specforge >/dev/null 2>&1 || { echo '…' >&2; exit 2; }; specforge hook …`,
    and `commandWindows` is the plain line, written for every hook: cmd.exe runs it, which has neither `'` nor a
    comment, so its words are bare and it ends with no mark.
  - **Cursor:** the same guarded line, and the plain line when install runs on Windows (PowerShell has no `||` or
    `command`).
  - A hook whose policy is `allow`, and any `stop`, `subagent_stop` or other event, keeps the plain line and fails
    open: exit 2 on a stop event keeps the agent working, and Claude Code ignores `onFailure` there.
  - Install recognises the guarded and the plain line as its own and removes either, so an old install is replaced.
- **D-K20c-9b.** A hook's line holds only what sh, PowerShell and cmd.exe read as words: the registry limits a route, a
  tool class and a path glob where they are declared (W021, E030), a glob's `{spec_root}` stays as declared and is read
  from `specforge.json` when the hook runs, and a word with `,`, `*` or a brace is in `'…'` for sh and PowerShell.
- **D-K20c-9c.** A project that cannot say what it declares (`specforge.json` missing or refused, an extension it names
  not loaded) has no policy to read for a route, so the line carries it: `--on-failure deny` or `allow`, on every line.
  A `deny` hook denies and says why, but for a write whose every path is the project's own `specforge.json`, which the
  reason names; the host's own guards deny what they watch. A line without the flag, from an older install, denies on
  `pre_tool` and `pre_commit`. A route a project that loads whole does not declare still allows.
- **D-K20c-9d (2026-12-24).** That answer has two bounds.
  - It is given for a refused hook too: a route no loaded extension declares answers by its line when an extension still
    named in `specforge.json` could own it, because one of its agents, skills or hooks was refused (W021) or its short
    name was (E030, or a word of SpecForge's own). The reason carries that diagnostic. The route of an extension, or of
    a hook, removed on purpose still allows.
  - It denies only where a deny stops an action before it happens: `pre_tool` and `pre_commit`. Held at a `stop` the
    agent could never end, and at a `user_prompt` the person could not ask for the repair, so every other event goes
    through, with the reason as context where the host takes one. In a project that can say what it declares, a hook's
    own answer and its `on_failure` stand on every event.
- **D-K20c-9e (2026-12-24).** An event is judged by each project it touches, and any deny denies: a file by the project
  it is in, a call that names no file by the project of the event's folder, and either way by the project whose
  installed line runs. So neither a `cd`, a project nested in the first nor an event that names no folder opens a guard.
  - A project that cannot say what it declares (D-K20c-9c) judges only where the hook that runs is installed in it, that
    is where a file some host runs hooks from runs the hook's route or cannot be read, or where its own line is the one
    that runs (amended 2026-12-25). The person's own settings are such files: the project's local ones
    (`.claude/settings.local.json`) for that project, the home's for every project, and so are an administrator's for
    the machine. What a file runs is told by its place, below `hooks` or `statusLine`: what a handler of the type
    `command`, or of none, is started from, its `command...`, its `args` and a system's own form of them. A line those
    files only name, among the commands a person allowed, in a spinner's text or a prompt, is none. A test's broken fixture, or a neighbour that names an extension this machine does
    not have, was never guarded: the line's own project judges a call on its files alone.
  - A file whose hooks run in every project tells of no project: the folder above the person's own settings, however it is
    reached, is not one that lost its `specforge.json`.
  - A team commits the file a line is in, so the line names no folder. The host says where it started
    (`CLAUDE_PROJECT_DIR`, `CURSOR_PROJECT_DIR`); without that, the line is looked for in the host's file at or above the
    event's folder and the hook process's.
  - A linked worktree with no `specforge.json` is judged as the same path of its main checkout, its own files read. It
    is one when its `.git` names a record of the main checkout that names it back. A call from it that names the main
    checkout's file is judged on that file's text, and one that names both on each's (2026-12-25).
  - A project that does not declare the hook is not heard beside one that does. Asks and allows: an ask holds over an
    allow, and an allow, which spares the person's own confirmation, stands when each of them gives it.
- **D-K20c-9a.** `specforge hook` never exits 2 on its own refusals (an unknown host or event, a usage error): it
  exits 1, which every host reads as a non-blocking failure. Exit 2 is the hook's own deny.

## Limits

- A `specforge` on the host's PATH older than the install refuses a line that holds an option it does not know, such as
  `--on-failure`, and exits 1 (D-K20c-9a). Claude Code blocks on it (`onFailure`); Codex and Cursor read a non-blocking
  failure, so a `deny` hook lets the action through there until that binary is updated.
- Codex tells a hook nothing of where it started: a session that moved its folder out of the project, with the hook's
  process moved too, has its files judged by their own project, and a shell command by the folder it runs in.
- A line in the host's file of the person's home runs in every project and tells of none: a call is then judged by its
  files and its folder alone. It guards each of them, so one that cannot say what it declares denies there.
- A hook that a plugin, a skill or an agent of the host's carries is in none of the host's own files: such a line guards
  no broken project of another session.
- Git Bash and PowerShell on Claude Code, and fish as a login shell on Cursor or Codex, never see the sh line; the
  Windows rows above cover PowerShell, and a fish user has the plain line's fail-open behaviour at worst.
- A Cursor install made on Unix and run on Windows keeps the sh line; re-install there.

## Rejected

Refusing install without `specforge` on PATH (install cannot know the host's PATH); the binary's absolute path
(goldens become machine-specific); Cursor's `failClosed: true`.

## Consequences

Protocol 1.14.0 is unaffected (no wire change). The guarded line is the only golden change for deny hooks.
