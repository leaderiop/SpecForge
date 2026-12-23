//! Every operation the host performs on a loaded extension, typed (ADR
//! 0013).
//!
//! The host calls nine kinds of export: the handshake and describe that read
//! an extension's declaration, a command, an MCP tool, an MCP resource, a
//! compiler pass, a collector, a custom validator and the migration hook. [`ExtensionCalls`] has one function per operation: its
//! input and its answer are the protocol's types
//! (`specforge_protocol_types`, the ones the SDK shares), and every failure
//! is one [`CallError`], E028. Callers never see bytes, export prefixes or
//! traps: encoding, strict decoding, the export a pass is called by, the
//! canonical order of a pass's diagnostics and the mapping of every failure
//! live here, over the byte-level [`WasmRuntime`] port.
//!
//! The text of a handshake, describe, pass or validator answer, and of a call's failure, is read
//! printable here (ADR 0244), so no control character reaches a message, a help or a listing. The text a prompt, a
//! renderer or a hook answers for a person or a model is read whole and typed prose ([`crate::answers`], D-31): each
//! surface writes it through its own display door.
//!
//! What a failure means stays the caller's: a check pass's is a compile
//! diagnostic, an analyze pass's a finding of that pass, a command's its
//! error, a collector's the collect error.

use std::fmt;
use std::marker::PhantomData;

use crate::answers::Prompted;
use crate::ports::PortCall;
use crate::reported::{Checked, Noted, Passed, Ruled};
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;
use specforge_common::remedy::{hold_printable, printable};
use specforge_common::written_json::{self, Json};
use specforge_common::{Diagnostic, DiagnosticData, Severity, SourceSpan, Sym, codes};
use specforge_protocol_types::{
    CHECK_VALUES_EXPORT, CheckPlan, CheckValuesInput, CollectInput, CollectOutput, CommandInput,
    CommandOutput, DeclaredCategory, DescribeRequest, DescribeResponse, HandshakeRequest,
    HandshakeResponse, McpResourceContent, McpResourceRequest, MigrationInput, Operation,
    PROTOCOL_VERSION, PassAnswer, PassInput, PassSeverity, PassSpan, PromptInput, PromptOutput,
    RawGraph, ValidatorContext, ValidatorVerdict, pass_export,
};

use crate::runtime::{WasmCallResult, WasmRuntime};
use crate::sandbox::Sandbox;

/// Why a call failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CallFailure {
    /// The runtime has no extension of that name (it did not load it).
    NotLoaded,
    /// The export did not answer: it trapped, the guest returned an error
    /// (`guest_error`, which an export the guest does not route is too), or
    /// it crossed a limit of its sandbox: its time (`deadline_exceeded`), its
    /// fuel (`fuel_exhausted`) or its memory (`memory_limit_exceeded`).
    Trapped { kind: String, message: String },
    /// The export answered, but not the protocol type it owes.
    Malformed {
        expected: &'static str,
        reason: String,
    },
    /// The host's input did not encode (a host bug; never sent).
    Unencodable { reason: String },
}

/// A failed extension call: E028 naming the operation, the export and the
/// extension.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CallError {
    pub operation: Operation,
    pub extension: String,
    pub export: String,
    pub failure: CallFailure,
    /// What the call was refused before it failed (ADR 0335 D4): failing is no way for a guest to hide an E090.
    pub denials: Vec<Diagnostic>,
}

impl CallError {
    pub fn new(
        operation: Operation,
        extension: &str,
        export: &str,
        failure: CallFailure,
    ) -> CallError {
        CallError {
            operation,
            extension: extension.to_string(),
            export: export.to_string(),
            failure,
            denials: Vec::new(),
        }
    }

    /// The E028 diagnostic: `<operation> <export>() of '<extension>'`, then
    /// what went wrong, with the suggestion to report it to the extension's
    /// author.
    pub fn diagnostic(&self) -> Diagnostic {
        Diagnostic::new(codes::E028, self.to_string()).with_suggestion(format!(
            "report the failure to the author of '{}', or check it is installed and up to date",
            self.extension
        ))
    }
}

