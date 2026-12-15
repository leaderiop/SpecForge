//! Every answer the server gives a request, decided synchronously over the
//! LSP state: the open documents, the project as last compiled (the
//! session, or a copy of it while it is out for an update), the
//! diagnostics last published and what the client declared. The backend
//! takes the state's read lock, calls one of these and returns what it
//! answers; it decides nothing (ADR 0023).

use specforge_common::Sym;
use specforge_graph::VerdictJson;
use specforge_ops::authoring::fix::{self, FixQuery, Offer};
use specforge_ops::authoring::format;
use specforge_ops::read::navigate::{EntityQuery, MatchScope, Navigator, find_entities, outline};
use specforge_ops::read::trace::route_traces;
use specforge_project::RuntimeSource;
use std::collections::BTreeMap;
use std::sync::Arc;
use tower_lsp::jsonrpc::{Error, ErrorCode};
use tower_lsp::lsp_types::{
    CodeAction, CodeActionOrCommand, CodeActionResponse, CodeLens, Command, CompletionResponse,
    DocumentSymbolResponse, FormattingOptions, GotoDefinitionResponse, Hover, HoverContents,
    Location, LocationLink, MarkupContent, MarkupKind, Position, PrepareRenameResponse, Range,
    SemanticTokens, SemanticTokensResult, SymbolInformation, TextEdit, Url, WorkspaceEdit,
};

use crate::document::{LineIndex, Target};
use crate::files::Findings;
use crate::navigation::{
    Compiled, EditorText, Unplaced, code_action_kind, fix_to_code_action,
    outline_to_document_symbols, symbol_kind_from_entity,
};
use crate::publish::diagnostic_to_lsp;
use crate::{LspState, hover};

pub use crate::client_support::ClientSupport;

/// A request refused because the editor's buffer is not the text the
/// project was compiled from (LSP's `ContentModified`, -32801): the answer
/// would be computed on a text the editor no longer has.
fn content_modified(file: &str) -> Error {
    Error {
        code: ErrorCode::ServerError(-32801),
        // Text the editor shows a person: the display door (D-26).
        message: crate::display::held_lines(&format!(
            "{file} changed since the project was compiled; try again"
        ))
        .into(),
        data: None,
    }
}

/// Whether a rename may be asked from the open document `file` (ADR 0023 D7): yes while it is the
/// compiled text; while its compile is still to come, `ContentModified` (the client tries again); a
/// document the project does not build has nothing that renames, and no compile will give it any:
/// `Ok(false)`, answered as no rename.
fn renames_in(compiled: &Compiled, file: &str) -> tower_lsp::jsonrpc::Result<bool> {
    match compiled.editor_text(file) {
        EditorText::Compiled => Ok(true),
        EditorText::Changed => Err(content_modified(file)),
        EditorText::Unbuilt => Ok(false),
    }
}

/// The entity the cursor at `position` of the open document `key` names
/// ([`Compiled::target`]): what references and rename act on.
pub(crate) fn entity_under_cursor(
    compiled: &Compiled,
    key: &str,
    position: Position,
) -> Option<Sym> {
    match compiled.target(key, position)? {
        Target::Entity { id, .. } => Some(id),
        _ => None,
    }
}

