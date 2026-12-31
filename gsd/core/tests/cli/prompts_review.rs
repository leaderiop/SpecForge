//! `review` and `review_backlog` (T5): the reviewers are shell commands and each review round is recorded; a backlog phase is
//! promoted or removed through `phase`.

use super::commands_support::twin;
use super::prompts_support::{payload, prompt, render_three_hosts, text_of};

const PHASE: &str = "v1.0/02";

#[test]
fn review_renders() {
    let p = twin();
    for (host, rendered) in render_three_hosts(&p, "review", &[PHASE, "--codex"], "02", "Cross-AI")
    {
        assert_eq!(rendered["payload"]["subject"], PHASE, "{host}");
        assert!(rendered["payload"]["steps"].is_null(), "{host}: a step");
        let text = text_of(&rendered);
        for word in ["--codex", "coderabbit", "cursor-agent", "gsd record-review"] {
            assert!(text.contains(word), "{host}: no '{word}'");
        }
        assert!(text.contains("specforge query \"$PHASE_ID\""), "{host}");
    }
}

#[test]
fn review_refuses_a_missing_phase() {
    let p = twin();
    let run = prompt(&p, "review", &["v1.0/99"], "claude-code");
    assert_ne!(run.code, 0, "{}", run.all());
    assert!(run.all().contains("E003"), "{}", run.all());
}

#[test]
fn review_backlog_renders_for_three_hosts() {
    let p = twin();
    for (host, rendered) in render_three_hosts(&p, "review_backlog", &[], "Backlog", "Backlog") {
        let text = text_of(&rendered);
        for word in [
            "specforge gsd phase --promote",
            "specforge gsd phase --remove",
            "--kinds phase",
        ] {
            assert!(text.contains(word), "{host}: no '{word}'");
        }
    }
}

#[test]
fn review_backlog_step_is_the_phase_command() {
    let p = twin();
    let rendered = payload(&prompt(&p, "review_backlog", &[], "claude-code"));
    assert_eq!(rendered["payload"]["steps"][0]["id"], "phase");
    assert_eq!(
        rendered["payload"]["steps"][0]["cli"],
        "specforge gsd phase --host claude-code"
    );
}

/// The promote line the backlog review shows is run on a backlogged project, and its pick
/// reads the number the command answered (`--pick .to`, a full id). A backlog item of another milestone is listed and
/// promoted.
#[test]
fn the_backlog_review_lists_and_promotes_across_milestones() {
    use super::cmd_phase::backlogged;
    let p = backlogged();
    p.write(
        "spec/n.spec",
        "milestone v1.1 \"N\" {\n}\n\nphase 01 \"P01\" {\n  milestone v1.1\n  slug \"p01\"\n  goal \"g\"\n  success_criteria [\"a\"]\n}\n",
    );
    let text = text_of(&payload(&prompt(&p, "review_backlog", &[], "claude-code")));
    assert!(
        text.contains("If it refuses with E080"),
        "the E080 refusal is not explained"
    );
    let line = |start: &str| {
        text.lines()
            .map(str::trim)
            .find(|l| l.starts_with(start))
            .unwrap_or_else(|| panic!("no line starts with {start}"))
            .to_string()
    };
    let bin = crate::harness::specforge_bin();
    let path = format!(
        "{}:{}",
        bin.parent().expect("a directory").display(),
        std::env::var("PATH").unwrap_or_default()
    );
    let run = |script: &str| {
        let out = std::process::Command::new("bash")
            .args(["-c", script])
            .env("PATH", &path)
            .current_dir(p.root())
            .output()
            .expect("bash");
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8_lossy(&out.stdout).trim().to_string()
    };
    let listed = run(&format!("{}\necho \"$_BACKLOG\"", line("_BACKLOG=")));
    assert_eq!(
        listed, "v1.0/999.1\nv1.0/999.2",
        "the backlog of v1.0 is listed from the open milestone v1.1"
    );
    let promote = line("NEW_NUM=").replace("<id>", "v1.0/999.1");
    assert_eq!(
        run(&format!("MILESTONE=v1.1\n{promote}\necho \"$NEW_NUM\"")),
        "02"
    );
}

