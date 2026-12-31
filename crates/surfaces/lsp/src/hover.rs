//! The hover's markdown: the diagnostics under the cursor, an entity's
//! facts (the inspect read view, `specforge_ops::read::inspect`) and a field's
//! help. Rendering only: the facts come from the read view, so the hover
//! and MCP `specforge.inspect` cannot disagree (ADR 0015, "Inspect").

use specforge_common::coverage::Status;
use specforge_common::remedy::Values;
use specforge_common::{Codebook, Diagnostic, SourceSpan};
use specforge_ops::read::coverage::STATUS;
use specforge_ops::read::inspect::{EntityCoverage, EntityFacts, obligations_table, quote};
use specforge_ops::read::trace::RouteTrace;
use specforge_parser::{FieldValue, ListItem, TypeMember, Written};
use specforge_project::values::{CheckStatus, ValueRow};
use specforge_protocol_types::OwnerState;
use specforge_registry::{CheckCall, FieldRegistry, ResolvedCheck};
use std::collections::BTreeMap;
use tower_lsp::lsp_types::{Position, Range};

use crate::display::{code, fenced, link_target, prose, text};

/// The rule between the sections of a hover.
pub const SECTION: &str = "\n\n---\n\n";

/// The published diagnostics whose range (`range_of` their span; one without a range is under no
/// cursor) holds `position`, in published order.
pub fn diagnostics_at(
    published: &[Diagnostic],
    range_of: impl Fn(&SourceSpan) -> Option<Range>,
    position: Position,
) -> Vec<&Diagnostic> {
    let at = (position.line, position.character);
    published
        .iter()
        .filter(|diag| {
            diag.span.as_ref().and_then(&range_of).is_some_and(|range| {
                (range.start.line, range.start.character) <= at
                    && at <= (range.end.line, range.end.character)
            })
        })
        .collect()
}

/// Markdown for the diagnostics `shown` under the cursor
/// ([`diagnostics_at`]): each code with the code book's title, the message,
/// its explanation and its docs link (when it has one); a code the book
/// doesn't have shows its code, the extension that reported it and the
/// message. `None` when none is.
pub fn diagnostics(shown: &[&Diagnostic], codes: &Codebook) -> Option<String> {
    let sections: Vec<String> = shown
        .iter()
        .map(|diag| match codes.describes(&diag.code, diag.origin()) {
            Some(entry) => {
                let docs = entry
                    .docs
                    .map(|href| format!("\n\n[Documentation]({})", link_target(&href)))
                    .unwrap_or_default();
                format!(
                    "**{}** · {}\n\n{}\n\n{}{docs}",
                    text(&entry.code),
                    text(entry.title),
                    text(diag.message.as_str()),
                    prose(entry.explanation)
                )
            }
            // An extension's own uncatalogued code, or one it may not use
            // (W150): no code book entry describes it.
            None => match diag.origin() {
                Some(extension) => format!(
                    "**{}** · reported by '{}'\n\n{}",
                    text(&diag.code),
                    text(extension),
                    text(diag.message.as_str())
                ),
                None => format!(
                    "**{}**\n\n{}",
                    text(&diag.code),
                    text(diag.message.as_str())
                ),
            },
        })
        .collect();
    (!sections.is_empty()).then(|| sections.join(SECTION))
}

