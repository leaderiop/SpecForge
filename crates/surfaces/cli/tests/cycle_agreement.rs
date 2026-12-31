//! `check` names the same phases on a `depends_on` cycle twice: the core W061 path and the
//! `gsd/E102` rows that say a phase is on a dependency cycle (ADR 0196).

use std::collections::BTreeSet;

use crate::support::{Cli, TestProject};
use specforge_test_macros::test as specforge_test;

/// Four phases of one milestone: 01 -> 02, 04; 02 -> 03; 03 -> 01; 04 -> 02.
const TANGLE: &str = "milestone v1.0 \"Tangle\" {\n}\n\n\
phase 01 \"Alpha\" {\n  milestone v1.0\n  slug \"alpha\"\n  goal \"Alpha works\"\n  \
depends_on [02, 04]\n  success_criteria [\"Alpha starts\", \"Alpha stops\"]\n}\n\n\
phase 02 \"Beta\" {\n  milestone v1.0\n  slug \"beta\"\n  goal \"Beta works\"\n  \
depends_on [03]\n  success_criteria [\"Beta starts\", \"Beta stops\"]\n}\n\n\
phase 03 \"Gamma\" {\n  milestone v1.0\n  slug \"gamma\"\n  goal \"Gamma works\"\n  \
depends_on [01]\n  success_criteria [\"Gamma starts\", \"Gamma stops\"]\n}\n\n\
phase 04 \"Delta\" {\n  milestone v1.0\n  slug \"delta\"\n  goal \"Delta works\"\n  \
depends_on [02]\n  success_criteria [\"Delta starts\", \"Delta stops\"]\n}\n";

fn names<'a>(ids: impl IntoIterator<Item = &'a str>) -> BTreeSet<String> {
    ids.into_iter().map(String::from).collect()
}

#[specforge_test(requirement = "FEATURE-109")]
fn w061_and_gsd_e102_name_the_same_phases_on_a_cycle() {
    let dir = TestProject::new()
        .enabling(&["@specforge/checks", "@gsd/core"])
        .file("spec/m.spec", TANGLE);
    let cli = Cli::on(&dir);

    let check = cli.document(&["check"]).json;
    let diagnostics = check.as_array().unwrap();
    let of = |code: &'static str| diagnostics.iter().filter(move |d| d["code"] == code);
    // gsd/E102 also reports forward dependencies; only the cycle rows name the cycle.
    let e102 = names(
        of("gsd/E102")
            .filter(|d| {
                d["message"]
                    .as_str()
                    .unwrap()
                    .ends_with("is on a dependency cycle")
            })
            .map(|d| d["data"]["entity"].as_str().unwrap()),
    );
    let w061 = names(
        of("W061")
            .flat_map(|d| d["data"]["path"].as_array().unwrap())
            .map(|id| id.as_str().unwrap()),
    );

    let all = names(["v1.0/01", "v1.0/02", "v1.0/03", "v1.0/04"]);
    assert_eq!(e102, all, "gsd/E102");
    assert_eq!(w061, all, "W061");
}
