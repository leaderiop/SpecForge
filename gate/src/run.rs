use std::fs::File;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{OnceLock, mpsc};
use std::time::{Duration, Instant};

use crate::change_set::ChangeSet;
use crate::checks::{CHECKS, Check, Selection};
use crate::judge;
use crate::repo::Repo;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// The staged files; checks reaching `Hook` (none compiles the workspace).
    Hook,
    /// The working tree against HEAD; checks reaching `Hook` or `Quick`, by trigger.
    Quick,
    /// Every check reaching `Hook`, `Quick` or `Full`, triggers ignored.
    Full,
    /// `Full`, with nextest's `ci` profile, GitHub log groups and error annotations, and the pinned tools installed
    /// when missing.
    Ci,
    /// Checks reaching `Bootstrap`: a cold clone rebuilds every blob.
    Bootstrap,
}

impl Mode {
    pub fn parse(name: &str) -> Option<Mode> {
        Some(match name {
            "hook" => Mode::Hook,
            "quick" => Mode::Quick,
            "full" => Mode::Full,
            "ci" => Mode::Ci,
            "bootstrap" => Mode::Bootstrap,
            _ => return None,
        })
    }

    /// The nextest profile the tests run under.
    pub fn nextest_profile(self) -> &'static str {
        if self == Mode::Ci { "ci" } else { "gate" }
    }
}

/// A tool a check needs, pinned by the list: in `ci` a missing one is installed, elsewhere the check fails naming the
/// command.
pub struct Tool {
    pub bin: &'static str,
    pub version: Option<&'static str>,
    pub install: &'static str,
}

pub const TREE_SITTER: Tool = Tool {
    bin: "tree-sitter",
    version: Some("0.27.0"),
    install: "cargo install tree-sitter-cli --locked --version 0.27.0",
};
pub const CARGO_AUDIT: Tool = Tool {
    bin: "cargo-audit",
    version: None,
    install: "cargo install cargo-audit --locked",
};

/// How many characters of a failed command's stdout [`Ctx::answer`]'s error carries (the log keeps all of it).
const ANSWER_SHOWN: usize = 400;

/// What a check's `run` gets: the repo, the mode, the change set, the check's log file and the binaries the run
/// builds once.
pub struct Ctx<'a> {
    pub repo: &'a Repo,
    pub mode: Mode,
    pub changes: &'a ChangeSet,
    log: File,
    specforge: &'a OnceLock<Result<PathBuf, String>>,
}

impl<'a> Ctx<'a> {
    /// A quick-mode context for a test, its log a new file at `log`; a `specforge` already filled is what
    /// [`Ctx::specforge`] returns, with no build.
    #[cfg(test)]
    pub(crate) fn for_tests(
        repo: &'a Repo,
        changes: &'a ChangeSet,
        specforge: &'a OnceLock<Result<PathBuf, String>>,
        log: &Path,
    ) -> Ctx<'a> {
        Ctx {
            repo,
            mode: Mode::Quick,
            changes,
            log: File::create(log).expect("a test's log file is creatable"),
            specforge,
        }
    }
}