impl fmt::Display for CallError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{} {}() of '{}' ",
            self.operation, self.export, self.extension
        )?;
        match &self.failure {
            CallFailure::NotLoaded => f.write_str("is not loaded"),
            CallFailure::Trapped { kind, message } => write!(f, "trapped: {kind}: {message}"),
            CallFailure::Malformed { expected, reason } => {
                write!(f, "answered output that is not a {expected}: {reason}")
            }
            CallFailure::Unencodable { reason } => {
                write!(f, "was not called: its input does not encode: {reason}")
            }
        }
    }
}

impl std::error::Error for CallError {}

/// An input encoded once, to send to many exports (one pass input, every
/// pass), or why it did not encode (a host bug): a call given it then fails
/// with [`CallFailure::Unencodable`] naming that call's export, and nothing
/// is sent.
#[derive(Debug, Clone)]
pub struct Encoded<T> {
    bytes: Result<Vec<u8>, CallFailure>,
    _type: PhantomData<fn(&T)>,
}

impl<T> Encoded<T> {
    /// Why the input did not encode, if it did not.
    pub fn failure(&self) -> Option<&CallFailure> {
        self.bytes.as_ref().err()
    }
}

/// An extension's handshake, and the sandbox its `sandbox_policy` reads as
/// (the limits the loader applies, and what the host does not honour).
#[derive(Debug, Clone)]
pub struct Handshake {
    pub response: HandshakeResponse,
    pub sandbox: Sandbox,
}

/// The operations on loaded extensions, over a runtime; see the module
/// docs.
#[derive(Clone)]
pub struct ExtensionCalls<'r> {
    runtime: &'r dyn WasmRuntime,
    /// What an effectful call's port requests are served through.
    lent: Option<PortCall>,
}

impl<'r> ExtensionCalls<'r> {
    pub fn new(runtime: &'r dyn WasmRuntime) -> Self {
        ExtensionCalls {
            runtime,
            lent: None,
        }
    }

    /// These calls, with `lent` behind the ports of each effectful one (ADR 0335 D4). No other call sees it.
    pub fn with_ports(self, lent: Option<PortCall>) -> Self {
        ExtensionCalls { lent, ..self }
    }

    /// `value` encoded once, for [`Self::run_pass`]. Never fails: a value
    /// that does not encode is kept as its failure, for each call to report.
    pub fn encode<T: Serialize>(value: &T) -> Encoded<T> {
        Encoded {
            bytes: serde_json::to_vec(value).map_err(|e| CallFailure::Unencodable {
                reason: e.to_string(),
            }),
            _type: PhantomData,
        }
    }

    /// `__handshake`: the extension's identity and what it declares, with the
    /// sandbox reading its `sandbox_policy` gives (its warnings name the
    /// extension as its handshake does). Reading it applies
    /// nothing; the loader applies the limits
    /// ([`crate::protocol::load_declaration`]).
    pub fn handshake(&self, extension: &str) -> Result<Handshake, CallError> {
        let request = HandshakeRequest {
            host_version: PROTOCOL_VERSION.to_string(),
        };
        let export = "__handshake";
        let operation = Operation::Handshake;
        let bytes = encode(operation, extension, export, &request)?;
        let answer = self.call_raw(operation, extension, export, &bytes)?;
        let expected = "HandshakeResponse";
        let malformed =
            |e: serde_json::Error| malformed(operation, extension, export, expected, &e);
        let mut wire = written_json::declared(&answer).map_err(malformed)?;
        let mut response: HandshakeResponse =
            serde_json::from_value(wire.clone()).map_err(malformed)?;
        crate::protocol::greeting(&mut response)
            .map_err(|why| malformed(serde::de::Error::custom(why)))?;
        // W153 quotes the policy's keys: words.
        let mut policy = wire["sandbox_policy"].take();
        hold_printable(&mut policy);
        let sandbox = Sandbox::of(&response.name, Some(&policy).filter(|p| !p.is_null()));
        Ok(Handshake { response, sandbox })
    }

