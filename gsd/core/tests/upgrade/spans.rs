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

/// The tag whose line numbers the first run's spans in `text` are in, as [`section`] states it: `in <tag>'s line
/// numbers`.
pub fn first_from(text: &str) -> Option<String> {
    let at = text.find("'s line numbers")?;
    let tag = text[..at].rsplit(' ').next()?;
    (!tag.is_empty()).then(|| tag.to_string())
}

/// The 0-based lines of the new file that the old lines `held` became, by a patience diff of `old` to `new`, as
/// ranges in order: the equal lines inside `held`, each change that touches it, each insertion strictly inside it, and
/// a block the diff deletes from `held` and inserts elsewhere (a move: the inserted lines equal the deleted ones, not
/// all blank) where it now stands. None when the new file holds none of them: upstream deleted the span's text.
pub fn mapped(old: &[&str], new: &[&str], held: Range<usize>) -> Vec<Range<usize>> {
    let touches = |at: usize, len: usize| at < held.end && held.start < at + len;
    let ops = capture_diff_slices(Algorithm::Patience, old, new);
    let inserted: Vec<Range<usize>> = ops
        .iter()
        .filter_map(|op| match *op {
            DiffOp::Insert {
                new_index, new_len, ..
            }
            | DiffOp::Replace {
                new_index, new_len, ..
            } => Some(new_index..new_index + new_len),
            _ => None,
        })
        .collect();
    // where a deleted run of lines went, if the diff inserts the same lines elsewhere
    let moved = |lines: &[&str]| -> Option<Range<usize>> {
        if lines.iter().all(|l| l.trim().is_empty()) {
            return None;
        }
        inserted.iter().find_map(|r| {
            new[r.clone()]
                .windows(lines.len())
                .position(|w| w == lines)
                .map(|p| r.start + p..r.start + p + lines.len())
        })
    };
    let mut to: Vec<Range<usize>> = Vec::new();
    for op in ops.iter().copied() {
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
                old_index, old_len, ..
            } if touches(old_index, old_len) => {
                let (start, end) = (held.start.max(old_index), held.end.min(old_index + old_len));
                to.extend(moved(&old[start..end]));
            }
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
    to.retain(|r| !r.is_empty());
    to.sort_by_key(|r| (r.start, r.end));
    // touching ranges are one run of lines
    let mut runs: Vec<Range<usize>> = Vec::new();
    for r in to {
        match runs.last_mut() {
            Some(last) if r.start <= last.end => last.end = last.end.max(r.end),
            _ => runs.push(r),
        }
    }
    runs
}

/// What holds a span's text at the newer tag: the lock rows over the lines it became, or nothing because upstream
/// deleted it.
#[derive(Debug, PartialEq, Eq)]
pub enum Held<'a> {
    Deleted,
    Rows(Vec<&'a Row>),
}

/// What holds the span's from-tag lines (`old`) in `new`: the rows of `lock` for the span's asset over the lines they
/// became ([`mapped`]), a row holding its upstream lines and an insertion row (no lines) the line it precedes; or
/// [`Held::Deleted`] when `new` holds none of them.
pub fn holding<'a>(lock: &'a [Row], span: &Span, old: &str, new: &str) -> Held<'a> {
    let (old, new): (Vec<&str>, Vec<&str>) = (old.lines().collect(), new.lines().collect());
    let start = span.up.saturating_sub(1);
    let to = mapped(&old, &new, start..start + span.n.max(1));
    if to.is_empty() {
        return Held::Deleted;
    }
    Held::Rows(
        lock.iter()
            .filter(|r| r.asset == span.asset)
            .filter(|r| {
                let held = r.up - 1..r.up - 1 + r.n.max(1);
                to.iter().any(|t| held.start < t.end && t.start < held.end)
            })
            .collect(),
    )
}

