//! A workflow and the step files its text names: the text an orchestrator reads for one run of it.

/// `(path, text)` of the embedded workflow `path`, then of every embedded step file under its `<stem>/steps/` that its
/// text names, in the order first named.
pub fn with_steps(path: &str) -> Vec<(String, String)> {
    let text = gsd_core::prompts::asset(path).unwrap_or_else(|| panic!("{path} is not embedded"));
    let dir = path.trim_end_matches(".md");
    let stem = dir.rsplit('/').next().expect("a file name");
    let marker = format!("{stem}/steps/");
    let mut out = vec![(path.to_string(), text.to_string())];
    for (at, _) in text.match_indices(&marker) {
        let name: String = text[at + marker.len()..]
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
            .collect();
        let Some(name) = name
            .split_inclusive(".md")
            .next()
            .filter(|n| n.ends_with(".md"))
        else {
            continue;
        };
        let step = format!("{dir}/steps/{name}");
        if out.iter().all(|(p, _)| *p != step) {
            let body = gsd_core::prompts::asset(&step)
                .unwrap_or_else(|| panic!("{path} names {step}, which is not embedded"));
            out.push((step, body.to_string()));
        }
    }
    out
}
