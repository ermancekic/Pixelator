//! The MCP protocol: JSON-RPC messages, the handshake and the resources. The tools are in tools.rs, the way over HTTP
//! in server/transport.rs and the one over stdin and stdout in stdio.rs.
use serde::Deserialize;
use serde_json::{Map, Value, json};

use crate::guide::{ARTIST_GUIDE_TEXT, ARTIST_GUIDE_URI, WORKFLOW, WORKFLOW_URI};
use crate::tool_text::INSTRUCTIONS;
use crate::tools::{ToolContext, call_tool, tool_list};

pub const LATEST_PROTOCOL_VERSION: &str = "2025-11-25";
pub const SUPPORTED_PROTOCOL_VERSIONS: [&str; 5] = [
    LATEST_PROTOCOL_VERSION,
    "2025-06-18",
    "2025-03-26",
    "2024-11-05",
    "2024-10-07",
];

/// Whether a value is a JSON-RPC 2.0 message: a request, a notification, or a client's answer to a request.
pub fn is_message(value: &Value) -> bool {
    let id = value.get("id");
    let named = id.is_some_and(|id| id.is_string() || id.is_number());
    value["jsonrpc"] == "2.0"
        && match value.get("method") {
            Some(method) => method.is_string() && (named || id.is_none()),
            None => named && (value.get("result").is_some() || value.get("error").is_some()),
        }
}

/// Whether a message expects an answer.
pub fn is_request(message: &Value) -> bool {
    message.get("method").is_some() && message.get("id").is_some()
}

/// What the service reads of an initialize request. Everything else a client says about itself is left alone.
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Initialize {
    protocol_version: String,
    #[serde(default)]
    pub client_info: ClientInfo,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct ClientInfo {
    pub name: String,
}

impl Initialize {
    /// Reads an initialize request; None for any other message and for one that names no version.
    pub fn read(message: &Value) -> Option<Initialize> {
        if message["method"] != "initialize" || !is_request(message) {
            return None;
        }
        Initialize::deserialize(&message["params"]).ok()
    }
}

/// The version asked for if the service speaks it, else the latest.
fn initialize_result(message: &Value) -> Value {
    let requested = Initialize::read(message).map(|request| request.protocol_version);
    let version = SUPPORTED_PROTOCOL_VERSIONS
        .into_iter()
        .find(|version| requested.as_deref() == Some(version))
        .unwrap_or(LATEST_PROTOCOL_VERSION);
    json!({
        "protocolVersion": version,
        "capabilities": { "tools": { "listChanged": true }, "resources": { "listChanged": true } },
        "serverInfo": { "name": "pixelator", "version": env!("CARGO_PKG_VERSION") },
        "instructions": INSTRUCTIONS,
    })
}

fn resource_list() -> Value {
    json!({ "resources": [
        { "uri": WORKFLOW_URI, "name": "artist-workflow", "mimeType": "text/markdown", "description": "Portable Pixel Artist workflow for Codex, Claude and Antigravity" },
        { "uri": ARTIST_GUIDE_URI, "name": "artist-guide", "mimeType": "text/markdown", "description": "Source-backed Pixel Art best practices and visual review checklist for every artist task" },
    ] })
}

fn read_resource(uri: &str) -> Result<Value, Value> {
    let text = match uri {
        WORKFLOW_URI => WORKFLOW,
        ARTIST_GUIDE_URI => ARTIST_GUIDE_TEXT,
        _ => {
            let mut error = rpc_error(INVALID_PARAMS, &format!("Resource not found: {uri}"));
            error["data"] = json!({ "uri": uri });
            return Err(error);
        }
    };
    Ok(json!({ "contents": [{ "uri": uri, "text": text }] }))
}

const INVALID_PARAMS: i64 = -32602;

fn rpc_error(code: i64, message: &str) -> Value {
    json!({ "code": code, "message": message })
}

/// Answers one JSON-RPC message; None for one that expects no answer.
pub fn handle_message(context: &ToolContext, message: &Value) -> Option<Value> {
    if !is_request(message) {
        return None;
    }
    let params = &message["params"];
    let text = |key: &str| params[key].as_str().unwrap_or("");
    let outcome = match message["method"].as_str()? {
        "initialize" => Ok(initialize_result(message)),
        "ping" => Ok(json!({})),
        "tools/list" => Ok(tool_list()),
        "tools/call" => {
            let none = Value::Object(Map::new());
            let arguments = params.get("arguments").unwrap_or(&none);
            call_tool(context, text("name"), arguments).ok_or_else(|| {
                rpc_error(INVALID_PARAMS, &format!("Tool {} not found", text("name")))
            })
        }
        "resources/list" => Ok(resource_list()),
        "resources/templates/list" => Ok(json!({ "resourceTemplates": [] })),
        "resources/read" => read_resource(text("uri")),
        _ => Err(rpc_error(-32601, "Method not found")),
    };
    let id = &message["id"];
    Some(match outcome {
        Ok(result) => json!({ "result": result, "jsonrpc": "2.0", "id": id }),
        Err(error) => json!({ "jsonrpc": "2.0", "id": id, "error": error }),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn takes_requests_notifications_and_answers_of_a_client() {
        for valid in [
            json!({ "jsonrpc": "2.0", "id": 1, "method": "ping" }),
            json!({ "jsonrpc": "2.0", "id": "a", "method": "ping", "params": {} }),
            json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }),
            json!({ "jsonrpc": "2.0", "id": 1, "result": {} }),
            json!({ "jsonrpc": "2.0", "id": 1, "error": { "code": 1, "message": "" } }),
        ] {
            assert!(is_message(&valid), "{valid}");
        }
        for invalid in [
            json!(null),
            json!([]),
            json!({ "id": 1, "method": "ping" }),
            json!({ "jsonrpc": "1.0", "id": 1, "method": "ping" }),
            json!({ "jsonrpc": "2.0", "id": null, "method": "ping" }),
            json!({ "jsonrpc": "2.0", "id": {}, "method": "ping" }),
            json!({ "jsonrpc": "2.0", "id": 1, "method": 5 }),
            json!({ "jsonrpc": "2.0", "id": 1 }),
            json!({ "jsonrpc": "2.0", "result": {} }),
        ] {
            assert!(!is_message(&invalid), "{invalid}");
        }
    }
}
