use super::*;

/// A project of `text` on `@gsd/core` and its required peer.
async fn gsd(text: &str) -> (Session, String, tempfile::TempDir) {
    Session::with_extensions(&["@specforge/checks", "@gsd/core"], "test.spec", text).await
}

#[tokio::test]
async fn e2e_semantic_tokens_non_empty() {
    let (mut client, uri, _dir) = gsd("requirement AUTH-01 \"A\" {\n  text \"t\"\n}\n").await;
    let resp = client.semantic_tokens_full(&uri).await;
    let result = &resp["result"];
    assert!(!result.is_null(), "Expected semantic tokens result");
    let data = result["data"].as_array().unwrap();
    assert!(!data.is_empty(), "Expected non-empty semantic tokens data");
}

#[tokio::test]
async fn e2e_semantic_tokens_delta_encoded() {
    let (mut client, uri, _dir) = gsd("requirement AUTH-01 \"A\" {\n  text \"t\"\n}\n").await;
    let resp = client.semantic_tokens_full(&uri).await;
    let data = resp["result"]["data"].as_array().unwrap();
    // Semantic tokens are encoded as groups of 5 integers:
    // [deltaLine, deltaStart, length, tokenType, tokenModifiers]
    assert!(
        data.len() % 5 == 0,
        "Token data length should be multiple of 5"
    );
    // First token's deltaLine must parse as u64 (non-negative by type)
    if !data.is_empty() {
        data[0]
            .as_u64()
            .expect("deltaLine should be a non-negative integer");
    }
    // All delta values should be non-negative (they're unsigned in the protocol)
    for chunk in data.chunks(5) {
        let delta_line = chunk[0].as_u64();
        let delta_start = chunk[1].as_u64();
        assert!(delta_line.is_some(), "deltaLine should be a number");
        assert!(delta_start.is_some(), "deltaStart should be a number");
    }
}

#[tokio::test]
async fn e2e_semantic_tokens_keyword_type() {
    let (mut client, uri, _dir) = gsd("requirement AUTH-01 \"A\" {}\n").await;
    let resp = client.semantic_tokens_full(&uri).await;
    let data = resp["result"]["data"].as_array().unwrap();
    // First token should be "requirement" entity kind at line 0, col 0
    // tokenType index 1 = type (entity kind keywords)
    assert!(data.len() >= 5, "Expected at least one token");
    let first_token_type = data[3].as_u64().unwrap();
    assert_eq!(
        first_token_type, 1,
        "First token should be type (entity kind, index 1)"
    );
}

// C4-02b regression: with multi-byte characters on earlier lines, token
// positions must be UTF-16 (not bytes) and deltas must stay monotonic.
#[tokio::test]
async fn e2e_semantic_tokens_multibyte_lines_use_utf16() {
    // The em-dash and ü sit ON the token line, after the `requirement` keyword.
    // Assert the exact UTF-16 start and length of the token they form.
    let (mut client, uri, _dir) = gsd("requirement –ü foo {\n}\n").await;
    let resp = client.semantic_tokens_full(&uri).await;
    let data = resp["result"]["data"].as_array().expect("token data array");

    // Decode the delta encoding into absolute (line, start) pairs and verify
    // a line-0 token starts at the UTF-16 column it is written at.
    let mut line = 0u64;
    let mut col = 0u64;
    let mut decoded: Vec<(u64, u64, u64)> = Vec::new();
    for chunk in data.chunks(5) {
        let dl = chunk[0].as_u64().unwrap();
        let ds = chunk[1].as_u64().unwrap();
        let len = chunk[2].as_u64().unwrap();
        if dl > 0 {
            line += dl;
            col = ds;
        } else {
            col += ds;
        }
        decoded.push((line, col, len));
    }

    // `requirement` starts at UTF-16 col 0 on line 0 and ends at col 11.
    // The multibyte token "–ü" sits at UTF-16 col 12 with UTF-16 length 2:
    // byte-column emission would report len 5 (3 + 2 bytes), and the `foo`
    // after it at byte col 18 instead of its UTF-16 col 15.
    let tok_on_line0: Vec<(u64, u64, u64)> = decoded
        .iter()
        .filter(|(l, _, _)| *l == 0)
        .copied()
        .collect();
    assert!(
        tok_on_line0.contains(&(0, 12, 2)),
        "the –ü token must be UTF-16 col 12 len 2 (byte emission: len 5); got {:?}",
        tok_on_line0
    );

    // Deltas within a line must be monotonic (absolutely sorted conversion).
    let mut prev = (0u64, 0u64);
    for (l, c, _) in &decoded {
        if *l == prev.0 {
            assert!(
                *c >= prev.1,
                "deltaStart must be non-decreasing within a line"
            );
        }
        prev = (*l, *c);
    }
}