/// The hover at `position` of the open document `uri`: the published
/// diagnostics under it whose range is a position in the editor's text
/// (`Compiled::range`) explained from the code book, then what the cursor names: an entity's
/// facts (the inspect read view reporting what was published; while the
/// project rebuilds, the last complete compile's coverage) or a field's help. Sections are
/// joined by a rule. `None` for a document that is not open or a position
/// with neither.
pub fn hover(state: &LspState, uri: &Url, position: Position) -> Option<Hover> {
    if crate::config_document::is_config(state, uri) {
        return crate::config_document::hover(state, uri, position);
    }
    let key = state.key_of(uri);
    let files = state.files();
    let doc = files.document(&key)?;
    let compiled = Compiled::new(state);
    // The compile's diagnostics are positions in the text it read: under the cursor only where the
    // editor's text is that text (`Compiled::range`).
    let mut shown = hover::diagnostics_at(
        files.compile_diagnostics(&key),
        |span| compiled.range(span),
        position,
    );
    // The formatter's findings are positions in the buffer it formatted, which is this one.
    shown.extend(hover::diagnostics_at(
        files.formatter_diagnostics(&key),
        |span| Some(doc.index().range(span)),
        position,
    ));
    let published: Vec<specforge_common::Diagnostic> = files.published().cloned().collect();
    let about = match compiled.target(&key, position) {
        Some(Target::Entity { id, .. }) => {
            let view = state.view().reporting(&published);
            specforge_ops::read::inspect::inspect(&view, id.as_str())
                .ok()
                .map(|facts| {
                    let coverage = specforge_ops::read::inspect::coverage(&facts);
                    // The word a one-line span holds in the buffer, where the buffer is the compiled text.
                    let written = |span: &specforge_common::SourceSpan| {
                        compiled.range(span)?;
                        let line = files
                            .document(span.file.as_str())?
                            .text()
                            .lines()
                            .nth(span.start_line.checked_sub(1)?)?;
                        (span.start_line == span.end_line)
                            .then(|| line.get(span.start_col - 1..span.end_col - 1))
                            .flatten()
                            .map(str::to_string)
                    };
                    let thread = route_traces(&view, [id.as_str()]).pop();
                    hover::entity(
                        &facts,
                        &coverage,
                        thread.as_ref(),
                        &shown,
                        state.registries().codes(),
                        &written,
                    )
                })
        }
        Some(Target::Field { kind, field }) => {
            let registered = state.registries().checks();
            let checks =
                hover::checks_line(registered.on(&kind, &field), registered.gate(&kind, &field));
            hover::hover_field_info(&field, &kind, state.field_registry()).map(
                |info| match checks {
                    Some(checks) => format!("{info}  \n{checks}"),
                    None => info,
                },
            )
        }
        Some(Target::Import { .. }) | None => None,
    };
    let about = match (crate::checked_value::hover(state, uri, position), about) {
        (Some(checked), Some(about)) => Some(format!("{checked}{}{about}", hover::SECTION)),
        (checked, about) => checked.or(about),
    };
    let value = match (
        hover::diagnostics(&shown, state.registries().codes()),
        about,
    ) {
        (Some(diagnostics), Some(about)) => format!("{diagnostics}{}{about}", hover::SECTION),
        (diagnostics, about) => diagnostics.or(about)?,
    };
    Some(Hover {
        contents: HoverContents::Markup(MarkupContent {
            kind: MarkupKind::Markdown,
            value,
        }),
        range: None,
    })
}

/// What completes at the cursor (ADR 0023 D6).
pub fn completion(state: &LspState, uri: &Url, position: Position) -> Option<CompletionResponse> {
    if crate::config_document::is_config(state, uri) {
        return crate::config_document::completion(state, uri, position);
    }
    let cursor = state.document(uri)?.at(position)?;
    let file = crate::uri::file_path(uri);
    let place = file
        .as_deref()
        .map_or(format::Place::Detached, format::Place::File);
    let items =
        crate::completion::items(&cursor, state.client().insert_replace, &state.view(), place);
    Some(CompletionResponse::Array(items))
}

/// Where what the cursor names is declared: a `use` path's file (its
/// start), an entity's block with its name selected as a `LocationLink` for
/// a client declaring links, else a `Location` at its name; a located fact's
/// place in its source file (ADR 0349 D8), the whole place selected. `None` when its
/// file's editor text is not the compiled text.
pub fn definition(
    state: &LspState,
    uri: &Url,
    position: Position,
) -> Option<GotoDefinitionResponse> {
    let compiled = Compiled::new(state);
    let key = state.key_of(uri);
    match compiled.target(&key, position) {
        Some(Target::Import { path }) => {
            // Detached: the compile resolves no import (ADR 0047 D4).
            state.view().root()?;
            // The source the compile resolves the import to, from its
            // first line: no text needed.
            let sources = state.source_keys();
            let target = specforge_resolver::import_target(
                &sources,
                state.environment().sources().prefix(),
                &key,
                &path,
            )?;
            Some(GotoDefinitionResponse::Scalar(Location {
                uri: compiled.uri(target),
                range: Range::default(),
            }))
        }
        Some(Target::Entity { id, origin }) => {
            let mut definition = compiled.navigator().definition(id.as_str()).ok()?;
            if let Some(place) = state
                .graph()
                .node(id.as_str())
                .and_then(|n| n.located.first())
            {
                (definition.block, definition.name) = (place.clone(), place.clone());
            }
            // A definition in a file whose editor text is not the compiled text is not answered
            // (no range of it is honest).
            if state.client().definition_links {
                let (target_range, target_selection_range) = (
                    compiled.range(&definition.block)?,
                    compiled.range(&definition.name)?,
                );
                return Some(GotoDefinitionResponse::Link(vec![LocationLink {
                    origin_selection_range: Some(origin),
                    target_uri: compiled.uri(definition.block.file.as_str()),
                    target_range,
                    target_selection_range,
                }]));
            }
            compiled
                .location(&definition.name)
                .map(GotoDefinitionResponse::Scalar)
        }
        _ => None,
    }
}

