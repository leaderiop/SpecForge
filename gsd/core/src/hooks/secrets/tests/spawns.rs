//! Ported from gsd-core v1.24.0 tests/gsd-secret-read-guard.test.cjs, MIT, Copyright (c) 2026 Open GSD; see gsd/core/LICENSE-GSD
//!
//! The debugger launch is found in the walk that finds the secret read, through the same readers
//! (`[debugger-reads-rereaders]`): a pager, editor or other command variable (`startup`), a git command setting however
//! it is set (`git_config`), a sed or awk program's commands (`programs`) and an interpreter's inline or piped program
//! (`inline`). Upstream's `findDebuggerCliSpawn` reads none of them.

use super::v1_24::bash;
use super::*;

/// What the guard says of `command`: `spawn`, `read .env`, `allow`, or the reason of another denial.
fn said(command: &str) -> String {
    let answer = bash(command);
    let reason = answer.reason.unwrap_or_default();
    if answer.decision != Some(Decision::Deny) {
        "allow".into()
    } else if reason.contains("'--agent gsd-debugger'") {
        "spawn".into()
    } else if reason.contains("would read '.env'") {
        "read .env".into()
    } else {
        reason
    }
}

/// One walk finds the read and the launch, so a command that runs `cat .env` in some place also runs `claude --agent
/// gsd-debugger` there: a started command on its launcher's input (`find -exec`, `watch -x`), xargs's input as a
/// shell's script, the command word's brace list, a `${…}` default of a script, a sourced or piped script.
#[test]
fn the_read_and_the_launch_are_found_in_the_same_places() {
    let places = [
        "sh -c '@'",
        "eval '@'",
        "printf '@' | sh",
        "sh <<'EOF'\n@\nEOF",
        "source <(printf '@')",
        "find . -exec sh -c '@' \\;",
        "find . -maxdepth 0 -exec sh \\; <<'EOF'\n@\nEOF",
        "find . -maxdepth 0 -exec sh \\; <<<'@'",
        "watch -x sh <<<'@'",
        "printf '@' | xargs -I{} sh -c {}",
        "echo '@' | xargs -0 sh -c",
        "sh -c \"${x:-@}\"",
        "GIT_PAGER='@' git -p log",
        "git -c core.pager='@' -p log",
        "python3 -c \"import os; os.system('@')\"",
        "{#}",
        "sh -c '{#}'",
    ];
    let mut differ = Vec::new();
    for place in places {
        for (words, want) in [
            ("cat .env", "read .env"),
            ("claude --agent gsd-debugger", "spawn"),
        ] {
            let command = place
                .replace('@', words)
                .replace('#', &words.replace(' ', ","));
            let got = said(&command);
            if got != want {
                differ.push(format!("{command:?}: {got}, want {want}"));
            }
        }
    }
    assert!(
        differ.is_empty(),
        "{} of {}: {differ:#?}",
        differ.len(),
        2 * places.len()
    );
}

#[test]
fn the_debugger_a_variable_a_setting_or_a_program_starts_is_a_spawn() {
    let spawn = [
        "GIT_PAGER='claude --agent gsd-debugger' git -p log",
        "PAGER='claude --agent gsd-debugger' git -p log",
        "EDITOR='claude --agent gsd-debugger' git commit",
        "export GIT_EDITOR='claude --agent gsd-debugger'; git commit",
        "env GIT_SSH_COMMAND='claude --agent gsd-debugger' git fetch",
        "LESSOPEN='|claude --agent gsd-debugger %s' less f",
        "PROMPT_COMMAND='claude --agent gsd-debugger' bash -i",
        "BASH_FUNC_x%%='() { claude --agent gsd-debugger; }' bash -c x",
        "echo x | xargs env GIT_PAGER='claude --agent gsd-debugger' git -p log",
        "git -c core.pager='claude --agent gsd-debugger' -p log",
        "git -c alias.x='!claude --agent gsd-debugger' x",
        "X='claude --agent gsd-debugger' git --config-env=core.pager=X -p log",
        "GIT_CONFIG_COUNT=1 GIT_CONFIG_KEY_0=core.pager GIT_CONFIG_VALUE_0='claude --agent gsd-debugger' git -p log",
        "GIT_CONFIG_PARAMETERS=\"'core.pager'='claude --agent gsd-debugger'\" git -p log",
        "git ls-remote 'ext::claude --agent gsd-debugger'",
        "nice git -c core.editor='claude --agent gsd-debugger' commit",
        "python3 -c \"import os; os.system('claude --agent gsd-debugger')\"",
        "python3 -c \"import subprocess; subprocess.run(['claude', '--agent', 'gsd-debugger'])\"",
        "node -e \"require('child_process').execSync('claude --agent=gsd-debugger')\"",
        "echo \"import os; os.system('claude --agent gsd-debugger')\" | python3",
        "perl -e 'system(\"/usr/local/bin/claude\", \"--agent\", \"gsd-debugger\")'",
        "ruby -e 'system(\"claude --agent \\x67sd-debugger\")'",
        "sed '1e claude --agent gsd-debugger' f",
        "awk 'BEGIN{system(\"claude --agent gsd-debugger\")}'",
    ];
    let mut rows: Vec<(&str, &str)> = spawn.iter().map(|c| (*c, "spawn")).collect();
    rows.extend(
        [
            "GIT_PAGER='claude --agent other' git -p log",
            "EDITOR=vim git commit",
            "git -c core.pager=less -p log",
            "python3 -c \"print('claude --agent')\"",
            "python3 -c \"print('gsd-debugger')\"",
            "python3 -c \"print('--agent', 'gsd-debugger')\"",
        ]
        .map(|c| (c, "allow")),
    );
    let differ: Vec<String> = rows
        .iter()
        .filter_map(|&(command, want)| {
            let got = said(command);
            (got != want).then(|| format!("{command:?}: {got}, want {want}"))
        })
        .collect();
    assert!(
        differ.is_empty(),
        "{} of {}: {differ:#?}",
        differ.len(),
        rows.len()
    );
}
