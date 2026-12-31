use crate::protocol::{JsonRpcError, error_codes};
use serde::Serialize;
use serde_json::{Value, json};
use specforge_common::remedy::data;
use specforge_common::shape::Shape;
use specforge_common::{Codebook, Diagnostic, DiagnosticDocument, Severity};
use specforge_graph::Graph;
use specforge_ops::{OpError, OpErrorKind};

/// The spec's `McpErrorCode`: the small closed set agents branch on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Shape)]
#[serde(rename_all = "snake_case")]
pub enum ErrorCode {
    InvalidInput,
    CompilationFailed,
    EntityNotFound,
    FileNotFound,
    ExtensionNotFound,
    PermissionDenied,
    Timeout,
    NotInitialized,
    SchemaMismatch,
    InternalError,
    Conflict,
    PreconditionFailed,
}

impl ErrorCode {
    pub fn as_str(self) -> &'static str {
        match self {
            ErrorCode::InvalidInput => "invalid_input",
            ErrorCode::CompilationFailed => "compilation_failed",
            ErrorCode::EntityNotFound => "entity_not_found",
            ErrorCode::FileNotFound => "file_not_found",
            ErrorCode::ExtensionNotFound => "extension_not_found",
            ErrorCode::PermissionDenied => "permission_denied",
            ErrorCode::Timeout => "timeout",
            ErrorCode::NotInitialized => "not_initialized",
            ErrorCode::SchemaMismatch => "schema_mismatch",
            ErrorCode::InternalError => "internal_error",
            ErrorCode::Conflict => "conflict",
            ErrorCode::PreconditionFailed => "precondition_failed",
        }
    }

    /// The JSON-RPC error code a refusal is sent with where there is no
    /// `isError` result (`prompts/get`): invalid params for input the
    /// client can fix, invalid request before `initialize`, internal error
    /// for a failure on the server's side.
    pub fn rpc_code(self) -> i64 {
        match self {
            ErrorCode::InvalidInput
            | ErrorCode::EntityNotFound
            | ErrorCode::ExtensionNotFound
            | ErrorCode::Conflict => error_codes::INVALID_PARAMS,
            ErrorCode::NotInitialized => error_codes::INVALID_REQUEST,
            ErrorCode::CompilationFailed
            | ErrorCode::FileNotFound
            | ErrorCode::PermissionDenied
            | ErrorCode::Timeout
            | ErrorCode::SchemaMismatch
            | ErrorCode::InternalError
            | ErrorCode::PreconditionFailed => error_codes::INTERNAL_ERROR,
        }
    }
}

/// The code an operation's failure kind is reported as: total, one arm per
/// kind (ADR 0024 D7).
impl From<OpErrorKind> for ErrorCode {
    fn from(kind: OpErrorKind) -> Self {
        match kind {
            OpErrorKind::InvalidInput => ErrorCode::InvalidInput,
            OpErrorKind::EntityNotFound => ErrorCode::EntityNotFound,
            OpErrorKind::FileNotFound => ErrorCode::FileNotFound,
            OpErrorKind::ExtensionNotFound => ErrorCode::ExtensionNotFound,
            OpErrorKind::Conflict => ErrorCode::Conflict,
            OpErrorKind::SchemaMismatch => ErrorCode::SchemaMismatch,
            OpErrorKind::CompilationFailed => ErrorCode::CompilationFailed,
            OpErrorKind::PreconditionFailed => ErrorCode::PreconditionFailed,
            OpErrorKind::PermissionDenied => ErrorCode::PermissionDenied,
            OpErrorKind::Timeout => ErrorCode::Timeout,
            OpErrorKind::Internal => ErrorCode::InternalError,
        }
    }
}

/// What a failure is about, as the request, or an extension's answer, spelled it: prose to a model, as the message that
/// quotes it is, until the call's project is found to hold it ([`McpError::held_in`], D-33(4)).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Named {
    name: String,
    held: bool,
}

impl Named {
    /// The name.
    pub fn as_str(&self) -> &str {
        &self.name
    }
}

impl Serialize for Named {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self.held {
            true => data(&self.name, serializer),
            false => serializer.serialize_str(&self.name),
        }
    }
}