/// The source places of the anchors of the entity the cursor names (ADR 0349 D8): each located fact an edge links
/// it to, at its first place, once each, by file and line; one whose file's text is not the one collected is left
/// out. `None` when none.
pub fn implementation(
    state: &LspState,
    uri: &Url,
    position: Position,
) -> Option<tower_lsp::lsp_types::request::GotoImplementationResponse> {
    let compiled = Compiled::new(state);
    let id = entity_under_cursor(&compiled, &state.key_of(uri), position)?;
    let view = state.view();
    let anchors = specforge_ops::read::navigate::anchors_in(&view);
    let mut places: Vec<&specforge_common::SourceSpan> = anchors
        .of_entity(id.as_str())
        .map(|edge| edge.fact.place())
        .collect();
    places.sort_by_key(|p| (p.file, p.start_line, p.start_col));
    places.dedup();
    let locations: Vec<Location> = places
        .into_iter()
        .filter_map(|p| compiled.location(p))
        .collect();
    (!locations.is_empty()).then_some(GotoDefinitionResponse::Array(locations))
}

/// The references to the entity the cursor names: incoming, its
/// declaration when asked (ADR 0016); an occurrence whose file has no
/// compiled text is left out; each written token once (an inherited
/// reference is one location, ADR 0149 D11), a token in a defaults block
/// no block takes included (ADR 0163); `None` when none.
pub fn references(
    state: &LspState,
    uri: &Url,
    position: Position,
    include_declaration: bool,
) -> Option<Vec<Location>> {
    let compiled = Compiled::new(state);
    let key = state.key_of(uri);
    let Some(id) = entity_under_cursor(&compiled, &key, position) else {
        let found = crate::source_document::fact_references(&compiled, &key, position)?;
        return (!found.is_empty()).then_some(found);
    };
    let refs = compiled
        .navigator()
        .tokens(id.as_str(), include_declaration)
        .unwrap_or_default();
    // An occurrence in a file whose editor text is not the compiled text is left out.
    let locations: Vec<Location> = refs
        .iter()
        .filter_map(|o| compiled.location(&o.span))
        .collect();
    (!locations.is_empty()).then_some(locations)
}

/// The range of the declaration or reference token under the cursor.
/// Refused as `ContentModified` (-32801) while the document is typed since the
/// compile; `None` for a document the project does not build (ADR 0023 D7).
pub fn prepare_rename(
    state: &LspState,
    uri: &Url,
    position: Position,
) -> tower_lsp::jsonrpc::Result<Option<PrepareRenameResponse>> {
    let file = state.key_of(uri);
    if crate::source_document::is_source(state, uri) {
        let found = crate::source_document::renamed_at(&Compiled::new(state), &file, position)?;
        return Ok(found.map(|(_, range)| PrepareRenameResponse::Range(range)));
    }
    let Some(cursor) = state
        .files()
        .document(&file)
        .and_then(|doc| doc.at(position))
    else {
        return Ok(None);
    };
    let compiled = Compiled::new(state);
    // Any range it gives is a position in a text the editor no longer has
    // while the document is typed in (ADR 0023 D7).
    if !renames_in(&compiled, &file)? {
        return Ok(None);
    }
    // The token as written under the cursor, declaration or reference;
    // nothing else renames.
    let occurrence = cursor.occurrence(&compiled.navigator(), &file);
    Ok(occurrence
        .and_then(|o| compiled.range(&o.span))
        .map(PrepareRenameResponse::Range))
}

