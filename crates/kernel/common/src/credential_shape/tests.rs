use super::*;

#[test]
fn a_url_s_user_information_and_a_known_token_are_credentials() {
    let classic = format!("ghp_{}", "LEAKTOKENVALUE0123456789abcdefABCDEF");
    // 22 characters, `_`, 59 characters
    let fine = format!(
        "github_pat_11ABCDEFG0123456789ABC_{}",
        &"a1B2".repeat(15)[..59]
    );
    for text in [
        "https://bob:LEAK_REGPASS@reg.example",
        "https://u:p@h.example/x",
        "git+https://u:p@h.example/x",
        "https://ghp_0123456789abcdefABCD@github.com/x",
        classic.as_str(),
        &format!("token {fine}"),
        "glpat-LEAKGITLAB0123456789",
        "xoxb-123456789-abc",
        "sk-proj-0123456789abcdefghIJKLMNopqrstuv",
        "AKIAIOSFODNN7EXAMPLE",
        "ASIAIOSFODNN7EXAMPLE",
    ] {
        assert!(holds_a_credential(text), "{text}");
        assert!(redacted(text).contains(MASK), "{text}");
    }
    assert_eq!(
        redacted("https://bob:pw@reg.example/v1"),
        "https://‹masked›@reg.example/v1"
    );
    assert_eq!(redacted(&format!("x {classic} y")), "x ‹masked› y");
}

/// Each issuer's real token format: its prefix and the length of the body that follows it in a token it issues
/// (exact for GitHub and AWS, the fewest for the rest).
const REAL: &[(&str, usize)] = &[
    // GitHub: a classic token is the prefix and 36 base62 characters; a fine-grained PAT is 82 after its prefix.
    ("ghp_", 36),
    ("gho_", 36),
    ("ghu_", 36),
    ("ghs_", 36),
    ("ghr_", 36),
    ("github_pat_", 82),
    // GitLab: a personal access token is `glpat-` and 20 characters.
    ("glpat-", 20),
    // OpenAI and Anthropic: `sk-` and 32 or more (`sk-proj-…`, `sk-ant-…`).
    ("sk-", 32),
    // AWS: an access key id is `AKIA` or `ASIA` and 16 characters.
    ("AKIA", 16),
    ("ASIA", 16),
];

#[test]
fn every_issuer_s_real_token_is_a_credential_and_every_slack_token_type_is() {
    for (prefix, real) in REAL {
        let body = if prefix.starts_with("AS") || prefix.starts_with("AK") {
            "A1B2".repeat(30)
        } else {
            "A1b2".repeat(30)
        };
        let token = format!("{prefix}{}", body.get(..*real).unwrap());
        assert!(holds_a_credential(&token), "{token}");
        assert_eq!(redacted(&format!("v={token};")), "v=‹masked›;", "{token}");
    }
    // Slack: `xox` and the token type (a, b, e, p, r, s), or `xapp`, then a numeric id ended by `-`.
    for kind in ["xoxa", "xoxb", "xoxe", "xoxp", "xoxr", "xoxs", "xapp"] {
        let token = format!("{kind}-1234567890-LEAKSLACKTOKEN");
        assert!(holds_a_credential(&token), "{token}");
    }
    assert_eq!(
        redacted("xoxe.xoxp-1-LEAKREFRESH0123456789"),
        "xoxe.‹masked›"
    );
    for plain in [
        "xox-1234567890-abc",
        "xoxB-1234567890-abc",
        "xoxo-1234567890-abc",
        "xoxb-abc-1234567890",
        "xapp",
        "glpat-short",
        // one character short and one long of GitHub's 36
        "ghp_A1b2A1b2A1b2A1b2A1b2A1b2A1b2A1b2A1b",
        "ghp_A1b2A1b2A1b2A1b2A1b2A1b2A1b2A1b2A1b2A",
        "AKIA0123456789ABCDEF0",
        "AKIAlower0123456789a",
    ] {
        assert!(!holds_a_credential(plain), "{plain}");
    }
}

