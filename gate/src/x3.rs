//! X3 (ADR 0394 D11): the (file, extension) pairs over the tracked tree where a text file still names one of the seven
//! retired extensions. Pure functions the `x3` check calls; each is tested on literal input.

use std::collections::BTreeSet;

use crate::change_set::Pattern;

/// The seven retired extensions, in ADR 0394's order.
pub(crate) const RETIRED: [&str; 7] = [
    "software",
    "governance",
    "formal",
    "product",
    "testing",
    "cargo-test",
    "vitest",
];

/// The name form: `@specforge/<name>`.
pub(crate) const NAME_FORM: &str = "@specforge/";

/// The path form: `extensions/<name>`.
pub(crate) const PATH_FORM: &str = "extensions/";

/// A file holding a NUL byte in its first this many bytes is binary and never counts, what `git grep -I` does (git's
/// `buffer_is_binary`).
pub(crate) const BINARY_PROBE: usize = 8_000;

/// The paths X3 does not count, each with its reason, in [`Pattern`] syntax (ADR 0394 D11). A new entry is a reviewed
/// edit here, never a fix; the log prints each entry with the number of files holding a hit that it removes.
pub(crate) const EXCLUDED: &[(&str, &str)] = &[
    (
        "docs/adr/**",
        "the ADRs record the retirement's history (ADR 0394 D11)",
    ),
    ("docs/research/**", "research notes (ADR 0394 D11)"),
    (
        "spec/research/**",
        "the self-spec's research notes (ADR 0394 D11)",
    ),
    (
        "fixtures/old-spec/**",
        "the frozen pre-swap spec, text only (ADR 0394 D3, D11)",
    ),
    (
        "**/CHANGELOG*/**",
        "a path any segment of which starts with CHANGELOG, a root changelog included: ADR 0394 D11's \
         `**/CHANGELOG*`, whose `*` spans `/`, and its prose (ADR 0397 D3)",
    ),
    (
        "evaluation/gsd-ab/**",
        "the A/B protocol stays at gsd-core 1.19.0 (ADR 0394 D11)",
    ),
    (
        "gate/src/x3/tests.rs",
        "this check's literal tests, which name the seven (ADR 0394 D11)",
    ),
];

/// The path the negative control adds to the tracked list, outside every exclusion: its bytes are a plant's line,
/// served by the control's read closure alone, so no file of the tree can break the control and nothing is written.
pub(crate) const CONTROL_FILE: &str = "x3-negative-control.md";

/// Which form a hit names its extension by.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Form {
    Name,
    Path,
}

/// One occurrence of a retired name: its file, its line (from 1), the extension and the form.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Hit {
    pub file: String,
    pub line: usize,
    pub extension: &'static str,
    pub form: Form,
}

/// X3 over a tree: the hits outside every exclusion, and each [`EXCLUDED`] pattern with the number of files under it
/// that hold at least one hit.
pub(crate) struct Count {
    pub hits: Vec<Hit>,
    pub excluded: Vec<(&'static str, usize)>,
}

impl Count {
    /// The distinct (file, extension) pairs of the hits, sorted: X3 is their number.
    pub(crate) fn pairs(&self) -> Vec<(&str, &'static str)> {
        let pairs: BTreeSet<(&str, &'static str)> = self
            .hits
            .iter()
            .map(|hit| (hit.file.as_str(), hit.extension))
            .collect();
        pairs.into_iter().collect()
    }
}

/// The first [`EXCLUDED`] pattern `path` falls under.
pub(crate) fn excluded_by(path: &str) -> Option<&'static str> {
    EXCLUDED
        .iter()
        .map(|(pattern, _)| *pattern)
        .find(|pattern| Pattern(pattern).matches(path))
}

/// Whether `bytes` hold a NUL in their first [`BINARY_PROBE`] bytes.
pub(crate) fn is_binary(bytes: &[u8]) -> bool {
    bytes[..bytes.len().min(BINARY_PROBE)].contains(&0)
}

/// The forms a hit is looked for by, each with its prefix.
const FORMS: [(&str, Form); 2] = [(NAME_FORM, Form::Name), (PATH_FORM, Form::Path)];

/// Every hit of `file`'s bytes, none for a binary file. Lines split on `\n`, numbered from 1. At every occurrence of a
/// form, the rest of the line must start with one of [`RETIRED`] followed by the line's end or a byte outside
/// `[A-Za-z0-9_-]` (a `\r` ends a name, so a CRLF file counts); each occurrence is judged on its own.
pub(crate) fn hits_in(file: &str, bytes: &[u8]) -> Vec<Hit> {
    if is_binary(bytes) {
        return Vec::new();
    }
    // One pass over the bytes, a `\n` counting the line: no form or name holds one, and a `\n` after a name is a
    // delimiter, so judging the rest of the file is judging the rest of the line. A plain index loop, since the gate
    // runs unoptimised and reads the tree four times per run.
    let first = FORMS.map(|(prefix, _)| prefix.as_bytes()[0]);
    let mut hits = Vec::new();
    let mut line = 1;
    let mut at = 0;
    while at < bytes.len() {
        let byte = bytes[at];
        if byte == b'\n' {
            line += 1;
        } else if first.contains(&byte) {
            for (prefix, form) in FORMS {
                let Some(after) = bytes[at..].strip_prefix(prefix.as_bytes()) else {
                    continue;
                };
                if let Some(extension) = retired_at(after) {
                    hits.push(Hit {
                        file: file.to_string(),
                        line,
                        extension,
                        form,
                    });
                }
            }
        }
        at += 1;
    }
    hits
}

/// The retired name `text` starts with, when the line ends right after it or a byte that cannot continue a name does.
fn retired_at(text: &[u8]) -> Option<&'static str> {
    RETIRED.into_iter().find(|name| {
        text.strip_prefix(name.as_bytes())
            .is_some_and(|after| after.first().is_none_or(|b| !continues_a_name(*b)))
    })
}

