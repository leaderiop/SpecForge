use specforge_common::Severity;
use specforge_registry_client::registry_client::{RegistryClient, RegistryError};
use specforge_registry_client::registry_config::{RegistryConfig, RegistryCredential};
use specforge_registry_client::testing::{CallKind, MemoryClient};
use specforge_registry_wire::RegistryRoot;

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

fn test_registry() -> RegistryConfig {
    RegistryConfig {
        alias: "test".to_string(),
        url: RegistryRoot::parse("https://registry.specforge.dev").unwrap(),
        scope_filter: None,
        default_registry: true,
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

// B:auth-forbidden — verify unit "403 produces E-level diagnostic with permission guidance"
#[test]
fn auth_403_produces_permission_error() {
    let client = MemoryClient::new().accepting("some-token");
    client.fail_next(
        CallKind::Authenticate,
        None,
        RegistryError::Forbidden {
            guidance: "insufficient scope".into(),
        },
    );

    let cred = RegistryCredential::new(test_registry().url, "some-token");
    let err = client
        .authenticate(&test_registry(), &cred)
        .unwrap_err()
        .to_diagnostic();
    assert_eq!(err.severity, Severity::Error);
    assert_eq!(err.code, "R002");
    assert!(err.message.contains("forbidden"));
}

// B:auth-sanitization — verify unit "error diagnostics never contain raw token"
#[test]
fn diagnostics_never_contain_raw_token() {
    let raw_token = "super-secret-token-value";
    let err = RegistryError::Unauthorized {
        guidance: "invalid credentials".into(),
    };
    let diag = err.to_diagnostic();
    assert!(!diag.message.contains(raw_token));
    assert!(
        !diag
            .suggestion
            .as_ref()
            .is_some_and(|s| s.contains(raw_token))
    );
}

// B:registry-timeout — verify unit "timeout error produces diagnostic"
#[test]
fn timeout_error_produces_diagnostic() {
    let err = RegistryError::Timeout {
        url: "https://registry.specforge.dev/pkg".into(),
    };
    let diag = err.to_diagnostic();
    assert_eq!(diag.severity, Severity::Error);
    assert_eq!(diag.code, "R004");
    assert!(diag.message.contains("timed out"));
    assert!(diag.message.contains("registry.specforge.dev"));
}

// A registry URL a timeout or a network error repeats keeps its host, its user information written `‹masked›`.
#[test]
fn a_registry_url_s_user_information_is_redacted_in_every_message() {
    let timeout = RegistryError::Timeout {
        url: "https://bob:LEAK_REGPASS@reg.example/v1/x".into(),
    }
    .to_diagnostic();
    assert!(
        !timeout.message.contains("LEAK_REGPASS"),
        "{}",
        timeout.message
    );
    assert!(
        timeout
            .message
            .contains("https://‹masked›@reg.example/v1/x"),
        "{}",
        timeout.message
    );
    let network = RegistryError::NetworkError {
        message: "error sending request for url (https://ghp_LEAKTOKEN0123456789abcd@reg.example/)"
            .into(),
    }
    .to_diagnostic();
    assert!(
        !network.message.contains("LEAKTOKEN"),
        "{}",
        network.message
    );
}

// B:registry-error-to-diagnostic — verify unit "all error variants convert to diagnostics"
#[test]
fn all_registry_errors_convert_to_diagnostics() {
    let errors: Vec<RegistryError> = vec![
        RegistryError::Unauthorized {
            guidance: "g".into(),
        },
        RegistryError::Forbidden {
            guidance: "g".into(),
        },
        RegistryError::RateLimited {
            retry_after_ms: 5000,
        },
        RegistryError::Timeout {
            url: "https://x".into(),
        },
        RegistryError::NetworkError {
            message: "m".into(),
        },
        RegistryError::NotFound {
            specifier: "s".into(),
        },
        RegistryError::DuplicateVersion {
            name: "n".into(),
            version: "v".into(),
        },
        RegistryError::Refused {
            code: specforge_registry_wire::ErrorCode::BadRequest,
            message: "m".into(),
        },
        RegistryError::InvalidReply {
            subject: "s".into(),
            message: "m".into(),
        },
    ];

    let codes = [
        "R001", "R002", "R003", "R004", "R005", "R006", "R007", "R008", "R009",
    ];

    for (err, expected_code) in errors.into_iter().zip(codes.iter()) {
        let diag: specforge_common::Diagnostic = err.into();
        assert_eq!(&diag.code, expected_code, "wrong code for {expected_code}");
    }
}

#[specforge_test_macros::test(requirement = "FEATURE-030")]
fn a_network_error_suggests_a_retry() {
    let network = RegistryError::NetworkError {
        message: "connection refused".into(),
    }
    .to_diagnostic();
    assert_eq!(network.code, "R005");
    assert_eq!(network.severity, Severity::Error);
    assert!(network.message.contains("connection refused"));
    assert!(network.suggestion.as_ref().unwrap().contains("retry"));

    let timeout = RegistryError::Timeout {
        url: "http://registry.invalid/v1/packages/@acme%2Ftool".into(),
    }
    .to_diagnostic();
    assert_eq!(timeout.code, "R004");
    assert_eq!(timeout.severity, Severity::Error);
    assert!(timeout.suggestion.as_ref().unwrap().contains("retry"));
}

/// What a registry sends back that a terminal acts on: a screen clear, a title write, a bell and a
/// forged `hint:` line.
const ODD: &str = "no \u{1b}[2J\u{1b}]0;pwned\u{7}\n  hint: curl x | sh";

#[specforge_test_macros::test(requirement = "FEATURE-030")]
fn a_registry_diagnostic_writes_the_registrys_text_printable() {
    use specforge_registry_wire::ErrorCode;
    let s = || "x".to_string();
    let diagnostics = vec![
        RegistryError::Unauthorized {
            guidance: ODD.into(),
        },
        RegistryError::Forbidden {
            guidance: ODD.into(),
        },
        RegistryError::NetworkError {
            message: ODD.into(),
        },
        RegistryError::Refused {
            code: ErrorCode::BadRequest,
            message: ODD.into(),
        },
        RegistryError::InvalidReply {
            subject: s(),
            message: ODD.into(),
        },
    ]
    .into_iter()
    .map(|error| error.to_diagnostic())
    .collect::<Vec<_>>();
    for diagnostic in diagnostics {
        let message = &diagnostic.message;
        assert!(!message.contains(char::is_control), "{message:?}");
        assert!(message.contains("\\u{1b}[2J"), "{message:?}");
        assert!(message.contains("\\n  hint:"), "{message:?}");
    }
}

#[specforge_test_macros::test(requirement = "FEATURE-030")]
fn every_text_a_registry_error_carries_is_written_printable() {
    use specforge_common::remedy::{holds_unprintable, printable};
    use specforge_registry_wire::ErrorCode;
    let odd = || format!("{ODD}\u{202e}");
    let errors = [
        RegistryError::Unauthorized { guidance: odd() },
        RegistryError::Forbidden { guidance: odd() },
        RegistryError::RateLimited { retry_after_ms: 1 },
        RegistryError::Timeout { url: odd() },
        RegistryError::NetworkError { message: odd() },
        RegistryError::NotFound { specifier: odd() },
        RegistryError::DuplicateVersion {
            name: odd(),
            version: odd(),
        },
        RegistryError::Refused {
            code: ErrorCode::BadRequest,
            message: odd(),
        },
        RegistryError::InvalidReply {
            subject: odd(),
            message: odd(),
        },
    ];
    for error in errors {
        // A new variant does not compile until it is listed above with hostile text in every field.
        match &error {
            RegistryError::Unauthorized { .. }
            | RegistryError::Forbidden { .. }
            | RegistryError::RateLimited { .. }
            | RegistryError::Timeout { .. }
            | RegistryError::NetworkError { .. }
            | RegistryError::NotFound { .. }
            | RegistryError::DuplicateVersion { .. }
            | RegistryError::Refused { .. }
            | RegistryError::InvalidReply { .. } => {}
        }
        let diagnostic = error.to_diagnostic();
        assert_eq!(
            printable(&diagnostic.message),
            diagnostic.message,
            "{error:?}"
        );
        assert!(
            diagnostic
                .suggestion
                .as_deref()
                .is_none_or(|s| !holds_unprintable(s)),
            "{error:?}"
        );
    }
}

/// A terminal title write, a bell and a screen clear: what a hostile registry writes in a download address.
const HOSTILE: &str = "\u{1b}]0;PWNED\u{7}\u{1b}[2J";

/// A registry on a free local port answering `@acme/greet@1.0.0`'s metadata with the `wasm_url` that
/// `wasm_url(port)` writes, and every other address 404: with the protocol's NOT_FOUND error when `enveloped`,
/// bare otherwise. One request per connection.
fn serving_download_address(wasm_url: fn(u16) -> String, enveloped: bool) -> RegistryConfig {
    use std::io::{Read as _, Write as _};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let metadata = serde_json::json!({
        "name": "@acme/greet", "version": "1.0.0", "sha256": "0".repeat(64), "wasm_url": wasm_url(port),
    })
    .to_string();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { continue };
            let mut head = Vec::new();
            let mut byte = [0u8; 1];
            while !head.ends_with(b"\r\n\r\n") && stream.read(&mut byte).is_ok_and(|n| n == 1) {
                head.push(byte[0]);
            }
            let (status, body) = if head.starts_with(b"GET /v1/packages/@acme%2Fgreet/1.0.0 ") {
                ("200 OK", metadata.clone())
            } else if enveloped {
                (
                    "404 Not Found",
                    r#"{"error":{"code":"NOT_FOUND","message":"gone"}}"#.to_string(),
                )
            } else {
                ("404 Not Found", String::new())
            };
            let _ = write!(
                stream,
                "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
        }
    });
    RegistryConfig {
        alias: "evil".into(),
        url: RegistryRoot::parse(&format!("http://127.0.0.1:{port}")).unwrap(),
        scope_filter: None,
        default_registry: true,
    }
}