/// A key of a fixed format is masked beside a `-` or a `_` that joins it to other text, on either side and on both, and
/// only its own characters are (D-35(2)): the words beside it stay, and so does a key of one character fewer or more, or
/// one another letter runs into. GitLab's body holds joiners itself, so what follows it is masked with it.
#[test]
fn a_key_of_a_fixed_format_is_masked_beside_a_joiner_and_nothing_else_is() {
    let keys = [
        "ghp_A1b2A1b2A1b2A1b2A1b2A1b2A1b2A1b2A1b2",
        "gho_A1b2A1b2A1b2A1b2A1b2A1b2A1b2A1b2A1b2",
        "ghu_A1b2A1b2A1b2A1b2A1b2A1b2A1b2A1b2A1b2",
        "ghs_A1b2A1b2A1b2A1b2A1b2A1b2A1b2A1b2A1b2",
        "ghr_A1b2A1b2A1b2A1b2A1b2A1b2A1b2A1b2A1b2",
        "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",
        "AKIA0123456789ABCDEF",
        "ASIA0123456789ABCDEF",
    ];
    for key in keys {
        for before in ["backup-", "prod_", "a-b_c--", "-", "_", "github_pat_"] {
            for after in ["", "-old", "_old", "-", "_", "_2024-Q3", "--x"] {
                assert_eq!(
                    redacted(&format!("{before}{key}{after}")),
                    format!("{before}‹masked›{after}")
                );
            }
            // Joined to a letter or a digit it is no key: `xghp_…`, and one longer or shorter.
            for not in [format!("{before}x{key}"), format!("{before}{key}Z")] {
                assert_eq!(redacted(&not), not);
            }
            let short = format!("{before}{}", &key[..key.len() - 1]);
            assert_eq!(redacted(&short), short);
        }
    }
    let [one, two, ..] = keys;
    assert_eq!(
        redacted(&format!("{one}-{two}_{one}")),
        "‹masked›-‹masked›_‹masked›"
    );
    assert_eq!(
        redacted("backup-glpat-A1b2A1b2A1b2A1b2A1b2-old"),
        "backup-‹masked›"
    );
    // A looser family keeps its boundary: `sk-` and Slack's inside a run are words, D-24(1)'s phrases whole.
    for whole in [
        "task-sk-21f575e1710302d99b29fac9c2b7d266",
        "my_xoxb-1234567890-LEAKSLACKTOKEN",
        "ask-Release-Notes-2024-Q3-Final-Draft-v2x",
        "backup-glpat-short",
    ] {
        assert_eq!(redacted(whole), whole);
    }
    // One inside a user information is the user information's, and one behind an escape is found.
    assert_eq!(
        redacted(&format!("https://ci:x-{one}@h/a-{one}")),
        "https://‹masked›@h/a-‹masked›"
    );
    assert_eq!(redacted(&format!("\\tci-{one}")), "\\tci-‹masked›");
}

#[test]
fn a_url_s_user_information_runs_to_the_last_at_of_its_authority() {
    for (text, shown) in [
        (
            "https://bob:p@ss@h.example/x",
            "https://‹masked›@h.example/x",
        ),
        (
            "'https://u:p1@p2@h' is not a host",
            "'https://‹masked›@h' is not a host",
        ),
        (
            "https://bob:LEAKA@LEAKB@reg.example?q=a@b#c@d",
            "https://‹masked›@reg.example?q=a@b#c@d",
        ),
        (
            "https://u:p@h.example/a@b",
            "https://‹masked›@h.example/a@b",
        ),
        (
            "a http://u:p@h and git+ssh://v:q@w@k",
            "a http://‹masked›@h and git+ssh://‹masked›@k",
        ),
    ] {
        assert_eq!(redacted(text), shown, "{text}");
    }
    for plain in [
        "ssh://git@github.com/acme/x@y",
        "git@github.com:acme/x",
        "a@b@c.example",
        // no `scheme://`: no authority, so no user information
        "u:LEAKPW1@LEAKPW2@h.example",
        "the coverage fact 'cov:@src/gen.rs' names no item",
        // a `://` with no letter before it: no scheme
        "1://u:p@h.example",
        "+-.://u:p@h.example",
    ] {
        assert!(!holds_a_credential(plain), "{plain}");
    }
}

