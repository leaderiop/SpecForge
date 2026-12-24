# Writing a hook

A hook is a function of your extension that a host calls on one of its events: before a tool runs, after it ran, before
a commit, when a session starts, and so on. `specforge install <host>` wires it
([installing into a host](installing-into-a-host.md)); the host then runs `specforge hook <short>.<id>` on the event,
which loads your extension and calls the hook's export, `hook__<id>`.

```rust
c.hook("write_guard", HookEvent::PreTool, |h| {
    h.description("Refuses a write that shrinks a spec file a lot")
        .tools(&["write"])
        .paths(&["{spec_root}/**/*.spec"])
        .timeout_ms(2_000)
        .on_failure_deny()
        .handler(|call| {
            let facts = call.facts();
            let shrinks = facts.paths.iter().any(|p| {
                p.in_spec_root && p.exists && p.new_bytes.zip(p.bytes).is_some_and(|(new, old)| new * 2 < old)
            });
            Ok(if shrinks {
                HookOutput::deny("this write halves the file; edit it instead")
            } else {
                HookOutput::allow()
            })
        });
});
```

## Events

`pre_tool`, `post_tool` and `pre_commit` fire for a tool and take `tools` (host-neutral classes; empty means every tool)
and `paths` (project-relative globs a path of the tool's input must match, one `--paths` flag per glob in the installed
command; a patch tool (`apply_patch`, `ApplyPatch`) names its files in the patch, which is read, however a header
is spaced; the text of a write or an edit is never read as a patch; `{spec_root}` is the spec root,
read when the hook runs; a glob holds letters, digits and `-_./*?{}@=+,~`, and `?` matches any other character). `file_changed` fires when a project file your hook names in `paths` (bare file names, no globs) is changed, added or removed; the host sends what happened in `change`, and Claude Code wires it (see below). The others
are `user_prompt`, `session_start`, `stop`, `subagent_start`, `subagent_stop`, `pre_compact` and `statusline`. A host
that has no such event reports it as `not_rendered` at install. `pre_commit` fires only for a shell tool running
`git commit`, with the commit's message (`-m`, `--message`, alone or in a cluster such as `-am`; found through `env`,
`sudo`, `command` and `sh -c '…'`). A message the commit takes from elsewhere (`-F`, `-C`, `--fixup`, the editor) is
absent from `commit`, not empty: a message check must treat that as unknown. An alias, a script, `xargs` and `$(…)`
are not seen.

A hook that does not match its event, tool class or paths costs a process start and nothing else: the extension is not
loaded. A hook whose `when` setting is false is a no-op.

## Facts

A sandboxed guest cannot read files or run commands, so the host computes what a hook usually needs:

- `paths`: for each path the tool names, `in_project`, `in_spec_root`, `exists`, `bytes` and, for a write, `new_bytes`;
- `shell`: a shell tool's command as words (POSIX quoting; a command the host cannot split gives none);
- `commit`: the message (absent when it is not given with `-m`) and whether it amends;
- `prompt`, `response`, `status`: what the host sent for those events;
- `graph` (a `graph` input; with computed values and judgements, ADR 0299), `revisions` (`writes`) and `state` (a `state`
  input), only when declared.

## Hosts, git, other settings and a file watch

Each is a declaration on the hook; a hook that declares none is sent none of it. What the host reads for a hook is one
list of inputs (protocol 2.0.0, ADR 0337), declared with `h.input(Input::..)`.

```rust
c.hook("codex_only_tip", HookEvent::UserPrompt, |h| {
    h.hosts(&["codex"]); // wired only on Codex; the host comes from the adapter, never from the event
});
c.hook("branch_note", HookEvent::PostTool, |h| {
    h.input(Input::git().status()) // or `Input::git()` for the head alone
        .handler(|call| {
            let git = call.facts().git; // toplevel, git_dir, branch and, with status, the typed `GitStatus`
            Ok(HookOutput::default())
        });
});
c.hook("reload_notice", HookEvent::FileChanged, |h| {
    h.paths(&["specforge.json"]).handler(|call| Ok(HookOutput::allow())); // `change`: change, add or unlink
});
c.hook("ui_gate", HookEvent::PreTool, |h| {
    h.input(Input::setting("@acme/x", "x.y")) // read it with `call.other_setting("@acme/x", "x.y")`
        .handler(|call| Ok(HookOutput::allow()));
});
```

- **`hosts`** (ADR 0322): install renders the hook only on the hosts named (`claude-code`, `codex`, `cursor`), and
  `specforge hook` is a no-op on any other.