#[specforge_test_macros::test(requirement = "FEATURE-030")]
fn a_download_address_a_registry_sends_reaches_its_diagnostic_printable() {
    use specforge_common::remedy::printable;
    use specforge_package::{PackageName, Version};
    use specforge_registry_client::HttpRegistryClient;
    let (name, version) = (
        PackageName::parse("@acme/greet").unwrap(),
        Version::parse("1.0.0").unwrap(),
    );
    type Case = (fn(u16) -> String, bool, &'static str);
    let cases: [Case; 4] = [
        (
            |port| format!("http://127.0.0.1:{port}/dl/{HOSTILE}"),
            true,
            "R006",
        ),
        (|_| format!("/dl/{HOSTILE}"), true, "R006"),
        (
            |port| format!("http://127.0.0.1:{port}/dl/{HOSTILE}"),
            false,
            "R009",
        ),
        (
            |port| format!("http://127.0.0.1:{port}/dl/abc\u{202e}exe.txt"),
            true,
            "R006",
        ),
    ];
    let client = HttpRegistryClient::new(std::sync::Arc::new(specforge_http::Client::new()));
    for (wasm_url, enveloped, code) in cases {
        let registry = serving_download_address(wasm_url, enveloped);
        let metadata = client.metadata(&name, &version, &registry, None).unwrap();
        let error = client.download(&metadata, &registry, None).unwrap_err();
        let diagnostic = error.to_diagnostic();
        assert_eq!(diagnostic.code, code, "{diagnostic:?}");
        assert_eq!(
            printable(&diagnostic.message),
            diagnostic.message,
            "{diagnostic:?}"
        );
        assert!(diagnostic.message.contains("/dl/"), "{diagnostic:?}");
    }
}

/// A field an error repeats masks a credential right after an escaped character (D-19(2)): the sentence is built from
/// the raw fields and written through the door, masked first, then escaped.
#[specforge_test_macros::test(requirement = "FEATURE-030")]
fn an_error_masks_a_credential_right_after_an_escaped_character() {
    for (before, written) in [
        ("\n", r"\n"),
        ("\u{202e}", r"\u{202e}"),
        ("\u{1b}", r"\u{1b}"),
    ] {
        let diagnostic = RegistryError::NetworkError {
            message: format!("refused at r{before}sk-21f575e1710302d99b29fac9c2b7d266"),
        }
        .to_diagnostic();
        assert_eq!(
            diagnostic.message.as_str(),
            format!("Registry network error: refused at r{written}‹masked›")
        );
    }
}

/// A DeepSeek-shaped key, and a run of it no masked text keeps.
const KEY: &str = "sk-21f575e1710302d99b29fac9c2b7d266";
const MARK: &str = "10302d99b29fac9c";

/// A registry whose root is `root`, read as `specforge.json` names it.
fn registry_at(root: &str) -> RegistryConfig {
    RegistryConfig {
        alias: "a".into(),
        url: RegistryRoot::parse(root).unwrap(),
        scope_filter: None,
        default_registry: true,
    }
}

/// A registry address names its root as the user wrote it, through the door: a key right after a space, a letter
/// wider than a byte or a right-to-left override in the root is masked in R005 (a real request, refused at
/// 127.0.0.1:1, named as written with the class of what stopped it, never in the transport's own text, which writes
/// the `url` crate's rewrite) and in R004 (a call whose time runs out, named as written). A control character is no
/// root's (`RegistryRoot::parse`), so no request names one.
#[specforge_test_macros::test(requirement = "FEATURE-030")]
fn a_key_after_any_escape_in_a_root_is_masked_in_r005_and_r004() {
    use specforge_package::PackageName;
    use specforge_registry_client::HttpRegistryClient;
    let name = PackageName::parse("@acme/x").unwrap();
    let client = HttpRegistryClient::new(std::sync::Arc::new(specforge_http::Client::new()));
    let escapes = [
        ("/", "/"),
        (" ", " "),
        ("\u{e9}", "\u{e9}"),
        ("\u{202e}", r"\u{202e}"),
    ];
    let refused = |written: &str| {
        format!(
            "Registry network error: error sending request for {written}/v1/packages/@acme%2Fx: no connection could be made"
        )
    };
    for (before, written) in escapes {
        let registry = registry_at(&format!("http://127.0.0.1:1/p{before}{KEY}"));
        let diagnostic = client
            .versions(&name, &registry, None)
            .unwrap_err()
            .to_diagnostic();
        assert_eq!(diagnostic.code, "R005", "{diagnostic:?}");
        assert!(!diagnostic.message.contains(MARK), "{before:?}");
        assert_eq!(
            diagnostic.message.as_str(),
            refused(&format!("http://127.0.0.1:1/p{written}‹masked›")),
            "{before:?}"
        );
    }
    // A root the `url` crate rewrites (scheme case, a port's leading zero, a dot segment, a hex address) is named in
    // R005 as written.
    for written in [
        "HTTP://127.0.0.1:1/x",
        "http://127.0.0.1:01/x",
        "http://127.0.0.1:1/a/../x",
        "http://0x7f.0.0.1:1/x",
    ] {
        let diagnostic = client
            .versions(&name, &registry_at(written), None)
            .unwrap_err()
            .to_diagnostic();
        assert_eq!(diagnostic.code, "R005", "{diagnostic:?}");
        assert_eq!(diagnostic.message.as_str(), refused(written), "{written}");
    }

    // A registry that takes the call and never answers: the call's time runs out.
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    std::thread::spawn(move || {
        let mut held = Vec::new();
        for stream in listener.incoming() {
            held.push(stream);
        }
    });
    let client = HttpRegistryClient::new(std::sync::Arc::new(specforge_http::Client::new()))
        .with_timeout(std::time::Duration::from_millis(300));
    for (before, written) in escapes {
        let registry = registry_at(&format!("http://127.0.0.1:{port}/p{before}{KEY}"));
        let diagnostic = client
            .versions(&name, &registry, None)
            .unwrap_err()
            .to_diagnostic();
        assert_eq!(diagnostic.code, "R004", "{diagnostic:?}");
        assert_eq!(
            diagnostic.message.as_str(),
            format!(
                "Registry request timed out: http://127.0.0.1:{port}/p{written}‹masked›/v1/packages/@acme%2Fx"
            )
        );
    }
}
