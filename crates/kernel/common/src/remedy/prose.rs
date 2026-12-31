//! Prose another program answered for a person or a model to read (D-31): a prompt's message, an agent's or a skill's
//! body, a hook's words. It is read whole where it is decoded, never masked there, and typed [`Prose`], so the reader
//! that writes it decides how, by one of three display doors, each of which masks each credential it holds first:
//! [`Prose::printable`], [`Prose::printable_lines`] and [`Prose::for_model`]. They are the whole list (D-33(8)): its
//! text is private to this module, no trait hands it out, and it has no `Display`, `Debug` or `Serialize` and is no
//! `&str` (no `Deref`, `AsRef<str>` or `Borrow<str>`), so a door written anywhere else does not compile. Each of these
//! fails to:
//!
//! ```compile_fail,E0277
//! let prose = specforge_common::remedy::Prose::new("see ghp_u8jzPde0IgxLd6GncfBAepfJBd0Kh8oQ3wEz");
//! let line = format!("{prose}");
//! ```
//!
//! ```compile_fail,E0277
//! let prose = specforge_common::remedy::Prose::new("see ghp_u8jzPde0IgxLd6GncfBAepfJBd0Kh8oQ3wEz");
//! let line = format!("{prose:?}");
//! ```
//!
//! ```compile_fail,E0277
//! let prose = specforge_common::remedy::Prose::new("see ghp_u8jzPde0IgxLd6GncfBAepfJBd0Kh8oQ3wEz");
//! let json = serde_json::to_string(&prose);
//! ```
//!
//! ```compile_fail,E0308
//! let prose = specforge_common::remedy::Prose::new("see ghp_u8jzPde0IgxLd6GncfBAepfJBd0Kh8oQ3wEz");
//! specforge_common::remedy::exact(&prose);
//! ```
//!
//! ```compile_fail,E0616
//! let prose = specforge_common::remedy::Prose::new("see ghp_u8jzPde0IgxLd6GncfBAepfJBd0Kh8oQ3wEz");
//! let whole = prose.0;
//! ```

use super::{Escaped, Held};

/// Text another program answered for a person or a model to read, read whole and written only through a display door
/// (the module's docs).
#[derive(Clone, PartialEq, Eq)]
pub struct Prose(String);

impl Prose {
    /// `text` as it was answered.
    pub fn new(text: impl Into<String>) -> Self {
        Prose(text.into())
    }

    /// The text as one line a person reads: the display door ([`super::printable`]), each credential masked, then
    /// each control and bidirectional character escaped.
    pub fn printable(&self) -> Escaped {
        super::printable(&self.0)
    }

    /// The text as a document a person or a model reads: the display door with its lines
    /// ([`super::printable_lines`]).
    pub fn printable_lines(&self) -> Escaped {
        super::printable_lines(&self.0)
    }

    /// The text as MCP hands it a model: a string the project holds exact, every other masked ([`Held::text`]).
    pub fn for_model(&self, held: &Held<'_>) -> String {
        held.text(&self.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const KEY: &str = "ghp_u8jzPde0IgxLd6GncfBAepfJBd0Kh8oQ3wEz";

    #[test]
    fn prose_is_written_masked_by_each_display_door() {
        let prose = Prose::new(format!("see {KEY}\n\tnext \u{1b}[31m"));
        assert_eq!(prose.printable(), "see ‹masked›\\n\\tnext \\u{1b}[31m");
        assert_eq!(prose.printable_lines(), "see ‹masked›\n\tnext \\u{1b}[31m");
        assert_eq!(
            prose.for_model(&Held::default()),
            "see ‹masked›\n\tnext \\u{1b}[31m"
        );
    }
}
