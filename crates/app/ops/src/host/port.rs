//! The host port (ADR 0292): what an adapter that knows one host's file formats and hook protocol gives the
//! operations, and the neutral values that cross it. The operations know no format and no GSD word; the adapters
//! (`specforge-hosts`) know no contribution's meaning.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use specforge_protocol_types::{Attribution, Decision, HookEvent, OnFailure, ToolClass};
use std::path::{Path, PathBuf};

use super::Host;

/// Where a rendered file comes from: the extension, its version, what kind of contribution, and its id.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Source {
    pub extension: String,
    pub version: String,
    /// `agent`, `skill` or `slash`.
    pub kind: &'static str,
    pub id: String,
}

/// The model an agent asks for, once its `setting:` is read.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum ModelChoice {
    /// None declared, or `inherit`: the host's own.
    #[default]
    Inherit,
    /// `heavy`, `standard` or `light`: a tier each host maps to its own model, or to none.
    Tier(&'static str),
    /// Any other word: a model id of the host the extension names.
    Id(String),
}

/// One agent to render.
#[derive(Debug, Clone, PartialEq)]
pub struct RenderedAgent {
    pub source: Source,
    pub id: String,
    pub description: String,
    pub tools: Vec<ToolClass>,
    pub model: ModelChoice,
    /// `minimal` … `max`; absent for `inherit`.
    pub effort: Option<String>,
    pub color: Option<String>,
    /// What the extension's `render__` answered (and the judged-rules section appended after it).
    pub body: String,
    pub attribution: Option<Attribution>,
}

/// One skill to render.
#[derive(Debug, Clone, PartialEq)]
pub struct RenderedSkill {
    pub source: Source,
    pub id: String,
    pub description: String,
    pub tools: Vec<ToolClass>,
    pub argument_hint: Option<String>,
    pub body: String,
    pub attribution: Option<Attribution>,
}

/// What a slash command calls.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SlashCall {
    /// A prompt: `specforge.prompt` with the MCP name, or `specforge prompt <short>.<id>`.
    Prompt { mcp_name: String, cli: String },
    /// A command: its MCP tool, or `specforge <short> <name>`.
    Command { mcp_tool: String, cli: String },
}

/// One slash command to render: a trampoline to a prompt or a command.
#[derive(Debug, Clone, PartialEq)]
pub struct RenderedSlash {
    pub source: Source,
    /// `<short>-<route>`.
    pub name: String,
    pub description: String,
    pub argument_hint: Option<String>,
    pub tools: Vec<ToolClass>,
    pub effort: Option<String>,
    pub call: SlashCall,
    pub attribution: Option<Attribution>,
}

/// One hook to wire.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RenderedHook {
    /// `<short>.<id>`; `core.spec_guard` for the host's own.
    pub route: String,
    pub description: String,
    pub event: HookEvent,
    pub tools: Vec<ToolClass>,
    /// Project-relative globs as declared: `specforge hook` reads `{spec_root}` where it runs, so a project's own text
    /// is in no shell line.
    pub paths: Vec<String>,
    pub timeout_ms: u32,
    /// What the hook's own policy does when it cannot answer, a missing binary included (ADR 0324).
    pub on_failure: OnFailure,
}

/// The shell comment that ends every hook command install writes, but cmd.exe's, which has none: it marks the entry as install's, so a user's own
/// hook, even one that also starts `specforge hook `, is never taken for it.
pub const HOOK_MARK: &str = "# specforge-install";

/// What a deny-policy hook's line starts with: a host whose PATH lacks `specforge` runs `exit 2`, which all three hosts
/// read as a block, instead of the exit 127 they read as a non-blocking failure (ADR 0324).
pub const MISSING_GUARD: &str = "command -v specforge >/dev/null 2>&1 || ";

