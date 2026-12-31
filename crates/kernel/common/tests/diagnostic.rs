//! A diagnostic is built from its code: a core code's constant gives it
//! the catalogued level, a graded code takes the pass's severity, and a
//! code that arrives as text keeps the severity it came with.
#![allow(
    clippy::unwrap_used,
    reason = "a test's unwrap is its assertion: a None or an Err fails the test"
)]

use specforge_common::{
    CustomRuleFailure, Diagnostic, DiagnosticData, Severity, SourceSpan, Sym, codes,
};
use specforge_test::prelude::*;

#[specforge_test(requirement = "INVARIANT-017")]
fn diagnostic_new_takes_the_catalogued_level() {
    for (code, severity) in [
        (codes::W112, Severity::Warning),
        (codes::E003, Severity::Error),
        (codes::I202, Severity::Info),
        (codes::R001, Severity::Error),
        (codes::R003, Severity::Warning),
    ] {
        let diagnostic = Diagnostic::new(code, "m");
        assert_eq!(diagnostic.code, code.id());
        assert_eq!(diagnostic.severity, severity, "{code}");
        assert_eq!(Severity::of(code), severity, "{code}");
        assert_eq!(diagnostic.message, "m");
        assert_eq!(
            (diagnostic.span, diagnostic.suggestion, diagnostic.data),
            (None, None, None)
        );
    }
}

/// The severity of a diagnostic built from a code is the level the catalog
/// gives that code, read back from the catalog and not from the constant.
/// (A struct literal that chose another severity no longer compiles: see the
/// `compile_fail` example on [`Diagnostic`].)
#[specforge_test(requirement = "INVARIANT-017")]
fn diagnostic_severity_comes_from_the_code() {
    use specforge_diagnostics::Level;
    for code in [
        codes::W112,
        codes::W150,
        codes::E003,
        codes::E069,
        codes::I202,
        codes::R001,
        codes::R_RES_005,
    ] {
        let entry = specforge_diagnostics::lookup(code.id()).expect("a constant is catalogued");
        let catalogued = match entry.level {
            Level::Error => Severity::Error,
            Level::Warning => Severity::Warning,
            Level::Info => Severity::Info,
            Level::SetByPass => unreachable!("{code} is a Code, not a GradedCode"),
        };
        assert_eq!(Diagnostic::new(code, "m").severity, catalogued, "{code}");
    }
}

#[test]
fn graded_takes_the_pass_severity() {
    for severity in [Severity::Error, Severity::Warning, Severity::Info] {
        let finding = Diagnostic::graded(codes::A010, severity, "m");
        assert_eq!(finding.code, "A010");
        assert_eq!(finding.severity, severity);
    }
}

#[test]
fn untyped_keeps_the_code_and_severity_it_is_given() {
    let diagnostic = Diagnostic::untyped("W950", Severity::Warning, "from an extension");
    assert_eq!(
        diagnostic,
        Diagnostic::untyped("W950", Severity::Warning, "from an extension"),
        "the same diagnostic the level constructors build"
    );
}

#[test]
fn is_compares_the_code() {
    let diagnostic = Diagnostic::new(codes::E003, "unresolved reference 'x'");
    assert!(diagnostic.is(codes::E003));
    assert!(!diagnostic.is(codes::E001));
    assert!(Diagnostic::untyped("E001", Severity::Info, "m").is(codes::E001));
}

fn at(line: usize) -> SourceSpan {
    SourceSpan {
        file: Sym::new("a.spec"),
        start_line: line,
        start_col: 1,
        end_line: line,
        end_col: 2,
    }
}

#[specforge_test(requirement = "FEATURE-006")]
#[specforge_test(requirement = "FEATURE-017")]
fn placed_at_subject_takes_the_first_known_subjects_span() {
    let known = |id: &str| match id {
        "b" => Some(at(2)),
        "c" => Some(at(3)),
        _ => None,
    };
    let path = ["ghost", "b", "c", "ghost"].map(String::from).to_vec();
    let cycle =
        Diagnostic::new(codes::W061, "m").with_data(DiagnosticData::ReferenceCycle { path });
    assert_eq!(cycle.placed_at_subject(known).span, Some(at(2)));

    let failure = |entity: &str| CustomRuleFailure {
        entity: entity.into(),
        error: "e".into(),
    };
    let failures =
        Diagnostic::new(codes::W148, "m").with_data(DiagnosticData::CustomRuleFailures {
            rule: "r".into(),
            function: "f".into(),
            failures: vec![failure("ghost"), failure("c")],
        });
    assert_eq!(failures.placed_at_subject(known).span, Some(at(3)));

    let spanned = Diagnostic::new(codes::W061, "m")
        .with_span(at(9))
        .with_data(DiagnosticData::Subject { entity: "b".into() });
    assert_eq!(spanned.placed_at_subject(known).span, Some(at(9)));

    let shadowed = Diagnostic::new(codes::E013, "m").with_data(DiagnosticData::ShadowedKeyword {
        keyword: "b".into(),
    });
    assert_eq!(shadowed.placed_at_subject(known).span, None);
    assert_eq!(
        Diagnostic::new(codes::W061, "m")
            .placed_at_subject(known)
            .span,
        None
    );
}