/// Where a span stands at `tag`: `deleted` when upstream dropped its text; else read from the lock rows that hold its
/// lines, `waits` while one is `resync`, `holds` when every one is kept (upstream's text), else `ported` with kept
/// text and each own row's group, once each; `no row` when no row holds them.
pub fn standing(tag: &str, held: &Held<'_>) -> String {
    let rows = match held {
        Held::Deleted => return format!("deleted: upstream dropped it at {tag}"),
        Held::Rows(rows) => rows,
    };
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

/// Each first-run span with where it stands at `tag` ([`holding`], [`standing`]), reading each span's file at the
/// from-tag and at `tag` with `file(side, span)` (`from` or `to`). A from-tag file that is not there is an error naming
/// the tag and the path (a to-tag one reads as empty: the tag deleted the file); so is a span no lock row holds, as
/// nothing then says where its lines went, and one a `resync` row holds, which waits for its re-port.
pub fn standings(
    tag: &str,
    from: &str,
    lock: &[Row],
    first: Vec<Span>,
    file: impl Fn(&str, &Span) -> Option<String>,
) -> Vec<(Span, String)> {
    let out: Vec<(Span, String)> = first
        .into_iter()
        .map(|span| {
            let old = file("from", &span).unwrap_or_else(|| {
                panic!(
                    "{from}'s copy of {} is missing: upgrade.sh extracts each changed file of the first run",
                    span.asset
                )
            });
            let new = file("to", &span).unwrap_or_default();
            let at = standing(tag, &holding(lock, &span, &old, &new));
            (span, at)
        })
        .collect();
    let lost: Vec<String> = out
        .iter()
        .filter(|(_, at)| at.starts_with("no row:") || at.starts_with("waits:"))
        .map(|(span, _)| format!("{} {}+{}", span.asset, span.up, span.n))
        .collect();
    assert!(
        lost.is_empty(),
        "no lock row holds these spans' lines at {tag}, or a `resync` row still waits on them: {}",
        lost.join(", ")
    );
    out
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
        ("deleted", format!("is text upstream dropped at {tag}")),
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

    /// One run of lines, as [`mapped`] answers it.
    fn one(run: Range<usize>) -> Vec<Range<usize>> {
        std::iter::once(run).collect()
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
    /// it, a block moved elsewhere is followed to where it now stands, and lines the tag deletes map to none.
    #[test]
    fn a_span_maps_to_the_lines_its_text_became() {
        let old = ["a", "b", "c", "d"];
        let new = ["x", "y", "a", "b", "C", "d"];
        assert_eq!(mapped(&old, &new, 1..3), one(3..5));
        assert_eq!(mapped(&old, &new, 3..4), one(5..6));
        assert_eq!(mapped(&old, &new, 0..1), one(2..3));
        assert!(mapped(&old, &["a", "d"], 1..3).is_empty());
        // the file's last lines deleted, and kept
        assert!(mapped(&old, &["a", "b"], 2..4).is_empty());
        assert_eq!(mapped(&old, &["x", "a", "b", "c", "d"], 3..4), one(4..5));
        // a block moved: `d e` now stands after `a`, and `b` (of `b c`) at the end
        let old = ["a", "b", "c", "d", "e", "f"];
        assert_eq!(
            mapped(&old, &["a", "d", "e", "b", "c", "f"], 3..5),
            one(1..3)
        );
        let new = ["a", "c", "d", "e", "f", "b"];
        assert_eq!(mapped(&old, &new, 1..3), [1..2, 5..6]);
    }

    /// The rows that hold a span are the asset's rows over the lines it became; another asset's rows never are, and a
    /// span whose lines the tag deleted is held by none: upstream dropped it.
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
        assert_eq!(
            holding(&lock, &span(1, 2), old, new),
            Held::Rows(vec![&lock[1], &lock[2]])
        );
        // an insertion span (no lines) holds the line it precedes
        assert_eq!(
            holding(&lock, &span(3, 0), old, new),
            Held::Rows(vec![&lock[2]])
        );
        // old lines 2-3 deleted: no row holds text upstream no longer has
        assert_eq!(holding(&lock, &span(2, 2), old, "p\ns\n"), Held::Deleted);
    }

    /// Deleted text stands as deleted, never as the kept rows beside the gap it left; a moved block stands where its
    /// lines went.
    #[test]
    fn deleted_and_moved_text_stand_where_upstream_put_them() {
        let lock = [
            row("a.md", true, 1, 1, ""),
            row("a.md", false, 2, 2, "prose"),
            row("a.md", true, 4, 3, ""),
        ];
        let at = |span: Span, old: &str, new: &str| {
            standing("v1.24.0", &holding(&lock, &span, old, new))
        };
        // `q r` deleted between kept `p` and kept `s`
        assert_eq!(
            at(span(2, 2), "p\nq\nr\ns\n", "p\ns\nt\nu\n"),
            "deleted: upstream dropped it at v1.24.0"
        );
        // `d e` moved up to lines 2-3, which the own row holds
        assert_eq!(
            at(span(4, 2), "a\nb\nc\nd\ne\nf\n", "a\nd\ne\nb\nc\nf\n"),
            "ported: `prose`"
        );
    }

    /// Where a span stands: kept rows hold upstream's text, own rows name their groups once each, a `resync` row waits,
    /// deleted text says so, and no row is said as such.
    #[test]
    fn a_span_stands_where_its_lock_rows_say() {
        let k = row("a.md", true, 1, 2, "");
        let a = row("a.md", false, 3, 1, "answer");
        let p = row("a.md", false, 4, 2, "prose");
        let a2 = row("a.md", false, 6, 1, "answer");
        let r = row("a.md", false, 7, 1, "resync");
        assert_eq!(
            standing("v1.24.0", &Held::Rows(vec![&k])),
            "holds: kept, upstream's text at v1.24.0"
        );
        assert_eq!(
            standing("v1.24.0", &Held::Rows(vec![&k, &a, &p, &a2])),
            "ported: kept, `answer`, `prose`"
        );
        assert_eq!(
            standing("v1.24.0", &Held::Rows(vec![&a])),
            "ported: `answer`"
        );
        assert_eq!(
            standing("v1.24.0", &Held::Rows(vec![&a, &r])),
            "waits: `resync`"
        );
        assert_eq!(
            standing("v1.24.0", &Held::Rows(Vec::new())),
            "no row: the asset holds none of its lines"
        );
        assert_eq!(
            standing("v1.24.0", &Held::Deleted),
            "deleted: upstream dropped it at v1.24.0"
        );
    }

    /// A span whose from-tag file is missing, or whose lines no lock row holds, is an error naming it: never a
    /// plausible standing read from an empty file.
    #[test]
    fn a_missing_from_file_or_a_span_no_row_holds_is_an_error() {
        let lock = [row("a.md", true, 1, 2, "")];
        let read = |missing: &'static str| {
            move |side: &str, _: &Span| (side != missing).then(|| "p\nq\n".to_string())
        };
        let missing = std::panic::catch_unwind(|| {
            standings("v1.24.0", "v1.19.0", &lock, vec![span(1, 2)], read("from"))
        })
        .expect_err("a missing from-tag file");
        let said = missing
            .downcast_ref::<String>()
            .cloned()
            .unwrap_or_default();
        assert!(said.contains("v1.19.0's copy of a.md is missing"), "{said}");
        let waiting = [row("a.md", false, 1, 2, "resync")];
        let waits = std::panic::catch_unwind(|| {
            standings("v1.24.0", "v1.19.0", &waiting, vec![span(1, 2)], read(""))
        })
        .expect_err("a span a resync row holds");
        let said = waits.downcast_ref::<String>().cloned().unwrap_or_default();
        assert!(
            said.contains("still waits") && said.contains("a.md 1+2"),
            "{said}"
        );
        // the to-tag file missing: the tag deleted it
        assert_eq!(
            standings("v1.24.0", "v1.19.0", &lock, vec![span(1, 2)], read("to")),
            [(
                span(1, 2),
                "deleted: upstream dropped it at v1.24.0".to_string()
            )]
        );
        let lost = std::panic::catch_unwind(|| {
            let other = Span {
                asset: "b.md".into(),
                ..span(1, 2)
            };
            standings("v1.24.0", "v1.19.0", &lock, vec![other], read(""))
        })
        .expect_err("a span no row holds");
        let said = lost.downcast_ref::<String>().cloned().unwrap_or_default();
        assert!(
            said.contains("no lock row holds") && said.contains("b.md 1+2"),
            "{said}"
        );
    }

    /// The section names the first run's spans with the column the lock gives, and counts each standing.
    #[test]
    fn the_section_counts_each_standing() {
        let rows = [
            (span(1, 2), "ported: `answer`".to_string()),
            (
                span(4, 1),
                "deleted: upstream dropped it at v1.24.0".to_string(),
            ),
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
            "\"deleted\" (1) is text upstream dropped at v1.24.0",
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
            let held = holding(&lock, &span, &old, &new);
            assert_eq!(held, Held::Rows(vec![r]));
            assert_eq!(standing("v9.9.9", &held), want);
        }
    }
}
