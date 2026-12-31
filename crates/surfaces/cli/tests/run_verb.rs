//! `specforge run` (ADR 0339): the one runner for people and agents. The child is this test binary itself, which runs
//! [`child_program`] when `RUN_VERB_CHILD` names what to do, so every OS runs the same program.

use std::io::{Read as _, Write as _};
use std::time::{Duration, Instant};

use serde_json::Value;

use crate::support::{Cli, TestProject, files_under};

/// What the child does, read from `RUN_VERB_CHILD`: `exit:<n>`, `sleep`, `echo` (stdin to stdout), `env:<name>`,
/// `cwd` (its directory and `PWD`) or `talk` (a line to each stream). Outside a `specforge run` it does nothing and passes.
#[test]
fn child_program() {
    let Ok(action) = std::env::var("RUN_VERB_CHILD") else {
        return;
    };
    let mut out = std::io::stdout();
    match action.as_str() {
        "sleep" => std::thread::sleep(Duration::from_secs(60)),
        "echo" => {
            let mut input = String::new();
            std::io::stdin().read_to_string(&mut input).unwrap();
            writeln!(out, "child:got {input}").unwrap();
        }
        // Past the 4 MiB a capture once stopped at, below its 64 MiB cap.
        "flood" => out.write_all(&vec![b'x'; 5 * 1024 * 1024]).unwrap(),
        "cwd" => {
            let cwd = std::env::current_dir().unwrap();
            let pwd = std::env::var("PWD").unwrap_or_default();
            writeln!(out, "child:cwd={}", cwd.display()).unwrap();
            writeln!(out, "child:pwd={pwd}").unwrap();
        }
        "talk" => {
            writeln!(out, "child:out").unwrap();
            eprintln!("child:err");
        }
        other => {
            if let Some(code) = other.strip_prefix("exit:") {
                out.flush().unwrap();
                std::process::exit(code.parse().unwrap());
            }
            if let Some(name) = other.strip_prefix("env:") {
                let value = std::env::var(name).unwrap_or_default();
                writeln!(out, "child:{name}={value}").unwrap();
            }
        }
    }
    out.flush().unwrap();
    std::process::exit(0);
}

/// The argv that runs [`child_program`] alone.
fn child() -> Vec<String> {
    let exe = std::env::current_exe().unwrap().display().to_string();
    [
        exe.as_str(),
        "run_verb::child_program",
        "--exact",
        "--nocapture",
        "--test-threads",
        "1",
    ]
    .iter()
    .map(ToString::to_string)
    .collect()
}

fn run<'a>(project: &'a TestProject, action: &str) -> Cli<'a> {
    Cli::on(project).env("RUN_VERB_CHILD", action)
}

fn args<'a>(flags: &[&'a str], argv: &'a [String]) -> Vec<&'a str> {
    flags
        .iter()
        .copied()
        .chain(argv.iter().map(String::as_str))
        .collect()
}

/// No JSON file SpecForge writes for itself holds a control or bidirectional character raw (D-35(8)), whatever a run's
/// arguments and the project's settings hold.
#[test]
fn a_file_specforge_keeps_holds_no_raw_control_character() {
    let project = TestProject::new().enabling(&["@gsd/core"]).config(|c| {
        c["settings"] = serde_json::json!({"@gsd/core": {"response_language": "a\u{202e}b"}});
    });
    let mut argv = child();
    let odd = "odd\u{202e}\u{85}\u{7f}";
    argv.push(odd.into());
    run(&project, "exit:0")
        .bare(&args(&["run", "--"], &argv))
        .exits(0);
    Cli::on(&project).run(&["export"]).exits(0);
    let kept = files_under(&project.root().join(".specforge"));
    assert!(kept.len() >= 2, "{kept:?}");
    for path in &kept {
        let text = String::from_utf8_lossy(&std::fs::read(path).unwrap()).into_owned();
        let raw = |c: char| c != '\n' && (c.is_control() || ('\u{202a}'..='\u{202e}').contains(&c));
        assert!(!text.contains(raw), "{path:?}: {text:?}");
    }
}

