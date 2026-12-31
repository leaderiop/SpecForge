//! Ported from gsd-core v1.24.0 src/criterion-baseline.cts, MIT, Copyright (c) 2026 Open GSD; see gsd/core/LICENSE-GSD
//!
//! The criterion-baseline pass (#4309, ADR 0394 D15): `gsd/E325` is upstream's rule B1, a criterion whose baseline
//! notation `[HEAD=<value> EXPECT<op><value>]` already holds at HEAD and so measures nothing about the change, unless
//! it records `GUARD MUTATION: <ref>`; `gsd/W326` is rule B2, a free-form `# baseline at HEAD:` comment, which nothing
//! checks, and, beyond upstream (which records it as a status and never fails), a notation that cannot be read as
//! written.
//!
//! The grammar is upstream's, closed: `[HEAD=<value> EXPECT<op><value> [@<sha>] [GUARD MUTATION: <ref>] [UNPINNED]]`,
//! a value an integer of at most 15 digits, `absent`, `present` or `error:<1-255>`, an operator one of `== != >= > <=
//! <`; an ordering operator needs an integer EXPECT, and a HEAD that is not an integer never satisfies one; `&gt;`,
//! `&lt;` and `&amp;` are decoded. The closing `]` is looked for on the same line, at most 500 characters on. Only the
//! criteria zones are read, as upstream reads only `<acceptance_criteria>`, `<automated>` and `<verify>`: a task's
//! `acceptance`, and its `verify` items (`automated`, `fails_when`), `verify_text` and `verify_human`. The comment
//! `<!-- plan-criteria-allow: B1 - <reason> -->` (or `B2`) anywhere in the plan or its tasks silences that rule there.
//! Nothing is run: the notation is the author's record of HEAD.
//!
//! gsd-core modules this file ports: criterion-baseline.cjs.

use std::collections::{BTreeMap, BTreeSet};

use specforge_extension_sdk::prelude::*;

use super::plans::{of_kind, rows, strings, text, texts};
use super::quoted;

/// How far past `[` the closing `]` is looked for (upstream's `CLOSE_SEARCH_WINDOW`).
const CLOSE_SEARCH_WINDOW: usize = 500;
/// The longest notation text a message echoes (upstream's `TEXT_CAP`).
const TEXT_CAP: usize = 200;
/// The most unreadable notations reported on one task; the rest are one more finding (upstream's
/// `MAX_BASELINE_STATUSES`).
const MAX_UNREADABLE: usize = 50;

pub fn declare(c: &mut ContributionsBuilder) {
    c.pass("criterion_baseline", |p| {
        p.phase("check").run(check);
    });
}

/// A value of the grammar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Value {
    Integer(i64),
    Absent,
    Present,
    Error(u8),
}

impl std::fmt::Display for Value {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Value::Integer(n) => write!(f, "{n}"),
            Value::Absent => f.write_str("absent"),
            Value::Present => f.write_str("present"),
            Value::Error(code) => write!(f, "error:{code}"),
        }
    }
}

/// The operators, in the order upstream's pattern tries them.
const OPS: [&str; 6] = ["==", "!=", ">=", "<=", ">", "<"];

/// A notation read whole.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Notation {
    pub head: Value,
    pub op: &'static str,
    pub expect: Value,
    pub rev: Option<String>,
    pub guard: bool,
    pub mutation: Option<String>,
    pub unpinned: bool,
}

/// What reading the text between `[` and `]` gives: the notation (`None` when it cannot be read at all) and why any
/// part of it was not read (upstream's statuses).
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Parsed {
    pub notation: Option<Notation>,
    pub problems: Vec<String>,
}

