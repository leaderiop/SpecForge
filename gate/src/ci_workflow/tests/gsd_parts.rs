//! The gsd shard runs in three parts, each on a runner of its own (ADR 0396): `native`, then `cli` in nextest's two
//! count partitions. Each part saves its own cache key and uploads its report under its own artifact, which `dogfood`
//! reads as the gsd set, and the job hands the part and the partition to the check.

use super::*;

/// The value of `key` in a matrix entry (its first line, or a line at its keys' indent); `None` when it names none.
fn entry_value(entry: &[&str], key: &str) -> Option<String> {
    let at = indent(entry[0]) + 2;
    std::iter::once(entry_line(entry[0]))
        .chain(entry[1..].iter().filter(|line| indent(line) == at).copied())
        .find_map(|line| value_of(line, key))
        .map(|value| value.into_owned())
}

#[test]
fn the_gsd_shard_runs_in_three_parts() {
    let workflow = read(CI);
    let jobs = jobs(&workflow);
    let ci = jobs.iter().find(|job| job.id == "ci").expect("a ci job");
    let parts: Vec<[Option<String>; 5]> = ci
        .matrix_entries()
        .iter()
        .filter(|entry| entry_value(entry, "shard").as_deref() == Some("gsd"))
        .map(|entry| {
            ["part", "partition", "checks", "cache", "report"].map(|key| entry_value(entry, key))
        })
        .collect();
    let part = |part: &str, partition: Option<&str>, name: &str| {
        [
            Some(part),
            partition,
            Some("gsd"),
            Some(name),
            Some(&*format!("junit-{name}")),
        ]
        .map(|value| value.map(str::to_string))
    };
    assert_eq!(
        parts,
        [
            part("native", None, "gsd-native"),
            part("cli", Some("1/2"), "gsd-cli-1"),
            part("cli", Some("2/2"), "gsd-cli-2"),
        ]
    );
    for (name, value) in [
        ("GATE_GSD_PART", "${{ matrix.part }}"),
        ("GATE_TEST_PARTITION", "${{ matrix.partition }}"),
    ] {
        assert_eq!(ci.env(name).as_deref(), Some(value), "the ci job's {name}");
    }
}