impl RenderedHook {
    /// Whether a missing binary must block this hook: a deny policy on an event whose exit 2 refuses an action. On
    /// `stop` and `subagent_stop` exit 2 keeps the agent working, so the line stays plain there (ADR 0324).
    pub fn fail_closed(&self) -> bool {
        self.on_failure == OnFailure::Deny
            && matches!(
                self.event,
                HookEvent::PreTool | HookEvent::PreCommit | HookEvent::UserPrompt
            )
    }

    /// The command a host runs, with the sh guard where the host runs sh. Claude Code gets the plain line (its
    /// handler carries `"onFailure": "block"` instead), Cursor on Windows runs PowerShell and gets the plain line,
    /// Codex gets the guard here and [`Self::cmd_command`] in `commandWindows` (ADR 0324).
    pub fn command(&self, host: Host) -> String {
        self.command_on(host, cfg!(windows))
    }

    /// [`Self::command`] for an install that runs on Windows (`windows`) or not.
    pub fn command_on(&self, host: Host, windows: bool) -> String {
        let plain = self.plain_command(host);
        let sh_host = match host {
            Host::ClaudeCode => false,
            Host::Cursor => !windows,
            Host::Codex => true,
        };
        if self.fail_closed() && sh_host {
            // The registry routes a hook only under kebab-case and snake_case names: the route needs no quoting.
            format!(
                "{MISSING_GUARD}{{ echo 'specforge is not on PATH: the hook {} cannot run, so it denies' >&2; exit 2; }}; {plain}",
                self.route
            )
        } else {
            plain
        }
    }

    /// `specforge hook <route> --host <host> --event <event> --on-failure <policy> [--tools …] [--paths …]`, with no
    /// guard, for sh and PowerShell: the registry keeps every quote character out of a hook's words, so both read a quoted one alike.
    pub fn plain_command(&self, host: Host) -> String {
        let words: Vec<String> = self.words(host).iter().map(|word| quoted(word)).collect();
        format!("{} {HOOK_MARK}", words.join(" "))
    }

    /// The plain line for cmd.exe, bare: it reads none of the characters the registry lets into a hook's words as its
    /// own, passes a `'` on, and has no comment.
    pub fn cmd_command(&self, host: Host) -> String {
        self.words(host).join(" ")
    }

    fn words(&self, host: Host) -> Vec<String> {
        let mut words: Vec<String> = [
            "specforge",
            "hook",
            &self.route,
            "--host",
            host.as_str(),
            "--event",
            self.event.as_str(),
            // What a project that cannot say what it declares answers by (D-35(3)).
            "--on-failure",
            match self.on_failure {
                OnFailure::Allow => "allow",
                OnFailure::Deny => "deny",
            },
        ]
        .map(str::to_string)
        .into();
        if !self.tools.is_empty() {
            words.extend(["--tools".to_string(), self.tools.join(",")]);
        }
        // One flag per glob: a glob may hold a comma (`{a,b}`), which no list separator may.
        for path in &self.paths {
            words.extend(["--paths".to_string(), path.clone()]);
        }
        words
    }

    /// The seconds a host that takes seconds is told to wait: the call's budget and five more for the process, so the
    /// host never kills a hook before it answers by its own failure policy.
    pub fn host_timeout_seconds(&self) -> u32 {
        (self.timeout_ms + 5_000).div_ceil(1_000)
    }
}

/// `word` as one word of sh and, while it holds no quote, of PowerShell, which reads a bare `a,b` as two words and a
/// leading `@` as its own.
fn quoted(word: &str) -> String {
    let plain = |c: char| c.is_ascii_alphanumeric() || "._/:-".contains(c);
    if word.chars().all(plain) {
        word.to_string()
    } else {
        format!("'{}'", word.replace('\'', "'\\''"))
    }
}

/// Everything one host is given to render, neutral.
#[derive(Debug, Clone, PartialEq)]
pub struct Rendered {
    pub host: Host,
    pub agents: Vec<RenderedAgent>,
    pub skills: Vec<RenderedSkill>,
    pub slashes: Vec<RenderedSlash>,
    pub hooks: Vec<RenderedHook>,
}

