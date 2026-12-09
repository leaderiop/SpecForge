//! W204: what `specforge.json` holds that nothing reads.

use crate::{Diagnostic, codes};

/// W204 for each member of `config` (the parsed `content`) that an object the shipped schema closes does not declare
/// ([`crate::config_schema::undeclared`]: the one list of what the host reads, which the schema pin proves against
/// every reader), in file order, each at its key in `specforge.json`: its name on one line, every control character
/// escaped, its value never quoted, and the declared member it is closest to as the help. A member of `inference`
/// names the form a kind's hint is read from, `inference.kinds.<kind>`.
pub fn unread_members(content: &str, config: &serde_json::Value) -> Vec<Diagnostic> {
    let index = crate::json_span::index(content);
    let mut found: Vec<(usize, Diagnostic)> = crate::config_schema::undeclared(config)
        .into_iter()
        .map(|member| {
            let (name, parent) = member.path.split_last().expect("a member has a name");
            // A name as a message quotes it: on one line, every control character escaped (a decoded `\n` forges
            // none), as E086 quotes a settings key.
            let quoted = crate::remedy::printable(name);
            let place = |segments: &[String]| {
                segments.iter().fold(String::new(), |mut place, segment| {
                    if segment.parse::<usize>().is_ok() {
                        place.push_str(&format!("[{segment}]"));
                    } else {
                        if !place.is_empty() {
                            place.push('.');
                        }
                        place.push_str(&crate::remedy::printable(segment));
                    }
                    place
                })
            };
            let within = match parent.is_empty() {
                true => "the file".to_string(),
                false => format!("'{}'", place(parent)),
            };
            let close = crate::find_close_match(name, member.known.iter().copied())
                .map(|close| format!("did you mean '{close}'?"));
            let help = if parent == ["inference"] {
                let hint = format!(
                    "a kind's inference hint is written under \"kinds\": '{}'",
                    place(&["inference".into(), "kinds".into(), name.clone()])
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
                    place(&member.path)
                ),
            )
            .with_suggestion(help);
            if let Some(key) = &key {
                diagnostic = diagnostic
                    .with_span(crate::json_span::span(content, crate::PROJECT_FILE, key.clone()));
            }
            (
                key.map_or(usize::MAX, |key| key.start),
                diagnostic.with_credentials_redacted(),
            )
        })
        .collect();
    found.sort_by_key(|(at, _)| *at);
    found
        .into_iter()
        .map(|(_, diagnostic)| diagnostic)
        .collect()
}