    /// `__describe` of `category`: its items raw, which the loader reads into descriptors and writes each string of
    /// through its door ([`crate::protocol::load_declaration`]).
    pub fn describe(
        &self,
        extension: &str,
        category: DeclaredCategory,
    ) -> Result<DescribeResponse, CallError> {
        let request = DescribeRequest {
            category: category.name().to_string(),
        };
        let (operation, export) = (Operation::Describe, "__describe");
        let bytes = encode(operation, extension, export, &request)?;
        let answer = self.call_raw(operation, extension, export, &bytes)?;
        written_json::declared(&answer)
            .and_then(serde_json::from_value)
            .map_err(|e| malformed(operation, extension, export, "DescribeResponse", &e))
    }

    /// A command's `cmd__` export on `input`, whose graph the host already
    /// rendered.
    pub fn run_command(
        &self,
        extension: &str,
        export: &str,
        input: &CommandInput<RawGraph>,
    ) -> Result<CommandOutput, CallError> {
        self.call_typed(
            Operation::Command,
            extension,
            export,
            input,
            "CommandOutput",
        )
    }

    /// An MCP tool's export on `arguments`: any JSON value is its answer, each number as the guest wrote it (D-33(2);
    /// the tool's output schema is the caller's to check).
    pub fn call_mcp_tool(
        &self,
        extension: &str,
        export: &str,
        arguments: &Value,
    ) -> Result<Json, CallError> {
        // `settings` and `secrets` are the host's to send: a client's are dropped (ADR 0288).
        let mut arguments = arguments.clone();
        if let Some(object) = arguments.as_object_mut() {
            object.remove("settings");
            object.remove("secrets");
        }
        let operation = Operation::McpTool;
        let bytes = encode(operation, extension, export, &arguments)?;
        self.answered(operation, extension, export, &bytes, |answer| {
            Json::answered(answer)
                .map_err(|e| malformed(operation, extension, export, "JSON value", &e))
        })
    }

    /// A prompt's `prompt__` export on `input` (ADR 0291): the messages it answers, at least one, each typed prose.
    pub fn render_prompt(
        &self,
        extension: &str,
        export: &str,
        input: &PromptInput<RawGraph>,
    ) -> Result<Prompted, CallError> {
        let output: PromptOutput =
            self.call_typed(Operation::Prompt, extension, export, input, "PromptOutput")?;
        if output.messages.is_empty() {
            return Err(CallError::new(
                Operation::Prompt,
                extension,
                export,
                CallFailure::Malformed {
                    expected: "PromptOutput",
                    reason: "it answered no message".to_string(),
                },
            ));
        }
        Ok(Prompted::from(output))
    }

    /// An MCP resource's export, reading `uri`. Its content is raw, prose each surface writes through its door; its MIME
    /// type is a word, which no host code reads (D-33(1)).
    pub fn read_mcp_resource(
        &self,
        extension: &str,
        export: &str,
        uri: &str,
    ) -> Result<McpResourceContent, CallError> {
        let request = McpResourceRequest {
            uri: uri.to_string(),
        };
        self.call_typed(
            Operation::McpResource,
            extension,
            export,
            &request,
            "McpResourceContent",
        )
        .map(
            |McpResourceContent { content, mime_type }| McpResourceContent {
                content,
                mime_type: printable(&mime_type).into(),
            },
        )
    }

