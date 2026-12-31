use serde_json::json;

use super::*;

const PATCH: &str = "*** Begin Patch\n*** Update File: a.spec\n@@\n keep\n-old\n+new\n*** Add File: b.spec\n+one\n+two\n*** Delete File: c.spec\n*** End Patch\n";

fn tool(name: &str, class: &str, input: Value) -> ToolUse {
    ToolUse {
        name: name.into(),
        class: class.into(),
        input,
    }
}

/// What `patch` leaves of `files`, by its first reading.
fn left(patch: &str, files: &[(&str, &str)]) -> Option<BTreeMap<String, String>> {
    let read = |at: &str| {
        let found = files.iter().find(|(name, _)| *name == at);
        found.map(|(_, text)| text.to_string())
    };
    after(
        &readings(patch)[0],
        |name| Some(name.into()),
        |_| true,
        read,
    )
    .map(|left| left.texts)
}

#[test]
fn a_patch_is_read_into_the_files_it_leaves() {
    assert_eq!(paths(PATCH), ["a.spec", "b.spec", "c.spec"]);
    assert_eq!(readings(PATCH).len(), 1);
    let texts = left(PATCH, &[("a.spec", "x\nkeep\nold\ny\n")]).unwrap();
    assert_eq!(texts["a.spec"], "x\nkeep\nnew\ny\n");
    assert_eq!(texts["b.spec"], "one\ntwo\n");
    assert_eq!(texts["c.spec"], "");
}

#[test]
fn a_hunk_that_does_not_apply_is_the_hosts_to_refuse() {
    assert_eq!(left(PATCH, &[("a.spec", "other\n")]), None);
}

/// A patch is a patch tool's input, in whatever member holds it, and never the text of another tool's (D-36(3)).
#[test]
fn a_patch_is_read_from_a_patch_tool_alone() {
    for patches in [
        tool("apply_patch", "edit", json!({"command": PATCH})),
        tool("apply_patch", "edit", json!(PATCH)),
        tool("ApplyPatch", "edit", json!({"input": {"patch": [PATCH]}})),
        // Codex's patch tool by its alias, and by a shell command it applies itself.
        tool("Edit", "edit", json!({"command": PATCH})),
        tool(
            "Bash",
            "shell",
            json!({"command": format!("apply_patch <<'EOF'\n{PATCH}EOF\n")}),
        ),
    ] {
        assert_eq!(texts_of(&patches).len(), 1, "{patches:?}");
    }
    for text in ["content", "contents", "text", "new_string", "old_string"] {
        let write = tool(
            "Write",
            "write",
            json!({"file_path": "a.spec", text: PATCH}),
        );
        assert!(texts_of(&write).is_empty(), "{text}");
    }
    for other in [
        tool(
            "Bash",
            "shell",
            json!({"command": format!("cat <<'EOF'\n{PATCH}EOF\n")}),
        ),
        tool("mcp__x__y", "mcp:x/y", json!({"text": PATCH})),
        tool("apply_patch", "edit", json!({"command": "ls"})),
    ] {
        assert!(texts_of(&other).is_empty(), "{other:?}");
    }
    // A second text beside the patch hides neither.
    let two = tool(
        "apply_patch",
        "edit",
        json!({"a": "*** Add File: x", "command": PATCH}),
    );
    assert_eq!(texts_of(&two).len(), 2);
}

/// A header is read as a host reads it, trimmed; and a line that opens as a marker and is none makes a patch unknown.
#[test]
fn a_header_is_read_however_it_is_spaced() {
    for header in [
        "*** Add File: b.spec",
        " *** Add File: b.spec",
        "\t*** Add File: b.spec",
        "***  Add File: b.spec",
        "***\tAdd File:  b.spec  ",
        "***Add File:b.spec",
        "*** Add File : b.spec\r",
    ] {
        let patch = format!("*** Begin Patch\n{header}\n+one\n*** End Patch\n");
        assert_eq!(paths(&patch), ["b.spec"], "{header:?}");
        assert!(is_known(&patch), "{header:?}");
        assert_eq!(left(&patch, &[]).unwrap()["b.spec"], "one\n", "{header:?}");
    }
    for header in ["*** Copy File: b.spec", " *** add file: b.spec", "***"] {
        assert!(
            !is_known(&format!("*** Begin Patch\n{header}\n")),
            "{header:?}"
        );
    }
    assert!(is_known(PATCH));
}

