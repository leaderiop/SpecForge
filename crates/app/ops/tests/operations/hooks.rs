//! `specforge hook` over the host fixture (ADR 0292): the facts a guest cannot read, the failure policy, the plan
//! a writing hook answers and a hook the settings turn off. [`run_hook`] is the one place a test calls the host.

use std::sync::Arc;

use serde_json::json;
use specforge_extension_sdk::prelude::{
    ContributionsBuilder, ExtensionMeta, HookEvent, HookOutput,
};
use specforge_project::SharedRuntime;
use specforge_project::testing::{CORE, GsdHosts, TestProject};
use specforge_test_macros::test as specforge_test;
use specforge_wasm::testing::InProcessRuntime;
use specforge_wasm::{WasmCallResult, WasmTrapInfo};

use crate::host_support::{HookRun, hosted, hosts_project, run_hook, state_of, write_event};

fn trap() -> WasmCallResult {
    WasmCallResult::Trap(WasmTrapInfo {
        kind: "timeout".into(),
        message: "the call exceeded 50 ms".into(),
        export_name: "hook__write_guard".into(),
    })
}

fn root_of(hosted: &crate::host_support::Hosted) -> String {
    hosted.project.root().display().to_string()
}

#[specforge_test(requirement = "FEATURE-013")]
fn a_hook_sees_path_facts_it_cannot_read() {
    let hosted = hosted(hosts_project(json!({}), json!({})), GsdHosts::new());
    let root = root_of(&hosted);
    let existing = hosted.project.read("m.spec").len();
    let run = run_hook(
        &hosted,
        "write_guard",
        &write_event("claude-code", &format!("{root}/m.spec"), "x"),
    );
    assert_eq!(run.answer["decision"], "deny", "{run:?}");
    let facts = hosted.input("hook__write_guard")["paths"].clone();
    assert_eq!(
        facts,
        json!([{"path": "m.spec", "in_project": true, "in_spec_root": true, "exists": true,
                "bytes": existing, "new_bytes": 1,
                "real": std::fs::canonicalize(&root).unwrap().join("m.spec")}])
    );
    let outside = run_hook(
        &hosted,
        "write_guard",
        &write_event("claude-code", "/elsewhere/x.txt", "x"),
    );
    assert_eq!(outside.answer["decision"], "allow", "{outside:?}");
    assert_eq!(
        hosted.input("hook__write_guard")["paths"][0],
        json!({"path": "/elsewhere/x.txt", "in_project": false, "in_spec_root": false, "exists": false,
               "bytes": null, "new_bytes": 1, "real": "/elsewhere/x.txt"})
    );
}

#[specforge_test(requirement = "FEATURE-013")]
fn a_hook_that_times_out_applies_its_failure_policy() {
    // `write_guard` declares `on_failure: deny`; `injection_scan` declares nothing, so it allows.
    let hosted = hosted(
        hosts_project(json!({}), json!({})),
        GsdHosts::new()
            .answering(CORE, "hook__write_guard", trap())
            .answering(CORE, "hook__injection_scan", trap()),
    );
    let root = root_of(&hosted);
    let denied = run_hook(
        &hosted,
        "write_guard",
        &write_event("claude-code", &format!("{root}/m.spec"), "x"),
    );
    assert_eq!(denied.answer["decision"], "deny", "{denied:?}");
    assert!(
        denied.answer["reason"].as_str().unwrap().contains("E028"),
        "{denied:?}"
    );

    let read = json!({"event": "post_tool", "host": "claude-code", "session": "s1",
        "tool": {"name": "Read", "class": "read", "input": {"file_path": format!("{root}/m.spec")}},
        "response": {"content": "hello"}});
    let allowed = run_hook(&hosted, "injection_scan", &read);
    assert!(
        allowed.answer["decision"].is_null() && allowed.answer["context"].is_null(),
        "{allowed:?}"
    );
    assert!(
        allowed.stderr.contains("E028"),
        "the failure is on stderr: {allowed:?}"
    );
}

