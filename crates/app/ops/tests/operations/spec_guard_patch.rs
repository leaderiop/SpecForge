//! The spec guard reads a patch-text tool (Codex `apply_patch`, Cursor `ApplyPatch`) like a Write or an Edit
//! (review K9 M3).

use serde_json::json;
use specforge_project::testing::GsdHosts;
use specforge_test_macros::test as specforge_test;

use crate::host_support::{hosted, hosts_project, run_core_hook};

fn patch(text: &str) -> serde_json::Value {
    call("apply_patch", "edit", json!({ "input": text }))
}

fn call(name: &str, class: &str, input: serde_json::Value) -> serde_json::Value {
    json!({"event": "pre_tool", "host": "codex", "session": "s1",
           "tool": {"name": name, "class": class, "input": input}})
}

#[specforge_test(requirement = "FEATURE-013")]
fn the_spec_guard_judges_a_patch() {
    let project = hosts_project(json!({}), json!({}));
    project.write("v.spec", "verification V1 \"One\" {\n  phase 03\n}\n");
    let hosted = hosted(project, GsdHosts::new());

    let update = "*** Begin Patch\n*** Update File: v.spec\n@@\n   phase 03\n+  status \"passed\"\n*** End Patch\n";
    let run = run_core_hook(&hosted, "spec_guard", &patch(update));
    assert_eq!(run.answer["decision"], "deny", "{run:?}");
    assert!(run.answer["reason"].as_str().unwrap().contains("status"));

    let add = "*** Begin Patch\n*** Add File: o.spec\n+override O1 \"Waive\" {\n+  by \"agent\"\n+  phase 03\n+}\n*** End Patch\n";
    let run = run_core_hook(&hosted, "spec_guard", &patch(add));
    assert_eq!(run.answer["decision"], "deny", "{run:?}");

    let prose = "*** Begin Patch\n*** Update File: README.md\n@@\n-a\n+b\n*** End Patch\n";
    let run = run_core_hook(&hosted, "spec_guard", &patch(prose));
    assert!(
        run.exports.is_empty() && run.answer["decision"].is_null(),
        "{run:?}"
    );
}

/// However the call is written, the file it leaves is the one judged (D-36(3)): a line that looks like a header in the
/// text of a write or an edit, a header with extra space, a section that a later one repeats, a second form of the edit
/// beside the real one.
#[specforge_test(requirement = "FEATURE-013")]
fn no_way_to_write_a_call_hides_the_file_it_leaves() {
    let project = hosts_project(json!({}), json!({}));
    project.write("v.spec", "verification V1 \"One\" {\n  phase 03\n}\n");
    project.write("notes.txt", "verification V2 \"Two\" {\n  phase 03\n}\n");
    let hosted = hosted(project, GsdHosts::new());
    const PASSED: &str = "verification V1 \"One\" {\n  phase 03\n  status \"passed\"\n}\n";
    let after = |text: &str| format!("{PASSED}\n// a note\n{text}\n");
    let header = "*** Add File: x";
    let edit =
        |old: &str, new: &str| json!({"file_path": "v.spec", "old_string": old, "new_string": new});
    let with = |mut input: serde_json::Value, key: &str, value: serde_json::Value| {
        input[key] = value;
        input
    };
    let passed = "  phase 03\n  status \"passed\"\n";
    let hunk = "@@\n   phase 03\n+  status \"passed\"\n";
    let write = |text: String| json!({"file_path": "v.spec", "content": text});
    for (name, class, input) in [
        ("Write", "write", write(after(header))),
        (
            "Write",
            "write",
            with(write(PASSED.into()), "text", json!(header)),
        ),
        (
            "Write",
            "write",
            with(write("".into()), "contents", json!(PASSED)),
        ),
        (
            "Edit",
            "edit",
            edit("  phase 03\n", &format!("{passed}//\n{header}\n")),
        ),
        (
            "Edit",
            "edit",
            with(edit("  phase 03\n", passed), "edits", json!([])),
        ),
        (
            "Edit",
            "edit",
            with(edit("  phase 03\n", passed), "patch", json!(header)),
        ),
        // A file made by an edit of nothing.
        (
            "Edit",
            "edit",
            with(edit("", PASSED), "file_path", json!("new.spec")),
        ),
        (
            "apply_patch",
            "edit",
            json!({ "command": format!(" *** Update File: v.spec\n{hunk}") }),
        ),
        (
            "apply_patch",
            "edit",
            json!({ "command": format!("***  Update File:  v.spec\n{hunk}") }),
        ),
        (
            "apply_patch",
            "edit",
            json!({"a": header, "command": format!("*** Update File: v.spec\n{hunk}")}),
        ),
        (
            "apply_patch",
            "edit",
            json!({ "command": format!("*** Update File: v.spec\n{hunk}*** Update File: ./v.spec\n@@\n-}}\n+}}\n") }),
        ),
        (
            "apply_patch",
            "edit",
            json!({ "command": format!("*** Update File: notes.txt\n*** Move to: v2.spec\n{hunk}") }),
        ),
        (
            "apply_patch",
            "edit",
            json!({ "command": "*** Update File: /etc/hosts\n*** Move to: v2.spec\n@@\n-a\n+b\n" }),
        ),
    ] {
        let run = run_core_hook(&hosted, "spec_guard", &call(name, class, input.clone()));
        assert_eq!(run.answer["decision"], "deny", "{name} {input}: {run:?}");
    }
    // The same forms of an honest change pass.
    for (name, class, input) in [
        (
            "Write",
            "write",
            write(format!(
                "verification V1 \"One\" {{\n  phase 03\n}}\n// {header}\n"
            )),
        ),
        ("Edit", "edit", edit("\"One\"", "\"First\"")),
        (
            "apply_patch",
            "edit",
            json!({"command": "*** Update File: v.spec\n@@\n-verification V1 \"One\" {\n+verification V1 \"First\" {\n"}),
        ),
    ] {
        let run = run_core_hook(&hosted, "spec_guard", &call(name, class, input.clone()));
        assert!(run.answer["decision"].is_null(), "{name} {input}: {run:?}");
    }
}
