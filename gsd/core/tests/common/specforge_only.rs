//! R0 of "SpecForge serves itself" (`.planning/serves-itself-2026-11-01`): a block calls only `specforge`, so a user
//! installs nothing else. The scan finds every command a markdown text tells the agent to run, wherever it stands:
//! - every command word of a shell fence (`bash`, `sh`, `shell`, `zsh`, `powershell`), and of a shell block escaped
//!   inside another fence (``\`\`\`bash`` in a prompt a workflow dispatches);
//! - a program of [`TOOLS`] run on a line of any other fence (untagged, `text`, `xml` …) or of an indented code block,
//!   unless the step displays the fence to the person ([`displayed`]): a fence's tag alone hides no line;
//! - the runs of the prose's inline code that read as runs (`super::command_word::commands_in_prose`), and an inline
//!   run of a program of [`TOOLS`] the prose tells the agent to run (``run `git init` ``, [`instructs`]).
//!
//! What is not `specforge`, the shell's own word or a function a block defines is a hit, and every hit must be a row of
//! `pending_tools.txt`, the programme's worklist: a row with no hit fails, so the list only shrinks, and a hit with no
//! row fails, so no new tool comes in.
#![allow(
    dead_code,
    reason = "each test crate that includes this module uses some of it"
)]

use regex::Regex;

use super::asset_code::{At, assets_under, walk};
use super::command_word;
use super::ledger;

/// What a block may run besides `specforge`: the shell's own keywords and builtins.
pub const SHELL_WORDS: &[&str] = &[
    "if", "then", "else", "elif", "fi", "case", "esac", "for", "while", "until", "do", "done",
    "in", "function", "break", "continue", "read", "printf", "echo", "test", "local", "export",
    "set", "unset", "shift", "return", "exit", "true", "false", "cd", "pwd", "shopt", "setopt",
    "let", "declare", "typeset", "readonly", "trap", "wait", "eval", "source", "getopts",
];

/// The programs besides `specforge` a step could tell the agent to run, read where no shell runs the line: a line of a
/// fence that is not a shell fence, of an indented code block, and an inline run the prose tells the agent to run. In
/// a shell fence every command word not `specforge` or the shell's own is a hit, so this list bounds only the others.
pub const TOOLS: &[&str] = &[
    "apt",
    "apt-get",
    "aws",
    "awk",
    "az",
    "basename",
    "bash",
    "black",
    "brew",
    "bun",
    "bundle",
    "cargo",
    "cat",
    "chmod",
    "chown",
    "claude",
    "cmake",
    "composer",
    "convex",
    "cp",
    "curl",
    "cut",
    "cypress",
    "date",
    "deno",
    "df",
    "diff",
    "dirname",
    "docker",
    "dotnet",
    "du",
    "eslint",
    "find",
    "firebase",
    "flake8",
    "fly",
    "flyctl",
    "flutter",
    "gcloud",
    "gh",
    "git",
    "go",
    "gradle",
    "grep",
    "gsd",
    "gsd-tools",
    "gsd_run",
    "head",
    "heroku",
    "java",
    "jest",
    "jq",
    "kill",
    "kubectl",
    "ln",
    "ls",
    "lsof",
    "make",
    "mkdir",
    "mktemp",
    "mongosh",
    "mv",
    "mvn",
    "mypy",
    "mysql",
    "netlify",
    "node",
    "npm",
    "npx",
    "open",
    "openssl",
    "patch",
    "php",
    "pip",
    "pip3",
    "pkill",
    "playwright",
    "pnpm",
    "prettier",
    "prisma",
    "ps",
    "psql",
    "pytest",
    "python",
    "python3",
    "rake",
    "realpath",
    "redis-cli",
    "rg",
    "rm",
    "rmdir",
    "rsync",
    "ruby",
    "ruff",
    "rustc",
    "rustup",
    "scp",
    "sed",
    "sh",
    "sleep",
    "sort",
    "sqlite3",
    "ssh",
    "stat",
    "stripe",
    "supabase",
    "swift",
    "tail",
    "tar",
    "tee",
    "terraform",
    "touch",
    "tr",
    "tsc",
    "uniq",
    "unzip",
    "uv",
    "vercel",
    "vitest",
    "wc",
    "wget",
    "xargs",
    "xcodebuild",
    "xcodegen",
    "xcrun",
    "yarn",
    "yq",
    "zsh",
];

