use super::*;

#[test]
fn an_unusable_report_is_refused_as_e045() {
    let project = Project::new();
    std::fs::write(
        project.assembled.root().join("specforge-report.json"),
        "{not json",
    )
    .unwrap();
    let refusal = project.run(&AnalyzeOptions::default()).unwrap_err();
    assert_eq!(refusal.error.code, "E045");
    assert_eq!(refusal.subject, None);

    let missing = AnalyzeOptions {
        report: ReportSource::Named {
            path: project.assembled.root().join("absent.json"),
            containment: crate::Containment::unbounded(),
        },
        ..Default::default()
    };
    let refusal = project.run(&missing).unwrap_err();
    assert_eq!(refusal.error.code, "E045");
    assert_eq!(refusal.subject, Some(AnalyzeField::Report));
}

#[test]
fn a_report_source_of_none_ignores_a_broken_recorded_report() {
    let project = Project::new();
    std::fs::write(
        project.assembled.root().join("specforge-report.json"),
        "{not json",
    )
    .unwrap();
    let options = AnalyzeOptions {
        report: ReportSource::None,
        ..Default::default()
    };
    assert!(project.run(&options).is_ok());
}

#[specforge_test(requirement = "FEATURE-025")]
#[specforge_test(requirement = "FEATURE-064")]
#[specforge_test(requirement = "FEATURE-130")]
fn a_sub_path_does_not_read_the_ancestors_report() {
    let project = Project::new();
    std::fs::write(
        project.assembled.root().join("specforge-report.json"),
        "{not json",
    )
    .unwrap();
    // A project of its own below: it reads its root and nothing above.
    let sub = project.assembled.root().join("sub");
    let nested = Assembled::assembling_at(&sub, |root| loaded_at(root, &project.runtime, &[EXT]));
    assert!(analyze(&nested.view(), &AnalyzeOptions::default()).is_ok());
    assert_eq!(
        project
            .run(&AnalyzeOptions::default())
            .unwrap_err()
            .error
            .code,
        "E045"
    );
}
