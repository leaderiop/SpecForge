//! The LSP's one reaction to a change the client reports (ADR 0035 D6, ADR 0043, ADR 0099): apply it to
//! the project session, publish what the project reports, then, when what the session is built
//! from moved, ask the editor to watch it and catch up on what changed on disk while it did not,
//! and last tell the editor its highlighting may be stale. Opening the workspace and closing a
//! document are reactions too. Everything is told to the editor through the [`Editor`] port.
//!
//! The reaction is synchronous (ADR 0043, amending ADR 0023 D8): it reads files and runs the
//! checks, so it runs on the blocking pool, one change at a time. It takes the state's lock
//! only briefly, with the blocking accessors, and never holds it while it talks to the editor;
//! readers meanwhile see a copy of the session's last complete compile. It must not
//! be called from an async task.

use std::path::PathBuf;
use std::sync::Arc;

use tokio::sync::RwLock;
use tower_lsp::lsp_types::*;

use specforge_project::RuntimeSource;
use specforge_watch::{Follower, Following};

use crate::LspState;
use crate::changes::{Applied, Change, Plan};
use crate::editor::{Editor, WorkDone};

/// What every change to the project session is reacted to by. The backend holds one behind an
/// async mutex, which is the queue changes wait in (ADR 0043 D4).
pub struct Reaction<E> {
    editor: E,
    state: Arc<RwLock<LspState>>,
    /// Where an opened project's extension runtime comes from: the project's own component
    /// runtime in production (`RuntimeSource::project()`), the in-process runtime in tests.
    runtime: RuntimeSource,
    /// The watchers the editor holds for the server ([`crate::watchers`]).
    following: Following<Vec<FileSystemWatcher>>,
    /// The `specforge.json` buffers the editor holds open: checked as they are typed, never compiled as a source
    /// ([`crate::config_document`]).
    configs: std::collections::BTreeSet<Url>,
    /// The `specforge.json` files last published with findings: a file nobody holds open is published to only
    /// to show or to clear them.
    shown: std::collections::BTreeSet<Url>,
}

impl<E: Editor> Reaction<E> {
    /// A reaction to the changes of the session `state` holds, told to `editor`; a project it
    /// opens gets its runtime from `runtime`.
    pub fn new(editor: E, state: Arc<RwLock<LspState>>, runtime: RuntimeSource) -> Self {
        Self {
            editor,
            state,
            runtime,
            following: Following::default(),
            configs: Default::default(),
            shown: Default::default(),
        }
    }

    /// What of `change` is the project session's to apply: a `specforge.json` buffer is checked and
    /// published here instead ([`crate::config_document`]), and closing one clears what was published. A source
    /// document's buffer is held for placing and never applied: opening, typing in or closing one rebuilds nothing
    /// ([`crate::source_document`]), except what a pending rename that edits it shows and lands (`crate::pending`).
    fn sources_of(&mut self, change: Change) -> Option<Change> {
        let renamed = |state: &crate::LspState, uri: &Url| {
            !crate::source_document::is_source(state, uri)
                || state.pending().touches(&state.key_of(uri))
        };
        match change {
            Change::Edited(uris) => {
                let (configs, sources): (Vec<Url>, Vec<Url>) = {
                    let state = self.state.blocking_read();
                    uris.into_iter()
                        .filter(|uri| renamed(&state, uri))
                        .partition(|uri| crate::config_document::is_config(&state, uri))
                };
                for uri in configs {
                    self.configs.insert(uri.clone());
                    self.publish_config(&uri);
                }
                (!sources.is_empty()).then_some(Change::Edited(sources))
            }
            Change::Closed(uri)
                if crate::config_document::is_config(&self.state.blocking_read(), &uri) =>
            {
                // Closed, the file is checked as saved: what the buffer showed is replaced, not cleared.
                self.configs.remove(&uri);
                self.publish_config(&uri);
                None
            }
            Change::Closed(uri) if !renamed(&self.state.blocking_read(), &uri) => None,
            change => Some(change),
        }
    }

