use std::path::PathBuf;
use std::sync::Arc;
use tokio::sync::{Mutex, RwLock};
use tokio::sync::{mpsc, watch};
use tower_lsp::jsonrpc::Result;
use tower_lsp::lsp_types::*;
use tower_lsp::{Client, ClientSocket, LanguageServer, LspService};

use specforge_project::{Deadline, RuntimeSource};
use specforge_watch::Debouncer;

use crate::changes::Change;
use crate::display::Shown;
use crate::editor::ClientEditor;
use crate::reaction::Reaction;
use crate::views;
use crate::{ClientSupport, LspState, answers, source_document};

use specforge_effects::Ports;
use specforge_ops::authoring::format;

/// The service `main` serves: [`service`] parsing each source file within production's deadline, stated here, for a
/// binary built for its tests would otherwise take the counted one ([`specforge_project::SESSION_PARSE_DEADLINE`]).
pub fn production(ports: Ports) -> (LspService<Backend>, ClientSocket) {
    service(ports, specforge_project::PARSE_DEADLINE)
}

/// The language server's service: the LSP methods and the editor client's own requests (ADR 0268).
/// `main` and the tests build it here, so both serve the same methods; every project it opens asks `ports`' git port
/// of version control and parses each source file within `parse_deadline`.
pub fn service(ports: Ports, parse_deadline: Deadline) -> (LspService<Backend>, ClientSocket) {
    LspService::build(move |client| Backend::new(client, ports, parse_deadline))
        .custom_method(views::GRAPH, Backend::graph)
        .custom_method(views::ENTITY, Backend::entity)
        .finish()
}

/// What the editor is shown when a document's formatted text holds a credential's shape: every text the server sends
/// is masked (D-25), so the edit would replace the credential with `****` in the file; the CLI writes the file itself.
const UNFORMATTED_CREDENTIAL: &str = "specforge did not format this document: its formatted text holds \
     a credential's shape, which the server masks in everything it sends, so the edit would write `****` into the \
     file; format it with `specforge format <file>`, which writes the file itself";

/// The reaction, behind the queue every change waits in (ADR 0043 D4).
type Shared = Arc<Mutex<Reaction<ClientEditor>>>;

pub struct Backend {
    /// Formatting publishes and logs on the request path (ADR 0043 D8).
    client: Client,
    state: Arc<RwLock<LspState>>,
    /// The workspace root: rootUri, else the first workspace folder (the project it is in opens,
    /// `Reaction::open`).
    root_dir: Arc<Mutex<Option<String>>>,
    /// Latest-wins reparse requests (C4-03): keystrokes send here; one
    /// serialized worker coalesces and processes, so at most one
    /// whole-graph pass runs at a time and the state lock is never held
    /// across a keystroke storm.
    update_tx: mpsc::UnboundedSender<Url>,
    /// What every change to the project session is reacted to by: applied,
    /// published, the editor's watchers followed, its highlighting
    /// refreshed (ADR 0035, ADR 0043).
    reaction: Shared,
    /// Where a project the server does not serve loads its extensions, for formatting its
    /// documents; the reaction's too.
    runtime: RuntimeSource,
    /// Dropped with the backend: the editor's calls give up once the server is gone, so a
    /// request the editor never answers cannot hold the reaction's thread (and the runtime's
    /// shutdown) for good.
    _gone: watch::Sender<()>,
}

impl Backend {
    /// What every session the server opens parses each source file within.
    pub async fn parse_deadline(&self) -> Deadline {
        self.state.read().await.parse_deadline()
    }

    pub fn new(client: Client, ports: Ports, parse_deadline: Deadline) -> Self {
        let state = Arc::new(RwLock::new(
            LspState::with_git(ports.git).with_parse_deadline(parse_deadline),
        ));
        let (gone, closed) = watch::channel(());
        let runtime = RuntimeSource::project();
        let reaction: Shared = Arc::new(Mutex::new(Reaction::new(
            ClientEditor::new(client.clone(), closed),
            Arc::clone(&state),
            runtime.clone(),
        )));
        let (update_tx, mut update_rx) = mpsc::unbounded_channel::<Url>();

        // Serialized latest-wins reparse worker (C4-03). Exits when the
        // Backend (and its sender) is dropped.
        let worker = Arc::clone(&reaction);
        tokio::spawn(async move {
            // The rule `specforge watch` batches file changes by: the burst
            // is quiet for the debounce window, each document once.
            let debouncer = Debouncer::new(specforge_watch::DEFAULT_DEBOUNCE_WINDOW);
            while let Some(pending) = debouncer.coalesce_async(&mut update_rx).await {
                // Everything the burst edited is one update (ADR 0023 D9).
                react(&worker, Change::Edited(pending)).await;
            }
        });

        Self {
            client,
            state,
            root_dir: Arc::new(Mutex::new(None)),
            update_tx,
            reaction,
            runtime,
            _gone: gone,
        }
    }
}

