//! Each recorded commit's `descends_from`: the recorded commits of its plan it reaches through every parent, merges
//! included (#5275), and the memoised walk that finds them.

use super::*;

#[test]
fn a_commit_descends_from_the_recorded_commits_of_its_plan_through_merges() {
    // b ─ o ─ r ──────╮                   (r: RED on a side branch, o: another plan's commit)
    //  ╲              m ─ g ─ e           (m merges the side branch; g: GREEN, made with an earlier clock)
    //   ╰──────────────╯
    //  ╲ s                                 (s: a RED on a sibling branch nothing merged)
    let log = vec![
        line('e', &['d'], 60, "feat(01-01): implement another"),
        line('a', &['b'], 50, "test(01-01): add failing test for another"),
        line('d', &['c'], 20, "feat(01-01): implement store module"),
        line('c', &['b', 'f'], 40, "Merge branch 'side'"),
        line(
            'f',
            &['9'],
            30,
            "test(01-01): add failing test for store module",
        ),
        line('9', &['b'], 25, "feat(01-02): other work"),
        line('b', &[], 10, "docs(01-01): plan"),
    ];
    let mut graph = plan_graph().expect("a graph");
    graph.nodes.push(node("v1.0/01/01-02", "plan", "Other"));
    let input = CollectInput {
        graph: Some(graph),
        ..Default::default()
    };
    let made = created(&collected_over(log, input));
    let by = |c: char| {
        made.iter()
            .find(|(id, _)| *id == name(c))
            .unwrap_or_else(|| panic!("{c} recorded: {made:?}"))
            .1["descends_from"]
            .clone()
    };
    assert!(
        made.iter().all(|(id, _)| *id != name('c')),
        "a merge is not recorded"
    );
    // GREEN reaches the side branch's RED through the merge, whatever the clock says; another plan's commit is never
    // listed, though it is an ancestor.
    assert_eq!(by('d'), serde_json::json!([name('b'), name('f')]));
    assert_eq!(
        by('e'),
        serde_json::json!([name('b'), name('f'), name('d')])
    );
    // The sibling branch's RED is no one's ancestor; a root commit has none, and says so.
    assert_eq!(by('a'), serde_json::json!([name('b')]));
    assert_eq!(by('b'), serde_json::json!([]));
    assert_eq!(by('9'), serde_json::json!([]));
}

#[test]
fn a_commit_already_recorded_is_an_ancestor_but_is_not_written_again() {
    let log = vec![
        line('d', &['b'], 20, "feat(01-01): implement store module"),
        line(
            'b',
            &[],
            10,
            "test(01-01): add failing test for store module",
        ),
    ];
    let mut graph = plan_graph().expect("a graph");
    graph.nodes.push(node(&name('b'), "commit", "test"));
    let input = CollectInput {
        graph: Some(graph),
        ..Default::default()
    };
    let made = created(&collected_over(log, input));
    assert_eq!(made.len(), 1, "{made:?}");
    assert_eq!(made[0].1["descends_from"], serde_json::json!([name('b')]));
}

/// A 40-hex hash for commit `i` of a synthetic log.
fn hash_of(i: usize) -> String {
    format!("{:012x}{:028x}", i + 1, 0)
}

/// A synthetic log, newest first, of `parents.len()` commits: commit `i` has the parents `parents[i]` and the scope
/// `scopes[i]` (`None`: no plan).
fn synthetic(parents: &[Vec<usize>], scopes: &[Option<String>]) -> Vec<GitLogCommit> {
    (0..parents.len())
        .rev()
        .map(|i| {
            let ps: Vec<String> = parents[i].iter().map(|&p| hash_of(p)).collect();
            let subject = scopes[i].as_ref().map_or(format!("chore: step {i}"), |s| {
                format!("feat({s}): step {i}")
            });
            logged(&hash_of(i), &ps, 1000 + i as i64, &subject, &[])
        })
        .collect()
}

/// Every recorded commit's `descends_from`, by 12-hex name.
fn ancestry_of(log: Vec<GitLogCommit>, graph: GraphWire) -> BTreeMap<String, Value> {
    let input = CollectInput {
        graph: Some(graph),
        ..Default::default()
    };
    created(&collected_over(log, input))
        .into_iter()
        .map(|(id, fields)| (id, fields["descends_from"].clone()))
        .collect()
}