/// Decode delta-encoded semantic tokens into `(line, col, length, type name)`
/// using the legend the server sent at `initialize`.
fn decode_tokens(init: &Value, data: &[Value]) -> Vec<(u64, u64, u64, String)> {
    let legend: Vec<&str> =
        init["result"]["capabilities"]["semanticTokensProvider"]["legend"]["tokenTypes"]
            .as_array()
            .expect("initialize legend tokenTypes")
            .iter()
            .map(|t| t.as_str().unwrap())
            .collect();
    let (mut line, mut col) = (0u64, 0u64);
    data.chunks(5)
        .map(|chunk| {
            let dl = chunk[0].as_u64().unwrap();
            let ds = chunk[1].as_u64().unwrap();
            if dl > 0 {
                line += dl;
                col = ds;
            } else {
                col += ds;
            }
            let ty = legend[chunk[3].as_u64().unwrap() as usize].to_string();
            (line, col, chunk[2].as_u64().unwrap(), ty)
        })
        .collect()
}

/// The token types an in-process extension declares are encoded against the
/// legend `initialize_result` advertises; a type no legend carries falls back.
/// In process, not over the wire: the e2e `Session` serves only the project's
/// own runtime, and no surviving builtin declares a semantic token.
#[spec(requirement = "FEATURE-121")]
fn semantic_tokens_declaration_uses_kind_semantic_token() {
    let text = "port repo \"Repo\" {\n}\n\ninvariant always \"Always\" {\n}\n\naxiom excluded \"Excluded\" {\n}\n";
    // port -> interface, invariant -> property; axiom -> constant, which no legend carries.
    let served = crate::served::Served::new(&[("test.spec", text)])
        .extension("@test/tokens", |c| {
            for (kind, token) in [
                ("port", "interface"),
                ("invariant", "property"),
                ("axiom", "constant"),
            ] {
                c.kind(kind, |k| {
                    k.semantic_token(token);
                });
            }
        })
        .open(&["test.spec"]);
    let Some(tower_lsp::lsp_types::SemanticTokensResult::Tokens(tokens)) =
        specforge_lsp::answers::semantic_tokens(&served.state(), &served.uri("test.spec"))
    else {
        panic!("tokens are served for an open document");
    };
    let init = json!({"result": specforge_lsp::initialize_result()});
    let data = serde_json::to_value(&tokens).unwrap()["data"].clone();
    let tokens = decode_tokens(&init, data.as_array().unwrap());

    let at = |line: u64, col: u64| {
        tokens
            .iter()
            .find(|(l, c, _, _)| (*l, *c) == (line, col))
            .map(|(_, _, _, ty)| ty.as_str())
            .unwrap_or_else(|| panic!("no token at {line}:{col} in {tokens:?}"))
    };
    assert_eq!(at(0, 0), "type", "`port` keyword");
    assert_eq!(at(0, 5), "interface", "`repo` takes port's semantic_token");
    assert_eq!(
        at(3, 10),
        "property",
        "`always` takes invariant's semantic_token"
    );
    assert_eq!(
        at(6, 6),
        "function",
        "`excluded`: constant is not in the legend"
    );
}