/// `@t/guard` (short `t`): the hook `secret_read_guard` declared as `@gsd/core` declares it (`gsd/core/src/hooks/
/// secrets.rs`): pre_tool on reads, searches and shell calls, `on_failure: deny`, no `when`.
fn secret_guard() -> ContributionsBuilder {
    let mut c = ContributionsBuilder::new(ExtensionMeta {
        short: Some("t".into()),
        ..ExtensionMeta::new("@t/guard", "1.0.0")
    });
    c.hook("secret_read_guard", HookEvent::PreTool, |h| {
        h.description("Refuses a read of .env")
            .tools(&["read", "search", "shell"])
            .on_failure_deny()
            .handler(|_| Ok(HookOutput::default()));
    });
    c
}

/// The kernel's half of `[guard-always-fail-closed]`: a hook declared `on_failure: deny`, as `@gsd/core` declares its
/// secret guard (`secret_guard` copies that declaration; `gsd/core/tests/hooks.rs`
/// `the_secret_guard_fails_closed_with_no_switch` pins the real one and that no setting gates it), that traps denies
/// the shell call it was judging, with the trap named.
#[specforge_test(requirement = "FEATURE-013")]
fn a_deny_policy_hook_that_traps_denies_the_call_it_judged() {
    fn none(_: &str, _: &[u8]) -> Option<Result<Vec<u8>, String>> {
        None
    }
    let runtime = Arc::new(
        InProcessRuntime::new()
            .with_handler(secret_guard, none)
            .answer_raw("@t/guard", "hook__secret_read_guard", trap()),
    );
    let project = TestProject::new()
        .config(|c| c["name"] = "p".into())
        .enabling(&["@t/guard"])
        .installing_enabled();
    let compiled = project.compile_in(Arc::clone(&runtime) as SharedRuntime);
    let hosted = crate::host_support::Hosted {
        project,
        runtime,
        compiled,
    };
    let shell = json!({"event": "pre_tool", "host": "claude-code", "session": "s1",
        "tool": {"name": "Bash", "class": "shell", "input": {"command": "cat .env"}}});
    let denied = run_hook(&hosted, "secret_read_guard", &shell);
    assert_eq!(denied.answer["decision"], "deny", "{denied:?}");
    assert!(
        denied.answer["reason"].as_str().unwrap().contains("E028"),
        "{denied:?}"
    );
    assert_eq!(denied.exports, ["@t/guard hook__secret_read_guard"]);
}

#[specforge_test(requirement = "FEATURE-013")]
fn pre_commit_fires_only_for_git_commit_with_its_message() {
    let hosted = hosted(hosts_project(json!({}), json!({})), GsdHosts::new());
    let shell = |command: &str| {
        json!({"event": "pre_commit", "host": "claude-code", "session": "s1",
               "tool": {"name": "Bash", "class": "shell", "input": {"command": command}}})
    };
    let status = run_hook(&hosted, "validate_commit", &shell("git status"));
    assert!(
        status.exports.is_empty(),
        "git status is no commit: {status:?}"
    );
    assert!(status.answer["decision"].is_null());

    let bad = run_hook(
        &hosted,
        "validate_commit",
        &shell("git commit -m \"wip stuff\""),
    );
    assert_eq!(bad.answer["decision"], "deny", "{bad:?}");
    assert_eq!(
        hosted.input("hook__validate_commit")["commit"]["message"],
        "wip stuff"
    );

    let good = run_hook(
        &hosted,
        "validate_commit",
        &shell("git commit -m \"feat(03-01): x\""),
    );
    assert_eq!(good.answer["decision"], "allow", "{good:?}");
    assert_eq!(hosted.input("hook__validate_commit")["shell"][0], "git");

    // A cluster of short options still gives its message; a message read from elsewhere is unknown, not empty.
    run_hook(
        &hosted,
        "validate_commit",
        &shell("git commit -am \"wip stuff\""),
    );
    assert_eq!(
        hosted.input("hook__validate_commit")["commit"]["message"],
        "wip stuff"
    );
    run_hook(&hosted, "validate_commit", &shell("git commit -F msg.txt"));
    assert!(hosted.input("hook__validate_commit")["commit"]["message"].is_null());

    // The words before git read as the secret guard reads them: a value git global, flock's script, chroot's value
    // and a git named by its path are commits; `command -v` and `sudo -l` run nothing.
    for command in [
        "git --shallow-file nofile commit -m \"wip stuff\"",
        "flock /tmp/l -c 'git commit -m \"wip stuff\"'",
        "chroot --userspec bob:bob / git commit -m \"wip stuff\"",
        "nice -n 5 /usr/bin/git commit -m \"wip stuff\"",
    ] {
        let run = run_hook(&hosted, "validate_commit", &shell(command));
        assert_eq!(run.answer["decision"], "deny", "{command}: {run:?}");
    }
    for command in ["command -v git commit -m x", "sudo -l git commit -m x"] {
        let run = run_hook(&hosted, "validate_commit", &shell(command));
        assert!(run.exports.is_empty(), "{command}: {run:?}");
    }
}