/// Markdown for an entity's facts:
/// - its kind, ID and title; its kind's description, declaring extension
///   and badges (`testable` is the standing inspect reports); the
///   statement its extension declares headline, quoted whole;
/// - **Coverage**: its coverage status and why it does not count. While the
///   project rebuilds it is the
///   last complete compile's. None for an entity of a
///   kind that is not testable and that declares no obligations;
/// - **Refers to**: its references, grouped by field;
/// - **Referenced by**: the references to it, grouped by the referencing
///   kind and field;
/// - **Fields**: its field values but the headline (`written` reads the word a span holds: an integer read from
///   another word shows it beside its value);
/// - **Methods**: its methods' signatures, one per line (ADR 0222);
/// - **Obligations**: its `verify` statements, the review document's table (ADR 0273);
/// - **Verdicts**: one row per judged rule that judges it, with its state (ADR 0290);
/// - **Thread**: its `thread` along its kind's route, every match (ADR 0330);
/// - **Diagnostics**: the diagnostics about it that are not among those
///   `shown` for the cursor, each code linked to its docs page.
pub fn entity(
    facts: &EntityFacts,
    coverage: &EntityCoverage,
    thread: Option<&RouteTrace>,
    shown: &[&Diagnostic],
    codes: &Codebook,
    written: &dyn Fn(&SourceSpan) -> Option<String>,
) -> String {
    let node = facts.node;
    let title = node
        .title
        .as_deref()
        .map(|t| format!(" — {}", text(t)))
        .unwrap_or_default();

    // Section 1: Header + description + extension badges. The header
    // carries no editor markup: the icon a kind declares (a SymbolKind name)
    // reaches editors through document and workspace symbols, and a client
    // adds its own icon (ADR 0015, I4).
    // Every text it quotes is held in its markup (`crate::display`): an id in a code span, a name or a title as
    // markdown text, a guest's description and the headline as prose.
    let mut header_section = format!(
        "**{}** {}{}",
        text(node.kind.raw.as_str()),
        code(node.id.raw.as_str()),
        title
    );
    if let Some(entry) = facts.kind {
        if let Some(ref desc) = entry.declared.description {
            header_section.push_str(&format!("\n\n{}", prose(desc)));
        }
        let mut ext_line = format!("*{}*", text(&entry.source_extension));
        if facts.standing.testable {
            ext_line.push_str(" · `testable`");
        }
        if entry.supports_verify {
            ext_line.push_str(" · `verify`");
        }
        if entry.declared.singleton {
            ext_line.push_str(" · `singleton`");
        }
        header_section.push_str(&format!("\n{}", ext_line));
    }
    if let Some(headline) = &facts.headline {
        header_section.push_str(&format!("\n\n{}", quote(&prose(&headline.text))));
    }

    let mut sections: Vec<String> = vec![header_section];

    // Section 2: its coverage
    sections.push(format!("**Coverage** · {}", coverage_line(facts, coverage)));

    // Section 3: its references (Refers to), by field
    let outgoing = &facts.references.outgoing;
    if !outgoing.is_empty() {
        let mut by_field: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
        for reference in outgoing {
            by_field
                .entry(reference.field.as_str())
                .or_default()
                .push(reference.peer.as_str());
        }
        let mut section = format!("**Refers to** *({})*", outgoing.len());
        for (field, targets) in &by_field {
            let targets: Vec<String> = targets.iter().map(|t| text(t)).collect();
            section.push_str(&format!("\n- {} → {}", code(field), targets.join(", ")));
        }
        sections.push(section);
    }

    // Section 4: the references to it (Referenced by), by kind and field
    let incoming = &facts.references.incoming;
    if !incoming.is_empty() {
        let mut by_kind_field: BTreeMap<(&str, &str), Vec<&str>> = BTreeMap::new();
        for reference in incoming {
            let kind = reference.peer_kind.as_str();
            by_kind_field
                .entry((kind, reference.field.as_str()))
                .or_default()
                .push(reference.peer.as_str());
        }
        let mut section = format!("**Referenced by** *({})*", incoming.len());
        for ((kind, field), sources) in &by_kind_field {
            let sources: Vec<String> = sources.iter().map(|s| text(s)).collect();
            section.push_str(&format!(
                "\n- {} via {}: {}",
                text(kind),
                code(field),
                sources.join(", ")
            ));
        }
        sections.push(section);
    }

    // Section 5: Fields, but the headline, which the summary quotes
    let mut fields: Vec<String> = node
        .fields
        .entries()
        .iter()
        .filter(|entry| facts.headline.as_ref().is_none_or(|h| h.field != entry.key))
        .map(|entry| {
            let key = entry.key.as_str();
            let annotations = facts.members.annotations.get(key).into_iter().flatten();
            let noted: String = annotations
                .map(|a| format!(" {}", text(&a.spelled())))
                .collect();
            let value = format_field_value(&entry.value);
            // An integer or a number read from another word (`2-1`, `007`, `1.50`, `1.5e3`) shows the word beside
            // its value (ADRs 0283, 0361).
            let value = match (&entry.value, entry.value_span.as_ref().and_then(written)) {
                (FieldValue::Integer(n), Some(word)) if word != n.to_string() => {
                    format!("{value} (written {})", text(&word))
                }
                (FieldValue::Number(d), Some(word)) if word != d.to_string() => {
                    format!("{value} (written {})", text(&word))
                }
                _ => value,
            };
            format!("- {} = {value}{noted}", code(key))
        })
        .collect();
    // A computed field is no entry of the node: its value joins the fields, marked (ADR 0287).
    for path in facts
        .members
        .computed
        .iter()
        .filter(|p| !p.contains(['.', '[']) && node.fields.get(p).is_none())
    {
        if let Some(value) = facts.members.fields.get(path) {
            let value = match value.as_value() {
                serde_json::Value::String(text) => text.clone(),
                other => other.to_string(),
            };
            fields.push(format!("- {} = {} *(computed)*", code(path), text(&value)));
        }
    }
    if !fields.is_empty() {
        sections.push(format!("**Fields**\n{}", fields.join("\n")));
    }

    // Section 5a: its methods, one signature per line
    if !facts.members.methods.is_empty() {
        let lines: Vec<String> = facts
            .members
            .methods
            .iter()
            .map(|m| format!("- {}", code(&m.signature())))
            .collect();
        sections.push(format!("**Methods**\n{}", lines.join("\n")));
    }

    // Section 5b: its obligations, apart from its fields
    sections.extend(
        obligations_table(facts.obligations).map(|rows| format!("**Obligations**\n\n{rows}")),
    );

    // Section 5c: where each judged rule that judges it stands (ADR 0290)
    sections.extend(crate::verdicts::section(
        &facts.judgements,
        &facts.members.verdicts,
    ));

    // Section 5d: its thread along its kind's route, as `--partial` prints it
    sections.extend(thread.map(|t| {
        format!(
            "**Thread** · {}\n\n{}",
            code(&t.route),
            fenced("text", &t.text)
        )
    }));

    // Section 6: the diagnostics about it the cursor's do not already show
    let listed: Vec<String> = facts
        .diagnostics
        .iter()
        .filter(|diagnostic| !shown.contains(diagnostic))
        .map(|diagnostic| {
            let docs = codes
                .describes(&diagnostic.code, diagnostic.origin())
                .and_then(|entry| entry.docs);
            let named = match docs {
                Some(href) => format!("[**{}**]({})", text(&diagnostic.code), link_target(&href)),
                None => format!("**{}**", text(&diagnostic.code)),
            };
            format!("- {named} {}", text(diagnostic.message.as_str()))
        })
        .collect();
    if !listed.is_empty() {
        sections.push(format!(
            "**Diagnostics** *({})*\n{}",
            listed.len(),
            listed.join("\n")
        ));
    }

    sections.join(SECTION)
}

