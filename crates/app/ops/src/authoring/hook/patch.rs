//! A patch tool's input (Codex `apply_patch`, Cursor `ApplyPatch`): text holding `*** Begin Patch`, and per file an
//! `*** Add File:`, `*** Update File:` (optionally `*** Move to:`) or `*** Delete File:` section. The spec guard judges
//! the files such a patch leaves, as it does for a Write or an Edit (review K9 M3).
//!
//! A patch is read from a patch tool's own input alone (D-36(3)): the text of a write or an edit may hold a line that
//! looks like a header, and names no file by it. Which member holds the patch is the host's to say, so every text of a
//! patch tool's input is read, and a guard denies what any reading of one is denied for.

use std::collections::BTreeMap;

use serde_json::Value;

use crate::host::ToolUse;

/// What a patch does to one file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Change {
    /// The file with these lines.
    Add(String),
    /// Hunks applied in order, the file moved to `to` if it is.
    Update {
        hunks: Vec<Hunk>,
        to: Option<String>,
    },
    Delete,
}

/// Lines put in the place of others: after the line `after` names (`@@ <line>`), at the file's end with `end`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Hunk {
    after: Option<String>,
    old: Vec<String>,
    new: Vec<String>,
    end: bool,
    /// New lines alone put where the hunk stands, and not at the file's end.
    here: bool,
}

/// The patch texts of a tool's call: each text of a patch tool's input; the `command` of Codex's patch tool named by its
/// alias (`Write` and `Edit`, whose own text is no `command`); a shell command that runs `apply_patch`, which Codex
/// applies itself. None of any other tool.
pub fn texts_of(tool: &ToolUse) -> Vec<&str> {
    let mut texts = Vec::new();
    let is_patch = tool
        .name
        .replace('_', "")
        .eq_ignore_ascii_case("applypatch");
    let command = &tool.input["command"];
    match tool.class.as_str() {
        _ if is_patch => leaves(&tool.input, &mut texts),
        "write" | "edit" => leaves(command, &mut texts),
        "shell" => {
            leaves(command, &mut texts);
            if !texts.iter().any(|text| text.contains("apply_patch")) {
                texts.clear();
            }
        }
        _ => {}
    }
    texts.retain(|text| text.lines().any(|line| marker(line).is_some()));
    texts
}

/// Every text `value` holds, itself or in its members.
fn leaves<'a>(value: &'a Value, into: &mut Vec<&'a str>) {
    match value {
        Value::String(text) => into.push(text),
        Value::Array(items) => items.iter().for_each(|item| leaves(item, into)),
        Value::Object(members) => members.values().for_each(|member| leaves(member, into)),
        _ => {}
    }
}

/// What `line` says after the `***` a marker opens with, the line and the text trimmed as a host reads them; none for a
/// line that opens with no `***`.
fn marker(line: &str) -> Option<&str> {
    line.trim().strip_prefix("***").map(str::trim)
}

/// The header a line is, however it is spaced: `(kind, path)`.
fn section(line: &str) -> Option<(&'static str, &str)> {
    let said = marker(line)?;
    ["Add File", "Update File", "Delete File", "Move to"]
        .into_iter()
        .find_map(|kind| {
            let path = said.strip_prefix(kind)?.trim_start().strip_prefix(':')?;
            Some((kind, path.trim()))
        })
}

/// Whether every line of `patch` that opens as a marker is one this reads: a patch with another names what no reading
/// of it does.
pub fn is_known(patch: &str) -> bool {
    patch.lines().all(|line| {
        marker(line).is_none_or(|said| {
            section(line).is_some() || ["Begin Patch", "End Patch", "End of File"].contains(&said)
        })
    })
}