    /// The pass `pass`'s export ([`pass_export`]) on `input`: its
    /// diagnostics, with its summary (empty for a bare answer) and its values, typed ([`Passed`]). An input
    /// that did not encode is this call's `Unencodable` failure.
    pub fn run_pass(
        &self,
        extension: &str,
        pass: &str,
        input: &Encoded<PassInput>,
    ) -> Result<Passed, CallError> {
        let export = pass_export(pass);
        let bytes = input.bytes.as_ref().map_err(|failure| {
            CallError::new(Operation::Pass, extension, &export, failure.clone())
        })?;
        let answer: PassAnswer =
            self.call(Operation::Pass, extension, &export, bytes, "PassAnswer")?;
        Ok(Passed::from(answer.into_output()))
    }

    /// A collector's `collect__` export on the report files.
    pub fn collect(
        &self,
        extension: &str,
        export: &str,
        input: &CollectInput,
    ) -> Result<CollectOutput, CallError> {
        self.call_typed(
            Operation::Collect,
            extension,
            export,
            input,
            "CollectOutput",
        )
    }

    /// [`Self::collect`] for a collector that declares `writes`: the host already rendered the graph.
    pub fn collect_writing(
        &self,
        extension: &str,
        export: &str,
        input: &CollectInput<RawGraph>,
    ) -> Result<CollectOutput, CallError> {
        self.call_typed(
            Operation::Collect,
            extension,
            export,
            input,
            "CollectOutput",
        )
    }

    /// A custom rule's `function` on one entity's context.
    pub fn validate(
        &self,
        extension: &str,
        function: &str,
        context: &ValidatorContext,
    ) -> Result<Ruled, CallError> {
        self.call_typed::<_, ValidatorVerdict>(
            Operation::Validate,
            extension,
            function,
            context,
            "ValidatorVerdict",
        )
        .map(Ruled::from)
    }

    /// An extension's value checkers on `input`: its plans or its judgements, by the input's phase (ADR 0336).
    pub fn check_values(
        &self,
        extension: &str,
        input: &CheckValuesInput,
    ) -> Result<Checked, CallError> {
        self.call_typed::<_, CheckPlan>(
            Operation::CheckValues,
            extension,
            CHECK_VALUES_EXPORT,
            input,
            "CheckPlan",
        )
        .map(Checked::from)
    }

    /// The migration hook `hook`. Its answer is not read: the protocol
    /// defines none.
    pub fn migrate(
        &self,
        extension: &str,
        hook: &str,
        input: &MigrationInput,
    ) -> Result<(), CallError> {
        let bytes = encode(Operation::Migrate, extension, hook, input)?;
        self.call_raw(Operation::Migrate, extension, hook, &bytes)
            .map(|_| ())
    }

    fn call_typed<I: Serialize, O: DeserializeOwned>(
        &self,
        operation: Operation,
        extension: &str,
        export: &str,
        input: &I,
        expected: &'static str,
    ) -> Result<O, CallError> {
        let bytes = encode(operation, extension, export, input)?;
        self.call(operation, extension, export, &bytes, expected)
    }

    /// The one place bytes cross: call the export, map a trap, decode the
    /// answer as `O`.
    fn call<O: DeserializeOwned>(
        &self,
        operation: Operation,
        extension: &str,
        export: &str,
        bytes: &[u8],
        expected: &'static str,
    ) -> Result<O, CallError> {
        self.answered(operation, extension, export, bytes, |answer| {
            decode(operation, extension, export, answer, expected)
        })
    }

    /// [`Self::call`], the answer's bytes read by `read`.
    fn answered<O>(
        &self,
        operation: Operation,
        extension: &str,
        export: &str,
        bytes: &[u8],
        read: impl FnOnce(&[u8]) -> Result<O, CallError>,
    ) -> Result<O, CallError> {
        self.call_raw(operation, extension, export, bytes)
            .and_then(|answer| read(&answer))
            .map_err(|mut error| {
                if let Some(lent) = &self.lent {
                    error.denials = lent.take_denials();
                }
                error
            })
    }