/// A failed call or read: the spec's `McpError`. It is the text of an
/// `isError` tool result (never its structuredContent), and the
/// `data` of a prompt's or a resource read's JSON-RPC error; serialized from
/// this one definition everywhere. The diagnostic code, when there is one,
/// is `diagnostic.code`, never only message text. A model reads its message as prose (masked where it is made,
/// [`McpError::new`]) and every other member as data, exact ([`Written`], D-28(1)): the tool, prompt, URI and
/// argument a later call names, the entity and the file when the project holds them ([`Named`], D-33(4)), and `data`, written for a model from its typed value where it is put there
/// ([`McpError::with_data`], D-29(3)): its data exact, its prose (a suggestion, a schema's violations, a command's
/// output, a failed migration's results) masked.
#[derive(Debug, Clone, Serialize, Shape)]
pub struct McpError {
    pub code: ErrorCode,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none", serialize_with = "data")]
    #[shape(as = Option<String>)]
    pub tool: Option<String>,
    /// The prompt that refused: a `prompts/get` answered with an error.
    #[serde(skip_serializing_if = "Option::is_none", serialize_with = "data")]
    #[shape(as = Option<String>)]
    pub prompt: Option<String>,
    /// The URI of the resource whose read failed: a `resources/read`
    /// answered with an error (the URI read).
    #[serde(skip_serializing_if = "Option::is_none", serialize_with = "data")]
    #[shape(as = Option<String>)]
    pub uri: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[shape(as = Option<String>)]
    pub entity_id: Option<Named>,
    /// The spec file the failure is about, as the request spelled it
    /// (`file_not_found`, `not_a_source`): what the no-project refusal names,
    /// rather than reading it back out of the message.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[shape(as = Option<String>)]
    pub file: Option<Named>,
    #[serde(skip_serializing_if = "Option::is_none", serialize_with = "data")]
    #[shape(as = Option<String>)]
    pub argument: Option<String>,
    /// The diagnostic behind the failure, as every surface presents one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub diagnostic: Option<DiagnosticDocument>,
    /// More about the failure: the open value `McpError` reserves, as a model reads it ([`McpError::with_data`]).
    #[serde(skip_serializing_if = "Option::is_none", serialize_with = "data")]
    #[shape(as = Option<Value>)]
    pub data: Option<Value>,
    /// Other diagnostics the call reported on its way to failing; they
    /// ride in `_meta.diagnostics`, as a successful call's do.
    #[serde(skip)]
    pub reported: Vec<Diagnostic>,
}

impl McpError {
    /// An error with `message`, text the agent shows a person: through the display door (masked, then escaped, D-26),
    /// whoever wrote what it quotes.
    pub fn new(code: ErrorCode, message: impl Into<String>) -> Self {
        Self {
            code,
            message: specforge_common::remedy::printable_lines(&message.into()).to_string(),
            tool: None,
            prompt: None,
            uri: None,
            entity_id: None,
            file: None,
            argument: None,
            diagnostic: None,
            data: None,
            reported: Vec::new(),
        }
    }

    /// Invalid input: an argument the tool cannot use.
    pub fn invalid_input(argument: &str, message: impl Into<String>) -> Self {
        McpError::new(ErrorCode::InvalidInput, message).with_argument(argument)
    }

    /// A writing call refused before it runs (E125, D-27(1)): its argument `argument` (a path into the call's
    /// arguments, `edits[0].text`) holds the mask a reply writes for a credential, so the write would put the mask
    /// where the credential stood. The message names the argument.
    pub fn masked_argument(argument: &str) -> Self {
        let message = format!(
            "the argument `{argument}` holds `{}`, the mask a reply writes for a credential: written, the mask would \
             replace what the project holds; send the value itself",
            specforge_common::credential_shape::MASK
        );
        let diagnostic = Diagnostic::new(specforge_common::codes::E125, message.clone());
        McpError::invalid_input(argument, message).with_diagnostic(&diagnostic)
    }

    pub fn with_entity(mut self, entity_id: impl Into<String>) -> Self {
        self.entity_id = Some(Named {
            name: entity_id.into(),
            held: false,
        });
        self
    }

    pub fn with_file(mut self, file: impl Into<String>) -> Self {
        self.file = Some(Named {
            name: file.into(),
            held: false,
        });
        self
    }

    /// The entity and the file it names that `view`'s project holds, read exact. The request pipeline asks it once, of
    /// every refusal ([`crate::surface_call`]).
    pub(crate) fn held_in(&mut self, view: &specforge_ops::view::ProjectView<'_>) {
        if let Some(entity) = &mut self.entity_id {
            entity.held = view.graph().node(&entity.name).is_some();
        }
        if let Some(file) = &mut self.file {
            file.held = view.project().source_keys().contains(file.name.as_str());
        }
    }

    pub fn with_argument(mut self, argument: impl Into<String>) -> Self {
        self.argument = Some(argument.into());
        self
    }

