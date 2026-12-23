pub mod error_codes;
pub(crate) mod method;
pub mod router;

use serde::Serialize;
use serde_json::Value;
use specforge_common::written_json::Json;

#[derive(Debug)]
pub struct JsonRpcRequest {
    /// Absent or `null`: a notification.
    pub id: Option<Value>,
    pub method: String,
    pub params: Value,
}

#[derive(Debug, Serialize)]
pub struct JsonRpcResponse {
    pub jsonrpc: &'static str,
    /// Always present: JSON-RPC 2.0 requires `null` when the request's id
    /// could not be read (a parse error).
    pub id: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub result: Option<Json>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<JsonRpcError>,
}

#[derive(Debug, Clone, Serialize)]
pub struct JsonRpcError {
    pub code: i64,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub data: Option<Value>,
}

impl JsonRpcError {
    pub fn new(code: i64, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
            data: None,
        }
    }

    pub fn with_data(mut self, data: Value) -> Self {
        self.data = Some(data);
        self
    }
}

impl JsonRpcResponse {
    pub fn success(id: Option<Value>, result: impl Into<Json>) -> Self {
        Self {
            jsonrpc: "2.0",
            id,
            result: Some(result.into()),
            error: None,
        }
    }

    /// A successful response whose result is `message`.
    pub fn sent<M: crate::message::Message>(id: Option<Value>, message: &M) -> Self {
        let value = serde_json::to_value(message).expect("a message serializes");
        Self::success(id, value)
    }

    pub fn error(id: Option<Value>, code: i64, message: impl Into<String>) -> Self {
        Self::from_error(id, JsonRpcError::new(code, message))
    }

    pub fn from_error(id: Option<Value>, error: JsonRpcError) -> Self {
        Self {
            jsonrpc: "2.0",
            id,
            result: None,
            error: Some(error),
        }
    }

    pub fn error_with_data(
        id: Option<Value>,
        code: i64,
        message: impl Into<String>,
        data: Value,
    ) -> Self {
        Self::from_error(id, JsonRpcError::new(code, message).with_data(data))
    }
}

/// A JSON-RPC id as text: a string as it is, `null` as nothing, a number as
/// its JSON text.
pub fn id_text(id: &Value) -> String {
    match id {
        Value::String(text) => text.clone(),
        Value::Null => String::new(),
        other => other.to_string(),
    }
}

/// Read one JSON-RPC request object (a whole message, or one member of a
/// batch). Its members are taken as they are: serde_json reads a `Value` out of
/// an object that starts with its own private key as the JSON that key's text spells.
pub fn parse_request_value(mut value: Value) -> Result<JsonRpcRequest, JsonRpcResponse> {
    // Validate jsonrpc field
    if value.get("jsonrpc").and_then(|v| v.as_str()) != Some("2.0") {
        let id = value.get("id").cloned();
        return Err(JsonRpcResponse::error(
            id,
            error_codes::INVALID_REQUEST,
            "Invalid Request: missing or invalid jsonrpc version",
        ));
    }

    // Validate method field
    let Some(method) = value.get("method").and_then(|v| v.as_str()) else {
        let id = value.get("id").cloned();
        return Err(JsonRpcResponse::error(
            id,
            error_codes::INVALID_REQUEST,
            "Invalid Request: missing method",
        ));
    };

    let method = method.to_string();
    let mut taken = |member: &str| value.get_mut(member).map(Value::take);
    Ok(JsonRpcRequest {
        id: taken("id").filter(|id| !id.is_null()),
        method,
        params: taken("params").unwrap_or_default(),
    })
}
