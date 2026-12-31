//! Where entity IDs are written: an entity's declaration name, and each
//! reference (one edge of the graph) as the identifier token its field
//! holds.

use serde::Serialize;
use specforge_common::remedy::Data;
use specforge_common::shape::Shape;
use specforge_common::{SourceSpan, Sym};
use specforge_graph::field_form::spell;
use specforge_graph::{Node, SpecFile, WrittenToken, written_tokens};

use super::{Navigator, contains};
use crate::Refusal;
use crate::options::{Choice, OptionTable};
use crate::view::EntityField;
use specforge_parser::Entity;

/// Where an entity is declared: its whole block, and its name token.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Definition {
    pub id: Sym,
    pub kind: Sym,
    pub block: SourceSpan,
    /// The name where the parse read it, on whichever line of the header it is written; the block when the compile
    /// holds no parse or text of the file, the parse read no name, or the text does not spell the ID there (a stale
    /// text, a spec block's quoted name): [`Precision::Entity`].
    pub name: SourceSpan,
    pub precision: Precision,
}

/// One place an entity's ID is written: what a rename edits and an editor shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Token {
    /// The entity it names.
    pub target: Sym,
    pub span: SourceSpan,
    /// [`Precision::Entity`] when the compiled text does not spell the ID there (a stale or unread text, or a
    /// reference whose value has no bytes that spell its ID: an escape, a padded or multi-line triple-quoted string;
    /// ADR 0218).
    pub precision: Precision,
}

/// Which references of an entity a question asks for.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Direction {
    /// Other entities' references to it.
    #[default]
    Incoming,
    /// Its own references to other entities.
    Outgoing,
    Both,
}

/// `specforge.find_references`' `direction` (ADR 0027).
pub const DIRECTION: OptionTable<Direction> = OptionTable {
    argument: "direction",
    choices: &[
        Choice {
            name: "incoming",
            aliases: &[],
            help: "other entities' references to it",
            value: Direction::Incoming,
        },
        Choice {
            name: "outgoing",
            aliases: &[],
            help: "its own references to other entities",
            value: Direction::Outgoing,
        },
        Choice {
            name: "both",
            aliases: &[],
            help: "",
            value: Direction::Both,
        },
    ],
    default: Some(Direction::Incoming),
};

/// A references question: which direction, and whether the entity's own
/// declaration is among the answers.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ReferenceQuery {
    pub direction: Direction,
    pub include_declaration: bool,
}

/// What an occurrence of an ID is: the declaration, or a reference.
#[derive(Clone, Copy, PartialEq, Eq, Debug, PartialOrd, Ord, Serialize, Shape)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    Declaration,
    Reference,
}

/// `Token` when the span is the identifier as written; `Entity` when the compile holds no parse or text of the
/// file, the parse read no name, or the text does not spell the ID there (a stale text, a spec block's quoted
/// name, a reference whose value has no bytes that spell its ID: an escape, a padded or multi-line triple-quoted
/// string; ADR 0218), and the span falls back to the holder's block.
#[derive(Clone, Copy, PartialEq, Eq, Debug, PartialOrd, Ord, Serialize, Shape)]
#[serde(rename_all = "lowercase")]
pub enum Precision {
    Token,
    Entity,
}

/// One place an entity's ID is written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Occurrence {
    /// The entity whose text holds the occurrence.
    pub holder: Sym,
    /// The entity it names.
    pub target: Sym,
    /// The field (the edge's label); `None` for the declaration.
    pub field: Option<Sym>,
    pub role: Role,
    pub span: SourceSpan,
    pub precision: Precision,
}

impl Occurrence {
    /// The sort key: file, then position, then what it names.
    fn key(&self) -> (Sym, usize, usize, usize, usize, Sym, Sym, Role, Option<Sym>) {
        (
            self.span.file,
            self.span.start_line,
            self.span.start_col,
            self.span.end_line,
            self.span.end_col,
            self.holder,
            self.target,
            self.role,
            self.field,
        )
    }
}

/// The references of an entity as one document: what `specforge refs --format json` prints and
/// `specforge.find_references` replies (`McpReferenceResult`), the entity as asked, the direction asked for, and each
/// occurrence [`Navigator::references`] answers.
#[derive(Debug, Serialize, Shape)]
pub struct ReferenceLocations {
    pub entity_id: Data<String>,
    #[shape(names = DIRECTION)]
    pub direction: String,
    pub locations: Vec<ReferenceLocation>,
}

