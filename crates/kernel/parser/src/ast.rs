use serde::Serialize;
use specforge_common::{Diagnostic, SourceSpan, Sym, codes};

use crate::expr::SpannedExpr;
use crate::format_version::FormatVersion;

#[derive(Debug, Clone)]
pub struct SpecFile {
    pub path: Sym,
    pub imports: Vec<ImportDeclaration>,
    pub entities: Vec<Entity>,
    pub errors: Vec<ParseError>,
    /// The format version the file's `// specforge-format:` header declares;
    /// the current version when it has none.
    pub format_version: FormatVersion,
    /// What that header reports: I007 for an older version, E019 for a newer
    /// or unreadable one, spanned on the header line. The graph build
    /// reports them with the rest of the file's diagnostics.
    pub format_diagnostics: Vec<Diagnostic>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub enum ImportKind {
    Full,
    Selective,
    Namespace,
}

/// One `A` or `A as B` of a selective import.
#[derive(Debug, Clone, Serialize)]
pub struct ImportBinding {
    /// The imported name: the entity it names, wherever it is declared (references resolve without `use`).
    pub name: String,
    /// What `as` names it here: nothing resolves it (an alias written in a field is E003).
    pub alias: Option<String>,
    /// The whole binding, its alias included: what a delete removes.
    pub span: SourceSpan,
    /// The imported name as written: the binding's written token (ADR 0233).
    pub name_span: SourceSpan,
}

#[derive(Debug, Clone, Serialize)]
pub struct ImportDeclaration {
    pub path: Sym,
    pub kind: ImportKind,
    pub bindings: Option<Vec<ImportBinding>>,
    pub namespace: Option<String>,
    pub is_pub: bool,
    pub span: SourceSpan,
    /// Where the statement's doc comment is written, by the rule of [`Entity::doc_span`]: the whole-line `//`
    /// comments directly above it, no blank line between, the format header never one. `None` when none stands
    /// there. The parse's only: a removed statement takes it (ADR 0274); no comment reaches the graph (ADR 0202).
    #[serde(skip)]
    pub doc_span: Option<SourceSpan>,
}

#[derive(Debug, Clone)]
pub struct Entity {
    pub kind: EntityKind,
    pub id: EntityId,
    pub title: Option<String>,
    /// Where the title is written, its quotes included, on whichever line of the header. A spec block's title is its
    /// name, so this is its name's span. `None` when the header writes no title.
    pub title_span: Option<SourceSpan>,
    pub fields: FieldMap,
    pub span: SourceSpan,
    /// Where the name is written (an entity's, union's or define's identifier; a scheme ref's ID; a spec block's
    /// string, its quotes included). `None` when the parse read no name (a block the grammar recovered from).
    pub name_span: Option<SourceSpan>,
    /// `method name(param: Type) -> Ret` members (ports define their
    /// interfaces this way). Empty for kinds that never declare methods.
    pub methods: Vec<MethodDecl>,
    /// `verify [kind] "text"` statements, in declaration order (ADR 0002,
    /// ADR 0094).
    pub obligations: Vec<VerifyStatement>,
    /// Where each of [`Self::obligations`] is written, from `verify` to its text's closing quote: one span per
    /// statement, in the same order. An entry named `verify` inside a block field is a field (the grammar's
    /// `nested_block`), never a statement. The parse's only: the graph's node keeps no position of a statement
    /// (ADR 0187 D5, amended).
    pub obligation_spans: Vec<SourceSpan>,
    /// `verdict <rule> <outcome> { … }` statements, in declaration order (ADR 0290): a judged rule's verdict, an
    /// entity's own member as `verify` is, never a field.
    pub verdicts: Vec<VerdictMember>,
    /// Where the block's doc comment is written: the run of whole-line `//` comments directly above the block's
    /// first line, no blank line between, from the first comment's start to the last one's end. A comment ending
    /// the line of the item above trails that item, and the format header is never one (ADR 0095's placement rule).
    /// `None` when no such comment stands there. The parse's only: no comment reaches the graph (ADR 0148, ADR 0202).
    pub doc_span: Option<SourceSpan>,
    /// Where each whole-line `//` comment of the block's body is written, nested block fields' included, in source
    /// order. A comment on the row where the item before it ends (a member, a nested block's or the block's opening
    /// brace) trails that item and is not one; a `//` inside a string is no comment. Read through
    /// [`Self::comments_above`]. The parse's only: no comment reaches the graph (ADR 0148, ADR 0202, ADR 0248).
    pub body_comments: Vec<SourceSpan>,
    /// Where each comment of the block's body that ends the row of the item before it is written: one trailing a
    /// member (after its value and its annotations), an entry of a nested block field, or an opening brace. In source
    /// order. Read through [`Self::trailing_comment`]. The parse's only: no comment reaches the graph (ADR 0267).
    pub trailing_comments: Vec<SourceSpan>,
    /// Where each comment inside a member's value is written: a list's (its items' comments, own-line or not), an
    /// expression group's; never a nested block field's members' (those are [`Self::body_comments`] and
    /// [`Self::trailing_comments`]) nor one between a key and its value. In source order. Read through
    /// [`Self::holds_comment`]. The parse's only (ADR 0267).
    pub value_comments: Vec<SourceSpan>,
    /// Where a collected fact is written in source, once per place (ADR 0346 D3): its `span` stays its store's, which
    /// is what identifies a fact. Empty for a parsed block. The parser never sets it: a `SpecFile` is the graph
    /// build's one input, which the parser makes of a `.spec` file and the session makes of a fact store, and the graph
    /// keeps it on the node (`Node.located`); a second input type for facts would be a second path into the graph.
    pub located: Vec<SourceSpan>,
}

/// One `method` member of an entity body.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct MethodDecl {
    pub name: String,
    /// Where `name` is written; never serialized (a written form has no positions).
    #[serde(skip)]
    pub name_span: Option<SourceSpan>,
    pub params: Vec<Parameter>,
    /// The return type in its one spelling ([`crate::lex::type_spelling`]), whatever its layout.
    pub returns: Option<String>,
    /// Where `returns` is written; never serialized (a written form has no positions).
    #[serde(skip)]
    pub returns_span: Option<SourceSpan>,
    /// Where each lexeme of `returns` is written, in order; never serialized.
    #[serde(skip)]
    pub returns_lexemes: Vec<SourceSpan>,
    pub span: SourceSpan,
}

