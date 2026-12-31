//! The code of `docs/guides/extending-specforge.md`: its complete greet
//! extension ("A kind") is `guide/greet.rs`, compiled here and checked equal
//! to the guide's block; its command examples ("A command" and "Test without
//! a runtime") are the same code between the markers. So the guide's code
//! compiles and does what the guide says. Change both together.
#![allow(
    clippy::unwrap_used,
    reason = "a test's unwrap is its assertion: a None or an Err fails the test"
)]

// The guide's block, verbatim: its `use` is this file's prelude import.
include!("guide/greet.rs");

/// The guide's block that follows "This is the greet extension, complete:".
fn guides_complete_greet() -> String {
    let guide = std::fs::read_to_string(
        specforge_repo_root::repo_root().join("docs/guides/extending-specforge.md"),
    )
    .unwrap();
    let lines: Vec<&str> = guide.lines().collect();
    let intro = lines
        .iter()
        .position(|l| *l == "This is the greet extension, complete:")
        .expect("the guide introduces its complete extension");
    let start = intro
        + 1
        + lines[intro + 1..]
            .iter()
            .position(|l| *l == "```rust")
            .expect("a rust block follows")
        + 1;
    let end = start
        + lines[start..]
            .iter()
            .position(|l| *l == "```")
            .expect("the block closes");
    lines[start..end].iter().map(|l| format!("{l}\n")).collect()
}

#[test]
fn the_guides_complete_extension_is_the_compiled_one() {
    let file = std::fs::read_to_string(
        specforge_repo_root::repo_root().join("crates/runtime/extension-sdk/tests/guide/greet.rs"),
    )
    .unwrap();
    assert_eq!(
        guides_complete_greet(),
        file,
        "the guide's complete greet extension is tests/guide/greet.rs"
    );
    let built = specforge_extension_build();
    assert_eq!(built.meta.short.as_deref(), Some("greet"));
    assert_eq!(
        built.meta.description.as_deref(),
        Some("Friendly greetings")
    );
    let kinds: Vec<String> = built
        .declaration()
        .entities
        .into_iter()
        .map(|k| k.name)
        .collect();
    assert_eq!(kinds, ["greeting"]);
}

fn greet() -> ContributionsBuilder {
    let mut c = ContributionsBuilder::new(ExtensionMeta::new("@you/greet", "0.1.0"));
    // ── guide: A command ──
    c.command("greetings", |cmd| {
        cmd.title("List greetings")
            .description("Every greeting of a style")
            .arg("style", |a| {
                a.one_of(&["warm", "formal"])
                    .description("Only greetings of this style");
            })
            .arg("limit", |a| {
                a.count().description("Return at most this many");
            })
            .handler(|call| {
                let style = call.str("style");
                let ids: Vec<&str> = call
                    .graph()
                    .nodes_of_kind("greeting")
                    .filter(|n| style.is_none() || n.text("style") == style)
                    .take(call.count("limit").unwrap_or(100))
                    .map(|n| n.id.as_str())
                    .collect();
                call.render(&serde_json::json!({ "greetings": ids }), |out| {
                    for id in &ids {
                        out.push_str(&format!("{id}\n"));
                    }
                })
            });
    });
    // ── end ──
    c
}

#[test]
fn the_guides_command_runs_as_the_guide_tests_it() {
    let c = greet();
    // ── guide: A command runs the same way ──
    let input = CommandInput {
        args: serde_json::json!({"style": "warm"})
            .as_object()
            .unwrap()
            .clone(),
        format: CommandFormat::Json,
        ..Default::default()
    };
    let out = c.call_command("cmd__greetings", &input).unwrap();
    assert_eq!(out.exit_code, 0);
    // ── end ──
    assert_eq!(out.stdout, "{\n  \"greetings\": []\n}\n");
}

#[test]
fn the_guides_command_refuses_a_style_it_does_not_declare() {
    let input = CommandInput {
        args: serde_json::json!({"style": "rude"})
            .as_object()
            .unwrap()
            .clone(),
        format: CommandFormat::Json,
        ..Default::default()
    };
    let out = greet().call_command("cmd__greetings", &input).unwrap();
    assert_eq!(out.exit_code, 2);
    assert!(out.stderr.contains("INVALID_INPUT"), "{}", out.stderr);
}

#[test]
fn every_command_of_the_guide_reads_only_what_it_declares() {
    let c = greet();
    // ── guide: To check every handler ──
    let graph = CommandGraph::default();
    for (id, out) in
        specforge_extension_sdk::testing::call_every_command(&c, &graph, "2026-10-04", |_, _| {
            String::new()
        })
    {
        assert_eq!(out.exit_code, 0, "{id}");
    }
    // ── end ──
}
