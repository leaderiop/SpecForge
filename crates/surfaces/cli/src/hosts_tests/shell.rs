//! The hook lines install writes are run by a host's shell: what an extension declares reaches it as words, never as
//! code. The extensions are served in process, and every line is run by the shells this machine has.

use std::path::Path;
use std::process::Command;
use std::sync::Arc;

use clap::Parser;
use serde_json::{Value, json};
use specforge_extension_sdk::DeclaredCategory;
use specforge_extension_sdk::prelude::{ContributionsBuilder, ExtensionMeta};
use specforge_project::testing::TestProject;
use specforge_test_macros::test as specforge_test;
use specforge_wasm::testing::InProcessRuntime;

use super::{InstallCli, words};
use crate::terminal::{Facts, Terminal};

const HOSTILE: &str = "@t/hostile";
/// Its short name is code: E030 says so, and nothing is routed under it.
const MISNAMED: &str = "@t/misnamed";

fn hook(id: &str, extra: &Value) -> Value {
    let mut hook = json!({"id": id, "description": id, "event": "pre_tool", "tools": ["write"], "export": format!("hook__{id}")});
    for (key, value) in extra.as_object().unwrap() {
        hook[key] = value.clone();
    }
    hook
}

fn extension(name: &str, short: Option<&str>, hooks: &[Value]) -> ContributionsBuilder {
    let mut c = ContributionsBuilder::new(ExtensionMeta {
        short: short.map(Into::into),
        ..ExtensionMeta::new(name, "1.0.0")
    });
    c.raw_category(DeclaredCategory::Surfaces, json!([{ "hooks": hooks }]));
    c
}

/// A hook of each member a line is written from, hostile in every way a shell reads, beside three plain ones.
fn hostile() -> ContributionsBuilder {
    let mut hooks = vec![
        hook(
            "plain",
            &json!({"paths": ["{spec_root}/**", "a,b/*.{md,txt}"]}),
        ),
        hook(
            "many",
            &json!({"tools": ["write", "edit", "mcp:ctx_7.a-b/*"], "on_failure": "deny"}),
        ),
        hook(
            "moved",
            &json!({"event": "file_changed", "tools": [], "paths": ["notes.md"]}),
        ),
    ];
    for (at, code) in [
        "a;touch RAN;b",
        "a$(touch RAN)",
        "a`touch RAN`",
        "a'; touch RAN; '",
        "a\u{2019}; touch RAN; \u{2019}",
        "a\" & touch RAN & \"",
        "a|touch RAN",
        "a\ntouch RAN\n",
        "a b",
    ]
    .iter()
    .enumerate()
    {
        hooks.push(hook(
            &format!("server_{at}"),
            &json!({"tools": [format!("mcp:{code}/c")]}),
        ));
        hooks.push(hook(
            &format!("tool_{at}"),
            &json!({"tools": [format!("mcp:c/{code}")]}),
        ));
        hooks.push(hook(&format!("path_{at}"), &json!({"paths": [code]})));
        hooks.push(hook(&format!("id_{at}{code}"), &json!({})));
    }
    extension(HOSTILE, Some("h"), &hooks)
}

fn misnamed() -> ContributionsBuilder {
    extension(MISNAMED, Some("x;touch RAN;y"), &[hook("g", &json!({}))])
}

/// The project those extensions are enabled in, its spec root code too.
fn project() -> TestProject {
    TestProject::new()
        .config(|c| {
            c["name"] = "p".into();
            c["spec_root"] = "s'$(touch RAN)\"&x".into();
        })
        .enabling(&[HOSTILE, MISNAMED])
        .installing_enabled()
}

/// Every string at `key` in `value`, in document order.
fn at<'v>(value: &'v Value, key: &str, found: &mut Vec<&'v str>) {
    match value {
        Value::Object(members) => {
            for (name, value) in members {
                if name == key
                    && let Some(text) = value.as_str()
                {
                    found.push(text);
                }
                at(value, key, found);
            }
        }
        Value::Array(items) => items.iter().for_each(|item| at(item, key, found)),
        _ => {}
    }
}

/// The hook lines of `file`, by the key a host reads.
fn lines(project: &TestProject, file: &str, key: &str) -> Vec<String> {
    let document: Value = serde_json::from_str(&project.read(file)).unwrap();
    let mut found = Vec::new();
    at(&document, key, &mut found);
    assert!(!found.is_empty(), "{file}: {document}");
    found.into_iter().map(str::to_string).collect()
}

