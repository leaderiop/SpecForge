//! The diagnostic for text that must be a package name or version and is not (E072, ADR 0036).
//!
//! `specforge_package` reads names and versions and is pure; the host crates that
//! meet a refusal (ops, project, the CLI) build the diagnostic through this one function, so the
//! code and the suggestion are written once.

use crate::{Diagnostic, codes};

/// E072: `why` is the refusal of the package module, as its `Display` writes it (naming the text raw), or a sentence
/// of the same shape for a version.
/// The message is one line: the text it names (an `extensions` entry, decoded JSON) has a credential's shape masked
/// (the entry is specforge.json's) and then every control character escaped, so its `\n` forges no line of its own
/// ([`crate::credential_shape::redacted_printable`]). It takes raw text: an escaped one ([`crate::remedy::Escaped`])
/// is no `&str`.
pub fn invalid(why: &str) -> Diagnostic {
    Diagnostic::new(
        codes::E072,
        crate::credential_shape::redacted_printable(why),
    )
    .with_suggestion(
        "fix the extension's declared name or version (its SDK `name` and `version`) and rebuild, \
         or fix the specforge.json entry"
            .to_string(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Severity;
    use specforge_package::PackageName;

    #[test]
    fn a_refused_name_is_one_e072_naming_the_text() {
        let why = PackageName::parse("../../../outside1").unwrap_err();

        let diagnostic = invalid(&why.to_string());

        assert_eq!(diagnostic.code, "E072");
        assert_eq!(diagnostic.severity, Severity::Error);
        assert!(diagnostic.message.contains("'../../../outside1'"));
        assert!(diagnostic.suggestion.is_some());
    }

    /// A credential right after a line feed, a right-to-left override or ESC in the refused text is masked (D-19(2)):
    /// the text is redacted raw, then escaped.
    #[test]
    fn a_refused_name_masks_a_credential_right_after_an_escaped_character() {
        for (before, written) in [
            ("\n", r"\n"),
            ("\u{202e}", r"\u{202e}"),
            ("\u{1b}", r"\u{1b}"),
        ] {
            let text = format!("@acme/x{before}sk-21f575e1710302d99b29fac9c2b7d266");
            let why = PackageName::parse(&text).unwrap_err();

            let diagnostic = invalid(&why.to_string());

            assert!(
                diagnostic
                    .message
                    .starts_with(&format!("'@acme/x{written}****' is not a package name")),
                "{}",
                diagnostic.message.as_str()
            );
        }
    }
}