/// What `patch` changes, file by file, in order: read with a header wherever one stands trimmed, and, where it differs,
/// with a line that opens with a space in an update taken for a line of the file, as Codex takes it; and new lines alone
/// put at the file's end, as Codex puts them, and where their hunk stands, as the format says.
pub fn readings(patch: &str) -> Vec<Vec<(String, Change)>> {
    let mut out = vec![read(patch, true), read(patch, false)];
    for mut placed in out.clone() {
        for (_, change) in &mut placed {
            if let Change::Update { hunks, .. } = change {
                for hunk in hunks {
                    hunk.here = hunk.old.is_empty() && !hunk.new.is_empty();
                }
            }
        }
        out.push(placed);
    }
    let mut each: Vec<_> = Vec::new();
    for reading in out {
        if !each.contains(&reading) {
            each.push(reading);
        }
    }
    each
}

fn read(patch: &str, trimmed: bool) -> Vec<(String, Change)> {
    let mut out: Vec<(String, Change)> = Vec::new();
    // Whether the last hunk of an update still takes lines.
    let mut open = false;
    for line in patch.lines() {
        let in_update = matches!(out.last(), Some((_, Change::Update { .. })));
        let text = in_update && !trimmed && line.starts_with(' ');
        if !text && let Some((kind, path)) = section(line) {
            open = false;
            let path = path.to_string();
            match (kind, out.last_mut()) {
                ("Move to", Some((_, Change::Update { to, .. }))) => *to = Some(path),
                ("Move to", _) => {}
                ("Add File", _) => out.push((path, Change::Add(String::new()))),
                ("Delete File", _) => out.push((path, Change::Delete)),
                _ => {
                    let (hunks, to) = (Vec::new(), None);
                    out.push((path, Change::Update { hunks, to }));
                }
            }
            continue;
        }
        match out.last_mut() {
            Some((_, Change::Add(added))) => {
                if let Some(line) = line.strip_prefix('+') {
                    added.push_str(line);
                    added.push('\n');
                }
            }
            Some((_, Change::Update { hunks, .. })) => {
                if !text && let Some(said) = marker(line) {
                    if let Some(hunk) = hunks.last_mut().filter(|_| said == "End of File") {
                        hunk.end = true;
                    }
                    open = false;
                    continue;
                }
                if let Some(after) = line.strip_prefix("@@") {
                    let after = Some(after.strip_prefix(' ').unwrap_or(after).to_string());
                    hunks.push(Hunk {
                        after: after.filter(|line| !line.is_empty()),
                        ..Hunk::default()
                    });
                    open = true;
                    continue;
                }
                if !open {
                    // A blank line between hunks is no line of the file.
                    if line.trim().is_empty() {
                        continue;
                    }
                    hunks.push(Hunk::default());
                    open = true;
                }
                let Some(hunk) = hunks.last_mut() else {
                    continue;
                };
                match line.split_at_checked(1) {
                    Some(("+", rest)) => hunk.new.push(rest.to_string()),
                    Some(("-", rest)) => hunk.old.push(rest.to_string()),
                    Some((" ", rest)) => {
                        hunk.old.push(rest.to_string());
                        hunk.new.push(rest.to_string());
                    }
                    None if line.is_empty() => {
                        hunk.old.push(String::new());
                        hunk.new.push(String::new());
                    }
                    _ => open = false,
                }
            }
            _ => {}
        }
    }
    out
}

/// The paths a patch names (the file a move leaves too).
pub fn paths(patch: &str) -> Vec<String> {
    patch
        .lines()
        .filter_map(section)
        .map(|(_, path)| path.to_string())
        .collect()
}

/// What a patch leaves: each file by its project path with its text, and the files moved in from a place that is not
/// read, whose text is not known.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Left {
    pub texts: BTreeMap<String, String>,
    pub unread: Vec<String>,
}

