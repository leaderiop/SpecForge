//! The project a test builds on disk, and the in-process driver over it.
//!
//! A [`TestProject`] is a directory holding `specforge.json` and the files a test writes, plus a second, empty
//! directory a test's processes use as `HOME` ([`TestProject::home`]). It compiles and opens exactly as the
//! surfaces do. [`TestProject::compile`] is what every CLI command holds (the component runtime with the per-user
//! compile cache), and [`TestProject::session`] opens the project as the LSP and watch do (the plain disk), with
//! the runtime MCP and the LSP serve ([`ProjectSession::open`], [`ProjectSession::open_with_runtime`]). MCP reads
//! sources through a contained disk (ADR 0145); its tests go through `specforge_mcp::testing::Served`. With
//! [`TestProject::serving`], both run the extensions an in-process runtime serves instead, installed as a project
//! that enables them has them. Both directories live as long as the value.
//!
//! The CLI driver (`crates/surfaces/cli/tests/support`) and the MCP driver (`specforge_mcp::testing::Served`) take a
//! `TestProject`; nothing else in a test writes `specforge.json`, picks a runtime or calls
//! `CompiledProject::compile`.
//!
//! An [`Assembled`] project is the in-memory counterpart: a graph, an environment rooted where the project is and
//! the diagnostics a test lists, as a compiled project (ADR 0108).
//!
//! [`disk_changed`] takes the files a test wrote as a watcher's batch: [`ProjectSession::changes`], then
//! [`ProjectSession::apply`].

pub mod assembled;
pub mod collected;
pub mod contexts;
pub mod gsd;
pub mod gsd_facts;
pub mod gsd_hosts;
pub mod gsd_prompts;
pub mod gsd_writes;
pub mod items;
pub mod judged;
pub mod keyed;
pub mod routed;
pub mod scoped;
pub mod settings;
pub mod typed;

pub use assembled::Assembled;
pub use collected::{
    CODE, COLLECTED_EXTENSIONS, Collected, NODE, NODE_REPORT, SPEC, UNIT_REPORT, collected_answer,
    collected_wire, stored, stored_with,
};
pub use contexts::{
    CONTEXT_INSTRUCTIONS, CONTEXT_PACK, CONTEXT_PLAN, CONTEXT_STALE, GSD_CONTEXT_SPEC,
    declare_gsd_contexts, gsd_context_builder, gsd_context_project, gsd_context_runtime,
    gsd_context_wire, recording,
};
pub use gsd::{
    GSD_EXTENSION, gsd_history_extension, gsd_history_kinds, gsd_history_runtime,
    gsd_member_history_runtime,
};
pub use gsd_facts::{
    FACTS_EXTENSION, GSD_FACTS_SPEC, LIB_RS, REPORT, gsd_facts_passes, gsd_facts_probe,
    gsd_facts_project, gsd_facts_runtime, gsd_facts_serving, gsd_facts_wire, pass_input,
};
pub use gsd_hosts::{GSD_HOSTS_EXTENSIONS, GsdHosts, gsd_hosts_sources};
pub use gsd_prompts::{GSD_PROMPTS_EXTENSIONS, GsdPrompts, NO_CONTEXT, gsd_prompts_sources};
pub use gsd_writes::{
    CORE, GSD_WRITES_EXTENSIONS, GUARDED, GsdWrites, OTHER, RACED, UI, gsd_writes_answer,
    gsd_writes_wire, revision_of,
};
pub use items::{
    CITES, ITEM_EXTENSIONS, ITEMS, WORKTREE, declare_cites, declare_items, item, item_declarations,
    item_node, items_over, items_runtime, naming, stored_items, stored_items_with,
};
pub use judged::{
    CODE_CORE, GSD_JUDGED, GSD_JUDGED_SPEC, PLAN_CHECK_INPUTS, code_core_builder, code_core_tests,
    declare_gsd_judged, gsd_judged_builder, gsd_judged_project, gsd_judged_rules,
    gsd_judged_runtime, gsd_judged_tests_project, gsd_judged_wire,
};
pub use keyed::{KEY, KEY_NAME, KEYED, keyed_runtime, keyed_url};
pub use routed::{
    GSD_ROUTED_SPEC, ROUTED_TEST, declare_gsd_routed, declare_requirement_thread,
    gsd_routed_builder, gsd_routed_facts, gsd_routed_project, gsd_routed_project_over,
    gsd_routed_runtime, gsd_routed_serving, gsd_routed_wire,
};
pub use scoped::{SCOPED_EXTENSION, scoped_extension, scoped_kinds};
pub use settings::{
    FOLLOWER_EXTENSION, SETTINGS_EXTENSION, follower_extension, settings_config,
    settings_declarations, settings_extension,
};
pub use typed::{TYPED_EXTENSION, declare_rules, typed_extension, typed_kinds, typed_runtime};