#[test]
fn a_plain_value_is_none() {
    for text in [
        "https://reg.example/v1",
        "ssh://git@github.com/acme/x",
        "git@github.com:acme/x",
        "a.example",
        "task-list",
        "sk-learn",
        "AKIA",
        "main",
    ] {
        assert!(!holds_a_credential(text), "{text}");
        assert!(matches!(redacted(text), Cow::Borrowed(_)), "{text}");
    }
}

#[test]
fn a_value_is_redacted_at_every_depth_and_kept_otherwise() {
    let value = serde_json::json!({
        "ghp_0123456789abcdefABCD0123456789abcdef": ["main", {"url": "https://bob:pw@h.example/x"}],
        "image": "nginx:1.25@sha256:abc",
        "n": 1,
        "b": true,
    });
    assert_eq!(
        redacted_value(&value),
        serde_json::json!({
            "‹masked›": ["main", {"url": "https://‹masked›@h.example/x"}],
            "image": "nginx:1.25@sha256:abc",
            "n": 1,
            "b": true,
        })
    );
    assert_eq!(
        redacted_value(&redacted_value(&value)),
        redacted_value(&value)
    );
}

/// The values a review found masked though none is a credential: an id with a scheme and no authority, an image
/// digest, a package specifier, a mail address, a Rust path, and words that only start like a Slack or an OpenAI
/// token. Each is shown whole.
#[test]
fn a_value_that_only_looks_like_one_is_shown_whole() {
    let mut masked = Vec::new();
    for text in [
        "cov:js:@acme/core/src/index.ts::add",
        "docker.io/library/nginx:1.25@sha256:abc",
        "npm:lodash@4.17.21",
        "mailto:bob@example.com",
        "std::vec::Vec@1",
        "xoxo-hugs-and-kisses",
        "user@example.com",
        "pkg:npm/%40acme/core@1.0.0",
        "the origin \"docker.io/library/nginx:1.25@sha256:abc\" names no file",
        "u:p@h.example",
    ] {
        let Cow::Borrowed(_) = redacted(text) else {
            masked.push(format!("{text} -> {}", redacted(text)));
            continue;
        };
        assert!(!holds_a_credential(text), "{text}");
    }
    assert!(masked.is_empty(), "{masked:#?}");
}

