use super::*;

#[test]
fn a_builtin_that_does_not_load_refuses_the_plan_e028() {
    let installed = nowhere(Vec::new());
    // The runtime serves `APP`, not the builtin `@code/core`.
    let runtime = runtime();
    let entries = ["@code/core".to_string()];
    let mut plan = LockPlan::adding(
        &installed,
        opened(&entries),
        &runtime,
        fetching(no_registry()),
        crate::testing::caller(),
        Purpose::Commit,
    );
    stage(&mut plan, local(&runtime, APP, "app.wasm"));

    let err = refused(plan);

    assert_eq!(err.code, "E028", "{err:?}");
    assert!(
        err.message
            .starts_with("the builtin '@code/core' does not load"),
        "{err:?}"
    );
}

#[test]
fn close_enables_required_builtins_dependencies_first() {
    const APP_NEEDS_GSD: &[u8] = b"\0asm in-process @acme/app 1.0.0 needs gsd";
    // gsd requires checks and has code-core as an optional peer.
    let runtime = with_gsd_core(runtime().binary(
        APP_NEEDS_GSD,
        declaring("@acme/app", "1.0.0", &[("@gsd/core", "^1.0", false)]),
    ));
    let installed = nowhere(Vec::new());

    let mut plan = LockPlan::adding(
        &installed,
        opened::<&str>(&[]),
        &runtime,
        fetching(no_registry()),
        crate::testing::caller(),
        Purpose::Commit,
    );
    stage(&mut plan, local(&runtime, APP_NEEDS_GSD, "app.wasm"));
    plan.close().unwrap();

    let appended: Vec<(&str, Option<&str>)> = plan
        .appended
        .iter()
        .map(|a| (a.name.as_str(), a.required_by.as_deref()))
        .collect();
    assert_eq!(
        appended,
        [
            ("@specforge/checks", Some("@acme/app")),
            ("@gsd/core", Some("@acme/app")),
            ("@acme/app", None),
        ],
        "the optional code-core is not enabled"
    );
    plan.close().unwrap();
    assert_eq!(plan.appended.len(), 3, "idempotent");

    // Asked in the wrong order, a builtin still comes after the builtin it requires.
    let mut plan = LockPlan::adding(
        &installed,
        opened::<&str>(&[]),
        &runtime,
        fetching(no_registry()),
        crate::testing::caller(),
        Purpose::Commit,
    );
    plan.enable(Ask(0), "@gsd/core");
    plan.enable(Ask(0), "@specforge/checks");
    plan.close().unwrap();
    let names: Vec<&str> = plan.appended.iter().map(|a| a.name.as_str()).collect();
    assert_eq!(names, ["@specforge/checks", "@gsd/core"]);
}

#[test]
fn update_judges_without_enabling() {
    let installed = nowhere(vec![entry("@acme/app", "1.0.0", "registry", &[])]);
    let runtime = runtime();
    let mut plan = plan(&installed, &runtime, Verb::Update);
    stage(&mut plan, local(&runtime, APP_NEEDS_BASE_2, "app.wasm"));

    let err = refused(plan);

    assert_eq!(err.code, "E027", "{err:?}");
    assert_eq!(
        err.message,
        "extension '@acme/app' requires peer dependency '@acme/base' ^2.0 which is not installed"
    );
}
