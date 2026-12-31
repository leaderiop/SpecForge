//! Ported from gsd-core v1.24.0 tests/gsd-secret-read-guard-regex-escape.test.cjs, tests/gsd-secret-read-guard-search-operands.test.cjs and tests/secret-read-exemptions.test.cjs, MIT, Copyright (c) 2026 Open GSD; see gsd/core/LICENSE-GSD
//!
//! The three secret-read suites v1.24.0 adds. The regex-escape (#5883) and search-operands (#5884) suites are replayed
//! from their recordings (`parity/upstream/v1.24.0/hook-cases/`, recorded by `gsd/parity/record-hook-cases.cjs`) and
//! judged as the main suite's calls are; the exemptions suite (#4432) tests a library that is inert here (ACCEPTANCE.md,
//! `[secret-read-exempt-inert]`), so it has no recording and every case is skipped under that tag.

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

/// The reason every exemption case is skipped: the library it tests decides nothing here.
const EXEMPT: &str =
    "diverges: [secret-read-exempt-inert] the exemption library is inert: no file is exempted";

#[test]
fn secret_read_guard_matches_the_regex_escape_cases() {
    replayed(REGEX_ESCAPE, REGEX_ESCAPE_RECORDING);
}

#[test]
fn secret_read_guard_matches_the_search_operand_cases() {
    replayed(SEARCH_OPERANDS, SEARCH_OPERANDS_RECORDING);
}

#[test]
fn the_exemption_cases_are_accounted() {
    accounting::account(
        EXEMPTIONS,
        &[],
        &[
            ("normalizeExemptEntry (#4432 rows 26 27 28 29 41)", EXEMPT),
            ("readExemptEntries (#4432 rows 29 30 31 37)", EXEMPT),
            (
                "createExemptionChecker (#4432 rows 20 22 23 24 25 36 43)",
                EXEMPT,
            ),
            (
                "default probes against a real git repo (#4432 rows 17 18 19 21)",
                EXEMPT,
            ),
            (
                "exemption tokens are read through no symlink and no dot-dot (#4432)",
                EXEMPT,
            ),
            (
                "hook-lib normalizer and config-set normalizer agree (#4432 rows 26 27 28 42)",
                EXEMPT,
            ),
        ],
    );
}