/// The words of the nearest prose line above a fence that say the step displays the fence to the person, or hands it
/// to the person ("run these yourself", ADR 0343 D9), rather than runs it.
const SHOWN: &[&str] = &[
    "display", "displays", "show", "shows", "print", "prints", "present", "presents",
];

/// The words that, ending the text before an inline run, tell the agent to run it (``run `x` ``, ``capture `X=$(x)` ``,
/// ``derive it from `x` ``); a colon does too (``Check modified files: `x` ``).
const CUES: &[&str] = &[
    "run", "runs", "running", "execute", "executes", "capture", "captures", "call", "calls",
    "invoke", "invokes", "use", "uses", "using", "with", "from", "via", "verify", "verifies",
    "check", "checks", "type",
];

/// The words that, in the clause before a run, forbid it or show it as wrong rather than ask for it.
const FORBIDS: &[&str] = &[
    "never",
    "not",
    "no",
    "don't",
    "avoid",
    "instead",
    "forbid",
    "forbids",
    "forbidden",
    "prohibited",
    "refuse",
    "refuses",
    "without",
    "bad",
    "wrong",
];

/// A hit or a row: `(file, tool, the line or inline run that runs it)`.
pub type Row = (String, String, String);

/// The worklist, as `<file>\t<tool>\t<line>` rows under `#` headings, one per building block.
pub const PENDING_TOOLS: &str = include_str!("pending_tools.txt");

/// The rows of [`PENDING_TOOLS`] whose file `keep` takes.
pub fn pending(keep: impl Fn(&str) -> bool) -> Vec<Row> {
    ledger::rows(PENDING_TOOLS, 3)
        .into_iter()
        .map(|row| {
            let [file, tool, line]: [String; 3] = row.try_into().expect("three cells");
            (file, tool, line)
        })
        .filter(|(file, _, _)| keep(file))
        .collect()
}

/// Fails with the hits not listed and the listed rows not hit, each as a row to add or take off.
pub fn assert_pending(hits: &[Row], listed: Vec<Row>) {
    let cells = |(f, t, l): &Row| vec![f.clone(), t.clone(), l.clone()];
    ledger::assert_rows(
        "pending_tools.txt",
        "ask specforge instead",
        &hits.iter().map(cells).collect::<Vec<_>>(),
        listed.iter().map(cells).collect(),
    );
}

/// Every asset of `@gsd/core`, and of `@gsd/security` under `../security/assets/`, as `(path, its lines after the
/// header)`.
pub fn shell_assets() -> Vec<(String, Vec<String>)> {
    let mut out = assets_under("assets");
    out.extend(
        assets_under("../security/assets")
            .into_iter()
            .map(|(path, lines)| (format!("../security/assets/{path}"), lines)),
    );
    out
}

/// The shell fences (`bash`, `sh`, `shell`, `zsh`, `powershell`) of `lines`, each as its lines.
pub fn shell_blocks(lines: &[String]) -> Vec<Vec<&str>> {
    shell_fences(lines)
        .into_iter()
        .map(|(_, block)| block)
        .collect()
}

