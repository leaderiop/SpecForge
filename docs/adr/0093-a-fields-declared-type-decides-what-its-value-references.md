# A field's declared type decides what its value references

**Status:** accepted (2026-10-15, architecture round 10, plan 02). D11 added (2026-12-08, the v1.8 close audit): a field its kind does not declare links nothing; D2 and D5 amended to say so, and to name the literal words a kind no extension registers still references. D1/D2 extended by [ADR 0218](0218-a-reference-token-spans-its-id.md): the reading answers the ID's span inside the token's. D1 extended by [ADR 0219](0219-a-parsed-block-answers-its-body-shape.md): whether a block is a union is the parse's answer, never a field's name. Extends ADR 0064 D1 from a field's storage and
wire form to what its value references. Amends ADR 0032 (the graph inputs: `single_reference_fields` is gone,
`FieldForms` carries the member kinds) and ADR 0019 (the field text of an open-fields kind's list). Amended by [ADR 0204](0204-which-edges-an-entity-depends-on-is-one-graph-answer.md) (D7: W061's relation is named by the linker, not by the link order). D9 is reopened by [ADR 0117](0117-a-reference-is-decided-in-the-linker.md): E022 is reported at the reference, by the linker. D2 extended by [ADR 0156](0156-a-delete-finds-references-by-the-one-reference-rule.md): a typed edit's referrer scan asks the rule, of the stored value. D1 extended by [ADR 0228](0228-a-fields-text-is-read-by-the-field-text-rule.md): what a value says is its field text, never its parsed shape. Extended by [ADR 0283](0283-a-name-may-hold-a-dash-and-a-dot-where-a-name-is-expected.md) (the declared type reads and means every bare word). Extended by [ADR 0285](0285-a-fields-type-may-be-a-list-of-words-a-block-a-union-or-a-range.md): one walker reads a block's members.

Whether a written value named an entity was decided by how it was written, not by what its field declares. The
parser turned any unquoted list (numbers and booleans included) into a reference list, a list under a field named
`values` into a variant list, and a mix of quoted and bare items into a parse error; eight readers (the linker and
its debug assertion, the entity snapshot behind E022, navigation, the contracts pass, the LSP cursor and completion,
the derived-reference walk) then re-derived "is this a reference" from those variants.

Reproduced at `fb4c5957`: `aliases [1, 2]` on a `string_list` was E003; `aliases [t1]` made a false edge;
`persona ghost` and `persona "dev"` were silently nothing; a single reference to the wrong kind skipped E022;
`see_also "t1"` made no edge; a mixed list was E001 and E061; only the key `values` escaped E003 on an open kind;
`failure_mode.invariant inv` counted as no contract obligation (A010); the editor offered a definition for a string
list's bare word; and this repository's spec carried a dangling single reference nobody reported.

## Decision

- **D1. The parser reads syntax only.** One `FieldValue::List(Vec<ListItem>)`; a `ListItem` keeps its text, its token
  span (quotes included) and how it was written (`Written::{Bare, SchemeRef, Quoted, Literal}`). No field-name rule,
  no mixed-list error (E001 is for syntax).
- **D2. The field form reads what a value references.** `FieldForms::reading(kind, field)` gives a `Reading`
  (`Declared`, `Member` of an open-fields kind, `Unrecognized` (D11), or `Undeclared`); `Reading::references(entry)`
  is the one rule: a declared `reference` references its value, bare or quoted; a `reference_list` every item; a
  `string_list` only scheme ref IDs; other declared types, members and a field a loaded kind does not declare
  nothing (D11); a field of a kind no extension registers its bare words, its literal words and its scheme ref IDs
  (D5).
  The linker (E003, I004), E022, navigation, the contracts pass and the derived walk ask it; the editor asks
  `Reading::may_name`.
