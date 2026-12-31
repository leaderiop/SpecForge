//! What `specforge.json` `checks` attaches, as W019 reports it (ADR 0336): the key it quotes is specforge.json's, so a
//! credential right after an escaped character is masked (D-19(2): redacted on the raw key, then escaped).

use specforge_common::ChecksConfig;
use specforge_registry::build_registries;

#[specforge_test_macros::test(requirement = "FEATURE-028")]
fn a_credential_right_after_an_escaped_character_in_a_checks_key_is_masked() {
    const KEY: &str = "sk-21f575e1710302d99b29fac9c2b7d266";
    for before in ["\n", "\u{202e}", "\u{1b}"] {
        let mut build = build_registries(Vec::new());
        let config = ChecksConfig {
            fields: vec![(format!("gadget.k{before}{KEY}"), Vec::new())],
            publish: false,
        };
        build.attach_checks(&config, &|_| None);
        let w019: Vec<String> = build
            .diagnostics()
            .filter(|d| d.code == "W019")
            .map(|d| d.message.as_str().to_string())
            .collect();
        assert_eq!(w019.len(), 1, "{before:?}: {w019:?}");
        assert!(
            !w019[0].contains("10302d99b29fac9c"),
            "{before:?}: {}",
            w019[0]
        );
        assert!(w019[0].contains("'gadget.k"), "{before:?}: {}", w019[0]);
        assert!(w019[0].contains("‹masked›'"), "{before:?}: {}", w019[0]);
    }
}
