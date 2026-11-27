//! The recorded test report: how `specforge-report.json` is read and
//! memoized (ADR 0019). The host proves nothing from it (ADR 0394 D5): an
//! entity's coverage status is its standing's (`Standing::status`), which
//! reads no report. A judged rule's `test(..)` input, a pass's `tests`
//! input, `analyze` and an extension command's evidence read it here.

use crate::Environment;
use serde::Deserialize;
use specforge_graph::{Found, GraphBuild};
use specforge_protocol_types::{EntityTests, TestResult, TestResults};
use specforge_registry::{Disk, EntitySnapshot};
use std::collections::BTreeMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

/// The recorded test report, at the project root: `collect` writes it,
/// `analyze`, the judged rules' and passes' test inputs and an extension
/// command's evidence read it.
pub const REPORT_FILE: &str = "specforge-report.json";

/// The recorded test report (`specforge-report.json`): per entity id, the
/// tests `collect` recorded, each with the collector that recorded it. A
/// status outside the protocol's [`TestStatus`] vocabulary, or a test
/// without a name, makes it a report that cannot be used (E045, ADR 0069).
#[derive(Debug, Deserialize, serde::Serialize)]
pub struct TestReport {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub runner: Option<String>,
    pub results: std::collections::BTreeMap<String, ReportedEntity>,
}

/// The tests recorded for one entity.
#[derive(Debug, Deserialize, serde::Serialize)]
pub struct ReportedEntity {
    pub tests: Vec<ReportedTest>,
}

/// One recorded test: the collector's [`TestResult`] and the runner that
/// recorded it.
#[derive(Debug, Deserialize, serde::Serialize)]
pub struct ReportedTest {
    #[serde(flatten)]
    pub result: TestResult,
    /// The collector that recorded the test.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub runner: Option<String>,
}

impl TestReport {
    /// The report as a pass receives it (`PassInput::test_results`): each test's
    /// result without its runner, each entity keyed by its path. A key that is a path, a rooted path or a unique
    /// short form of one of `entities` is re-keyed to the path (ADR 0284); any other key stays as written, naming
    /// no entity, and several keys of one entity are one.
    pub fn results(&self, entities: &EntitySnapshot) -> TestResults {
        let mut results: BTreeMap<String, EntityTests> = BTreeMap::new();
        for (key, entity) in &self.results {
            let id = match entities.find(key) {
                Found::One(path) => path.to_string(),
                _ => key.clone(),
            };
            let tests = entity.tests.iter().map(|t| t.result.clone());
            results
                .entry(id)
                .or_insert_with(|| EntityTests { tests: Vec::new() })
                .tests
                .extend(tests);
        }
        TestResults {
            runner: self.runner.clone(),
            results,
        }
    }
}

/// Why a test report could not be used. It says what happened, not what to
/// make of it: `specforge_ops` decides the kind of failure it is (ADR 0029).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReportError {
    /// The report is there (or was named) but could not be read: what the
    /// OS said.
    Unreadable {
        path: PathBuf,
        io: std::io::ErrorKind,
        detail: String,
    },
    /// The report is not a `specforge-report.json`: not UTF-8, or not the
    /// RES-15 shape.
    Malformed { path: PathBuf, detail: String },
}

impl ReportError {
    pub fn path(&self) -> &Path {
        match self {
            ReportError::Unreadable { path, .. } | ReportError::Malformed { path, .. } => path,
        }
    }

    /// `path` could not be read: `error`, kept by kind.
    pub fn unreadable(path: &Path, error: &std::io::Error) -> Self {
        ReportError::Unreadable {
            path: path.to_path_buf(),
            io: error.kind(),
            detail: error.to_string(),
        }
    }
}

impl std::fmt::Display for ReportError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ReportError::Unreadable { path, detail, .. } => {
                write!(f, "cannot read test results {}: {detail}", path.display())
            }
            ReportError::Malformed { path, detail } => write!(
                f,
                "invalid test results {}: {detail} (expected the RES-15 specforge-report.json shape)",
                path.display()
            ),
        }
    }
}

impl std::error::Error for ReportError {}