use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde_json::{Value, json};
use specforge_common::{ExtensionEntry, ProjectRoot};
use specforge_wasm::WasmRuntime;
use specforge_wasm::testing::InProcessRuntime;

use specforge_effects::SharedGit;

use crate::{CompiledProject, ProjectSession, RuntimeSource, SharedRuntime, Update};

/// A project on disk with its own HOME. Built by value (`TestProject::new().enabling(..).file(..)`); every
/// builder call writes through to disk at once, so the directory is always what the value says.
pub struct TestProject {
    dir: tempfile::TempDir,
    home: tempfile::TempDir,
    /// `specforge.json` as it is on disk, while the project owns it; `None`: no file, or one written verbatim
    /// ([`Self::raw_config`]).
    config: Option<Value>,
    /// The `extensions` a test chose ([`Self::enabling`]); `None`: not chosen.
    extensions: Option<Vec<String>>,
    /// What [`Self::serving`] serves; [`Self::compile`] and [`Self::session`] load into it.
    served: Option<Arc<InProcessRuntime>>,
    /// The git port every load asks of version control ([`Self::with_git`]); none: no port.
    git: Option<SharedGit>,
    /// The counted work each guest call of the component runtime may spend ([`Self::within_work`]); none: the
    /// production limit.
    work_budget: Option<u64>,
}

impl Default for TestProject {
    fn default() -> Self {
        Self::new()
    }
}

impl TestProject {
    /// `{"name": "t", "version": "0.1.0", "extensions": []}` and no other file.
    pub fn new() -> Self {
        let project = TestProject {
            dir: tempfile::TempDir::new().expect("a temp dir"),
            home: tempfile::TempDir::new().expect("a temp dir"),
            config: Some(json!({"name": "t", "version": "0.1.0", "extensions": []})),
            extensions: None,
            served: None,
            git: None,
            work_budget: None,
        };
        project.write_config();
        project
    }

