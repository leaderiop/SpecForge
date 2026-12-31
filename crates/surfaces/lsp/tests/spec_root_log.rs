//! What the server writes to the editor's log about the project it opened names `specforge.json`'s spec root as a
//! person reads it: a credential the value holds is masked, as its diagnostic masks it. The watchers the editor
//! registers are data the editor acts on, so they keep the path as written.

use crate::recorder::{logs, watched};
use crate::served::Served;

/// An OpenRouter key, the name of the spec root's directory.
const KEY: &str = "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";

#[test]
fn the_indexing_log_masks_a_credential_the_spec_root_holds_and_the_watchers_keep_it() {
    let dir = tempfile::TempDir::new().unwrap();
    let config = serde_json::json!({"name": "p", "version": "0.1.0", "spec_root": KEY});
    std::fs::write(dir.path().join("specforge.json"), config.to_string()).unwrap();
    std::fs::create_dir_all(dir.path().join(KEY)).unwrap();
    std::fs::write(
        dir.path().join(KEY).join("a.spec"),
        "behavior alpha \"Alpha\" {}\n",
    )
    .unwrap();
    let served = Served::at(dir).open(&[]);
    let root = served.root().to_str().unwrap().to_string();

    let logs = logs(served.opening());
    assert!(
        logs.contains(&format!(
            "specforge-lsp: indexed 1 .spec files from {root}/‹masked›"
        )),
        "{logs:?}"
    );
    assert!(!logs.iter().any(|log| log.contains("9849dd7b")), "{logs:?}");
    let globs = watched(served.opening())
        .pop()
        .expect("the editor was asked to watch");
    assert!(
        globs.contains(&format!("{root}/{KEY}/**/*.spec")),
        "{globs:?}"
    );
}

/// The indexing log masks a credential right after a line feed, a right-to-left override or ESC in the spec root, and
/// is one line: the root is redacted on its raw text, then escaped (D-19(2)).
#[test]
fn the_indexing_log_masks_a_credential_right_after_an_escaped_character() {
    const DEEPSEEK: &str = "sk-21f575e1710302d99b29fac9c2b7d266";
    for (before, written) in [
        ("\n", r"\n"),
        ("\u{202e}", r"\u{202e}"),
        ("\u{1b}", r"\u{1b}"),
    ] {
        let spec_root = format!("s{before}{DEEPSEEK}");
        let dir = tempfile::TempDir::new().unwrap();
        let config = serde_json::json!({"name": "p", "version": "0.1.0", "spec_root": spec_root});
        std::fs::write(dir.path().join("specforge.json"), config.to_string()).unwrap();
        std::fs::create_dir_all(dir.path().join(&spec_root)).unwrap();
        std::fs::write(
            dir.path().join(&spec_root).join("a.spec"),
            "behavior alpha \"Alpha\" {}\n",
        )
        .unwrap();
        let served = Served::at(dir).open(&[]);
        let root = served.root().to_str().unwrap().to_string();

        let logs = logs(served.opening());
        assert!(
            logs.contains(&format!(
                "specforge-lsp: indexed 1 .spec files from {root}/s{written}‹masked›"
            )),
            "{before:?}: {logs:?}"
        );
        assert!(
            !logs.iter().any(|log| log.contains("10302d99b29fac9c")),
            "{logs:?}"
        );
    }
}