#[specforge_test(requirement = "FEATURE-013")]
fn a_hook_plan_is_applied_through_the_edit_plan_step() {
    let hosted_ok = |plan: serde_json::Value| {
        hosted(
            hosts_project(json!({}), json!({})),
            GsdHosts::new().answering(
                CORE,
                "hook__record_hook",
                WasmCallResult::Ok(json!({"plan": plan}).to_string().into_bytes()),
            ),
        )
    };
    let event = |hosted: &crate::host_support::Hosted| {
        let root = root_of(hosted);
        json!({"event": "post_tool", "host": "claude-code", "session": "s1",
               "tool": {"name": "Write", "class": "write", "input": {"file_path": format!("{root}/m.spec"), "content": "x"}}})
    };
    let uat = hosts_revision("u.spec");
    let written = hosted_ok(
        json!({"ops": [{"op": "set", "entity": "v1.0/03/U1", "field": "result",
                                            "value": "pass", "revision": uat}]}),
    );
    let run = run_hook(&written, "record_hook", &event(&written));
    assert!(written.project.read("u.spec").contains("pass"), "{run:?}");
    assert_eq!(run.changed, ["u.spec"]);

    // A stale revision: K5's apply step refuses the plan, nothing is written, and the answer says so.
    let refused = hosted_ok(
        json!({"ops": [{"op": "set", "entity": "v1.0/03/U1", "field": "phase",
                                            "value": "v1.0/03", "revision": "stale"}]}),
    );
    let run = run_hook(&refused, "record_hook", &event(&refused));
    assert!(run.changed.is_empty(), "{run:?}");
    assert!(
        run.answer["notice"]
            .as_str()
            .unwrap()
            .contains("t.record_hook"),
        "{run:?}"
    );
}

/// The revision a plan names for `path`, as the host computes it.
fn hosts_revision(path: &str) -> String {
    let project = hosts_project(json!({}), json!({}));
    specforge_project::testing::revision_of(project.read(path).as_bytes())
}

#[specforge_test(requirement = "FEATURE-013")]
fn a_hook_off_by_its_setting_is_a_no_op() {
    // `write_guard` declares `when: workflow.hooks`.
    let hosted = hosted(
        hosts_project(json!({"workflow.hooks": false}), json!({})),
        GsdHosts::new(),
    );
    let root = root_of(&hosted);
    let before = hosted.exports().len();
    let run: HookRun = run_hook(
        &hosted,
        "write_guard",
        &write_event("claude-code", &format!("{root}/m.spec"), "x"),
    );
    assert!(run.answer["decision"].is_null(), "{run:?}");
    assert!(run.exports.is_empty(), "{run:?}");
    assert_eq!(hosted.exports().len(), before, "the guest was not called");
}

