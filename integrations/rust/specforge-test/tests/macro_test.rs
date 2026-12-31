#![allow(
    clippy::unwrap_used,
    reason = "a test's unwrap is its assertion: a None or an Err fails the test"
)]

use specforge_protocol_types::TestStatus;
use specforge_test::registry;
use std::sync::Mutex;

static SERIAL: Mutex<()> = Mutex::new(());

#[test]
fn macro_injects_guard_that_records_to_registry() {
    let _lock = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    registry::drain();

    annotated_passing_test();

    let entries = registry::drain();
    assert_eq!(
        entries.len(),
        1,
        "expected 1 entry from macro-annotated function"
    );
    assert_eq!(entries[0].entity_kind, "requirement");
    assert_eq!(entries[0].entity_id, "USER-01");
    assert_eq!(entries[0].status, TestStatus::Passed);
}

#[test]
fn macro_accepts_custom_entity_kind() {
    let _lock = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    registry::drain();

    annotated_custom_kind_test();

    let entries = registry::drain();
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].entity_kind, "constraint");
    assert_eq!(entries[0].entity_id, "naming_convention");
    assert_eq!(entries[0].status, TestStatus::Passed);
}

#[test]
fn a_keyword_entity_kind_is_accepted() {
    let _lock = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    registry::drain();

    annotated_keyword_kind();

    let entries = registry::drain();
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].entity_kind, "struct");
    assert_eq!(entries[0].entity_id, "TestGuard");
}

#[test]
fn multiple_attributes_produce_multiple_guards() {
    let _lock = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    registry::drain();

    annotated_multi_entity();

    let entries = registry::drain();
    assert_eq!(
        entries.len(),
        2,
        "expected 2 entries from double-annotated function"
    );
    assert!(entries.iter().all(|e| e.entity_kind == "requirement"));
    let mut ids: Vec<&str> = entries.iter().map(|e| e.entity_id.as_str()).collect();
    ids.sort_unstable();
    assert_eq!(ids, ["USER-01", "USER-02"]);
}

#[test]
fn stacked_attributes_of_different_kinds_each_record_a_guard() {
    let _lock = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    registry::drain();

    annotated_mixed_kinds();

    let mut recorded: Vec<(String, String)> = registry::drain()
        .into_iter()
        .map(|e| (e.entity_kind, e.entity_id))
        .collect();
    recorded.sort_unstable();
    assert_eq!(
        recorded,
        [
            ("requirement".to_string(), "USER-01".to_string()),
            ("struct".to_string(), "TestGuard".to_string()),
        ]
    );
}

#[test]
fn panicking_annotated_function_records_fail() {
    let _lock = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    registry::drain();

    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        annotated_panicking();
    }));

    assert!(result.is_err());
    let entries = registry::drain();
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].status, TestStatus::Failed);
}

// Helper functions with the macro attribute, called directly: `__guard_only`
// records the guard without registering them as tests.
#[specforge_test_macros::test(requirement = "USER-01", __guard_only)]
fn annotated_passing_test() {}

// A custom kind word passes through the macro unchanged.
#[specforge_test_macros::test(constraint = "naming_convention", __guard_only)]
fn annotated_custom_kind_test() {}

// Entity kinds that are Rust keywords are accepted as written.
#[specforge_test_macros::test(struct = "TestGuard", __guard_only)]
fn annotated_keyword_kind() {}

#[specforge_test_macros::test(requirement = "USER-01", __guard_only)]
#[specforge_test_macros::test(requirement = "USER-02", __guard_only)]
fn annotated_multi_entity() {}

// A requirement stacked over a keyword kind: each attribute adds its guard.
#[specforge_test_macros::test(requirement = "USER-01", __guard_only)]
#[specforge_test_macros::test(struct = "TestGuard", __guard_only)]
fn annotated_mixed_kinds() {}

#[specforge_test_macros::test(requirement = "USER-03", __guard_only)]
fn annotated_panicking() {
    panic!("simulated failure");
}
