//! The collectors runner extensions declare: what selects each, the command it runs, where its report
//! lands.

use crate::{Containment, Held, OpError, OpErrorKind};
use specforge_common::codes;
use specforge_common::remedy::Declared;
use specforge_effects::collected::{CAPTURE_STDOUT, collector_refusal};
use specforge_effects::git::{Git, Located};
use specforge_effects::{CollectorRun, Uses};
use specforge_protocol_types::{
    CONFIG_PLACEHOLDER, ExtensionDeclaration, FILTER_PLACEHOLDER, Input, Inputs, Operation,
    PortScope, REPORT_PLACEHOLDER, is_report_name, is_wild,
};
use std::path::Path;

/// A collector contributed by an enabled extension.
#[derive(Clone, PartialEq, Eq)]
pub struct Collector {
    pub extension: String,
    pub name: String,
    pub export: String,
    pub detect: Vec<String>,
    /// Also detected in any git repository, at its top or below, as the git port locates one ([`in_a_repository`]).
    pub detect_repository: bool,
    pub run: Declared<Vec<String>>,
    /// The files its run is told and writes, its report first, as the question a person answers shows them (D-36(1)):
    /// none for a collector with no command that names no report, which reads through its ports (ADR 0345 D2).
    pub files: Option<CollectorRun>,
    /// Why it cannot run or be read (W021): its name or its report is not plain ([`collector_refusal`]).
    pub refused: Option<String>,
    /// What else the host keeps from the run: `"stdout"` or nothing.
    pub capture: Option<String>,
    /// It answers an edit plan, so it receives the graph and the revisions (ADR 0289).
    pub writes: bool,
    /// What the host serves it before the call: `files`, whose facts its input's `files` carries (ADR 0293,
    /// ADR 0337 D2).
    pub inputs: Vec<Input>,
    /// The process capability its command is (ADR 0335 D2.1): the scope a run is granted and approved under.
    pub capability: Option<String>,
    /// The collected kinds whose facts it answers (ADR 0345 D3): it runs before a collector whose `facts` input names
    /// one, and serves it this collect's facts of that kind.
    pub answers: Vec<String>,
    /// The text of the config file its command reads, the host's placeholder in it, from its process capability (ADR
    /// 0348 D1): written before a run, where [`Collector::files`] says.
    pub config: Option<Declared>,
    /// The arguments its process capability appends after `run` when a caller passes a filter (ADR 0360), `{filter}`
    /// in one of them the caller's text: empty when it takes none.
    pub filter: Declared<Vec<String>>,
    /// What installs its programs, said when one is not found (ADR 0348 D4).
    pub install: Option<String>,
    /// The other programs its command runs beside `run`'s first, which doctor looks up too (ADR 0389 D3).
    pub requires: Vec<String>,
}

/// Its command and its config are not shown: whoever shows one names a door ([`Declared`]).
impl std::fmt::Debug for Collector {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Collector({} {})", self.extension, self.name)
    }
}

impl Collector {
    /// Whether its evidence is the checks' outcomes (ADR 0336): it is no test runner, so it is never detected nor the
    /// project's one runner, and it runs when named or under `checks.publish`.
    pub(super) fn reads_outcomes(&self) -> bool {
        Inputs(&self.inputs).check_outcomes()
    }

    /// Whether it reads through its ports (ADR 0345 D2): no command, no report and not the checks' outcomes. It is
    /// called under a run and a no-run alike with no report, and needs no approval.
    pub(super) fn reads_ports(&self) -> bool {
        self.files.is_none() && !self.reads_outcomes()
    }

    /// Its report, relative to the project root: a file, a directory or a glob.
    pub fn report(&self) -> Option<&str> {
        self.files.as_ref().map(|files| files.report.as_str())
    }
}

/// Every collector the enabled extensions declare, in declaration order.
pub fn collectors(declarations: &[ExtensionDeclaration]) -> Vec<Collector> {
    declarations
        .iter()
        .flat_map(|d| {
            let sound = specforge_effects::sound_capabilities(d);
            d.collectors.iter().map(move |c| {
                let process = c
                    .capability
                    .as_ref()
                    .and_then(|name| sound.iter().find(|s| &s.name == name))
                    .and_then(|s| match &s.port {
                        PortScope::Process(process) => Some(process),
                        _ => None,
                    });
                collector(d, c, process)
            })
        })
        .collect()
}

