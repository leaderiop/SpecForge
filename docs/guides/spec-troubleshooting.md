# SpecForge Troubleshooting

A symptom-first reference for the diagnostics you'll hit most while authoring `.spec` files.
Core codes (parse errors, unresolved references, typed-edit refusals) hold in every project. An
extension's rules report codes under its namespace: `@gsd/core`'s planning rules are `gsd/E101` "requirement
in no phase", `gsd/W103` "success criteria out of range", …, and your own extensions add theirs
(`example.marketing/E903`). `specforge explain <CODE>` names each code's owner; run in your project, it also
explains the codes your extensions list in their `codes` catalog.
Find the code or symptom, read the cause, apply the fix. For a guided introduction see the
**[tutorial](authoring-spec-files.md)**; for the complete catalog of core codes see
**[diagnostics.md](../diagnostics.md)**.

Every example below comes from one `@gsd/core` project (`specforge init --extensions @gsd/core`) holding two
requirements, `TASK-01` and `TASK-02`, a milestone `v1.0` and its phase `01`.

> 💡 `specforge explain <CODE>` prints a description of any diagnostic. The compiler reports
> **all** diagnostics at once — fix them in batches and re-run.

---

## Reading a diagnostic

```
[E003] Error: unresolved reference 'TSAK-01' in entity 'v1.0/01'
   ╭─[ spec/v1.0.spec:8:17 ]
   │
 8 │   requirements [TSAK-01, TASK-02]
   │                 ───┬───
   │                    ╰─────
   │
   │ Help: did you mean 'TASK-01'?
───╯
```

- **Code** (`E003`) — look it up below or run `specforge explain E003`.
- **Severity** — `E` error (blocks), `W` warning (doesn't block), `I` info (advice).
- **Message** — what's wrong.
- **Span** — which file, line and column.
- **Help** — the fix the compiler suggests, when it has one.

One mistake often reports twice: the misspelt reference above also leaves `TASK-01` in no phase, so the same
run reports `gsd/E101` for it. Fix the first and both go.

---

## Errors (must fix)

| Code | Symptom | Cause | Fix |
|------|---------|-------|-----|
| **E001** | `syntax error: unclosed string — missing closing '"'; …` | A `.spec` file could not be parsed (missing brace, unclosed string, invalid field syntax). The parser recovers, so follow-on errors (a field read as another, a required field "missing") may come with it. | Fix the syntax at the reported span first, then re-run. |
| **E002** | `duplicate entity ID 'TASK-01' (first declared at spec/requirements.spec:1:1)` | Two entities of one kind declare the same ID. | Rename one of them. |
| **E003** | `unresolved reference 'TSAK-01' in entity 'v1.0/01'` | A reference points at an entity that doesn't exist (often a typo; the help names the closest ID). | Correct the name, or declare the entity. |
| **E006** | `requirement 'TASK-01' is missing required field 'category'` | A required field is absent (a requirement without `text`, `category` or `tier`; a phase without `goal` or `success_criteria`). | Add the field. `specforge schema --kind <kind>` marks each required one. |
| **E022** | `reference 'TASK-01' in field 'milestone' of phase 'TASK-01/01' targets a requirement, but this field expects milestone` | A reference points at an entity of the wrong *kind*. | Point the field at an entity of the expected kind. |
| **E024** | `unknown entity kind 'story' for entity 'S1'` | No enabled extension declares that keyword (the grammar itself knows only `spec`, `ref`, `use`, `defaults` and the reserved `define`). | Fix the keyword, or `specforge add` an extension that declares it. `specforge extensions` lists what each enabled one declares, and the [extension inventory](../extension-inventory.md) every builtin's kinds; with a registry configured, `specforge extensions search <keyword>` searches it. |
| **E061** | `field 'tier' of requirement 'TASK-01' is declared enum (v1, v2, out_of_scope), but was given v4` | A value outside the field's vocabulary. | Use one of the values the message lists. |
| **E061** (date) | `field 'defined' of requirement 'TASK-01' is declared date, but was given 2026-13-01` | A date field (a requirement's `defined`, a context's `gathered`) that is no calendar day. | Write one calendar day, `YYYY-MM-DD`, bare. |
| **E080** | `the edit would leave the project with 2 errors it does not have; nothing was written` | A typed edit (`specforge new`/`set`/`link`/…, or MCP `specforge.edit`) would add an error; the errors it would add are listed under it. | Fix what it lists first (give the required field, put the requirement in a phase), or make both changes in one `specforge.edit` call. A judged rule's finding (no verdict, stale, failing) is never one of them: the write is made and the finding reported (ADR 0297). |
| **E082** | `field 'satisfied_by' of requirement 'TASK-01' is computed by pass 'derive' of '@gsd/core', and is not written in a spec file` | A computed field holds a hand-written value (a requirement's `satisfied_by` or `proof`, a field bound to a judged rule's verdict). | Delete the line; the pass or the verdict gives the value when you check. |
| **E083** | `harness field 'raised' of blocker 'B1' has no line in specforge-harness: only a command's plan sets it` | A harness field, or a `verdict` statement, was written by hand (no ledger line). | Restore it from git, or set it through the command that owns it. |
| **gsd/E101** | `requirement 'TASK-02' is in no phase` | Once any phase exists, every v1 requirement sits in exactly one phase's `requirements`. | Add the requirement to the phase that delivers it. |
| **gsd/E102** | `phase 'v1.0/01' depends on 'v1.0/02', which is not an earlier phase` / `… is on a dependency cycle` | A phase's (or plan's) `depends_on` names a later one, or the chain loops. | Depend on earlier phases only; remove one `depends_on` to break a cycle. |

