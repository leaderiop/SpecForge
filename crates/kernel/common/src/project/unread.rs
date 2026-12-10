//! W204: what `specforge.json` holds that nothing reads.

use crate::{Diagnostic, codes};

/// W204 for each member of `config` (the parsed `content`) that an object the shipped schema closes does not declare
/// ([`crate::config_schema::undeclared`]: the one list of what the host reads, which the schema pin proves against
/// every reader), in file order, each at its key in `specforge.json`: its path and its name as `place` writes them (one
/// spelling, on one line, a credential's shape masked, every control character escaped), its value never quoted, and
/// the declared member it is closest to as the help. A member of `inference` names the form a kind's hint is read
/// from, `inference.kinds.<kind>`.
pub fn unread_members(content: &str, config: &serde_json::Value) -> Vec<Diagnostic> {
    let index = crate::json_span::index(content);
    let mut found: Vec<(usize, Diagnostic)> = crate::config_schema::undeclared(config)
        .into_iter()
        .map(|member| {
            let (name, parent) = member.path.split_last().expect("a member has a name");
            // The name is written as the path writes its last segment, so one name has one spelling in the line.
            let quoted = place(&[(name.as_str(), false)]);
            // Each segment of the path, and whether it is an array's item: the value it is written under says so,
            // as a member's name may be digits too.
            let mut under = Some(config);
            let segments: Vec<(&str, bool)> = member
                .path
                .iter()
                .map(|segment| {
                    let item = under.is_some_and(serde_json::Value::is_array);
                    under = under.and_then(|value| match item {
                        true => segment.parse::<usize>().ok().and_then(|at| value.get(at)),
                        false => value.get(segment.as_str()),
                    });
                    (segment.as_str(), item)
                })
                .collect();
            let (_, parent_segments) = segments.split_last().expect("a member has a name");
            let within = match parent.is_empty() {
                true => "the file".to_string(),
                false => format!("'{}'", place(parent_segments)),
            };
            let close = crate::find_close_match(name, member.known.iter().copied())
                .map(|close| format!("did you mean '{close}'?"));
            let help = if parent == ["inference"] {
                let hint = format!(
                    "a kind's inference hint is written under \"kinds\": '{}'",
                    place(&[("inference", false), ("kinds", false), (name.as_str(), false)])
                );
                match close {
                    Some(close) => format!("{close} {hint}"),
                    None => hint,
                }
            } else {
                close.unwrap_or_else(|| {
                    let known: Vec<String> =
                        member.known.iter().map(|known| format!("'{known}'")).collect();
                    format!("remove it; {within} reads {}", known.join(", "))
                })
            };
            let path: Vec<&str> = member.path.iter().map(String::as_str).collect();
            let key = index.locate(&path).and_then(|located| located.key.clone());
            let mut diagnostic = Diagnostic::new(
                codes::W204,
                format!(
                    "'{}' in specforge.json is not read: {within} declares no member '{quoted}', so it is ignored",
                    place(&segments)
                ),
            )
            .with_suggestion(help);
            if let Some(key) = &key {
                diagnostic = diagnostic
                    .with_span(crate::json_span::span(content, crate::PROJECT_FILE, key.clone()));
            }
            (key.map_or(usize::MAX, |key| key.start), diagnostic)
        })
        .collect();
    found.sort_by_key(|(at, _)| *at);
    found
        .into_iter()
        .map(|(_, diagnostic)| diagnostic)
        .collect()
}

/// A member's path as a message writes it: an array's item `[n]`, a member `.name` when its name is an identifier
/// (a letter or `_`, then letters, digits and `_`), else `["name"]` as a JSON document quotes it (one line, each
/// control and bidirectional character a `\u` escape), so a name of digits is no item and a name holding `.` is one
/// member. Each name is specforge.json's: a credential's shape in it is masked on its raw text, before it is quoted
/// (D-19), so the `n` of a `\n` or the hex of a `\u202e` never joins the token after it.
fn place(segments: &[(&str, bool)]) -> String {
    let mut place = String::new();
    for (segment, item) in segments {
        let identifier = segment.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
            && segment
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '_');
        let shown = crate::credential_shape::redacted(segment);
        if *item {
            place.push_str(&format!("[{segment}]"));
        } else if identifier {
            if !place.is_empty() {
                place.push('.');
            }
            place.push_str(&shown);
        } else {
            let quoted = crate::remedy::json_document(&*shown, false).expect("a string is JSON");
            place.push_str(&format!("[{quoted}]"));
        }
    }
    place
}