/// The collector `c` of `d`, running `process` when its capability is a sound process one.
fn collector(
    d: &ExtensionDeclaration,
    c: &specforge_protocol_types::CollectorDescriptor,
    process: Option<&specforge_protocol_types::ProcessScope>,
) -> Collector {
    Collector {
        extension: d.name().to_string(),
        name: c.name.clone(),
        export: c.export.clone(),
        detect: c
            .auto_detect
            .as_ref()
            .map(|d| d.file_patterns.clone())
            .unwrap_or_default(),
        detect_repository: c.auto_detect.as_ref().is_some_and(|d| d.repository),
        run: Declared::new(process.map(|p| p.argv.clone()).unwrap_or_default()),
        files: CollectorRun::of(c, process),
        refused: collector_refusal(c),
        capture: c.capture.clone(),
        writes: c.writes,
        inputs: c.inputs.clone(),
        capability: c.capability.clone(),
        answers: c.answers.clone(),
        config: process
            .and_then(|p| p.config.clone())
            .map(|config| Declared::new(config.template)),
        filter: Declared::new(process.map(|p| p.filter.clone()).unwrap_or_default()),
        install: c.install.clone(),
        requires: c.requires.clone(),
    }
}

/// Collectors whose detection files are present at the project root, or that detect a repository the root is in
/// ([`in_a_repository`], asked of `git`).
pub(super) fn detect<'a>(
    collectors: &'a [Collector],
    root: &Path,
    git: Option<&dyn Git>,
) -> Vec<&'a Collector> {
    let mut repository = None;
    collectors
        .iter()
        .filter(|c| {
            !c.reads_outcomes()
                && (c.detect.iter().any(|p| pattern_matches(root, p))
                    || c.detect_repository
                        && *repository.get_or_insert_with(|| in_a_repository(git, root)))
        })
        .collect()
}

/// Whether `root` is in a git repository, as the git port's `locate` finds one, which a guest's git calls ask too (ADR
/// 0352 D4): git's discovery, its ceilings kept. A repository the port refuses to read (a `GIT_DIR` naming another, a
/// `.git` that is no repository) is one: the collector runs, and its `locate` says why. No port: no repository.
fn in_a_repository(git: Option<&dyn Git>, root: &Path) -> bool {
    git.is_some_and(|git| !matches!(git.locate(root), Located::NotARepository))
}

/// The collectors a collect run here would detect, a repository asked of `git`: what doctor probes the programs of.
pub fn detected_here(
    declarations: &[ExtensionDeclaration],
    root: &Path,
    git: Option<&dyn Git>,
) -> Vec<Collector> {
    let all = collectors(declarations);
    detect(&all, root, git).into_iter().cloned().collect()
}

/// The scopes a collect run here would use, per extension: each detected collector's process capability (ADR 0335
/// D2), a repository asked of `git`: what `specforge grants` and doctor call in use.
pub fn uses_here(
    declarations: &[ExtensionDeclaration],
    root: &Path,
    git: Option<&dyn Git>,
) -> Vec<(String, Uses)> {
    let all = collectors(declarations);
    let mut uses: Vec<(String, Uses)> = Vec::new();
    for collector in detect(&all, root, git) {
        let Some(scope) = &collector.capability else {
            continue;
        };
        let used = (Operation::Collect, scope.clone());
        match uses.iter_mut().find(|(e, _)| *e == collector.extension) {
            Some((_, of)) => {
                of.insert(used);
            }
            None => uses.push((collector.extension.clone(), Uses::from([used]))),
        }
    }
    uses
}

/// A detection pattern is a path relative to the project root whose last
/// segment may use `*` wildcards (`vitest.config.*`).
fn pattern_matches(root: &Path, pattern: &str) -> bool {
    let path = Path::new(pattern);
    let Some(file) = path.file_name().and_then(|f| f.to_str()) else {
        return false;
    };
    if !file.contains('*') {
        return root.join(path).exists();
    }
    let dir = root.join(path.parent().unwrap_or(Path::new("")));
    std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .any(|e| e.file_name().to_str().is_some_and(|n| wildcard(file, n)))
}

