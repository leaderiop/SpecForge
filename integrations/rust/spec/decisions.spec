decision D-03 "Drop Guard Over catch_unwind" {
  settled true
  origin  project
  text    """
    Use Drop-based TestGuard that checks std::thread::panicking() during
    drop. This works with async tests (#[tokio::test]), parameterized
    tests (#[rstest]), and does not require AssertUnwindSafe wrappers.
    The guard does not interfere with panic propagation.
  """
}

decision D-04 "The Crate Records, Collect Scores" {
  settled true
  origin  project
  text    """
    The exit handler writes the binary report and nothing else (ADR 0068).
    Whether a requirement is proven is computed once, by @gsd/core's proof
    over the test facts `specforge collect --runner rust-test` records from
    a nextest JUnit report. No build script exports the graph.
  """
}

decision D-05 "Separate Workspace from Compiler" {
  settled true
  origin  project
  text    """
    Place in integrations/rust/ with its own Cargo.lock, separate CI,
    and separate release cycle. Same pattern as rustfmt in rust-lang/rust.
    The crate has zero dependency on compiler crates — only the JSON
    schema is shared.
  """
}

decision D-01 "atexit Over Custom Test Harness" {
  settled true
  origin  project
  text    """
    Use libc::atexit (POSIX) registered via std::sync::Once on first
    TestGuard creation. Each test binary writes its own report file.
    No nightly Rust required. No custom test framework needed.
  """
}

decision D-02 "Convention Mapping as Fallback" {
  settled true
  origin  project
  text    """
    Convention-based mapping is the fallback tier: module name matches
    entity ID, or double-underscore naming {entity_id}__{slug} in
    function names. The proc macro is primary; conventions are for edge
    cases and zero-dependency adoption. The host applies them to the tests
    a runner's collector reports unlinked; @rust/source and @rust/test
    link a test only through the requirement its attribute names, so under
    them the conventions link nothing.
  """
}