---

## Warnings (likely problems)

These don't block compilation, but most indicate a missing edge or a value in the wrong form. Use
`specforge check --strict` to treat them as errors in CI.

| Code | Symptom | Cause | Fix |
|------|---------|-------|-----|
| **W020** | `unrecognized field 'owner' on entity 'TASK-01' of kind 'requirement'` | The kind declares no such field (often a field another kind has, or one an enhancing extension adds that isn't enabled). | Fix the name; `specforge schema --kind <kind>` lists the kind's fields. |
| **W061** | `reference cycle detected: v1.0/01 -> v1.0/02 -> v1.0/01` | A reference chain forms a cycle (A → B → A). | Break the cycle by removing or inverting one reference. |
| **W113** (import) | `circular import detected: spec/requirements.spec -> spec/v1.0.spec` | A `use` chain forms a cycle. | Break the cycle, or extract shared entities into a third file both import. |
| **W158** | `entity 'TASK-01' of kind 'requirement' declares verify statements, which its kind does not accept` | `verify` lines on a kind that takes none; no surviving builtin kind accepts them. | Remove them. A test names the requirement it proves, and a runner pack (`@rust/test`, `@javascript/vitest`) records the run. |
| **W159** | `an item of field 'requirements' of phase 'v1.0/01' is a word: write it bare, as requirements [TASK-01, TASK-02]` | A reference written in quotes (`["TASK-01"]`), or another value not in its field's form. | Write it as the message shows, or run `specforge format`. |
| **W168** | `verdict of plan 'v1.0/01/01-01': 'gsd/W999' is not a judged rule` | A `verdict` statement the host cannot read: an unknown rule or outcome, a second verdict of one rule, or a value its field refuses. | Record it again through the rule's command ([judged rules](judged-rules.md)). |
| **gsd/W103** | `phase 'v1.0/01' has 1 success criteria; a phase has 2 to 5` | A phase's `success_criteria` list is too short or too long. | Write 2 to 5 observable criteria. |

---

## Info / advice

Info-level advice is always reported; `specforge check --severity info` shows only it. These
are suggestions, not problems.

| Code | Meaning |
|------|---------|
| **I004** | A reference field targets a kind no enabled extension declares (a requirement's `satisfied_by` names `@code/core` items); the help names the `specforge add` that enables it. |
| **I204** | `not in a git repository: nothing is judged against history`. `@gsd/core` declares fields that must not change once written; outside a git repository there is no baseline to judge them against. `check` still exits 0. |

---

## The validation workflow

```bash
specforge check                  # errors, warnings and info-level advice
specforge check --strict         # promote warnings to errors (CI gate)
specforge check --since origin/main  # judge immutable and append-only fields against a revision (E084, E085)
specforge check --severity error # show only errors (the exit code still counts everything)
specforge check --severity info  # show only the info-level advice
specforge check --format=json    # machine-readable diagnostics

specforge explain gsd/E101       # describe any diagnostic code
specforge schema --kind phase    # one kind's fields, which are required, which are computed
specforge trace <id>             # see an entity's full traceability chain
specforge query <id> --depth 2   # inspect an entity's neighborhood
specforge model                  # render the logical data model (what kinds/fields exist)
specforge format --check         # verify formatting (exit 1 if unformatted)
specforge format --check --format json  # the same verdict, as the document specforge.format answers
```

**Colour.** `check` and `analyze` colour-code diagnostics by severity (errors red,
warnings yellow, info blue) only when their output goes to a terminal. Piped or
redirected output, and `--format json`, is always plain. `NO_COLOR` set to
any non-empty value turns colour off. `CLICOLOR_FORCE` set to a non-empty value other
than `0` turns it on even when the output is not a terminal. When both are set,
`NO_COLOR` wins.

**Common workflow when stuck:**

1. `specforge check` — read every diagnostic, top to bottom.
2. Fix errors first (they block); then warnings, top down.
3. For a missing edge (a requirement in no phase), decide: add the edge, or delete the dead entity.
4. For an enum/required-field error, read the values E061's message lists, run `specforge schema --kind <kind>` (the kind's fields, required ones marked), or consult the [tutorial's tour of the builtin extensions](authoring-spec-files.md#act-iii--a-tour-of-the-builtin-extensions) or the [quick reference](../quick-reference.md) for valid values.
5. Re-run until clean. Use `--strict` to confirm CI will pass.

---

**See also:** [tutorial](authoring-spec-files.md) · [cookbook](spec-cookbook.md) ·
[best practices](spec-best-practices.md) · [diagnostics.md](../diagnostics.md) (the catalog of core
codes) · [entity-model.md](../entity-model.md).

## Formatter on broken files

`specforge format` preserves unparsable regions verbatim instead of giving up:
the formatter tracks error regions from the parser's recovery and only
rewrites text it could parse. You can run it on a file with syntax errors —
the broken part comes out unchanged, the valid parts come out formatted.

`specforge format` exits 1 for such a file (W142 names the lines it kept), in every mode, as it
does for a file it cannot read; it still formats and writes the rest of the file. A check passes only
when every file is read and in canonical form.

## Git refuses the repository

SpecForge reads the repository a project directory is in, found as git finds it, and nothing else. Where the
environment or a `.git` points elsewhere it refuses, naming why, rather than read a repository git would not read
there or one outside the project's roots ([ADR 0352](../adr/0352-gsd-git-reads-the-host-git-port-and-commits-name-their-items.md),
[ADR 0339](../adr/0339-a-verb-the-user-types-reaches-the-ports-under-the-ceiling.md) D5).

| Symptom | Cause | Fix |
|---------|-------|-----|
| `W164 the baseline cannot be read: GIT_DIR names …, but … is in the repository at …`; a hook's notice `no git input, git cannot be asked: GIT_DIR names …` | `GIT_DIR` or `GIT_WORK_TREE` is exported in the shell, as a bare dotfiles setup (`git --git-dir=~/.dotfiles --work-tree=~`) or a script that exports them does. A relative value is read from the working directory; the message shows where it lands. | Unset them where `specforge` runs. A dotfiles alias that passes `--git-dir` on its own command line sets nothing for other programs; one that exports the variables does. |
| `GIT_COMMON_DIR`, `GIT_OBJECT_DIRECTORY`, `GIT_ALTERNATE_OBJECT_DIRECTORIES` or `GIT_INDEX_FILE names …` | The variable names another repository's refs, object store or index. git's own hooks set `GIT_INDEX_FILE` to a file in the git directory, which is read. | Unset it, or run from the repository it names. |
| `the repository at … reads …, through its .git, a commondir, core.worktree or an alternate, and that is in no root` (W164, a hook's notice, a guest's git call denied, or `specforge git` refusing) | The project's `.git` is a file or link naming a git directory outside every root (`git init --separate-git-dir`, a copied or planted `.git`), or an alternate names objects outside. A real linked worktree or submodule is read wherever it lies. | Remove the redirect if you did not make it. To keep it, name that directory a root: `specforge grants approve --root <name> --at <dir>`, or move the git directory into the project. |