/// The shared rename plan (`specforge_ops::authoring::rename::plan`) as one workspace
/// edit, all or nothing: `None` when the cursor names no entity;
/// `invalid_params` with the plan's reason when it is refused (a file without compiled text
/// among them); `ContentModified` when the document or a
/// file it edits is not the compiled text.
pub fn rename(
    state: &LspState,
    uri: &Url,
    position: Position,
    new_name: &str,
) -> tower_lsp::jsonrpc::Result<Option<WorkspaceEdit>> {
    let compiled = Compiled::new(state);
    let key = state.key_of(uri);
    let id = if crate::source_document::is_source(state, uri) {
        // A name a fact holds in a source file, while the file is the text collected (ADR 0349 D8).
        crate::source_document::renamed_at(&compiled, &key, position)?.map(|(id, _)| id)
    } else if state.files().document(&key).is_none() || !renames_in(&compiled, &key)? {
        // The edits come from the compile: asked from a document typed in since,
        // the rename waits for it, whatever the cursor names (ADR 0023 D7).
        None
    } else {
        entity_under_cursor(&compiled, &key, position)
    };
    let Some(id) = id else {
        return Ok(None);
    };

    // The declaration's name and every reference's token, read from the
    // compiled text, planned by the shared rename (the MCP tool's rules). A
    // rename is all or nothing: one that cannot be done whole is refused
    // with why.
    // Planned over the facts as the renames the editor shows leave them, so one moved
    // since the ledger was last written is rewritten too (ADR 0289).
    // A source file is read as the editor holds it: a rename composes with one applied to the buffers (ADR 0346 D7).
    let shown = state.compiled_project().with_shown_facts();
    let held = crate::source_document::held_texts(state);
    let plan = match specforge_ops::authoring::rename::plan(
        &specforge_ops::read::navigate::Navigator::new(
            specforge_ops::view::ProjectView::of(&shown).holding(&held),
        ),
        id.as_str(),
        new_name,
    ) {
        Ok(plan) => plan,
        Err(e) if e.error.kind == specforge_ops::OpErrorKind::EntityNotFound => return Ok(None),
        Err(e) => {
            return Err(Error::invalid_params(crate::display::held_lines(
                &e.error.message,
            )));
        }
    };

    // The edits are positions in the compiled text and apply to the editor's buffer: a file
    // typed in since is not that text, so the rename waits for the compile (ContentModified). A
    // source file's edits are positions in the text it was planned on, its buffer when open.
    let edit = compiled
        .rename_edit(&plan)
        .map_err(|Unplaced(file)| content_modified(file.as_str()))?;
    hold_ledger(state, id.as_str(), new_name, &plan);
    Ok(Some(edit))
}

/// The server writes no source, so the ledger change of a rename the editor is about to apply is held until the
/// rename lands on disk (ADR 0289, `crate::pending`). Nothing for a project that keeps no ledger.
fn hold_ledger(
    state: &LspState,
    id: &str,
    new_name: &str,
    plan: &specforge_ops::authoring::rename::RenamePlan,
) {
    let Some(node) = state
        .graph()
        .nodes()
        .into_iter()
        .find(|n| n.id.raw.as_str() == id)
    else {
        return;
    };
    let mut files: Vec<String> = plan
        .edits()
        .iter()
        .map(|edit| edit.span.file.to_string())
        .collect();
    files.sort();
    files.dedup();
    let renamed = crate::pending::Renamed {
        declaring: node.source_span.file.to_string(),
        old_id: id.to_string(),
        new_id: plan.new_id.clone(),
        old_name: node.name().to_string(),
        new_name: new_name.to_string(),
    };
    let rewrites = crate::pending::Rewrites {
        moves: plan.moved().to_vec(),
        stale: plan.stale().to_vec(),
        sources: plan
            .change()
            .rewritten_sources()
            .map(|(key, file)| {
                (
                    key.to_string(),
                    Arc::clone(&file.before),
                    file.after.clone(),
                )
            })
            .collect(),
        files,
        edits: plan.edits().to_vec(),
    };
    let before = state.compiled_project();
    if let Some(pending) = crate::pending::PendingLedger::of(before, renamed, rewrites) {
        state.pending().hold(pending, before);
    }
}