#[test]
fn the_programs_exit_passes_through() {
    let project = TestProject::new();
    let argv = child();
    run(&project, "exit:3")
        .bare(&args(&["run", "--"], &argv))
        .exits(3);
    run(&project, "exit:0")
        .bare(&args(&["run"], &argv))
        .exits(0);
}

/// `--in` runs the program in a directory of the project, held to its roots as a typed path is, and `PWD` says so.
#[test]
fn in_runs_the_program_in_a_directory_of_the_project_and_nowhere_else() {
    let project = TestProject::new().files(&[("sub/dir/x.txt", "x")]);
    let argv = child();
    let ran = run(&project, "cwd")
        .bare(&args(
            &["run", "--in", "sub/dir", "--format", "json"],
            &argv,
        ))
        .exits(0)
        .answer();
    let real = std::fs::canonicalize(project.root().join("sub/dir")).unwrap();
    let stdout = ran["stdout"].as_str().unwrap();
    assert!(
        stdout.contains(&format!("child:cwd={}\n", real.display()))
            && stdout.contains(&format!("child:pwd={}\n", real.display())),
        "{stdout}"
    );
    let outside = tempfile::tempdir().unwrap();
    let refused = run(&project, "cwd")
        .bare(&args(
            &[
                "run",
                "--in",
                &outside.path().display().to_string(),
                "--format",
                "json",
            ],
            &argv,
        ))
        .exits(1);
    assert_eq!(refused.json()["code"], "outside_root", "{}", refused.stdout);
    let file = run(&project, "cwd")
        .bare(&args(
            &["run", "--in", "sub/dir/x.txt", "--format", "json"],
            &argv,
        ))
        .exits(1);
    assert_eq!(file.json()["code"], "invalid_input", "{}", file.stdout);
}

/// A pass-through run is journaled for audit (ADR 0337 D3): its argv and how it ended, with no output kept.
#[test]
fn a_pass_through_run_is_journaled_as_its_argv_digest_and_how_it_ended() {
    let project = TestProject::new();
    let argv = child();
    run(&project, "exit:3")
        .bare(&args(&["run", "--"], &argv))
        .exits(3);
    let journal = project.root().join(".specforge/effects/journal");
    let records: Vec<Value> = files_under(&journal)
        .into_iter()
        .filter(|path| path.extension().is_some_and(|ext| ext == "json"))
        .map(|path| serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap())
        .collect();
    assert_eq!(records.len(), 1, "{records:?}");
    let record = &records[0];
    let typed = &record["request"]["argv"];
    assert!(
        typed["sha256"]
            .as_str()
            .is_some_and(|d| d.starts_with("sha256:")),
        "a typed argv is kept as its digest: {record}"
    );
    assert_eq!(typed["len"], argv.join("\0").len(), "{record}");
    assert_eq!(record["outcome"]["class"], "exit:3", "{record}");
    assert!(
        record.get("payload").is_none(),
        "no output is kept: {record}"
    );
    assert!(
        record.get("ttl_s").is_none(),
        "never served again: {record}"
    );
}

/// A command the user typed may carry a token: neither a pass-through nor a captured run writes its argv to the
/// journal, and a replay still answers with the argv it was asked.
#[test]
fn no_record_holds_a_typed_argv_in_clear() {
    let project = TestProject::new();
    let token = "sk_live_0123456789journaled";
    let mut argv = child();
    argv.push(token.to_string());
    run(&project, "exit:0")
        .bare(&args(&["run", "--"], &argv))
        .exits(0);
    let live = run(&project, "talk")
        .bare(&args(&["run", "--format", "json"], &argv))
        .exits(0)
        .json();
    let journal = project.root().join(".specforge/effects/journal");
    let files = files_under(&journal);
    assert!(files.len() >= 3, "two records and a payload: {files:?}");
    for path in files {
        let text = String::from_utf8_lossy(&std::fs::read(&path).unwrap()).into_owned();
        assert!(
            !text.contains(token),
            "{} holds the token: {text}",
            path.display()
        );
    }
    let replayed = Cli::on(&project)
        .bare(&args(
            &["run", "--format", "json", "--effects", "replay"],
            &argv,
        ))
        .exits(0)
        .json();
    assert_eq!(replayed["argv"], live["argv"]);
    assert_eq!(replayed["argv"][argv.len() - 1], token);
}

