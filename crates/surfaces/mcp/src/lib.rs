//! The MCP server: its tools, prompts, resources and events, each one typed definition (ADR 0033, ADR 0048) over
//! `specforge-ops`, through one request pipeline (ADR 0024) and the stdio transport this crate owns (ADR 0062).
//! It serves projects from disk (ADR 0025); `McpServer` is its entry.

extern crate self as specforge_mcp;

pub mod args;
pub mod containment;
pub mod events;
mod extension_dispatch;
mod extension_reply;
pub mod lifecycle;
pub mod message;
pub mod modern;
pub mod mutation;
pub mod prompt;
pub mod prompts;
pub mod protocol;
mod refusal;
pub mod registry;
pub mod reply;
pub mod resource;
pub mod resources;
pub mod state;
pub mod stdio;
pub mod subscriptions;
mod surface_call;
pub mod surface_table;
pub mod target;
#[cfg(feature = "testing")]
pub mod testing;
pub mod tool;
pub mod tools;
pub mod uri_template;
mod written_json;

use events::{EventSink, McpEvent};
use protocol::router::route;
use protocol::{JsonRpcResponse, parse_request_value};
use serde_json::Value;
use state::McpState;

pub struct McpServer {
    state: McpState,
}

impl Default for McpServer {
    fn default() -> Self {
        Self::new()
    }
}

impl McpServer {
    /// A server over the real adapters, built here: what a test or an embedder that builds no ports of its own
    /// serves with. A surface passes the ports it built ([`Self::over`]).
    pub fn new() -> Self {
        Self::over(real_ports())
    }

    /// A server whose effects go through `ports`, the effect-plane adapters its surface built once (ADR 0335).
    pub fn over(ports: specforge_effects::Ports) -> Self {
        Self {
            state: McpState::new(ports),
        }
    }

    /// A server whose root is `root`: the project at or above it is served
    /// by `initialize` (unless the client names a `projectRoot`), or by the
    /// first request that finds one there.
    pub fn with_project_root(root: std::path::PathBuf) -> Self {
        Self::new().serving(root)
    }

    /// The same server, its root `root` ([`Self::with_project_root`]).
    pub fn serving(mut self, root: std::path::PathBuf) -> Self {
        self.state.root = Some(root);
        self
    }

    /// The same server, its events recorded into `sink` instead of
    /// discarded (a test's `testing::EventLog`). Every server
    /// records into [`events::Discard`] until given another sink.
    pub fn with_events(mut self, sink: impl EventSink + 'static) -> Self {
        self.state.events = Box::new(sink);
        self
    }

    /// Handle one incoming message, a request, a notification or (in a
    /// 2025-03-26 session) a JSON-RPC batch of them, and return the reply
    /// to send, if any.
    pub fn handle_message(&mut self, input: &str) -> Option<String> {
        self.handle_bytes(input.as_bytes())
    }

    /// [`Self::handle_message`] over the message's bytes: bytes that are not
    /// JSON, invalid UTF-8 included (RFC 8259 section 8.1), are a -32700
    /// Parse error.
    fn handle_bytes(&mut self, input: &[u8]) -> Option<String> {
        let message: Value = match serde_json::from_slice(input) {
            Ok(message) => message,
            Err(_) => {
                let response =
                    JsonRpcResponse::error(None, protocol::error_codes::PARSE_ERROR, "Parse error");
                self.report_protocol_error(&response, None);
                return Some(wire_json(&response));
            }
        };
        match message {
            Value::Array(batch) => self.handle_batch(batch),
            single => self
                .handle_request(single)
                .map(|response| wire_json(&response)),
        }
    }

    /// A JSON-RPC batch: the response to each request in it, in order, or
    /// nothing when it holds only notifications. Only a 2025-03-26 session
    /// accepts batches (later revisions removed them); an empty batch is an
    /// invalid request.
    fn handle_batch(&mut self, batch: Vec<Value>) -> Option<String> {
        let refusal = if batch.is_empty() {
            Some("Invalid Request: empty batch".to_string())
        } else if !self.state.accepts_batches() {
            Some(format!(
                "Invalid Request: JSON-RPC batches need protocol version {}",
                lifecycle::BATCHING_PROTOCOL_VERSION
            ))
        } else {
            None
        };
        if let Some(message) = refusal {
            let response =
                JsonRpcResponse::error(None, protocol::error_codes::INVALID_REQUEST, message);
            self.report_protocol_error(&response, None);
            return Some(wire_json(&response));
        }

        let responses: Vec<JsonRpcResponse> = batch
            .into_iter()
            .filter_map(|member| self.handle_request(member))
            .collect();
        if responses.is_empty() {
            return None;
        }
        Some(wire_json(&responses))
    }