#[test]
fn the_memoised_ancestry_equals_a_full_walk_through_merges() {
    // A branching history with merges, three plans and unplanned commits, from a fixed seed.
    let mut seed: u64 = 0x5eed;
    let mut next = |n: usize| {
        seed = seed
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        usize::try_from(seed >> 33).expect("31 bits") % n
    };
    let count = 300;
    let (mut parents, mut scopes) = (vec![Vec::new()], vec![Some("01-01".to_string())]);
    for i in 1..count {
        let mut ps = vec![i - 1 - next(i.min(6))];
        if next(5) == 0 {
            let other = next(i);
            if other != ps[0] {
                ps.push(other);
            }
        }
        parents.push(ps);
        scopes.push(match next(4) {
            0 => None,
            k => Some(format!("01-0{k}")),
        });
    }
    let mut graph = plan_graph().expect("a graph");
    graph.nodes.push(node("v1.0/01/01-02", "plan", "Two"));
    graph.nodes.push(node("v1.0/01/01-03", "plan", "Three"));
    let got = ancestry_of(synthetic(&parents, &scopes), graph);
    // The naive answer: every ancestor of `i`, through every parent, with the same scope, oldest first; merges are not
    // recorded.
    let recorded = |i: usize| scopes[i].is_some() && parents[i].len() < 2;
    let mut want = BTreeMap::new();
    for i in (0..count).filter(|&i| recorded(i)) {
        let mut seen = BTreeSet::new();
        let mut stack = parents[i].clone();
        while let Some(at) = stack.pop() {
            if seen.insert(at) {
                stack.extend(&parents[at]);
            }
        }
        let names: Vec<String> = seen
            .into_iter()
            .filter(|&a| recorded(a) && scopes[a] == scopes[i])
            .map(|a| hash_of(a)[..12].to_string())
            .collect();
        want.insert(hash_of(i)[..12].to_string(), json!(names));
    }
    assert!(
        want.values()
            .any(|v| v.as_array().is_some_and(|a| a.len() > 20))
    );
    assert_eq!(got, want);
}

#[test]
fn a_large_log_resolves_its_ancestry_quickly() {
    // 20 000 commits, every 10th of one of 100 plans, a merge every 50: the walk must stay near-linear to fit the
    // host's 30 s guest limit (a walk to the root per record is about 2 000 × 20 000 steps).
    let count = 20_000;
    let plan = |i: usize| format!("{:02}-{:02}", i / 10 % 100 / 10 + 1, i / 10 % 10 + 1);
    let parents: Vec<Vec<usize>> = (0..count)
        .map(|i| match i {
            0 => vec![],
            i if i % 50 == 0 && i > 7 => vec![i - 1, i - 7],
            i => vec![i - 1],
        })
        .collect();
    let scopes: Vec<Option<String>> = (0..count).map(|i| (i % 10 == 5).then(|| plan(i))).collect();
    let mut nodes: Vec<GraphNode> = (0..100)
        .map(|p| plan(p * 10))
        .map(|id| node(&format!("v1.0/{}/{id}", &id[..2]), "plan", &id))
        .collect();
    nodes.dedup_by(|a, b| a.id == b.id);
    let plans = nodes.len();
    WALKED.with(|n| n.set(0));
    let got = ancestry_of(
        synthetic(&parents, &scopes),
        GraphWire {
            nodes,
            edges: vec![],
        },
    );
    let walked = WALKED.with(std::cell::Cell::get);
    // Work, not time (a 5 s clock bound flaked under the full gate). A plan's first commit walks at most the whole log;
    // every other record stops near its plan's previous one, `gap` commits back on each of a merge's two sides. The
    // walk to the root per record steps on 20 000 000 commits; this one on 5 563 800 (the history is fixed).
    let (records, gap) = (count / 10, 10 * plans);
    let bound = records * 2 * gap + plans * count;
    assert!(
        walked <= bound,
        "walked {walked} commits (bound {bound}) of {count} for {plans} plans"
    );
    assert_eq!(got.len(), 2_000);
    assert_eq!(
        got[&hash_of(19_995)[..12]].as_array().map(Vec::len),
        Some(19)
    );
}
