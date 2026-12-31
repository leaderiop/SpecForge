//! A key behind another writer's escape is masked where a person reads it (D-27(2)): serde's Debug of a lock's
//! value (`invalid type: string "\tghp_…"`), the `@gsd/core` guest's `escape_debug` of a criterion, and a picked JSON
//! value written on a terminal each hold `\t` right before the key, whose `t` would join it; the display door reads
//! the escape as a boundary, so the key is `‹masked›` in every line, human and JSON, CLI and MCP.

use crate::support::mcp_process::{initialize, request};
use crate::support::{Cli, TestProject};
use specforge_test_macros::test as specforge_test;
use std::fs;

/// A GitHub classic token: `ghp_` and 36 letters and digits.
const KEY: &str = "ghp_SERDEu8jzPde0IgxLd6GncfBAepfJBd0Kh8o";

/// `text` shows no key and shows its mask.
fn masked(what: &str, text: &str) {
    assert!(
        !text.contains(KEY) && text.contains("‹masked›"),
        "{what}: {text}"
    );
}

/// A lock whose `lockfile_version` is a string holding a tab and a key: serde names it with Debug's escape.
#[specforge_test(requirement = "FEATURE-017")]
fn a_lock_value_serde_quotes_is_masked_in_doctor_remove_update_and_mcp() {
    let project = TestProject::new().file(
        "specforge.lock",
        format!(r#"{{"lockfile_version": "\t{KEY}", "entries": []}}"#),
    );
    let cli = Cli::on(&project);
    for args in [
        &["doctor"][..],
        &["doctor", "--format", "json"],
        &["remove", "@a/b"],
        &["remove", "@a/b", "--format", "json"],
        &["update"],
        &["update", "--format", "json"],
    ] {
        let run = cli.run(args);
        let all = format!("{}{}", run.stdout, run.stderr);
        assert!(all.contains("E033"), "{args:?}: {all}");
        masked(&format!("{args:?}"), &all);
    }
    let replies = cli.mcp_session(&[
        initialize(1),
        request(
            2,
            "tools/call",
            serde_json::json!({"name": "specforge.doctor", "arguments": {}}),
        ),
    ]);
    let doctor = replies
        .iter()
        .find(|reply| reply["id"] == 2)
        .unwrap_or_else(|| panic!("no doctor reply: {replies:?}"))
        .to_string();
    assert!(doctor.contains("E033"), "{doctor}");
    masked("MCP doctor", &doctor);
}

/// The `@gsd/core` guest escapes a criterion it cannot read with `escape_debug` before the host shows it (W326): a key
/// right after the control, or after a `^` and the control (`^\tghp_…`, whose `^\` is no caret notation, D-29(2)), is
/// masked on a pipe, in JSON and over MCP (the language server's publish: `lsp/tests/published.rs`).
#[specforge_test(requirement = "FEATURE-017")]
fn a_criterion_the_gsd_guest_escapes_is_masked_in_its_finding() {
    let plan = specforge_repo_root::repo_root().join("gsd/core/tests/projects/plan");
    for between in ["\\t", "^\\t", "^\\n", "^\\r"] {
        let project = TestProject::new()
            .copy_in(&plan, "")
            .enabling(&["@specforge/checks", "@gsd/core"]);
        let plans = project.root().join("spec/plans.spec");
        let text = fs::read_to_string(&plans).unwrap();
        let done = "  done   \"Tasks can be added and listed\"";
        assert!(text.contains(done), "{text}");
        fs::write(
            &plans,
            text.replace(
                done,
                &format!("  acceptance [\"count [HEAD=1{between}{KEY} EXPEC]\"]\n{done}"),
            ),
        )
        .unwrap();
        let cli = Cli::on(&project);
        for args in [&["check"][..], &["check", "--format", "json"]] {
            let run = cli.run(args);
            let all = format!("{}{}", run.stdout, run.stderr);
            assert!(all.contains("W326"), "{between} {args:?}: {all}");
            masked(&format!("{between} {args:?}"), &all);
        }
        let replies = cli.mcp_session(&[
            initialize(1),
            request(
                2,
                "tools/call",
                serde_json::json!({"name": "specforge.validate", "arguments": {}}),
            ),
        ]);
        let validate = replies
            .iter()
            .find(|reply| reply["id"] == 2)
            .unwrap_or_else(|| panic!("no validate reply: {replies:?}"))
            .to_string();
        assert!(validate.contains("W326"), "{between}: {validate}");
        masked(&format!("{between} MCP validate"), &validate);
    }
}

/// A picked JSON value (a span) is written on a terminal through the display door, which masks a key right after the
/// `\t` of a folder's name as it masks the same member picked as a string; into a pipe both are data, exact.
#[cfg(unix)]
#[specforge_test(requirement = "FEATURE-050")]
fn a_picked_value_on_a_terminal_masks_a_key_after_an_escape() {
    let folder = format!("a\t{KEY}");
    let project = TestProject::new().file(
        &format!("spec/{folder}/a.spec"),
        "behavior bar \"Bar\" {\n  types [missing]\n}\n",
    );
    let cli = Cli::on(&project);
    let check = cli.run(&["check", "--format", "json"]);
    let e003 = check
        .json()
        .as_array()
        .and_then(|all| all.iter().position(|d| d["code"] == "E003"))
        .unwrap_or_else(|| panic!("no E003: {}", check.stdout));
    for member in ["span", "file"] {
        let pick = format!(".[{e003}].{member}");
        let args = ["check", "--format", "json", "--pick", &pick];
        let piped = cli.run(&args);
        assert!(
            piped.stdout.contains(KEY),
            "{pick} into a pipe: {}",
            piped.stdout
        );
        masked(
            &format!("{pick} on a terminal"),
            &on_a_terminal(&project, &args),
        );
    }
}

/// What `specforge <args> --path <root>` writes on stdout when stdout is a pseudo-terminal.
#[cfg(unix)]
fn on_a_terminal(project: &TestProject, args: &[&str]) -> String {
    use std::io::Read as _;
    use std::os::fd::{FromRawFd as _, OwnedFd};
    let (master, slave) = {
        let (mut master, mut slave) = (0, 0);
        // SAFETY: openpty writes two descriptors into the locals and reads no other memory.
        #[expect(unsafe_code, reason = "openpty(3) into two local descriptors")]
        let made = unsafe {
            libc::openpty(
                &mut master,
                &mut slave,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            )
        };
        assert_eq!(made, 0, "openpty");
        // SAFETY: both descriptors were just opened and nothing else owns them.
        #[expect(unsafe_code, reason = "owning the descriptors openpty made")]
        unsafe {
            (fs::File::from_raw_fd(master), OwnedFd::from_raw_fd(slave))
        }
    };
    let root = project.root().to_string_lossy().into_owned();
    let mut full = args.to_vec();
    full.extend(["--path", &root]);
    let mut command = Cli::on(project).std_command(&full);
    command
        .stdin(std::process::Stdio::null())
        .stdout(fs::File::from(slave))
        .stderr(std::process::Stdio::null());
    let mut child = command.spawn().unwrap();
    // The parent's copy of the terminal's end closes with the command, so the read ends when the child exits.
    drop(command);
    let reader = std::thread::spawn(move || {
        let mut master = master;
        let (mut all, mut chunk) = (Vec::new(), [0u8; 4096]);
        while let Ok(n) = master.read(&mut chunk) {
            if n == 0 {
                break;
            }
            all.extend_from_slice(&chunk[..n]);
        }
        all
    });
    child.wait().unwrap();
    String::from_utf8_lossy(&reader.join().unwrap()).into_owned()
}

/// A word clap refuses is quoted masked and escaped, by the built-in command line as by an extension's: whichever
/// command reads the line, and coloured or not.
#[specforge_test(requirement = "FEATURE-125")]
fn a_word_the_command_line_refuses_is_masked_where_it_is_quoted() {
    let project = TestProject::new();
    let word = format!("{KEY} \u{202e}\u{1b}[2J");
    for colour in ["0", "1"] {
        for args in [
            &["init", word.as_str()][..],
            &["check", "--format", word.as_str()],
            &[
                "new",
                "node",
                "n1",
                "One",
                "--path",
                ".",
                "--format",
                word.as_str(),
            ],
            &["wait", "--for", word.as_str()],
            &[word.as_str()],
        ] {
            let run = Cli::on(&project).env("CLICOLOR_FORCE", colour).run(args);
            let all = format!("{}{}", run.stdout, run.stderr);
            assert_ne!(run.code, 0, "{args:?}: {all:?}");
            masked(&format!("{args:?}"), &all);
            assert!(
                !all.contains(['\u{202e}']) && !all.contains("\u{1b}[2J"),
                "{all:?}"
            );
        }
    }
}