- **D3. Quoted ids count (02-U2).** A quoted id on a reference field is a reference like the bare word.
- **D4. A scheme ref ID in a `string_list` references its `ref` (02-U1).** No builtin change, no re-vendor.
- **D5. Undeclared fields keep the syntax reading, minus its bugs.** A list's bare words, its literal words (a word the
  parser tags as a number, a boolean or a date, which [ADR 0283](0283-a-name-may-hold-a-dash-and-a-dot-where-a-name-is-expected.md)
  lets a name be: `see [03]` names `03`) and its scheme ref IDs reference; its quoted items do not, so a mixed list's
  bare items do. Amended by D11: only where no declaration exists to compare with, a kind no extension registers
  (E024) or a project with no extensions; a loaded kind's undeclared field links nothing.
- **D6. An open-fields member references nothing.** The derived walk reads its bare list items as type names, as it
  read `values`; its list's field text joins with `, `.
- **D7. Link order.** W061 runs over every edge but a declared single reference's, which links after it
  (`single_references_are_not_in_cycles`).
- **D8. A list is written as its items' text.** An undeclared `[1, true]` exports `["1","true"]`.
- **D9. E022 stays at the entity**, though references now carry spans.
- **D10. The dangling `invariant wasm_extension_runtime_integrity`** in this repository's spec is deleted (02-U3).

## D11. A field its kind does not declare links nothing

Added 2026-12-08, the v1.8 close audit. `requirement TASK-01 { refs [gh.issue:42] }` under `@gsd/core` was W020
(`requirement` declares no `refs`) and still drew the edge `TASK-01 -refs-> gh.issue:42`: W012 stayed silent, and the
graph held a relationship no extension declares.

- `Reading::Unrecognized` is a field, or a typed block's member, that a loaded extension's closed kind does not
  declare: exactly W020's population, or E079 on a relation's other side. `FieldForms::reading` answers it when the
  field is neither declared nor a member of an open-fields kind and a loaded extension declares the kind;
  `reading_at` answers it for a member a declared block does not declare.
- It references nothing (`Reading::references` is empty), names nothing (`may_name` is false) and is stored as
  written. The linker, the finder (rename, the navigator's tokens, a delete's referrer scan), export, trace, the
  registry snapshot's `referenced`, the markdown emitter and W012 all read `Reading::references`, so they agree: no
  edge, no token, and a `ref` named only there is W012. A typed edit refuses the field as before (`unknown_field`),
  and the editor offers no ids in it.
- Scope, as the owner put the rule ("a field the source kind does not declare (it already gets W020) links nothing"):
  a kind no extension registers (E024) or a project with no extensions has no declaration to compare with, so
  `Undeclared` keeps D5's structural reading there.
- The reproduction is pinned by `a_ref_named_only_by_an_undeclared_field_is_unreferenced` (W020, one W012, no edge)
  and the positive control by `a_scheme_ref_id_on_a_string_list_links_its_ref` (a declared `string_list` links its
  ref, no W012). Commit f1ed5272b.

## Consequences

- Bare words on a `string_list` stop linking: false edges disappear and "unreferenced" infos may appear elsewhere.
- Single references are E003, E022 and contract obligations; quoted ids link or are E003.
- `GraphInputs.single_reference_fields`, `FieldValue::{ReferenceList, StringList, MixedList}`, `SpannedRef` and
  `ValueShape::{Strings, References, Mixed}` are deleted. Pre-release: no shim.

## Rejected

- Declare every `refs` field a `reference_list` with a `ref` target: a builtin change and a re-vendor, and `ref` is
  structural, so unresolved refs would be I004 naming a kind no extension provides.
- A `string_list` references nothing: `refs [gh.issue:42]` would stop linking and W012 would fire.
- Keeping `ReferenceList`/`StringList`/`MixedList` and coercing between them: `StringList` needs spans and lexemes
  anyway, so it converges on one list with three names.
- Including single references in W061 cycles: a behavior change nobody asked for.
- Keeping a W020 field's edge and silencing W012 for its refs (D11): the graph would hold a relationship no extension
  declares, and W012 and the graph would disagree.
- Dropping a W020 field's value from the graph build (D11): its value is still shown and edited; only what it links
  changes.
- Linking only a W020 field's scheme refs (D11): half a rule, which keeps the disagreement for every other word.

## What would reopen it

A field type whose references depend on more than its declared type and the written lexeme.
