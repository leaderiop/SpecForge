//! A registry's text a command shows: a root, a request's address, a store entry and an alias are named as the user
//! wrote them, through the door, so a key in any of them is masked after every escape, in human and JSON output, on the
//! CLI and over MCP. Every registry is on 127.0.0.1 (port 1 refuses at once): no name needs a lookup.
#![allow(
    clippy::unwrap_used,
    reason = "a test's unwrap is its assertion: a None or an Err fails the test"
)]

use crate::support::mcp_process::{initialize, request, session};
use crate::support::{Cli, TestProject};
use serde_json::{Value, json};
use specforge_test_macros::test as specforge_test;

/// A DeepSeek-shaped key, and a run of it no masked text keeps.
const KEY: &str = "sk-21f575e1710302d99b29fac9c2b7d266";
const MARK: &str = "10302d99b29fac9c";

/// What a key may follow in a root: a line feed, a tab, a right-to-left override, ESC, a space, a wide letter, `/`.
const BEFORE: &[&str] = &["\n", "\t", "\u{202e}", "\u{1b}", " ", "\u{e9}", "/"];

/// A project whose `registries` are `registries`.
fn project(registries: Value) -> TestProject {
    TestProject::new().config(|c| {
        c["name"] = "p".into();
        c["registries"] = registries;
    })
}

/// A project whose one registry, the default, is `alias` at `url`.
fn one_registry(alias: &str, url: &str) -> TestProject {
    project(json!([{"alias": alias, "url": url, "default_registry": true}]))
}

/// The lock of one extension from the default registry: `update` asks the registry (and reads the credential store)
/// for it. With no lock, `update` stops at E033 before it reads `registries`.
const LOCK: &str = r#"{"lockfile_version":1,"entries":[{"name":"@acme/x","version":"1.0.0","source":"registry","wasm_hash":"0000000000000000000000000000000000000000000000000000000000000000"}]}"#;

/// `args` run on `project`, human and `--format json`: every stream is free of the key, something was masked, and
/// each run names the diagnostic `code`.
fn shows_it_masked(project: &TestProject, args: &[&str], code: &str) {
    for json in [false, true] {
        let mut args = args.to_vec();
        if json {
            args.extend(["--format", "json"]);
        }
        let run = Cli::on(project).run(&args);
        let all = format!("{}{}", run.stdout, run.stderr);
        assert!(
            !all.contains(MARK) && all.contains("‹masked›") && all.contains(code),
            "{args:?} ({code}):\n{all}"
        );
    }
}

/// The user's credential store of `project` holding `store`, private as a store must be to be read.
fn keep(project: &TestProject, store: &Value) {
    let dir = project.home().join(".specforge");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("credentials.json");
    std::fs::write(&path, store.to_string()).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700)).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).unwrap();
    }
}

/// E067 (a root refused for its control character or its `/v1`) and R005 (a request refused at 127.0.0.1:1) name the
/// root as written, a key in it masked after every escape: `add`, and `update` of a locked extension, which reaches
/// the registry.
#[specforge_test(requirement = "FEATURE-030")]
fn add_and_update_mask_a_key_in_a_root_after_every_escape() {
    for before in BEFORE {
        for url in [
            format!("http://127.0.0.1:1/p{before}{KEY}/v1"),
            format!("http://127.0.0.1:1/p{before}{KEY}"),
        ] {
            let p = one_registry("a", &url).file("specforge.lock", LOCK);
            let refused = url.ends_with("/v1") || before.chars().any(char::is_control);
            let code = if refused { "E067" } else { "R005" };
            shows_it_masked(&p, &["add", "@acme/x"], code);
            shows_it_masked(&p, &["update"], code);
        }
    }
}

/// E067 names a member of the wrong type and its type, never serde's text with the value in it.
#[specforge_test(requirement = "FEATURE-030")]
fn a_wrong_typed_registries_member_quotes_no_value() {
    for before in ["\n", "\t", "\r", "\u{202e}"] {
        let p = project(json!([{
            "alias": "a", "url": "http://127.0.0.1:1", "default_registry": format!("x{before}{KEY}")
        }]));
        for args in [
            &["add", "@acme/x"][..],
            &["add", "@acme/x", "--format", "json"],
        ] {
            let run = Cli::on(&p).run(args);
            let all = format!("{}{}", run.stdout, run.stderr);
            assert!(
                !all.contains(MARK) && all.contains("must be true or false, not a string"),
                "{before:?} {args:?}:\n{all}"
            );
        }
    }
}

