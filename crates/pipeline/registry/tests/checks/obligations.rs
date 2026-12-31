//! `verify` statements are not fields (ADR 0094): a field named `verify` is checked like any field, and statements
//! on a kind that accepts none are W158. Every test starts from `.spec` text (ADR 0115).

use specforge_test_macros::test as spec;

use specforge_common::codes;

use crate::support::written::checked;
use crate::support::{build, declare, software};

/// What W158's suggestion says to do: remove the statements.
const W158_HINT: &str = "accepts no verify obligations: remove the statements";

#[spec(requirement = "FEATURE-018")]
#[spec(requirement = "FEATURE-141")]
fn a_field_named_verify_is_checked_like_any_field() {
    // `verify` followed by no string is a field (`verify string`), not a statement.
    let text = "behavior b1 \"B\" {\n  verify string\n}\n";
    let diags = checked(&build([software()]), &[("test.spec", text)]);
    assert_eq!(diags.len(), 1, "{diags:?}");
    assert_eq!(diags[0].code, "W020");
    assert!(diags[0].message.contains("'verify'"), "{diags:?}");
    // Not W158's hint: a field is no verify statement.
    assert!(
        !diags[0]
            .suggestion
            .as_deref()
            .is_some_and(|s| s.contains(W158_HINT)),
        "{diags:?}"
    );
}

#[spec(requirement = "FEATURE-018")]
#[spec(requirement = "FEATURE-141")]
fn statements_on_a_kind_that_accepts_none_are_w158() {
    let build = build([declare("@test/software", |c| {
        c.kind("Behavior", |k| {
            k.keyword("behavior")
                .testable(true)
                .singleton(false)
                .supports_verify(false);
        });
    })]);
    let text = "behavior b1 \"B\" {\n  verify unit \"x\"\n}\n";
    let diags = checked(&build, &[("test.spec", text)]);
    assert_eq!(diags.len(), 1, "{diags:?}");
    assert_eq!(diags[0].code, codes::W158.id());
    assert!(
        diags[0]
            .suggestion
            .as_deref()
            .is_some_and(|s| s.contains(W158_HINT)),
        "{diags:?}"
    );
}
