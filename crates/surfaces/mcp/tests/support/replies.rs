//! The fixture and the calls that observe every core tool's reply: the
//! pins of `tool_replies.rs` and the conformance probe of `revision.rs`
//! read the same calls.

use serde_json::{Value, json};
use tempfile::TempDir;

use super::{Serve, Served, TestProject, call_tool};

/// The manifest's extensions: `@gsd/core` with its required peer.
const GSD: &[&str] = &["@specforge/checks", "@gsd/core"];

/// Requirement `ALPHA-01`, which phase `v1.0/01` lists, and the untitled phase `v1.0/02`, which lists the missing
/// `ALPHA-02` (E003, its fix replaces it with `ALPHA-01`).
const TEXT: &str = "requirement ALPHA-01 \"Alpha\" {\n  text \"Users need alpha\"\n  category \"c\"\n  tier v1\n}\n\n\
milestone v1.0 \"One\" {\n}\n\n\
phase 01 \"Beta\" {\n  milestone v1.0\n  slug \"beta\"\n  goal \"Beta works\"\n  requirements [ALPHA-01]\n  \
success_criteria [\"Beta starts\", \"Beta stops\"]\n}\n\n\
phase 02 {\n  milestone v1.0\n  slug \"ghost\"\n  goal \"Ghost works\"\n  requirements [ALPHA-02]\n  \
success_criteria [\"Ghost starts\", \"Ghost stops\"]\n}\n";

/// A project holding [`TEXT`], a Rust source file and an inference manifest, served with the builtin components.
pub fn reading() -> Served {
    TestProject::new()
        .enabling(GSD)
        .file("test.spec", TEXT)
        .file("src/lib.rs", "pub fn f() {}\n")
        .file(
            "specforge-infer.json",
            json!({"version": 1, "source_roots": ["src"]}).to_string(),
        )
        .serve_components()
}

/// [`reading`] plus a misformatted file: a fresh one per mutation call.
pub fn writing() -> Served {
    let served = reading();
    served.write(
        "misformatted.spec",
        "requirement GAMMA-01 \"Gamma\" {\n      text    \"The system MUST work\"\n  category \"c\"\n  tier v2\n}\n",
    );
    served
}

/// A project `@rust/test` collects from with its real peers, with the JUnit report its last run left.
pub fn collected() -> TempDir {
    TestProject::new()
        .enabling(&[
            "@specforge/checks",
            "@gsd/core",
            "@code/core",
            "@rust/cargo",
            "@rust/source",
            "@rust/test",
        ])
        .file(
            "app.spec",
            "requirement ALPHA-01 \"Alpha\" {\n  text \"Users need alpha\"\n  category \"c\"\n  tier v2\n}\n",
        )
        .file("Cargo.toml", "")
        .file(
            ".specforge/reports/rust-test.xml",
            r#"<testsuites><testsuite name="demo" tests="1"><testcase name="tests::works" classname="demo"/></testsuite></testsuites>"#,
        )
        .into_dir()
}