    /// A copy of the directory tree at `fixture` (`tests/fixtures/...`, an example project, the repository's own
    /// `spec/` + `specforge.json`), leaving out `.specforge/` and `target/`. Its `specforge.json`, if any, is kept
    /// verbatim until a builder call edits it.
    pub fn copy_of(fixture: impl AsRef<Path>) -> Self {
        let project = TestProject {
            dir: tempfile::TempDir::new().expect("a temp dir"),
            home: tempfile::TempDir::new().expect("a temp dir"),
            config: None,
            extensions: None,
            served: None,
            git: None,
            work_budget: None,
        };
        copy_tree(fixture.as_ref(), project.root());
        let config = std::fs::read(project.root().join("specforge.json"))
            .ok()
            .and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok())
            .filter(Value::is_object);
        TestProject { config, ..project }
    }

    /// Copy the directory tree at `from` to `to` under the root (leaving out `.specforge/` and `target/`): a project
    /// assembled from parts of another, such as the repository's corpora beside its own `specforge.json`.
    pub fn copy_in(self, from: impl AsRef<Path>, to: &str) -> Self {
        copy_tree(from.as_ref(), &self.root().join(to));
        self
    }

    /// Enable `extensions`, in load order: builtins by name (`@gsd/core`), or what [`Self::serving`]
    /// serves.
    pub fn enabling(mut self, extensions: &[&str]) -> Self {
        self.extensions = Some(extensions.iter().map(|e| e.to_string()).collect());
        self.refresh();
        self
    }

    /// Apply `edit` to `specforge.json` (`spec_root`, `registries`, `inference`, `name`, …). Panics after
    /// [`Self::raw_config`] or [`Self::without_config`].
    pub fn config(mut self, edit: impl FnOnce(&mut Value)) -> Self {
        let config = self
            .config
            .as_mut()
            .expect("config() after raw_config(), without_config() or a copy with no readable specforge.json");
        edit(config);
        self.refresh();
        self
    }

    /// Write `specforge.json` as these bytes exactly: a malformed or partial config.
    pub fn raw_config(mut self, bytes: impl AsRef<[u8]>) -> Self {
        self.config = None;
        self.write("specforge.json", bytes);
        self
    }

    /// No `specforge.json`: the directory itself, with the default configuration (ADR 0053).
    pub fn without_config(mut self) -> Self {
        self.config = None;
        let _ = std::fs::remove_file(self.root().join("specforge.json"));
        self
    }

    /// Write `contents` at `path` (relative to the root), its directories created.
    pub fn file(self, path: &str, contents: impl AsRef<[u8]>) -> Self {
        self.write(path, contents);
        self
    }

    /// [`Self::file`] for each `(path, text)`.
    pub fn files(self, files: &[(&str, &str)]) -> Self {
        for (path, text) in files {
            self.write(path, text);
        }
        self
    }

    /// Serve the extensions `runtime` serves, in process. Each enabled extension that is not a builtin is
    /// installed (`specforge_installed::testing::install_enabled`), so it loads through the production path.
    pub fn serving(mut self, runtime: InProcessRuntime) -> Self {
        self.served = Some(Arc::new(runtime));
        self.refresh();
        self
    }

    /// Bound every guest call of the component runtime this project compiles with by `fuel` counted instructions
    /// (`ComponentRuntime::with_work_budget`): for a test that pins a guest's work on any machine.
    pub fn within_work(mut self, fuel: u64) -> Self {
        self.work_budget = Some(fuel);
        self
    }

    /// Install `names` as [`Self::serving`] would, for a test that passes its own runtime to
    /// [`Self::compile_in`] or [`Self::session_in`].
    pub fn installing(self, names: &[&str]) -> Self {
        let nothing = InProcessRuntime::new();
        let runtime: &dyn WasmRuntime = match &self.served {
            Some(served) => served.as_ref(),
            None => &nothing,
        };
        specforge_installed::testing::install(self.root(), runtime, names);
        self
    }

    /// Install the enabled extensions that are not builtins, as [`Self::serving`] does, for a test that gives its
    /// own runtime to a server or a compile ([`Self::compile_in`], `Served::initialized_in`).
    pub fn installing_enabled(self) -> Self {
        self.install_enabled();
        self
    }

    /// The project directory (where `specforge.json` is).
    pub fn root(&self) -> &Path {
        self.dir.path()
    }

    /// [`ProjectRoot::of`] the root.
    pub fn project_root(&self) -> ProjectRoot {
        ProjectRoot::of(self.root()).expect("the project directory exists")
    }

    /// An empty directory, apart from the root, for the processes a test runs to use as `HOME`.
    pub fn home(&self) -> &Path {
        self.home.path()
    }

    /// The `extensions` [`Self::enabling`] chose, if it was called.
    pub fn enabled(&self) -> Option<&[String]> {
        self.extensions.as_deref()
    }

    /// The in-process runtime [`Self::serving`] serves (recorded calls, limits).
    pub fn served(&self) -> Option<&Arc<InProcessRuntime>> {
        self.served.as_ref()
    }

    /// Write `contents` at `path` now (an edit after the project was built).
    pub fn write(&self, path: &str, contents: impl AsRef<[u8]>) {
        let path = self.root().join(path);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).unwrap_or_else(|e| panic!("{}: {e}", parent.display()));
        }
        std::fs::write(&path, contents).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    }

    /// Remove the file at `path`.
    pub fn remove(&self, path: &str) {
        std::fs::remove_file(self.root().join(path))
            .unwrap_or_else(|e| panic!("remove {path}: {e}"));
    }

    /// The text at `path`.
    pub fn read(&self, path: &str) -> String {
        std::fs::read_to_string(self.root().join(path))
            .unwrap_or_else(|e| panic!("read {path}: {e}"))
    }

    /// `specforge.json` as it is on disk now, parsed.
    pub fn config_on_disk(&self) -> Value {
        serde_json::from_str(&self.read("specforge.json"))
            .unwrap_or_else(|e| panic!("specforge.json is not JSON: {e}"))
    }

    /// Edit `specforge.json` on disk: parse it, apply `edit`, write it back.
    pub fn config_edit(&self, edit: impl FnOnce(&mut Value)) {
        let mut config = self.config_on_disk();
        edit(&mut config);
        self.write(
            "specforge.json",
            serde_json::to_string_pretty(&config).expect("JSON"),
        );
    }

    /// The project directory, its HOME dropped: for a test that hands a directory to code that owns it.
    pub fn into_dir(self) -> tempfile::TempDir {
        self.dir
    }

    /// The project compiled as every CLI command compiles it: the served runtime, else the component runtime with
    /// the per-user compile cache.
    pub fn compile(&self) -> CompiledProject {
        self.compile_in(self.runtime())
    }

    /// [`Self::compile`], asserting that every [`Self::enabled`] extension is among the declarations the registry
    /// build holds (names the missing ones).
    pub fn loaded(&self) -> CompiledProject {
        let compiled = self.compile();
        let declared: Vec<&str> = compiled
            .environment()
            .registries()
            .declarations()
            .iter()
            .map(|d| d.name())
            .collect();
        let missing: Vec<&str> = self
            .enabled()
            .unwrap_or_default()
            .iter()
            .filter_map(|entry| match ExtensionEntry::parse(entry) {
                ExtensionEntry::Named(name) => Some(name),
                ExtensionEntry::File { name, .. } => name,
            })
            .filter(|name| !declared.contains(name))
            .collect();
        assert!(
            missing.is_empty(),
            "enabled but not loaded: [{}] (loaded: [{}]); diagnostics: {:?}",
            missing.join(", "),
            declared.join(", "),
            compiled.diagnostics()
        );
        compiled
    }

    /// The same project, every compile, environment and session of it asking `git` of version control (a
    /// `specforge_effects::testing::FakeGit`), as a surface gives its git port (ADR 0335).
    pub fn with_git(mut self, git: SharedGit) -> Self {
        self.git = Some(git);
        self
    }

    /// The project compiled with `runtime`.
    pub fn compile_in(&self, runtime: SharedRuntime) -> CompiledProject {
        self.compile_with(runtime, self.git.clone())
    }

    /// The project compiled with `runtime`, asking `git` (none: no git port) instead of [`Self::with_git`]'s.
    pub fn compile_with(&self, runtime: SharedRuntime, git: Option<SharedGit>) -> CompiledProject {
        self.record_declarations(&*runtime);
        CompiledProject::compile_through(
            self.load(Some(runtime), git),
            &specforge_registry::PlainDisk,
        )
    }

    /// The project's environment loaded in `runtime`, as [`Self::compile_in`] loads it.
    pub fn environment_in(&self, runtime: SharedRuntime) -> crate::Environment {
        self.record_declarations(&*runtime);
        self.load(Some(runtime), self.git.clone())
    }

    /// The project compiled with no runtime: no extension loads (structure only).
    pub fn compile_bare(&self) -> CompiledProject {
        CompiledProject::compile_through(
            self.load(None, self.git.clone()),
            &specforge_registry::PlainDisk,
        )
    }

    /// The project opened as the LSP and watch open it (the plain disk): the served runtime, else the
    /// project's own ([`crate::RuntimeSource::project`]).
    pub fn session(&self) -> ProjectSession {
        match &self.served {
            Some(served) => self.open(RuntimeSource::Fixed(Some(
                Arc::clone(served) as SharedRuntime
            ))),
            None => self.open(RuntimeSource::project()),
        }
    }

    /// The project opened with `runtime` for every load.
    pub fn session_in(&self, runtime: SharedRuntime) -> ProjectSession {
        self.record_declarations(&*runtime);
        self.open(RuntimeSource::Fixed(Some(runtime)))
    }

    /// The project opened with no runtime.
    pub fn session_bare(&self) -> ProjectSession {
        self.open(RuntimeSource::Fixed(None))
    }

    /// The project's environment in `runtime`, asking `git`, parsing source within a counted deadline.
    fn load(&self, runtime: Option<SharedRuntime>, git: Option<SharedGit>) -> crate::Environment {
        let env = crate::Environment::load(&self.project_root(), runtime)
            .with_parse_deadline(specforge_source::COUNTED_DEADLINE);
        match git {
            Some(git) => env.with_git(git),
            None => env,
        }
    }

    /// The project opened from `source`, parsing source within a counted deadline, a surface's way when it has a
    /// git port: into a detached session that holds it.
    fn open(&self, source: RuntimeSource) -> ProjectSession {
        match &self.git {
            Some(git) => {
                let mut session = ProjectSession::detached().with_git(Arc::clone(git));
                session.reopen(&self.project_root(), source, |_| {});
                session
            }
            None => ProjectSession::open_from(&self.project_root(), source),
        }
    }

    /// The runtime every CLI command compiles with (the component runtime with the per-user compile cache), unless a
    /// test serves its own: for a test that loads the environment itself.
    pub fn runtime(&self) -> SharedRuntime {
        match &self.served {
            Some(served) => Arc::clone(served) as SharedRuntime,
            None => self.component_runtime(),
        }
    }

    /// The component runtime every CLI command compiles with, as its concrete type (for a test that asks it what it
    /// loaded), bounded by [`Self::within_work`] when a test set it.
    pub fn component_runtime(&self) -> Arc<specforge_component::ComponentRuntime> {
        match self.work_budget {
            Some(fuel) => Arc::new(
                specforge_component::ComponentRuntime::with_user_cache().with_work_budget(fuel),
            ),
            None => component_runtime(),
        }
    }

    /// Bring the disk up to the value: `specforge.json`, and the installs a served runtime needs.
    fn refresh(&self) {
        self.write_config();
        if self.served.is_some() {
            self.install_enabled();
        }
    }

    /// Install what `specforge.json` enables and is neither a builtin nor a `.wasm` file, as [`Self::serving`] does.
    fn install_enabled(&self) {
        match &self.served {
            Some(served) => self.install_in(served.as_ref()),
            None => self.install_in(&InProcessRuntime::new()),
        }
    }

    /// Install the enabled extensions that are neither builtins nor `.wasm` files, each recording the version and
    /// peers `runtime` serves for it: for a test whose own runtime is built beside the project.
    pub fn install_in(&self, runtime: &dyn WasmRuntime) {
        let entries: Vec<String> = match (&self.extensions, &self.config) {
            (Some(chosen), _) => chosen.clone(),
            (None, Some(config)) => config["extensions"]
                .as_array()
                .map(|a| {
                    a.iter()
                        .filter_map(|e| e.as_str().map(str::to_string))
                        .collect()
                })
                .unwrap_or_default(),
            // A raw config: what is on disk.
            (None, None) => {
                specforge_common::read_project_config(self.root())
                    .config
                    .extensions
            }
        };
        specforge_installed::testing::install_enabled(
            self.root(),
            &entries,
            &crate::builtins(),
            runtime,
        );
    }

    /// Make the lock entries record the version and peers `runtime` serves for the installed modules, when it is
    /// the in-process runtime: what an install of those extensions would have recorded.
    pub fn record_declarations(&self, runtime: &dyn WasmRuntime) {
        if InProcessRuntime::of(runtime).is_some() {
            specforge_installed::testing::record_declarations(self.root(), runtime);
        }
    }

    /// Write `specforge.json`, its `extensions` merged in. It is what `specforge init` writes: pretty-printed,
    /// with a trailing newline.
    fn write_config(&self) {
        let Some(config) = &self.config else {
            return;
        };
        let mut config = config.clone();
        if let Some(extensions) = &self.extensions {
            config["extensions"] = json!(extensions);
        }
        let mut text = serde_json::to_string_pretty(&config).expect("a config serializes");
        text.push('\n');
        self.write("specforge.json", text);
    }
}