/// The Coverage line after `**Coverage** · `: the status `specforge.inspect`
/// reports (ADR 0216) and why an entity that does not count does not; no
/// proof figure (ADR 0394 D5).
fn coverage_line(facts: &EntityFacts, coverage: &EntityCoverage) -> String {
    let mut line = format!("`{}`", STATUS.name_of(coverage.status));
    match coverage.status {
        Status::Exempt if facts.standing.obligated() => {
            line.push_str(" · it owes none (a union or an exempting field)")
        }
        Status::Exempt => line.push_str(" · its kind need not declare obligations"),
        Status::NotTestable => line.push_str(" · its kind is not testable, so it does not count"),
        Status::Covered | Status::Partial | Status::Uncovered => {}
    }
    line
}

/// Returns markdown-formatted hover content for a field name within an entity block, or, as `requires.phase`, for a
/// member of a typed block (ADR 0285).
pub fn hover_field_info(
    field_name: &str,
    entity_kind: &str,
    field_registry: &FieldRegistry,
) -> Option<String> {
    let (declared, form) = field_registry.get_path(entity_kind, field_name)?;
    let entry = field_registry.get(entity_kind, field_name.split('.').next()?)?;

    let type_str = form.label();

    // First line: field name + type, with the target kind, or the kinds of its union, on same line
    let targets: Vec<String> = declared
        .target_kind
        .iter()
        .chain(&declared.target_kinds)
        .map(|t| text(t))
        .collect();
    let first_line = if targets.is_empty() {
        format!("**{}** : {}", code(field_name), text(&type_str))
    } else {
        format!(
            "**{}** : {} → **{}**",
            code(field_name),
            text(&type_str),
            targets.join(" | ")
        )
    };

    let mut parts = vec![first_line];

    if let Some(ref desc) = declared.description {
        parts.push(prose(desc));
    }
    if let Some(default) = declared.declared_default() {
        parts.push(format!("Absent, it counts as {}.", code(default.exact())));
    }

    // Edge and required on same line
    match (&declared.edge, declared.required) {
        (Some(edge_name), true) => {
            parts.push(format!("Edge {} · *required*", code(edge_name)));
        }
        (Some(edge_name), false) => {
            parts.push(format!("Edge {}", code(edge_name)));
        }
        (None, true) => {
            parts.push("*required*".to_string());
        }
        (None, false) => {}
    }

    parts.push(format!("*{}*", text(entry.source_extension())));

    Some(parts.join("  \n"))
}

