//! The port-span section of a backlog written after the move: the first run's spans, each with where it stands in
//! `core/tests/port.lock` now. Pure functions; `upgrade.rs` feeds them the two tags' files and the lock.

use std::ops::Range;

use similar::{Algorithm, DiffOp, capture_diff_slices};

use super::diff::SPANS;
use super::port_map::Row;

/// One row of a backlog's `## Port spans the tag changes` table: a span of the first run, in the from-tag's lines.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Span {
    pub asset: String,
    pub up: usize,
    pub n: usize,
    pub kept: bool,
    pub group: String,
}

/// The rows (asset, `up+n`, kept or own, group, any cells after) of the table under `## Port spans the tag changes`
/// in `text`, in order.
pub fn first_spans(text: &str) -> Vec<Span> {
    let heading = SPANS.trim_start_matches("## ");
    let Some(table) = gsd_kit::markdown::tables(text)
        .into_iter()
        .find(|t| t.heading == heading && t.header.first().is_some_and(|h| h == "Asset"))
    else {
        return Vec::new();
    };
    table
        .rows
        .iter()
        .filter_map(|cells| {
            let (up, n) = cells.get(1)?.split_once('+')?;
            Some(Span {
                asset: cells.first()?.trim_matches('`').to_string(),
                up: up.parse().ok()?,
                n: n.parse().ok()?,
                kept: cells.get(2)? == "kept",
                group: cells.get(3)?.clone(),
            })
        })
        .collect()
}

/// The 0-based lines of the new file that the old lines `held` became, by a patience diff of `old` to `new`: the
/// equal lines inside `held`, each change that touches it and each insertion strictly inside it. Lines the new file
/// deleted map to the empty range at the point they left.
pub fn mapped(old: &[&str], new: &[&str], held: Range<usize>) -> Range<usize> {
    let touches = |at: usize, len: usize| at < held.end && held.start < at + len;
    let mut to: Vec<Range<usize>> = Vec::new();
    for op in capture_diff_slices(Algorithm::Patience, old, new) {
        match op {
            DiffOp::Equal {
                old_index,
                new_index,
                len,
            } => {
                let (start, end) = (held.start.max(old_index), held.end.min(old_index + len));
                if start < end {
                    to.push(new_index + start - old_index..new_index + end - old_index);
                }
            }
            DiffOp::Insert {
                old_index,
                new_index,
                new_len,
            } if held.start < old_index && old_index < held.end => {
                to.push(new_index..new_index + new_len);
            }
            DiffOp::Insert { .. } => {}
            DiffOp::Delete {
                old_index,
                old_len,
                new_index,
            } if touches(old_index, old_len) => to.push(new_index..new_index),
            DiffOp::Delete { .. } => {}
            DiffOp::Replace {
                old_index,
                old_len,
                new_index,
                new_len,
            } if touches(old_index, old_len) => to.push(new_index..new_index + new_len),
            DiffOp::Replace { .. } => {}
        }
    }
    let lines: Vec<&Range<usize>> = to.iter().filter(|r| !r.is_empty()).collect();
    match (
        lines.iter().map(|r| r.start).min(),
        lines.iter().map(|r| r.end).max(),
    ) {
        (Some(start), Some(end)) => start..end,
        _ => {
            let point = to.first().map_or(new.len(), |r| r.start);
            point..point
        }
    }
}

/// The rows of `lock` for the span's asset that hold the lines the span's from-tag lines (`old`) became in `new`.
/// A row holds its upstream lines, an insertion row (no lines) the line it precedes; lines `new` deleted are held by
/// the rows beside the point they left.
pub fn holding<'a>(lock: &'a [Row], span: &Span, old: &str, new: &str) -> Vec<&'a Row> {
    let (old, new): (Vec<&str>, Vec<&str>) = (old.lines().collect(), new.lines().collect());
    let start = span.up.saturating_sub(1);
    let to = mapped(&old, &new, start..start + span.n.max(1));
    let probe = if to.is_empty() {
        to.start.saturating_sub(1)..to.start + 1
    } else {
        to
    };
    lock.iter()
        .filter(|r| r.asset == span.asset)
        .filter(|r| {
            let held = r.up - 1..r.up - 1 + r.n.max(1);
            held.start < probe.end && probe.start < held.end
        })
        .collect()
}

