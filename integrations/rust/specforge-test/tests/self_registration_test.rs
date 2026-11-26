//! Its own test binary: the guards these tests record must not race the
//! registry assertions in `macro_test.rs`.
#![allow(
    clippy::unwrap_used,
    reason = "a test's unwrap is its assertion: a None or an Err fails the test"
)]

/// The attribute alone registers the test: there is no `#[test]` here, yet
/// this runs (and shows in `cargo test -- --list`).
#[specforge_test_macros::test(requirement = "ATTR-01")]
fn the_attribute_alone_registers_the_test() {
    assert_eq!(1 + 1, 2);
}

/// A leftover `#[test]` above the attribute registers the test twice: its
/// second run fails, telling the user to remove the `#[test]`.
#[specforge_test_macros::test(requirement = "INVARIANT-05")]
fn a_test_registered_twice_fails_its_second_run() {
    use specforge_test::__private::assert_registered_once;
    assert_registered_once("m", "twice", "e", Some("v"));
    let second = std::panic::catch_unwind(|| assert_registered_once("m", "twice", "e", Some("v")));
    let message = second.expect_err("the second registration must fail");
    let message = message
        .downcast_ref::<String>()
        .cloned()
        .unwrap_or_default();
    assert!(message.contains("remove its #[test]"), "{message}");
    // A different obligation of the same test is a separate registration.
    assert_registered_once("m", "twice", "e", Some("other"));
}
