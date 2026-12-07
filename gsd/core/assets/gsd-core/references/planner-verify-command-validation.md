<!-- Ported from gsd-core v1.24.0 gsd-core/references/planner-verify-command-validation.md, MIT, Copyright (c) 2026 Open GSD; see gsd/core/LICENSE-GSD -->
# Verify Command Validation (#4586)

> Reference file for the gsd-planner agent (authoring) and the gsd-plan-checker agent (Check 8g).
> Loaded on-demand via `@` reference from the `<verify>` rules of the gsd-planner agent; the checker reads the last
> section.

**Where a validate-only check exists for an `<automated>` command's language or tool, run it at plan
time and record the result.** A `<fails_when>` statement names what failure would look like; it cannot
reveal that the command does not parse. A check that cannot compile has never tested anything, yet it
reads as rigor in a green battery.

**Why.** #4586: a seven-plan T-SQL phase satisfied the `<fails_when>` contract in full and still shipped
commands that could not run (`Msg 8155`: an unaliased derived-table column; `CONCAT()` with one argument).
Each executor then had to decide whether the check or the deliverable was wrong, and the wrong answer,
"adjust the deliverable until the check passes", silently corrupts the thing being verified. A parse-only
pass at plan time removes that judgment call.

**Validate-only means all three:** the check does not execute the command, does not write to the project tree
beyond its one body file, and needs no network or install. A check that fails any of the three is not
validate-only, however it is named. The command itself never runs at plan time: a check reads what `specforge`
already answers about the project, or parses the command's text with a form that executes nothing. A form may still
need a runtime the host lacks (an interpreter, a SQL Server session): when its run exits 127 the runtime is not
installed and the command is unvalidatable, never validated by a substitute. #2401 grounding (does the target exist:
`gsd/E320` and `gsd/W324` on the written plan) is a separate claim.

## What the body is

The body is the exact text of one verify item's `automated` (one item per command). Its language is the shell's:
the `bash-n` form validates that line. Three things are not the body:

- **A payload embedded in the line** (a SQL query, a JavaScript or Python string, a heredoc) is a second layer in its
  own language. Validate it with its own form, or mark it unvalidatable.
- **A file the command runs** (a script) is a target. A parse of the command line proves nothing about it. Validate
  the file with its form only if it already exists; when a task creates it, mark the command
  `[UNVALIDATABLE: target created by task N]`.
- **A command line with no parseable payload** has only the shell layer.

The shapes, as a user's commands (examples, not run here):

```text
sqlcmd -Q "SELECT …"          a shell layer around a SQL payload
bash scripts/check.sh         a target: validate the script, or mark it created by task N
npm --prefix apps/api test    only the shell layer
```

## Sanctioned checks

The closed set. Use a check only for the body language or the claim it names.