#[specforge_test(requirement = "INVARIANT-017")]
fn a_machine_code_builds_a_machine_diagnostic() {
    let machine = Diagnostic::new(codes::I206, "2 value checks not run (links 2)");
    assert!(machine.machine, "I206 is catalogued machine");
    assert_eq!(serde_json::to_value(&machine).unwrap()["machine"], true);
    let project = Diagnostic::new(codes::W112, "m");
    assert!(!project.machine);
    assert!(
        serde_json::to_value(&project)
            .unwrap()
            .get("machine")
            .is_none()
    );
    let extension = Diagnostic::from_extension("@acme/links", "W900", Severity::Warning, "m")
        .decided_by_machine(true);
    assert!(extension.machine, "an extension code's descriptor marks it");
}

/// A diagnostic's text is terminal-safe from the moment it is set, by every way it is set: a constructor, the help's
/// builder, an extension's report, and a diagnostic read back from JSON. ESC, every other C0 control but a line feed
/// and a tab, C1 and the bidirectional controls are written as their escapes; a line break the text lays out stays.
/// So JSON, an editor and a terminal all carry the same harmless text.
#[specforge_test(requirement = "INVARIANT-017")]
fn a_diagnostic_s_text_is_terminal_safe_when_it_is_set() {
    let written = "a\u{1b}[31m\u{202e}b\u{9b}c\u{7}\nnext\tline";
    let shown = concat!(r"a\u{1b}[31m\u{202e}b\u{9b}c\u{7}", "\nnext\tline");
    let unsafe_char = |c: char| (c.is_control() && c != '\n' && c != '\t') || c == '\u{202e}';
    let built = [
        Diagnostic::new(codes::W112, written).with_suggestion(written),
        Diagnostic::untyped("W112", Severity::Warning, written).with_suggestion(written),
        Diagnostic::from_extension("@acme/x", "W900", Severity::Warning, written)
            .with_suggestion(written),
    ];
    let json = serde_json::json!({
        "code": "W112", "severity": "Warning", "message": written, "span": null, "suggestion": written,
    });
    let read: Diagnostic = serde_json::from_value(json).unwrap();
    for diagnostic in built.into_iter().chain([read]) {
        for text in [Some(&*diagnostic.message), diagnostic.suggestion.as_deref()]
            .into_iter()
            .flatten()
        {
            assert!(!text.contains(unsafe_char), "{text:?}");
            assert_eq!(text, shown);
        }
        let back = serde_json::to_value(&diagnostic).unwrap();
        assert_eq!(back["message"], shown);
        assert_eq!(back["suggestion"], shown);
    }
}

/// A diagnostic's text is masked, then escaped, whoever wrote it (D-25, escaping always masks): what a `.spec` file
/// wrote (a decision's `origin`, say) is quoted whole when it only resembles a credential, and with each credential
/// `‹masked›` when it holds one, however the diagnostic is set.
#[specforge_test(requirement = "INVARIANT-017")]
fn a_diagnostic_s_text_masks_a_credential_whoever_wrote_it() {
    for (written, shown) in [
        (
            "the origin \"docker.io/library/nginx:1.25@sha256:abc\" names no file",
            "the origin \"docker.io/library/nginx:1.25@sha256:abc\" names no file",
        ),
        (
            "'cov:js:@acme/core/src/index.ts::add' names no item, nor 'npm:lodash@4.17.21'",
            "'cov:js:@acme/core/src/index.ts::add' names no item, nor 'npm:lodash@4.17.21'",
        ),
        (
            "'ghp_LEAKTOKEN0123456789abcdefghijklmnopq' and 'https://u:LEAKPW1@LEAKPW2@h.example/x' were given",
            "'‹masked›' and 'https://‹masked›@h.example/x' were given",
        ),
        (
            "a\nsk-21f575e1710302d99b29fac9c2b7d266\u{1b}",
            "a\n‹masked›\\u{1b}",
        ),
    ] {
        let json = serde_json::json!({
            "code": "E061", "severity": "Error", "message": written, "span": null, "suggestion": written,
        });
        let read: Diagnostic = serde_json::from_value(json).unwrap();
        for diagnostic in [
            Diagnostic::new(codes::E061, written).with_suggestion(written),
            Diagnostic::from_extension("@acme/x", "E900", Severity::Error, written)
                .with_suggestion(written),
            read,
        ] {
            assert_eq!(&*diagnostic.message, shown);
            assert_eq!(diagnostic.suggestion.as_deref(), Some(shown));
        }
    }
}

