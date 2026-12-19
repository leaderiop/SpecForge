//! A hover's markdown holds what it quotes inside its own markup (D-14): a value is a code span whose fence no
//! backtick in it can close, and no raw control or bidirectional character reaches the editor.

use serde_json::{Value, json};
use specforge_project::testing::{follower_extension, settings_extension};
use tower_lsp::lsp_types::{HoverContents, Position};

use crate::served::Served;
use crate::session::{Session, uri_of};

/// `@gsd/core` and its required peer.
const GSD: &[&str] = &["@specforge/checks", "@gsd/core"];

/// What a project writes that an editor must never act on: a bidirectional override, a C1 CSI, ESC, a backtick and a
/// line feed.
const HOSTILE: &str = "\u{202e}\u{9b}\u{1b}`\n";

/// Every string of `message` an editor shows or may show, with the member it is under: every one but under
/// `newText` (the text an edit writes into a file), `data` and `arguments` (handed back, never shown).
fn shown(message: &Value, member: &str, out: &mut Vec<(String, String)>) {
    match message {
        Value::String(text) => out.push((member.to_string(), text.clone())),
        Value::Array(items) => items.iter().for_each(|item| shown(item, member, out)),
        Value::Object(members) => {
            for (name, below) in members {
                if !matches!(name.as_str(), "newText" | "data" | "arguments") {
                    shown(below, name, out);
                }
            }
        }
        _ => {}
    }
}

/// `part`, markdown that [`specforge_lsp::display::text`] wrote, as it renders: `None` when a character markdown
/// reads as markup stands unescaped in it (it would open a span, emphasis, a link, raw HTML or a cell).
fn renders_as(part: &str) -> Option<String> {
    let mut out = String::new();
    let mut chars = part.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\\' => out.push(chars.next().filter(char::is_ascii_punctuation)?),
            '`' | '*' | '[' | ']' | '<' | '&' | '|' | '~' => return None,
            c => out.push(c),
        }
    }
    Some(out)
}

/// A control, C1 or bidirectional character an editor would act on.
pub fn acts(c: char) -> bool {
    c.is_control() && !matches!(c, '\n' | '\t')
        || matches!(
            c,
            '\u{61c}' | '\u{200e}' | '\u{200f}' | '\u{2028}' | '\u{2029}'
        )
        || ('\u{202a}'..='\u{202e}').contains(&c)
        || ('\u{2066}'..='\u{2069}').contains(&c)
}

/// The code span `line` opens right after `prefix`: its content, a space either side stripped when both are there
/// (CommonMark), or `None` when it does not close on the line.
pub fn span_after(line: &str, prefix: &str) -> Option<String> {
    let rest = line.split_once(prefix)?.1;
    let fence = rest.chars().take_while(|c| *c == '`').count();
    if fence == 0 {
        return None;
    }
    let body = &rest[fence..];
    let mut at = 0;
    while let Some(found) = body[at..].find('`') {
        let start = at + found;
        let run = body[start..].chars().take_while(|c| *c == '`').count();
        if run == fence {
            let inner = &body[..start];
            let stripped = inner
                .strip_prefix(' ')
                .and_then(|i| i.strip_suffix(' '))
                .filter(|i| !i.trim().is_empty());
            return Some(stripped.unwrap_or(inner).to_string());
        }
        at = start + run;
    }
    None
}

#[specforge_test_macros::test(requirement = "FEATURE-028")]
fn a_setting_s_value_stays_inside_its_code_span_and_is_shown_escaped() {
    let text = "{\n  \"settings\": {\n    \"@t/s\": {\n      \"notes\": \"a\\u202e\\u009b`b\\u001b|\\nc\"\n    }\n  }\n}\n";
    let mut served = Served::new(&[("a.spec", "gadget w \"W\" {}\n")])
        .extension("@t/s", |c| *c = settings_extension())
        .extension("@t/f", |c| *c = follower_extension())
        .open(&["a.spec"]);
    let uri = served.uri("specforge.json");
    served.open_document(&uri, text);
    let state = served.state();
    let shown = match specforge_lsp::answers::hover(&state, &uri, Position::new(3, 9))
        .unwrap()
        .contents
    {
        HoverContents::Markup(m) => m.value,
        other => panic!("{other:?}"),
    };
    assert!(!shown.chars().any(acts), "a raw character: {shown:?}");
    let line = shown
        .lines()
        .find(|l| l.starts_with("value: "))
        .unwrap_or_else(|| panic!("{shown}"));
    assert_eq!(
        span_after(line, "value: ").as_deref(),
        Some("\"a\\u{202e}\\u{9b}`b\\u001b|\\nc\""),
        "{shown}"
    );
}