impl Ctx<'_> {
    /// A command that runs in the repository root.
    pub fn cmd(&self, program: impl AsRef<std::ffi::OsStr>) -> Command {
        let mut cmd = Command::new(program);
        cmd.current_dir(&self.repo.root);
        cmd
    }

    /// Append a line to this check's log.
    pub fn log(&self, text: &str) {
        let _ = writeln!(&self.log, "{text}");
    }

    /// `cmd` with stdout and stderr appended to this check's log, stdin closed; Err names the command and its status.
    pub fn sh(&self, cmd: &mut Command) -> Result<(), String> {
        let shown = describe(cmd);
        self.log(&format!("$ {shown}"));
        let (out, err) = (self.log.try_clone(), self.log.try_clone());
        let (Ok(out), Ok(err)) = (out, err) else {
            return Err("cannot open the log".into());
        };
        let status = cmd
            .stdin(Stdio::null())
            .stdout(out)
            .stderr(err)
            .status()
            .map_err(|e| format!("`{shown}`: {e}"))?;
        if status.success() {
            Ok(())
        } else {
            Err(format!("`{shown}` {status}"))
        }
    }

    /// Like [`Ctx::sh`], but stdout comes back (stderr goes to the log): whether the command succeeded, and what it
    /// printed.
    pub fn capture(&self, cmd: &mut Command) -> Result<(bool, String), String> {
        let shown = describe(cmd);
        self.log(&format!("$ {shown}"));
        let err = self.log.try_clone().map_err(|e| e.to_string())?;
        let output = cmd
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(err)
            .output()
            .map_err(|e| format!("`{shown}`: {e}"))?;
        Ok((
            output.status.success(),
            String::from_utf8_lossy(&output.stdout).into_owned(),
        ))
    }

    /// Like [`Ctx::capture`], but stderr comes back too (and is appended to the log): the whole output, its status
    /// included, for a caller that judges a failed exit by what it said.
    pub fn output(&self, cmd: &mut Command) -> Result<std::process::Output, String> {
        let shown = describe(cmd);
        self.log(&format!("$ {shown}"));
        let output = cmd
            .stdin(Stdio::null())
            .output()
            .map_err(|e| format!("`{shown}`: {e}"))?;
        self.log(String::from_utf8_lossy(&output.stderr).trim_end());
        Ok(output)
    }

    /// For a command that answers on stdout, its reason for a failure included (`specforge … --format json` prints
    /// its error there): stdout on success. On a failure stdout is appended to the log after stderr, and the error
    /// names the command, its status and what it printed, on one line.
    pub fn answer(&self, cmd: &mut Command) -> Result<String, String> {
        let shown = describe(cmd);
        let output = self.output(cmd)?;
        let stdout = String::from_utf8_lossy(&output.stdout).into_owned();
        if output.status.success() {
            return Ok(stdout);
        }
        self.log(stdout.trim_end());
        let said: String = stdout
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .chars()
            .take(ANSWER_SHOWN)
            .collect();
        Err(if said.is_empty() {
            format!("`{shown}` {}", output.status)
        } else {
            format!("`{shown}` {}: {said}", output.status)
        })
    }

    /// The `specforge` binary cargo built, wherever the target directory is: built once per run, from
    /// `cargo build`'s own artifact message (`judge::executable_of`).
    pub fn specforge(&self) -> Result<&Path, String> {
        self.specforge
            .get_or_init(|| self.build("specforge-cli", "specforge"))
            .as_ref()
            .map(PathBuf::as_path)
            .map_err(Clone::clone)
    }

    /// Build the binary `bin` of `package` in the test profile and return where cargo put it, from `cargo build`'s own
    /// artifact message (`judge::executable_of`).
    pub fn build(&self, package: &str, bin: &str) -> Result<PathBuf, String> {
        let mut cmd = self.cmd("cargo");
        // The test profile: dependencies at opt-level 3 (wasmtime above all). The gsd suite runs this binary on every
        // test; with a dev build it took 704s and missed the hook latency budget, with this one 188s.
        cmd.args(["build", "-q", "--profile", "test"]);
        match self.mode {
            // The workspace's own feature set: after the workspace build this finds everything fresh.
            Mode::Full | Mode::Ci => cmd.args(["--workspace", "--bin", bin]),
            _ => cmd.args(["-p", package, "--bin", bin]),
        };
        cmd.args(["--message-format", "json-render-diagnostics"]);
        let (built, messages) = self.capture(&mut cmd)?;
        if !built {
            return Err(format!("building the {bin} binary failed"));
        }
        judge::executable_of(&messages, bin)
            .ok_or_else(|| format!("cargo reported no `{bin}` executable"))
    }

    /// Build `specforge` with the `source-builtins` feature under the `gsd-source` profile, embedding the source-built
    /// `@gsd/core` (`core`) and `@gsd/import` (`import`) components (absolute paths), and return where cargo put it, from
    /// `cargo build`'s own artifact message (`judge::executable_of`): the binary the gsd suite drives (ADR 0395).
    pub fn specforge_from_source(&self, core: &Path, import: &Path) -> Result<PathBuf, String> {
        let mut cmd = self.cmd("cargo");
        // `-p`, never `--workspace`: only the CLI takes the feature, and no workspace build may see it.
        cmd.args([
            "build",
            "-q",
            "--locked",
            "--profile",
            "gsd-source",
            "-p",
            "specforge-cli",
            "--bin",
            "specforge",
            "--features",
            "specforge-cli/source-builtins",
            "--message-format",
            "json-render-diagnostics",
        ])
        .env("SPECFORGE_SOURCE_GSD_CORE_WASM", core)
        .env("SPECFORGE_SOURCE_GSD_IMPORT_WASM", import);
        let (built, messages) = self.capture(&mut cmd)?;
        if !built {
            return Err("building the source-built specforge binary failed".to_string());
        }
        judge::executable_of(&messages, "specforge")
            .ok_or_else(|| "cargo reported no `specforge` executable".to_string())
    }

    /// `<target_dir>/ext`: one target directory for every guest.
    pub fn ext_target(&self) -> PathBuf {
        self.repo.target_dir.join("ext")
    }

    /// The tool is installed (at its pinned version), else (in `ci`) installed now, else Err naming the command.
    pub fn tool(&self, tool: &Tool) -> Result<(), String> {
        let present = || {
            Command::new(tool.bin)
                .arg("--version")
                .output()
                .ok()
                .filter(|o| o.status.success())
                .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
                .is_some_and(|text| tool.version.is_none_or(|v| text.contains(v)))
        };
        if present() {
            return Ok(());
        }
        if self.mode != Mode::Ci {
            return Err(format!("{} is not installed: {}", tool.bin, tool.install));
        }
        let mut words = tool.install.split_whitespace();
        let mut cmd = self.cmd(words.next().unwrap_or("true"));
        cmd.args(words);
        self.sh(&mut cmd)?;
        if present() {
            Ok(())
        } else {
            Err(format!(
                "{} is still missing after: {}",
                tool.bin, tool.install
            ))
        }
    }
}