    /// One request or notification; notifications get no response.
    fn handle_request(&mut self, message: Value) -> Option<JsonRpcResponse> {
        let request = match parse_request_value(message) {
            Ok(req) => req,
            Err(err_response) => {
                self.report_protocol_error(&err_response, None);
                return Some(err_response);
            }
        };

        // Notifications (no id) don't get responses in JSON-RPC
        let is_notification = request.id.is_none();

        let method = request.method.clone();
        // A handler that panics is a server fault: the request gets -32603
        // and the server keeps serving (ADR 0004 D4-a). The reply names no
        // panic message, path or backtrace.
        let id = request.id.clone();
        // A request whose _meta names a revision is served on its own
        // (MCP 2026-07-28); the rest follow what initialize negotiated.
        let modern = modern::is_modern(&request.method, &request.params);
        let revision = self.state.negotiated();
        let response = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            if modern {
                modern::handle(&mut self.state, &request.method, request.params, request.id)
            } else {
                route(
                    &mut self.state,
                    revision,
                    &request.method,
                    request.params,
                    request.id,
                )
            }
        }))
        .unwrap_or_else(|_| {
            Some(JsonRpcResponse::error(
                id,
                protocol::error_codes::INTERNAL_ERROR,
                "Internal error: the request failed unexpectedly",
            ))
        });
        if let Some(response) = &response {
            self.report_protocol_error(response, Some(&method));
        }

        if is_notification {
            return None;
        }
        response
    }

    /// Record `mcp_protocol_error_handled` when `response` is an error.
    fn report_protocol_error(&mut self, response: &JsonRpcResponse, method: Option<&str>) {
        let Some(error) = &response.error else {
            return;
        };
        self.state.events.record(McpEvent::McpProtocolErrorHandled {
            error_code: error.code,
            error_message: error.message.clone(),
            request_method: method.map(str::to_string),
        });
    }

    pub fn state(&self) -> &McpState {
        &self.state
    }

    /// The notifications queued since the last call, oldest first: the host
    /// writes them after the response of the message that queued them
    /// ([`McpServer::serve_stdio`] is the stdio host).
    pub fn take_notifications(&mut self) -> Vec<serde_json::Value> {
        self.state
            .subscriptions
            .drain()
            .iter()
            .map(subscriptions::Notification::framed)
            .collect()
    }

    /// The connection ended ([`McpServer::serve_stdio`] calls it when the
    /// stdio connection ends): every subscription and listen stream ends.
    pub fn disconnect(&mut self) {
        self.state.subscriptions.disconnect(&mut *self.state.events);
    }

    /// The same server, its projects' extensions running in `runtime` instead of the runtime each
    /// project builds for itself (`specforge_component::ComponentRuntime::with_user_cache`): how a
    /// test serves extensions in process (`specforge_wasm::testing::InProcessRuntime`).
    pub fn with_extension_runtime(mut self, runtime: specforge_project::SharedRuntime) -> Self {
        self.state.extension_runtime = Some(runtime);
        self
    }

    /// The same server, doctor checking `solver` instead of z3 from PATH: how a test fixes what
    /// doctor's toolchain finding says (`specforge_ops::testing::ScriptedSolver`).
    pub fn with_solver(
        mut self,
        solver: std::sync::Arc<dyn specforge_ops::solver::Solver>,
    ) -> Self {
        self.state.solver = solver;
        self
    }

    /// The same server, `specforge.collect` running commands on `machine` instead of the user's
    /// (`specforge_ops::testing::ScriptedMachine`, ADR 0125).
    pub fn with_collector_machine(
        mut self,
        machine: std::sync::Arc<dyn specforge_ops::analysis::collect::CollectorMachine>,
    ) -> Self {
        self.state.collector_machine = machine;
        self
    }

    /// The same server, its effects approved by `consent` instead of the user's consent store
    /// (`specforge_effects::testing::MemoryConsent`, ADR 0335 D2.5).
    pub fn with_consent(mut self, consent: specforge_effects::SharedConsent) -> Self {
        self.state.consent = Some(consent);
        self
    }

    /// The same server, every session it opens parsing each source file within `deadline` instead of
    /// [`specforge_project::SESSION_PARSE_DEADLINE`]: how a production entry point states production's, for a binary
    /// built for its tests would otherwise take the counted one.
    pub fn with_parse_deadline(mut self, deadline: specforge_project::Deadline) -> Self {
        self.state.set_parse_deadline(deadline);
        self
    }
}

/// The real adapters, built here: [`McpServer::new`]'s.
fn real_ports() -> specforge_effects::Ports {
    let process: specforge_effects::SharedProcess = std::sync::Arc::new(specforge_process::Runner);
    specforge_effects::Ports {
        git: std::sync::Arc::new(specforge_git::Gix::default()),
        process,
        http: std::sync::Arc::new(specforge_http::Client::new()),
        fs: std::sync::Arc::new(specforge_fs::LocalFs),
    }
}

/// `message` as one line of JSON from the data door (`remedy::json_document`, ADR 0230, D-26): exact (a path, a file's
/// text and a structured result are what the client acts on; a message it shows was masked where it was built), each C1
/// and bidirectional character a string holds (a file name, a title) out as its `\uXXXX` escape, which serde_json alone
/// leaves raw, so none reaches the client's pipe; the line parses to the same message.
pub(crate) fn wire_json<T: serde::Serialize + ?Sized>(message: &T) -> String {
    String::from(
        specforge_common::remedy::json_document(message, false)
            .expect("JSON-RPC message serialization cannot fail"),
    )
}

