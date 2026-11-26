//! What the drop guard an attribute injects records: one outcome per guard, `failed` when the test panics and
//! `passed` when it returns, `#[should_panic]` inverting both, and the panic still reaching the harness. Its own
//! binary: it drains the global registry, which another test's guard would write to while it runs.
#![allow(
    clippy::unwrap_used,
    reason = "a test's unwrap is its assertion: a None or an Err fails the test"
)]

use specforge_protocol_types::TestStatus;
use specforge_test::guard::TestGuard;
use specforge_test::registry;
use specforge_test_macros::test as specforge_test;

/// Run a body under a guard, as the attribute's expansion does: `expect_panic` is `#[should_panic]`.
fn guarded(test_name: &'static str, expect_panic: bool, panics: bool) {
    let run = std::panic::catch_unwind(|| {
        let _guard = TestGuard::with_expectations(
            "requirement",
            "REQ-01",
            module_path!(),
            test_name,
            file!(),
            line!(),
            None,
            expect_panic,
        );
        assert!(!panics, "{test_name} panics");
    });
    assert_eq!(
        run.is_err(),
        panics,
        "{test_name}: the panic reaches the harness"
    );
}

#[specforge_test(requirement = "INVARIANT-03")]
#[specforge_test(requirement = "INVARIANT-04")]
fn the_guard_records_one_outcome_and_should_panic_inverts_it() {
    registry::drain();
    guarded("returns", false, false);
    guarded("panics", false, true);
    guarded("should_panic_panics", true, true);
    guarded("should_panic_returns", true, false);
    let recorded: Vec<(String, TestStatus)> = registry::drain()
        .into_iter()
        .map(|e| (e.test_name, e.status))
        .collect();
    let expected = [
        ("returns", TestStatus::Passed),
        ("panics", TestStatus::Failed),
        ("should_panic_panics", TestStatus::Passed),
        ("should_panic_returns", TestStatus::Failed),
    ]
    .map(|(name, status)| (name.to_string(), status));
    assert_eq!(recorded, expected);
}