fn describe(cmd: &Command) -> String {
    std::iter::once(cmd.get_program())
        .chain(cmd.get_args())
        .map(|word| word.to_string_lossy())
        .collect::<Vec<_>>()
        .join(" ")
}

pub enum Outcome {
    Passed,
    Failed(String),
    Skipped,
    /// A check it runs after did not pass (its name).
    Blocked(&'static str),
}

pub struct Report {
    pub outcomes: Vec<(&'static str, Outcome, Duration)>,
    pub log_dir: PathBuf,
}

impl Report {
    pub fn passed(&self) -> bool {
        self.outcomes
            .iter()
            .all(|(_, outcome, _)| matches!(outcome, Outcome::Passed | Outcome::Skipped))
    }

    fn log_of(&self, name: &str) -> String {
        std::fs::read_to_string(self.log_dir.join(format!("{name}.log"))).unwrap_or_default()
    }

    /// The STEP / TIME / RESULT table; in `Ci` each check's log in a `::group::` and a failure as
    /// `::error title=<name>::<fix>`; in `Hook` each failure as `pre-commit: <name>: <proves>` with the log's first
    /// 20 lines and `fix: <fix>`, and nothing when all passed.
    pub fn print(&self, mode: Mode, out: &mut dyn Write) -> io::Result<()> {
        let fix_of = |name: &str| CHECKS.iter().find(|c| c.name == name).map_or("", |c| c.fix);
        let proves_of = |name: &str| {
            CHECKS
                .iter()
                .find(|c| c.name == name)
                .map_or("", |c| c.proves)
        };
        if mode == Mode::Hook {
            for (name, outcome, _) in &self.outcomes {
                let Outcome::Failed(why) = outcome else {
                    continue;
                };
                writeln!(out, "pre-commit: {name}: {}", proves_of(name))?;
                writeln!(out, "    {why}")?;
                for line in self.log_of(name).lines().take(20) {
                    writeln!(out, "    {line}")?;
                }
                writeln!(out, "    fix: {}", fix_of(name))?;
            }
            return Ok(());
        }
        if mode == Mode::Ci {
            for (name, outcome, took) in &self.outcomes {
                if matches!(outcome, Outcome::Skipped) {
                    continue;
                }
                let result = if matches!(outcome, Outcome::Passed) {
                    "ok"
                } else {
                    "FAILED"
                };
                writeln!(out, "::group::{name} ({}s) {result}", took.as_secs())?;
                write!(out, "{}", self.log_of(name))?;
                writeln!(out, "::endgroup::")?;
                if !matches!(outcome, Outcome::Passed) {
                    writeln!(out, "::error title={name}::{}", fix_of(name))?;
                }
            }
        }
        writeln!(out, "\n{:<18} {:>6}  RESULT", "STEP", "TIME")?;
        let mut total = Duration::ZERO;
        for (name, outcome, took) in &self.outcomes {
            total += *took;
            let secs = took.as_secs();
            match outcome {
                Outcome::Skipped => {}
                Outcome::Passed => writeln!(out, "{name:<18} {secs:>5}s  ok")?,
                Outcome::Failed(why) => {
                    writeln!(
                        out,
                        "{name:<18} {secs:>5}s  FAILED ({}; see {}/{name}.log)",
                        brief(why),
                        self.log_dir.display()
                    )?;
                    writeln!(out, "{:<18}         fix: {}", "", fix_of(name))?;
                    let log = std::fs::read_to_string(self.log_dir.join(format!("{name}.log")));
                    if log.is_ok_and(|text| text.contains("No space left on device")) {
                        writeln!(
                            out,
                            "{:<18}         the disk filled, not the code: cargo run -p xtask --bin clean-target, then re-run",
                            ""
                        )?;
                    }
                }
                Outcome::Blocked(by) => writeln!(out, "{name:<18} {secs:>5}s  blocked (by {by})")?,
            }
        }
        writeln!(
            out,
            "{:<18} {:>5}s  (sum of the checks; they overlap)",
            "total",
            total.as_secs()
        )
    }
}

/// The first of a check's failures, and how many more there are.
fn brief(why: &str) -> String {
    let mut failures = why.split("; ");
    let first = failures.next().unwrap_or_default();
    match failures.count() {
        0 => first.to_string(),
        more => format!("{first}; and {more} more"),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum State {
    Pending,
    Running,
    Passed,
    Failed,
    Blocked,
}

/// One selected check as the scheduler sees it: `after` indexes the other selected checks.
pub(crate) struct Step {
    pub compiles: bool,
    pub after: Vec<usize>,
}

pub(crate) struct Wave {
    pub start: Vec<usize>,
    pub blocked: Vec<usize>,
}

/// What to do now (the ordering rule of a run, pure so tests drive it): a pending check whose `after` all passed
/// starts, a compiling one only while none compiles; one with an `after` that failed or was blocked is blocked.
pub(crate) fn schedule(steps: &[Step], states: &[State]) -> Wave {
    let mut compiling = steps
        .iter()
        .zip(states)
        .any(|(s, st)| s.compiles && *st == State::Running);
    let (mut start, mut blocked) = (Vec::new(), Vec::new());
    for (i, step) in steps.iter().enumerate() {
        if states[i] != State::Pending {
            continue;
        }
        if step
            .after
            .iter()
            .any(|&a| matches!(states[a], State::Failed | State::Blocked))
        {
            blocked.push(i);
        } else if step.after.iter().all(|&a| states[a] == State::Passed) {
            if step.compiles {
                if compiling {
                    continue;
                }
                compiling = true;
            }
            start.push(i);
        }
    }
    Wave { start, blocked }
}

/// The file compiling checks take turns on, one per machine and user, whichever worktree they run from.
pub(crate) fn compile_lock_path() -> PathBuf {
    std::env::temp_dir().join("specforge-gate-compile.lock")
}

/// Waits until no other gate on this machine compiles, and holds that turn until the file drops. The OS releases the
/// lock when its holder dies, even a killed one. A lock that cannot be taken only loses the queueing, so the check runs.
pub(crate) fn compile_turn(path: &Path) -> Option<File> {
    let file = File::create(path).ok()?;
    file.lock().ok()?;
    Some(file)
}

/// Whether this run empties the nextest report dir before its checks, so that `dogfood` judges the reports this run
/// writes and no earlier run's (ADR 0374 D5, ADR 0393 D3): when `runs` (whether the run runs a check) holds `dogfood`
/// and every check that writes a report ([`crate::dogfood::REPORTERS`]). Any other run that runs `dogfood` is refused,
/// since it would judge reports of any age, perhaps another tree's; except in `ci`, whose `dogfood` job judges the
/// reports its shards uploaded in the same workflow, fresh by construction.
pub(crate) fn purges_reports(mode: Mode, runs: impl Fn(&str) -> bool) -> Result<bool, String> {
    let reporters = crate::dogfood::REPORTERS;
    if !runs("dogfood") {
        return Ok(false);
    }
    let missing: Vec<&str> = reporters.into_iter().filter(|name| !runs(name)).collect();
    if missing.is_empty() {
        Ok(true)
    } else if mode == Mode::Ci {
        Ok(false)
    } else {
        Err(format!(
            "dogfood judges the JUnit reports this run writes, and {} would not run: cargo gate full --only {},dogfood",
            missing.join(", "),
            reporters.join(",")
        ))
    }
}

/// Whether `--only`'s comma-separated list (every name when `None`) names `check`.
pub(crate) fn named(only: Option<&str>, check: &str) -> bool {
    only.is_none_or(|list| list.split(',').any(|name| name == check))
}

/// The least free space a full run starts with: the build and the tests write about this much, and a disk that
/// fills mid-run fails `tests` with "No space left on device", which reads as a code failure.
const MIN_FREE_KIB: u64 = 8 * 1024 * 1024;

/// Refuse a full run on a nearly full disk. Best effort: no `df`, or output it cannot read, passes.
fn free_space(dir: &std::path::Path) -> Result<(), String> {
    let Ok(out) = std::process::Command::new("df").arg("-k").arg(dir).output() else {
        return Ok(());
    };
    let text = String::from_utf8_lossy(&out.stdout);
    let free = text
        .lines()
        .nth(1)
        .and_then(|l| l.split_whitespace().nth(3))
        .and_then(|f| f.parse::<u64>().ok());
    match free {
        Some(kib) if kib < MIN_FREE_KIB => Err(format!(
            "only {:.1} GB free where the gate writes (needs 8): run `cargo run -p xtask --bin clean-target`",
            kib as f64 / 1048576.0
        )),
        _ => Ok(()),
    }
}

/// Run the checks `mode` selects (only those `only` names when given), at most one compiling check at a time, each
/// after the checks it names. Logs go to `<target_dir>/gate/`. With `since`, the checks are chosen as quick chooses
/// them, from what changed since that revision; they still run as `mode` runs them.
pub fn run(
    mode: Mode,
    repo: &Repo,
    only: Option<&str>,
    since: Option<&str>,
) -> Result<Report, String> {
    for name in only.into_iter().flat_map(|list| list.split(',')) {
        if !CHECKS.iter().any(|c| c.name == name) {
            return Err(format!("no check named `{name}` (cargo gate list)"));
        }
    }
    if matches!(mode, Mode::Full | Mode::Ci) {
        free_space(&repo.target_dir)?;
    }
    let (changes, choosing) = match (mode, since) {
        (_, Some(rev)) => (ChangeSet::since(repo, rev)?, Mode::Quick),
        (Mode::Hook, None) => (ChangeSet::staged(repo)?, mode),
        (Mode::Quick, None) => (ChangeSet::working_tree(repo)?, mode),
        _ => (ChangeSet::default(), mode),
    };
    let mut selections = Vec::new();
    for check in CHECKS {
        selections.push(if !named(only, check.name) {
            Selection::Skip
        } else {
            check.selection(choosing, repo, &changes)?
        });
    }
    let log_dir = repo.target_dir.join("gate");
    std::fs::create_dir_all(&log_dir).map_err(|e| format!("{}: {e}", log_dir.display()))?;
    let runs = |name: &str| {
        CHECKS
            .iter()
            .zip(&selections)
            .any(|(check, selection)| check.name == name && *selection != Selection::Skip)
    };
    if purges_reports(mode, runs)? {
        for report in crate::dogfood::reports(&crate::dogfood::report_dir(
            &repo.root,
            mode.nextest_profile(),
        )) {
            std::fs::remove_file(&report).map_err(|e| format!("{}: {e}", report.display()))?;
        }
    }

    let selected: Vec<usize> = (0..CHECKS.len())
        .filter(|&i| selections[i] != Selection::Skip)
        .collect();
    let steps: Vec<Step> = selected
        .iter()
        .map(|&i| Step {
            compiles: CHECKS[i].compiles,
            after: CHECKS[i]
                .after
                .iter()
                .filter_map(|name| selected.iter().position(|&j| CHECKS[j].name == *name))
                .collect(),
        })
        .collect();

    let specforge = OnceLock::new();
    let mut states = vec![State::Pending; steps.len()];
    let mut results: Vec<Option<(Outcome, Duration)>> = (0..steps.len()).map(|_| None).collect();
    std::thread::scope(|scope| {
        let (done, finished) = mpsc::channel::<(usize, Result<(), String>, Duration)>();
        loop {
            let wave = schedule(&steps, &states);
            for &k in &wave.blocked {
                states[k] = State::Blocked;
                let by = steps[k]
                    .after
                    .iter()
                    .find(|&&a| matches!(states[a], State::Failed | State::Blocked))
                    .map_or("", |&a| CHECKS[selected[a]].name);
                results[k] = Some((Outcome::Blocked(by), Duration::ZERO));
            }
            for &k in &wave.start {
                states[k] = State::Running;
                let (check, selection) = (&CHECKS[selected[k]], &selections[selected[k]]);
                let (done, specforge, changes, log_dir) =
                    (done.clone(), &specforge, &changes, &log_dir);
                scope.spawn(move || {
                    let _turn = check.compiles.then(|| compile_turn(&compile_lock_path()));
                    let began = Instant::now();
                    let result = run_one(check, selection, mode, repo, changes, specforge, log_dir);
                    let _ = done.send((k, result, began.elapsed()));
                });
            }
            let running = states.contains(&State::Running);
            if !running && wave.start.is_empty() && wave.blocked.is_empty() {
                break;
            }
            if !running {
                continue;
            }
            let Ok((k, result, took)) = finished.recv() else {
                break;
            };
            // A CI log shows each check as it ends: a job cancelled at its timeout still says where the time went.
            if matches!(mode, Mode::Ci) {
                let verdict = if result.is_ok() { "passed" } else { "failed" };
                eprintln!(
                    "cargo gate: {} {verdict} in {}s",
                    CHECKS[selected[k]].name,
                    took.as_secs()
                );
            }
            states[k] = if result.is_ok() {
                State::Passed
            } else {
                State::Failed
            };
            results[k] = Some((
                result.map_or_else(Outcome::Failed, |()| Outcome::Passed),
                took,
            ));
        }
    });

    let mut outcomes = Vec::new();
    for (i, check) in CHECKS.iter().enumerate() {
        let outcome = match selected.iter().position(|&j| j == i) {
            Some(k) => results[k]
                .take()
                .unwrap_or((Outcome::Blocked("scheduler"), Duration::ZERO)),
            None => (Outcome::Skipped, Duration::ZERO),
        };
        outcomes.push((check.name, outcome.0, outcome.1));
    }
    Ok(Report { outcomes, log_dir })
}

/// `cargo gate baseline [--only <check>]`: lower `gate/baseline.json`'s sections (`only`: that check's alone) to what
/// the checks find today; never raises an entry. The `specs` section builds the CLI; the `file-size` section reads the
/// tracked files and git's renames since `since` (`HEAD`). Returns the lines to print.
pub fn baseline(
    repo: &Repo,
    only: Option<&str>,
    since: Option<&str>,
) -> Result<Vec<String>, String> {
    if let Some(name) = only
        && !crate::baseline::SECTIONS.contains(&name)
    {
        return Err(format!(
            "`{name}` keeps no baseline ({})",
            crate::baseline::SECTIONS.join(", ")
        ));
    }
    let log_dir = repo.target_dir.join("gate");
    std::fs::create_dir_all(&log_dir).map_err(|e| format!("{}: {e}", log_dir.display()))?;
    let log = File::create(log_dir.join("baseline.log"))
        .map_err(|e| format!("cannot create the log: {e}"))?;
    let (specforge, changes) = (OnceLock::new(), ChangeSet::default());
    let ctx = Ctx {
        repo,
        mode: Mode::Quick,
        changes: &changes,
        log,
        specforge: &specforge,
    };
    crate::steps::write_baseline(&ctx, only, since)
}

fn run_one(
    check: &Check,
    selection: &Selection,
    mode: Mode,
    repo: &Repo,
    changes: &ChangeSet,
    specforge: &OnceLock<Result<PathBuf, String>>,
    log_dir: &Path,
) -> Result<(), String> {
    let log = File::create(log_dir.join(format!("{}.log", check.name)))
        .map_err(|e| format!("cannot create the log: {e}"))?;
    let ctx = Ctx {
        repo,
        mode,
        changes,
        log,
        specforge,
    };
    ctx.log(&format!("# {}: {:?}", check.name, selection));
    let result = (check.run)(&ctx, selection);
    if let Err(why) = &result {
        ctx.log(&format!("FAILED: {why}"));
    }
    result
}

#[cfg(test)]
mod tests;