| Id | Body language or claim | Sanctioned check | Needs |
|---|---|---|---|
| `bash-n` | Shell (bash syntax; sh's when the command runs under sh) | bash's no-execute parse of the body, on stdin | bash |
| `node-check` | JavaScript | node's syntax check of the body file, saved as `.cjs` (`.mjs` when it uses `import` or `export`) | node |
| `python-ast` | Python | Python's `ast.parse` of the body, on stdin, run isolated | python3 |
| `tsql-parseonly` | T-SQL | `SET PARSEONLY ON;`, then the body, then `SET PARSEONLY OFF;`, each as its own batch (`GO`), in a session already open for this phase | a reachable SQL Server session |
| `cargo-target` | Rust target shape | the `package` fact of the package the command names lists its targets (`<kind>:<name>:<path>`); nothing runs | `@rust/cargo` loaded and its facts collected |
| `npm-script` | a package script | `gsd/W324` on the written plan names a script its `package.json` lacks, or a `package.json` it cannot read | `@gsd/core` |

The three parse forms run through the runner, which passes its stdin to the program. `bash-n` and `python-ast` read
the body on stdin, from a quoted heredoc (its text stays inert: no `$(…)`, backtick or quote in it runs; use a
delimiter no line of the body equals). `node-check` reads a file: the body in a `specforge files temp` file, written
with your Write tool, never spliced into the command:

```bash
specforge run --deadline 10 -- bash -n <<'GSD_BODY'   # bash-n
{the body, verbatim}
GSD_BODY
specforge run --deadline 10 -- python3 -I -c 'import ast,sys; ast.parse(sys.stdin.read())' <<'GSD_BODY'   # python-ast
{the body, verbatim}
GSD_BODY
BODY_FILE=$(specforge files temp --prefix gsd-verify-body- --suffix .cjs --pick .path) || exit 1   # .mjs when it uses import or export
specforge run --deadline 10 -- node --check "$BODY_FILE"   # node-check
```

```bash
PACKAGE="{the cargo package the command names, e.g. toy}"
specforge query "pkg:cargo/$PACKAGE" --depth 0 --pick '.nodes[0].fields.targets[]'   # cargo-target: lib:toy:…, bin:toy:…, test:…
```

`cargo-target` validates a command's target shape (the #3172 `--lib` against a binary-only package case), not a
command line: the collected facts are cargo's own reading of the manifests, so no cargo runs and no project code runs.
A package with no fact (the pack not loaded, nothing collected) leaves the command unvalidatable. `tsql-parseonly`
relies on SQL Server only parsing a statement while `SET PARSEONLY` is `ON`, without compiling or executing it
(Microsoft documentation); it resolves no object names, so it works before the objects exist, but with no open session
the body is unvalidatable. Never open a session for it.

## Never at plan time

Each of these looks like a validate mode and is not. Do not run them while authoring a plan.

```text
python -m py_compile          writes a __pycache__/*.pyc into the tree
cargo check (build, test)     compiles the crate: runs its build scripts and procedural macros, which are project code, and writes target/
npm run <script> --dry-run    npm run ignores --dry-run and executes the script
terraform validate            needs an initialized directory with plugins and modules installed, and init fetches over the network
```

## Running a form safely

- **The body is data.** Feed it on stdin through a quoted heredoc, or (`node-check`) write it into the body file;
  never into the argv of the validator or into a shell string: a body containing `$(…)`, backticks, or quotes must
  stay inert.
- **Validate each layer.** A shell layer wrapping a SQL layer is two bodies. `bash-n` passing validates the shell
  layer only. Run the inner layer's form on the inner text, or mark it unvalidatable.
- **The only write is `node-check`'s body file**, under `.specforge/tmp`; nothing else is written under the project tree.
- **An empty or whitespace-only body is not a validation result.** An empty file parses everywhere, so exit 0
  alone proves nothing. An empty body is also a missing `automated` (`gsd/E303`, `gsd/E314`).
- **A failing validator blocks the plan.** Correct the command and run the form again. Never weaken or delete
  the `<fails_when>`, and never edit the deliverable so the command parses.
- **Record only an observed result.** Write `[VALIDATED: …]` only after the form ran and exited 0 in this
  session. The checker can re-run the read-only forms and a mismatch blocks.

## Notation

Record the result in the task's `verify_text`, one line per verify item, in the items' order: N commands need N
lines, exactly as each item carries its own `fails_when`. This is plain text, not a new field, so the task's schema
and `gsd/E320`, `gsd/W324` and `gsd/E507` are unchanged.

```text
[VALIDATED: <validate-only check> exit 0]
[VALIDATED: prior_verify_commands]
[UNVALIDATABLE: <reason>]
```

- `[VALIDATED: prior_verify_commands]` is for a command inherited verbatim from `prior_verify_commands`: it
  already ran in a prior phase and its output was observed.
- `[UNVALIDATABLE: <reason>]` means no sanctioned check applies or its needs are absent at plan time (for
  example `no SQL Server session at plan time`, `target created by task 2`, `no sanctioned form for this
  language`, `node not installed (exit 127)`). The planner then keeps the existing behavior: state the failing
  direction and move on.
- The reason is non-empty and specific. These are the same placeholder atoms `<fails_when>` rejects as whole values:

**Rejected as a reason:** `TBD`, `TODO`, `N/A`, `NA`, `none`, `unknown`, `TBA`, `?`, `-`

- An empty or whitespace-only body takes no notation: it is not a command.
- The `MISSING — Wave 0 must create …` sentinel is not runnable and takes no notation.

## Checker (Check 8g)

For each runnable `<automated>` command in the plan, find its notation line.

| Finding | Severity |
|---|---|
| no notation, command is not a `MISSING — Wave 0` sentinel | **WARNING**: quote the command; it was neither validated nor marked unvalidatable. Plans written before this check have no notation, so absence is never a blocker |
| `[VALIDATED: …]` and a read-only re-run of the form (`bash-n`, `python-ast`, `node-check`) fails on the command | **BLOCKER**: quote the command and the validator's first error line |
| `[UNVALIDATABLE: <reason>]` with a placeholder or empty reason | **BLOCKER**: it is not a considered answer |
| `[UNVALIDATABLE: …]` naming a check from the sanctioned table that needs nothing the plan lacks | **WARNING**: the check was available |
| `[VALIDATED: prior_verify_commands]` and the command is not in `prior_verify_commands` | **BLOCKER**: the claim is unsupported |
| sentinel command, or `[VALIDATED …]` / `[UNVALIDATABLE …]` text outside `verify_text` | silent |

Rules:

- **Re-run only forms that write nothing**: `bash-n` and `python-ast` from the sanctioned table, through the runner
  with the body on stdin, and `cargo-target`, which is a read. The checker makes no write, so it does not re-run
  `node-check`, whose body needs a file: report it as not re-run (no write). Never re-run a form from the Never list, `tsql-parseonly` (it needs a session the checker does not own), or a
  body that builds, installs or writes. If a form's runtime is absent on the checking host (exit 127), do not mark it
  failed: report it as not re-run.
- **Report, never prescribe.** State which command lacks a record or fails its form. Do not write the
  notation for the planner: a prescribed record is copied verbatim and carries no information.
- A command that hangs or never returns is not parse-detectable. This check does not claim to catch it.