/// The fixes offered for the published diagnostics of `file` overlapping `range` (the editor's own
/// positions), read by `navigator` over the compile. Every fix edits `file` (`fix::offers`), so over
/// a text the editor no longer has none is chosen and none is planned (ADR 0023 D3):
/// `ContentModified`. What both code-action requests ask (ADR 0161 D5: a resolve chooses again what
/// the list chose).
fn offered(
    compiled: &Compiled,
    navigator: &Navigator,
    file: &str,
    range: Range,
) -> Result<Vec<Offer>, Error> {
    let files = compiled.state().files();
    let within = compiled
        .span(file, range)
        .ok_or_else(|| content_modified(file))?;
    let query = FixQuery {
        file: Some(file),
        within: Some(&within),
        ..FixQuery::default()
    };
    Ok(fix::offers(
        navigator,
        files.compile_diagnostics(file),
        &query,
    ))
}

/// The fixes for the published diagnostics of `uri` overlapping `range`
/// (the editor's own positions), each offered whole or not at all (ADR
/// 0016: the fixes MCP suggest_fixes returns for the same diagnostics).
pub fn code_actions(state: &LspState, uri: &Url, range: Range) -> Option<CodeActionResponse> {
    let compiled = Compiled::new(state);
    let file = state.key_of(uri);
    let navigator = compiled.navigator();
    let offers = offered(&compiled, &navigator, &file, range).ok()?;
    // A client that resolves `edit` is shown a stub without its edits: planning one costs a
    // compile of the project, made when the editor resolves the action (ADR 0161). A fix that
    // cannot be placed whole (`Compiled::workspace_edit`) is not offered.
    let lazily = state.client().code_action_resolve;
    let actions: Vec<CodeActionOrCommand> = offers
        .into_iter()
        .filter_map(|offer| {
            if lazily && offer.is_typed() {
                return Some(CodeAction {
                    title: offer.title().to_string(),
                    kind: Some(code_action_kind(offer.kind())),
                    data: Some(
                        serde_json::json!({"uri": uri, "range": range, "title": offer.title()}),
                    ),
                    ..Default::default()
                });
            }
            fix_to_code_action(&compiled, offer.fix(&navigator).ok()?).ok()
        })
        .map(CodeActionOrCommand::CodeAction)
        .collect();
    (!actions.is_empty()).then_some(actions)
}

/// A code action listed without its edits, with them: the offers for the file and range it
/// names are chosen again over the current compile, the one titled so is planned, and a
/// refused plan answers why (E080, ...).
pub fn resolve_code_action(state: &LspState, action: CodeAction) -> Result<CodeAction, Error> {
    let data = action.data.clone().unwrap_or_default();
    let (Some(uri), Some(range)) = (
        data.get("uri")
            .and_then(|u| u.as_str())
            .and_then(|u| Url::parse(u).ok()),
        data.get("range")
            .and_then(|r| serde_json::from_value::<Range>(r.clone()).ok()),
    ) else {
        return Err(Error::invalid_params(
            "the code action carries no uri and range to resolve",
        ));
    };
    let compiled = Compiled::new(state);
    let file = state.key_of(&uri);
    let navigator = compiled.navigator();
    let offer = offered(&compiled, &navigator, &file, range)?
        .into_iter()
        .find(|offer| offer.title() == action.title)
        .ok_or_else(|| {
            Error::invalid_params(crate::display::held_lines(&format!(
                "the fix '{}' is no longer offered",
                action.title
            )))
        })?;
    let fix = offer.fix(&navigator).map_err(|refusal| {
        Error::invalid_params(crate::display::held_lines(&refusal.error.message))
    })?;
    fix_to_code_action(&compiled, fix).map_err(|Unplaced(file)| content_modified(file.as_str()))
}

/// The document's outline (`specforge_ops::read::navigate::outline`, what MCP
/// outline returns): nested symbols, methods as children, each selecting
/// its name, for a client that declared hierarchicalDocumentSymbolSupport;
/// flat otherwise. An entry in a file whose editor text is not the compiled text is left out.
pub fn document_symbols(state: &LspState, uri: &Url) -> Option<DocumentSymbolResponse> {
    let compiled = Compiled::new(state);
    let entries = outline(&compiled.navigator(), &state.key_of(uri))
        .ok()
        .filter(|e| !e.is_empty())?;
    Some(outline_to_document_symbols(
        &compiled,
        entries,
        state.client().hierarchical_symbols,
    ))
}

/// The command a references lens runs: the client registers it (VS Code: `editor.action.findReferences`).
pub const FIND_REFERENCES: &str = "specforge.findReferences";