    /// Publish the settings diagnostics of `specforge.json` `uri`: the open buffer's, else the file's. The one
    /// publisher of them ([`crate::config_document::is_finding`]), recorded as the file's config part and sent
    /// with its compile part ([`crate::LspState::publish_config`]), so neither replaces the other (D-26(4)).
    fn publish_config(&mut self, uri: &Url) {
        let (diagnostics, version) = {
            let state = self.state.blocking_read();
            let version = state.document(uri).and_then(|d| d.version());
            (crate::config_document::diagnostics(&state, uri), version)
        };
        if diagnostics.is_empty() && !self.shown.remove(uri) && !self.configs.contains(uri) {
            return;
        }
        if !diagnostics.is_empty() {
            self.shown.insert(uri.clone());
        }
        let send = self
            .state
            .blocking_write()
            .publish_config(uri, diagnostics, version);
        self.editor
            .publish(send.uri, send.diagnostics, send.version);
    }

    /// Ask an editor that takes watchers from the server to watch exactly `watchers`; any other is asked nothing, and
    /// nothing is refused.
    fn watch(&mut self, watchers: &[FileSystemWatcher]) -> Result<(), String> {
        if !self.state.blocking_read().client().watched_files {
            return Ok(());
        }
        self.editor.watch(watchers)
    }

    /// Show a step of the indexing to an editor that shows progress.
    fn progress(&mut self, step: WorkDone) {
        if self.state.blocking_read().client().work_done {
            self.editor.progress(step);
        }
    }

    /// The workspace opens (`initialized`) at `root`, or with no root: the project `root` is in
    /// (`specforge_common::ProjectRoot::of`), else nothing opens (a path that does not exist). The editor watches every
    /// `.spec`, config and lock file, is shown the indexing's progress while the project opens
    /// ([`Change::Open`], with everything [`Self::react`] does after it: the project opened
    /// holding the open buffers, the project's diagnostics published, its watchers followed), and is told how
    /// many extensions, kinds and files were loaded.
    pub fn open(&mut self, root: Option<PathBuf>) {
        let defaults = crate::watchers::default_watchers();
        if self.watch(&defaults).is_ok() {
            self.following = Following::new(defaults);
        }
        self.progress(WorkDone::Begin {
            title: "specforge: indexing workspace".into(),
        });
        let Some(root) = root else {
            self.editor.log(
                MessageType::INFO,
                "specforge-lsp initialized (no root_uri)".into(),
            );
            self.progress(WorkDone::End { message: None });
            return;
        };
        // A folder inside a project opens that project, as the CLI and MCP find it, spelled as
        // the editor spells its files; a folder in no project opens as given.
        let root = match specforge_common::ProjectRoot::of(&root) {
            Ok(root) => root,
            Err(e) => {
                self.editor.log(
                    MessageType::WARNING,
                    format!("specforge-lsp: no project opened: {e}"),
                );
                self.progress(WorkDone::End { message: None });
                return;
            }
        };
        let applied = self.react(Change::Open(root));
        let opened = applied.is_some();
        if applied.is_some_and(|applied| !applied.inputs_changed) {
            // The open put the editor on the static watchers (above): follow the project's,
            // whatever the update says about its inputs. When it did say they moved, `react`
            // has followed already, and a refused set is asked for once per follow.
            self.follow();
        }
        let (ext_count, kind_count, file_count, spec_root) = {
            let st = self.state.blocking_read();
            (
                st.registries().declarations().len(),
                st.kind_registry().len(),
                st.session().map_or(0, |s| s.project().file_count()),
                st.spec_root().to_string_lossy().into_owned(),
            )
        };
        if opened && ext_count > 0 {
            // The lsp_initialized announcement: its payload is the extension and entity kind
            // counts.
            self.editor.log(
                MessageType::INFO,
                format!(
                    "specforge-lsp: loaded {ext_count} extension(s), {kind_count} entity kind(s)"
                ),
            );
        }
        // A line a person reads: specforge.json's spec root with a credential it holds masked on the raw text, then
        // on one line, every control character escaped (D-19; the watchers keep it as written: a path the editor
        // acts on).
        let spec_root = specforge_common::remedy::printable(&spec_root);
        self.editor.log(
            MessageType::INFO,
            format!("specforge-lsp: indexed {file_count} .spec files from {spec_root}"),
        );
        self.progress(WorkDone::End {
            message: Some(format!("{file_count} files")),
        });
    }

