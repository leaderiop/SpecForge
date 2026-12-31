# Create Your First SpecForge Project

SpecForge turns what you know (the things you work with, how they connect, and the rules they must obey) into one **checked graph** that you and your AI agents read and change. A change that breaks a rule is refused, whoever made it.

SpecForge itself knows no field. **Extensions** teach it one. This walkthrough starts with `@gsd/core`, which plans a project as requirements, milestones and phases.

## What happens when you initialize

Running **SpecForge: Initialize Project** creates:

```
my-project/
  specforge.json          # Project config (like tsconfig.json)
  .gitattributes
  .gitignore
  spec/
    hello.spec            # A first spec that checks clean
```

## Choose your extensions

The picker offers the builtins `specforge init` enables. Each adds kinds of things you can write or the facts it collects, and the rules that check them:

| Extension | What it adds | Use it for |
|-----------|-------------|----------|
| **@gsd/core** | requirement, milestone, phase, decision and the rest of a project plan | Planning and tracking the work |
| **@code/core** | the code facts the packs below collect: tests, test runs, items, packages | Linking the plan to the code |
| **@rust/cargo**, **@rust/source**, **@rust/test** | a Rust project's packages, items and nextest runs | Rust projects |
| **@javascript/source**, **@javascript/vitest** | a JavaScript or TypeScript project's items and vitest runs | JavaScript projects |

You don't have to pick the language packs: `specforge init` in a directory with a `Cargo.toml` enables `@code/core` and the Rust packs on its own, and in one whose `package.json` uses vitest, `@code/core` and the JavaScript packs. You can also write your own extension for any domain (see *Extending SpecForge* in the repository docs).

## The specforge.json config

With `@gsd/core` picked in an empty directory, your project config looks like this:

```json
{
  "$schema": "https://specforge.dev/schema/specforge.json",
  "extensions": [
    "@specforge/checks",
    "@gsd/core"
  ],
  "name": "my-project",
  "spec_root": "spec",
  "version": "0.1.0"
}
```

`@specforge/checks` comes with `@gsd/core`: it brings the generic value checkers (files, formats, links, git and more).

You can add or remove extensions at any time using the Command Palette:
- **SpecForge: Add Extension** to install a new one
- **SpecForge: Remove Extension** to uninstall

## Three commands to value

1. `specforge init --extensions @gsd/core` -- create the project
2. `specforge new requirement AUTH-01 "Sign in" --in spec/requirements.spec --tier v1 --category Authentication --text "A user signs in with email and password"` -- write a requirement
3. `specforge check` -- check it
