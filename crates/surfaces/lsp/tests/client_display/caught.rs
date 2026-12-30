//! What the client says of a file it could not read. The error `vscode.workspace.fs` throws names the file's URI, which
//! holds the project's folder and its spec root, and `shown` lets both through: it escapes a text and knows no path.
//! So a `catch` of such a call reads of its error only which one it is: its `code`, and what it is an `instanceof`.

use super::ident;

/// The calls whose error names a file.
const FILE_CALLS: &str = "workspace.fs.";

/// Each other use of the error in the `catch` of a `try` of `code` that calls [`FILE_CALLS`], by its offset.
pub(super) fn file_errors(code: &str) -> Vec<usize> {
    let mut found = Vec::new();
    for (at, _) in code.match_indices("try") {
        let name = |at: usize| code.as_bytes().get(at).is_some_and(|&b| ident(b));
        if (at > 0 && name(at - 1)) || name(at + 3) {
            continue;
        }
        let Some((tried, end)) = block(code, at + 3, '{') else {
            continue;
        };
        let after = &code[end..];
        let Some(caught) = after.trim_start().strip_prefix("catch") else {
            continue;
        };
        // `catch {` names no error
        let Some((error, end)) = block(code, code.len() - caught.len(), '(') else {
            continue;
        };
        let error = error.split(':').next().unwrap_or_default().trim();
        let Some((body, end)) = block(code, end, '{') else {
            continue;
        };
        if error.is_empty() || !tried.contains(FILE_CALLS) {
            continue;
        }
        let start = end - 1 - body.len();
        for (n, _) in body.match_indices(error) {
            let (from, to) = (start + n, start + n + error.len());
            let rest = code[to..].trim_start();
            let which = rest.starts_with("instanceof ")
                || rest
                    .strip_prefix(".code")
                    .is_some_and(|rest| !rest.starts_with(|c| ident(c as u8)));
            // a member of another object, or a longer name, is not the error
            if !name(from - 1) && !code[..from].ends_with('.') && !name(to) && !which {
                found.push(from);
            }
        }
    }
    found
}

/// The inside of the bracket `open` that comes next in `code` from `at`, and the offset after its close.
fn block(code: &str, at: usize, open: char) -> Option<(&str, usize)> {
    let rest = code[at..].trim_start().strip_prefix(open)?;
    let from = code.len() - rest.len();
    let mut depth = 0i64;
    let closes = |c: char| {
        depth += match c {
            '(' | '[' | '{' => 1,
            ')' | ']' | '}' => -1,
            _ => 0,
        };
        depth < 0
    };
    let to = from + rest.find(closes)?;
    Some((&code[from..to], to + 1))
}

#[specforge_test_macros::test(requirement = "FEATURE-028")]
fn a_file_error_shows_which_it_is_and_not_its_text() {
    // Each text in the `catch` of a call that names a file: the first eight show the error, the others do not.
    let planted = |shows: &str| {
        format!(
            "import * as vscode from \"vscode\";\nasync function f(uri: vscode.Uri) {{\n  try {{\n    await \
             vscode.workspace.fs.stat(uri);\n  }} catch (e: unknown) {{\n    {shows}\n  }}\n}}\n"
        )
    };
    for raw in [
        "vscode.window.showErrorMessage(shown(`${e}`));",
        "vscode.window.showErrorMessage(shown(`Cannot check ${name}.spec: ${e}`));",
        "vscode.window.showErrorMessage(shown(e));",
        "vscode.window.showErrorMessage(shown(String(e)));",
        "vscode.window.showErrorMessage(shown((e as Error).message));",
        "vscode.window.showErrorMessage(shown(errorText(e)));",
        "const why = `${e}`; vscode.window.showErrorMessage(shown(why));",
        "vscode.window.showErrorMessage(shown(e.codeText));",
    ] {
        assert_eq!(
            super::violations("planted.ts", &planted(raw)),
            [
                "planted.ts:6: a file's error shows its text, which names the file's URI: show its `code`"
            ],
            "{raw}"
        );
    }
    for held in [
        "const code = e instanceof vscode.FileSystemError ? e.code : \"an unexpected error\";\n    \
         vscode.window.showErrorMessage(shown(`Cannot check ${name}.spec: ${code}`));",
        "if (!(e instanceof vscode.FileSystemError && e.code === \"FileNotFound\")) return;",
        "vscode.window.showErrorMessage(\"the text of e\"); // e",
        "here.e = there; vscode.window.showErrorMessage(shown(name));",
    ] {
        let found = super::violations("planted.ts", &planted(held));
        assert_eq!(found, [""; 0], "{held}");
    }
    // The error of another call holds no path of ours: the server's own words, which it held already.
    let server = "import * as vscode from \"vscode\";\ntry { await ask(); } catch (err) {\n  \
                  vscode.window.showErrorMessage(shown(errorText(err)));\n}\ntry { x(); } catch { y(); }\n";
    assert_eq!(super::violations("planted.ts", server), [""; 0]);
}