/// A guest's description and a field's in a hover render as written and reach no further: a code span it closes is
/// kept, an open backtick, emphasis, a link, raw HTML, a heading or a list item it writes is escaped, and every
/// character an editor acts on is shown as its escape once the answer is held ([`specforge_lsp::display::Shown`]).
#[specforge_test_macros::test(requirement = "FEATURE-049")]
fn a_guest_s_description_renders_as_written_inside_its_own_hover() {
    let description = "Use `verify` here, an open ` tick, *em*, [l](u) <b>\n# Heading\n- item";
    let served = Served::new(&[("main.spec", "gadget g1 \"G | `x`\" {\n  note \"n`*\"\n}\n")])
        .extension("@t/h", move |c| {
            c.kind("gadget", |k| {
                k.keyword("gadget").description(description);
                k.field("note", |f| {
                    f.field_type(specforge_extension_sdk::prelude::FieldType::String)
                        .description("A `note` *x*\n> quoted");
                });
            });
        })
        .open(&["main.spec"]);
    let entity = served.hover_on("main.spec", "g1").expect("a hover on g1");
    assert!(
        entity.starts_with(
            // The registry holds a guest's text read through the data door (D-32(2)): its line feeds are shown as
            // `\u{a}`.
            "**gadget** `g1` — G \\| \\`x\\`\n\nUse `verify` here, an open \\` tick, \\*em\\*, \\[l\\](u) \\<b>\
             \\\\u{a}# Heading\\\\u{a}- item\n*@t/h*"
        ),
        "{entity}"
    );
    assert!(entity.contains("- `note` = \"n\\`\\*\""), "{entity}");
    let field = served.hover("main.spec", 1, 3).expect("a hover on note");
    assert!(
        field.contains("A `note` \\*x\\*\\\\u{a}> quoted"),
        "{field}"
    );
}