/// Every `sk-` family masked and every look-alike whole, in one table (`true`: a key, masked; `false`: words,
/// shown whole). The families: OpenAI's `proj-`, `svcacct-`, `admin-` and `None-` keys (their bodies hold `_` and
/// `-`), Anthropic's `ant-api03-`, `ant-admin01-` and `ant-oat01-`, OpenRouter's `or-v1-`, DeepSeek's 32 hex,
/// OpenAI's legacy 48 and a bare random body (LiteLLM's `token_urlsafe`), with bodies holding `_` and `-`, and
/// GitHub's fine-grained `github_pat_`. The look-alikes: phrases, every segment between `-` and `_` a word, bare or
/// after a family word, and bodies one short of their family's length.
const SECRET_KEYS: &[(&str, bool)] = &[
    (
        "sk-proj-LEAKPROJ0123456789ab_cd-efT3BlbkFJghijklMNOPqrst4567",
        true,
    ),
    ("sk-proj-A1b2A1b2A1b2A1b2A1b2A1b2A1b2A1b2", true),
    (
        "sk-svcacct-LEAKSVC0123456789ab_cd-efT3BlbkFJghijklMNOPqrst4567",
        true,
    ),
    ("sk-svcacct-A1b2A1b2A1b2A1b2A1b2A1b2A1b2_-b2", true),
    (
        "sk-admin-LEAKADMIN0123456789ab_cd-efT3BlbkFJghijklMNOPqrst4567",
        true,
    ),
    ("sk-admin-A1b2A1b2A1b2A1b2A1b2A1b2A1b2A1b2", true),
    (
        "sk-None-LEAKNONE0123456789abcdefT3BlbkFJghijklMNOPqrst4567",
        true,
    ),
    (
        "sk-None-Ab3_dEf9-hIjKlMn0pQrStUvWxT3BlbkFJAbCdE-fGhIjKlMn0pQ",
        true,
    ),
    (
        "sk-ant-api03-LEAKANT0123456789ab_cd-efGHIJklmnOPQRstuvWXYZ0123456789abcdefAA",
        true,
    ),
    (
        "sk-ant-admin01-LEAKANTADM0123456789ab_cd-efGHIJklmnOPQRstuvWXYZ0123456789AA",
        true,
    ),
    (
        "sk-ant-oat01-LEAKANTOAT0123456789ab_cd-efGHIJklmnOPQRstuvWXYZ0123456789AA",
        true,
    ),
    ("sk-ant-api03-A1b2A1b2A1b2A1b2A1b2A1b2A1b2-1b2AA", true),
    (
        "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",
        true,
    ),
    ("sk-or-v1-A1b2A1b2A1b2A1b2A1b2A1b2A1b2A1b2", true),
    ("sk-21f575e1710302d99b29fac9c2b7d266", true),
    ("sk-LEAKLEGACY01234567T3BlbkFJabcdefghij0123456789", true),
    ("sk-A1b2A1b2A1b2A1b2A1b2T3BlbkFJA1b2A1b2A1b2A1b2A1b2", true),
    ("sk-LEAKSKEY0123456789abcdef", true),
    // D-13 and RR6-03: words joined by `-` after a bare `sk-`, and a `sk-` inside a word.
    ("sk-learn", false),
    ("sk-learn-pipeline-fraud", false),
    ("sk-Fraud-Model-2024-Q3-v1", false),
    ("sk-Release-Notes-2024-Final", false),
    ("sk-2024-roadmap", false),
    ("task-sk-1", false),
    // RR7-04: words joined by `-` after a family word.
    ("sk-admin-Dashboard-v2-Final", false),
    ("sk-proj-Roadmap-2024-Q3-Notes", false),
    ("sk-ant-Colony-Report-2024-v2", false),
    ("sk-None-Release-Notes-2024-Q3", false),
    ("sk-proj-roadmap-and-pipeline-notes", false),
    // RR8-06: a long phrase after a family word, 32 or more characters.
    ("sk-admin-Dashboard-Release-Notes-2024-Q3-Final", false),
    ("sk-proj-Quarterly-Roadmap-Review-2024-Q3-Notes", false),
    ("sk-ant-Colony-Survey-Report-2024-Region-North-v2", false),
    ("sk-None-Release-Notes-For-Version-2024-Q3-Final", false),
    // RR9-05: the same phrases joined by `_` (or by both) are words too, bare or after a family word.
    ("sk-proj-Quarterly_Roadmap_Review_2024_Q3_Notes", false),
    ("sk-admin-Dashboard_Release_Notes_2024_Q3_Final", false),
    ("sk-ant-Colony_Survey_Report_2024_Region_North_v2", false),
    ("sk-None-Release_Notes_For_Version_2024_Q3_Final", false),
    ("sk-svcacct-Service_Account-Rotation_Notes_2024_Q3", false),
    ("sk-Release_Notes_2024_Q3_Final_Draft", false),
    // D-24(1): a phrase is two or more segments, each `Word`, `word`, `WORD`, all digits or a tag (a letter and one
    // or two digits); one segment that is none of them (a third digit, a digit inside a word, a capital inside a
    // word, an empty segment between two joiners) makes the body a key.
    ("sk-proj-Quarterly-Roadmap-Review-2024-Q3-v10", false),
    ("sk-proj-QUARTERLY_roadmap_Review_2024_q3_NOTES", false),
    ("sk-proj-Quarterly-Roadmap-Review-2024-Q3-v100", true),
    ("sk-proj-Quarterly-Roadmap-Review-2024-Q3-N0tes", true),
    ("sk-proj-Quarterly_Roadmap_Review_2024_Q3_iPhone", true),
    ("sk-proj-Quarterly-Roadmap--Review-2024-Q3-Notes", true),
    ("sk-Release-Notes-2024-Q3-Final-Draft-v2", false),
    ("sk-Release-Notes-2024-Q3-Final-Draft-v2x", true),
    // RR10-01: LiteLLM's bare `sk-` and `token_urlsafe`, a base64url body holding `_` and no `-`.
    ("sk-pUcvUHI2TNjrIO_NemOX6G", true),
    ("sk-gK2C7XV9EI_swgq7OTHFJu", true),
    ("sk-D7APvkqOfvpuD5Bmosmw6_", true),
    ("sk-55YQh9NFswB1R08bmzeAwoSR4o_wKmXY", true),
    // RR10-02: real-shaped Anthropic and `None-` keys whose base64url body holds no 16 characters between joiners.
    (
        "sk-ant-api03-72yIooONY2l1IQI--CFN_7xYNwbv-Roy31rumE6_a1Wy0eK_atP3vJmtOQ-rTdc-XdjZ2GZQkKi29o_bC_h-e383EHRgyAA",
        true,
    ),
    (
        "sk-ant-admin01-NQ3uwLlrG0a7h__MTBWwRQBbW-B-dAzaLz5wNNiK_3-ArRZy64BqUsh_LkTM33Qx_TPu-3B3be28jS-K3Mmg-l8ENbvfJAA",
        true,
    ),
    (
        "sk-ant-oat01-Vmyvpy-465CebYc_IOVSwzpyCshW_lHepQrP-kSd4Qz_b15I56I7_2-hm_YxKc5SYVMdUWf_ioioj-yiqSs_Jk4zWW9jMAA",
        true,
    ),
    (
        "sk-None-qZFHfyDDAf7stqf_wWPST3BlbkFJh-IghC-T_D0ErYUh-u38",
        true,
    ),
    // Real keys whose base64url body holds `_` and `-`, and GitHub's fine-grained token, whose body holds `_`.
    (
        "sk-proj-LEAKh4elx_34l2HBW8NUylHDAD4Gvs_4xNW6gCRxnEIAj0l-uaEVHOHAuMaNiHq9gByDZ9_wV7wQjlKA7GA1fEUFZ4u5Fbzy8MIi6_b0CQdar20lPasYhknq4XmyQnev7X-wWE5FG9i9d1LudOqFFSFJLMVG",
        true,
    ),
    (
        "sk-svcacct-LEAKGscbl60_gAsn8YoyzH3wjraPgFzLuuIOoG6-mmb6vcsAuT527b_zH5aG4Xry3uvbPuHVv2B4qjDVnJNSfXNBC_hggbnH6X63uMRtsXqQl7y88MF7EfmYHHKXQjyoVIOFUb6GKzo776g2A28eizMGdFR",
        true,
    ),
    (
        "sk-admin-LEAKe_gCAJfPZAcFWo0SL_PmISgxEFEIGqQ0sM3doCXt9g7A72k6HGOTJLlf-qzEaMQJFJDhmgeEbOGoxPsjFwsYJZlIUC85Kv4_ALTm5Vb7DoSH2JKiS51tKsYzyVhbwzzufh1CrLQqiGGyQrwlZaLmyYH3",
        true,
    ),
    (
        "sk-None-LEAKqRG_Q7Ifj2T3hdYcBYr7iO_RB8jpWMs44YrCJjoybKlx",
        true,
    ),
    (
        "sk-ant-api03-LEAKoNIvBMW_MpOf7ByBJkw9B-HMWAc2McRbYgZi2tlbjKIYN_u7shlODgXAcvhMhmE6aSaM1tlqZ_SeB0YcONhxR1nMZAA",
        true,
    ),
    (
        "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",
        true,
    ),
    // A body that is no phrase and as long as its family's is a key whatever its letters: OpenRouter's 63 hex,
    // DeepSeek's 31, a body of one case.
    (
        "sk-or-v1-9849dd7b7fa51192a6acecc22986f3c93749a2582d4aab78aed7b408a756c46",
        true,
    ),
    ("sk-21f575e1710302d99b29fac9c2b7d26", true),
    ("sk-abcdefabcdefabcdefabcdefabcdefabcdef", true),
    // A bare key whose random body starts with a family word is a key by the bare reading (RR11-01): either reading
    // that says key masks it. A body of 31 after a family word is 36 after `sk-`, so it is one.
    ("sk-proj-A1b2A1b2A1b2A1b2A1b2A1b2A1b2A1b", true),
    ("sk-ant-TTti5OO-Wgx3YvCnErV2lNbTjlsi", true),
    ("sk-ant-29QJGy6e-c1nob-irS", true),
    ("sk-None-_xyRuo-Xu4YdV5H9jgngvEewc27", true),
    ("sk-proj-Zld52zOKkpNMYvJL_", true),
    // one short of both readings' length: 19 after a bare `sk-`, family word included
    ("sk-ant-A1b2A1b2A1b2A1b", false),
    ("sk-A1b2A1b2A1b2A1b2A1b", false),
    ("sk-A1b2A1b2A1b2A1b2A1b2", true),
];