/// The reviewer settings no lane runner reads are named inert in the review prompt; the cap settings are read by
/// `review-lane-cap`, never named inert.
#[test]
fn the_review_names_its_inert_reviewer_settings() {
    let p = twin();
    let text = text_of(&payload(&prompt(&p, "review", &[PHASE], "claude-code")));
    let (read, inert) = text
        .split_once("declared but inert")
        .expect("the inert settings are named");
    let inert_sentence = &read[read.rfind("The settings").expect("the inert sentence")..];
    for key in ["review.models.*", "review.timeouts.*", "review.effort.*"] {
        assert!(inert_sentence.contains(key), "{key} is not named inert");
    }
    for key in [
        "review.max_prompt_tokens_per_reviewer.*",
        "review.max_prompt_tokens",
        "review.context_window_tokens.*",
    ] {
        assert!(read.contains(key), "{key} is not named as the cap's");
        assert!(!inert_sentence.contains(key), "{key} is named inert");
    }
    assert!(read.contains("specforge gsd review-lane-cap"), "{inert}");
}

/// P04 T6 (#5266, #5640): the local servers are probed in one line from the `review.*_host` settings (no lane runner
/// here), and no line looks for an installed runtime lib, whose absence would `exit 1`.
#[test]
fn review_probes_the_local_servers_and_needs_no_runtime_lib() {
    let p = twin();
    // port 9 (discard) refuses at once: every server is missing, whatever runs on this machine
    p.settings(serde_json::json!({
        "review.ollama_host": "http://127.0.0.1:9",
        "review.lm_studio_host": "http://127.0.0.1:9",
        "review.llama_cpp_host": "http://127.0.0.1:9",
    }));
    let text = text_of(&payload(&prompt(&p, "review", &[PHASE], "claude-code")));
    for gone in [
        "gsd-resolve-lib",
        "GSD_LIB_DIR",
        "bin/lib/pattern.cjs",
        "review-lane availability",
        "pattern.cjs not found",
    ] {
        assert!(!text.contains(gone), "`{gone}` is left");
    }
    let probe = text
        .lines()
        .find(|l| l.starts_with("for lane in \"ollama"))
        .expect("the probe line");
    assert!(probe.contains(" http://127.0.0.1:9\""), "{probe}");
    // the real binary first on PATH: the probe asks `specforge http`
    let real = crate::harness::specforge_bin();
    let out = std::process::Command::new("bash")
        .args(["-c", probe])
        .env(
            "PATH",
            format!(
                "{}:{}",
                real.parent().expect("its directory").display(),
                std::env::var("PATH").unwrap_or_default()
            ),
        )
        .output()
        .expect("bash");
    assert_eq!(
        String::from_utf8_lossy(&out.stdout),
        "ollama:missing\nlm_studio:missing\nllama_cpp:missing\n"
    );
}

/// An empty or `null` host setting is no host: the probe falls back to the server's local default, as it did before
/// the hosts came from the settings.
// the stub `curl` is a shell script
#[cfg(unix)]
#[test]
fn review_probes_the_local_default_for_an_empty_host_setting() {
    let p = twin();
    p.settings(serde_json::json!({
        "review.ollama_host": "",
        "review.lm_studio_host": null,
        "review.llama_cpp_host": "http://127.0.0.1:9",
    }));
    let text = text_of(&payload(&prompt(&p, "review", &[PHASE], "claude-code")));
    let probe = text
        .lines()
        .find(|l| l.starts_with("for lane in \"ollama"))
        .expect("the probe line");
    // a `specforge` that records the URL `http get` was given and reaches nothing
    let bin = p.root().join("stub-bin");
    std::fs::create_dir_all(&bin).expect("a stub dir");
    let stub = bin.join("specforge");
    std::fs::write(
        &stub,
        "#!/bin/sh\necho \"$3\" >> \"$(dirname \"$0\")/urls\"\nexit 1\n",
    )
    .expect("the stub");
    std::fs::set_permissions(&stub, std::os::unix::fs::PermissionsExt::from_mode(0o755))
        .expect("chmod");
    let out = std::process::Command::new("bash")
        .args(["-c", probe])
        .env(
            "PATH",
            format!(
                "{}:{}",
                bin.display(),
                std::env::var("PATH").unwrap_or_default()
            ),
        )
        .output()
        .expect("bash");
    assert_eq!(
        String::from_utf8_lossy(&out.stdout),
        "ollama:missing\nlm_studio:missing\nllama_cpp:missing\n"
    );
    assert_eq!(
        std::fs::read_to_string(bin.join("urls")).expect("specforge ran"),
        "http://localhost:11434/v1/models\nhttp://localhost:1234/v1/models\nhttp://127.0.0.1:9/v1/models\n"
    );
}