/// The component runtime every CLI command compiles with: the builtins, with the per-user compile cache. For a test
/// that builds its project apart from a [`TestProject`].
pub fn component_runtime() -> Arc<specforge_component::ComponentRuntime> {
    Arc::new(specforge_component::ComponentRuntime::with_user_cache())
}

/// The project at `root`, a directory a test owns (moved, renamed, built apart from a [`TestProject`]), compiled with
/// `runtime`.
pub fn compile_at(root: &Path, runtime: Option<SharedRuntime>) -> CompiledProject {
    CompiledProject::compile(
        &ProjectRoot::of(root).expect("the project directory exists"),
        runtime,
    )
}

/// Copy the tree at `from` to `to`, leaving out `.specforge` and `target`.
fn copy_tree(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap_or_else(|e| panic!("{}: {e}", to.display()));
    for entry in std::fs::read_dir(from).unwrap_or_else(|e| panic!("{}: {e}", from.display())) {
        let entry = entry.expect("a directory entry");
        let name = entry.file_name();
        if name == ".specforge" || name == "target" {
            continue;
        }
        let (source, target) = (entry.path(), to.join(&name));
        if source.is_dir() {
            copy_tree(&source, &target);
        } else {
            std::fs::copy(&source, &target).unwrap_or_else(|e| panic!("{}: {e}", source.display()));
        }
    }
}

/// What a test wrote, created or deleted at the sources `keys` (each a key), taken the way
/// watch and the LSP take a watcher's batch: [`ProjectSession::changes`] of those paths, then
/// [`ProjectSession::apply`]. `None` when nothing the paths reach differs from what the session read (a file the
/// test did not touch, an excluded or undiscovered one) and for a detached session.
pub fn disk_changed(session: &mut ProjectSession, keys: &[impl AsRef<str>]) -> Option<Update> {
    let sources = session.inputs().sources()?;
    let paths: Vec<PathBuf> = keys.iter().map(|key| sources.path(key.as_ref())).collect();
    let changes = session.changes(paths.iter().map(PathBuf::as_path));
    session.apply(&changes)
}

/// [`disk_changed`] of `names`, each a key under the directory `dir` of the project (a `spec_root`).
pub fn disk_changed_under(
    session: &mut ProjectSession,
    dir: &str,
    names: &[impl AsRef<str>],
) -> Option<Update> {
    let keys: Vec<String> = names
        .iter()
        .map(|n| format!("{dir}/{}", n.as_ref()))
        .collect();
    disk_changed(session, &keys)
}