/// The workspace root: rootUri, else the first workspace folder.
fn workspace_root(params: &InitializeParams) -> Option<String> {
    params
        .root_uri
        .as_ref()
        .and_then(crate::uri::file_path)
        .map(|p| p.to_string_lossy().to_string())
        .or_else(|| {
            params
                .workspace_folders
                .as_ref()
                .and_then(|folders| folders.first())
                .and_then(|f| crate::uri::file_path(&f.uri))
                .map(|p| p.to_string_lossy().to_string())
        })
}

/// Run `change` through the reaction on the blocking pool, after every change queued before it.
async fn react(reaction: &Shared, change: Change) {
    let mut reaction = Arc::clone(reaction).lock_owned().await;
    // The reaction reports an update's panic itself; a panic here (a debug build's divergence
    // assertion) has left the state whole, and the next change goes on.
    let _ = tokio::task::spawn_blocking(move || {
        reaction.react(change);
    })
    .await;
}

#[tower_lsp::async_trait]
impl LanguageServer for Backend {
    async fn initialize(&self, params: InitializeParams) -> Result<InitializeResult> {
        self.state
            .write()
            .await
            .set_client(ClientSupport::of(&params.capabilities));
        // The project is opened at this root once initialized: its
        // specforge.json names the spec root and the extensions, read the
        // way `specforge check` reads them.
        *self.root_dir.lock().await = workspace_root(&params);
        Ok(crate::capabilities::initialize_result())
    }

    async fn initialized(&self, _: InitializedParams) {
        let root = self.root_dir.lock().await.clone().map(PathBuf::from);
        // Taken before returning, so every change the client reports next waits for the
        // project to open; the open itself runs in the background with workDone progress
        // (C4-04): `initialized` returns immediately so the session stays responsive.
        let mut reaction = Arc::clone(&self.reaction).lock_owned().await;
        tokio::task::spawn_blocking(move || reaction.open(root));
    }

    async fn shutdown(&self) -> Result<()> {
        self.state.write().await.shutdown();
        Ok(())
    }

    async fn did_open(&self, params: DidOpenTextDocumentParams) {
        let document = params.text_document;
        self.applying("textDocument/didOpen", |state| {
            state.open_document(&document.uri, &document.text, document.version);
        })
        .await;

        react(&self.reaction, Change::Edited(vec![document.uri])).await;
    }

    async fn did_change(&self, params: DidChangeTextDocumentParams) {
        let id = params.text_document;

        // Apply text changes immediately (keeps buffer current for completions/hover)
        self.applying("textDocument/didChange", |state| {
            state.change_document(&id.uri, id.version, &params.content_changes);
        })
        .await;

        // Hand off to the serialized latest-wins worker (C4-03): the burst
        // is coalesced and one whole-graph pass runs at a time.
        let _ = self.update_tx.send(id.uri);
    }

    async fn did_close(&self, params: DidCloseTextDocumentParams) {
        let uri = params.text_document.uri;
        self.applying("textDocument/didClose", |state| state.close_document(&uri))
            .await;
        // The buffer is no longer the truth for its file (ADR 0023 D9): the reaction publishes
        // the file as the project reports it now (ADR 0043 D7).
        react(&self.reaction, Change::Closed(uri)).await;
    }

    async fn did_change_watched_files(&self, params: DidChangeWatchedFilesParams) {
        // One reaction for the whole batch: an extension reload (new kind
        // classifications), a deletion or an on-disk edit may all have
        // changed what open editors highlight.
        react(&self.reaction, Change::Watched(params.changes)).await;
    }

    async fn hover(&self, params: HoverParams) -> Result<Option<Hover>> {
        let at = params.text_document_position_params;
        self.answering("textDocument/hover", |state| {
            Ok(answers::hover(state, &at.text_document.uri, at.position))
        })
        .await
    }

    async fn completion(&self, params: CompletionParams) -> Result<Option<CompletionResponse>> {
        let at = params.text_document_position;
        self.answering_spec("textDocument/completion", &at.text_document.uri, |state| {
            Ok(answers::completion(
                state,
                &at.text_document.uri,
                at.position,
            ))
        })
        .await
    }

    async fn goto_definition(
        &self,
        params: GotoDefinitionParams,
    ) -> Result<Option<GotoDefinitionResponse>> {
        let at = params.text_document_position_params;
        self.answering("textDocument/definition", |state| {
            Ok(answers::definition(
                state,
                &at.text_document.uri,
                at.position,
            ))
        })
        .await
    }