/// One value token, or `None` outside the grammar.
pub fn value(token: &str) -> Option<Value> {
    let digits = token.strip_prefix('-').unwrap_or(token);
    if (1..=15).contains(&digits.len()) && digits.bytes().all(|b| b.is_ascii_digit()) {
        return token.parse().ok().map(Value::Integer);
    }
    match token {
        "absent" => return Some(Value::Absent),
        "present" => return Some(Value::Present),
        _ => {}
    }
    let code = token.strip_prefix("error:")?;
    if (1..=3).contains(&code.len()) && code.bytes().all(|b| b.is_ascii_digit()) {
        let code: u16 = code.parse().ok()?;
        if (1..=255).contains(&code) {
            return u8::try_from(code).ok().map(Value::Error);
        }
    }
    None
}

/// Whether `head op expect` already holds; `None` when an ordering operator has no integer EXPECT.
pub fn holds(head: Value, op: &str, expect: Value) -> Option<bool> {
    match op {
        "==" => return Some(head == expect),
        "!=" => return Some(head != expect),
        _ => {}
    }
    let Value::Integer(expect) = expect else {
        return None;
    };
    let Value::Integer(head) = head else {
        return Some(false);
    };
    Some(match op {
        ">=" => head >= expect,
        ">" => head > expect,
        "<=" => head <= expect,
        _ => head < expect,
    })
}

fn decode(text: &str) -> String {
    text.replace("&gt;", ">")
        .replace("&lt;", "<")
        .replace("&amp;", "&")
}

/// Upstream's `^\s*HEAD\s*=\s*(\S+)\s+EXPECT\s*(op)\s*(\S+?)(?=\s|$)`: the head token, the operator, the expect token
/// and the byte length of the match.
fn head_expect(text: &str) -> Option<(&str, &'static str, &str, usize)> {
    let start = text.len() - text.trim_start().len();
    let rest = text[start..].strip_prefix("HEAD")?;
    let rest = rest.trim_start().strip_prefix('=')?.trim_start();
    let head_end = rest.find(char::is_whitespace)?;
    let head = &rest[..head_end];
    let after_head = &rest[head_end..];
    let rest = after_head.trim_start().strip_prefix("EXPECT")?.trim_start();
    let op = OPS.iter().find(|op| rest.starts_with(**op))?;
    let rest = rest[op.len()..].trim_start();
    let expect_end = rest.find(char::is_whitespace).unwrap_or(rest.len());
    if expect_end == 0 {
        return None;
    }
    let expect = &rest[..expect_end];
    let len = text.len() - (rest.len() - expect_end);
    Some((head, op, expect, len))
}

/// Whether `text` starts with `word` followed by whitespace or its end.
fn leading(text: &str, word: &str) -> bool {
    text.strip_prefix(word)
        .is_some_and(|rest| rest.is_empty() || rest.starts_with(char::is_whitespace))
}

/// Whether `text` ends with `word` preceded by whitespace or its start; the text before it.
fn trailing<'a>(text: &'a str, word: &str) -> Option<&'a str> {
    let before = text.strip_suffix(word)?;
    (before.is_empty() || before.ends_with(char::is_whitespace)).then_some(before)
}