    /// Apply `change` to the project session and tell the editor what it did:
    /// - the diagnostics the project reports now are published (a closed document's file
    ///   always, as the project reports it);
    /// - an environment reload is announced;
    /// - when what the session is built from moved, the watchers follow and the session
    ///   catches up ([`Change::CatchUp`]);
    /// - an editor whose highlighting went stale is asked to refresh it.
    ///
    /// `None` when there was nothing to apply, or the update panicked (the session is then lost
    /// for a detached one, and the editor is told).
    pub fn react(&mut self, change: Change) -> Option<Applied> {
        let change = self.sources_of(change)?;
        let opens = matches!(change, Change::Open(_));
        let applied = self.apply(change);
        if let Some(applied) = &applied {
            if applied.environment {
                // The environment loaded again: `specforge.json` (its open buffers, else the file) is checked
                // against it.
                let mut configs: Vec<Url> = self.configs.iter().cloned().collect();
                if configs.is_empty() {
                    let path = {
                        let state = self.state.blocking_read();
                        crate::config_document::config_path(&state)
                    };
                    if path.is_file() {
                        configs.push(crate::uri::uri_of(&path));
                    }
                }
                for uri in configs {
                    self.publish_config(&uri);
                }
            }
            if applied.environment && !opens {
                // The environment loaded again (hardening-plan H4 / R-5): the spec root
                // re-indexed and everything republished.
                let n = self.state.blocking_read().registries().declarations().len();
                self.editor.log(
                    MessageType::INFO,
                    format!(
                        "specforge-lsp: extension environment changed, reloaded {n} extension(s)"
                    ),
                );
            }
            if applied.inputs_changed {
                self.follow();
            }
        }
        self.refresh_tokens_if_stale();
        if applied.is_some() {
            let client = self.state.blocking_read().client();
            if client.lens_refresh {
                self.editor.refresh_lenses();
            }
            if client.graph_changed {
                self.editor.graph_changed();
            }
        }
        applied
    }

    /// Apply `change` to the session, the one `specforge watch` holds, and publish everything
    /// the project reports now: the diagnostics `specforge check` reports for the same sources
    /// and buffers. What the change asks of the session is [`Plan::of`]'s to say.
    ///
    /// The session does synchronous file reads and whole-graph checks: it is taken out of the
    /// state (a brief write lock), updated without any lock held, and put back. Meanwhile
    /// readers see its last complete graph and environment (C4-05). A project is reopened in the
    /// session's place, its environment shown to readers before the sources are read (ADR 0023
    /// D6, ADR 0109).
    fn apply(&mut self, change: Change) -> Option<Applied> {
        let (session, plan) = {
            let mut st = self.state.blocking_write();
            let plan = Plan::of(change, &st)?;
            (st.take_session()?, plan)
        };

        // A project opened in the session's place loads its environment first and shows it to
        // readers before the sources are read: the kinds and fields keyword completion offers
        // need no `.spec` file, so they are answered while indexing runs (CONTEXT: Environment).
        // Its buffers are carried over, built in its one cold build.
        let state = Arc::clone(&self.state);
        let runtime = self.runtime.clone();
        let updated = crate::unwind::unwinding(move || {
            let mut session = session;
            let applied = plan.apply(&mut session, runtime, |environment| {
                state
                    .blocking_write()
                    .show_environment(Arc::clone(environment))
            });
            (session, applied)
        });
        let (session, applied) = match updated {
            Ok(updated) => updated,
            Err(panic) => return self.lose_session(panic),
        };
        self.state.blocking_write().set_session(session);
        // Every session verifies its updates in a debug build (ADR 0032): a rebuild that
        // differs from a cold build is reported here, after the session is back so the state
        // stays whole.
        for divergence in &applied.divergences {
            self.editor.log(
                MessageType::ERROR,
                format!("an incremental rebuild diverged from a cold build: {divergence}"),
            );
        }
        for told in &applied.told {
            self.editor.log(MessageType::WARNING, told.clone());
        }
        self.publish(&applied);
        debug_assert!(
            applied.divergences.is_empty(),
            "{} divergences",
            applied.divergences.len()
        );
        Some(applied)
    }