/// One occurrence of the entity's ID (`McpReferenceLocation`).
#[derive(Debug, Serialize, Shape)]
pub struct ReferenceLocation {
    pub referencing_entity_id: Data<String>,
    pub referenced_entity_id: Data<String>,
    /// The field naming the referenced entity; none for its declaration.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub field: Option<Data<String>>,
    pub role: Role,
    pub precision: Precision,
    pub source_span: SourceSpan,
}

impl ReferenceLocation {
    /// One occurrence as a location.
    pub fn of(occurrence: &Occurrence) -> Self {
        ReferenceLocation {
            referencing_entity_id: specforge_common::remedy::Data(occurrence.holder.to_string()),
            referenced_entity_id: specforge_common::remedy::Data(occurrence.target.to_string()),
            field: occurrence.field.as_ref().map(ToString::to_string).map(Data),
            role: occurrence.role,
            precision: occurrence.precision,
            source_span: occurrence.span.clone(),
        }
    }
}

/// Sort occurrences by (file, line, column) and drop repeats.
fn sorted(mut occurrences: Vec<Occurrence>) -> Vec<Occurrence> {
    occurrences.sort_by_key(Occurrence::key);
    occurrences.dedup();
    occurrences
}

impl Navigator<'_> {
    /// The entity's block and its name token.
    pub fn definition(&self, id: &str) -> Result<Definition, Refusal<EntityField>> {
        let node = self.view.entity(id, EntityField::EntityId)?.node;
        Ok(self.definition_of(node))
    }

    pub(crate) fn definition_of(&self, node: &Node) -> Definition {
        let block = node.source_span.clone();
        let written = node.name();
        let name = self
            .parsed_block(node)
            .and_then(|entity| entity.name_span.clone())
            .filter(|name| self.spelled(name, written));
        let (name, precision) = match name {
            Some(name) => (name, Precision::Token),
            None => (block.clone(), Precision::Entity),
        };
        Definition {
            id: node.id.raw,
            kind: node.kind.raw,
            block,
            name,
            precision,
        }
    }

    /// The span an outline selects: the name token, or, for a block whose name is written as a string (a `spec`
    /// block), that string; the block when the text spells neither. Never a rename's token (`definition_of`).
    pub(super) fn selected_name(&self, node: &Node) -> SourceSpan {
        let definition = self.definition_of(node);
        if definition.precision == Precision::Token {
            return definition.name;
        }
        let quoted = spell::quoted(node.id.raw.as_str());
        self.parsed_block(node)
            .and_then(|entity| entity.name_span.clone())
            .filter(|name| self.spelled(name, &quoted))
            .unwrap_or(definition.name)
    }

    /// The block `node` was built from: in the compile's parse of its file, the entity whose block is the node's (a
    /// duplicate declaration's loser is another block). `None` for a node no parse holds (a graph built by hand).
    ///
    /// shortcut: linear in the compile's files and in the file's blocks per question; index the parses by
    /// (file, block) if an outline of a file of ~2k blocks is slow.
    fn parsed_block(&self, node: &Node) -> Option<&Entity> {
        let file = node.source_span.file.as_str();
        let (_, parse) = self.view.project().parsed().find(|(key, _)| *key == file)?;
        parse.entities.iter().find(|e| e.span == node.source_span)
    }

    /// Whether the compiled text of `span`'s file spells `word` exactly there (ADR 0116 D1).
    pub(super) fn spelled(&self, span: &SourceSpan, word: &str) -> bool {
        self.text(span.file)
            .is_some_and(|text| text.spells(span, word))
    }

    /// The occurrences of `id`, sorted by (file, line, column): each token the graph's finder reads, once per block
    /// that holds it (`held_by`: an inherited reference once per block that takes it; a default no block takes and a `use`
    /// binding not at all), and the declaration when asked. A token the compiled text does not spell (a reference whose value has no
    /// bytes that spell its ID, ADR 0218, among them) is its holder's block with [`Precision::Entity`].
    pub fn references(
        &self,
        id: &str,
        query: ReferenceQuery,
    ) -> Result<Vec<Occurrence>, Refusal<EntityField>> {
        let node = self.view.entity(id, EntityField::EntityId)?.node;
        let id = node.id.raw;
        let incoming = matches!(query.direction, Direction::Incoming | Direction::Both);
        let outgoing = matches!(query.direction, Direction::Outgoing | Direction::Both);
        let graph = self.view.graph();
        let mut occurrences = Vec::new();
        for token in self.written() {
            let named = incoming && token.target == id;
            let holders = token
                .held_by
                .iter()
                .filter(|&&holder| named || (outgoing && holder == id));
            // Spelled once a holder is wanted: most tokens name neither end of the question.
            let mut shown = None;
            for &holder in holders {
                let Some(block) = graph.node(holder.as_str()) else {
                    continue;
                };
                let shown = shown.get_or_insert_with(|| self.token(token));
                occurrences.push(Occurrence {
                    holder,
                    target: token.target,
                    field: Some(token.field),
                    role: Role::Reference,
                    span: match shown.precision {
                        Precision::Token => shown.span.clone(),
                        Precision::Entity => block.source_span.clone(),
                    },
                    precision: shown.precision,
                });
            }
        }
        if query.include_declaration {
            occurrences.push(self.declaration(node));
        }
        Ok(sorted(occurrences))
    }

    /// [`Self::references`] of `id` as its document, for every surface: the entity as asked, the direction's name,
    /// and a location per occurrence. An entity the graph lacks is `view::not_found` (E003).
    pub fn reference_locations(
        &self,
        id: &str,
        query: ReferenceQuery,
    ) -> Result<ReferenceLocations, Refusal<EntityField>> {
        let occurrences = self.references(id, query)?;
        Ok(ReferenceLocations {
            entity_id: specforge_common::remedy::Data(id.to_string()),
            direction: DIRECTION.name_of(query.direction).to_string(),
            locations: occurrences.iter().map(ReferenceLocation::of).collect(),
        })
    }

    /// Every written token that names `id`, once each, sorted by (file, line, column): each reference the graph's
    /// finder reads in the compiled parses (`specforge_graph::written_tokens`, ADR 0163), a `defaults` entry no block
    /// takes and a `use` binding's imported name included, and its declaration's name when `include_declaration`. What a rename edits and an editor
    /// shows; who holds each reference is [`Self::references`]' answer.
    pub fn tokens(
        &self,
        id: &str,
        include_declaration: bool,
    ) -> Result<Vec<Token>, Refusal<EntityField>> {
        let node = self.view.entity(id, EntityField::EntityId)?.node;
        let mut tokens: Vec<Token> = self
            .written()
            .iter()
            .filter(|t| t.target == node.id.raw)
            .map(|t| self.token(t))
            .collect();
        if include_declaration {
            let definition = self.definition_of(node);
            tokens.push(Token {
                target: node.id.raw,
                span: definition.name,
                precision: definition.precision,
            });
        }
        sort_tokens(&mut tokens);
        Ok(tokens)
    }

    /// Every written token of the compile, grouped by the entity it names, each group what [`Self::tokens`] answers
    /// for that entity without its declaration. For a caller that reads many entities.
    pub fn tokens_by_target(&self) -> std::collections::HashMap<String, Vec<Token>> {
        let mut groups: std::collections::HashMap<String, Vec<Token>> = Default::default();
        for t in self.written() {
            groups
                .entry(t.target.as_str().to_string())
                .or_default()
                .push(self.token(t));
        }
        for tokens in groups.values_mut() {
            sort_tokens(tokens);
        }
        groups
    }

    /// The tokens the graph's finder reads in every compiled parse that name an entity of the graph, in the parses'
    /// order: read once per navigator, so a caller that asks about many entities scans the project once.
    fn written(&self) -> &[WrittenToken] {
        self.written.get_or_init(|| {
            self.view
                .project()
                .parsed()
                .flat_map(|(_, file)| self.found(file))
                .collect()
        })
    }

    /// The tokens the graph's finder reads in `file` (a compiled parse) that name an entity of the graph.
    fn found(&self, file: &SpecFile) -> Vec<WrittenToken> {
        let graph = self.view.graph();
        let inputs = self.view.registries().graph_inputs();
        let mut tokens = written_tokens(file, inputs, graph.scopes());
        tokens.retain(|t| graph.scopes().contains(t.target.as_str()));
        tokens
    }

    /// `token`'s span as a [`Token`]: [`Precision::Entity`] when the compiled text does not spell its target there.
    fn token(&self, token: &WrittenToken) -> Token {
        // A path is written one name at a time: the text at the span spells the entity's name, not its path.
        let name = self.view.graph().scopes().name(token.target);
        let spelled = self.spelled(&token.span, name);
        Token {
            target: token.target,
            span: token.span.clone(),
            precision: if spelled {
                Precision::Token
            } else {
                Precision::Entity
            },
        }
    }

    /// The declaration of `node`, as an occurrence.
    fn declaration(&self, node: &Node) -> Occurrence {
        let definition = self.definition_of(node);
        Occurrence {
            holder: node.id.raw,
            target: node.id.raw,
            field: None,
            role: Role::Declaration,
            span: definition.name,
            precision: definition.precision,
        }
    }

    /// The token (declaration or reference) whose span holds the byte position (1-based `line` and `col` of `file`;
    /// the position just past a token's end counts): each declaration of a node of the file, then each token the
    /// graph's finder reads in the file's compiled parse (a default no block takes, a `use` binding's imported name and a duplicate declaration's
    /// references included). What prepareRename and a precise "go to" read. Only tokens as written answer.
    pub fn occurrence_at(&self, file: &str, line: usize, col: usize) -> Option<Token> {
        let at = SourceSpan {
            file: Sym::new(file),
            start_line: line,
            start_col: col,
            end_line: line,
            end_col: col,
        };
        let declarations = self
            .view
            .graph()
            .nodes_in_file(file)
            .into_iter()
            .map(|node| {
                let definition = self.definition_of(node);
                Token {
                    target: node.id.raw,
                    span: definition.name,
                    precision: definition.precision,
                }
            });
        let parsed = self
            .view
            .project()
            .parsed()
            .find(|(key, _)| *key == file)
            .map(|(_, parse)| parse);
        let references = parsed
            .into_iter()
            .flat_map(|parse| self.found(parse))
            .map(|t| self.token(&t));
        declarations
            .chain(references)
            .find(|t| t.precision == Precision::Token && contains(&t.span, &at))
    }
}

