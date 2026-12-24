//! MCP over HTTP: JSON-RPC messages by POST, a session per client, and its stream for server messages.
use std::convert::Infallible;
use std::time::Duration;

use axum::body::{Body, Bytes};
use axum::extract::State;
use axum::extract::rejection::BytesRejection;
use axum::http::{HeaderMap, HeaderName, StatusCode, header};
use axum::response::{IntoResponse, Response};
use futures_util::stream;
use pixelator_engine::AppError;
use serde_json::{Value, json};

use super::answers::{ApiError, Json, body_error, is_json, read_json};
use super::sessions::McpServer;
use super::{Shared, blocking};
use crate::mcp::{Initialize, SUPPORTED_PROTOCOL_VERSIONS, handle_message, is_message, is_request};
use crate::tools::ToolContext;

const SESSION_ID: HeaderName = HeaderName::from_static("mcp-session-id");
const PROTOCOL_VERSION: &str = "mcp-protocol-version";
const MAX_BATCH: usize = 100;

/// Why the transport does not take a request.
pub enum Refusal {
    /// A JSON-RPC error that answers the message with this ID, or null.
    Rpc {
        status: StatusCode,
        code: i64,
        message: String,
        id: Value,
    },
    Api(AppError),
    /// Only POST works without a session.
    NoSession,
}

impl From<AppError> for Refusal {
    fn from(error: AppError) -> Self {
        Refusal::Api(error)
    }
}

impl IntoResponse for Refusal {
    fn into_response(self) -> Response {
        match self {
            Refusal::Rpc {
                status,
                code,
                message,
                id,
            } => {
                let body = json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } });
                (status, Json(body)).into_response()
            }
            Refusal::Api(error) => ApiError(error).into_response(),
            Refusal::NoSession => {
                let error = AppError::with_status(
                    "METHOD_NOT_ALLOWED",
                    "Without an MCP session, use POST.",
                    405,
                );
                ([(header::ALLOW, "POST")], ApiError(error)).into_response()
            }
        }
    }
}

fn refuse(status: StatusCode, code: i64, message: impl Into<String>) -> Refusal {
    Refusal::Rpc {
        status,
        code,
        message: message.into(),
        id: Value::Null,
    }
}

fn stopped(id: Value) -> Refusal {
    Refusal::Rpc {
        status: StatusCode::SERVICE_UNAVAILABLE,
        code: -32000,
        message: "The MCP server is stopped. Start it in Pixelator.".into(),
        id,
    }
}

fn accepts(headers: &HeaderMap, mime: &str) -> bool {
    headers
        .get(header::ACCEPT)
        .and_then(|value| value.to_str().ok())
        .is_some_and(|accept| accept.contains(mime))
}

/// The session a request names, which must still be open.
fn named_session(server: &McpServer, headers: &HeaderMap) -> Result<Option<String>, Refusal> {
    server.expire_idle();
    let mut ids = headers.get_all(SESSION_ID).iter();
    let id = ids.next().map(|id| id.to_str().unwrap_or("").to_string());
    if ids.next().is_some() {
        return Err(AppError::new("INVALID_SESSION", "Invalid MCP session.").into());
    }
    if id.as_ref().is_some_and(|id| !server.has_session(id)) {
        return Err(refuse(
            StatusCode::NOT_FOUND,
            -32001,
            "MCP session ended. Please reconnect.",
        ));
    }
    Ok(id)
}

fn check_version(headers: &HeaderMap) -> Result<(), Refusal> {
    let Some(version) = headers.get(PROTOCOL_VERSION) else {
        return Ok(());
    };
    let version = version.to_str().unwrap_or("");
    if SUPPORTED_PROTOCOL_VERSIONS.contains(&version) {
        return Ok(());
    }
    Err(refuse(
        StatusCode::BAD_REQUEST,
        -32000,
        format!(
            "Bad Request: Unsupported protocol version: {version} (supported versions: {})",
            SUPPORTED_PROTOCOL_VERSIONS.join(", ")
        ),
    ))
}