    /// An update panicked: the session is lost, so the state falls back to an empty one rather
    /// than a stale copy.
    fn lose_session(&mut self, panic: String) -> Option<Applied> {
        let mut state = self.state.blocking_write();
        let detached = state.detached();
        state.set_session(detached);
        drop(state);
        self.editor.log(
            MessageType::ERROR,
            format!("specforge-lsp: recompile failed: {panic}"),
        );
        None
    }

    /// What the session is built from moved: the editor watches it now, then the session
    /// catches up on what changed on disk while it did not ([`Change::CatchUp`]), again while
    /// that catch-up moves it ([`Following`], ADR 0099).
    fn follow(&mut self) {
        let mut following = std::mem::take(&mut self.following);
        following.follow(&mut Rewatch(self));
        self.following = following;
    }

    /// Publish what `applied` says the project reports now ([`Applied::publication`]). What is
    /// published is kept: code actions act on it.
    fn publish(&mut self, applied: &Applied) {
        let publication = applied.publication(&self.state.blocking_read());
        let Some(publication) = publication else {
            return;
        };
        let sends = self.state.blocking_write().publish(publication);
        for send in sends {
            self.editor
                .publish(send.uri, send.diagnostics, send.version);
        }
    }

    /// After a recompile: when the graph changed in anything semantic tokens depend on (entity
    /// IDs, kinds, titles, the kind registry's classification), ask an editor that declared
    /// refreshSupport to request them again. The LSP does not subscribe to watch deltas; this
    /// is how open editors learn their highlighting went stale.
    fn refresh_tokens_if_stale(&mut self) {
        let (stale, supported) = {
            let mut st = self.state.blocking_write();
            (st.record_token_signature(), st.client().tokens_refresh)
        };
        if stale && supported {
            self.editor.refresh_tokens();
        }
    }
}

/// The reaction as what [`Following`] moves: the editor's watchers and the session's catch-up.
struct Rewatch<'a, E>(&'a mut Reaction<E>);

impl<E: Editor> Follower for Rewatch<'_, E> {
    type Watched = Vec<FileSystemWatcher>;

    /// Every file the project is built from ([`crate::watchers::file_watchers`]).
    fn wanted(&self) -> Option<Vec<FileSystemWatcher>> {
        let st = self.0.state.blocking_read();
        let session = st.session()?;
        Some(crate::watchers::file_watchers(
            session.inputs(),
            st.client().relative_patterns,
        ))
    }

    fn watch(&mut self, wanted: &Vec<FileSystemWatcher>) -> Result<(), String> {
        self.0.watch(wanted)
    }

    /// An editor that refuses keeps the static watchers, and is told why.
    fn refused(&mut self, reason: String, _was: Vec<FileSystemWatcher>) -> Vec<FileSystemWatcher> {
        let defaults = crate::watchers::default_watchers();
        let _ = self.0.watch(&defaults);
        self.0.editor.log(
            MessageType::WARNING,
            format!(
                "specforge-lsp: the editor refused the project's file watchers ({reason}); it watches every .spec, config and lock file instead"
            ),
        );
        defaults
    }

    fn catch_up(&mut self) -> bool {
        self.0
            .apply(Change::CatchUp)
            .is_some_and(|applied| applied.inputs_changed)
    }
}
