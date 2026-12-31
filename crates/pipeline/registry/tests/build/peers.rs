//! `registry_build_peer_dependencies`: every declared peer is checked
//! against the loaded declarations' versions as a semver range. An
//! unsatisfied peer is E027; a range that is not a SemVer requirement is E073 (ADR 0041).

use specforge_common::Severity;
use specforge_extension_sdk::prelude::*;
use specforge_test_macros::test as spec;

use crate::support::{
    build, coded, codes, declare, diagnostics, extension, optional_peer, peer, software, versioned,
};

/// A pass's handler that finds nothing.
fn no_findings(_: &PassInput) -> Vec<PassDiagnostic> {
    Vec::new()
}

#[spec(requirement = "FEATURE-136")]
fn a_required_peer_in_range_passes() {
    let product = versioned(
        "@test/product",
        "1.0.0",
        vec![peer("@test/software", ">=1.0.0")],
    );
    let build = build([software(), product]);
    assert!(diagnostics(&build).is_empty(), "{:?}", diagnostics(&build));
}

#[spec(requirement = "FEATURE-136")]
fn a_missing_required_peer_is_e027() {
    let build = build([versioned(
        "@test/product",
        "1.0.0",
        vec![peer("@test/software", ">=1.0.0")],
    )]);

    let e027 = coded(&build, "E027");
    assert_eq!(e027.len(), 1, "{:?}", diagnostics(&build));
    assert_eq!(e027[0].severity, Severity::Error);
    assert_eq!(
        e027[0].message,
        "extension '@test/product' requires peer dependency '@test/software' >=1.0.0 which is not installed"
    );
    assert_eq!(
        e027[0].suggestion.as_deref(),
        Some("install it with: specforge add @test/software")
    );
    assert_eq!(codes(&build), ["E027"]);
}

#[spec(requirement = "FEATURE-136")]
fn a_peer_out_of_range_is_e027_naming_range_and_version() {
    let build = build([
        versioned("@test/software", "0.5.0", vec![]),
        versioned(
            "@test/product",
            "1.0.0",
            vec![peer("@test/software", ">=1.0.0")],
        ),
    ]);

    let e027 = coded(&build, "E027");
    assert_eq!(e027.len(), 1, "{:?}", diagnostics(&build));
    assert_eq!(e027[0].severity, Severity::Error);
    assert_eq!(
        e027[0].message,
        "extension '@test/product' requires peer dependency '@test/software' >=1.0.0 but version 0.5.0 is installed"
    );
}

#[spec(requirement = "FEATURE-136")]
fn a_missing_optional_peer_passes() {
    let build = build([versioned(
        "@test/software",
        "1.0.0",
        vec![optional_peer("@test/product", "^1.0")],
    )]);
    assert!(diagnostics(&build).is_empty(), "{:?}", diagnostics(&build));
}

#[spec(requirement = "FEATURE-136")]
fn an_installed_optional_peer_out_of_range_is_e027() {
    let build = build([
        versioned("@test/product", "2.0.0", vec![]),
        versioned(
            "@test/software",
            "1.0.0",
            vec![optional_peer("@test/product", "^1.0")],
        ),
    ]);

    assert_eq!(codes(&build), ["E027"]);
    let e027 = coded(&build, "E027");
    assert!(
        e027[0].message.contains("^1.0") && e027[0].message.contains("2.0.0"),
        "{}",
        e027[0].message
    );
}

#[spec(requirement = "FEATURE-136")]
fn a_peer_range_matches_as_semver() {
    for (range, installed, satisfied) in [
        ("^1.0.0", "1.2.3", true),
        ("^1.0.0", "2.0.0", false),
        ("~1.2.0", "1.2.5", true),
        ("~1.2.0", "1.3.0", false),
        ("1.0.0", "1.0.0", true),
        ("=1.0.0", "1.0.1", false),
        (">=1.0.0", "0.5.0", false),
        (">=1.0.0", "3.1.0", true),
    ] {
        let build = build([
            versioned("@test/software", installed, vec![]),
            versioned(
                "@test/product",
                "1.0.0",
                vec![peer("@test/software", range)],
            ),
        ]);
        let expected: &[&str] = if satisfied { &[] } else { &["E027"] };
        assert_eq!(codes(&build), expected, "{range} against {installed}");
    }
}

