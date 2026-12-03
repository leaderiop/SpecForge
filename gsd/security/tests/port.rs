//! The ported `gsd-security-auditor`'s descriptor against the vendored upstream files (gsd-core v1.24.0), and the two
//! cases of upstream's `secure-phase-single-writer.test.cjs` (v1.19.0; v1.24.0 folds them into
//! `tests/text-contracts.batch8.test.cjs`, which the snapshot does not vendor). Core's port lock maps both bodies and the three
//! workflow-tree assets span by span (`gsd/core/tests/port.lock`, ADR 0332).

use std::path::{Path, PathBuf};

const AGENT: &str = "gsd-security-auditor";

fn upstream_dir() -> PathBuf {
    PathBuf::from(gsd_kit::snapshot!())
}

fn read(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()))
}

/// An upstream agent file as `(frontmatter lines, body lines)`.
fn upstream(file: &str) -> (Vec<String>, Vec<String>) {
    let text = read(&upstream_dir().join("agents").join(file));
    let lines: Vec<String> = text.split('\n').map(String::from).collect();
    assert_eq!(lines[0], "---", "{file} has no frontmatter");
    let end = lines[1..]
        .iter()
        .position(|l| l == "---")
        .expect("a closing ---")
        + 1;
    (lines[1..end].to_vec(), lines[end + 1..].to_vec())
}

fn field(front: &[String], key: &str) -> String {
    front
        .iter()
        .find_map(|l| l.strip_prefix(key))
        .unwrap_or_else(|| panic!("no {key}"))
        .trim()
        .to_string()
}

#[test]
fn the_descriptor_is_upstreams_with_the_compact_variant() {
    let declaration = gsd_security::build().declaration();
    let agents = &declaration.surfaces.agents;
    assert_eq!(agents.len(), 1);
    let a = serde_json::to_value(&agents[0]).expect("json");
    let (front, _) = upstream("gsd-security-auditor.md");
    assert_eq!(a["id"], AGENT);
    assert_eq!(a["description"], field(&front, "description:"));
    // Upstream's Read, Bash, Glob, Grep, Skill as core maps them (`gsd/core/tests/port.rs` `class`), then the
    // checker role's SpecForge reads.
    let mut tools = vec!["read", "shell", "search", "skill"];
    tools.extend(gsd_kit::agent::CHECKER.reads);
    assert_eq!(a["tools"], serde_json::json!(tools));
    assert_eq!(a["color"], field(&front, "color:"));
    assert_eq!(a["color"], "red");
    assert_eq!(a["model"], "setting:model_overrides.gsd-security-auditor");
    assert_eq!(a["variants"], serde_json::json!(["compact"]));
    assert_eq!(a["variant_setting"], "specforge.agent_variant");
    assert_eq!(a["attribution"]["path"], "agents/gsd-security-auditor.md");
    assert_eq!(
        a["attribution"]["version"],
        concat!("v", gsd_kit::tracked_version!())
    );
}

// Upstream `tests/secure-phase-single-writer.test.cjs` (#2119, v1.19.0), 2 cases, both ported here; v1.24.0 deleted
// the file and keeps the two cases in `tests/text-contracts.batch8.test.cjs`.

#[test]
fn single_writer_the_auditor_tools_hold_no_write_or_edit() {
    let declaration = gsd_security::build().declaration();
    let a = serde_json::to_value(&declaration.surfaces.agents[0]).expect("json");
    let tools: Vec<&str> = a["tools"]
        .as_array()
        .expect("tools")
        .iter()
        .map(|t| t.as_str().expect("str"))
        .collect();
    assert!(!tools.is_empty());
    assert!(
        !tools.contains(&"write") && !tools.contains(&"edit"),
        "{tools:?}"
    );
    // And upstream's own list says the same, so a drift in the map is caught.
    let (front, _) = upstream("gsd-security-auditor.md");
    assert!(
        !front
            .iter()
            .any(|l| l.trim() == "- Write" || l.trim() == "- Edit")
    );
}

#[test]
fn single_writer_the_description_says_it_returns_a_verdict() {
    let declaration = gsd_security::build().declaration();
    let description = &declaration.surfaces.agents[0].description;
    assert!(
        !description.contains("Produces SECURITY.md"),
        "{description}"
    );
    assert!(description.contains("Returns structured"), "{description}");
    // The body says return-only (upstream's role: the orchestrator is the sole writer).
    let body = gsd_security::agents::FULL;
    assert!(
        body.contains("The auditor does NOT write any files"),
        "no return-only statement"
    );
}

/// The ported workflows' hook line, asked here too: the hooks of every capability extension at `verify:post`, one
/// answer per line, merged by no jq.
#[test]
fn the_hooks_line_asks_the_capability_extensions() {
    let workflow =
        gsd_security::prompts::asset("gsd-core/workflows/secure-phase.md").expect("the workflow");
    assert!(workflow.contains(
        "VERIFY_POST_HOOKS_JSON=$(for c in ai codebase ops security ui; do specforge gsd \"$c-hooks\" verify:post --pick . 2>/dev/null; done)   # one compact JSON answer per line, one per capability extension: its activeHooks / skippedHooks are those of every line, in order"
    ));
}

/// Step 4 option 2 must not tell the agent to close threats the person did not accept.
#[test]
fn the_secure_phase_text_does_not_close_accepted_threats() {
    let workflow =
        gsd_security::prompts::asset("gsd-core/workflows/secure-phase.md").expect("the workflow");
    let option = workflow
        .lines()
        .find(|l| l.starts_with("2. \"Accept all open"))
        .expect("option 2");
    assert!(!option.contains("set all CLOSED"), "{option}");
    assert!(option.contains("do not record it closed"), "{option}");
}
