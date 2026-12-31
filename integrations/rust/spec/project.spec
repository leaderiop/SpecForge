requirement FEATURE-02 "Test Annotation" {
  category "Feature"
  tier     v2
  text     """
    Rust developers need a way to link their tests to the requirements
    they prove without changing how tests run. The standard test harness
    has no plugin API, and writing both #[test] and a linkage attribute on
    every test is noise that invites the two to drift apart.

    A proc macro #[specforge_test(requirement = "ID")] registers the test
    itself and injects a Drop-based guard that records the test's outcome
    without interfering with the test harness. Runner attributes such as
    #[tokio::test] and #[rstest] keep registering their tests; the macro
    defers to them. `specforge collect --runner rust-source` (@rust/source)
    reads the attributes, `--runner rust-test` (@rust/test) reads a nextest
    JUnit report, and a requirement its passing tests name reads proven.
  """
}

requirement FEATURE-01 "Result Collection" {
  category "Feature"
  tier     v2
  text     """
    Each test binary's recorded results must be written to disk, one
    report file per binary.

    An atexit handler writes target/specforge/<binary-name>.json containing
    all collected TestRecordEntries, in the shape of
    schema/specforge-binary-report.schema.json. A requirement's proof does
    not read these files: `specforge collect --runner rust-test` reads
    nextest's JUnit report.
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
    A test registered twice in one test binary (a leftover #[test] above
    the attribute, which the macro cannot see) MUST fail its second run
    with a message telling the user to remove the #[test], so no result is
    recorded twice.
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

requirement GUARD-01 "Recorded Entry Carries the Module Path" {
  category "Guard"
  tier     v1
  text     """
    Each entry the drop guard records MUST carry the module path of its
    test, so a collector reading libtest's output can tell an attributed
    test from a plain one.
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