/// Every read of a core tool, as (tool, arguments as JSON text).
pub const READS: &[(&str, &str)] = &[
    ("specforge.query", r#"{"entity_id":"ALPHA-01"}"#),
    (
        "specforge.query",
        r#"{"entity_id":"ALPHA-01","format":"brief"}"#,
    ),
    (
        "specforge.query",
        r#"{"entity_id":"ALPHA-01","format":"context"}"#,
    ),
    (
        "specforge.query",
        r#"{"entity_id":"ALPHA-01","include_coverage":true}"#,
    ),
    ("specforge.validate", "{}"),
    ("specforge.analyze", "{}"),
    ("specforge.export", r#"{"format":"brief"}"#),
    ("specforge.trace", r#"{"entity_id":"ALPHA-01"}"#),
    (
        "specforge.trace",
        r#"{"plan":{"plan_id":"p","entries":[{"entity_id":"ALPHA-01","action":"implement"},{"entity_id":"nope","action":"implement"}]}}"#,
    ),
    ("specforge.search", r#"{"query":"a"}"#),
    ("specforge.search", r#"{"query":""}"#),
    ("specforge.explain", r#"{"code":"W018"}"#),
    ("specforge.explain", r#"{"code":"E047"}"#),
    ("specforge.schema", r#"{"include_validation_rules":true}"#),
    ("specforge.model", "{}"),
    ("specforge.outline_extensions", "{}"),
    ("specforge.coverage", "{}"),
    ("specforge.stats", "{}"),
    ("specforge.list", "{}"),
    ("specforge.inspect", r#"{"entity_id":"ALPHA-01"}"#),
    ("specforge.inspect", r#"{"entity_id":"v1.0/02"}"#),
    ("specforge.find_definition", r#"{"entity_id":"ALPHA-01"}"#),
    (
        "specforge.find_references",
        r#"{"entity_id":"ALPHA-01","direction":"both","include_declaration":true}"#,
    ),
    ("specforge.outline", r#"{"file":"test.spec"}"#),
    ("specforge.suggest_fixes", "{}"),
    ("specforge.extensions", "{}"),
    ("specforge.providers", "{}"),
    ("specforge.settings", "{}"),
    ("specforge.doctor", "{}"),
    ("specforge.render", r#"{"format":"brief"}"#),
    ("specforge.infer_progress", "{}"),
    ("specforge.infer_gaps", "{}"),
    (
        "specforge.find_implementation",
        r#"{"entity_id":"ALPHA-01"}"#,
    ),
    ("specforge.prompt", r#"{"name":"review"}"#),
    (
        "specforge.find_spec_for_source",
        r#"{"file_path":"src/lib.rs"}"#,
    ),
];

/// Every mutation of a core tool, as (tool, arguments); `<elsewhere>` is a
/// fresh directory outside the served project, `<greet>` the greet
/// fixture's blob and `<collected>` [`collected`]'s directory. Each call
/// runs on a fresh [`writing`] server (see [`write_all`] for the repeats).
pub const WRITES: &[(&str, &str)] = &[
    ("specforge.format", r#"{"check":true,"diff":true}"#),
    ("specforge.format", "{}"),
    (
        "specforge.rename",
        r#"{"entity_id":"ALPHA-01","new_name":"GAMMA-02","dry_run":true}"#,
    ),
    (
        "specforge.rename",
        r#"{"entity_id":"ALPHA-01","new_name":"GAMMA-02"}"#,
    ),
    (
        "specforge.edit",
        r#"{"edits":[{"op":"set","entity_id":"ALPHA-01","field":"text","value":"The system MUST work"}],"dry_run":true}"#,
    ),
    (
        "specforge.edit",
        r#"{"edits":[{"op":"set","entity_id":"ALPHA-01","field":"text","value":"The system MUST work"}]}"#,
    ),
    ("specforge.init", r#"{"path":"<elsewhere>/new"}"#),
    (
        "specforge.add_extension",
        r#"{"specifiers":["@rust/cargo"],"dry_run":true}"#,
    ),
    (
        "specforge.add_extension",
        r#"{"specifiers":["@code/core"]}"#,
    ),
    ("specforge.add_extension", r#"{"specifiers":["<greet>"]}"#),
    ("specforge.add_extension", r#"{"specifiers":["<greet>"]}"#),
    (
        "specforge.remove_extension",
        r#"{"name":"@gsd/core","dry_run":true}"#,
    ),
    ("specforge.migrate", r#"{"dry_run":true}"#),
    (
        "specforge.settings_set",
        r#"{"extension":"@specforge/checks","name":"families.files","unset":true,"dry_run":true}"#,
    ),
    (
        "specforge.infer_session",
        r#"{"action":"start","source_roots":["src"]}"#,
    ),
    (
        "specforge.infer_session",
        r#"{"action":"mark_analyzed","source_file":"src/lib.rs"}"#,
    ),
    ("specforge.collect", r#"{"path":"<collected>"}"#),
];

/// One observed call.
pub struct Observed {
    pub tool: &'static str,
    pub arguments: String,
    pub response: Value,
}

impl Observed {
    /// The reply as the pins read it ([`reply`]).
    pub fn reply(&self) -> Value {
        reply(&self.response)
    }
}

/// `structuredContent` when present, else the first text block parsed as
/// JSON, else the text as a string; for an `isError` result,
/// `{"error": <McpError>}`.
pub fn reply(response: &Value) -> Value {
    let result = &response["result"];
    let text = result["content"][0]["text"].as_str().unwrap_or_default();
    let parsed = || serde_json::from_str::<Value>(text).unwrap_or_else(|_| json!(text));
    if result["isError"] == true {
        return json!({ "error": parsed() });
    }
    match result.get("structuredContent") {
        Some(structured) => structured.clone(),
        None => parsed(),
    }
}

/// Every read of [`READS`], on one served [`reading`] project.
pub fn read_all() -> Vec<Observed> {
    let mut served = reading();
    READS
        .iter()
        .map(|(tool, arguments)| Observed {
            tool,
            arguments: (*arguments).to_string(),
            response: call_tool(&mut served, tool, parse(arguments)),
        })
        .collect()
}

/// Every mutation of [`WRITES`]. Each runs on a fresh [`writing`] server,
/// except the second greet install (the already-present reply), which
/// repeats the first on the same server, and `mark_analyzed`, which follows
/// `start` on the same server.
pub fn write_all() -> Vec<Observed> {
    let elsewhere = TempDir::new().expect("a temp dir");
    let greet = specforge_component::committed::GREET.path();
    // The project a collect names lies inside the served one (ADR 0092), so
    // it is built for the call, not before the server.
    let fill = |arguments: &str, served: &Served| {
        let mut arguments =
            arguments.replace("<elsewhere>", elsewhere.path().to_str().expect("UTF-8"));
        if arguments.contains("<greet>") {
            let inside = super::blob_in(served.root(), greet.clone());
            arguments = arguments.replace("<greet>", inside.to_str().expect("UTF-8"));
        }
        if arguments.contains("<collected>") {
            let collected = super::within(served.root(), collected());
            return arguments.replace("<collected>", collected.path().to_str().expect("UTF-8"));
        }
        arguments
    };
    let mut observed = Vec::new();
    let mut served = writing();
    let mut previous: Option<(&str, &str)> = None;
    for &(tool, arguments) in WRITES {
        let continues = previous.is_some_and(|(before_tool, before)| {
            before_tool == tool
                && ((tool == "specforge.add_extension" && before == arguments)
                    || (tool == "specforge.infer_session" && before.contains("start")))
        });
        if !continues {
            served = writing();
        }
        let filled = fill(arguments, &served);
        // Init creates the first project of a session: none is served for it.
        let response = if tool == "specforge.init" {
            call_tool(&mut super::unserved(), tool, parse(&filled))
        } else {
            call_tool(&mut served, tool, parse(&filled))
        };
        observed.push(Observed {
            tool,
            response,
            arguments: arguments.to_string(),
        });
        previous = Some((tool, arguments));
    }
    observed
}

fn parse(arguments: &str) -> Value {
    serde_json::from_str(arguments).expect("the arguments are JSON")
}