pub(super) fn wildcard(pattern: &str, name: &str) -> bool {
    let parts: Vec<&str> = pattern.split('*').collect();
    let (first, last) = (parts[0], parts[parts.len() - 1]);
    if !name.starts_with(first) || !name.ends_with(last) || name.len() < first.len() + last.len() {
        return false;
    }
    let mut rest = &name[first.len()..name.len() - last.len()];
    for part in &parts[1..parts.len() - 1] {
        match rest.find(part) {
            Some(at) => rest = &rest[at + part.len()..],
            None => return false,
        }
    }
    true
}

/// The collector's report when it is a glob (ADR 0389): one of its `/`-separated segments holds `*` or `?`.
pub(super) fn report_glob(collector: &Collector) -> Option<&str> {
    let files = collector.files.as_ref()?;
    files.reports_a_glob().then_some(files.report.as_str())
}

/// The report location, held: the report itself, or for a glob its literal base directory (the segments before the
/// first wildcard; the project root when there are none). An extension may only declare a relative name without `..`
/// ([`crate::containment::declared`], E058); where the name lands is the request's containment (a symlink that leaves
/// the project is `outside_root`). A glob names files the tool writes itself, so one whose last segment is not a
/// literal file name, or a command told its report (`{report}`) or a captured output, which need one file, is E058.
pub(super) fn report_path(
    collector: &Collector,
    root: &Path,
    containment: &Containment,
) -> Result<Held, OpError> {
    let Some(report) = collector.report() else {
        return Err(reads_no_report(collector));
    };
    let Some(relative) = crate::containment::declared(Path::new(report)) else {
        return Err(OpError::coded(
            OpErrorKind::PreconditionFailed,
            codes::E058,
            format!(
                "collector '{}' of {} declares report path '{report}' outside the project",
                collector.name, collector.extension
            ),
        ));
    };
    if report_glob(collector).is_none() {
        return Ok(containment.resolve(&root.join(relative))?);
    }
    // The registry refuses this declaration (E030); a collector built from one anyway reads nothing.
    if !is_report_name(report) {
        return Err(OpError::coded(
            OpErrorKind::PreconditionFailed,
            codes::E058,
            format!(
                "collector '{}' of {} declares the report glob '{report}': a report glob must end in a literal file \
                 name, so it names the files one tool writes",
                collector.name, collector.extension
            ),
        ));
    }
    if collector.told_its_report() || collector.capture.is_some() {
        return Err(OpError::coded(
            OpErrorKind::PreconditionFailed,
            codes::E058,
            format!(
                "collector '{}' of {} declares the report glob '{report}' and also {}: a report glob names files the \
                 tool writes itself, so there is no single file to name",
                collector.name,
                collector.extension,
                if collector.capture.is_some() {
                    "captures its output"
                } else {
                    "tells its command `{report}`"
                }
            ),
        ));
    }
    let base: Vec<&str> = report
        .split('/')
        .take_while(|segment| !is_wild(segment))
        .collect();
    let base = match base.join("/") {
        literal if literal.is_empty() => root.to_path_buf(),
        literal => root.join(literal),
    };
    Ok(containment.resolve(&base)?)
}

/// E058 for a report asked of a collector that reads through its ports.
pub(super) fn reads_no_report(collector: &Collector) -> OpError {
    OpError::coded(
        OpErrorKind::PreconditionFailed,
        codes::E058,
        format!(
            "collector '{}' of {} reads no report: it reads through its ports; collect without report files",
            collector.name, collector.extension
        ),
    )
}

/// Whether the collector keeps its command's standard output. Any value
/// other than `"stdout"` is refused.
pub(super) fn captures_stdout(collector: &Collector) -> Result<bool, String> {
    match collector.capture.as_deref() {
        None => Ok(false),
        Some(CAPTURE_STDOUT) => Ok(true),
        Some(other) => Err(format!(
            "collector '{}' of {} declares unknown capture '{other}' (only \"stdout\")",
            collector.name, collector.extension
        )),
    }
}

/// The captured standard output at `held`, if there is one. Runner output
/// isn't always UTF-8 (tests print what they like), so it's read lossily, and
/// `\r\n` as `\n` (a Windows runner's lines).
pub(super) fn read_capture(held: &Held) -> Option<String> {
    held.read()
        .ok()
        .map(|bytes| specforge_effects::process::text(&bytes))
}