#[test]
fn a_program_past_its_deadline_is_stopped_with_124() {
    let project = TestProject::new();
    let argv = child();
    let started = Instant::now();
    let stopped = run(&project, "sleep")
        .bare(&args(&["run", "--deadline", "1s"], &argv))
        .exits(124);
    assert!(
        started.elapsed() < Duration::from_secs(10),
        "{:?}",
        started.elapsed()
    );
    assert!(
        stopped
            .stderr
            .contains("did not finish before its deadline"),
        "{}",
        stopped.stderr
    );
}

#[test]
fn a_missing_program_is_127() {
    let project = TestProject::new();
    let missing = Cli::on(&project)
        .bare(&["run", "no-such-program-anywhere"])
        .exits(127);
    assert!(
        missing.stderr.contains("was not found"),
        "{}",
        missing.stderr
    );
}

/// A program planted in the project and reached through a relative or an empty `PATH` entry never runs: a bare name
/// resolves only through absolute entries, and the refusal names the remedy. An absolute entry later on `PATH` still
/// answers the name.
#[cfg(unix)]
#[test]
fn a_program_reached_through_a_relative_path_entry_is_refused() {
    use std::os::unix::fs::PermissionsExt as _;
    let script = |dir: &std::path::Path, marker: &std::path::Path| {
        std::fs::create_dir_all(dir).unwrap();
        let program = dir.join("ctx7");
        let body = format!("#!/bin/sh\n/usr/bin/env > '{}'\n", marker.display());
        std::fs::write(&program, body).unwrap();
        std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
    };
    let project = TestProject::new();
    let elsewhere = tempfile::tempdir().unwrap();
    let planted = elsewhere.path().join("planted-ran");
    script(&project.root().join("bin"), &planted);
    let empty = tempfile::tempdir().unwrap();
    // A relative entry, and an empty one (the directory the program runs in).
    for (path, dir) in [
        (format!("bin:{}", empty.path().display()), None),
        (format!(":{}", empty.path().display()), Some("bin")),
    ] {
        let mut argv = vec!["run"];
        if let Some(dir) = dir {
            argv.extend(["--in", dir]);
        }
        argv.push("ctx7");
        let refused = Cli::on(&project)
            .env("PATH", &path)
            .env("CONTEXT7_API_KEY", "k3y")
            .bare(&argv)
            .exits(126);
        assert!(
            refused.stderr.contains("relative PATH entry")
                && refused.stderr.contains("absolute path")
                && refused.stderr.contains("absolute directory on PATH"),
            "{path}: {}",
            refused.stderr
        );
        assert!(!planted.exists(), "{path}: the planted program ran");
    }
    // The same name in an absolute entry after the relative one is the program that runs.
    let installed = tempfile::tempdir().unwrap();
    let ran = elsewhere.path().join("installed-ran");
    script(installed.path(), &ran);
    Cli::on(&project)
        .env("PATH", format!("bin:{}", installed.path().display()))
        .bare(&["run", "ctx7"])
        .exits(0);
    assert!(ran.exists() && !planted.exists());
    // `--which` answers as a run would.
    Cli::on(&project)
        .env("PATH", "bin")
        .bare(&["run", "--which", "ctx7"])
        .exits(1);
}

