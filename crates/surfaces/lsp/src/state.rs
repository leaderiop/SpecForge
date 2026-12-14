use crate::answers::ClientSupport;
use crate::document::Document;
use crate::files::{Files, Findings, Publish};
use crate::pending::Pending;
use crate::publish::Publication;
use specforge_effects::SharedGit;
use specforge_graph::Graph;
use specforge_ops::view::ProjectView;
use specforge_project::values::ValueBudget;
use specforge_project::{CompiledProject, Deadline, Environment, ProjectSession};
use specforge_registry::{FieldRegistry, KindRegistry, RegistryBuild};
use std::collections::{BTreeSet, HashSet};
use std::path::Path;
use std::sync::Arc;
use tower_lsp::lsp_types::{TextDocumentContentChangeEvent, Url};

/// Shared LSP server state: the files the editor has open or was sent diagnostics for, the
/// project session (the one `specforge watch` holds: environment, graph, per-file parses and
/// diagnostics).
pub struct LspState {
    /// Every file the editor has open or was sent diagnostics for, by session key, keyed from
    /// the project root readers see (`LspState::rekey`).
    files: Files,
    project: Project,
    /// [`LspState::token_signature`] as of the last recompile, so a
    /// recompile can tell whether the client's semantic tokens went stale.
    last_token_signature: u64,
    shutdown: bool,
    /// The format configurations the editor was told override its settings
    /// (once per session and configuration, ADR 0021 D1).
    format_notices: HashSet<String>,
    /// What the client declared at initialize that shapes an answer.
    client: ClientSupport,
    /// The ledger changes of the renames answered and not yet landed (ADR 0289).
    pending: Pending,
    /// The git port every session it opens is given (ADR 0287, ADR 0335); none in a test that gives none.
    git: Option<SharedGit>,
    /// What every session it opens holds each source file it parses to.
    parse_deadline: Deadline,
}

/// The session, or what readers see while it is out for an update.
enum Project {
    Held(Box<ProjectSession>),
    /// The session is being updated off the async runtime: readers see a
    /// copy of its last complete compile ([`CompiledProject`]'s `Clone`:
    /// the graph is copied, the rest shared), so they never see a
    /// half-applied update (ADR 0100 D4, ADR 0108).
    Out(Box<CompiledProject>),
}

impl Default for LspState {
    fn default() -> Self {
        Self::new()
    }
}

impl LspState {
    /// A state with no project open (a detached session), and no git port.
    pub fn new() -> Self {
        Self::with(None)
    }

    /// A state with no project open, every session it opens asking `git` of version control.
    pub fn with_git(git: SharedGit) -> Self {
        Self::with(Some(git))
    }

    fn with(git: Option<SharedGit>) -> Self {
        let mut state = Self {
            files: Files::default(),
            project: Project::Held(Box::new(detached(
                git.as_ref(),
                specforge_project::SESSION_PARSE_DEADLINE,
            ))),
            last_token_signature: 0,
            shutdown: false,
            format_notices: HashSet::new(),
            client: ClientSupport::default(),
            pending: Pending::default(),
            git,
            parse_deadline: specforge_project::SESSION_PARSE_DEADLINE,
        };
        state.last_token_signature = state.token_signature();
        state
    }

    /// The same state, every session it opens from now on parsing each source file within `deadline` instead of
    /// [`specforge_project::SESSION_PARSE_DEADLINE`]: the server's entry point states production's. The session it
    /// holds is kept, its next load held to `deadline`.
    pub fn with_parse_deadline(mut self, deadline: Deadline) -> Self {
        self.parse_deadline = deadline;
        if let Project::Held(session) = &mut self.project {
            session.set_parse_deadline(deadline);
        }
        self
    }

    /// What every session it opens holds each source file it parses to.
    pub fn parse_deadline(&self) -> Deadline {
        self.parse_deadline
    }

    /// A session with no project, opening the next one with this state's git port and parse deadline.
    pub fn detached(&self) -> ProjectSession {
        detached(self.git.as_ref(), self.parse_deadline)
    }

    /// What the client declared that shapes an answer.
    pub fn client(&self) -> ClientSupport {
        self.client
    }

    /// The ledger changes of the renames answered and not yet landed.
    pub fn pending(&self) -> &Pending {
        &self.pending
    }

    /// The compiled project readers see, for a pending rename to be planned on.
    pub(crate) fn compiled_project(&self) -> &CompiledProject {
        self.project()
    }

    /// Record what the client declared at initialize.
    pub fn set_client(&mut self, client: ClientSupport) {
        self.client = client;
    }