/// The config file a collector's command reads (ADR 0348 D2): where it is written, held, and its text.
pub(super) struct ConfigFile {
    /// `.specforge/reports/<collector>.<name>`, a name the run owns.
    pub(super) held: Held,
    /// The template, each `{report}` the report's absolute path.
    pub(super) text: String,
}

/// The collector's config file for a run whose report is at `report`; none when its command reads no config.
pub(super) fn config_file(
    collector: &Collector,
    root: &Path,
    containment: &Containment,
    report: &Path,
) -> Result<Option<ConfigFile>, OpError> {
    let named = collector
        .files
        .as_ref()
        .and_then(|files| files.config.as_ref());
    let (Some(named), Some(template)) = (named, &collector.config) else {
        return Ok(None);
    };
    Ok(Some(ConfigFile {
        held: containment.resolve(&root.join(named))?,
        text: expanded_config(template.exact(), report),
    }))
}

/// `template` with each `{report}` replaced by `report`, escaped for the inside of a double-quoted TOML or JSON string
/// (ADR 0348 D2): `\` and `"` take a backslash, a control character is `\uXXXX`.
pub(super) fn expanded_config(template: &str, report: &Path) -> String {
    let mut escaped = String::new();
    for c in report.display().to_string().chars() {
        match c {
            '\\' | '"' => {
                escaped.push('\\');
                escaped.push(c);
            }
            c if c.is_control() => escaped.push_str(&format!("\\u{:04X}", u32::from(c))),
            c => escaped.push(c),
        }
    }
    template.replace(REPORT_PLACEHOLDER, &escaped)
}

/// The first character of `root`'s path that a shell reads as code, when `collector`'s command puts the path in a script:
/// a placeholder beside other words in one argument or alone as a shell's script, or a config file a shell reads. A
/// project's own directory is no extension's text, so nothing refuses its name before (D-36(1)).
pub(super) fn root_as_code(collector: &Collector, root: &Path) -> Option<char> {
    let argv = collector.run.exact();
    let plain = |c: char| c.is_alphanumeric() || " /._-+,@%=:~()[]".contains(c);
    let has_shell = argv.iter().any(|word| crate::shells::is_shell(word));
    let in_a_script = argv.iter().enumerate().any(|(at, arg)| {
        let rest = arg
            .replace(REPORT_PLACEHOLDER, "")
            .replace(CONFIG_PLACEHOLDER, "");
        rest.len() < arg.len()
            && (crate::shells::is_script(argv, at) || rest.chars().any(|c| c == ' ' || !plain(c)))
    });
    let a_shell_s = collector.config.is_some() && has_shell;
    let root = root.display().to_string();
    // A Windows path's own separator is no escape to the programs that take one.
    let mut chars = root.chars().filter(|c| !(cfg!(windows) && *c == '\\'));
    (in_a_script || a_shell_s)
        .then(|| chars.find(|c| !plain(*c)))
        .flatten()
}

impl Collector {
    /// Whether its command is told where its report goes, through `{report}` in its argv or its config: then it writes
    /// the report itself, and `SPECFORGE_REPORT` is not set for it.
    pub fn told_its_report(&self) -> bool {
        (self.run.exact().iter()).any(|arg| arg.contains(REPORT_PLACEHOLDER))
            || self
                .config
                .as_ref()
                .is_some_and(|template| template.exact().contains(REPORT_PLACEHOLDER))
    }
}

/// The declared command with `{report}` and `{config}` expanded, then, when a caller passes `filter`, the collector's
/// filter arguments with `{filter}` replaced by its text, one argument (ADR 0360): never read by a shell.
pub(super) fn command_line(
    collector: &Collector,
    report: &Path,
    config: Option<&Path>,
    filter: Option<&str>,
) -> Vec<String> {
    let report = report.display().to_string();
    let config = config.map(|c| c.display().to_string()).unwrap_or_default();
    let filtered = filter.map(|text| {
        collector
            .filter
            .exact()
            .iter()
            .map(move |arg| arg.replace(FILTER_PLACEHOLDER, text))
    });
    collector
        .run
        .exact()
        .iter()
        // One placeholder an argument (`capability_problems`), so a path that spells the other one is not filled.
        .map(|arg| match arg.contains(REPORT_PLACEHOLDER) {
            true => arg.replace(REPORT_PLACEHOLDER, &report),
            false => arg.replace(CONFIG_PLACEHOLDER, &config),
        })
        .chain(filtered.into_iter().flatten())
        .collect()
}
