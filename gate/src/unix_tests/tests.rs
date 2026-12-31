use serde_json::json;

use super::*;

fn test(id: &str, attrs: &[&str]) -> Value {
    json!({"id": id, "kind": "item", "fields": {"test_id": id, "file": "a.rs", "attrs": attrs}})
}

fn ids(nodes: &[Value]) -> Vec<String> {
    let found = gated(&json!({ "nodes": nodes })).unwrap();
    found.into_iter().map(|gated| gated.id).collect()
}

/// The two tests that failed `dogfood` on Linux after a merge were gated so.
#[test]
fn a_test_gated_on_one_unix_is_found_with_its_cfg_and_file() {
    let macos = r#"cfg(target_os = "macos")"#;
    let export =
        json!({"nodes": [test("unix", &["cfg(unix)", "test"]), test("mac", &[macos, "test"])]});
    assert_eq!(
        gated(&export),
        Ok(vec![Gated {
            id: "mac".into(),
            file: "a.rs".into(),
            cfg: macos.into()
        }])
    );
}

#[test]
fn a_predicate_two_unix_hosts_answer_differently_is_found() {
    for cfg in [
        r#"cfg(target_os = "linux")"#,
        r#"cfg(target_os="linux")"#,
        r#"cfg(not(target_os = "macos"))"#,
        r#"cfg(all(unix, target_arch = "aarch64"))"#,
        r#"cfg(any(target_os = "windows", target_os = "linux"))"#,
        r#"cfg(target_vendor = "apple")"#,
        r#"cfg(all(test, target_env = "gnu"))"#,
        "cfg(target_thread_local)",
    ] {
        assert_eq!(ids(&[test("t", &[cfg])]), ["t"], "{cfg}");
    }
}

#[test]
fn a_predicate_every_unix_answers_alike_is_not() {
    for cfg in [
        "cfg(unix)",
        "cfg(not(windows))",
        "cfg(test)",
        r#"cfg(target_family = "unix")"#,
        r#"cfg(target_os = "windows")"#,
        r#"cfg(any(windows, target_os = "windows"))"#,
        r#"cfg(feature = "target_os")"#,
    ] {
        assert!(ids(&[test("t", &[cfg])]).is_empty(), "{cfg}");
    }
}

/// A gate on what is no test, or an attribute that is no `cfg(…)`, hides no test: `cfg_attr(…, ignore)` leaves it
/// compiled, and `@rust/test` reads it as skipped.
#[test]
fn only_a_cfg_of_a_test_counts() {
    let macos = r#"cfg(target_os = "macos")"#;
    let helper = json!({"id": "h", "kind": "item", "fields": {"attrs": [macos]}});
    let ignored = test("i", &[r#"cfg_attr(target_os = "macos", ignore)"#, "test"]);
    assert!(ids(&[helper, ignored, test("t", &["cfg(unix)"])]).is_empty());
}

/// An export that stopped carrying the attributes would pass every tree.
#[test]
fn an_export_of_another_shape_is_an_error() {
    for export in [
        json!({}),
        json!({"nodes": []}),
        json!({"nodes": [test("t", &["test"])]}),
    ] {
        let refused = gated(&export).unwrap_err();
        assert!(refused.contains("its shape changed"), "{refused}");
    }
}