/// [`shell_blocks`] with each fence's language (`bash`).
pub fn shell_fences(lines: &[String]) -> Vec<(&str, Vec<&str>)> {
    let mut out: Vec<(usize, &str, Vec<&str>)> = Vec::new();
    for (_, line, at) in walk(lines) {
        let At::Fence { n, language } = at else {
            continue;
        };
        if !matches!(language, "bash" | "sh" | "shell" | "zsh" | "powershell") {
            continue;
        }
        match out.last_mut() {
            Some((open, _, block)) if *open == n => block.push(line),
            _ => out.push((n, language, vec![line])),
        }
    }
    out.into_iter()
        .map(|(_, language, block)| (language, block))
        .collect()
}

/// Whether the fence whose opening mark is line `open` of `lines` is one the step displays to the person, or lists as
/// what nobody runs: the nearest non-blank line above it holds a word of [`SHOWN`], says "not run" or "never run" (any
/// case), or heads an anti-example (`❌`). The commands of the first are the person's to run (ADR 0343 D9); the
/// others', shapes no step runs.
pub fn displayed(lines: &[String], open: usize) -> bool {
    lines[..open]
        .iter()
        .rev()
        .find(|line| !line.trim().is_empty())
        .is_some_and(|line| {
            let line = line.to_lowercase();
            line.contains("not run")
                || line.contains("never run")
                || line.contains('❌')
                || line
                    .split(|c: char| !c.is_alphanumeric())
                    .any(|word| SHOWN.contains(&word))
        })
}

/// A line of a prompt template as the agent gets it: `` \` ``, `\$`, `\"` and `\\` unescaped.
fn unescaped(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        match (c, chars.peek()) {
            ('\\', Some(&next)) if "`$\"\\".contains(next) => {
                out.push(next);
                chars.next();
            }
            _ => out.push(c),
        }
    }
    out
}

/// A line of a prompt template's shell block as the template inserts it: a conditional `${FLAG ? `…` : ''}` reads as
/// the text it inserts, so its marks are no shell.
fn template_text(line: &str) -> String {
    let open = Regex::new(r"\$\{[A-Z_]+ \? `").expect("a regex");
    let close = Regex::new(r"` : ''\}").expect("a regex");
    close
        .replace_all(&open.replace_all(line, ""), "")
        .into_owned()
}

/// The escaped mark that opens or closes a fence inside a prompt template.
const ESCAPED_FENCE: &str = r"\`\`\`";

/// Whether a fence's language is a shell's.
fn is_shell(language: &str) -> bool {
    matches!(language, "bash" | "sh" | "shell" | "zsh" | "powershell")
}

/// The fences of `lines`, as gsd-kit's Markdown reader reads them.
fn fences(lines: &[String]) -> Vec<gsd_kit::markdown::Fence> {
    gsd_kit::markdown::fences(&lines.join("\n"))
}

/// The shell blocks escaped inside the other fences of `lines` (a prompt template a workflow dispatches holds
/// ``\`\`\`bash`` … ``\`\`\` ``), each as its line indices and its lines unescaped ([`unescaped`]).
pub fn escaped_blocks(lines: &[String]) -> Vec<(Vec<usize>, Vec<String>)> {
    let mut out = Vec::new();
    for fence in fences(lines)
        .iter()
        .filter(|f| !is_shell(&f.language) && !is_markdown(&f.language))
    {
        let mut open: Option<(Vec<usize>, Vec<String>)> = None;
        for n in fence.code.clone() {
            let line = &lines[n];
            match &mut open {
                None => {
                    if line
                        .trim()
                        .strip_prefix(ESCAPED_FENCE)
                        .is_some_and(is_shell)
                    {
                        open = Some((Vec::new(), Vec::new()));
                    }
                }
                Some(_) if line.contains(ESCAPED_FENCE) => out.extend(open.take()),
                Some((at, block)) => {
                    at.push(n);
                    block.push(template_text(&unescaped(line)));
                }
            }
        }
    }
    out
}

/// Whether a fence's language is Markdown: a document the step writes, read as Markdown ([`hits`]).
fn is_markdown(language: &str) -> bool {
    matches!(language, "markdown" | "md")
}

