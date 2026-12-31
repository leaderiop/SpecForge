<!-- Ported from gsd-core v1.24.0 gsd-core/references/model-profile-resolution.md, MIT, Copyright (c) 2026 Open GSD; see gsd/core/LICENSE-GSD -->
# Model Profile Resolution

Resolve each agent's model through the installed agent, then pass it to the `Agent()` spawn — or
omit the parameter entirely when nothing resolved.

## Resolution Pattern

No init answer carries a model: an installed agent carries its own, so a spawn names the
agent and omits the `model` parameter. A workflow's parse line names no model key, since
no answer prints one; the spawn itself states the binding:

```
Agent(subagent_type="gsd-codebase-mapper", …)   # no model parameter: the installed agent's own
```

When the agent type is only known at runtime — a capability hook naming its own agent, for
example — resolve it directly instead:

```bash
# nothing to resolve: the installed agent carries its model; omit the model parameter
```

Both surfaces return the same thing: a model string for the active runtime, or the **empty
string** when nothing resolved.

## Lookup Table

@~/.claude/gsd-core/references/model-profiles.md

## Passing the model to a spawn

```
Agent(
  prompt="...",
  subagent_type="gsd-planner",
  model="{planner_model}"
)
```

Substitute the field **this workflow bound** — never a generic placeholder name.

**#2517 — omit, do not emit an empty model.** When the resolved value is `"inherit"` or
empty, **omit the `model=` parameter entirely**:

```
Agent(
  prompt="...",
  subagent_type="gsd-planner"
)
```

No model parameter is passed at all — `planner_model` resolved to `"inherit"` or empty, and
omitting it inherits the orchestrator's model. Passing either value through as an argument
instead 404s on non-Claude runtimes.

This is not cosmetic, and both values really occur. `model_profile: "inherit"` presets no
model, so the installed agent carries no model line and the spawn inherits the session's
model; an agent type absent from the profile table takes that same path, because it has no
tier to preset. Emitting `"inherit"` or an empty string verbatim fails the spawn on every
runtime without native tier aliases.

Every other profile presets a host tier (`heavy` / `standard` / `light`), which each host maps
to its own model when it installs the agent, so the installed model line is never blank. A
blank there would hand the choice to the host (on Claude Code, `CLAUDE_CODE_SUBAGENT_MODEL`
when set), not to the profile.

**#2684 — substitute a field your workflow actually bound.** `model="{…}"` must name a key
your own `init.*` payload emits, a shell variable you assigned, or a field on your declared
parse line. A placeholder that resolves to nothing does not fail loudly — the orchestrator
silently invents a value, which is the invisible partial application ADR-1411 prohibits.
`tests/model-omit-when-inherit-guard.test.cjs` enforces both rules.

## Profile semantics

Each profile resolves an agent to a tier alias (`opus` / `sonnet` / `haiku`) from the
lookup table above; the preset writes it as the host tier (`heavy` / `standard` / `light`)
the installed agent carries.

If `model_profile` is `"adaptive"`, agents resolve to role-based assignments (opus/sonnet/
haiku based on agent type).

If `model_profile` is `"inherit"`, all agents resolve to `"inherit"` (useful for OpenCode
`/model`).

## Usage

1. Bind the model once — from the `init.*` payload field, or `query resolve-model` when the
   agent type is runtime-determined
2. Declare the bound field on the workflow's parse line
3. Pass `model="{bound_field}"` on each `Agent()` spawn
4. Omit `model=` entirely whenever the bound value is `"inherit"` or empty
