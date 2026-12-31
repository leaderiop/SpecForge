# ref

> **Structural, not from an extension.** `ref` is one of the five keywords the core grammar knows (`spec`, `ref`,
> `use`, `define`, `defaults`); it exists in every project, whatever extensions it loads.

## Purpose

A `ref` names a resource outside the graph: an issue, a ticket, a design, a standard operating procedure, a
document. It answers: **"What outside resource is this connected to?"**

Refs carry no contract. They are anchors: prose cites them inline as `[gh.issue:42]`, and an entity whose kind
declares a `refs` field lists them there. No builtin kind declares one today (`@gsd/core`, `@code/core` and
`@specforge/checks` have none; writing `refs` on a requirement is W020), so only an extension kind that declares it
can link a ref.

## Syntax

A ref's id is `scheme.kind:identifier`: the scheme names the source (`gh`, `jira`, `sop`), the kind the resource
type (`issue`, `epic`, `doc`), the identifier the locator. The title is required.

```spec
ref gh.issue:42 "Track login timeout bug"
ref jira.epic:PROJ-123 "Q2 auth overhaul"
```

A ref can take a block of metadata:

```spec
ref sop.doc:QA-017 "Batch release SOP" {
  labels ["gxp"]
}
```

Prose can cite a ref in brackets; the citation is text, read by people, not an edge:

```spec
requirement AUTH-03 "Session timeout" {
  category "Authentication"
  tier     v1
  text     "A session ends after 30 minutes idle. See [gh.issue:42]."
}
```

Only a `refs` field makes the link an edge. A ref no field lists is W012, whatever the prose cites, so in a project
on the builtins every ref is W012, and `specforge check --strict` fails on it. In an `init --extensions @gsd/core`
project, the ref above and the requirement citing it check as:

```console
$ specforge check
[W012] Warning: unreferenced ref 'gh.issue:42' has no incoming edges
   ╭─[ spec/r.spec:1:1 ]
   │
 1 │ ref gh.issue:42 "Track login timeout bug"
   │ ────────────────────┬────────────────────
   │                     ╰──────────────────────
───╯

info[I204]: not in a git repository: nothing is judged against history
0 errors, 1 warning, 1 info
  I204 (1)
  W012 (1)

hint: run `specforge explain <code>` for details on any diagnostic code
```

## Providers

A scheme can be registered by a provider: an extension a `specforge.json` `providers` entry names, with its own
settings. `specforge providers` lists each entry and whether its scheme is registered. Today a provider only
registers its scheme: **no provider reads the outside system yet**, so a ref is not checked against the issue
tracker or the document store it names. Once a project configures providers, a ref whose scheme none registered is
I005.

## Validation rules

| Code | Rule |
|------|------|
| E002 | Two refs share an id |
| E076 | A ref has no title |
| W012 | A ref nothing references |
| I005 | A scheme no configured provider registered (only once a project configures providers) |

## Design guidance

Use refs for resources people act on (issues, tickets, designs, procedures, RFCs), not arbitrary URLs. Prefer the
scheme-based id to a raw URL: it is one stable name the whole graph uses. For links between entities, use their ids
directly; refs are for the outside world.