    /// The members every call but the handshake and describe carries (ADR 0288): the extension's own settings
    /// and secrets' presence, and nobody else's.
    fn carried(
        &self,
        operation: Operation,
        extension: &str,
    ) -> Option<serde_json::Map<String, Value>> {
        if matches!(operation, Operation::Handshake | Operation::Describe) {
            return None;
        }
        // Secret presence only where a person runs something on this machine (see `ExtensionSettings::members`).
        let secrets = matches!(
            operation,
            Operation::Command
                | Operation::McpTool
                | Operation::McpResource
                | Operation::Prompt
                | Operation::Hook
        );
        let members = self.runtime.settings_of(extension)?.members(secrets);
        (!members.is_empty()).then_some(members)
    }

    fn call_raw(
        &self,
        operation: Operation,
        extension: &str,
        export: &str,
        bytes: &[u8],
    ) -> Result<Vec<u8>, CallError> {
        self.call_raw_within(operation, extension, export, bytes, u32::MAX)
    }

    /// [`Self::call_raw`] held to `max_ms` below the extension's own limit.
    pub(crate) fn call_raw_within(
        &self,
        operation: Operation,
        extension: &str,
        export: &str,
        bytes: &[u8],
        max_ms: u32,
    ) -> Result<Vec<u8>, CallError> {
        let spliced;
        let bytes = match self.carried(operation, extension) {
            Some(members) => {
                spliced = splice(bytes, &members);
                &spliced
            }
            None => bytes,
        };
        let answer = if operation.is_effectful() {
            self.runtime
                .call_with_ports(extension, export, bytes, operation, self.lent.clone())
        } else {
            self.runtime
                .call_export_within(extension, export, bytes, max_ms)
        };
        match answer {
            WasmCallResult::Ok(answer) => Ok(answer),
            WasmCallResult::Trap(trap) => {
                let failure = if trap.kind == "extension_not_found" {
                    CallFailure::NotLoaded
                } else {
                    CallFailure::Trapped {
                        kind: trap.kind,
                        message: printable(&trap.message).to_string(),
                    }
                };
                Err(CallError::new(operation, extension, export, failure))
            }
        }
    }
}

/// `bytes`, a JSON object, with `members` added at its end. Not an object: as it is. A text splice, so a
/// graph-sized input is not parsed to carry two small members.
fn splice(bytes: &[u8], members: &serde_json::Map<String, Value>) -> Vec<u8> {
    let trimmed = bytes.trim_ascii_end();
    let Some(body) = trimmed.strip_suffix(b"}") else {
        return bytes.to_vec();
    };
    if !body.trim_ascii_start().starts_with(b"{") {
        return bytes.to_vec();
    }
    let mut first = body.trim_ascii_start()[1..].trim_ascii().is_empty();
    // One allocation: the input is copied once, with room for the members, not grown by them.
    let mut out = Vec::with_capacity(body.len() + 256);
    out.extend_from_slice(body);
    for (name, value) in members {
        if !first {
            out.push(b',');
        }
        first = false;
        out.extend(serde_json::to_vec(name).expect("a string serializes"));
        out.push(b':');
        out.extend(serde_json::to_vec(value).expect("a value serializes"));
    }
    out.push(b'}');
    out
}

/// Decode an export's `answer` as the protocol type `expected` names, never masked (D-31, D-33(1)). Every answer is
/// read whole and typed where it is decoded, each string prose or data its named reader acts on: a prompt's, a
/// renderer's and a hook's ([`crate::answers`]), a pass's, a rule's and a checker's ([`crate::reported`]), a
/// declaration's ([`crate::protocol::load_declaration`]). A text-reading operation's answer is read as JSON first, so a
/// member it repeats is its last.
pub(crate) fn decode<O: DeserializeOwned>(
    operation: Operation,
    extension: &str,
    export: &str,
    answer: &[u8],
    expected: &'static str,
) -> Result<O, CallError> {
    let decoded = if operation.reads_text() {
        serde_json::from_slice::<Value>(answer).and_then(serde_json::from_value)
    } else {
        serde_json::from_slice(answer)
    };
    decoded.map_err(|e| malformed(operation, extension, export, expected, &e))
}