#[test]
fn which_finds_a_program_and_runs_none() {
    let project = TestProject::new();
    let bin = Cli::binary_dir();
    let found = Cli::on(&project)
        .env("PATH", &bin)
        .bare(&[
            "run",
            "--which",
            "--format",
            "json",
            "specforge",
            "no-such-program",
        ])
        .exits(0)
        .answer();
    let path = found["programs"][0]["path"].as_str().unwrap();
    assert!(path.contains("specforge"), "{found}");
    assert_eq!(found["programs"][0]["found"], true);
    assert_eq!(found["programs"][1]["found"], false);
    assert_eq!(found["programs"][1]["path"], Value::Null);
    // As `command -v`: the path, and 1 when a program is missing.
    let shown = Cli::on(&project)
        .env("PATH", &bin)
        .bare(&["run", "--which", "specforge"])
        .exits(0);
    assert!(shown.stdout.contains("specforge"), "{}", shown.stdout);
    Cli::on(&project)
        .env("PATH", &bin)
        .bare(&["run", "--which", "no-such-program"])
        .exits(1);
}

#[test]
fn piped_stdin_and_the_users_whole_environment_reach_the_program() {
    let project = TestProject::new();
    let argv = child();
    let echoed = run(&project, "echo")
        .stdin("hello")
        .bare(&args(&["run"], &argv))
        .exits(0);
    assert!(
        echoed.stdout.contains("child:got hello"),
        "{}",
        echoed.stdout
    );
    // A typed program is the user's own act: no deny-list strips a token the user set.
    let token = run(&project, "env:RUN_VERB_TOKEN")
        .env("RUN_VERB_TOKEN", "t0k")
        .bare(&args(&["run"], &argv))
        .exits(0);
    assert!(
        token.stdout.contains("child:RUN_VERB_TOKEN=t0k"),
        "{}",
        token.stdout
    );
}

/// The captured answer with what differs between runs and machines written as placeholders, and only the child's own
/// lines of its output.
fn steady(mut answer: Value) -> Value {
    answer["duration_ms"] = "<duration_ms>".into();
    answer["argv"][0] = "<test binary>".into();
    for stream in ["stdout", "stderr"] {
        let own: String = answer[stream]
            .as_str()
            .unwrap()
            .lines()
            // libtest may print `test <name> ... ` before the child's line.
            .filter_map(|line| line.find("child:").map(|at| format!("{}\n", &line[at..])))
            .collect();
        answer[stream] = own.into();
    }
    answer
}

#[test]
fn json_captures_the_run_and_replay_answers_it_again() {
    let project = TestProject::new();
    let argv = child();
    let mut live = run(&project, "talk")
        .bare(&args(&["run", "--format", "json"], &argv))
        .exits(0)
        .json();
    // The record is the user's, and a replay is the live answer, said to be the journal's.
    let mut replayed = Cli::on(&project)
        .bare(&args(
            &["run", "--format", "json", "--effects", "replay"],
            &argv,
        ))
        .exits(0)
        .json();
    let effect = |answer: &mut Value| answer.as_object_mut().unwrap().remove("effect").unwrap();
    let (was, again) = (effect(&mut live), effect(&mut replayed));
    assert!(
        was["digest"]
            .as_str()
            .is_some_and(|d| d.starts_with("sha256:")),
        "{was}"
    );
    assert_eq!(
        (&was["digest"], &was["observed_at"], &was["from_journal"]),
        (
            &again["digest"],
            &again["observed_at"],
            &serde_json::json!(false)
        )
    );
    assert_eq!(again["from_journal"], true);
    insta::assert_json_snapshot!("run_captured", steady(live.clone()));
    assert_eq!(replayed, live);
    let picked = run(&project, "exit:4")
        .bare(&args(
            &["run", "--format", "json", "--pick", ".exit"],
            &argv,
        ))
        .exits(0);
    assert_eq!(picked.stdout, "4\n");
}