/// The guard (D-14): a session over a project whose file name, specforge.json member names and setting value hold
/// U+202E, U+009B, ESC, a backtick and a line feed, and whose `.spec` titles and values hold every character markdown
/// reads as markup. Every text of every answer and notification the editor is handed (hovers over every character of
/// both files, completions, symbols, lenses, code actions, published diagnostics, progress and log) holds no raw
/// control or bidirectional character; the setting's hover keeps its value inside its code span, and an entity's hover
/// renders its title as written.
#[specforge_test_macros::test(requirement = "FEATURE-028")]
#[tokio::test]
async fn no_text_the_editor_is_handed_holds_a_raw_control_or_bidirectional_character() {
    let dir = tempfile::TempDir::new().unwrap();
    let value = format!("a{HOSTILE}b|");
    let config = json!({
        "name": "t",
        "version": "0.1.0",
        "extensions": GSD,
        "settings": {"@gsd/core": {"external_job.artifact_dir": value}},
        format!("z{HOSTILE}"): 1,
        "inference": {format!("decision{HOSTILE}"): "x"},
    });
    let config_text = serde_json::to_string_pretty(&config).unwrap();
    std::fs::write(dir.path().join("specforge.json"), &config_text).unwrap();
    let title = "M ` *x* _y_ [l](u) <b> & | ~~s~~ # 1. -";
    let file = format!("h{HOSTILE}.spec");
    let spec = format!(
        "milestone v1.0 \"{title}\" {{\n}}\nrequirement AUTH-01 \"Log ` in\" {{\n  text \"a ` b | c *d*\"\n  \
         category \"Auth\"\n  tier v1\n}}\nphase 01 \"Login\" {{\n  milestone v1.0\n  slug \"login\"\n  goal \"g\"\n  \
         requirements [AUTH-01, GHOST]\n  success_criteria [\"a`\", \"b|\"]\n}}\n"
    );
    std::fs::write(dir.path().join(&file), &spec).unwrap();

    let root = dir.path().to_str().unwrap();
    let (mut client, _) = Session::launch(Some(root), json!({})).await;
    client
        .notification("$/progress", |p| p["value"]["kind"] == "end")
        .await
        .expect("workspace indexing never ended");
    let spec_uri = uri_of(&dir.path().join(&file));
    let config_uri = uri_of(&dir.path().join("specforge.json"));
    client.did_open(&spec_uri, "specforge", &spec).await;
    client.did_open(&config_uri, "json", &config_text).await;
    let config_published = client
        .notification("textDocument/publishDiagnostics", |p| {
            p["uri"] == config_uri.as_str()
                && p["diagnostics"].as_array().is_some_and(|d| {
                    d.iter()
                        .any(|d| d["code"].as_str().is_some_and(|c| c.ends_with("W204")))
                })
        })
        .await
        .expect("W204 is published on specforge.json");

    let mut answers: Vec<Value> = vec![json!({"params": config_published})];
    let mut hovers: Vec<String> = Vec::new();
    for (uri, text) in [
        (&spec_uri, spec.as_str()),
        (&config_uri, config_text.as_str()),
    ] {
        for (line, written) in text.lines().enumerate() {
            let width = written.encode_utf16().count() as u32;
            for character in 0..=width {
                let hover = client.hover(uri, line as u32, character).await;
                if let Some(markdown) = hover["result"]["contents"]["value"].as_str() {
                    hovers.push(markdown.to_string());
                }
                answers.push(hover);
            }
            answers.push(client.completion(uri, line as u32, width).await);
        }
        answers.push(client.document_symbol(uri).await);
        answers.push(
            client
                .request(
                    "textDocument/codeLens",
                    json!({"textDocument": {"uri": uri}}),
                )
                .await,
        );
        let last = text.lines().count() as u32;
        answers.push(client.code_action(uri, 0, 0, last, 0).await);
    }
    answers.push(client.workspace_symbol("").await);
    answers.extend(client.kept());

    let mut texts = Vec::new();
    for answer in &answers {
        shown(answer, "", &mut texts);
    }
    let raw: Vec<&(String, String)> = texts.iter().filter(|(_, t)| t.chars().any(acts)).collect();
    assert!(raw.is_empty(), "a raw character the editor shows: {raw:?}");
    // What the project wrote reached the editor: the W204 names, the setting's value, the file's name.
    let all: String = texts.iter().map(|(_, t)| t.as_str()).collect();
    for written in [
        "z\\u202e\\u009b\\u001b`\\n",
        "decision\\u202e",
        "a\\u{202e}\\u{9b}\\u001b`",
    ] {
        assert!(all.contains(written), "{written} never shown");
    }

    // The setting's hover: its value whole inside its code span.
    let setting = hovers
        .iter()
        .find(|h| {
            h.starts_with("**external\\_job.artifact\\_dir**") || h.contains("artifact_dir**")
        })
        .unwrap_or_else(|| panic!("no hover on the setting: {hovers:#?}"));
    let line = setting.lines().find(|l| l.starts_with("value: ")).unwrap();
    assert_eq!(
        span_after(line, "value: ").as_deref(),
        Some("\"a\\u{202e}\\u{9b}\\u001b`\\nb|\""),
        "{setting}"
    );
    // The milestone's hover: its id in its span, its title rendered as written, opening nothing.
    let milestone = hovers
        .iter()
        .find(|h| h.starts_with("**milestone**"))
        .unwrap_or_else(|| panic!("no hover on the milestone: {hovers:#?}"));
    let header = milestone.lines().next().unwrap();
    assert_eq!(
        span_after(header, "**milestone** ").as_deref(),
        Some("v1.0")
    );
    let (_, written) = header.split_once(" — ").unwrap();
    assert_eq!(renders_as(written).as_deref(), Some(title), "{header}");
    // Every hover's code spans close on their line.
    for hover in &hovers {
        for line in hover.lines() {
            let unescaped_runs = line
                .split('\\')
                .enumerate()
                .map(|(i, part)| {
                    if i == 0 {
                        part
                    } else {
                        part.get(1..).unwrap_or("")
                    }
                })
                .collect::<String>();
            let mut runs: Vec<usize> = Vec::new();
            let mut chars = unescaped_runs.chars().peekable();
            while let Some(c) = chars.next() {
                if c == '`' {
                    let mut n = 1;
                    while chars.peek() == Some(&'`') {
                        chars.next();
                        n += 1;
                    }
                    match runs.iter().position(|open| *open == n) {
                        Some(at) => {
                            runs.truncate(at);
                        }
                        None => runs.push(n),
                    }
                }
            }
            assert!(
                runs.is_empty() || line.starts_with("```"),
                "an unclosed span: {line:?} in {hover}"
            );
        }
    }
}