    async fn goto_implementation(
        &self,
        params: request::GotoImplementationParams,
    ) -> Result<Option<request::GotoImplementationResponse>> {
        let at = params.text_document_position_params;
        self.answering("textDocument/implementation", |state| {
            Ok(answers::implementation(
                state,
                &at.text_document.uri,
                at.position,
            ))
        })
        .await
    }

    async fn references(&self, params: ReferenceParams) -> Result<Option<Vec<Location>>> {
        let at = params.text_document_position;
        self.answering("textDocument/references", |state| {
            Ok(answers::references(
                state,
                &at.text_document.uri,
                at.position,
                params.context.include_declaration,
            ))
        })
        .await
    }

    async fn prepare_rename(
        &self,
        params: TextDocumentPositionParams,
    ) -> Result<Option<PrepareRenameResponse>> {
        self.answering("textDocument/prepareRename", |state| {
            answers::prepare_rename(state, &params.text_document.uri, params.position)
        })
        .await
    }

    async fn rename(&self, params: RenameParams) -> Result<Option<WorkspaceEdit>> {
        let at = params.text_document_position;
        self.answering("textDocument/rename", |state| {
            answers::rename(state, &at.text_document.uri, at.position, &params.new_name)
        })
        .await
    }

    async fn code_action(&self, params: CodeActionParams) -> Result<Option<CodeActionResponse>> {
        self.answering_spec(
            "textDocument/codeAction",
            &params.text_document.uri,
            |state| {
                Ok(answers::code_actions(
                    state,
                    &params.text_document.uri,
                    params.range,
                ))
            },
        )
        .await
    }

    async fn code_action_resolve(&self, params: CodeAction) -> Result<CodeAction> {
        self.answering("codeAction/resolve", |state| {
            answers::resolve_code_action(state, params)
        })
        .await
    }

    async fn document_symbol(
        &self,
        params: DocumentSymbolParams,
    ) -> Result<Option<DocumentSymbolResponse>> {
        self.answering_spec(
            "textDocument/documentSymbol",
            &params.text_document.uri,
            |state| Ok(answers::document_symbols(state, &params.text_document.uri)),
        )
        .await
    }

    async fn code_lens(&self, params: CodeLensParams) -> Result<Option<Vec<CodeLens>>> {
        self.answering("textDocument/codeLens", |state| {
            Ok(answers::code_lenses(state, &params.text_document.uri))
        })
        .await
    }

    async fn symbol(
        &self,
        params: WorkspaceSymbolParams,
    ) -> Result<Option<Vec<SymbolInformation>>> {
        self.answering("workspace/symbol", |state| {
            Ok(answers::workspace_symbols(state, &params.query))
        })
        .await
    }

    async fn document_link(&self, params: DocumentLinkParams) -> Result<Option<Vec<DocumentLink>>> {
        self.answering_spec(
            "textDocument/documentLink",
            &params.text_document.uri,
            |state| {
                Ok(crate::links::document_links(
                    state,
                    &params.text_document.uri,
                ))
            },
        )
        .await
    }

    async fn semantic_tokens_full(
        &self,
        params: SemanticTokensParams,
    ) -> Result<Option<SemanticTokensResult>> {
        self.answering_spec(
            "textDocument/semanticTokens/full",
            &params.text_document.uri,
            |state| Ok(answers::semantic_tokens(state, &params.text_document.uri)),
        )
        .await
    }

    async fn formatting(&self, params: DocumentFormattingParams) -> Result<Option<Vec<TextEdit>>> {
        self.format(&params.text_document.uri, &params.options, None)
            .await
    }

    async fn range_formatting(
        &self,
        params: DocumentRangeFormattingParams,
    ) -> Result<Option<Vec<TextEdit>>> {
        let lines = format::Lines {
            first: params.range.start.line as usize,
            last: params.range.end.line as usize,
        };
        self.format(&params.text_document.uri, &params.options, Some(lines))
            .await
    }
}

impl Backend {
    /// `specforge/graph`: the session's graph, its kinds' symbol kinds and its degrees.
    async fn graph(&self) -> Result<serde_json::Value> {
        self.answering_data(views::GRAPH, views::graph).await
    }

    /// `specforge/entity`: the graph node the cursor names, `null` where it names none.
    async fn entity(&self, at: TextDocumentPositionParams) -> Result<Option<serde_json::Value>> {
        self.answering_data(views::ENTITY, |state| {
            views::entity(state, &at.text_document.uri, at.position)
        })
        .await
    }