/// Reads the text between `[` and `]` (upstream's `parseBaselineNotation`).
pub fn parse(inner: &str) -> Parsed {
    let fatal = |why: String| Parsed {
        notation: None,
        problems: vec![why],
    };
    let text = decode(inner);
    let Some((head_token, op, expect_token, len)) = head_expect(&text) else {
        return fatal(
            "it is not `HEAD=<value> EXPECT<op><value>` with an operator of == != >= > <= <".into(),
        );
    };
    if expect_token.starts_with('=') {
        return fatal(format!(
            "the operator near `{op}{expect_token}` is none of the six"
        ));
    }
    let (Some(head), Some(expect)) = (value(head_token), value(expect_token)) else {
        let bad = if value(head_token).is_none() {
            head_token
        } else {
            expect_token
        };
        let bad: String = bad.chars().take(60).collect();
        return fatal(format!(
            "`{bad}` is not an integer, absent, present or error:<1-255>"
        ));
    };
    if holds(head, op, expect).is_none() {
        return fatal(format!("the operator `{op}` needs an integer EXPECT"));
    }
    let mut problems = Vec::new();
    let mut tail = text[len..].trim().to_string();
    let mut rev = None;
    let (mut guard, mut mutation, mut unpinned) = (false, None, false);
    if let Some(after) = tail.strip_prefix('@') {
        let end = after.find(char::is_whitespace).unwrap_or(after.len());
        let sha = &after[..end];
        if (7..=40).contains(&sha.len())
            && sha.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
        {
            rev = Some(sha.to_string());
        } else {
            let shown: String = sha.chars().take(60).collect();
            problems.push(format!(
                "`@{shown}` is not a 7-40 character lowercase hex sha"
            ));
        }
        tail = after[end..].trim().to_string();
    }
    if leading(&tail, "GUARD") {
        guard = true;
        tail = tail["GUARD".len()..].trim().to_string();
        if let Some(rest) = tail.strip_prefix("MUTATION:") {
            let mut reference = rest.trim().to_string();
            if let Some(before) = trailing(&reference, "UNPINNED") {
                unpinned = true;
                reference = before.trim().to_string();
            }
            let pin = reference
                .rsplit(char::is_whitespace)
                .next()
                .filter(|last| last.starts_with('@') && last.len() > 1)
                .map(str::to_string);
            if let Some(pin) = pin {
                let shown: String = pin.chars().take(60).collect();
                problems.push(format!(
                    "`{shown}` must precede GUARD (`@<rev> GUARD MUTATION: <ref>`)"
                ));
                reference = reference[..reference.len() - pin.len()].trim().to_string();
            }
            mutation = (!reference.is_empty()).then_some(reference);
            tail.clear();
        }
    }
    if leading(&tail, "UNPINNED") {
        unpinned = true;
        tail = tail["UNPINNED".len()..].trim().to_string();
    }
    if !tail.is_empty() {
        let shown: String = tail.chars().take(60).collect();
        problems.push(format!("unrecognized text after the notation: `{shown}`"));
    }
    if rev.is_some() && unpinned {
        problems.push("`@<sha>` and `UNPINNED` are mutually exclusive".into());
    }
    Parsed {
        notation: Some(Notation {
            head,
            op,
            expect,
            rev,
            guard,
            mutation,
            unpinned,
        }),
        problems,
    }
}

/// The rule ids (`B1`, `B2`, or upstream's `R1`..`R6`) the `<!-- plan-criteria-allow: <id> - <reason> -->` markers
/// of `text` carry; a marker whose reason is empty carries none.
pub fn allowed(text: &str) -> BTreeSet<String> {
    let mut ids = BTreeSet::new();
    let mut rest = text;
    while let Some(at) = rest.find("<!--") {
        rest = &rest[at + 4..];
        let body = rest.trim_start();
        let Some(body) = body.strip_prefix("plan-criteria-allow:") else {
            continue;
        };
        let body = body.trim_start();
        let id: String = body.chars().take(2).collect();
        let known = matches!(id.as_bytes(), [b'R', b'1'..=b'6'] | [b'B', b'1' | b'2']);
        let after = &body[id.len().min(body.len())..];
        let Some(after) = after
            .strip_prefix(char::is_whitespace)
            .map(str::trim_start)
            .and_then(|a| a.strip_prefix('-'))
            .and_then(|a| a.strip_prefix(char::is_whitespace))
        else {
            continue;
        };
        let Some(end) = after.find("-->") else {
            continue;
        };
        // upstream's `([^>\n]{0,500}?\S)\s*-->`: up to 501 characters, ending on a non-blank, then blanks
        let reason = after[..end].trim();
        if known
            && !reason.is_empty()
            && !reason.contains(['>', '\n'])
            && reason.chars().count() <= 501
        {
            ids.insert(id);
        }
    }
    ids
}

