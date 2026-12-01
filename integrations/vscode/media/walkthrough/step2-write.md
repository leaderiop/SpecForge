# Write Your First Entity

Every entity, in any domain, has the same shape: a **keyword + ID + title + fields** block. It reads like a filled-in form. The keyword names the kind, and an extension declares which kinds exist; this walkthrough uses `@gsd/core`, which plans a release as requirements, milestones and phases.

## A requirement

Open a `.spec` file under `spec/`, type `req` + Tab and fill in the fields:

```specforge
requirement AUTH-01 "Sign in" {
  text     "A user signs in with email and password"
  category "Authentication"
  tier     v1
}
```

`text`, `category` and `tier` are required: leave one out and the check reports E006, missing required field. `tier` takes `v1`, `v2` or `out_of_scope`; the snippet offers the three as a choice.

### Key elements

- **Keyword** -- the entity kind (`requirement`, `milestone`, `phase`, etc.), declared by an extension. The core language itself has only five structural keywords: `spec`, `ref`, `use`, `define`, `defaults`
- **ID** -- a unique name (words of letters, digits and underscores, joined by single `-` or `.`, 2-60 chars)
- **Title** -- a human-readable name in quotes
- **Fields** -- key-value pairs and reference lists
- **`use` imports** -- pull in entities from other files: `use "types/user"`

## A milestone and a phase that lists the requirement

Type `ms` + Tab for a milestone, then `phase` + Tab for a phase of it:

```specforge
milestone v1 "First release" {
  goal "People can sign in"
}

phase 01 "Sign-in" {
  milestone        v1
  slug             "sign-in"
  goal             "A user can sign in"
  requirements     [AUTH-01]
  success_criteria ["A user signs in", "A wrong password is refused"]
}
```

The `milestone` and `requirements` fields are references: the compiler turns each into an edge of the graph, and the requirement reads its phase back. If `AUTH-01` didn't exist, the check would fail with E003, unresolved reference. Once a phase exists, every v1 requirement must sit in exactly one phase (`gsd/E101`).

## Snippet prefixes

Type a prefix and press **Tab** to expand a full template:

- `req` + Tab -- a requirement
- `ms` + Tab -- a milestone
- `phase` + Tab -- a phase
- `dec` + Tab -- a decision
- `spec` + Tab -- the spec root block
- `use` + Tab -- a use import (`usefrom` + Tab imports chosen entities)
- `def` + Tab -- a define block (a user-defined type)
- `ref` + Tab -- an external reference

Every other kind `@gsd/core` declares is listed by `specforge schema`; `specforge new <kind> --help` shows its fields.