    /// Record that the editor is told `configuration` overrides its
    /// settings: true the first time this session, false after.
    pub fn first_format_notice(&mut self, configuration: &str) -> bool {
        self.format_notices.insert(configuration.to_string())
    }

    /// A digest of everything in the graph and registries that semantic
    /// tokens depend on beyond a document's own text: each entity's ID,
    /// kind and title, each kind's `semantic_token` classification, and
    /// each field's declared type (which values are references, enum
    /// members or booleans).
    /// Spans are left out, so an edit that only moves text (whitespace)
    /// keeps the signature.
    pub fn token_signature(&self) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        for node in self.graph().nodes() {
            node.id.raw.as_str().hash(&mut hasher);
            node.kind.raw.as_str().hash(&mut hasher);
            node.title.hash(&mut hasher);
        }
        let mut kinds: Vec<(&String, Option<&String>)> = self
            .kind_registry()
            .iter()
            .map(|(keyword, entry)| (keyword, entry.declared.semantic_token.as_ref()))
            .collect();
        kinds.sort();
        kinds.hash(&mut hasher);
        let mut fields: Vec<(&str, &str, String)> = self
            .field_registry()
            .iter()
            .map(|(kind, field, entry)| {
                let field_type = serde_json::to_value(entry.field_type())
                    .map(|value| value.to_string())
                    .unwrap_or_default();
                (kind, field, field_type)
            })
            .collect();
        fields.sort();
        fields.hash(&mut hasher);
        hasher.finish()
    }

    /// Record the current [`LspState::token_signature`]; true when it
    /// differs from the one recorded at the previous recompile.
    pub fn record_token_signature(&mut self) -> bool {
        let signature = self.token_signature();
        let changed = signature != self.last_token_signature;
        self.last_token_signature = signature;
        changed
    }

    /// The session key of the file `uri` names ([`Files::key_of`]).
    pub fn key_of(&self, uri: &Url) -> String {
        self.files.key_of(uri)
    }

    /// The open document `uri` names, whatever spelling of it the client sends.
    pub fn document(&self, uri: &Url) -> Option<&Document> {
        self.files.document(&self.key_of(uri))
    }

    /// What the server and the editor share about each file.
    pub fn files(&self) -> &Files {
        &self.files
    }

    /// `didOpen`: `uri` holding `text` at `version` (nothing after shutdown).
    pub fn open_document(&mut self, uri: &Url, text: &str, version: i32) {
        if self.shutdown {
            return;
        }
        self.files.open(uri, text, version);
    }

    /// `didChange`: `changes` applied in order to the open document `uri`, now at
    /// `version`. Nothing for a document that is not open.
    pub fn change_document(
        &mut self,
        uri: &Url,
        version: i32,
        changes: &[TextDocumentContentChangeEvent],
    ) {
        self.files.change(uri, version, changes);
    }

    /// `didClose`.
    pub fn close_document(&mut self, uri: &Url) {
        self.files.close(uri);
    }

    /// The compiled project readers see: the session's, or its copy while it is out.
    fn project(&self) -> &CompiledProject {
        match &self.project {
            Project::Held(session) => session.project(),
            Project::Out(copy) => copy,
        }
    }

    pub fn graph(&self) -> &Graph {
        self.project().graph()
    }

    /// The text the project was last compiled from for session file `key`:
    /// what a span of the graph or of a diagnostic is a position in. It is
    /// the open buffer as it was when the compile ran, or the file as the
    /// compile read it; never the buffer now (an edit waiting to be
    /// compiled moves every position after it) nor the disk now. `None`
    /// for a file the compile does not hold.
    pub fn compiled_text(&self, key: &str) -> Option<Arc<str>> {
        self.project().source_text(key)
    }

    /// The project's environment: config, spec root, registries, rules.
    pub fn environment(&self) -> &Environment {
        self.project().environment()
    }

    /// The project view reads take (navigation among them): the
    /// session's graph and registries, rooted at its project root; while
    /// the session is out for an update, those of its last complete compile.
    pub fn view(&self) -> ProjectView<'_> {
        ProjectView::of(self.project())
    }

    /// The project session, unless it is out for an update.
    pub fn session(&self) -> Option<&ProjectSession> {
        match &self.project {
            Project::Held(session) => Some(session),
            Project::Out(_) => None,
        }
    }

    /// The version of the buffer the project was compiled from for session
    /// file `key` ([`ProjectSession::buffer`]); `None` for a file compiled
    /// from disk and while the session is out for an update.
    pub fn compiled_version(&self, key: &str) -> Option<i32> {
        self.session()?.buffer(key)?.version
    }

    /// The project session, unless it is out for an update.
    pub fn session_mut(&mut self) -> Option<&mut ProjectSession> {
        match &mut self.project {
            Project::Held(session) => Some(session),
            Project::Out(_) => None,
        }
    }

    /// Take the session out (to update it off the async runtime). Until
    /// [`LspState::set_session`], readers see its last complete graph and
    /// environment. `None` when it is already out.
    pub fn take_session(&mut self) -> Option<ProjectSession> {
        let copy = match &self.project {
            Project::Held(session) => Project::Out(Box::new(session.project().clone())),
            Project::Out(_) => return None,
        };
        match std::mem::replace(&mut self.project, copy) {
            Project::Held(session) => Some(*session),
            Project::Out(_) => None,
        }
    }

    /// While the session is out for a project's first open: let readers see
    /// its loaded `environment` (no graph yet), so what needs only the
    /// environment (the kinds a keyword completion offers) is served before
    /// its sources are read. Nothing when the session is held.
    pub fn show_environment(&mut self, environment: Arc<Environment>) {
        if let Project::Out(copy) = &mut self.project {
            **copy = CompiledProject::unread(environment);
            self.rekey();
        }
    }

    /// Put a session in: one taken out, or a newly opened project. After
    /// shutdown it is dropped (its runtime freed) for an empty one.
    pub fn set_session(&mut self, session: ProjectSession) {
        self.project = Project::Held(Box::new(if self.shutdown {
            self.detached()
        } else {
            session
        }));
        self.rekey();
    }

    pub fn kind_registry(&self) -> &KindRegistry {
        self.registries().kinds()
    }

    pub fn field_registry(&self) -> &FieldRegistry {
        self.registries().fields()
    }

    /// Everything built from the loaded extensions.
    pub fn registries(&self) -> &RegistryBuild {
        self.environment().registries()
    }

    /// The keys of the sources the project was last compiled from (each a
    /// `.spec` file's path from the project root, parsed or unreadable,
    /// open buffers included): what a `use` path may name. While the session
    /// is out for an update, its last complete compile's.
    pub fn source_keys(&self) -> BTreeSet<&str> {
        self.project().source_keys()
    }

    /// Where the project's `.spec` files live (empty with no project).
    pub fn spec_root(&self) -> &Path {
        self.environment().spec_root()
    }

    pub fn shutdown(&mut self) {
        self.shutdown = true;
        self.files.clear();
        // A rename the editor saved and whose event has not come lands now; one not saved is dropped, and its values
        // then read as renamed by hand (E083 names the old path).
        if let Project::Held(session) = &self.project {
            self.pending.flush(session);
        }
        self.pending = Pending::default();
        // Dropping the session frees its graph and its Wasm runtime.
        self.project = Project::Held(Box::new(self.detached()));
        self.rekey();
    }

    pub fn is_shutdown(&self) -> bool {
        self.shutdown
    }

    /// Record what the project reports now and answer what to send
    /// ([`Files::publish_compile`]).
    pub fn publish(&mut self, publication: Publication) -> Vec<Publish> {
        self.files.publish_compile(publication)
    }

    /// Record `specforge.json`'s settings findings and answer the file's whole list
    /// ([`Files::publish_config`]).
    pub fn publish_config(
        &mut self,
        uri: &Url,
        sent: Vec<tower_lsp::lsp_types::Diagnostic>,
        version: Option<i32>,
    ) -> Publish {
        self.files.publish_config(uri, sent, version)
    }

    /// Record what formatting reported and answer what to send now
    /// ([`Files::publish_formatter`]).
    pub fn publish_formatting(&mut self, findings: Findings) -> Option<Publish> {
        self.files.publish_formatter(findings)
    }

    /// Keep `files` keyed from the project root readers see: called by `show_environment`,
    /// `set_session` and `shutdown`, the three places the environment changes.
    fn rekey(&mut self) {
        let sources = self.environment().sources().clone();
        self.files.rekey(&sources);
    }
}

/// A detached session, given `git` when there is one, parsing within `parse_deadline`.
fn detached(git: Option<&SharedGit>, parse_deadline: Deadline) -> ProjectSession {
    let mut session = ProjectSession::detached()
        .with_value_budget(ValueBudget::EDITOR)
        .with_parse_deadline(parse_deadline);
    if let Some(git) = git {
        session = session.with_git(Arc::clone(git));
    }
    session
}
