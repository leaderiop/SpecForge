//! The README's quick start, from "See it in 60 seconds" to "Do I have to learn a new language?", run line by line
//! on the built binary (D-10): a command a reader pastes cannot drift from what `specforge` does.
//!
//! Each `## ` section is one session: a fresh scratch directory and a current directory in it. Every line of a
//! ```bash block runs as words, never through a shell: `specforge …` runs the binary, `mkdir X && cd X` and `cd X`
//! move the session, an install line (curl, brew, cargo, git, claude) is skipped, anything else fails the test. A
//! block followed by a ```text block of `error[` lines is a refused edit: its last command exits non-zero and prints
//! each of those lines; every other command exits 0.

use crate::init::scratch;
use crate::support::{Cli, TestProject};
use std::path::{Path, PathBuf};

const README: &str = "README.md";
const FIRST: &str = "## See it in 60 seconds";
const END: &str = "## Do I have to learn a new language?";
/// Install and agent-setup words a scratch directory cannot run; their lines are counted, not run.
const SKIPPED: [&str; 5] = ["curl", "brew", "cargo", "git", "claude"];
/// Fewer `specforge` runs than this means the quick start (or this reader) lost its commands: the README runs 11.
const FLOOR: usize = 11;

/// A fenced block: its tag, its lines with their 1-based README line, and the section it sits in.
struct Fence {
    tag: String,
    lines: Vec<(usize, String)>,
    section: usize,
}

/// The fenced blocks between [`FIRST`] and [`END`], in order; each `## ` heading starts a new section.
fn fences(markdown: &str) -> Vec<Fence> {
    let mut fences = Vec::new();
    let (mut in_range, mut section) = (false, 0usize);
    let mut open: Option<Fence> = None;
    for (idx, line) in markdown.lines().enumerate() {
        let trimmed = line.trim_start();
        if let Some(fence) = open.as_mut() {
            if trimmed.starts_with("```") {
                fences.extend(open.take());
            } else {
                fence.lines.push((idx + 1, line.to_owned()));
            }
            continue;
        }
        if line == END {
            break;
        }
        if line == FIRST || (in_range && line.starts_with("## ")) {
            in_range = true;
            section += 1;
        } else if in_range && let Some(tag) = trimmed.strip_prefix("```") {
            open = Some(Fence {
                tag: tag.trim().to_owned(),
                lines: Vec::new(),
                section,
            });
        }
    }
    assert!(open.is_none(), "unclosed fence in {README}");
    fences
}

/// `line` split on whitespace outside double quotes, the quotes dropped; a ` #` outside quotes ends the line.
fn words(line: &str) -> Vec<String> {
    let (mut words, mut word, mut quoted, mut started) = (Vec::new(), String::new(), false, false);
    for c in line.chars() {
        match c {
            '"' => {
                quoted = !quoted;
                started = true;
            }
            '#' if !quoted && !started => break,
            c if c.is_whitespace() && !quoted => {
                if started {
                    words.push(std::mem::take(&mut word));
                }
                started = false;
            }
            c => {
                word.push(c);
                started = true;
            }
        }
    }
    if started {
        words.push(word);
    }
    words
}

/// What running the README found: every problem with its line, and the counts.
#[derive(Default)]
struct Outcome {
    problems: Vec<String>,
    ran: usize,
    skipped: usize,
}

/// Run one section's bash blocks in one fresh scratch project.
fn run_section(blocks: &[(&Fence, Option<&Fence>)], outcome: &mut Outcome) {
    let project = scratch();
    // A reader runs these in a directory of their own; the scratch root's temporary name is no valid project name.
    let mut cwd: PathBuf = project.root().join("my-project");
    if let Err(e) = std::fs::create_dir_all(&cwd) {
        outcome.problems.push(format!("{}: {e}", cwd.display()));
    }
    let mut init: Option<usize> = None;
    for (block, refusal) in blocks {
        let commands: Vec<(usize, Vec<String>)> = block
            .lines
            .iter()
            .map(|(n, line)| (*n, words(line)))
            .filter(|(_, words)| !words.is_empty())
            .collect();
        let last = commands.last().map(|(n, _)| *n);
        for (n, words) in &commands {
            let refused = refusal.filter(|_| Some(*n) == last);
            run_line(*n, words, refused, &project, &mut cwd, &mut init, outcome);
        }
    }
}

