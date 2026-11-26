//! Every refusal of `analyze`, field by field: the kind, the code, the
//! message, the suggestion, the entity and the subject each states, pinned
//! once before any refusal moves.

use super::*;

/// `kind code | message | suggestion | entity | subject`, `-` for none.
fn line(refusal: &Refusal<AnalyzeField>) -> String {
    let error = &refusal.error;
    let none = |text: Option<&str>| text.unwrap_or("-").to_string();
    format!(
        "{:?} {} | {} | {} | {} | {}",
        error.kind,
        error.code,
        error.message,
        none(error.suggestion.as_deref()),
        none(error.entity()),
        refusal
            .subject
            .map_or("-".to_string(), |field| format!("Some({field:?})")),
    )
}

fn named(path: std::path::PathBuf) -> ReportSource {
    ReportSource::Named {
        path,
        containment: crate::Containment::unbounded(),
    }
}

#[specforge_test(requirement = "INVARIANT-067")]
fn analyze_refusals_are_pinned_field_by_field() {
    let refused =
        |project: &Project, options: AnalyzeOptions| line(&project.run(&options).unwrap_err());
    let project = Project::new();
    let root = project.assembled.root().to_path_buf();
    let available = "all, coverage, contracts, @t/x:scan";
    let missing = root.join("absent.json");
    let missing_line = format!(
        "FileNotFound E045 | cannot read test results {}: No such file or directory (os error 2) | check the path: the named test report does not exist | - | Some(Report)",
        missing.display()
    );
    let unusable = root.join("unusable.json");
    std::fs::write(&unusable, "{not json").unwrap();
    let unusable_message = |path: &std::path::Path| {
        format!(
            "SchemaMismatch E045 | invalid test results {}: key must be a string at line 1 column 2 (expected the RES-15 specforge-report.json shape) | run `specforge collect` again to rewrite the report, or fix or remove the file | - | -",
            path.display()
        )
    };

    assert_eq!(
        refused(&project, pass("nope")),
        format!(
            "InvalidInput unknown_pass | Unknown analysis pass 'nope' (available: {available}) | - | - | Some(Pass)"
        )
    );
    assert_eq!(
        refused(&project, pass("@t/x:scna")),
        format!(
            "InvalidInput unknown_pass | Unknown analysis pass '@t/x:scna' (available: {available}) | did you mean '@t/x:scan'? | - | Some(Pass)"
        )
    );
    assert_eq!(
        refused(&project, pass("Contracts")),
        format!(
            "InvalidInput unknown_pass | Unknown analysis pass 'Contracts' (available: {available}) | did you mean 'contracts'? | - | Some(Pass)"
        )
    );
    let named_missing = AnalyzeOptions {
        report: named(missing.clone()),
        ..Default::default()
    };
    assert_eq!(refused(&project, named_missing), missing_line);
    let named_unusable = AnalyzeOptions {
        report: named(unusable.clone()),
        ..Default::default()
    };
    assert_eq!(
        refused(&project, named_unusable),
        unusable_message(&unusable)
    );
    let recorded = root.join("specforge-report.json");
    std::fs::write(&recorded, "{not json").unwrap();
    assert_eq!(
        refused(&project, AnalyzeOptions::default()),
        unusable_message(&recorded)
    );
    // The order: the pass, then the report.
    let pass_and_report = AnalyzeOptions {
        report: named(missing),
        ..pass("nope")
    };
    assert_eq!(
        refused(&project, pass_and_report),
        refused(&project, pass("nope"))
    );
}