#[spec(requirement = "FEATURE-136")]
fn a_range_that_is_not_semver_is_e073_and_a_version_that_is_not_is_e027() {
    // Loaded, missing and optional-and-absent: the range is read first.
    let loaded = build([
        versioned("@test/software", "1.0.0", vec![]),
        versioned(
            "@test/product",
            "1.0.0",
            vec![peer("@test/software", "one-ish")],
        ),
    ]);
    let missing = build([versioned(
        "@t/bad",
        "1.0.0",
        vec![peer("@t/base", "one-ish")],
    )]);
    let absent_optional = build([versioned(
        "@t/bad",
        "1.0.0",
        vec![optional_peer("@t/base", "one-ish")],
    )]);
    for build in [&loaded, &missing, &absent_optional] {
        assert_eq!(codes(build), ["E073"], "{:?}", diagnostics(build));
        let e073 = coded(build, "E073");
        assert_eq!(e073[0].severity, Severity::Error);
        assert!(
            e073[0].message.contains("'one-ish'")
                && e073[0].message.contains("is not a SemVer requirement"),
            "{}",
            e073[0].message
        );
    }
}

#[spec(requirement = "FEATURE-136")]
fn a_peer_loaded_at_a_version_that_is_not_semver_is_e027() {
    let malformed_version = build([
        versioned("@test/software", "bad-version", vec![]),
        versioned(
            "@test/product",
            "1.0.0",
            vec![peer("@test/software", "^1.0.0")],
        ),
    ]);
    assert_eq!(codes(&malformed_version), ["E027"]);
    let e027 = coded(&malformed_version, "E027");
    assert_eq!(e027[0].severity, Severity::Error);
    assert!(
        e027[0]
            .message
            .ends_with("version 'bad-version' is installed, which is not SemVer"),
        "{}",
        e027[0].message
    );
}

#[spec(requirement = "FEATURE-136")]
fn an_extension_with_an_unsatisfied_peer_still_registers_its_kinds() {
    let mut product = declare("@test/product", |c| {
        c.kind("Feature", |k| {
            k.keyword("feature");
        });
    });
    product
        .handshake
        .peer_dependencies
        .push(peer("@test/software", ">=1.0.0"));
    let build = build([product]);

    assert_eq!(codes(&build), ["E027"]);
    let feature = build.kinds().get("feature").expect("registered");
    assert_eq!(feature.source_extension, "@test/product");
}

#[spec(requirement = "FEATURE-136")]
fn peer_dependency_checking_holds() {
    // declarations_in_load_order: software, then an extension with a peer
    // in range, one out of range, one missing and one malformed, then an
    // unnamed declaration (E030) and a cycle of passes (W145) to place the
    // peers' diagnostics among the declaration diagnostics.
    let mut checked = extension("@test/checked");
    checked.meta.peer_dependencies = vec![
        peer("@test/software", "^1.0.0"),
        peer("@test/software", "^2.0.0"),
        peer("@test/missing", "^1"),
        peer("@test/software", "one-ish"),
    ];
    checked.pass("a", |p| {
        p.after("b").run(no_findings);
    });
    checked.pass("b", |p| {
        p.after("a").run(no_findings);
    });
    let unnamed = declare("", |_| {});
    let build = build([software(), checked.declaration(), unnamed]);

    // peers_checked + unsatisfied_failed + unreadable_failed, in peer order,
    // after E030 and before W145.
    assert_eq!(codes(&build), ["E030", "E027", "E027", "E073", "W145"]);
    let e027 = coded(&build, "E027");
    assert!(e027[0].message.contains("^2.0.0") && e027[0].message.contains("1.0.0"));
    assert!(e027[1].message.contains("'@test/missing'"));
    assert!(e027.iter().all(|d| d.severity == Severity::Error));
    assert!(coded(&build, "E073")[0].message.contains("'one-ish'"));
}