pub async fn post(
    State(state): State<Shared>,
    headers: HeaderMap,
    body: Result<Bytes, BytesRejection>,
) -> Result<Response, Refusal> {
    let body = body.map_err(body_error)?;
    let body = is_json(&headers).then(|| read_json(&body)).transpose()?;
    if !state.mcp.is_running() {
        let id = body.as_ref().map(|body| body["id"].clone());
        return Err(stopped(id.unwrap_or(Value::Null)));
    }
    let session = named_session(&state.mcp, &headers)?;
    let tool_call = body
        .as_ref()
        .is_some_and(|body| body["method"] == "tools/call");
    let _active = state.mcp.begin_request(session.as_deref(), tool_call);
    if !accepts(&headers, "application/json") || !accepts(&headers, "text/event-stream") {
        return Err(refuse(
            StatusCode::NOT_ACCEPTABLE,
            -32000,
            "Not Acceptable: Client must accept both application/json and text/event-stream",
        ));
    }
    let messages = match body {
        None => {
            return Err(refuse(
                StatusCode::UNSUPPORTED_MEDIA_TYPE,
                -32000,
                "Unsupported Media Type: Content-Type must be application/json",
            ));
        }
        Some(Value::Array(messages)) => messages,
        Some(message) => vec![message],
    };
    let invalid = |code, message: &str| Err(refuse(StatusCode::BAD_REQUEST, code, message));
    if messages.len() > MAX_BATCH {
        return invalid(
            -32600,
            "Invalid Request: Batch must not exceed 100 messages",
        );
    }
    if !messages.iter().all(is_message) {
        return invalid(-32700, "Parse error: Invalid JSON-RPC message");
    }
    let opening = messages.iter().find_map(Initialize::read);
    if opening.is_some() {
        if session.is_some() {
            return invalid(-32600, "Invalid Request: Server already initialized");
        }
        if messages.len() > 1 {
            return invalid(
                -32600,
                "Invalid Request: Only one initialization request is allowed",
            );
        }
    } else {
        // An initialize that names no version opens no session.
        let unread = messages
            .iter()
            .any(|message| message["method"] == "initialize");
        if unread && session.is_none() {
            return invalid(-32000, "Bad Request: Server not initialized");
        }
        check_version(&headers)?;
    }
    if !messages.iter().any(is_request) {
        return Ok(StatusCode::ACCEPTED.into_response());
    }

    let worker = state.clone();
    let answers = blocking(move || {
        let base_url = format!("http://127.0.0.1:{}", worker.port);
        let context = ToolContext {
            store: &worker.store,
            export_dir: worker.data_dir.join("exports"),
            base_url: Some(&base_url),
        };
        Ok(messages
            .iter()
            .filter_map(|message| handle_message(&context, message))
            .collect::<Vec<_>>())
    })
    .await;
    let mut answers = answers.map_err(|error| {
        eprintln!("pixelator: {error}");
        refuse(
            StatusCode::INTERNAL_SERVER_ERROR,
            -32603,
            "Internal server error",
        )
    })?;
    let answer = if answers.len() == 1 {
        answers.remove(0)
    } else {
        Value::Array(answers)
    };
    let session = match opening {
        Some(opening) => Some(state.mcp.open_session(&opening.client_info)),
        None => session,
    };
    let session = session.map(|id| [(SESSION_ID, id)]);
    Ok((session, Json(answer)).into_response())
}

/// The session of a request that cannot do without one.
fn required_session(server: &McpServer, headers: &HeaderMap) -> Result<String, Refusal> {
    let id = named_session(server, headers)?.ok_or(Refusal::NoSession)?;
    server.touch(&id);
    Ok(id)
}

/// Frees a session's stream when the client goes away.
struct OpenStream {
    state: Shared,
    session: String,
}

impl Drop for OpenStream {
    fn drop(&mut self) {
        self.state.mcp.close_stream(&self.session);
    }
}

/// The stream a session may hold for server messages. Pixelator sends none, but keeps it alive.
pub async fn get(State(state): State<Shared>, headers: HeaderMap) -> Result<Response, Refusal> {
    if !state.mcp.is_running() {
        return Err(stopped(Value::Null));
    }
    let session = required_session(&state.mcp, &headers)?;
    if !accepts(&headers, "text/event-stream") {
        return Err(refuse(
            StatusCode::NOT_ACCEPTABLE,
            -32000,
            "Not Acceptable: Client must accept text/event-stream",
        ));
    }
    check_version(&headers)?;
    let closed = state.mcp.open_stream(&session).ok_or_else(|| {
        refuse(
            StatusCode::CONFLICT,
            -32000,
            "Conflict: Only one SSE stream is allowed per session",
        )
    })?;
    let shutdown = state.shutdown.subscribe();
    let open = OpenStream {
        state,
        session: session.clone(),
    };
    let comments = stream::unfold(
        (closed, shutdown, open),
        |(mut closed, mut shutdown, open)| async move {
            tokio::select! {
                _ = tokio::time::sleep(Duration::from_secs(15)) => {
                    let comment = Bytes::from_static(b": keepalive\n\n");
                    Some((Ok::<_, Infallible>(comment), (closed, shutdown, open)))
                }
                _ = closed.changed() => None,
                _ = shutdown.changed() => None,
            }
        },
    );
    let headers = [
        (header::CONTENT_TYPE, "text/event-stream"),
        (header::CACHE_CONTROL, "no-cache, no-transform"),
        (header::CONNECTION, "keep-alive"),
        (HeaderName::from_static("x-accel-buffering"), "no"),
    ];
    Ok((
        headers,
        [(SESSION_ID, session)],
        Body::from_stream(comments),
    )
        .into_response())
}

pub async fn delete(
    State(state): State<Shared>,
    headers: HeaderMap,
) -> Result<StatusCode, Refusal> {
    let session = required_session(&state.mcp, &headers)?;
    check_version(&headers)?;
    state.mcp.close_session(&session);
    Ok(StatusCode::OK)
}