/// The `checks:` line of a field's hover (ADR 0336): each check by its checker's name, with its args, then when they
/// run when an owner gate decides it (ADR 0350). `None` for a field with none.
pub fn checks_line(checks: &[ResolvedCheck], gate: Option<OwnerState>) -> Option<String> {
    let call = |call: &CheckCall| {
        let args: Vec<String> = call
            .args
            .iter()
            .map(|(name, value)| match value.as_str() {
                Some(written) => text(&format!("{name} {written}")),
                None => text(&format!("{name} {value}")),
            })
            .collect();
        match args.as_slice() {
            [] => text(&call.checker),
            _ => format!("{} ({})", text(&call.checker), args.join(", ")),
        }
    };
    let names: Vec<String> = checks
        .iter()
        .map(|check| match check {
            ResolvedCheck::One(one) => call(one),
            ResolvedCheck::AnyOf(calls) => {
                let branches: Vec<String> = calls.iter().map(call).collect();
                format!("any of {}", branches.join(" | "))
            }
        })
        .collect();
    let when = match gate {
        Some(OwnerState::Complete) => ", once its owner is complete",
        Some(OwnerState::Pending) => ", while its owner is pending",
        None => "",
    };
    (!names.is_empty()).then(|| format!("checks: {}{when}", names.join(", ")))
}

/// One line per checker that read the string `text` of `field` (its declared path), for a value's hover: what it
/// found and how old that is, or why it did not run (`mode`, the run's effects mode). `None` for a value no checker
/// read. `now` is Unix milliseconds.
pub fn checked_value(
    rows: &[ValueRow],
    field: &str,
    text: &str,
    mode: &str,
    now: u64,
) -> Option<String> {
    let lines: Vec<String> = rows
        .iter()
        .filter(|row| row.value == text && declared_path(&row.field) == field)
        .map(|row| check_line(row, mode, now))
        .collect();
    (!lines.is_empty()).then(|| lines.join("  \n"))
}

/// `links[1].href` as declared: `links.href`.
fn declared_path(written: &str) -> String {
    let mut path = String::with_capacity(written.len());
    let mut indexed = false;
    for c in written.chars() {
        match c {
            '[' => indexed = true,
            ']' => indexed = false,
            c if !indexed => path.push(c),
            _ => {}
        }
    }
    path
}