fn installed() -> TestProject {
    let project = project();
    let runtime = InProcessRuntime::new()
        .with_handler(hostile, |_, _| None)
        .with_handler(misnamed, |_, _| None);
    let compiled = project.compile_in(Arc::new(runtime));
    let (terminal, capture) = Terminal::captured("", Facts::PIPED);
    let cli = InstallCli::parse_from(words(&project, &["claude-code", "codex", "cursor"], &[]));
    let exit = cli.args.run_in(&compiled, &terminal);
    assert_eq!(exit.code(), 0, "{}{}", capture.stdout(), capture.stderr());
    project
}

/// The words `line` gives a `specforge` on PATH, run by `shell`.
#[cfg(unix)]
fn words_of(shell: &str, line: &str, work: &Path) -> Vec<String> {
    use std::os::unix::fs::PermissionsExt;
    let bin = work.parent().unwrap().join("bin");
    if !bin.exists() {
        std::fs::create_dir(&bin).unwrap();
        let stub = bin.join("specforge");
        std::fs::write(
            &stub,
            "#!/bin/sh\nfor word in \"$@\"; do echo \"$word\"; done\n",
        )
        .unwrap();
        std::fs::set_permissions(&stub, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    let ran = Command::new(shell)
        .args(["-f", "-c", line]) // -f: zsh skips the user's rc files, which reset PATH
        .env("PATH", format!("{}:/usr/bin:/bin", bin.display()))
        .current_dir(work)
        .output()
        .unwrap();
    String::from_utf8(ran.stdout)
        .unwrap()
        .lines()
        .map(str::to_string)
        .collect()
}

#[cfg(unix)]
#[specforge_test(requirement = "FEATURE-013")]
fn a_hosts_shell_runs_nothing_an_extension_declares_in_a_hook() {
    let project = installed();
    let dir = tempfile::tempdir().unwrap();
    let work = dir.path().join("work");
    std::fs::create_dir(&work).unwrap();
    let files = [
        ".claude/settings.json",
        ".codex/hooks.json",
        ".cursor/hooks.json",
    ];
    for file in files {
        for line in lines(&project, file, "command") {
            for shell in ["/bin/sh", "/bin/bash", "/bin/zsh"] {
                if !Path::new(shell).exists() {
                    continue;
                }
                let words = words_of(shell, &line, &work);
                let left: Vec<_> = std::fs::read_dir(&work).unwrap().collect();
                assert!(left.is_empty(), "{shell}: {line}: {left:?}");
                assert_eq!(words[0], "hook", "{shell}: {line}");
            }
        }
    }
    let of = |file: &str, route: &str| {
        lines(&project, file, "command")
            .into_iter()
            .find(|l| l.contains(&format!("specforge hook {route} ")))
            .unwrap_or_else(|| panic!("{route} in {file}"))
    };
    for file in files {
        let words = words_of("/bin/sh", &of(file, "h.plain"), &work);
        let end = [
            "--tools",
            "write",
            "--paths",
            "{spec_root}/**",
            "--paths",
            "a,b/*.{md,txt}",
        ];
        assert!(words.ends_with(&end.map(String::from)), "{file}: {words:?}");
        let words = words_of("/bin/sh", &of(file, "h.many"), &work);
        assert_eq!(
            words.last().unwrap(),
            "write,edit,mcp:ctx_7.a-b/*",
            "{file}"
        );
    }
}

/// What a Windows shell reads is checked by its text: no word of a line needs more than one shell's quotes.
#[specforge_test(requirement = "FEATURE-013")]
fn a_windows_shell_reads_each_word_of_a_hook_line_as_it_is() {
    let project = installed();
    // cmd.exe runs it: no quote (it passes `'` on, and its own does not survive `/C`), no comment, nothing it expands.
    let windows = lines(&project, ".codex/hooks.json", "commandWindows");
    assert_eq!(
        windows.len(),
        lines(&project, ".codex/hooks.json", "command").len()
    );
    for line in windows {
        assert!(line.starts_with("specforge hook "), "{line}");
        assert!(
            !line.contains(['\'', '"', '#', '%', '&', '|', '<', '>', '^', ';', '\n']),
            "{line}"
        );
    }
    // Claude Code on Windows runs Git Bash or PowerShell. `a,b` and `@` are PowerShell's own outside quotes.
    for line in lines(&project, ".claude/settings.json", "command") {
        let mut quoted = false;
        for c in line.strip_suffix(" # specforge-install").unwrap().chars() {
            quoted ^= c == '\'';
            let bare = c.is_ascii_alphanumeric() || " -_./:'".contains(c);
            assert!(quoted || bare, "{line}");
            assert!(
                !"\u{2018}\u{2019}\u{201A}\u{201B}\"$`".contains(c),
                "{line}"
            );
        }
        assert!(!quoted, "{line}");
    }
}
