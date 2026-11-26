requirement FEATURE-02 "Test Annotation" {
  category "Feature"
  tier     v2
  text     """
    Rust developers need a way to link their tests to spec entity IDs
    without changing how tests run. The standard test harness has no
    plugin API, and writing both #[test] and a linkage attribute on every
    test is noise that invites the two to drift apart.

    A proc macro #[specforge_test(behavior = "id", verify = "...")] that
    registers the test itself and injects a Drop-based guard. The guard
    records pass/fail/skipped per entity without interfering with the test
    harness. Runner attributes such as #[tokio::test] and #[rstest] keep
    registering their tests; the macro defers to them.
    `specforge collect` (@specforge/cargo-test) runs the tests and reads
    the per-binary reports.
  """
}

requirement FEATURE-01 "Result Collection" {
  category "Feature"
  tier     v2
  text     """
    Test results must be captured and written to disk so that
    `specforge collect rust` can transform them into specforge-report.json.
    Multiple test binaries in a workspace each need their own report file.

    An atexit handler writes target/specforge/<binary-name>.json containing
    all collected TestRecordEntries. Convention-based mapping (module names,
    double-underscore naming) provides zero-config fallback for projects
    that don't use the proc macro.
  """
}

requirement INVARIANT-06 "Zero Compiler Dependency" {
  category "Invariant"
  tier     v1
  text     """
    The specforge-test and specforge-test-macros crates MUST have zero
    dependency on any SpecForge compiler crate (specforge-common,
    specforge-parser, specforge-graph, specforge-resolver, specforge-cli).
    The only coupling MUST be the binary report schema
    (schema/specforge-binary-report.schema.json): a data contract, not
    Rust types.
  """
}

requirement INVARIANT-03 "Drop Guard Correctness" {
  category "Invariant"
  tier     v1
  text     """
    The TestGuard MUST record exactly one result per test function
    invocation. It MUST record fail if std::thread::panicking() is true
    during Drop, and pass otherwise. It MUST NOT interfere with the
    test harness panic handling.
  """
}

requirement INVARIANT-01 "Atexit Write-Once Guarantee" {
  category "Invariant"
  tier     v1
  text     """
    The atexit handler MUST write the binary report file exactly once
    per process, even when multiple test threads complete concurrently.
    It MUST use std::sync::Once to guarantee single invocation.
  """
}

requirement INVARIANT-02 "Convention Separator Unambiguous" {
  category "Invariant"
  tier     v1
  text     """
    The double-underscore separator (__) in convention-based test names
    MUST unambiguously split entity_id from description_slug. Entity IDs
    MUST NOT contain double underscores. The slugification algorithm MUST
    be deterministic and produce the same output for the same input across
    all platforms.
  """
}

requirement INVARIANT-04 "Should Panic Expectation" {
  category "Invariant"
  tier     v1
  text     """
    A test annotated with both #[should_panic] and #[specforge_test] MUST
    record `pass` when it panics and `fail` when it doesn't: the guard reads
    the expectation from the attribute instead of treating every panic as a
    failure. An #[ignore]d test MUST stay ignored: libtest reports it as
    ignored and nothing is recorded, and when libtest is asked to run it
    (`--ignored`, `--include-ignored`) its body runs and its real result is
    recorded.
  """
}

requirement INVARIANT-05 "Single Registration" {
  category "Invariant"
  tier     v1
  text     """
    Every annotated test MUST be registered with the test harness exactly
    once, so each run records each result once. The macro registers the
    test unless another attribute does; a test that runs twice in one test
    binary (a leftover #[test] above the attribute) MUST fail with a
    message telling the user to remove the #[test].
  """
}

requirement ATTR-01 "Test Attribute" {
  category "Attribute"
  tier     v1
  text     """
    The #[specforge_test(...)] attribute MUST register the function it
    annotates as a test, so no separate #[test] is written, and MUST link
    the test to the requirement it names (ADR 0002).
  """
}

requirement GUARD-01 "Drop Guard Records the Outcome" {
  category "Guard"
  tier     v1
  text     """
    A drop guard MUST record each attributed test's outcome, passed or
    failed, together with the test's module path. An #[ignore]d test MUST
    be recorded only when libtest runs it.
  """
}

requirement REPORT-01 "Binary Report at Exit" {
  category "Report"
  tier     v1
  text     """
    At process exit the crate MUST write the binary report, one per test
    under nextest, into the cargo target directory, conforming to the
    published schema, and MUST write nothing else.
  """
}