/// One parameter of a [`MethodDecl`].
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Parameter {
    pub name: String,
    /// The type in its one spelling ([`crate::lex::type_spelling`]), whatever its layout.
    pub ty: String,
    /// Where `ty` is written; never serialized.
    #[serde(skip)]
    pub ty_span: Option<SourceSpan>,
    /// Where each lexeme of `ty` is written, in order; never serialized.
    #[serde(skip)]
    pub ty_lexemes: Vec<SourceSpan>,
    /// Declared `name?: Type`.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub optional: bool,
    /// `@name` annotations after the type (`id: EntityId @optional`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub annotations: Vec<Annotation>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
pub struct EntityKind {
    pub raw: Sym,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
pub struct EntityId {
    pub raw: Sym,
}

#[derive(Debug, Clone, PartialEq)]
pub struct FieldMap {
    entries: Vec<FieldEntry>,
}

impl Default for FieldMap {
    fn default() -> Self {
        Self::new()
    }
}

impl FieldMap {
    pub fn new() -> Self {
        Self {
            entries: Vec::new(),
        }
    }

    pub fn push(&mut self, key: Sym, value: FieldValue) {
        self.entries.push(FieldEntry {
            key,
            value,
            annotations: Vec::new(),
            value_span: None,
            value_lexemes: Vec::new(),
        });
    }

    /// Append an entry as is, keeping its value span.
    pub fn push_entry(&mut self, entry: FieldEntry) {
        self.entries.push(entry);
    }

    /// The entry of `key` a reader reads: its first (ADR 0215).
    pub fn entry(&self, key: &str) -> Option<&FieldEntry> {
        // C3-10: intern the query once, then compare interned symbols
        // (u32 eq) per entry — previously every entry's key was resolved
        // to &str for a full string compare.
        let key_sym = Sym::new(key);
        self.entries.iter().find(|e| e.key == key_sym)
    }

    pub fn get(&self, key: &str) -> Option<&FieldValue> {
        self.entry(key).map(|e| &e.value)
    }

    /// This map with each key's first entry only, a block value's own map likewise: what the graph stores
    /// (ADR 0215).
    pub fn first_of_each_key(&self) -> FieldMap {
        let mut seen: Vec<Sym> = Vec::new();
        let mut out = FieldMap::new();
        for entry in &self.entries {
            if seen.contains(&entry.key) {
                continue;
            }
            seen.push(entry.key);
            let mut kept = entry.clone();
            match &entry.value {
                FieldValue::Block(inner) => {
                    kept.value = FieldValue::Block(inner.first_of_each_key());
                }
                FieldValue::Blocks(items) => {
                    kept.value = FieldValue::Blocks(
                        items
                            .iter()
                            .map(|item| BlockItem {
                                fields: item.fields.first_of_each_key(),
                                span: item.span.clone(),
                            })
                            .collect(),
                    );
                }
                _ => {}
            }
            out.push_entry(kept);
        }
        out
    }

    /// Each later entry of a key, in written order, inside the first entry of a block field too (a later entry is
    /// dropped whole, so its own inner repeats are not listed).
    pub fn repeats(&self) -> Vec<Repeat<'_>> {
        let mut out = Vec::new();
        self.collect_repeats("", &mut out);
        out
    }

    fn collect_repeats<'m>(&'m self, prefix: &str, out: &mut Vec<Repeat<'m>>) {
        let mut firsts: Vec<&'m FieldEntry> = Vec::new();
        for entry in &self.entries {
            let path = format!("{prefix}{}", entry.key);
            match firsts.iter().find(|f| f.key == entry.key) {
                Some(first) => out.push(Repeat {
                    path,
                    first,
                    later: entry,
                }),
                None => {
                    firsts.push(entry);
                    match &entry.value {
                        FieldValue::Block(inner) => {
                            inner.collect_repeats(&format!("{path}."), out);
                        }
                        FieldValue::Blocks(items) => {
                            for (i, item) in items.iter().enumerate() {
                                item.fields.collect_repeats(&format!("{path}[{i}]."), out);
                            }
                        }
                        _ => {}
                    }
                }
            }
        }
    }

    /// Whether the block these fields were read from is a union (`kind name "Title" = a | b`) rather than braced
    /// (`{ ... }`): it holds the parser's own variant list. Decided by the body's syntax, never by a field's name: a
    /// braced block's member named `variants` is a field like any other, and so is a type union written as a
    /// member's value (`variants a | b`, a [`FieldValue::TypeUnion`]). The registry's union exemption and the typed
    /// edits read it (ADR 0219).
    pub fn is_union(&self) -> bool {
        self.entries
            .iter()
            .any(|e| matches!(e.value, FieldValue::VariantList(_)))
    }

    pub fn entries(&self) -> &[FieldEntry] {
        &self.entries
    }

    /// The entries, for passes that rewrite values in place (the semantic
    /// phase coerces values to their declared field types).
    pub fn entries_mut(&mut self) -> &mut [FieldEntry] {
        &mut self.entries
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Annotation {
    pub name: String,
    pub value: Option<String>,
}

/// A later entry of a key its map already holds (ADR 0215): `path` is its key, or `outer.key` inside the first
/// entry of a block field, at any depth; `first` is the entry the key keeps.
#[derive(Debug, Clone, PartialEq)]
pub struct Repeat<'m> {
    pub path: String,
    pub first: &'m FieldEntry,
    pub later: &'m FieldEntry,
}

#[derive(Debug, Clone, PartialEq)]
pub struct FieldEntry {
    pub key: Sym,
    pub value: FieldValue,
    pub annotations: Vec<Annotation>,
    /// Where the value is written, so diagnostics about the value (E061)
    /// point at it rather than at the whole entity.
    pub value_span: Option<SourceSpan>,
    /// Where each lexeme of an array type's spelling (`Result<A, B>[]`) is written, so a name in a type
    /// written across lines is placed where it is written; empty for every other value.
    pub value_lexemes: Vec<SourceSpan>,
}

/// One item of a list as written: its text, the exact source span of its
/// token (quotes included), and how it was written. What the item
/// references is its field's reading, never decided here
/// (`specforge_graph::Reading::references`).
#[derive(Debug, Clone, PartialEq)]
pub struct ListItem {
    /// The item's text; a quoted item's is its unquoted content.
    pub text: String,
    pub span: SourceSpan,
    pub written: Written,
}

/// One member of a union as written: a union field's (`kind Open | "none"`) or a union body's
/// (`type Kind = A | B`). `text` is what the value held before members kept positions: a union
/// field's quoted member keeps its quotes, a union body's string variant does not; `written` says
/// which it was either way.
#[derive(Debug, Clone, PartialEq)]
pub struct TypeMember {
    pub text: String,
    pub span: SourceSpan,
    pub written: Written,
    /// Where each lexeme of a union field's type member is written (its `text` is a spelling); empty for a
    /// quoted member and a union body's variant, whose text is one token.
    pub lexemes: Vec<SourceSpan>,
}

impl PartialEq<&str> for TypeMember {
    fn eq(&self, other: &&str) -> bool {
        self.text == *other
    }
}

impl PartialEq<String> for TypeMember {
    fn eq(&self, other: &String) -> bool {
        &self.text == other
    }
}

/// How a list item was written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Written {
    /// A bare word: `alpha`.
    Bare,
    /// A scheme reference ID: `gh.issue:7`.
    SchemeRef,
    /// A quoted string: `"alpha"`.
    Quoted,
    /// An integer or `true` / `false`.
    Literal,
}