/// The code lenses of `uri`'s entities, in line order, each at its name (ADR 0249): its incoming
/// references (the count `textDocument/references` answers without the declaration; a click runs
/// [`FIND_REFERENCES`] with the URI and the name's start) and, when it declares any, its `verify`
/// statements (no command). An entity whose file's editor text is not the compiled text gets none.
pub fn code_lenses(state: &LspState, uri: &Url) -> Option<Vec<CodeLens>> {
    if crate::source_document::is_source(state, uri) {
        return crate::source_document::lenses(state, uri);
    }
    let compiled = Compiled::new(state);
    let navigator = compiled.navigator();
    let entries = outline(&navigator, &state.key_of(uri)).ok()?;
    let plural = |n: usize, one: &str| format!("{n} {one}{}", if n == 1 { "" } else { "s" });
    let written = navigator.tokens_by_target();
    // One trace per routed entry, over one selection (ADR 0330).
    let threads: BTreeMap<String, String> =
        route_traces(&state.view(), entries.iter().map(|e| e.id.as_str()))
            .into_iter()
            .map(|t| (t.entity_id.to_string(), t.summary()))
            .collect();
    let mut lenses = Vec::new();
    for entry in entries {
        let Some(range) = compiled.range(&entry.name) else {
            continue;
        };
        let id = entry.id.as_str();
        let references = written
            .get(id)
            .map_or(&[][..], Vec::as_slice)
            .iter()
            .filter(|o| compiled.location(&o.span).is_some())
            .count();
        let lens = |title: String, command: &str, arguments| CodeLens {
            range,
            command: Some(Command {
                title,
                command: command.to_string(),
                arguments,
            }),
            data: None,
        };
        lenses.push(if references == 0 {
            lens(plural(0, "reference"), "", None)
        } else {
            let at =
                serde_json::json!({"line": range.start.line, "character": range.start.character});
            lens(
                plural(references, "reference"),
                FIND_REFERENCES,
                Some(vec![serde_json::json!(uri), at]),
            )
        });
        let obligations = state.graph().node(id).map_or(0, |n| n.obligations.len());
        if obligations > 0 {
            lenses.push(lens(plural(obligations, "verify statement"), "", None));
        }
        // Each verdict says where it stands; the name says how many judged rules have none (ADR 0290).
        let judgements: Vec<_> = state
            .view()
            .project()
            .judgements()
            .of(id)
            .cloned()
            .collect();
        if let Some(node) = state.graph().node(id) {
            let statements: Vec<_> = node.verdicts.iter().map(VerdictJson::of).collect();
            for verdict in &node.verdicts {
                let at = compiled.range(&verdict.rule_span);
                let judged = judgements.iter().find(|j| j.rule == verdict.rule);
                if let (Some(range), Some(judged)) = (at, judged) {
                    lenses.push(CodeLens {
                        range,
                        command: Some(Command {
                            title: crate::verdicts::lens(judged, &statements),
                            command: String::new(),
                            arguments: None,
                        }),
                        data: None,
                    });
                }
            }
        }
        let none = judgements.iter().filter(|j| j.state == "missing").count();
        if let Some(title) = crate::verdicts::missing(none) {
            lenses.push(lens(title, "", None));
        }
        if let Some(summary) = threads.get(id) {
            lenses.push(lens(summary.clone(), "", None));
        }
    }
    Some(lenses)
}

/// The entities whose names match `query`, by navigation's one ranking:
/// what MCP search and completion rank alike. An entity in a file whose editor text is not the
/// compiled text is left out.
pub fn workspace_symbols(state: &LspState, query: &str) -> Option<Vec<SymbolInformation>> {
    let query = EntityQuery::new(query, MatchScope::Names);
    let found = find_entities(state.graph(), &query);
    if found.is_empty() {
        return None;
    }

    let kind_reg = state.kind_registry();
    let compiled = Compiled::new(state);
    #[expect(
        deprecated,
        reason = "lsp-types marks SymbolInformation::deprecated deprecated; a struct literal must still set it"
    )]
    let symbols: Vec<SymbolInformation> = found
        .into_iter()
        .filter_map(|m| {
            Some(SymbolInformation {
                // Graph byte columns convert to UTF-16 against the text
                // the graph was compiled from; an entity whose file's
                // editor text is not the compiled text is left out.
                location: compiled.location(&m.node.source_span)?,
                name: m.node.id.raw.to_string(),
                kind: symbol_kind_from_entity(m.node.kind.raw.as_str(), kind_reg),
                tags: None,
                deprecated: None,
                container_name: Some(m.node.kind.raw.to_string()),
            })
        })
        .collect();
    (!symbols.is_empty()).then_some(symbols)
}