/// doctor's credential lines, and add's and update's R010, R011 and R-AUTH-020, name a stored root through the door: a
/// key right after `/`, or after an escape the store keeps percent-encoded, is masked.
#[specforge_test(requirement = "FEATURE-110")]
fn doctor_add_and_update_mask_a_key_in_a_stored_root() {
    let entries = [
        (json!({"token_env": "SPECFORGE_RR8_UNSET_VARIABLE"}), "R010"),
        (
            json!({"token_file": "/nonexistent/specforge-rr8-token"}),
            "R011",
        ),
        (
            json!({"token": "t", "expires_at": "2020-01-01T00:00:00Z"}),
            "R-AUTH-020",
        ),
    ];
    for before in ["/", " ", "\u{e9}", "\u{202e}"] {
        let url = format!("http://127.0.0.1:1/p{before}{KEY}");
        let stored = specforge_ops_registry::RegistryRoot::parse(&url)
            .unwrap()
            .as_str()
            .to_string();
        for (entry, code) in &entries {
            let p = one_registry("a", &url).file("specforge.lock", LOCK);
            keep(
                &p,
                &json!({"format_version": 2, "registries": {stored.clone(): entry}}),
            );
            shows_it_masked(&p, &["doctor"], "registry");
            shows_it_masked(&p, &["add", "@acme/x"], code);
            shows_it_masked(&p, &["update"], code);
        }
    }
}

/// login, logout and a refused publish name a registry's alias (and logout a root) through the door.
#[specforge_test(requirement = "FEATURE-110")]
fn login_and_logout_mask_a_key_in_an_alias_or_a_root() {
    let root = format!("http://127.0.0.1:1/{KEY}");
    let p = one_registry(KEY, &root).file("greet.wasm", crate::support::registry::greet_wasm());
    let wasm = p.root().join("greet.wasm");
    // login asks 127.0.0.1:1, which refuses: R005 names the address.
    shows_it_masked(&p, &["login", "--registry", KEY, "--token", "t"], "R005");
    // Nothing kept: publish is refused before it asks (R001), naming the alias and the login that would fix it.
    shows_it_masked(&p, &["publish", wasm.to_str().unwrap()], "R001");
    // Nothing kept: logout says so, naming the alias, or the root it was given.
    shows_it_masked(&p, &["logout"], "‹masked›");
    shows_it_masked(&p, &["logout", "--url", &root], "‹masked›");
    // A root logout refuses is named through the door, never quoted raw by the argument parser.
    for refused in [
        format!("http://127.0.0.1:1/p\u{1b}{KEY}"),
        format!("http://u:{KEY}@127.0.0.1:1"),
        format!("http://127.0.0.1:1/p/{KEY}/v1"),
    ] {
        let run = Cli::on(&p).run(&["logout", "--url", &refused]);
        let all = format!("{}{}", run.stdout, run.stderr);
        assert!(
            !all.contains(MARK)
                && all.contains("‹masked›")
                && !all.contains('\u{1b}')
                && run.code == 2,
            "{refused:?}: {all}"
        );
    }
    // A credential kept for the root: logout forgets it, naming the alias.
    for json in [false, true] {
        keep(
            &p,
            &json!({"format_version": 2, "registries": {root.clone(): {"token_env": "SPECFORGE_RR8_UNSET"}}}),
        );
        let mut args = vec!["logout"];
        if json {
            args.extend(["--format", "json"]);
        }
        let run = Cli::on(&p).run(&args);
        let all = format!("{}{}", run.stdout, run.stderr);
        assert!(
            !all.contains(MARK) && all.contains("‹masked›") && run.code == 0,
            "{args:?}:\n{all}"
        );
    }
}

/// Over MCP, `specforge.add_extension` names a root and a stored root through the door: E067, R005 and R010.
#[specforge_test(requirement = "FEATURE-068")]
fn add_extension_masks_a_key_in_a_root() {
    let add = request(
        2,
        "tools/call",
        json!({"name": "specforge.add_extension", "arguments": {"specifiers": ["@acme/x"]}}),
    );
    for before in BEFORE {
        for url in [
            format!("http://127.0.0.1:1/p{before}{KEY}/v1"),
            format!("http://127.0.0.1:1/p{before}{KEY}"),
        ] {
            let p = one_registry("a", &url);
            if !before.chars().any(char::is_control) && !url.ends_with("/v1") {
                let stored = specforge_ops_registry::RegistryRoot::parse(&url).unwrap();
                keep(
                    &p,
                    &json!({"format_version": 2, "registries": {stored.as_str(): {"token_env": "SPECFORGE_RR8_UNSET"}}}),
                );
            }
            let lines = session(&p, p.root(), ".", &[initialize(1), add.clone()], &[]);
            let reply = lines
                .iter()
                .find(|line| line["id"] == 2)
                .unwrap_or_else(|| panic!("no reply: {lines:?}"))
                .to_string();
            assert!(
                !reply.contains(MARK) && reply.contains("‹masked›"),
                "{url:?}: {reply}"
            );
        }
    }
}