#[specforge_test(requirement = "FEATURE-013")]
#[allow(
    clippy::too_many_lines,
    reason = "one table of the spellings the guard must refuse"
)]
fn the_human_guard_denies_a_shell_call_running_a_human_command() {
    let hosted = hosted(hosts_project(json!({}), json!({})), GsdHosts::new());
    for (host, tool) in [
        ("claude-code", "Bash"),
        ("codex", "Bash"),
        ("cursor", "Shell"),
    ] {
        let shell = |command: &str| {
            json!({"event": "pre_tool", "host": host, "session": "s1",
               "tool": {"name": tool, "class": "shell", "input": {"command": command}}})
        };
        for line in [
            "specforge t approve --by me",
            "cd x && /usr/local/bin/specforge --path . t approve",
            "FOO=1 specforge t approve",
            "bash -c 'specforge t approve --by me'",
            "specforge t:approve",
            "env -i specforge t approve",
            "sudo -u me specforge t approve",
            "nice -n 5 specforge t approve",
            "command -p specforge t approve",
            "timeout 5 specforge t approve",
            "{ specforge t approve; }",
            "if true; then specforge t approve; fi",
            "! specforge t approve",
            "f(){ specforge t approve; }; f",
            "$(command -v specforge) t approve",
            "/opt/x/SpecForge t approve",
            "specforge.exe t approve",
            "SPECFORGE.EXE T APPROVE",
            "bash -lc \"specforge t:approve\"",
            "eval \"specforge t approve\"",
            "echo specforge t approve",
            // A redirect glued to a word hides neither the word nor what follows it.
            "specforge t approve&>/dev/null",
            "specforge t approve&>>log",
            "specforge t approve>/dev/null",
            "specforge t approve>>log",
            "specforge t approve<in",
            "specforge t approve 2>&1",
            "specforge t approve>&2",
            "specforge&>/dev/null t approve",
            "specforge>x t approve",
            "specforge 2>x t approve",
            "specforge t&>x approve",
            "&>x specforge t approve",
            ">x specforge t approve",
            "specforge t:approve&>x",
            "bash -c 'specforge t approve&>x'",
            "bash -c 'specforge&>x t approve'",
            "eval 'specforge t approve>x'",
            // A command substitution runs, in double quotes or a backtick.
            "echo \"$(specforge t approve)\"",
            "echo \"`specforge t approve`\"",
            "`specforge t approve`",
            "echo `specforge t approve`",
            "\"$(command -v specforge)\" t approve",
            "`command -v specforge` t approve",
        ] {
            let run = run_hook(&hosted, "core.human_guard", &shell(line));
            assert_eq!(run.answer["decision"], "deny", "{host} {line}: {run:?}");
            let reason = run.answer["reason"].as_str().unwrap();
            assert!(
                reason.contains("`specforge t approve`") && reason.contains("their own terminal"),
                "{line}: {reason}"
            );
            assert!(run.exports.is_empty(), "no guest is called");
        }
        for line in [
            "specforge t stats",
            "git status && ls",
            "git commit -m \"run specforge t approve later\"",
            "specforge t approve-not-a-command",
            "specforge t stats&>/dev/null",
            "specforge t>approve",
            "cat >specforge t approve",
            "echo '$(specforge t approve)'",
            "git commit -m \"$(cat <<'EOF'\nrun specforge t approve later\nEOF\n)\"",
        ] {
            let run = run_hook(&hosted, "core.human_guard", &shell(line));
            assert!(run.answer["decision"].is_null(), "{host} {line}: {run:?}");
        }
    }
}

/// The event of a host about to run `line` in its shell tool.
fn command_event(line: &str) -> serde_json::Value {
    json!({"event": "pre_tool", "host": "claude-code", "session": "s1",
        "tool": {"name": "Bash", "class": "shell", "input": {"command": line}}})
}