/// The lines no shell runs but a step may tell the agent to run, as `(index, line unescaped)`: every line of a fence
/// that is neither a shell fence, a Markdown one nor [`displayed`], but its escaped shell blocks and the marks around
/// them, and every line of an indented code block.
pub fn code_lines(lines: &[String]) -> Vec<(usize, String)> {
    let escaped: Vec<usize> = escaped_blocks(lines)
        .into_iter()
        .flat_map(|(at, _)| at)
        .collect();
    let mut out: Vec<(usize, String)> = fences(lines)
        .iter()
        .filter(|f| {
            !is_shell(&f.language) && !is_markdown(&f.language) && !displayed(lines, f.open)
        })
        .flat_map(|f| f.code.clone())
        .filter(|n| !escaped.contains(n) && !lines[*n].contains(ESCAPED_FENCE))
        .map(|n| (n, unescaped(&lines[n])))
        .collect();
    for block in gsd_kit::markdown::indented_code(&lines.join("\n")) {
        out.extend(block.map(|n| (n, lines[n].clone())));
    }
    out
}

/// Whether `before`, the text before an inline run on its line or in its block, tells the agent to run it: it ends
/// (an emphasis mark aside) with a colon or a word of [`CUES`], and its clause holds no word of [`FORBIDS`].
pub fn instructs(before: &str) -> bool {
    let text = before
        .trim_end()
        .trim_end_matches(['*', '_', '('])
        .trim_end();
    let words = |text: &str| -> Vec<String> {
        text.split(|c: char| !c.is_alphanumeric() && c != '\'' && c != '_')
            .filter(|w| !w.is_empty())
            .map(str::to_lowercase)
            .collect()
    };
    let cued = text.ends_with(':')
        || words(text)
            .last()
            .is_some_and(|last| CUES.contains(&last.as_str()));
    let clause = text
        .rsplit(['.', ';', '!', '?', '—'])
        .next()
        .unwrap_or(text);
    cued && !words(clause).iter().any(|w| FORBIDS.contains(&w.as_str()))
}

/// The inline runs of `text` (one line, or one block's text), each with the text before it: `` `…` `` pairs, in order.
fn runs_with_before(text: &str) -> Vec<(&str, &str)> {
    let mut out = Vec::new();
    let mut at = 0;
    while let Some(open) = text[at..].find('`').map(|i| at + i) {
        let Some(close) = text[open + 1..].find('`').map(|i| open + 1 + i) else {
            break;
        };
        out.push((&text[..open], &text[open + 1..close]));
        at = close + 1;
    }
    out
}

/// The programs of [`TOOLS`] the inline runs of `text` run where the text before each [`instructs`] the agent to, each
/// with its run.
pub fn instructed(text: &str) -> Vec<(String, String)> {
    runs_with_before(text)
        .into_iter()
        .filter(|(before, _)| instructs(before))
        .flat_map(|(_, run)| {
            command_word::tool_runs(run, TOOLS, false)
                .into_iter()
                .map(|tool| (tool, run.to_string()))
                .collect::<Vec<_>>()
        })
        .collect()
}

/// The inline-code runs (`` `…` ``) outside a fence, with the line each starts on, as gsd-kit's Markdown reader reads
/// them: a run may cross lines, and a line break in it reads as a space.
pub fn inline_runs(lines: &[String]) -> Vec<(usize, String)> {
    gsd_kit::markdown::inline_code(&lines.join("\n"))
}

/// The commands of the shell `line`, each its words, as the SDK shell reader reads the original text before the
/// line's comment. The comment starts where [`command_word::mask`] ends the line (it keeps the line char for char up to
/// an unquoted `#` that starts a word); the masked text itself is never read, as it turns quoted text into `_`. So a
/// quoted word is read as itself and an apostrophe in a comment cannot unbalance the reader. A line the reader
/// refuses (an unclosed quote) is an `Err` naming it.
pub fn commands_before_comment(line: &str) -> Result<Vec<Vec<String>>, String> {
    let n = command_word::mask(line).chars().count();
    let code = line
        .char_indices()
        .nth(n)
        .map_or(line, |(at, _)| &line[..at]);
    specforge_extension_sdk::shell::commands(code).map_err(|e| format!("{e}: {line}"))
}