/// Run one README line in the session at `cwd`; `refused` is the `error[` block the line must print, when it has one.
fn run_line(
    n: usize,
    words: &[String],
    refused: Option<&Fence>,
    project: &TestProject,
    cwd: &mut PathBuf,
    init: &mut Option<usize>,
    outcome: &mut Outcome,
) {
    let at = |what: String| format!("{README}:{n}: {what}");
    let w: Vec<&str> = words.iter().map(String::as_str).collect();
    if refused.is_some() && w.first() != Some(&"specforge") {
        outcome.problems.push(at(format!(
            "the refusal shown after this block belongs to `{}`, which is no specforge command",
            w.join(" ")
        )));
    }
    match w.as_slice() {
        [first, ..] if SKIPPED.contains(first) => outcome.skipped += 1,
        ["mkdir", dir, "&&", "cd", same] if dir == same => {
            *cwd = cwd.join(dir);
            if let Err(e) = std::fs::create_dir_all(&*cwd) {
                outcome.problems.push(at(format!("mkdir {dir}: {e}")));
            }
        }
        ["cd", dir] => {
            *cwd = cwd.join(dir);
            if !cwd.is_dir() {
                outcome
                    .problems
                    .push(at(format!("cd {dir}: no such directory")));
            }
        }
        ["specforge", args @ ..] => {
            if args.first() == Some(&"init")
                && let Some(first) = init.replace(n)
            {
                outcome.problems.push(at(format!(
                    "a second `init` in one section (the first is line {first})"
                )));
            }
            outcome.ran += 1;
            let run = Cli::on(project).in_dir(Path::new(&*cwd)).bare(args);
            let output = format!("{}{}", run.stdout, run.stderr);
            match refused {
                None if run.code != 0 => outcome.problems.push(at(format!(
                    "`{}` exited {}:\n{output}",
                    w.join(" "),
                    run.code
                ))),
                Some(_) if run.code == 0 => outcome.problems.push(at(format!(
                    "`{}` exited 0, but the README shows it refused:\n{output}",
                    w.join(" ")
                ))),
                Some(text) => {
                    for (line, expected) in &text.lines {
                        let expected = expected.trim();
                        let shown =
                            expected.starts_with("error[") || expected.starts_with("warning[");
                        if shown && !output.contains(expected) {
                            outcome.problems.push(format!(
                                "{README}:{line}: `{expected}` is not in the output of line {n}:\n{output}"
                            ));
                        }
                    }
                }
                None => {}
            }
        }
        _ => outcome.problems.push(at(format!(
            "`{}` is neither specforge nor a skipped install word",
            w.join(" ")
        ))),
    }
}

#[test]
fn the_readme_quick_start_runs_on_the_built_binary() {
    let markdown = std::fs::read_to_string(specforge_repo_root::repo_root().join(README))
        .unwrap_or_else(|e| panic!("{README} must exist: {e}"));
    let fences = fences(&markdown);
    let mut outcome = Outcome::default();
    let sections = fences.iter().map(|f| f.section).max().unwrap_or(0);
    for section in 1..=sections {
        let in_section: Vec<&Fence> = fences.iter().filter(|f| f.section == section).collect();
        // A bash block and, when the next fence of its section is a text block opening with `error[`, that block.
        let blocks: Vec<(&Fence, Option<&Fence>)> = in_section
            .iter()
            .enumerate()
            .filter(|(_, f)| f.tag == "bash")
            .map(|(i, f)| {
                let refusal = in_section.get(i + 1).filter(|next| {
                    next.tag == "text"
                        && next
                            .lines
                            .first()
                            .is_some_and(|(_, l)| l.trim_start().starts_with("error["))
                });
                (*f, refusal.copied())
            })
            .collect();
        run_section(&blocks, &mut outcome);
    }
    assert!(
        outcome.ran >= FLOOR,
        "only {} specforge commands ran between `{FIRST}` and `{END}` (floor {FLOOR}); {} lines skipped",
        outcome.ran,
        outcome.skipped
    );
    assert!(
        outcome.problems.is_empty(),
        "the README quick start does not run as written ({} commands run):\n{}",
        outcome.ran,
        outcome.problems.join("\n\n")
    );
}

#[test]
fn a_readme_line_splits_into_words_as_a_shell_would() {
    assert_eq!(
        words(r#"specforge new requirement A "Sign in" --text "a b"   # a comment"#),
        [
            "specforge",
            "new",
            "requirement",
            "A",
            "Sign in",
            "--text",
            "a b"
        ]
    );
    assert_eq!(words("# only a comment"), Vec::<String>::new());
    assert_eq!(
        words(r##"specforge new x "a # b""##),
        ["specforge", "new", "x", "a # b"]
    );
    assert_eq!(words("mkdir a && cd a"), ["mkdir", "a", "&&", "cd", "a"]);
}

#[test]
fn a_cd_into_no_directory_and_a_refusal_on_a_skipped_line_are_caught() {
    let project = scratch();
    let mut cwd = project.root().to_path_buf();
    let mut outcome = Outcome::default();
    let refusal = Fence {
        tag: "text".to_owned(),
        lines: vec![(2, "error[x]: planted".to_owned())],
        section: 1,
    };
    run_line(
        1,
        &words("cd nowhere"),
        None,
        &project,
        &mut cwd,
        &mut None,
        &mut outcome,
    );
    run_line(
        1,
        &words("brew install z3"),
        Some(&refusal),
        &project,
        &mut cwd,
        &mut None,
        &mut outcome,
    );
    assert_eq!(outcome.problems.len(), 2, "{:?}", outcome.problems);
    assert!(outcome.problems[0].contains("cd nowhere: no such directory"));
    assert!(outcome.problems[1].contains("`brew install z3`, which is no specforge command"));
}