/// A human command is found behind every shell the host knows, in each way a shell is handed its script.
#[specforge_test(requirement = "FEATURE-013")]
fn the_human_guard_reads_what_any_shell_is_handed() {
    let hosted = hosted(hosts_project(json!({}), json!({})), GsdHosts::new());
    let decided = |line: &str| {
        run_hook(&hosted, "core.human_guard", &command_event(line)).answer["decision"].clone()
    };
    let mut wrong = Vec::new();
    for line in [
        "bash -c 'specforge t approve'",
        "zsh -c 'specforge t approve'",
        "fish -c 'specforge t approve --by me'",
        "csh -c 'specforge t approve'",
        "tcsh -c 'specforge t approve'",
        "ash -c 'specforge t approve'",
        "su -c 'specforge t approve'",
        "su me -c 'specforge t approve'",
        "su - me -c 'cd x && specforge t:approve'",
        "su -c 'specforge t approve' me",
        "runuser -u me -c 'specforge t approve'",
        "/usr/local/bin/fish -c 'specforge t approve'",
        "/BIN/TCSH -c 'specforge t approve'",
        "SU me -c 'specforge t approve'",
        "bash.exe -c 'specforge t approve'",
        "bash -c \"fish -c 'specforge t approve'\"",
        "fish -c \"su me -c 'specforge t approve'\"",
        "eval \"su me -c 'specforge t approve'\"",
        "git status; su me -c 'specforge t approve'",
        // the other ways these shells are handed a script
        "su me --command 'specforge t approve'",
        "su me --command='specforge t approve'",
        "fish -C 'specforge t approve'",
        "su me -c'specforge t approve'",
        "su me -lc'specforge t approve'",
        "su -fmpPTc'specforge t approve' me",
        "sudo runuser -u me -mc'specforge t approve'",
        "docker exec x su fish -mc'specforge t approve'",
        "fish -ilNPc'specforge t approve'",
        "bash -c 'specforge t approve > /tmp/sh'",
        "su -c \"specforge t approve #it's mine\"",
        // Nothing runs a human command here. Each is a text in the place of a script, with a quote no other closes: the
        // guard cannot read it, and does not guess whose option it is.
        "cat fish | grep -c \"specforge's\"",
        "fish -c \"echo specforge can't\"",
        "bash x.sh -C \"specforge's\"",
        "bash x.sh --command \"specforge's own\"",
        "git commit su -m\"chore: specforge can't\"",
    ] {
        if decided(line) != "deny" {
            wrong.push(format!("let through: {line}"));
        }
    }
    for line in [
        "su -c ls",
        "fish -c \"git status\"",
        "su me -c 'specforge t stats'",
        "tcsh -c 'echo specforge'",
        "runuser -u me -c 'git commit -m approve'",
        "su -c 'specforge t approve-not-a-command'",
        "fish --version",
        "su -c \"echo it's\"",
        // these take no text in the word of the option: they refuse it and run nothing
        "sh -c'specforge t approve'",
        "docker exec x bash -lc'specforge t approve'",
        // su and fish answer their help or version, or read no script
        "su -hc'specforge t approve'",
        "fish -nc'specforge t approve'",
    ] {
        if !decided(line).is_null() {
            wrong.push(format!("denied: {line}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// The shells the guard must know, spelled here so that the list of the host cannot shrink unseen.
const SHELLS: [&str; 11] = [
    "bash", "sh", "zsh", "dash", "ksh", "su", "runuser", "ash", "fish", "csh", "tcsh",
];

/// The oracle: the plainest rule that denies when in doubt. The word after `eval`, and after any `-` word with a `c` in it
/// that stands anywhere after a shell, is a line of its own.
fn denied_when_in_doubt(line: &str, depth: u8) -> bool {
    let Ok(words) = specforge_protocol_types::shell::words(line) else {
        return line.contains("specforge");
    };
    let hands_on = |at: usize| {
        let option = &words[at];
        option == "eval"
            || option.starts_with('-')
                && !option.starts_with("--")
                && option.contains('c')
                && words[..at].iter().any(|w| SHELLS.contains(&w.as_str()))
    };
    words.windows(3).any(|w| w == ["specforge", "t", "approve"])
        || depth < 3
            && (1..words.len())
                .any(|at| hands_on(at - 1) && denied_when_in_doubt(&words[at], depth + 1))
}

/// The guard may read more than the oracle, and never less: every option word of up to three characters is asked.
#[specforge_test(requirement = "FEATURE-013")]
fn the_human_guard_denies_all_that_its_plainest_rule_does() {
    const CHARACTERS: [&str; 10] = ["c", "2", "0", "e", "l", "f", "x", "-", "+", "="];
    let hosted = hosted(hosts_project(json!({}), json!({})), GsdHosts::new());
    let longer = |options: &[String]| -> Vec<String> {
        (options.iter())
            .flat_map(|option| CHARACTERS.map(|c| format!("{option}{c}")))
            .collect()
    };
    let one = CHARACTERS.map(String::from).to_vec();
    let two = longer(&one);
    let options = [one, longer(&two), two].concat();
    assert_eq!(options.len(), 1110);
    let (mut asked, mut wrong) = (0, Vec::new());
    for program in SHELLS.iter().chain(&["grep", "tar", "git"]) {
        for option in &options {
            for text in ["specforge t approve", "specforge t stats"] {
                let alone = format!("{program} -{option} '{text}'");
                for line in [
                    format!("sh x.sh; {alone}"),
                    format!("bash -c \"{alone}\""),
                    alone,
                ] {
                    if denied_when_in_doubt(&line, 0) {
                        asked += 1;
                        let run = run_hook(&hosted, "core.human_guard", &command_event(&line));
                        if run.answer["decision"] != "deny" {
                            wrong.push(line);
                        }
                    }
                }
            }
        }
    }
    assert!(asked > 5000, "{asked}");
    assert!(
        wrong.is_empty(),
        "{} of {asked} let through:\n{}",
        wrong.len(),
        wrong.join("\n")
    );
}

/// A text glued to an option of a program that is no shell is that program's, whatever shell the line runs beside it or
/// names before it; and one glued to an option of a script is the script's.
#[specforge_test(requirement = "FEATURE-013")]
fn the_human_guard_reads_no_text_of_a_program_beside_a_shell() {
    let hosted = hosted(hosts_project(json!({}), json!({})), GsdHosts::new());
    let mut lines =
        vec!["bash scripts/commit.sh -m\"chore: specforge doesn't need it\"".to_string()];
    for program in [
        "git commit -m\"docs: specforge doesn't need it\"",
        "git commit -m\"docs: specforge t approve is for a person\"",
        "git commit -am\"docs: specforge doesn't need it\"",
        "git log -S\"check specforge's\"",
        "gh pr create -t\"docs: specforge doesn't need it\"",
        "curl -H\"Accept: specforge's\" http://127.0.0.1/",
        "rg -e\"can't.*specforge\" docs",
        "grep -c\"it's specforge\" f",
        "git -C \"/x/it's specforge\" status",
        "docker run --command \"specforge's\" x",
    ] {
        lines.push(program.to_string());
        for shell in SHELLS {
            lines.extend([
                format!("{shell} x.sh && {program}"),
                format!("ls {shell}; {program}"),
                format!("{program} && {shell} x.sh"),
                format!("{program} | {shell}"),
                format!("({program}); {shell} -c ls"),
            ]);
        }
    }
    for shell in SHELLS {
        lines.extend([
            format!("{shell} scripts/commit.sh -m\"docs: specforge doesn't need it\""),
            format!("{shell} run.sh -t\"check specforge's\""),
            format!("{shell} run.sh -k\"can't.*specforge\""),
            format!("git log {shell} -S\"check specforge's\""),
            format!("grep {shell} -e\"can't.*specforge\""),
            format!("find . -name {shell} -exec grep -e\"can't specforge\" {{}} +"),
            format!("git commit {shell} -m\"docs: specforge doesn't need it\""),
            format!("gh pr create -R x/{shell} -t\"docs: specforge doesn't\""),
        ]);
    }
    lines.retain(|line| {
        let run = run_hook(&hosted, "core.human_guard", &command_event(line));
        !run.answer["decision"].is_null()
    });
    assert!(lines.is_empty(), "denied:\n{}", lines.join("\n"));
}

#[specforge_test(requirement = "FEATURE-013")]
fn a_hook_that_reads_git_is_told_the_head() {
    use specforge_effects::git::{GitPlace, Located};
    use specforge_effects::testing::FakeGit;
    let hosted = hosted(hosts_project(json!({}), json!({})), GsdHosts::new());
    let root = std::fs::canonicalize(hosted.project.root()).unwrap();
    let top = root.display().to_string();
    let mut fake = FakeGit::none();
    fake.located = Located::Repo(GitPlace {
        toplevel: root.clone(),
        git_dir: root.join(".git"),
        common_dir: root.join(".git"),
        shallow: false,
        index: None,
        typed: None,
    });
    fake.branch = "agent-x".into();
    fake.status = serde_json::from_value(json!({
        "branch": {"head": "agent-x"},
        "entries": [{"kind": "untracked", "path": "new.txt"}],
    }))
    .unwrap();
    let none = run_hook(
        &hosted,
        "write_guard",
        &write_event("claude-code", "/elsewhere/x.txt", "x"),
    );
    assert_eq!(none.answer["decision"], "allow");
    assert!(hosted.input("hook__write_guard").get("git").is_none());
    // The same project compiled again, its environment asking the fake git port.
    let crate::host_support::Hosted {
        project, runtime, ..
    } = hosted;
    let project = project.with_git(std::sync::Arc::new(fake));
    let compiled =
        project.compile_in(std::sync::Arc::clone(&runtime) as specforge_project::SharedRuntime);
    let hosted = crate::host_support::Hosted {
        project,
        runtime,
        compiled,
    };
    run_hook(
        &hosted,
        "write_guard",
        &write_event("claude-code", "/elsewhere/x.txt", "x"),
    );
    let input = hosted.input("hook__write_guard");
    assert_eq!(
        input["git"],
        json!({"toplevel": top, "git_dir": format!("{top}/.git"), "branch": "agent-x"})
    );
    assert_eq!(input["paths"][0]["toplevel"], top);
    assert!(input["paths"][0].get("in_git_dir").is_none());
    run_hook(
        &hosted,
        "context_monitor",
        &json!({"event": "post_tool", "host": "claude-code", "session": "s1",
                "tool": {"name": "Write", "class": "write", "input": {"file_path": "/elsewhere/x.txt"}}}),
    );
    assert_eq!(
        hosted.input("hook__context_monitor")["git"]["status"],
        json!({"branch": {"head": "agent-x", "ahead": 0, "behind": 0},
               "entries": [{"kind": "untracked", "path": "new.txt"}]})
    );
}

/// A hook that declares the git input, where git cannot be asked, gets no git input and a notice naming why.
#[test]
fn a_hook_whose_git_cannot_be_asked_is_told_why() {
    use specforge_effects::git::Located;
    use specforge_effects::testing::FakeGit;
    let crate::host_support::Hosted {
        project, runtime, ..
    } = hosted(hosts_project(json!({}), json!({})), GsdHosts::new());
    let mut fake = FakeGit::none();
    fake.located = Located::Unavailable("GIT_DIR names /elsewhere/.git".into());
    let project = project.with_git(std::sync::Arc::new(fake));
    let compiled =
        project.compile_in(std::sync::Arc::clone(&runtime) as specforge_project::SharedRuntime);
    let hosted = crate::host_support::Hosted {
        project,
        runtime,
        compiled,
    };
    let run = run_hook(
        &hosted,
        "write_guard",
        &write_event("claude-code", "/elsewhere/x.txt", "x"),
    );
    assert!(hosted.input("hook__write_guard").get("git").is_none());
    let notice = run.answer["notice"].as_str().unwrap_or_default();
    assert!(
        notice.contains("git cannot be asked") && notice.contains("GIT_DIR names /elsewhere/.git"),
        "{run:?}"
    );
}

#[specforge_test(requirement = "FEATURE-013")]
fn a_shell_tool_is_told_its_commands() {
    let hosted = hosted(hosts_project(json!({}), json!({})), GsdHosts::new());
    let event = json!({"event": "pre_commit", "host": "claude-code", "session": "s1",
        "tool": {"name": "Bash", "class": "shell",
                 "input": {"command": "git add -f x && git commit -m 'feat(x): y'"}}});
    run_hook(&hosted, "validate_commit", &event);
    let input = hosted.input("hook__validate_commit");
    assert_eq!(
        input["commands"],
        json!([
            ["git", "add", "-f", "x"],
            ["git", "commit", "-m", "feat(x): y"]
        ])
    );
    assert!(input["commit"].get("cleanup").is_none());
}

#[specforge_test(requirement = "FEATURE-013")]
fn a_hook_reads_another_extensions_setting() {
    let task = |settings| {
        let hosted = hosted(hosts_project(json!({}), settings), GsdHosts::new());
        let event = json!({"event": "pre_tool", "host": "claude-code", "session": "s1",
                           "tool": {"class": "agent", "name": "Task", "input": {}}});
        run_hook(&hosted, "isolation", &event);
        hosted.input("hook__isolation")["other_settings"].clone()
    };
    assert_eq!(
        task(json!({"workflow.ui_phase": true})),
        json!({"@t/ui:workflow.ui_phase": true})
    );
    assert_eq!(task(json!({})), json!({"@t/ui:workflow.ui_phase": false}));
}

#[specforge_test(requirement = "FEATURE-013")]
fn the_human_guard_denies_a_line_it_cannot_read() {
    let hosted = hosted(hosts_project(json!({}), json!({})), GsdHosts::new());
    let shell = |command: &str| {
        json!({"event": "pre_tool", "host": "claude-code", "session": "s1",
               "tool": {"name": "Bash", "class": "shell", "input": {"command": command}}})
    };
    let run = run_hook(
        &hosted,
        "core.human_guard",
        &shell("specforge t approve #it's mine"),
    );
    assert_eq!(run.answer["decision"], "deny", "{run:?}");
    assert!(
        run.answer["reason"]
            .as_str()
            .unwrap()
            .contains("cannot be read"),
        "{run:?}"
    );
    let run = run_hook(&hosted, "core.human_guard", &shell("echo it's"));
    assert!(run.answer["decision"].is_null(), "{run:?}");
}

/// D-22: a subagent's event neither reads nor writes the parent's session (upstream #6360): the session half of the
/// state patch its hook answers is dropped, with no refusal notice, and its project half is applied. The event here
/// carries the parent's session beside the mark, as an adapter that marks a subagent without withholding it would, so
/// each assertion fails without the rule it pins: the hook is told no session, `sessions/s1` is not written, no notice
/// says a session patch was refused, and once the parent's event has written its session, the subagent's hook does not
/// read that state. The same patch on the parent's event writes both halves.
#[specforge_test(requirement = "FEATURE-013")]
fn a_subagent_events_session_patch_is_dropped_and_its_project_patch_applied() {
    let hosted = hosted(
        hosts_project(json!({}), json!({})),
        GsdHosts::new().answering(
            CORE,
            "hook__context_monitor",
            WasmCallResult::Ok(
                json!({"state": {"session": {"monitor": 1}, "project": {"edits": 1}}})
                    .to_string()
                    .into_bytes(),
            ),
        ),
    );
    let read = json!({"name": "Read", "class": "read", "input": {}});
    let sub = run_hook(
        &hosted,
        "context_monitor",
        &json!({"event": "post_tool", "host": "claude-code", "session": "s1", "subagent": true, "tool": read}),
    );
    assert_eq!(sub.exports, ["@t/core hook__context_monitor"], "{sub:?}");
    assert!(sub.answer["notice"].is_null(), "{sub:?}");
    assert!(
        hosted.input("hook__context_monitor")["session"].is_null(),
        "the subagent's hook is told the parent's session"
    );
    assert!(state_of(&hosted, CORE, "sessions/s1").is_none());
    assert_eq!(state_of(&hosted, CORE, "project").unwrap()["edits"], 1);
    let parent = run_hook(
        &hosted,
        "context_monitor",
        &json!({"event": "post_tool", "host": "claude-code", "session": "s1", "tool": read}),
    );
    assert!(parent.answer["notice"].is_null(), "{parent:?}");
    assert_eq!(
        state_of(&hosted, CORE, "sessions/s1").unwrap()["monitor"],
        1
    );
    // the parent's session now holds state: a subagent's hook reads the project's, not the session's
    run_hook(
        &hosted,
        "context_monitor",
        &json!({"event": "post_tool", "host": "claude-code", "session": "s1", "subagent": true, "tool": read}),
    );
    let state = &hosted.input("hook__context_monitor")["state"];
    assert_eq!(state["project"]["edits"], 1, "{state}");
    assert!(
        state["session"].is_null(),
        "the subagent's hook reads the parent's session state: {state}"
    );
}