/// `value` as the JSON text a reply hands a client (a tool's `content[].text`, a resource's or a prompt message's
/// text): the data door's, as [`wire_json`]'s line is, so the text the client decodes from the line holds each C1 and
/// bidirectional character as its `\uXXXX` escape too, and still parses to `value`.
pub(crate) fn json_text<T: serde::Serialize + ?Sized>(value: &T) -> String {
    String::from(
        specforge_common::remedy::json_document(value, false).expect("a reply's value serializes"),
    )
}

/// `value` as a reply hands it a model (D-28(1), typed at the source): each member as its type says it is made, a
/// [`specforge_common::remedy::Data`] member (an id, a path, a span, an edit and the text it writes) exact, every other
/// string prose through the display door ([`specforge_common::remedy::for_model`]); a map's key as a string value is
/// (prose unless marked data, D-30(2)). No list of member names decides.
pub(crate) fn for_model<T: serde::Serialize + ?Sized>(value: &T) -> Value {
    specforge_common::remedy::for_model(value).expect("a reply serializes")
}

/// A text a reply hands a model (a tool's text block, a resource's or a prompt message's text), by what made it
/// (D-28(1)).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ModelText {
    /// A document made for a model where its values were made: an export or a pack written for
    /// [`specforge_common::remedy::Reader::Model`], or a typed value written by [`for_model`]. Its prose is masked and
    /// its data exact already; it is written by the data door ([`specforge_common::remedy::exact_json`]), its C1 and
    /// bidirectional characters escaped.
    Made(String),
    /// Text no type describes: prose the host wrote (an instruction, a message), or an extension's output. A JSON
    /// text is written from its parsed value ([`ModelText::parsed`]), each of its strings and keys through the display
    /// door (it holds no [`specforge_common::remedy::Data`]); any other text through the display door with its lines
    /// ([`specforge_common::remedy::printable_lines`]).
    Prose(String),
}

impl ModelText {
    /// A typed `value` made for a model now: [`ModelText::Made`] of its JSON for a model, its members in the order
    /// its type writes them ([`specforge_common::remedy::Reader::json`]).
    pub(crate) fn of<T: serde::Serialize + ?Sized>(value: &T) -> Self {
        ModelText::Made(
            specforge_common::remedy::Reader::Model
                .json(value)
                .expect("a reply serializes"),
        )
    }

    /// A text no type describes, as a model reads it when it is JSON (D-30(1)): written from its parsed value as
    /// `typed` types it ([`ModelText::of`]), never as the text, so a member the text repeats (which the parse drops)
    /// reaches no model, and each number as written (D-32(5), [`written_json::Json`]); `None` when it is no JSON. The
    /// one path of every such text, an extension's ([`crate::extension_reply::Held::text`]) and the host's
    /// ([`ModelText::Prose`]).
    pub(crate) fn parsed<T: serde::Serialize>(
        text: &str,
        typed: impl FnOnce(written_json::Json) -> T,
    ) -> Option<Self> {
        written_json::Json::parse(text).map(|value| ModelText::of(&typed(value)))
    }

    /// The text as the reply writes it.
    pub(crate) fn written(&self) -> String {
        match self {
            ModelText::Made(text) => String::from(specforge_common::remedy::exact_json(text)),
            ModelText::Prose(text) => match ModelText::parsed(text, |value| value) {
                Some(made) => made.written(),
                None => specforge_common::remedy::printable_lines(text).to_string(),
            },
        }
    }

    /// The text as it was made, before it is written.
    pub fn text(&self) -> &str {
        match self {
            ModelText::Made(text) | ModelText::Prose(text) => text,
        }
    }
}

/// The first place in `arguments` (a call's, at any depth) whose text holds the mask a reply writes for a credential
/// (`credential_shape::MASK`, `‹masked›`), a string value or an object's key, named by its path from the arguments
/// (`edits[0].text`, `value.‹masked›`): a write of it would put the mask in a file (D-27(1), D-28(2)). Text that only
/// resembles a mask (`****`, `**bold****text**`) is no mask.
pub(crate) fn masked_argument(arguments: &Value) -> Option<String> {
    fn find(value: &Value, at: &str) -> Option<String> {
        let mask = specforge_common::credential_shape::MASK;
        match value {
            Value::String(text) => text.contains(mask).then(|| at.to_string()),
            Value::Array(items) => items
                .iter()
                .enumerate()
                .find_map(|(n, item)| find(item, &format!("{at}[{n}]"))),
            Value::Object(map) => map.iter().find_map(|(key, item)| {
                let named = if at.is_empty() {
                    key.clone()
                } else {
                    format!("{at}.{key}")
                };
                if key.contains(mask) {
                    return Some(named);
                }
                find(item, &named)
            }),
            _ => None,
        }
    }
    find(arguments, "")
}