    pub fn with_diagnostic(mut self, diagnostic: &Diagnostic) -> Self {
        self.diagnostic = Some(DiagnosticDocument::new(
            diagnostic.clone(),
            &Codebook::default(),
        ));
        self
    }

    /// The same error with `data`, typed where it is made, written as a model reads it ([`crate::for_model`]: a
    /// [`specforge_common::remedy::Data`] member exact, every other text masked, D-29(3)).
    pub fn with_data<T: Serialize + ?Sized>(mut self, data: &T) -> Self {
        self.data = Some(crate::for_model(data));
        self
    }

    /// The same error with `value` under `key` in its `data` object, written as a model reads it ([`Self::with_data`])
    /// (created when it has none; a `data` that is no object is left as it is).
    pub fn with_data_field<T: Serialize + ?Sized>(mut self, key: &str, value: &T) -> Self {
        self.set_data_field(key, value);
        self
    }

    pub(crate) fn set_data_field<T: Serialize + ?Sized>(&mut self, key: &str, value: &T) {
        if let Value::Object(data) = self.data.get_or_insert_with(|| json!({})) {
            data.insert(key.to_string(), crate::for_model(value));
        }
    }

    /// This refusal as the JSON-RPC error of a request that has no `isError`
    /// result (`prompts/get`, `resources/read`): -32602 when the client can
    /// fix it (it names an argument the client sent, or
    /// [`ErrorCode::rpc_code`] marks its code as input), else -32603; its
    /// data is this McpError (ADR 0004 D4-d, ADR 0024 D5).
    pub fn into_rpc_error(self) -> JsonRpcError {
        let code = if self.argument.is_some() {
            error_codes::INVALID_PARAMS
        } else {
            self.code.rpc_code()
        };
        let data = serde_json::to_value(&self).expect("an McpError serializes");
        JsonRpcError::new(code, self.message).with_data(data)
    }
}

/// An operation's failure as an `McpError`: its kind picks the code. A
/// diagnostic code (`E027`) rides in `diagnostic`, with its suggestion; a
/// slug's suggestion and the operation's own data ride in `data`; the
/// entity the failure is about is `entity_id`, the spec file it is about is `file`.
impl From<OpError> for McpError {
    fn from(error: OpError) -> Self {
        let entity = error.entity().map(str::to_owned);
        let file = error.file().map(str::to_owned);
        let mut mcp_error = McpError::new(error.kind.into(), error.message.clone());
        // The operation's data as a model reads it, typed where it was made (D-29(3)).
        let mut data = error.model_data().cloned().unwrap_or_else(|| json!({}));
        if is_diagnostic_code(&error.code) {
            let mut diagnostic =
                Diagnostic::untyped(error.code.as_ref(), Severity::Error, error.message);
            if let Some(suggestion) = error.suggestion {
                diagnostic = diagnostic.with_suggestion(suggestion);
            }
            mcp_error = mcp_error.with_diagnostic(&diagnostic);
        } else if let Some(suggestion) = error.suggestion {
            // Text a person reads: the display door, as the message.
            data["suggestion"] = crate::for_model(&suggestion);
        }
        // A write the host refused an agent, or a gate it refused, keeps its slug: it is what the agent acts on
        // (ADR 0289, ADR 0291).
        if specforge_ops::authoring::apply::WRITE_REFUSALS.contains(&error.code.as_ref())
            || error.code == specforge_ops::extension::gate::GATE_FAILED
        {
            data["code"] = Value::from(error.code.as_ref());
        }
        if data.as_object().is_some_and(|d| !d.is_empty()) {
            mcp_error.data = Some(data);
        }
        if let Some(file) = file {
            mcp_error = mcp_error.with_file(file);
        }
        match entity {
            Some(entity) => mcp_error.with_entity(entity),
            None => mcp_error,
        }
    }
}

/// A question about `entity_id`, which no entity of `graph` declares:
/// `specforge_ops::view::not_found` (E003 in `diagnostic`, a
/// did-you-mean when an id is close), the one refusal tools and prompts
/// share with every operation.
pub fn entity_not_found(graph: &Graph, entity_id: &str) -> McpError {
    specforge_ops::view::not_found(graph, entity_id).into()
}

/// Whether `code` is a diagnostic code (`E003`, `R004`, `R-RES-006`):
/// capitals, digits and dashes, not a slug such as `extension_not_found`.
pub fn is_diagnostic_code(code: &str) -> bool {
    code.starts_with(|c: char| c.is_ascii_uppercase())
        && code.contains(|c: char| c.is_ascii_digit())
        && code
            .chars()
            .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '-')
}