/// What the url crate made of a root written with a line feed before a key, as an older binary kept it in the store:
/// each key glued to the word before it, with the run of it no output may show.
const GLUED: [(&str, &str); 3] = [
    (
        "http://127.0.0.1:1/psk-21f575e1710302d99b29fac9c2b7d266",
        "10302d99b29fac9c",
    ),
    (
        "http://127.0.0.1:1/pghp_LEAKGHP0123456789abcdefghijklmnopqrs",
        "LEAKGHP",
    ),
    ("http://127.0.0.1:1/pAKIALEAKAKIA01234567", "LEAKAKIA"),
];

/// A store an older binary wrote (no format marker), or one whose marker is another value, is refused by every reader
/// as R012 (doctor counts it unusable), and no key, root or entry of it is shown: doctor, login, logout, add, update
/// (of a locked extension, so it reaches the store) and publish, human and JSON, and `specforge.add_extension` over
/// MCP. Nothing is written: the file is left as it was.
#[specforge_test(requirement = "FEATURE-110")]
fn a_store_an_older_binary_wrote_is_refused_by_every_reader_and_shows_none_of_its_keys() {
    let mut registries = serde_json::Map::new();
    for (root, _) in GLUED {
        registries.insert(root.into(), json!({"token_env": "SPECFORGE_D21_UNSET"}));
        registries.insert(
            format!("{root}/f"),
            json!({"token_file": "/nonexistent/specforge-d21"}),
        );
        registries.insert(
            format!("{root}/x"),
            json!({"token": "t", "expires_at": "2020-01-01T00:00:00Z"}),
        );
        registries.insert(format!("{root}/o"), json!({"token": "t"}));
    }
    registries.insert(
        "http://127.0.0.1:1".into(),
        json!({"token_env": "SPECFORGE_D21_UNSET"}),
    );
    let p = one_registry("local", "http://127.0.0.1:1")
        .file("greet.wasm", crate::support::registry::greet_wasm())
        .file("specforge.lock", LOCK);
    let wasm = p.root().join("greet.wasm");
    let wasm = wasm.to_str().unwrap();
    let path = p.home().join(".specforge/credentials.json");
    let shows = |text: &str| {
        text.contains("127.0.0.1:1/p") || GLUED.iter().any(|(_, mark)| text.contains(mark))
    };
    let add = request(
        2,
        "tools/call",
        json!({"name": "specforge.add_extension", "arguments": {"specifiers": ["@acme/x"]}}),
    );
    for marker in [None, Some(json!(1)), Some(json!("2"))] {
        let mut store = json!({"registries": registries.clone()});
        if let Some(marker) = &marker {
            store["format_version"] = marker.clone();
        }
        let runs: [&[&str]; 7] = [
            &["doctor"],
            &["login", "--token", "t"],
            &["logout"],
            &["logout", "--url", "http://127.0.0.1:1"],
            &["add", "@acme/x"],
            &["update"],
            &["publish", wasm],
        ];
        for args in runs {
            for json in [false, true] {
                keep(&p, &store);
                let mut args = args.to_vec();
                if json {
                    args.extend(["--format", "json"]);
                }
                let run = Cli::on(&p).run(&args);
                let all = format!("{}{}", run.stdout, run.stderr);
                let refused = if args[0] == "doctor" {
                    all.contains("invalid credentials file format")
                } else {
                    all.contains("R012")
                };
                assert!(
                    refused && !shows(&all) && run.code == 1,
                    "{marker:?} {args:?}:\n{all}"
                );
                let left: Value =
                    serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
                assert_eq!(left, store, "{marker:?} {args:?}: the store was rewritten");
            }
        }
        keep(&p, &store);
        let lines = session(&p, p.root(), ".", &[initialize(1), add.clone()], &[]);
        let reply = lines
            .iter()
            .find(|line| line["id"] == 2)
            .unwrap_or_else(|| panic!("no reply: {lines:?}"))
            .to_string();
        assert!(
            reply.contains("R012") && !shows(&reply),
            "{marker:?}: {reply}"
        );
    }
}