    /// [`Self::answering_data`] for an LSP answer the editor shows: every text it shows held
    /// ([`Shown::held`]).
    async fn answering<T: Shown>(
        &self,
        method: &str,
        answer: impl FnOnce(&LspState) -> Result<T>,
    ) -> Result<T> {
        self.answering_data(method, |state| answer(state).map(Shown::held))
            .await
    }

    /// What `answer` reads from the state, or -32603 InternalError after telling the client what `method`
    /// panicked with: a panic in a handler is a fault of the server, not the end of the session
    /// (`lsp_survives_its_faults`). `tokio::sync::RwLock` does not poison, so the state is whole after it. An
    /// error's message is held as a message is ([`crate::display::held_lines`]). The answer itself is as `answer`
    /// gave it: the editor client's own views are data, the graph export's JSON (ADR 0268).
    async fn answering_data<T>(
        &self,
        method: &str,
        answer: impl FnOnce(&LspState) -> Result<T>,
    ) -> Result<T> {
        // An effect record the checks consulted whose time is up is applied first (ADR 0337 D5).
        let expired = (self.state.read().await.session()).is_some_and(|s| !s.expired().is_empty());
        if expired {
            react(&self.reaction, Change::Expired).await;
        }
        let outcome = {
            let state = self.state.read().await;
            crate::unwind::unwinding(|| answer(&state))
        };
        match outcome {
            Ok(result) => result.map_err(|mut error| {
                error.message = crate::display::held_lines(&error.message).into();
                error
            }),
            Err(panic) => {
                self.fault(method, &panic).await;
                Err(tower_lsp::jsonrpc::Error::internal_error())
            }
        }
    }

    /// [`Self::answering`] a request about a `.spec` document only: one about a source document (`uri`, ADR 0349 D7)
    /// answers nothing, its language's own server answers it.
    async fn answering_spec<T: Shown>(
        &self,
        method: &str,
        uri: &Url,
        answer: impl FnOnce(&LspState) -> Result<Option<T>>,
    ) -> Result<Option<T>> {
        self.answering(method, |state| {
            if source_document::is_source(state, uri) {
                return Ok(None);
            }
            answer(state)
        })
        .await
    }

    /// A notification's change to the state: a panic is logged and the server goes on.
    async fn applying(&self, method: &str, apply: impl FnOnce(&mut LspState)) {
        let outcome = {
            let mut state = self.state.write().await;
            crate::unwind::unwinding(|| apply(&mut state))
        };
        if let Err(panic) = outcome {
            self.fault(method, &panic).await;
        }
    }

    /// Tell the client which handler failed and with what.
    async fn fault(&self, method: &str, panic: &str) {
        self.client
            .log_message(
                MessageType::ERROR,
                crate::display::held_lines(&format!("specforge-lsp: {method} failed: {panic}")),
            )
            .await;
    }

    /// Format an open document as `specforge format` formats its file
    /// (ADR 0021): what [`answers::formatting`] answers, published beside
    /// the compile's diagnostics, and the editor told once per
    /// configuration that the project's wins over `options`.
    async fn format(
        &self,
        uri: &Url,
        options: &FormattingOptions,
        lines: Option<format::Lines>,
    ) -> Result<Option<Vec<TextEdit>>> {
        // Its edits show nothing; its findings and its notice are held where they are sent.
        let formatted = self
            .answering_data("textDocument/formatting", |state| {
                if source_document::is_source(state, uri) {
                    return Ok(None);
                }
                Ok(answers::formatting(
                    state,
                    &self.runtime,
                    uri,
                    options,
                    lines,
                ))
            })
            .await?;
        let Some(formatted) = formatted else {
            return Ok(None);
        };
        let (send, notice) = {
            let mut state = self.state.write().await;
            let send = state.publish_formatting(formatted.findings);
            let notice = formatted
                .notice
                .filter(|(configuration, _)| state.first_format_notice(configuration));
            (send, notice)
        };
        if let Some(send) = send {
            self.client
                .publish_diagnostics(send.uri, send.diagnostics.held(), send.version)
                .await;
        }
        if let Some((_, message)) = notice {
            self.client
                .log_message(MessageType::INFO, crate::display::held_lines(&message))
                .await;
        }
        // Every text the server sends is masked (D-25), an edit's too: applied, it would write `****` into the file.
        if formatted
            .edits
            .iter()
            .any(|edit| specforge_common::credential_shape::holds_a_credential(&edit.new_text))
        {
            self.client
                .show_message(MessageType::WARNING, UNFORMATTED_CREDENTIAL)
                .await;
            return Ok(None);
        }
        Ok(Some(formatted.edits))
    }
}