/// A file the adapter owns outright: its text carries the marker.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OwnedFile {
    /// Project-relative, `/`-separated.
    pub path: String,
    pub text: String,
}

/// One entry the adapter merges into a config file it does not own whole: `value` set as `name` in the object at
/// `keys`, or, with no `name`, pushed on the array at `keys`.
#[derive(Debug, Clone, PartialEq)]
pub struct MergedEntry {
    pub keys: Vec<String>,
    pub name: Option<String>,
    pub value: Value,
}

/// The entries of one config file.
#[derive(Debug, Clone, PartialEq)]
pub struct MergedFile {
    pub path: String,
    pub entries: Vec<MergedEntry>,
}

/// A contribution the host cannot take, and why.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NotRendered {
    pub what: String,
    pub why: String,
}

impl std::fmt::Display for NotRendered {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: {}", self.what, self.why)
    }
}

/// What one host gets.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct HostTree {
    pub owned: Vec<OwnedFile>,
    pub merged: Vec<MergedFile>,
    pub not_rendered: Vec<NotRendered>,
}

/// A config file after merging: its text, or `None` when nothing is left of it; what it could not take; and the
/// containers install created in it (`[]`: the file itself), which uninstall may take out again (ADR 0306).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Merged {
    pub text: Option<String>,
    pub not_rendered: Vec<NotRendered>,
    pub made: Vec<Vec<String>>,
}

/// The tool a hook fires on, as the host named it and as a class.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ToolUse {
    pub name: String,
    #[serde(default)]
    pub class: ToolClass,
    #[serde(default)]
    pub input: Value,
}

/// `text`, JSON a host or a person wrote, as the value it is: a member named as serde_json names a raw value is an
/// ordinary one (D-35(10)). What every adapter reads its host's stdin and files with.
pub fn host_json(text: &[u8]) -> serde_json::Result<Value> {
    specforge_common::written_json::ordinary(text)
}

/// A host's hook event, neutral: what every adapter reads its stdin into.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct HostHookEvent {
    pub event: HookEvent,
    #[serde(default)]
    pub host: String,
    /// The project directory the host ran in.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cwd: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session: Option<String>,
    /// An input a host marks as a subagent's: it neither reads nor writes a session's state; its project state stands.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub subagent: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tool: Option<ToolUse>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prompt: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub response: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<Value>,
    /// `file_changed`: the absolute path of the file that changed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file: Option<String>,
    /// `file_changed`: what happened to it (`change`, `add` or `unlink`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub change: Option<String>,
    /// The folder of a linked worktree that stands for the project's root, the event judged as its main checkout's
    /// (D-36(6)). No host sends it.
    #[serde(skip)]
    pub worktree: Option<std::path::PathBuf>,
}

/// A hook's answer, neutral: what every adapter writes as its host expects.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct HookAnswer {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub decision: Option<Decision>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub context: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notice: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub statusline: Option<String>,
}

/// What a hook process writes for its host.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HostReply {
    pub stdout: String,
    pub stderr: String,
    pub exit_code: i32,
}

/// Why a host's stdin is no event.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HookReadError(pub String);

impl std::fmt::Display for HookReadError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

/// Every file a host runs hooks from, the ones install does not write among them (ADR 0324).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HookFiles {
    /// In a project, from its root: the ones a team shares and the ones a person keeps out of the repository.
    pub project: &'static [&'static str],
    /// The person's folder for this host, from their home.
    pub folder: &'static str,
    /// The variable that names another folder instead.
    pub moved_by: Option<&'static str>,
    /// In that folder: their hooks run in every project.
    pub own: &'static [&'static str],
    /// The ones an administrator keeps for the machine: absolute, and theirs run in every project too.
    pub machine: &'static [&'static str],
}