impl TestReport {
    /// The report `bytes` hold, named `path` in its errors: not UTF-8 or not the RES-15 shape
    /// is [`ReportError::Malformed`]. The one parser of `specforge-report.json`.
    pub fn parse(path: &Path, bytes: &[u8]) -> Result<TestReport, ReportError> {
        let raw = std::str::from_utf8(bytes).map_err(|_| ReportError::Malformed {
            path: path.to_path_buf(),
            detail: "stream did not contain valid UTF-8".to_string(),
        })?;
        serde_json::from_str(raw).map_err(|e| ReportError::Malformed {
            path: path.to_path_buf(),
            detail: e.to_string(),
        })
    }
}

/// What `specforge-report.json` is to a reader that wants its results: absent (no such file), unusable (E045, with
/// why) or read, as a pass receives it.
pub(crate) enum ReportRead {
    Absent,
    Unusable(String),
    Read(TestResults),
}

impl ReportRead {
    /// What a compile says when `passes` passes read the report and it could not give it: I205 (nothing recorded) or
    /// E045 (unusable); nothing when it was read.
    pub(crate) fn unread(&self, passes: usize) -> Option<specforge_common::Diagnostic> {
        use specforge_common::{Diagnostic, codes};
        match self {
            ReportRead::Read(_) => None,
            ReportRead::Unusable(why) => Some(Diagnostic::new(codes::E045, why.clone())),
            ReportRead::Absent => Some(Diagnostic::new(
                codes::I205,
                format!(
                    "test inputs of {passes} passes were not read: there is no specforge-report.json, run `specforge collect`"
                ),
            )),
        }
    }
}

/// The report at `root`, read through `disk` once: the one reader of a judged rule's `test(..)` input and of a pass
/// that declares the `tests` input.
pub(crate) fn read_report(root: &Path, entities: &EntitySnapshot, disk: &dyn Disk) -> ReportRead {
    let path = root.join(REPORT_FILE);
    match disk.read(&path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => ReportRead::Absent,
        Err(e) => ReportRead::Unusable(ReportError::unreadable(&path, &e).to_string()),
        Ok(bytes) => match TestReport::parse(&path, &bytes) {
            Ok(report) => ReportRead::Read(report.results(entities)),
            Err(e) => ReportRead::Unusable(e.to_string()),
        },
    }
}

/// The entity snapshot of a graph and the recorded test report at a root,
/// memoized. Owned by whoever owns the
/// graph it reads: made only by the [`crate::CompiledProject`] that owns it, one-shot or a session's (ADR 0108; the session ([`crate::ProjectSession`]) starts a fresh one on every update and
/// reload), so "once per compile" holds by construction. The memo is bound
/// to its snapshot when it is made: seeded with the one the owner's checks
/// read ([`Self::of`]), or with one taken from the graph and environment it
/// is made over ([`Self::over`]). Nothing asks it for a snapshot with
/// inputs of its own, so it cannot read a graph other than its owner's.
/// Within one, the report is keyed on its path and content, so a rewritten
/// report is read again.
#[derive(Debug)]
pub(crate) struct RecordedReport {
    entities: Arc<EntitySnapshot>,
    memo: Mutex<Option<Arc<Memo>>>,
}

#[derive(Debug)]
struct Memo {
    path: Option<PathBuf>,
    /// A hash of the report's bytes; `None` without a report.
    content: Option<u64>,
    report: Option<Arc<TestReport>>,
}

/// A copy starts with the report already read, and re-reads it
/// on its own when the report's bytes change (the memo is keyed on content).
impl Clone for RecordedReport {
    fn clone(&self) -> Self {
        let memo = self.memo.lock().unwrap_or_else(|e| e.into_inner()).clone();
        RecordedReport {
            entities: Arc::clone(&self.entities),
            memo: Mutex::new(memo),
        }
    }
}

impl RecordedReport {
    /// A memo seeded with the snapshot its owner's checks read.
    pub(crate) fn of(entities: Arc<EntitySnapshot>) -> Self {
        RecordedReport {
            entities,
            memo: Mutex::default(),
        }
    }

