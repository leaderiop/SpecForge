//! How the server ends, and what it asks of an editor: it ends when the editor says `exit` or closes its input, whatever
//! the editor left unanswered, and asks nothing the editor did not declare that it takes.

use std::io::Write as _;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use serde_json::json;
use specforge_lsp::ClientSupport;
use tempfile::TempDir;

use crate::recorder::Sent;
use crate::served::Served;
use crate::session::{Session, uri_of};

const SOON: Duration = Duration::from_secs(20);
const DANGLING: &str = "behavior login \"Login\" {\n  invariants [session_limit]\n}\n";

fn project() -> TempDir {
    let dir = TempDir::new().unwrap();
    let config = r#"{"name":"t","version":"0.1.0","extensions":[]}"#;
    std::fs::write(dir.path().join("specforge.json"), config).unwrap();
    std::fs::write(dir.path().join("a.spec"), DANGLING).unwrap();
    dir
}

#[tokio::test]
async fn the_server_ends_with_its_editor_whatever_was_left_unanswered() {
    for (answers, says_exit, closed) in [
        (true, true, false),
        (true, false, true),
        (false, true, false),
        (false, true, true),
        (false, false, true),
    ] {
        let dir = project();
        let mut client = Session::spawn();
        if !answers {
            client = client.silent();
        }
        client.initialize(dir.path().to_str()).await;
        client.initialized().await;
        client
            .notification("client/registerCapability", |_| true)
            .await
            .expect("an editor that takes watchers is asked to watch");
        // Queued behind the opening, which waits for the answer.
        client
            .did_open(&uri_of(&dir.path().join("a.spec")), "specforge", DANGLING)
            .await;
        if says_exit {
            client.shutdown().await;
            client.notify("exit", json!(null)).await;
        }
        assert!(
            client.ends_within(SOON, closed).await,
            "answers {answers}, exit {says_exit}, input closed {closed}"
        );
    }
}

/// An editor may open every file of a project before it answers what the server asked it: the answer is read behind them.
#[tokio::test]
async fn many_files_opened_before_the_editor_answers_are_all_checked() {
    let dir = project();
    let files: Vec<(std::path::PathBuf, String)> = (0..300)
        .map(|i| {
            let text = format!("behavior b{i} \"B\" {{\n  invariants [none{i}]\n}}\n");
            (dir.path().join(format!("f{i}.spec")), text)
        })
        .collect();
    for (path, text) in &files {
        std::fs::write(path, text).unwrap();
    }
    let mut client = Session::spawn();
    client.initialize(dir.path().to_str()).await;
    client.initialized().await;
    for (path, text) in &files {
        client.did_open(&uri_of(path), "specforge", text).await;
    }
    let last = uri_of(&files[files.len() - 1].0);
    let published = client
        .notification_within("textDocument/publishDiagnostics", SOON, |p| {
            p["uri"] == last && p["diagnostics"][0]["code"] == "E003"
        })
        .await;
    assert!(published.is_some(), "the last file opened is checked");
    client.shutdown().await;
    client.notify("exit", json!(null)).await;
    assert!(client.ends_within(SOON, false).await);
}

#[tokio::test]
async fn an_editor_that_declares_neither_is_asked_nothing_and_shown_its_diagnostics() {
    let dir = project();
    let mut client = Session::spawn().silent();
    let nothing = json!({
        "workspace": {"didChangeWatchedFiles": {"dynamicRegistration": false}},
        "window": {"workDoneProgress": false},
    });
    client.initialize_with(dir.path().to_str(), nothing).await;
    client.initialized().await;
    let seen = client
        .messages_until(SOON, |m| {
            m["method"] == "textDocument/publishDiagnostics"
                && m["params"]["diagnostics"][0]["code"] == "E003"
        })
        .await
        .expect("the project's diagnostics are published");
    for message in seen {
        assert!(message.get("id").is_none(), "asked: {message}");
        assert_ne!(message["method"], "$/progress", "{message}");
    }
}

#[test]
fn a_reaction_watches_and_reports_progress_only_for_a_client_that_takes_them() {
    let open = |support| {
        let served = Served::new(&[("a.spec", DANGLING)]).exactly(support);
        served.open(&[]).opening().to_vec()
    };
    let none = open(ClientSupport::default());
    let watched = open(ClientSupport {
        watched_files: true,
        ..ClientSupport::default()
    });
    let shown = open(ClientSupport {
        work_done: true,
        ..ClientSupport::default()
    });
    let counts = |sent: &[Sent]| {
        let of = |wanted: fn(&Sent) -> bool| sent.iter().filter(|s| wanted(s)).count();
        (
            of(|s| matches!(s, Sent::Watched { .. })),
            of(|s| matches!(s, Sent::Progress(_))),
        )
    };
    assert_eq!(counts(&none), (0, 0), "{none:?}");
    assert_eq!(counts(&watched), (2, 0), "{watched:?}");
    assert_eq!(counts(&shown), (0, 2), "{shown:?}");
}

/// What only the process can show: nothing of its runtime waits for the input the editor keeps open, and its exit code is
/// the protocol's, 0 after a `shutdown` and 1 for an `exit` without one (D-37(7)).
#[test]
fn the_process_ends_at_exit_with_its_input_open_and_says_whether_it_was_shut_down() {
    const OPENED: &str =
        r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"capabilities":{}}}"#;
    const SHUT: &str = r#"{"jsonrpc":"2.0","id":2,"method":"shutdown"}"#;
    const NO_REQUEST: &str = r#"{"jsonrpc":"2.0","method":"shutdown"}"#;
    const EXIT: &str = r#"{"jsonrpc":"2.0","method":"exit"}"#;
    for (said, closed, code) in [
        (&[OPENED, SHUT, EXIT][..], false, 0),
        (&[OPENED, EXIT], false, 1),
        (&[EXIT], false, 1),
        (&[OPENED, NO_REQUEST, EXIT], false, 1),
        (&[OPENED, EXIT, SHUT], false, 1),
        (&[OPENED, SHUT], true, 0),
        (&[OPENED], true, 0),
    ] {
        let mut server = Command::new(env!("CARGO_BIN_EXE_specforge-lsp"))
            .env_clear()
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let mut input = server.stdin.take().unwrap();
        let frames: String = (said.iter())
            .map(|body| format!("Content-Length: {}\r\n\r\n{body}", body.len()))
            .collect();
        input.write_all(frames.as_bytes()).unwrap();
        input.flush().unwrap();
        let open = (!closed).then_some(input);
        let started = Instant::now();
        let ended = loop {
            match server.try_wait().unwrap() {
                Some(status) => break status.code(),
                None if started.elapsed() > SOON => {
                    server.kill().unwrap();
                    server.wait().unwrap();
                    break None;
                }
                None => std::thread::sleep(Duration::from_millis(20)),
            }
        };
        assert_eq!(ended, Some(code), "{said:?}, input closed {closed}");
        drop(open);
    }
}
