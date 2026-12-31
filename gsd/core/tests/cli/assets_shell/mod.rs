//! The assets' shell lines, run under bash with a `PATH` that holds no jq and no node: `--pick` reads, the batch list
//! as tab-separated lines, and the checks once written with jq.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use serde_json::{Value, json};

use crate::harness::Project;

mod answers;
mod audits;
mod batch;
mod commits;
mod counts;
mod discuss;
mod dispatch;
mod execute_edits;
mod gate_verbs;
mod gates;
mod milestone_edits;
mod new_milestone;
mod new_project;
mod pick;
mod plan_checks;
mod plan_edits;
mod planner_edit;
mod probe;
mod relics;
mod researchers;
mod review;
mod roadmap;
mod scripts;
mod search;
mod shapes;
mod spec;
mod stall;
mod tdd_record;
mod typed;
mod verify_edits;

/// The tools the `--pick` lines call besides `specforge`: no jq.
const PICK_TOOLS: &[&str] = &[
    "git", "cat", "grep", "head", "tail", "sed", "awk", "cut", "tr", "wc", "sort", "paste", "env",
    "date", "mktemp", "mv", "rm",
];

/// `bash` with a `PATH` of the named tools and `specforge` alone.
pub(super) struct Shell {
    bash: PathBuf,
    bin: tempfile::TempDir,
}

fn which(tool: &str) -> Option<PathBuf> {
    let out = Command::new("sh")
        .args(["-c", &format!("command -v {tool}")])
        .stdin(Stdio::null())
        .output()
        .ok()?;
    let path = String::from_utf8_lossy(&out.stdout).trim().to_string();
    (out.status.success() && path.starts_with('/')).then(|| PathBuf::from(path))
}

impl Shell {
    /// `bash` with a `PATH` of [`PICK_TOOLS`] and `specforge` (`SPECFORGE_BIN`), and no jq: a line that
    /// still ran jq would print nothing.
    fn without_jq() -> Shell {
        Shell::only(PICK_TOOLS)
    }

    /// `bash` with a `PATH` of `tools` and `specforge` (`SPECFORGE_BIN`) alone. Panics when bash is absent: the suite
    /// runs the workflows' shell lines on every host it supports, so a missing bash fails the test rather than letting
    /// it pass having run nothing.
    pub(super) fn only(tools: &[&str]) -> Shell {
        let bash =
            which("bash").expect("bash is on PATH: the asset tests run the workflows' shell lines");
        let bin = tempfile::tempdir().expect("a bin dir");
        for tool in tools {
            if let Some(path) = which(tool) {
                std::os::unix::fs::symlink(path, bin.path().join(tool)).expect("a link");
            }
        }
        let specforge = crate::harness::specforge_bin();
        std::os::unix::fs::symlink(specforge, bin.path().join("specforge")).expect("a link");
        Shell { bash, bin }
    }

    /// `script` under `bash -c` in `dir`: `(stdout, stderr, exit code)`.
    pub(super) fn run_in(&self, dir: &Path, script: &str) -> (String, String, i32) {
        let out = Command::new(&self.bash)
            .current_dir(dir)
            .env("PATH", self.bin.path())
            .args(["-c", script])
            .stdin(Stdio::null())
            .output()
            .expect("bash runs");
        (
            String::from_utf8_lossy(&out.stdout).into_owned(),
            String::from_utf8_lossy(&out.stderr).into_owned(),
            out.status.code().unwrap_or(-1),
        )
    }

    fn run(&self, script: &str) -> String {
        self.run_in(self.bin.path(), script).0
    }
}

/// The asset `path` (under `assets/`) as text.
pub(super) fn asset(path: &str) -> String {
    std::fs::read_to_string(format!("{}/assets/{path}", env!("CARGO_MANIFEST_DIR")))
        .unwrap_or_else(|e| panic!("{path}: {e}"))
}

/// The first line of `text` that starts (after its indent) with `start`.
fn line<'a>(text: &'a str, start: &str) -> &'a str {
    text.lines()
        .map(str::trim_start)
        .find(|l| l.starts_with(start))
        .unwrap_or_else(|| panic!("no line starts with {start}"))
}

/// The code of the first bash fence of `text` that opens after the first line holding `mark`, as gsd-kit's Markdown
/// reader reads it (an indented fence loses its indentation).
fn fence_after(text: &str, mark: &str) -> String {
    let at = text
        .lines()
        .position(|l| l.contains(mark))
        .unwrap_or_else(|| panic!("no {mark}"));
    let fence = gsd_kit::markdown::fences(text)
        .into_iter()
        .find(|f| f.language == "bash" && f.open > at)
        .unwrap_or_else(|| panic!("no fence after {mark}"));
    code(&fence.text).to_string()
}

/// The code of the last fence of `text` holding `mark`, from the last `mark` to the fence's end.
fn fence_from(text: &str, mark: &str) -> String {
    let fence = gsd_kit::markdown::fences(text)
        .into_iter()
        .rfind(|f| f.text.contains(mark))
        .unwrap_or_else(|| panic!("no fence holds {mark}"));
    let at = fence.text.rfind(mark).expect("the fence holds it");
    code(&fence.text[at..]).to_string()
}

/// A fence's code without the line break that ends its last line.
pub(super) fn code(text: &str) -> &str {
    text.strip_suffix('\n').unwrap_or(text)
}

/// Single-quotes `s` for bash.
fn q(s: &str) -> String {
    format!("'{}'", s.replace('\'', r"'\''"))
}

/// The lines of `text` from the first that starts (after its indent) with `start` through the first that contains
/// `end`.
pub(super) fn block(text: &str, start: &str, end: &str) -> String {
    let lines: Vec<&str> = text.lines().collect();
    let a = lines
        .iter()
        .position(|l| l.trim_start().starts_with(start))
        .unwrap_or_else(|| panic!("no line starts with {start}"));
    let b = a + lines[a..]
        .iter()
        .position(|l| l.contains(end))
        .unwrap_or_else(|| panic!("no line after {start} contains {end}"));
    lines[a..=b].join("\n")
}

/// The code span of `text` that starts with `prefix`, read as text: a span inside a Markdown fence counts too.
pub(super) fn span(text: &str, prefix: &str) -> String {
    let at = text
        .find(&format!("`{prefix}"))
        .unwrap_or_else(|| panic!("no code span starts with {prefix}"))
        + 1;
    let end = text[at..].find('`').expect("the span's closing backtick");
    text[at..at + end].to_string()
}

/// Sends `edits` to `specforge mcp .` in `p` as one `specforge.edit` call: the call's result.
pub(super) fn mcp_edit(p: &Project, edits: &Value) -> Value {
    let messages = [
        json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {
            "protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "test", "version": "0"}}}),
        json!({"jsonrpc": "2.0", "method": "notifications/initialized"}),
        json!({"jsonrpc": "2.0", "id": 2, "method": "tools/call", "params": {
            "name": "specforge.edit", "arguments": {"edits": edits}}}),
    ];
    let input: String = messages.iter().map(|m| format!("{m}\n")).collect();
    let run = p.run_stdin(&["mcp", "."], &input);
    run.stdout
        .lines()
        .filter_map(|l| serde_json::from_str::<Value>(l).ok())
        .find(|m| m["id"] == 2)
        .unwrap_or_else(|| panic!("no answer to the call: {}", run.all()))["result"]
        .clone()
}