/// What one text of a task holds that the rules judge.
#[derive(Debug, PartialEq, Eq)]
pub enum Finding {
    /// B1: the notation already holds at HEAD (its text, its comparison, whether a GUARD lacks its MUTATION).
    Holds {
        text: String,
        comparison: String,
        bare_guard: bool,
    },
    /// B2: a free-form `# baseline at HEAD:` comment.
    Legacy,
    /// A notation not read as written (its text and why).
    Unreadable { text: String, why: String },
}

fn capped(text: &str) -> String {
    if text.chars().count() > TEXT_CAP {
        format!("{}...", text.chars().take(TEXT_CAP).collect::<String>())
    } else {
        text.to_string()
    }
}

/// Upstream's `#[ \t]*baseline[ \t]+at[ \t]+HEAD[ \t]*:`, any case: how many times `text` holds it.
fn legacy_comments(text: &str) -> usize {
    let lower = text.to_ascii_lowercase();
    let blanks = |s: &str| s.len() - s.trim_start_matches([' ', '\t']).len();
    lower
        .match_indices('#')
        .filter(|(at, _)| {
            let mut rest = &lower[at + 1..];
            rest = &rest[blanks(rest)..];
            let Some(r) = rest.strip_prefix("baseline") else {
                return false;
            };
            let n = blanks(r);
            if n == 0 {
                return false;
            }
            let Some(r) = r[n..].strip_prefix("at") else {
                return false;
            };
            let n = blanks(r);
            if n == 0 {
                return false;
            }
            let Some(r) = r[n..].strip_prefix("head") else {
                return false;
            };
            r[blanks(r)..].starts_with(':')
        })
        .count()
}

/// Upstream's opener `\[[ \t]*HEAD[ \t]*=` at byte `at` of `text`.
fn opens_at(text: &str, at: usize) -> bool {
    let rest = text[at + 1..].trim_start_matches([' ', '\t']);
    rest.strip_prefix("HEAD")
        .is_some_and(|r| r.trim_start_matches([' ', '\t']).starts_with('='))
}

/// The findings of one text of a criteria zone (upstream's `scanBaselineNotation` over one zone).
pub fn scan(text: &str) -> Vec<Finding> {
    let mut found = Vec::new();
    for (at, _) in text
        .match_indices('[')
        .filter(|(at, _)| opens_at(text, *at))
    {
        let window: String = text[at + 1..].chars().take(CLOSE_SEARCH_WINDOW).collect();
        let close = window
            .char_indices()
            .take_while(|(_, c)| *c != '\n' && *c != '\r')
            .find(|(_, c)| *c == ']')
            .map(|(i, _)| i);
        let Some(close) = close else {
            let shown: String = text[at..].chars().take(TEXT_CAP).collect();
            found.push(Finding::Unreadable {
                text: shown,
                why: "no closing `]` on the same line".into(),
            });
            continue;
        };
        let whole = capped(&text[at..at + 1 + close + 1]);
        let parsed = parse(&window[..close]);
        for why in parsed.problems {
            found.push(Finding::Unreadable {
                text: whole.clone(),
                why,
            });
        }
        let Some(n) = parsed.notation else {
            continue;
        };
        if holds(n.head, n.op, n.expect) == Some(true) && !(n.guard && n.mutation.is_some()) {
            found.push(Finding::Holds {
                text: whole,
                comparison: format!("{} {} {}", n.head, n.op, n.expect),
                bare_guard: n.guard && n.mutation.is_none(),
            });
        }
    }
    found.extend((0..legacy_comments(text)).map(|_| Finding::Legacy));
    found
}