/// `[A-Za-z0-9_-]`: a byte that continues a name.
fn continues_a_name(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-'
}

/// X3 over `tracked`, each read by `read` (a None is skipped). An excluded file's hits count for its [`EXCLUDED`]
/// entry, never for X3.
pub(crate) fn count(tracked: &[String], read: impl Fn(&str) -> Option<Vec<u8>>) -> Count {
    let mut excluded: Vec<(&'static str, usize)> =
        EXCLUDED.iter().map(|(pattern, _)| (*pattern, 0)).collect();
    let mut hits = Vec::new();
    for path in tracked {
        let Some(bytes) = read(path) else { continue };
        let found = hits_in(path, &bytes);
        if found.is_empty() {
            continue;
        }
        match excluded_by(path) {
            Some(pattern) => {
                if let Some(entry) = excluded.iter_mut().find(|(p, _)| *p == pattern) {
                    entry.1 += 1;
                }
            }
            None => hits.extend(found),
        }
    }
    Count { hits, excluded }
}

/// `X3 = n (f files; name form p pairs, path form adds q)` (n distinct pairs in f distinct files, p the pairs a
/// name-form hit gives, q the pairs only a path-form hit gives), then each distinct `file:line extension`, sorted, then
/// one `excluded <pattern>: <k> file(s) with a hit (<reason>)` per [`EXCLUDED`] entry.
pub(crate) fn lines(count: &Count) -> Vec<String> {
    let pairs = count.pairs();
    let files: BTreeSet<&str> = pairs.iter().map(|(file, _)| *file).collect();
    let named: BTreeSet<(&str, &str)> = count
        .hits
        .iter()
        .filter(|hit| hit.form == Form::Name)
        .map(|hit| (hit.file.as_str(), hit.extension))
        .collect();
    let at: BTreeSet<(&str, usize, &str)> = count
        .hits
        .iter()
        .map(|hit| (hit.file.as_str(), hit.line, hit.extension))
        .collect();
    let head = format!(
        "X3 = {} ({} files; name form {} pairs, path form adds {})",
        pairs.len(),
        files.len(),
        named.len(),
        pairs.len() - named.len()
    );
    let reasons = EXCLUDED.iter().map(|(_, reason)| *reason);
    std::iter::once(head)
        .chain(
            at.into_iter()
                .map(|(file, line, extension)| format!("{file}:{line} {extension}")),
        )
        .chain(
            count
                .excluded
                .iter()
                .zip(reasons)
                .map(|((pattern, files), reason)| {
                    format!("excluded {pattern}: {files} file(s) with a hit ({reason})")
                }),
        )
        .collect()
}

/// How many pairs [`verdict`]'s error names; the log lists them all.
pub(crate) const PAIRS_NAMED: usize = 10;

/// Ok at X3 = 0. Otherwise `X3 = n: ` and the first [`PAIRS_NAMED`] pairs as `file (extension)`, with how many more
/// there are.
pub(crate) fn verdict(count: &Count) -> Result<(), String> {
    let pairs = count.pairs();
    if pairs.is_empty() {
        return Ok(());
    }
    let named = pairs
        .iter()
        .take(PAIRS_NAMED)
        .map(|(file, extension)| format!("{file} ({extension})"))
        .collect::<Vec<_>>()
        .join(", ");
    let more = pairs.len().saturating_sub(PAIRS_NAMED);
    Err(if more == 0 {
        format!("X3 = {}: {named}", pairs.len())
    } else {
        format!(
            "X3 = {}: {named}, and {more} more (the log lists all)",
            pairs.len()
        )
    })
}

/// The negative control's plants (ADR 0394 D11, as ADR 0393 D8's for X2): a label and the line [`CONTROL_FILE`] holds,
/// built here from the constants so no tracked file holds an old name for it. Each name is followed by a delimiter or
/// the line's end: the name form alone, the path form alone, then both forms on one line (one pair).
pub(crate) fn plants() -> Vec<(&'static str, String)> {
    let name = RETIRED[0];
    vec![
        ("name form", format!("{NAME_FORM}{name}")),
        ("path form", format!("{PATH_FORM}{name}/")),
        (
            "both forms on one line",
            format!("{NAME_FORM}{name} {PATH_FORM}{name}/"),
        ),
    ]
}

/// `negative control passed: <form>` when `planted`, the count of the tree with one plant, reads exactly `real`'s pairs
/// plus ([`CONTROL_FILE`], the first of [`RETIRED`]); else an error naming the form, both counts and the pairs missing
/// from or added to that set.
pub(crate) fn control_verdict(form: &str, planted: &Count, real: &Count) -> Result<String, String> {
    let want: BTreeSet<(&str, &str)> = real
        .pairs()
        .into_iter()
        .chain([(CONTROL_FILE, RETIRED[0])])
        .collect();
    let have: BTreeSet<(&str, &str)> = planted.pairs().into_iter().collect();
    if have == want {
        return Ok(format!("negative control passed: {form}"));
    }
    let named = |pairs: Vec<&(&str, &str)>| {
        pairs
            .iter()
            .take(PAIRS_NAMED)
            .map(|(file, extension)| format!("{file} ({extension})"))
            .collect::<Vec<_>>()
            .join(", ")
    };
    Err(format!(
        "negative control failed: {form}: the planted tree reads X3 = {}, not the real {} plus {CONTROL_FILE} ({}); \
         missing: [{}]; added: [{}]",
        have.len(),
        real.pairs().len(),
        RETIRED[0],
        named(want.difference(&have).collect()),
        named(have.difference(&want).collect()),
    ))
}

/// The negative control (ADR 0397 D5): for each of [`plants`], the same [`count`] over `tracked` plus [`CONTROL_FILE`],
/// whose bytes are the plant's line while every tracked path's are `read`'s, judged by [`control_verdict`] against
/// `real`. Nothing is written: the planted file exists only in the read closure. A tracked [`CONTROL_FILE`] is an
/// error, since the plant would then hide that file's own bytes.
pub(crate) fn control(
    tracked: &[String],
    read: impl Fn(&str) -> Option<Vec<u8>>,
    real: &Count,
) -> Vec<Result<String, String>> {
    if tracked.iter().any(|path| path == CONTROL_FILE) {
        return vec![Err(format!(
            "negative control: {CONTROL_FILE} is tracked, so the planted file would hide its bytes; rename it or \
             change x3::CONTROL_FILE"
        ))];
    }
    let listed: Vec<String> = tracked
        .iter()
        .cloned()
        .chain([CONTROL_FILE.to_string()])
        .collect();
    plants()
        .into_iter()
        .map(|(form, plant)| {
            let bytes = format!("{plant}\n").into_bytes();
            let planted = count(&listed, |path| {
                if path == CONTROL_FILE {
                    Some(bytes.clone())
                } else {
                    read(path)
                }
            });
            control_verdict(form, &planted, real)
        })
        .collect()
}

/// The row's run over `tracked`, each read by `read` (ADR 0397 D4, D5): the real count first, whose [`lines`] open the
/// log, then [`control`]'s line per plant. The error is [`verdict`]'s for a real hit, then each control failure,
/// joined by `; `.
pub(crate) fn judge(
    tracked: &[String],
    read: impl Fn(&str) -> Option<Vec<u8>>,
) -> (Vec<String>, Result<(), String>) {
    let real = count(tracked, &read);
    let mut log = lines(&real);
    let mut failures: Vec<String> = verdict(&real).err().into_iter().collect();
    for outcome in control(tracked, &read, &real) {
        match outcome {
            Ok(line) => log.push(line),
            Err(failure) => {
                log.push(failure.clone());
                failures.push(failure);
            }
        }
    }
    let result = if failures.is_empty() {
        Ok(())
    } else {
        Err(failures.join("; "))
    };
    (log, result)
}

#[cfg(test)]
mod tests;