- **`Input::git()` / `Input::git().status()`** (ADR 0320): the input carries the repository the working directory is
  in; `.status()` adds its typed status (branch, ahead and behind, and each entry with its index and worktree change),
  parsed once by the host. `.when("setting")` collects it only while that bool setting is on. Every
  path outside the project also carries `real` (symlinks resolved), `toplevel` (the repository it is in) and
  `in_git_dir`, so a guard compares repositories as git does, not by prefix.
- **A shell tool's `commands`** are its command split at the control operators, each as words; a commit's `cleanup`
  lists its cleanup modes in order.
- **`Input::setting`** (ADR 0323): the value of one setting of another extension, or nothing when it is absent.
- **`file_changed`** (ADR 0321): see Events. A hook that reads no graph and writes nothing is answered without a compile
  (ADR 0324).
- **Fail closed** (ADR 0324): a hook whose policy is `deny` fails closed when `specforge` is missing from the host's
  PATH; an `allow` hook fails open. The installed line carries the policy (`--on-failure`), which also answers when the
  project cannot say what it declares (see Failure).

## Answers

A hook answers a `HookOutput`: a `decision` (`allow`, `deny`, `ask`) with a `reason`, `context` for the agent, a
`notice` for the user, the `statusline` text, an edit `plan` (declare `writes`), and a `state` patch. The host's adapter
maps it to the host's own protocol; a host that cannot express an answer (Cursor has no `ask`) takes the strictest
reading and says so.

- **Timeouts.** `timeout_ms` defaults to 5 s and may not exceed the sandbox ceiling. The host is told to wait five
  seconds more, so it never kills the process before your failure policy applies.
- **Failure.** A trap, a timeout or an answer that is no `HookOutput` applies `on_failure`: `allow` (the default) is
  the host's no-op answer with the E028 line on stderr; `deny` denies with the E028 text. A guard should say `deny`;
  everything else should not stop an agent. An event the host sends that cannot be read (over 4 MiB, or not the host's
  JSON) is a failure of the hook too, and `on_failure` answers it; the project is loaded for that, from the hook's
  working directory. A route the project does not declare (an extension was removed, install not run again) allows
  with a line on stderr.
- **A refused hook.** A hook the registry refuses (W021: an unknown tool, a glob that is code, a timeout over the
  limit), or whose extension has a refused short name (E030), does not run. Once installed, its line answers as in a
  broken project, by the same policy and with that diagnostic as the reason, until the extension is corrected or taken
  out of `specforge.json`.
- **A broken project.** A project cannot say what it declares when `specforge.json` is missing, does not parse or holds
  a refused value (E069), or when an extension it names did not load (E028). Then the hooks of the extension that did not
  load answer by the policy in their installed line: `deny` denies and says why, `allow` allows. The host's own guards
  (`core.spec_guard`, `core.human_guard`) deny what they watch, and while `specforge.json` itself is refused so does each
  `deny` hook, since its settings cannot be read. One call is let through, and the reason names it: a write of the
  project's own `specforge.json` alone. A line installed by an older version carries no policy: before an action it
  denies. A deny is given only where it stops an action before it happens, `pre_tool` and `pre_commit`; every other
  event goes through, with the reason as context where the host takes one.
- **Which project.** Your hook is asked by each project the event touches, and any deny denies: the project each named
  file is in, the project of the event's folder when no file is named, and the project whose installed line runs. In a
  linked git worktree with no `specforge.json` of its own, that is the main checkout's, and a path in the worktree is the
  same path there; `real` is where the file is ([ADR
  0324](../adr/0324-a-hook-runs-without-a-compile-and-a-deny-hook-fails-closed-without-the-binary.md)).
- **Plans.** A hook that declares `writes` may answer an edit plan. It is checked and applied exactly as a command's
  plan is, with the hook as its origin, so a computed value, a harness value you do not own and a person's own value are
  refused. A refused plan becomes a deny on a pre event and a notice otherwise, naming the refusal.

## State

A hook that declares the `state` input is sent `state.project` and, when the host names a session, `state.session`: small
JSON objects the host keeps under `.specforge/state/<extension>/` (git-ignored). Answer `state` as merge patches
(RFC 7396; `null` removes a key) and the host applies them after the plan, under the write lock. Each document holds at
most 64 KiB; a patch over it is refused whole and reported as a notice, and nothing changes. Sessions untouched for 30
days are removed. Keep in state what is about a session or a moment (a cursor, a context estimate), never project
truth: no rule reads it, a compile never depends on it and `check` never sees it.