/// A line of the file may be a header's text: each way to read it is one reading.
#[test]
fn a_padded_header_in_an_update_is_read_both_ways() {
    let patch = "*** Update File: a.spec\n@@\n *** Add File: x\n-old\n+new\n";
    let [headers, file] = &readings(patch)[..] else {
        panic!("two readings");
    };
    assert_eq!(headers.len(), 2);
    let texts = after(
        file,
        |name| Some(name.into()),
        |_| true,
        |_| Some("*** Add File: x\nold\n".into()),
    );
    assert_eq!(texts.unwrap().texts["a.spec"], "*** Add File: x\nnew\n");
}

/// Each section sees what the ones before it left, whichever way it names the file, and a file moved in is judged where
/// it lands.
#[test]
fn a_later_section_hides_no_earlier_one() {
    let twice = "*** Update File: a.spec\n-one\n+ONE\n*** Update File: a.spec\n-two\n+TWO\n";
    let texts = left(twice, &[("a.spec", "one\ntwo\n")]).unwrap();
    assert_eq!(texts["a.spec"], "ONE\nTWO\n");

    let moved = "*** Update File: a.txt\n*** Move to: b.spec\n@@\n-one\n+two\n";
    let spec = |at: &str| at.ends_with(".spec");
    let moved = &readings(moved)[0];
    let inside = after(
        moved,
        |name| Some(name.into()),
        spec,
        |_| Some("one\n".into()),
    );
    assert_eq!(inside.unwrap().texts["b.spec"], "two\n");
    // From outside the project: its text is not read, and it says so.
    let outside = after(
        moved,
        |name| spec(name).then(|| name.into()),
        spec,
        |_| None,
    );
    assert_eq!(outside.unwrap().unread, ["b.spec"]);
}

/// A line is found as Codex finds it, so a hunk the host applies is judged.
#[test]
fn a_hunk_is_found_as_the_host_finds_it() {
    let files = [("a.spec", "a {\n  x “1” \n}\nb {\n  x “1” \n}\n")];
    let of = |hunk: &str| left(&format!("*** Update File: a.spec\n{hunk}"), &files);
    let changed = |hunk: &str| of(hunk).unwrap()["a.spec"].clone();
    let first = "a {\n  y\n}\nb {\n  x “1” \n}\n";
    let second = "a {\n  x “1” \n}\nb {\n  y\n}\n";
    assert_eq!(changed("@@\n-  x “1”\n+  y\n"), first);
    assert_eq!(changed("@@\n-x “1”\n+  y\n"), first);
    assert_eq!(changed("@@\n-  x \"1\"\n+  y\n"), first);
    assert_eq!(changed("@@ b {\n-  x “1”\n+  y\n"), second);
    assert_eq!(changed("@@\n-  x “1”\n+  y\n }\n*** End of File\n"), second);
    // New lines alone: at the end as Codex puts them, and after the line named as the format says.
    let each: Vec<String> = readings("*** Update File: a.spec\n@@ b {\n+  y\n")
        .iter()
        .map(|reading| {
            let read = |_: &str| Some(files[0].1.to_string());
            let left = after(reading, |name| Some(name.into()), |_| true, read);
            left.unwrap().texts["a.spec"].clone()
        })
        .collect();
    let named = "a {\n  x “1” \n}\nb {\n  y\n  x “1” \n}\n";
    assert_eq!(each, [&format!("{}  y\n", files[0].1), named]);
    assert_eq!(changed("@@\n+c\n"), format!("{}c\n", files[0].1));
    assert_eq!(of("@@ none\n+c\n"), None);
    assert_eq!(of("@@\n-  z\n+  y\n"), None);
}