impl HookFiles {
    /// The files whose hooks run in every project, for the person whose home is `home`, `var` reading the environment.
    pub fn everywhere(
        &self,
        home: Option<&Path>,
        var: impl Fn(&str) -> Option<PathBuf>,
    ) -> Vec<PathBuf> {
        let folder = (self.moved_by.and_then(var))
            .filter(|folder| folder.is_absolute())
            .or_else(|| home.map(|home| home.join(self.folder)));
        let own = folder
            .into_iter()
            .flat_map(|folder| self.own.iter().map(move |file| folder.join(file)));
        own.chain(self.machine.iter().map(PathBuf::from)).collect()
    }
}

/// One host's layout and hook protocol (ADR 0292). Implemented in `specforge-hosts`.
pub trait HostRenderer: Send + Sync {
    fn host(&self) -> Host;

    /// The files and entries this host gets for `rendered`, or why one is not rendered.
    fn render(&self, rendered: &Rendered) -> HostTree;

    /// The directories under which this host's owned files live, project-relative: install looks there for what it
    /// marked and no extension contributes any more.
    fn owned_roots(&self) -> Vec<String>;

    /// Every config file this host merges entries into, project-relative: uninstall strips them all.
    fn merged_paths(&self) -> Vec<String>;

    /// Where this host reads the hooks it runs.
    fn hook_files(&self) -> HookFiles;

    /// `existing` (the file, if there is one) with every entry it owns replaced by `entries` (none: removed), and
    /// every other key untouched. `made` are the containers an earlier install created in the file (ADR 0306): an
    /// emptied one goes, any other stays. `text: None` when nothing is left of a file install created. Err:
    /// `existing` is no document of the format.
    fn merge(
        &self,
        path: &str,
        existing: Option<&str>,
        entries: &[MergedEntry],
        made: &[Vec<String>],
    ) -> Result<Merged, String>;

    /// This host's name for `event`; `None`: the host has no such event.
    fn event_name(&self, event: HookEvent) -> Option<&'static str>;

    /// Read the host's hook stdin into the neutral event.
    fn read_event(&self, stdin: &[u8]) -> Result<HostHookEvent, HookReadError>;

    /// The neutral `answer` to `event`, as the host expects it.
    fn write_answer(&self, event: &HostHookEvent, answer: &HookAnswer) -> HostReply;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_person_s_hook_files_are_where_the_host_reads_them() {
        let files = HookFiles {
            project: &["p"],
            folder: ".x",
            moved_by: Some("X_HOME"),
            own: &["a", "b"],
            machine: &["/etc/x"],
        };
        let home = std::env::temp_dir();
        let of = |home: Option<&Path>, at: Option<PathBuf>| {
            files.everywhere(home, |name| at.clone().filter(|_| name == "X_HOME"))
        };
        let machine = PathBuf::from("/etc/x");
        let own = [home.join(".x/a"), home.join(".x/b"), machine.clone()];
        assert_eq!(of(Some(&home), None), own);
        assert_eq!(of(Some(&home), Some("relative".into())), own);
        let moved = home.join("moved");
        let there = [moved.join("a"), moved.join("b"), machine.clone()];
        assert_eq!(of(Some(&home), Some(moved.clone())), there);
        assert_eq!(of(None, Some(moved)), there);
        assert_eq!(of(None, None), [machine]);
    }

    #[specforge_test_macros::test(requirement = "FEATURE-013")]
    fn a_hook_command_passes_each_glob_whole() {
        let hook = RenderedHook {
            route: "t.g".into(),
            description: String::new(),
            event: HookEvent::PreTool,
            tools: Vec::new(),
            paths: vec!["specs/**/*.{spec,md}".into(), "a b/*.spec".into()],
            timeout_ms: 1000,
            on_failure: OnFailure::Allow,
        };
        assert_eq!(
            hook.command(Host::ClaudeCode),
            concat!(
                "specforge hook t.g --host claude-code --event pre_tool --on-failure allow ",
                "--paths 'specs/**/*.{spec,md}' --paths 'a b/*.spec' # specforge-install"
            )
        );
    }
}
