//! The language server. Its open documents are held in the project session (ADR 0046), each read through one
//! module (ADR 0023); its one reaction to a change applies it, publishes what the project reports and talks to the
//! editor through a port (ADR 0043). Navigation, completion, hover, code actions and formatting answer from the
//! document and the session, and so do the editor client's own requests (`views`). It links no package-registry client (ADR 0010).

pub mod answers;
pub mod backend;
mod capabilities;
pub mod changes;
mod checked_value;
mod client_support;
pub mod completion;
pub mod config_document;
pub mod display;
mod document;
pub mod editor;
pub mod files;
pub mod hover;
pub mod links;
mod navigation;
pub mod pending;
pub mod publish;
pub mod reaction;
pub mod source_document;
mod state;
pub mod transport;
mod unwind;
mod uri;
mod verdicts;
pub mod views;
pub mod watchers;

pub use answers::ClientSupport;
pub use capabilities::initialize_result;
pub use document::{
    CompletionSite, Cursor, Document, EntityAt, LineIndex, MOD_CHECKED, MOD_DECLARATION,
    MOD_REFERENCE, Place, SemanticToken, StringValue, TOKEN_MODIFIERS, TOKEN_TYPES, Target, Word,
    WordEdit,
};
pub use hover::hover_field_info;
pub use state::LspState;