/// The door: a value is redacted on its raw text, then escaped, so a credential right after a control, a
/// bidirectional or a C1 character is masked whatever escape that character is written as.
#[test]
fn a_value_is_redacted_raw_then_escaped() {
    const KEY: &str = "sk-21f575e1710302d99b29fac9c2b7d266";
    for (before, written) in [
        ("\n", r"\n"),
        ("\t", r"\t"),
        ("\r", r"\r"),
        ("\u{202e}", r"\u{202e}"),
        ("\u{1b}", r"\u{1b}"),
        ("\u{9b}", r"\u{9b}"),
    ] {
        assert_eq!(
            crate::remedy::printable(&format!("a{before}{KEY}")),
            format!("a{written}‹masked›")
        );
    }
    // Escaped first, the `n` of `\n` would start the run, which is no token, and a later mask would find no key; but
    // the escape masked first (D-25), so escaped text turned back by hand and masked again is the same masked text.
    for escape in [crate::remedy::printable, crate::remedy::printable_lines] {
        let escaped_first =
            redacted(&escape(&format!("a\n\u{202e}{KEY}")).to_string()).into_owned();
        assert!(!escaped_first.contains(KEY), "{escaped_first}");
        assert_eq!(escaped_first, escape(&format!("a\n\u{202e}{KEY}")));
    }
    // What an escape outside common writes, the letter of `\n` before the key, is masked too: the mask reads the
    // escape as a boundary (D-27(2)).
    assert_eq!(redacted(&format!("a\\n{KEY}")), "a\\n‹masked›");
    assert_eq!(
        crate::remedy::printable("sk-learn-pipeline\u{202e}x"),
        r"sk-learn-pipeline\u{202e}x"
    );
}

