//! Ported from gsd-core v1.24.0 tests/gsd-secret-read-guard-regex-escape.test.cjs, tests/gsd-secret-read-guard-search-operands.test.cjs and tests/secret-read-exemptions.test.cjs, MIT, Copyright (c) 2026 Open GSD; see gsd/core/LICENSE-GSD
//!
//! The three secret-read suites v1.24.0 adds. The regex-escape (#5883) and search-operands (#5884) suites are replayed
//! from their recordings (`parity/upstream/v1.24.0/hook-cases/`, recorded by `gsd/parity/record-hook-cases.cjs`) and
//! judged as the main suite's calls are; the exemptions suite (#4432) tests a library that is inert here (ACCEPTANCE.md,
//! `[secret-read-exempt-inert]`), so it has no recording and is accounted with no guard call. Each waits in
//! `PENDING_RESYNC` until its cases are ported or skipped with a reason.

use super::*;

const REGEX_ESCAPE: &str = include_str!(gsd_kit::snapshot!(
    "tests/gsd-secret-read-guard-regex-escape.test.cjs"
));
const REGEX_ESCAPE_RECORDING: &str = include_str!(gsd_kit::snapshot!(
    "hook-cases/gsd-secret-read-guard-regex-escape.json"
));
const SEARCH_OPERANDS: &str = include_str!(gsd_kit::snapshot!(
    "tests/gsd-secret-read-guard-search-operands.test.cjs"
));
const SEARCH_OPERANDS_RECORDING: &str = include_str!(gsd_kit::snapshot!(
    "hook-cases/gsd-secret-read-guard-search-operands.json"
));
const EXEMPTIONS: &str = include_str!(gsd_kit::snapshot!("tests/secret-read-exemptions.test.cjs"));

/// Replays `recording` with the main suite's judge and accounts every case of `suite`.
fn replayed(suite: &str, recording: &str) {
    let ported = corpus::replay(suite, recording, judge);
    accounting::account(suite, &ported, &[]);
}

/// Runs `check` for the suite at `path`, which must still fail while the path waits in `PENDING_RESYNC`.
fn gated(path: &str, check: impl FnOnce()) {
    if pending::is_pending(path) {
        pending::assert_still_pending(path, check);
        return;
    }
    check();
}

#[test]
fn secret_read_guard_matches_the_regex_escape_cases() {
    gated("tests/gsd-secret-read-guard-regex-escape.test.cjs", || {
        replayed(REGEX_ESCAPE, REGEX_ESCAPE_RECORDING);
    });
}

#[test]
fn secret_read_guard_matches_the_search_operand_cases() {
    gated(
        "tests/gsd-secret-read-guard-search-operands.test.cjs",
        || {
            replayed(SEARCH_OPERANDS, SEARCH_OPERANDS_RECORDING);
        },
    );
}

#[test]
fn the_exemption_cases_are_accounted() {
    gated("tests/secret-read-exemptions.test.cjs", || {
        accounting::account(EXEMPTIONS, &[], &[]);
    });
}
