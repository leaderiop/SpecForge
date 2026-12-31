//! `specforge harness gc` (ADR 0287).

use crate::support::{Cli, TestProject};

/// A project loading `extensions`, with a ledger of stale lines.
fn ledgered(extensions: &str) -> TestProject {
    let digest = "0".repeat(64);
    TestProject::new()
        .without_config()
        .file("specforge.json", format!(r#"{{"extensions": {extensions}}}"#))
        .file("a.spec", "invariant a \"A\" {}\n")
        .file(
            "specforge-harness",
            format!("# specforge-harness 1\na result {digest}\na result {digest}\ngone result {digest}\n"),
        )
}

/// With no extension, nothing declares a harness field, a judged rule or a collected kind: nothing reads the ledger
/// and gc keeps every line. `@code/core` collects kinds, so its ledger is read and gc drops what it does not hold.
#[specforge_test_macros::test(requirement = "FEATURE-131")]
fn harness_gc_without_a_harness_field_keeps_every_line() {
    let (dir, read) = (ledgered("[]"), ledgered(r#"["@code/core"]"#));
    let messy = dir.read("specforge-harness");

    Cli::on(&dir).run(&["harness", "gc", "--dry-run"]).exits(0);
    Cli::on(&dir).run(&["harness", "gc"]).exits(0);
    Cli::on(&read).run(&["harness", "gc"]).exits(0);

    assert_eq!(dir.read("specforge-harness"), messy);
    assert_eq!(read.read("specforge-harness"), "# specforge-harness 1\n");
}