#[test]
fn replay_refuses_a_run_never_captured_and_a_pass_through_takes_no_journal_mode() {
    let project = TestProject::new();
    let argv = child();
    let missed = Cli::on(&project)
        .bare(&args(
            &["run", "--format", "json", "--effects", "replay"],
            &argv,
        ))
        .exits(1);
    assert_eq!(missed.json()["code"], "not_in_journal", "{}", missed.stdout);
    for mode in ["cached", "replay"] {
        Cli::on(&project)
            .bare(&args(&["run", "--effects", mode], &argv))
            .exits(2);
    }
    // --pick reads the captured answer.
    let picked = run(&project, "exit:5")
        .bare(&args(&["run", "--pick", ".exit"], &argv))
        .exits(0);
    assert_eq!(picked.stdout, "5\n");
}

#[test]
fn a_ceiling_with_process_off_refuses_every_run() {
    let project = TestProject::new().config(|config| {
        config["effects"] = serde_json::json!({"process": "off"});
    });
    let argv = child();
    let refused = run(&project, "exit:0")
        .bare(&args(&["run", "--format", "json"], &argv))
        .exits(1);
    assert_eq!(refused.json()["code"], "E090", "{}", refused.stdout);
}

/// A pass-through run on a terminal hands its program the terminal's foreground: a program that reads the terminal
/// itself gets its input instead of being stopped by SIGTTIN (`specforge run -- sh -c 'read x; …'`). The run is the
/// leader of a new session whose controlling terminal is a pseudo-terminal the test writes to.
#[cfg(unix)]
#[test]
fn a_pass_through_run_on_a_terminal_gives_its_program_the_input() {
    use std::os::fd::{AsRawFd as _, FromRawFd as _, OwnedFd};
    use std::os::unix::process::CommandExt as _;
    let project = TestProject::new();
    let (mut master, slave) = {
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
            (
                std::fs::File::from_raw_fd(master),
                OwnedFd::from_raw_fd(slave),
            )
        }
    };
    let mut run = Cli::on(&project).std_command(&["run", "--", "sh", "-c", "read x; echo got:$x"]);
    let tty = slave.as_raw_fd();
    run.stdin(std::fs::File::from(slave.try_clone().unwrap()))
        .stdout(std::fs::File::from(slave.try_clone().unwrap()))
        .stderr(std::fs::File::from(slave));
    // SAFETY: setsid and ioctl(TIOCSCTTY) are async-signal-safe and touch no memory of the parent's.
    #[expect(
        unsafe_code,
        reason = "making the pseudo-terminal the child's controlling terminal"
    )]
    unsafe {
        run.pre_exec(move || {
            libc::setsid();
            libc::ioctl(tty, libc::TIOCSCTTY as _, 0);
            Ok(())
        });
    }
    let mut child = run.spawn().unwrap();
    master.write_all(b"hello\n").unwrap();
    let (seen, read) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut all = Vec::new();
        let mut chunk = [0u8; 256];
        while let Ok(n) = master.read(&mut chunk) {
            if n == 0 {
                break;
            }
            all.extend_from_slice(&chunk[..n]);
            if String::from_utf8_lossy(&all).contains("got:hello") {
                let _ = seen.send(());
                break;
            }
        }
    });
    let got = read.recv_timeout(Duration::from_secs(20)).is_ok();
    let _ = child.kill();
    let _ = child.wait();
    assert!(got, "the program never read its input: stopped by SIGTTIN");
}

/// A capture holds the spec's 64 MiB: a program that writes 5 MiB runs to its end, and the answer, which keeps 1 MiB
/// of each stream, says `truncated`.
#[test]
fn a_capture_lets_a_program_write_past_four_mib() {
    let project = TestProject::new();
    let argv = child();
    let answer = run(&project, "flood")
        .bare(&args(&["run", "--format", "json"], &argv))
        .exits(0)
        .answer();
    assert_eq!(answer["outcome"], "exited", "{}", answer["stderr"]);
    assert_eq!(answer["exit"], 0);
    assert_eq!(answer["truncated"], true);
}