impl Navigator<'_> {
    /// The name a fact holds where its source writes it (`Fact.named_at`, ADR 0346) whose span in `file`, a source file
    /// the fact is placed in, holds the byte position (1-based `line` and `col`; just past the end counts): the
    /// innermost. A value spanned at its fact's own place (no name place recorded) is no name written there. What the
    /// language server answers on in a source file (ADR 0349 D8).
    pub fn source_token_at(&self, file: &str, line: usize, col: usize) -> Option<Token> {
        let at = SourceSpan {
            file: Sym::new(file),
            start_line: line,
            start_col: col,
            end_line: line,
            end_col: col,
        };
        let graph = self.view.graph();
        let placed_at_fact = |token: &WrittenToken| {
            token.held_by.iter().any(|holder| {
                graph
                    .node(holder.as_str())
                    .is_some_and(|node| node.located.contains(&token.span))
            })
        };
        self.written()
            .iter()
            .filter(|t| t.span.file.as_str() == file && contains(&t.span, &at))
            .filter(|t| !placed_at_fact(t))
            .min_by_key(|t| (t.span.end_line - t.span.start_line, t.span.end_col))
            .map(|t| Token {
                target: t.target,
                span: t.span.clone(),
                precision: Precision::Token,
            })
    }

    /// The references from inside a located fact placed in source file `file` at the byte position (1-based `line`
    /// and `col`), the innermost fact whose place holds it (ADR 0349 D8): where a `.spec` writes the fact's id, and
    /// the name of each entity it is anchored to, by file and position, once each. `None` when no located fact's
    /// place holds the position. What the language server answers references with in a source file.
    pub fn fact_references_at(
        &self,
        file: &str,
        line: usize,
        col: usize,
    ) -> Option<Vec<SourceSpan>> {
        let at = SourceSpan {
            file: Sym::new(file),
            start_line: line,
            start_col: col,
            end_line: line,
            end_col: col,
        };
        let kinds = self.view.registries().kinds();
        let fact = self
            .view
            .graph()
            .nodes()
            .into_iter()
            .filter(|node| kinds.is_collected(node.kind.raw.as_str()))
            .filter_map(|node| {
                let place = node.located.iter().find(|place| contains(place, &at))?;
                Some((node, place.end_line - place.start_line))
            })
            .min_by_key(|(_, lines)| *lines)?
            .0;
        let id = fact.id.raw.as_str();
        let mut spans: Vec<SourceSpan> = self
            .tokens(id, false)
            .unwrap_or_default()
            .into_iter()
            .map(|token| token.span)
            .collect();
        for edge in super::anchors_in(&self.view).of_fact(id) {
            if let Ok(definition) = self.definition(edge.entity.id.raw.as_str()) {
                spans.push(definition.name);
            }
        }
        spans.sort_by_key(|s| (s.file, s.start_line, s.start_col));
        spans.dedup();
        Some(spans)
    }
}

/// `tokens` sorted by (file, line, column) and deduplicated.
fn sort_tokens(tokens: &mut Vec<Token>) {
    tokens.sort_by_key(|t| {
        (
            t.span.file,
            t.span.start_line,
            t.span.start_col,
            t.span.end_line,
            t.span.end_col,
        )
    });
    tokens.dedup();
}