fn check_line(row: &ValueRow, mode: &str, now: u64) -> String {
    let mut line = code(&row.checker.checker);
    match row.status {
        CheckStatus::NotRun => {
            line.push_str(&format!(" · not run ({mode})"));
            return line;
        }
        CheckStatus::Planned => {
            line.push_str(" · planned: checked once its owner is complete");
            return line;
        }
        CheckStatus::Closed => {
            line.push_str(" · closed: its owner is complete");
            return line;
        }
        CheckStatus::Failed => {
            line.push_str(&format!(" · failed ({})", text(&row.codes.join(", "))))
        }
        CheckStatus::Passed if !row.codes.is_empty() => {
            line.push_str(&format!(" · {}", text(&row.codes.join(", "))));
        }
        CheckStatus::Passed => line.push_str(" · passed"),
    }
    // A pure checker asked nothing of the world, and the disk and git answer as of now: only a journaled answer ages.
    if let Some(observed) = row.observed_at {
        if let Some(class) = &row.outcome_class {
            line.push_str(&format!(" · {class}"));
        }
        line.push_str(&format!(
            " · checked {} ago",
            age(now.saturating_sub(observed))
        ));
    }
    line
}

/// `millis` in the largest unit that fits.
fn age(millis: u64) -> String {
    const MINUTE: u64 = 60_000;
    const HOUR: u64 = 60 * MINUTE;
    const DAY: u64 = 24 * HOUR;
    match millis {
        ..MINUTE => "under a minute".to_string(),
        MINUTE..HOUR => format!("{} min", millis / MINUTE),
        HOUR..DAY => format!("{} h", millis / HOUR),
        _ => format!("{} d", millis / DAY),
    }
}

/// A union's members as written, joined with ` | `.
fn join_members(members: &[TypeMember]) -> String {
    members
        .iter()
        .map(|m| m.text.as_str())
        .collect::<Vec<_>>()
        .join(" | ")
}

fn format_field_value(fv: &FieldValue) -> String {
    match fv {
        FieldValue::String(s) => {
            // At most 120 bytes, cut at the last character boundary at or
            // before byte 120: a cut inside a character would panic.
            let truncated = if s.len() > 120 {
                format!("{}…", &s[..s.floor_char_boundary(120)])
            } else {
                s.clone()
            };
            format!("\"{}\"", text(&truncated))
        }
        FieldValue::Identifier(s) => code(s),
        FieldValue::TypeUnion(types) => text(&join_members(types)),
        FieldValue::Expression(exprs) => {
            if exprs.len() == 1 {
                format!("expr {{ {} }}", text(&exprs[0].to_string()))
            } else {
                format!("expr {{ {} bounds }}", exprs.len())
            }
        }
        FieldValue::Integer(n) => n.to_string(),
        FieldValue::Number(d) => d.to_string(),
        FieldValue::Boolean(b) => b.to_string(),
        FieldValue::Date(d) => text(d),
        FieldValue::List(items) => {
            // Every item as written: a quoted one in quotes. A list of only
            // quoted strings shows its first five.
            let shown = |item: &ListItem| match item.written {
                Written::Quoted => format!("\"{}\"", text(&item.text)),
                _ => text(&item.text),
            };
            let all_quoted = items.iter().all(|item| item.written == Written::Quoted);
            if all_quoted && items.len() > 5 {
                let first: Vec<_> = items[..5].iter().map(shown).collect();
                format!("[{}, … +{}]", first.join(", "), items.len() - 5)
            } else {
                format!(
                    "[{}]",
                    items.iter().map(shown).collect::<Vec<_>>().join(", ")
                )
            }
        }
        FieldValue::VariantList(variants) => format!("[{}]", text(&join_members(variants))),
        FieldValue::Block(map) => {
            let count = map.entries().len();
            format!("{{…}} ({} fields)", count)
        }
        FieldValue::Blocks(items) => format!("[{{…}} × {}]", items.len()),
    }
}
