//! The gsd shard runs in four parts, each on a runner of its own (ADR 0396): `native`, then `cli` in nextest's three
//! count partitions. Each part uploads its report under its own artifact, which `dogfood` reads as the gsd set, and
//! the job hands the part and the partition to the check. The cli thirds build the same tree, so they share one cache
//! key, which the first saves and the others only restore (ADR 0375 D1).

use super::*;

#[test]
fn the_gsd_shard_runs_in_four_parts() {
    let workflow = read(CI);
    let jobs = jobs(&workflow);
    let ci = jobs.iter().find(|job| job.id == "ci").expect("a ci job");
    let parts: Vec<[Option<String>; 6]> = ci
        .matrix_entries()
        .iter()
        .filter(|entry| entry_value(entry, "shard").as_deref() == Some("gsd"))
        .map(|entry| {
            [
                "part",
                "partition",
                "checks",
                "cache",
                "cache-restore-only",
                "report",
            ]
            .map(|key| entry_value(entry, key).map(|value| value.to_string()))
        })
        .collect();
    let part =
        |part: &str, partition: Option<&str>, cache: &str, restore_only: bool, report: &str| {
            [
                Some(part),
                partition,
                Some("gsd"),
                Some(cache),
                restore_only.then_some("true"),
                Some(report),
            ]
            .map(|value| value.map(str::to_string))
        };
    // The artifacts dogfood requires, each part's once any is there.
    let [native, cli_1, cli_2, cli_3] = crate::dogfood::GSD_PARTS;
    assert_eq!(
        parts,
        [
            part("native", None, "gsd-native", false, native),
            part("cli", Some("1/3"), "gsd-cli", false, cli_1),
            part("cli", Some("2/3"), "gsd-cli", true, cli_2),
            part("cli", Some("3/3"), "gsd-cli", true, cli_3),
        ]
    );
    for (name, value) in [
        ("GATE_GSD_PART", "${{ matrix.part }}"),
        ("GATE_TEST_PARTITION", "${{ matrix.partition }}"),
    ] {
        assert_eq!(ci.env(name).as_deref(), Some(value), "the ci job's {name}");
    }
}

/// A save-if of `${{ github.ref == 'refs/heads/main' && !matrix.<flag> }}` saves each entry's key on main but an
/// entry whose `<flag>` is `true`, which only restores: one key shared by two entries has one saver. Without the flag
/// the two entries are two savers of the key, a finding; a flag on a literal key is one the gate cannot read.
#[test]
fn a_matrix_entry_flagged_restore_only_restores_the_key_another_saves() {
    let save_if = "save-if: ${{ github.ref == 'refs/heads/main' && !matrix.restore }}";
    let strategy = |flag: &str| {
        format!(
            "      matrix:\n        include:\n          - os: a\n            cache: one\n          - os: b\n            cache: one\n{flag}"
        )
    };
    let flagged = strategy("            restore: true\n");
    let shared = [PREFIXED, "shared-key: ${{ matrix.cache }}", save_if];
    let workflow = cached(PREFIX_ENV, &[("x", flagged.as_str(), &shared)]);
    assert_eq!(key_findings("w.yml", &workflow), Vec::<String>::new());
    let (keys, _) = cache_keys("w.yml", &workflow);
    let read: Vec<(&str, bool)> = keys
        .iter()
        .map(|key| (key.key.as_str(), key.saves))
        .collect();
    assert_eq!(read, [("one", true), ("one", false)]);

    let unflagged = strategy("");
    let workflow = cached(PREFIX_ENV, &[("x", unflagged.as_str(), &shared)]);
    let findings = key_findings("w.yml", &workflow);
    assert!(
        findings.len() == 1 && findings[0].contains("the cache key `one` is saved by"),
        "{findings:?}"
    );

    let literal = [PREFIXED, "shared-key: one", save_if];
    let workflow = cached(PREFIX_ENV, &[("x", flagged.as_str(), &literal)]);
    let findings = key_findings("w.yml", &workflow);
    assert!(
        findings.len() == 1 && findings[0].contains("`matrix.restore`"),
        "{findings:?}"
    );
}