/// The document's semantic tokens.
pub fn semantic_tokens(state: &LspState, uri: &Url) -> Option<SemanticTokensResult> {
    let doc = state.document(uri)?;
    Some(SemanticTokensResult::Tokens(SemanticTokens {
        result_id: None,
        data: doc.semantic_tokens(&state.view()),
    }))
}

/// What formatting the open document `uri` answers: its edits, what formatting
/// reported (for the store to publish beside the compile's), and the notice
/// that the project's configuration overrode the editor's settings.
pub struct Formatted {
    pub edits: Vec<TextEdit>,
    /// What formatting reported, positions in the document at its version
    /// (`LspState::publish_formatting`).
    pub findings: Findings,
    /// The configuration key and the message, sent once per configuration
    /// (`LspState::first_format_notice`).
    pub notice: Option<(String, String)>,
}

/// Format the open document `uri` as `specforge format` formats its file
/// (ADR 0021). Inside a project the project's configuration wins over
/// `options`. Values are written in the field forms of the document's own
/// project (the served one's lent, another's loaded through `extensions`,
/// none outside a project, ADR 0147 D6). `None` for a document that is not
/// open.
pub fn formatting(
    state: &LspState,
    extensions: &RuntimeSource,
    uri: &Url,
    options: &FormattingOptions,
    lines: Option<format::Lines>,
) -> Option<Formatted> {
    let editor = format::EditorOptions {
        tab_size: options.tab_size as usize,
        insert_spaces: options.insert_spaces,
    };
    let key = state.key_of(uri);
    let doc = state.files().document(&key)?;
    let file = crate::uri::file_path(uri);
    let place = file
        .as_deref()
        .map_or(format::Place::Detached, format::Place::File);
    // shortcut: another project's forms load per request (about 25 ms an extension in a debug build);
    // cache them in `LspState` keyed by root and the lock's stamp if format-on-save in nested projects is felt.
    let forms = format::Forms::lending(state.environment(), extensions.clone());
    let formatted = format::document(place, doc.text(), lines, Some(editor), &forms);
    // The formatter's diagnostics are positions in the document it formatted;
    // the store publishes them beside the compile's, never in their place.
    let findings = Findings {
        version: doc.version(),
        sent: formatted
            .diagnostics
            .iter()
            .map(|d| {
                diagnostic_to_lsp(d, state.registries().codes(), |span| {
                    Some(doc.index().range(span))
                })
            })
            .collect(),
        placed: formatted.diagnostics.clone(),
        key,
    };
    Some(Formatted {
        edits: lsp_edits(formatted.edits(), doc.index()),
        findings,
        notice: overridden_editor_options(&formatted, editor),
    })
}

/// A formatted document's edits (byte ranges of the open document's text,
/// which `index` indexes) as LSP edits: its positions, UTF-16 columns
/// (ADR 0023 D3).
fn lsp_edits(edits: Vec<format::Edit>, index: &LineIndex) -> Vec<TextEdit> {
    edits
        .into_iter()
        .map(|e| TextEdit {
            range: Range {
                start: index.position(e.range.start),
                end: index.position(e.range.end),
            },
            new_text: e.new_text,
        })
        .collect()
}

/// When a project's configuration formatted `formatted` and the editor's
/// `editor` settings differ from it: the configuration (its key for the
/// once-per-session notice) and the message telling the editor so.
fn overridden_editor_options(
    formatted: &format::FormattedDocument,
    editor: format::EditorOptions,
) -> Option<(String, String)> {
    let configuration = match &formatted.config_source {
        format::ConfigSource::File(path) => path.display().to_string(),
        format::ConfigSource::Defaults => "the defaults".to_string(),
        format::ConfigSource::Editor => return None,
    };
    let config = &formatted.config;
    let same = editor.insert_spaces != config.use_tabs
        && (config.use_tabs || editor.tab_size == config.indent_width);
    if same {
        return None;
    }
    let indent = if config.use_tabs { "tabs" } else { "spaces" };
    let message = format!(
        "formatting with {configuration} (indent {}, {indent}); the editor's tabSize {} / insertSpaces {} apply only outside a project",
        config.indent_width, editor.tab_size, editor.insert_spaces
    );
    Some((configuration, message))
}