/// What `changes` leave of the files `wanted` keeps, `key` giving a name its project path (none: outside the project)
/// and `read` the text on disk (none: not there). Each section sees what the ones before it left. A file whose hunk
/// does not apply makes the whole patch the host's to refuse: none.
pub fn after(
    changes: &[(String, Change)],
    key: impl Fn(&str) -> Option<String>,
    wanted: impl Fn(&str) -> bool,
    mut read: impl FnMut(&str) -> Option<String>,
) -> Option<Left> {
    let mut left = Left::default();
    for (name, change) in changes {
        let from = key(name);
        match change {
            Change::Add(text) => left.texts.extend(from.map(|at| (at, text.clone()))),
            Change::Delete => left.texts.extend(from.map(|at| (at, String::new()))),
            Change::Update { hunks, to } => {
                let to = to.as_deref().and_then(&key);
                let Some(from) = from else {
                    left.unread.extend(to);
                    continue;
                };
                if !wanted(&from) && !to.as_deref().is_some_and(&wanted) {
                    continue;
                }
                let text = match left.texts.get(&from) {
                    Some(text) => text.clone(),
                    None => read(&from)?,
                };
                let text = applied(&text, hunks)?;
                if let Some(to) = to {
                    left.texts.insert(from, String::new());
                    left.texts.insert(to, text);
                } else {
                    left.texts.insert(from, text);
                }
            }
        }
    }
    left.texts.retain(|at, _| wanted(at));
    left.unread.retain(|at| wanted(at));
    Some(left)
}

/// `text` with `hunks` applied in order, each found at or after the one before it; none when one is not found. A line is
/// matched as Codex matches it: as it is, else without the space at its end, else without the space around it, else with
/// typographic marks read as the plain ones; a hunk of new lines alone goes where [`readings`] says.
fn applied(text: &str, hunks: &[Hunk]) -> Option<String> {
    let mut lines: Vec<String> = text.split('\n').map(str::to_string).collect();
    if lines.last().is_some_and(String::is_empty) {
        lines.pop();
    }
    let mut at = 0;
    for hunk in hunks {
        if let Some(after) = &hunk.after {
            at = find(&lines, std::slice::from_ref(after), at, false)? + 1;
        }
        if hunk.old.is_empty() {
            let start = if hunk.here { at } else { lines.len() };
            lines.splice(start..start, hunk.new.iter().cloned());
            if hunk.here {
                at += hunk.new.len();
            }
            continue;
        }
        let (mut old, mut new) = (&hunk.old[..], &hunk.new[..]);
        let mut found = find(&lines, old, at, hunk.end);
        if found.is_none() && old.last().is_some_and(String::is_empty) {
            old = &old[..old.len() - 1];
            new = new.strip_suffix(&[String::new()]).unwrap_or(new);
            found = find(&lines, old, at, hunk.end);
        }
        let start = found?;
        lines.splice(start..start + old.len(), new.iter().cloned());
        at = start + new.len();
    }
    lines.push(String::new());
    Some(lines.join("\n"))
}

/// Where `wanted` stands in `lines` from `from` on, tried at the end first with `end`: by the first way of reading a
/// line that finds it.
fn find(lines: &[String], wanted: &[String], from: usize, end: bool) -> Option<usize> {
    let last = lines.len().checked_sub(wanted.len())?;
    let from = if end { last } else { from };
    let ways: [fn(&str) -> String; 4] = [
        str::to_string,
        |line| line.trim_end().to_string(),
        |line| line.trim().to_string(),
        |line| line.trim().chars().map(plain_mark).collect(),
    ];
    ways.into_iter().find_map(|way| {
        let wanted: Vec<String> = wanted.iter().map(|line| way(line)).collect();
        (from..=last).find(|at| {
            let here = &lines[*at..*at + wanted.len()];
            here.iter()
                .zip(&wanted)
                .all(|(line, wanted)| way(line) == *wanted)
        })
    })
}

/// A typographic dash, quote or space as the plain one.
pub(super) fn plain_mark(c: char) -> char {
    match c {
        '\u{2010}'..='\u{2015}' | '\u{2212}' => '-',
        '\u{2018}'..='\u{201B}' => '\'',
        '\u{201C}'..='\u{201F}' => '"',
        '\u{00A0}' | '\u{2002}'..='\u{200A}' | '\u{202F}' | '\u{205F}' | '\u{3000}' => ' ',
        c => c,
    }
}

#[cfg(test)]
mod tests;