/// The field the parser gives a union body (`type X = a | b`) its variants
/// under. The name is the parser's own, not the user's: a field the user
/// writes as `values [a, b]` is a [`FieldValue::List`], under its own key, and
/// is not a union.
pub const UNION_VARIANTS_FIELD: &str = "variants";

/// The field of a scheme reference (`ref jira.issue:PROJ-1 "…"`, kind
/// [`specforge_common::structural::REF`]) holding its scheme (`jira`). The
/// name is the parser's own: no extension declares it.
pub const REF_SCHEME_FIELD: &str = "scheme";

/// One `{ … }` of a block list: its fields as written and the span of its braces.
#[derive(Debug, Clone, PartialEq)]
pub struct BlockItem {
    pub fields: FieldMap,
    pub span: SourceSpan,
}

#[derive(Debug, Clone, PartialEq)]
pub enum FieldValue {
    String(String),
    /// `[a, "b", 1, gh.issue:7]` as written: each item keeps its text, span
    /// and how it was written. What it references is its field's reading
    /// (`specforge_graph::Reading::references`), never decided here.
    List(Vec<ListItem>),
    /// A union body's variants (`type X = a | b`), under
    /// [`UNION_VARIANTS_FIELD`] only; [`FieldMap::is_union`] reads it.
    VariantList(Vec<TypeMember>),
    Block(FieldMap),
    /// `[ { … } { … } ]` (ADR 0285): a list of blocks, each with its own fields and span.
    Blocks(Vec<BlockItem>),
    /// First-class formal expressions: `metric expr { a < 10ms, b > 5 }`.
    /// Spans are absolute file positions.
    Expression(Vec<SpannedExpr>),
    /// Union-typed field declaration value: `query_scope string | string[]`.
    /// Each element is the declared type in its one spelling ([`crate::lex::type_spelling`]), whatever its
    /// layout; a quoted member as written.
    TypeUnion(Vec<TypeMember>),
    Integer(i64),
    /// An exact decimal (ADR 0361): a canonical decimal word the parser tags (`1.5`, `-0.25`), or the decimal a
    /// `number` field read from its word (`1.50`, `1.5e3`).
    Number(specforge_protocol_types::Decimal),
    Boolean(bool),
    Date(String),
    /// A bare word, a reference path, or an array type (`Result<A, B>[]`) in its one spelling
    /// ([`crate::lex::type_spelling`]).
    Identifier(String),
}