/// A diagnostic built from values of `specforge.json` quotes them through the door
/// ([`specforge_common::remedy::printable`]): its message and help write each credential shape
/// `‹masked›` and keep the rest, a value that only resembles one included, a key right after a line feed too.
#[specforge_test(requirement = "INVARIANT-017")]
fn a_diagnostic_about_specforge_json_writes_a_credential_masked() {
    use specforge_common::remedy::printable;
    let written = "'ghp_LEAKTOKEN0123456789abcdefghijklmnopq' is not a setting of '@gsd/core', \
                   nor 'https://u:LEAKPW1@LEAKPW2@h.example/x', nor 'npm:lodash@4.17.21', nor 'z\nsk-21f575e1710302d99b29fac9c2b7d266'";
    let shown = r"'‹masked›' is not a setting of '@gsd/core', nor 'https://‹masked›@h.example/x', nor 'npm:lodash@4.17.21', nor 'z\n‹masked›'";
    let diagnostic =
        Diagnostic::new(codes::E086, printable(written)).with_suggestion(printable(written));
    assert_eq!(&*diagnostic.message, shown);
    assert_eq!(diagnostic.suggestion.as_deref(), Some(shown));
}

/// A diagnostic's payload is typed where it is made (D-29(3)): a model reads W148's rule, function and entities exact
/// (a later call names them) and the error each failure quotes masked (a guest's text, which may quote the value it
/// failed on); E003's ids, field and did-you-mean exact. A program reads all of it as written.
#[specforge_test(requirement = "FEATURE-050")]
fn a_model_reads_a_diagnostic_s_ids_exact_and_a_rule_s_error_masked() {
    use specforge_common::DiagnosticList;
    use specforge_common::remedy::for_model;
    const KEY: &str = "ghp_u8jzPde0IgxLd6GncfBAepfJBd0Kh8oQ3wEz";
    const ID: &str = "ghp_IDENT4vUCsMehGAkWvj7FAc9QeWJKY40uvSw";
    let failed = Diagnostic::new(codes::W148, "m").with_data(DiagnosticData::CustomRuleFailures {
        rule: format!("rule_{ID}"),
        function: "check".into(),
        failures: vec![CustomRuleFailure {
            entity: ID.into(),
            error: format!("cannot read {KEY}"),
        }],
    });
    let unresolved =
        Diagnostic::new(codes::E003, "m").with_data(DiagnosticData::UnresolvedReference {
            target: format!("{ID}x"),
            entity: ID.into(),
            field: "types".into(),
            did_you_mean: Some(ID.into()),
            candidates: vec![ID.into()],
        });
    let list = DiagnosticList::from(vec![failed.clone(), unresolved]);
    let model = for_model(&list).unwrap();
    let data = &model[0]["data"];
    assert_eq!(data["rule"], format!("rule_{ID}"), "{model}");
    assert_eq!(data["failures"][0]["entity"], ID, "{model}");
    assert_eq!(
        data["failures"][0]["error"], "cannot read ‹masked›",
        "{model}"
    );
    let data = &model[1]["data"];
    for member in ["entity", "did_you_mean"] {
        assert_eq!(data[member], ID, "{model}");
    }
    assert_eq!(data["target"], format!("{ID}x"), "{model}");
    assert_eq!(data["candidates"][0], ID, "{model}");
    // The same diagnostic as a model reads it on its own, and as a program reads it.
    assert_eq!(
        for_model(&failed).unwrap()["data"]["failures"][0]["error"],
        "cannot read ‹masked›"
    );
    let program = serde_json::to_value(&list).unwrap();
    assert_eq!(
        program[0]["data"]["failures"][0]["error"],
        format!("cannot read {KEY}")
    );
}
