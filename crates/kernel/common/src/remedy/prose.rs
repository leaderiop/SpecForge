//! Prose another program answered for a person or a model to read (D-31): a prompt's message, an agent's or a skill's
//! body, a hook's words. It is read whole where it is decoded, never masked there, and typed [`Prose`], so the reader
//! that writes it decides how: each surface writes it through its own display door, which masks each credential it
//! holds first ([`Prose::printable`], [`Prose::printable_lines`], or a door that routes the text itself, [`Door`]).
//! It has no `Display`, `Debug` or `Serialize`, and it is no `&str` (no `Deref`, `AsRef<str>` or `Borrow<str>`), so no
//! surface can write it but through a door. Each of these fails to compile:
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

use super::Escaped;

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

    /// The text written through `door`, a surface's own display door.
    pub fn through<D: Door>(&self, door: &D) -> D::Written {
        door.write(&self.0)
    }
}

/// A surface's own display door for [`Prose`], one that reads the text to route it: MCP's held reply keeps a graph
/// entity id or a project source file the project holds exact, writes every other string and key through the display
/// door, and keeps apart two keys that door writes alike (D-29(4), D-30). An implementation is a display door: what it
/// writes masks each credential the text holds but data the surface itself holds.
pub trait Door {
    /// What the door writes.
    type Written;

    /// `text`, as answered, written through this door.
    fn write(&self, text: &str) -> Self::Written;
}

#[cfg(test)]
mod tests {
    use super::*;

    const KEY: &str = "ghp_u8jzPde0IgxLd6GncfBAepfJBd0Kh8oQ3wEz";

    /// A door that counts the words of what it is handed: it sees the text whole.
    struct Words;

    impl Door for Words {
        type Written = usize;

        fn write(&self, text: &str) -> usize {
            text.split_whitespace().count()
        }
    }

    #[test]
    fn prose_is_written_masked_by_each_display_door() {
        let prose = Prose::new(format!("see {KEY}\n\tnext \u{1b}[31m"));
        assert_eq!(prose.printable(), "see ‹masked›\\n\\tnext \\u{1b}[31m");
        assert_eq!(prose.printable_lines(), "see ‹masked›\n\tnext \\u{1b}[31m");
        assert_eq!(prose.through(&Words), 4, "a door reads the text whole");
    }
}