    /// A memo over `graph`, built in `env` (a graph assembled in a test, a
    /// session's graph after an update that skipped the checks): its
    /// snapshot is taken now, with `env`'s registries and spec root.
    pub(crate) fn over(graph: &GraphBuild, env: &Environment) -> Self {
        Self::of(Arc::new(env.entity_snapshot(graph)))
    }

    /// The entity snapshot of the graph this memo reads.
    pub(crate) fn entities(&self) -> &Arc<EntitySnapshot> {
        &self.entities
    }

    /// The recorded report `file` names, read through `disk`: `Ok(None)` without a file name or
    /// when the disk has no such file, an error when it is there but unusable. Read again only
    /// when its bytes changed since the last call; an error is never memoized.
    pub(crate) fn report(
        &self,
        file: Option<&Path>,
        disk: &dyn Disk,
    ) -> Result<Option<Arc<TestReport>>, ReportError> {
        Ok(self.memo(file, disk)?.report.clone())
    }

    /// The memo for the report `file` names as `disk` has it now: one read.
    fn memo(&self, file: Option<&Path>, disk: &dyn Disk) -> Result<Arc<Memo>, ReportError> {
        let path = file.map(Path::to_path_buf);
        let bytes = match &path {
            None => None,
            Some(path) => match disk.read(path) {
                Ok(bytes) => Some(bytes),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
                Err(e) => return Err(ReportError::unreadable(path, &e)),
            },
        };
        let content = bytes.as_deref().map(|bytes| {
            let mut hasher = DefaultHasher::new();
            bytes.hash(&mut hasher);
            hasher.finish()
        });
        let mut slot = self.memo.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(memo) = slot.as_ref()
            && memo.path == path
            && memo.content == content
        {
            return Ok(Arc::clone(memo));
        }
        let report = match (&path, &bytes) {
            (Some(path), Some(bytes)) => Some(Arc::new(TestReport::parse(path, bytes)?)),
            _ => None,
        };
        let memo = Arc::new(Memo {
            path,
            content,
            report,
        });
        *slot = Some(Arc::clone(&memo));
        Ok(memo)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use specforge_protocol_types::{EntityKindDescriptor, ExtensionDeclaration, TestStatus};
    use specforge_registry::{MemoryDisk, RegistryBuild, build_registries};
    use specforge_test_macros::test as specforge_test;

    /// `source` built with the graph inputs of `registries`, as the session builds it.
    fn graph_of(source: &str, registries: &RegistryBuild) -> GraphBuild {
        registries.graph_of(
            [specforge_parser::parse(source, "test.spec")],
            std::collections::HashSet::new(),
        )
    }

    /// The registry build of one extension declaring the testable `behavior` kind.
    fn behavior_registries() -> RegistryBuild {
        let mut declaration = ExtensionDeclaration {
            entities: vec![EntityKindDescriptor {
                name: "behavior".into(),
                keyword: Some("behavior".into()),
                testable: true,
                supports_verify: true,
                ..Default::default()
            }],
            ..Default::default()
        };
        declaration.handshake.name = "@test/behaviors".into();
        declaration.handshake.version = "1.0.0".into();
        let build = build_registries(vec![declaration]);
        assert!(
            build.diagnostics().next().is_none(),
            "{:?}",
            build.diagnostics().collect::<Vec<_>>()
        );
        build
    }

    /// A project whose `behavior` kind is testable, with `login` (one
    /// obligation) and `logout` (none).
    struct Scored {
        graph: GraphBuild,
        registries: RegistryBuild,
    }

    impl Scored {
        fn new() -> Self {
            let registries = behavior_registries();
            Scored {
                graph: graph_of(
                    "behavior login \"Login\" {\n  verify unit \"logs in\"\n}\n\n\
                     behavior logout \"Logout\" {\n}\n",
                    &registries,
                ),
                registries,
            }
        }

        /// The snapshot its compile would seed the memo with.
        fn entities(&self) -> Arc<EntitySnapshot> {
            Arc::new(EntitySnapshot::of(&self.graph, &self.registries))
        }
    }

    fn report(status: &str) -> String {
        format!(
            r#"{{"runner": "r", "results": {{"login": {{"tests": [
                {{"name": "t", "status": "{status}", "verify": "logs in"}}]}}}}}}"#
        )
    }

    #[specforge_test(requirement = "FEATURE-025")]
    #[specforge_test(requirement = "FEATURE-064")]
    #[specforge_test(requirement = "FEATURE-130")]
    fn the_recorded_report_is_memoized_per_content() {
        const FILE: &str = "/p/specforge-report.json";
        let project = Scored::new();
        let entities = project.entities();
        let recorded = RecordedReport::of(Arc::clone(&entities));
        let with = |text: &str| MemoryDisk::new().with_file(FILE, text.as_bytes());
        let at = |disk: &MemoryDisk| recorded.report(Some(Path::new(FILE)), disk);

        // No report: nothing recorded.
        assert!(at(&MemoryDisk::new()).unwrap().is_none());
        // The memo hands out the seeded snapshot, not one of its own.
        assert!(Arc::ptr_eq(recorded.entities(), &entities));

        let disk = with(&report("passed"));
        let first = at(&disk).unwrap().unwrap();
        let second = at(&disk).unwrap().unwrap();
        // One read of the file per call, parsed once.
        assert_eq!(disk.asked().len(), 2);
        assert!(Arc::ptr_eq(&first, &second));

        // Other bytes, read again at once (no mtime to wait for).
        let rewritten = at(&with(&report("failed"))).unwrap().unwrap();
        assert!(!Arc::ptr_eq(&first, &rewritten));
        assert_eq!(
            rewritten.results["login"].tests[0].result.status,
            TestStatus::Failed
        );

        // A malformed report is an error every time: never memoized.
        let malformed = with("{not json");
        assert!(matches!(at(&malformed), Err(ReportError::Malformed { .. })));
        assert!(matches!(at(&malformed), Err(ReportError::Malformed { .. })));

        // Without a file there is no report to read, and the disk is not asked.
        let unasked = MemoryDisk::new();
        assert!(recorded.report(None, &unasked).unwrap().is_none());
        assert!(unasked.asked().is_empty());

        // A memo made over a graph takes its snapshot of that graph, in that environment.
        let root = Path::new("/p");
        let env = Environment::assemble(
            specforge_common::parse_project_config(
                &root.join("specforge.json"),
                r#"{"spec_root": "spec"}"#,
            ),
            specforge_installed::Installed::unread(root),
            crate::ExtensionLoad::NoRuntime,
        );
        let graph = env.graph_of([specforge_parser::parse(
            "behavior login \"Login\" {\n}\n",
            "test.spec",
        )]);
        let over = RecordedReport::over(&graph, &env);
        assert_eq!(over.entities().len(), 1);
        assert!(over.entities().get("login").is_some());
        assert!(
            RecordedReport::over(&env.graph_of([]), &env)
                .entities()
                .is_empty()
        );
    }

    #[specforge_test(requirement = "FEATURE-128")]
    fn the_report_speaks_the_collect_vocabulary() {
        let status_of = |status: &str| {
            let tests: TestReport = serde_json::from_str(&report(status)).unwrap();
            tests.results["login"].tests[0].result.status
        };
        assert_eq!(status_of("passed"), TestStatus::Passed);
        assert_eq!(status_of("failed"), TestStatus::Failed);
        assert_eq!(status_of("skipped"), TestStatus::Skipped);

        let path = Path::new("specforge-report.json");
        let Err(ReportError::Malformed { detail, .. }) =
            TestReport::parse(path, report("pass").as_bytes())
        else {
            panic!("a report saying `pass` must be malformed");
        };
        assert!(detail.contains("unknown variant `pass`"), "{detail}");
        let nameless =
            r#"{"runner": "r", "results": {"login": {"tests": [{"status": "passed"}]}}}"#;
        let Err(ReportError::Malformed { detail, .. }) =
            TestReport::parse(path, nameless.as_bytes())
        else {
            panic!("a test without a name must be malformed");
        };
        assert!(detail.contains("missing field `name`"), "{detail}");
    }
}