fn malformed(
    operation: Operation,
    extension: &str,
    export: &str,
    expected: &'static str,
    error: &serde_json::Error,
) -> CallError {
    let reason = printable(&error.to_string()).to_string();
    CallError::new(
        operation,
        extension,
        export,
        CallFailure::Malformed { expected, reason },
    )
}

pub(crate) fn encode<T: Serialize>(
    operation: Operation,
    extension: &str,
    export: &str,
    input: &T,
) -> Result<Vec<u8>, CallError> {
    ExtensionCalls::encode(input)
        .bytes
        .map_err(|failure| CallError::new(operation, extension, export, failure))
}

/// The host diagnostics of `extension`'s pass answer, in canonical order
/// (code, then file and line, then message), whatever order the guest built
/// them in. Each names `extension` as its origin
/// ([`Diagnostic::from_extension`]); one without a span that names an entity
/// gets that entity's (`span_of`), and one that names an entity carries it
/// as `DiagnosticData::Subject`: exact when `span_of` finds it, else prose (D-33(4)), as its message and suggestion
/// are, written through the display door.
pub fn pass_diagnostics(
    extension: &str,
    output: Passed,
    span_of: impl Fn(&str) -> Option<SourceSpan>,
) -> Vec<Diagnostic> {
    let mut diagnostics: Vec<Diagnostic> = output
        .diagnostics
        .into_iter()
        .map(|diagnostic| {
            let Noted {
                code,
                severity,
                message,
                span,
                suggestion,
                entity,
            } = diagnostic;
            let severity = match severity {
                PassSeverity::Error => Severity::Error,
                PassSeverity::Warning => Severity::Warning,
                PassSeverity::Info => Severity::Info,
            };
            let mut reported =
                Diagnostic::from_extension(extension, code, severity, message.printable());
            reported.span = span.map(source_span);
            reported.suggestion =
                suggestion.map(|suggestion| String::from(suggestion.printable()).into());
            // The entity the guest names is the diagnostic's subject,
            // even one the graph lacks: navigation reads data, never the
            // message (ADR 0016). A guest's own `data` is not carried.
            reported.data = entity.map(|named| {
                let entity = match span_of(&named) {
                    Some(_) => named,
                    None => printable(&named).into(),
                };
                Box::new(DiagnosticData::Subject { entity })
            });
            reported.placed_at_subject(&span_of)
        })
        .collect();
    diagnostics.sort_by(|a, b| {
        a.code
            .cmp(&b.code)
            .then_with(|| {
                a.span
                    .as_ref()
                    .map(|s| (s.file.as_str(), s.start_line))
                    .cmp(&b.span.as_ref().map(|s| (s.file.as_str(), s.start_line)))
            })
            .then_with(|| a.message.cmp(&b.message))
    });
    diagnostics
}

fn source_span(span: PassSpan) -> SourceSpan {
    SourceSpan {
        file: Sym::new(&span.file),
        start_line: span.start_line,
        start_col: span.start_col,
        end_line: span.end_line,
        end_col: span.end_col,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::InProcessRuntime;

    #[specforge_test_macros::test(requirement = "FEATURE-013")]
    fn a_pass_input_that_does_not_encode_fails_each_pass_without_a_call() {
        let runtime = InProcessRuntime::new();
        let calls = ExtensionCalls::new(&runtime);
        let input = Encoded::<PassInput> {
            bytes: Err(CallFailure::Unencodable {
                reason: "no".to_string(),
            }),
            _type: PhantomData,
        };
        for (pass, export) in [("a", "__pass_a"), ("b", "__pass_b")] {
            let error = calls.run_pass("@t/x", pass, &input).unwrap_err();
            assert_eq!(error.export, export);
            assert!(
                error
                    .to_string()
                    .ends_with("was not called: its input does not encode: no"),
                "{error}"
            );
        }
        assert!(runtime.calls().is_empty(), "nothing is sent");
    }
}