/// Where a span stands at `tag`, read from the lock rows that hold its lines: `waits` while one is `resync`, `holds`
/// when every one is kept (upstream's text), else `ported` with kept text and each own row's group, once each.
pub fn standing(tag: &str, rows: &[&Row]) -> String {
    if rows.is_empty() {
        return "no row: the asset holds none of its lines".to_string();
    }
    if rows.iter().any(|r| r.group == "resync") {
        return "waits: `resync`".to_string();
    }
    if rows.iter().all(|r| r.kept) {
        return format!("holds: kept, upstream's text at {tag}");
    }
    let mut parts: Vec<String> = Vec::new();
    if rows.iter().any(|r| r.kept) {
        parts.push("kept".to_string());
    }
    for r in rows.iter().filter(|r| !r.kept) {
        let group = format!("`{}`", r.group);
        if !parts.contains(&group) {
            parts.push(group);
        }
    }
    format!("ported: {}", parts.join(", "))
}

/// The section, from its heading to the line before the next, for the first run's spans and where each stands now.
pub fn section(tag: &str, from: &str, spans: &[(Span, String)]) -> String {
    let count = |word: &str| {
        spans
            .iter()
            .filter(|(_, at)| at.starts_with(&format!("{word}:")))
            .count()
    };
    let said: Vec<String> = [
        (
            "holds",
            format!("is a kept span whose text is still upstream's at {tag}"),
        ),
        (
            "ported",
            "names what holds it now: kept text, and the group of each own row".to_string(),
        ),
        (
            "waits",
            "has a `resync` row, which waits for its re-port".to_string(),
        ),
        (
            "no row",
            "maps to lines its asset no longer holds".to_string(),
        ),
    ]
    .into_iter()
    .filter_map(|(word, what)| {
        let n = count(word);
        (n > 0).then(|| format!("\"{word}\" ({n}) {what}"))
    })
    .collect();
    let mut out = format!(
        "{SPANS}\n\nEach is re-ported, or re-blessed when its text still holds. These are the first run's spans, in \
         {from}'s line numbers (`upgrade.sh` keeps them once `tracks` names {tag}). The last column is read from \
         `core/tests/port.lock` at each run: the lock rows that hold the lines each span became at {tag}, through a \
         patience diff of the two tags' files. {}.\n\n| Asset | Upstream lines | Span | Group | At {tag} |\n\
         |---|---|---|---|---|\n",
        said.join("; ")
    );
    for (span, at) in spans {
        out.push_str(&format!(
            "| `{}` | {}+{} | {} | {} | {at} |\n",
            span.asset,
            span.up,
            span.n,
            if span.kept { "kept" } else { "own" },
            span.group
        ));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::super::port_map::{self, Row};
    use super::*;

    fn row(asset: &str, kept: bool, up: usize, n: usize, group: &str) -> Row {
        Row {
            asset: asset.into(),
            kept,
            up,
            n,
            m: n,
            sha_up: String::new(),
            sha_own: String::new(),
            group: group.into(),
        }
    }

    fn span(up: usize, n: usize) -> Span {
        Span {
            asset: "a.md".into(),
            up,
            n,
            kept: false,
            group: "g".into(),
        }
    }

    /// A span's from-tag lines map through the diff: lines inserted above shift it, a line replaced inside it stays in
    /// it, and lines the tag deletes map to the point they left.
    #[test]
    fn a_span_maps_to_the_lines_its_text_became() {
        let old = ["a", "b", "c", "d"];
        let new = ["x", "y", "a", "b", "C", "d"];
        assert_eq!(mapped(&old, &new, 1..3), 3..5);
        assert_eq!(mapped(&old, &new, 3..4), 5..6);
        assert_eq!(mapped(&old, &new, 0..1), 2..3);
        assert_eq!(mapped(&old, &["a", "d"], 1..3), 1..1);
    }

    /// The rows that hold a span are the asset's rows over the lines it became; another asset's rows never are, and a
    /// span whose lines the tag deleted is held by the rows beside the point they left.
    #[test]
    fn a_span_is_held_by_the_rows_over_the_lines_it_became() {
        let lock = [
            row("a.md", true, 1, 2, ""),
            row("a.md", false, 3, 1, "answer"),
            row("a.md", false, 4, 2, "prose"),
            row("b.md", false, 3, 3, "args"),
        ];
        let (old, new) = ("p\nq\nr\ns\n", "x\ny\np\nq\nr\ns\n");
        // old lines 1-2 are new lines 3-4: the `answer` and `prose` rows
        assert_eq!(holding(&lock, &span(1, 2), old, new), [&lock[1], &lock[2]]);
        // an insertion span (no lines) holds the line it precedes
        assert_eq!(holding(&lock, &span(3, 0), old, new), [&lock[2]]);
        // old lines 2-3 deleted: the point they left, between new lines 1 and 2
        assert_eq!(holding(&lock, &span(2, 2), old, "p\ns\n"), [&lock[0]]);
    }

    /// Where a span stands: kept rows hold upstream's text, own rows name their groups once each, a `resync` row waits,
    /// and no row is said as such.
    #[test]
    fn a_span_stands_where_its_lock_rows_say() {
        let k = row("a.md", true, 1, 2, "");
        let a = row("a.md", false, 3, 1, "answer");
        let p = row("a.md", false, 4, 2, "prose");
        let a2 = row("a.md", false, 6, 1, "answer");
        let r = row("a.md", false, 7, 1, "resync");
        assert_eq!(
            standing("v1.24.0", &[&k]),
            "holds: kept, upstream's text at v1.24.0"
        );
        assert_eq!(
            standing("v1.24.0", &[&k, &a, &p, &a2]),
            "ported: kept, `answer`, `prose`"
        );
        assert_eq!(standing("v1.24.0", &[&a]), "ported: `answer`");
        assert_eq!(standing("v1.24.0", &[&a, &r]), "waits: `resync`");
        assert_eq!(
            standing("v1.24.0", &[]),
            "no row: the asset holds none of its lines"
        );
    }

    /// The section names the first run's spans with the column the lock gives, and counts each standing.
    #[test]
    fn the_section_counts_each_standing() {
        let rows = [
            (span(1, 2), "ported: `answer`".to_string()),
            (
                Span {
                    kept: true,
                    group: String::new(),
                    ..span(7, 1)
                },
                "holds: kept, upstream's text at v1.24.0".to_string(),
            ),
        ];
        let text = section("v1.24.0", "v1.19.0", &rows);
        assert!(
            text.starts_with("## Port spans the tag changes\n\n"),
            "{text}"
        );
        assert!(text.ends_with("|\n"), "{text}");
        for line in [
            "in v1.19.0's line numbers",
            "\"holds\" (1) is a kept span whose text is still upstream's at v1.24.0",
            "\"ported\" (1) ",
            "| Asset | Upstream lines | Span | Group | At v1.24.0 |\n|---|---|---|---|---|\n",
            "| `a.md` | 1+2 | own | g | ported: `answer` |\n",
            "| `a.md` | 7+1 | kept |  | holds: kept, upstream's text at v1.24.0 |\n",
        ] {
            assert!(text.contains(line), "{line} in {text}");
        }
        assert!(
            !text.contains("\"waits\"") && !text.contains("\"no row\""),
            "{text}"
        );
        // the section reads back as the same spans
        assert_eq!(
            first_spans(&text),
            rows.iter().map(|(s, _)| s.clone()).collect::<Vec<_>>()
        );
    }

    /// On the real lock: a kept row and an own row of `plan-phase.md` that no other row overlaps, with one line added
    /// above them by the newer tag, stand as `holds` and as their own group.
    #[test]
    fn a_real_span_reads_its_row_in_the_lock() {
        let path = "gsd-core/workflows/plan-phase.md";
        let lock = port_map::lock_rows();
        let of: Vec<&Row> = lock.iter().filter(|r| r.asset == path).collect();
        let held = |r: &Row| r.up - 1..r.up - 1 + r.n.max(1);
        let alone = |r: &Row| {
            of.iter().all(|o| {
                std::ptr::eq(*o, r) || {
                    let (a, b) = (held(o), held(r));
                    a.end <= b.start || b.end <= a.start
                }
            })
        };
        let kept = *of
            .iter()
            .find(|r| r.kept && r.up > 1 && alone(r))
            .expect("a kept row");
        let own = *of
            .iter()
            .find(|r| !r.kept && r.n > 0 && r.up > 1 && alone(r))
            .expect("an own row");
        let (lines, offset) = port_map::upstream_body(path);
        assert_eq!(offset, 0);
        let new = lines.join("\n");
        let old = lines[1..].join("\n");
        for (r, want) in [
            (kept, "holds: kept, upstream's text at v9.9.9".to_string()),
            (own, format!("ported: `{}`", own.group)),
        ] {
            let span = Span {
                asset: path.into(),
                up: r.up - 1,
                n: r.n,
                kept: r.kept,
                group: r.group.clone(),
            };
            let rows = holding(&lock, &span, &old, &new);
            assert_eq!(rows, [r]);
            assert_eq!(standing("v9.9.9", &rows), want);
        }
    }
}