/// One `verdict <rule> <outcome> { … }` statement of an entity's body (ADR 0290), as written: the rule's text (a
/// word or a path, as the grammar's `rule`), the outcome, and the members of its block, unread. Reading them is the
/// graph's (`specforge_graph::verdict`).
#[derive(Debug, Clone, PartialEq)]
pub struct VerdictMember {
    pub rule: String,
    /// Where the rule is written.
    pub rule_span: SourceSpan,
    pub outcome: String,
    /// Where the outcome is written.
    pub outcome_span: SourceSpan,
    /// The block's members, as `{ … }` of a field reads them.
    pub body: FieldMap,
    /// From `verdict` to the block's closing brace.
    pub span: SourceSpan,
}

#[derive(Debug, Clone, PartialEq)]
pub struct VerifyStatement {
    pub kind: String,
    pub description: String,
}

/// What the parse could not read: a syntax error (E001) unless it says otherwise, at `span`.
#[derive(Debug, Clone)]
pub struct ParseError {
    pub code: specforge_common::Code,
    pub message: String,
    pub span: SourceSpan,
    pub suggestion: Option<String>,
}

impl ParseError {
    /// A syntax error (E001) saying `message` at `span`.
    pub fn syntax(message: impl Into<String>, span: SourceSpan) -> Self {
        ParseError {
            code: codes::E001,
            message: message.into(),
            span,
            suggestion: None,
        }
    }
}

impl From<&ParseError> for specforge_common::Diagnostic {
    fn from(err: &ParseError) -> Self {
        let diagnostic =
            specforge_common::Diagnostic::new(err.code, &err.message).with_span(err.span.clone());
        match &err.suggestion {
            Some(suggestion) => diagnostic.with_suggestion(suggestion),
            None => diagnostic,
        }
    }
}