/// The functions the shell fences of `texts` define (`name() {`, `function name() {`): the shell's own words too.
pub fn functions<'a>(texts: impl IntoIterator<Item = &'a [String]>) -> Vec<String> {
    let define = Regex::new(r"(?:^|[\s;&|{(])(?:function\s+)?([A-Za-z_][A-Za-z0-9_]*)\s*\(\)\s*\{")
        .expect("a regex");
    texts
        .into_iter()
        .flat_map(|lines| shell_blocks(lines).into_iter().flatten())
        .flat_map(|line| {
            define
                .captures_iter(line)
                .map(|c| c[1].to_string())
                .collect::<Vec<_>>()
        })
        .collect()
}

/// The hits of the markdown `lines` of `file`: each command its shell fences, escaped shell blocks, other code lines
/// and inline runs run (as the module says) that is not `specforge`, a [`SHELL_WORDS`] word or one of `functions`.
pub fn hits(file: &str, lines: &[String], functions: &[String]) -> Vec<Row> {
    let mut out = Vec::new();
    let mut add = |tool: String, text: &str| {
        if tool != "specforge"
            && !SHELL_WORDS.contains(&tool.as_str())
            && !functions.contains(&tool)
        {
            out.push((file.to_string(), tool, text.to_string()));
        }
    };
    for block in shell_blocks(lines) {
        for (n, tool) in command_word::block_commands(&block.join("\n")) {
            add(tool, block[n].trim());
        }
    }
    // a whole-line comment is prose: a program that opens what follows a cue and a colon (`opt out with: gsd …`),
    // with its arguments, is one it asks for
    for block in shell_blocks(lines) {
        for line in &block {
            let Some(comment) = line.trim_start().strip_prefix('#') else {
                continue;
            };
            for (at, _) in comment.match_indices(": ") {
                let (before, rest) = (&comment[..at], &comment[at + 2..]);
                let first = rest.split_whitespace().next().unwrap_or_default();
                if instructs(before)
                    && command_word::tool_runs(rest, TOOLS, false)
                        .first()
                        .is_some_and(|tool| tool == first)
                {
                    add(first.to_string(), line.trim());
                }
            }
        }
    }
    for (_, block) in escaped_blocks(lines) {
        for (n, tool) in command_word::block_commands(&block.join("\n")) {
            add(tool, block[n].trim());
        }
    }
    for (_, line) in code_lines(lines) {
        // the line outside its inline runs runs what stands in command position; a run, when the line asks for it
        let bare = runs_with_before(&line)
            .iter()
            .fold(line.clone(), |text, (_, run)| {
                text.replacen(&format!("`{run}`"), "_", 1)
            });
        for tool in command_word::tool_runs(&bare, TOOLS, true) {
            add(tool, line.trim());
        }
        for (tool, _) in instructed(&line) {
            add(tool, line.trim());
        }
    }
    for (_, run) in inline_runs(lines) {
        for tool in command_word::commands_in_prose(&run) {
            add(tool, &run);
        }
    }
    for block in gsd_kit::markdown::inline_blocks(&lines.join("\n")) {
        for (tool, run) in instructed(&block.text) {
            // the prose reading of the same run has it already
            if !command_word::commands_in_prose(&run).contains(&tool) {
                add(tool, &run);
            }
        }
    }
    // a Markdown fence is a document: its prose is read as prose, its own fences as fences
    for fence in fences(lines).iter().filter(|f| is_markdown(&f.language)) {
        let inner: Vec<String> = fence.text.split('\n').map(String::from).collect();
        out.extend(hits(file, &inner, functions));
    }
    out
}