/// The texts of a task's criteria zones, each with the field it comes from.
fn zones(task: &PassEntity) -> Vec<(&'static str, String)> {
    let mut out: Vec<(&'static str, String)> = strings(task, "acceptance")
        .into_iter()
        .map(|t| ("acceptance", t))
        .collect();
    for row in rows(task, "verify") {
        for member in ["automated", "fails_when"] {
            if let Some(t) = row.get(member) {
                out.push(("verify", t.clone()));
            }
        }
    }
    for field in ["verify_text", "verify_human"] {
        if let Some(t) = text(task, field) {
            out.push((field, t.to_string()));
        }
    }
    out
}

fn check(input: &PassInput) -> Vec<PassDiagnostic> {
    let tasks: Vec<&PassEntity> = of_kind(input, "task").collect();
    // the allow markers of each plan: its own texts and its tasks'
    let mut allow: BTreeMap<&str, BTreeSet<String>> = BTreeMap::new();
    for plan in of_kind(input, "plan") {
        allow
            .entry(plan.id.as_str())
            .or_default()
            .extend(texts(plan).iter().flat_map(|t| allowed(t)));
    }
    for task in &tasks {
        let plan = crate::scope::scope_of(&task.id);
        let ids: BTreeSet<String> = texts(task).iter().flat_map(|t| allowed(t)).collect();
        allow.entry(plan).or_default().extend(ids);
    }
    let mut out = Vec::new();
    for task in tasks {
        let allowed = allow
            .get(crate::scope::scope_of(&task.id))
            .cloned()
            .unwrap_or_default();
        let mut unreadable = 0;
        for (field, zone) in zones(task) {
            for finding in scan(&zone) {
                if let Some(d) = diagnostic(task, field, finding, &allowed, &mut unreadable) {
                    out.push(d);
                }
            }
        }
        if unreadable > MAX_UNREADABLE {
            out.push(
                PassDiagnostic::new(
                    "W326",
                    PassSeverity::Warning,
                    format!(
                        "task '{}': {} further baseline notations cannot be read",
                        task.id,
                        unreadable - MAX_UNREADABLE
                    ),
                )
                .with_entity(&task.id),
            );
        }
    }
    out
}

fn diagnostic(
    task: &PassEntity,
    field: &str,
    finding: Finding,
    allowed: &BTreeSet<String>,
    unreadable: &mut usize,
) -> Option<PassDiagnostic> {
    let d = match finding {
        Finding::Holds {
            text,
            comparison,
            bare_guard,
        } => {
            if allowed.contains("B1") {
                return None;
            }
            let guard = if bare_guard {
                " (GUARD is present but its MUTATION reference is missing or empty)"
            } else {
                ""
            };
            PassDiagnostic::new(
                "E325",
                PassSeverity::Error,
                format!(
                    "task '{}': the criterion {} in `{field}` already holds at HEAD ({comparison}), so it measures \
                     nothing about this change{guard}",
                    task.id,
                    quoted(&text)
                ),
            )
            .with_suggestion(
                "tighten the criterion so it fails at HEAD, or record `GUARD MUTATION: <ref>` in the notation",
            )
        }
        Finding::Legacy => {
            if allowed.contains("B2") {
                return None;
            }
            PassDiagnostic::new(
                "W326",
                PassSeverity::Warning,
                format!(
                    "task '{}': a free-form `# baseline at HEAD:` comment in `{field}` is not checked",
                    task.id
                ),
            )
            .with_suggestion("write the baseline as `[HEAD=<value> EXPECT<op><value>]` instead")
        }
        Finding::Unreadable { text, why } => {
            *unreadable += 1;
            if *unreadable > MAX_UNREADABLE {
                return None;
            }
            PassDiagnostic::new(
                "W326",
                PassSeverity::Warning,
                format!(
                    "task '{}': the baseline notation {} in `{field}` cannot be read: {why}",
                    task.id,
                    quoted(&text)
                ),
            )
            .with_suggestion(
                "write `[HEAD=<value> EXPECT<op><value> [@<sha>] [GUARD MUTATION: <ref>] [UNPINNED]]`",
            )
        }
    };
    Some(d.with_entity(&task.id))
}

#[cfg(test)]
mod tests;