#[test]
fn every_sk_family_is_masked_and_every_look_alike_is_whole() {
    let wrong: Vec<String> = SECRET_KEYS
        .iter()
        .filter_map(|(text, key)| {
            let quoted = format!("\"!{text}\"");
            let shown = redacted(&quoted);
            let masked = shown == "\"!‹masked›\"";
            (masked != *key || holds_a_credential(text) != *key)
                .then(|| format!("{text} -> {shown}"))
        })
        .collect();
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// Where a value is an authority by its place (a host the project writes), its user information is one without a
/// scheme written: `u:p1@p2@h` keeps only its host.
#[test]
fn an_authority_s_user_information_is_masked_without_a_scheme() {
    assert_eq!(
        redacted_authority("u:LEAKPW1@LEAKPW2@h.example"),
        "‹masked›@h.example"
    );
    assert_eq!(redacted_authority("git@github.com"), "git@github.com");
    assert_eq!(redacted_authority("a.example"), "a.example");
    assert_eq!(
        redacted_authority("https://u:p@h.example/x"),
        "https://‹masked›@h.example/x"
    );
}

/// A URL right after a character of more than one byte (a right-to-left override, an accented letter) is read
/// where its scheme starts, not in the middle of that character: its user information is masked, and nothing
/// panics.
#[test]
fn a_url_right_after_a_wide_character_is_masked() {
    for before in ["\u{202e}", "é", "\u{1F512}"] {
        let text = format!("d{before}https://u:LEAKUIP1@LEAKUIP2@h.example/x");
        assert_eq!(
            redacted(&text),
            format!("d{before}https://‹masked›@h.example/x")
        );
        assert!(holds_a_credential(&text), "{before}");
    }
    assert_eq!(
        crate::remedy::printable("d\u{202e}https://u:LEAKUIP1@LEAKUIP2@h.example/x"),
        r"d\u{202e}https://‹masked›@h.example/x"
    );
}

/// A URL's scheme is the longest part of the run before `://` that starts with a letter (RFC 3986 3.1), so a URL
/// whose run starts with a `+`, a `-`, a `.` or a digit, or follows any other character, has its user information
/// masked: wherever it starts in a token.
#[test]
fn a_url_after_any_prefix_in_its_token_is_masked() {
    for before in ["+", "-", ".", "7", "!", "!+", " -", "x-", "+-.9", "_"] {
        let text = format!("{before}https://u:LEAKUIP1@h.example/x");
        assert_eq!(
            redacted(&text),
            format!("{before}https://‹masked›@h.example/x"),
            "{before:?}"
        );
        assert!(holds_a_credential(&text), "{before:?}");
    }
}

/// A URL the `url` crate wrote percent-encodes what it cannot keep: a control, a bidirectional character, a space,
/// a letter wider than a byte. A credential right after such an escape is masked as it is once decoded (D-20(1)),
/// the escape and all of the key's own text replaced, and a text with no credential behind its escapes is whole.
#[test]
fn a_credential_behind_a_percent_escape_is_masked() {
    const KEY: &str = "sk-21f575e1710302d99b29fac9c2b7d266";
    for escape in [
        "%0A",
        "%09",
        "%0D",
        "%E2%80%AE",
        "%1B",
        "%20",
        "%C3%A9",
        "%C2%9B",
    ] {
        let text = format!("http://127.0.0.1:1/p{escape}{KEY}/v1/packages/@acme%2Fx");
        assert_eq!(
            redacted(&text),
            format!("http://127.0.0.1:1/p{escape}‹masked›/v1/packages/@acme%2Fx"),
            "{escape}"
        );
        assert!(holds_a_credential(&text), "{escape}");
        assert_eq!(
            crate::remedy::printable(&text),
            format!("http://127.0.0.1:1/p{escape}‹masked›/v1/packages/@acme%2Fx")
        );
    }
    // A key whose own letter is escaped is a key once decoded: the escape is masked with it.
    assert_eq!(redacted(&format!("p/%73{}", &KEY[1..])), "p/‹masked›");
    // An escape that is no UTF-8 is no letter: the key after it starts a token.
    assert_eq!(redacted(&format!("p%FF{KEY}")), "p%FF‹masked›");
    // A URL's user information written with an escaped `:`.
    assert_eq!(
        redacted("https://u%3ALEAKUIP1@h.example/x"),
        "https://‹masked›@h.example/x"
    );
    for text in [
        "http://127.0.0.1:1/p%E2%80%AEx/v1",
        "pkg:npm/%40acme/core@1.0.0",
        "100% of it, 50%2 and %",
        "sk-learn%20pipeline",
    ] {
        assert!(matches!(redacted(text), Cow::Borrowed(_)), "{text}");
    }
}
