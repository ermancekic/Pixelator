//! The local HTTP service: the editor's REST API, its event stream, the built editor itself and the MCP endpoint for
//! agents. Only local hosts and the editor's own origins are served.
use std::collections::HashMap;
use std::convert::Infallible;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::Router;
use axum::body::{Body, Bytes};
use axum::extract::{DefaultBodyLimit, Path as UrlPath, RawQuery, Request, State};
use axum::http::{HeaderMap, HeaderValue, Method, StatusCode, header};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use futures_util::stream::{self, Stream, StreamExt};
use pixelator_engine::AppError;
use pixelator_engine::engine::style_presets;
use serde_json::{Map, Value, json};
use tokio::sync::{broadcast, watch};

use crate::mcp::{self, ToolContext};
use crate::media;
use crate::schema::{self, Schema};
use crate::store::{ProjectImport, Store, internal, invalid_input, now};

pub const DEFAULT_PORT: u16 = 4317;
const BODY_LIMIT: usize = 16 * 1024 * 1024;
const SESSION_IDLE_MS: i64 = 300_000;
/// The clock value meaning "read the system clock".
const SYSTEM_CLOCK: i64 = i64::MIN;

pub struct Options {
    pub data_dir: PathBuf,
    pub database_path: Option<PathBuf>,
    pub port: u16,
    /// The built editor; None serves a hint instead.
    pub web_dir: Option<PathBuf>,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Agent {
    Claude,
    Codex,
    Antigravity,
}

impl Agent {
    const ALL: [Agent; 3] = [Agent::Claude, Agent::Codex, Agent::Antigravity];
    fn key(self) -> &'static str {
        match self {
            Agent::Claude => "claude",
            Agent::Codex => "codex",
            Agent::Antigravity => "antigravity",
        }
    }
    fn from_client(name: &str) -> Option<Agent> {
        let name = name.to_lowercase();
        if name.contains("antigravity") {
            Some(Agent::Antigravity)
        } else if name.contains("claude") {
            Some(Agent::Claude)
        } else if name.contains("codex") {
            Some(Agent::Codex)
        } else {
            None
        }
    }
}

#[derive(Default)]
struct AgentStatus {
    connected: bool,
    sessions: usize,
    last_seen_at: Option<String>,
}

struct Session {
    agent: Option<Agent>,
    last_seen: i64,
    active_requests: usize,
    closing: bool,
    /// The client's name from initialize; a session without one never finished initializing.
    client: Option<String>,
    standalone_stream: bool,
    closed: watch::Sender<bool>,
}

struct McpState {
    running: bool,
    started_at: Option<String>,
    requests: u64,
    tool_calls: u64,
    active_requests: i64,
    last_request_at: Option<String>,
    agents: HashMap<Agent, AgentStatus>,
    sessions: HashMap<String, Session>,
}

pub struct AppState {
    store: Arc<Mutex<Store>>,
    data_dir: PathBuf,
    port: u16,
    mcp: Mutex<McpState>,
    events: broadcast::Sender<String>,
    shutdown: watch::Sender<bool>,
    /// Session time frozen by set_clock, or SYSTEM_CLOCK.
    clock: AtomicI64,
}

type Shared = Arc<AppState>;

fn now_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

fn iso(ms: i64) -> String {
    chrono::DateTime::from_timestamp_millis(ms)
        .unwrap_or_default()
        .format("%Y-%m-%dT%H:%M:%S%.3fZ")
        .to_string()
}

impl AppState {
    /// The store, as createApp returned it next to the app.
    pub fn store(&self) -> std::sync::MutexGuard<'_, Store> {
        self.store
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Session time in milliseconds: the system clock, or the time set_clock froze it at.
    fn now_ms(&self) -> i64 {
        match self.clock.load(Ordering::Relaxed) {
            SYSTEM_CLOCK => now_ms(),
            frozen => frozen,
        }
    }

    /// Freezes the clock of MCP session bookkeeping at `ms` (milliseconds since the epoch), or hands it back to the
    /// system clock with None. Tests check the idle expiry with it, as the TypeScript tests did with a fake Date.
    #[doc(hidden)]
    pub fn set_clock(&self, ms: Option<i64>) {
        self.clock
            .store(ms.unwrap_or(SYSTEM_CLOCK), Ordering::Relaxed);
    }

    fn status_json(&self, mcp: &McpState) -> Value {
        let mut agents = Map::new();
        for agent in Agent::ALL {
            let status = &mcp.agents[&agent];
            agents.insert(agent.key().into(), json!({ "connected": status.connected, "sessions": status.sessions, "lastSeenAt": status.last_seen_at }));
        }
        json!({
            "running": mcp.running,
            "endpoint": format!("http://127.0.0.1:{}/mcp", self.port),
            "startedAt": mcp.started_at,
            "requests": mcp.requests,
            "toolCalls": mcp.tool_calls,
            "activeRequests": mcp.active_requests,
            "lastRequestAt": mcp.last_request_at,
            "agents": agents,
        })
    }

    fn status(&self) -> Value {
        let mcp = self
            .mcp
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        self.status_json(&mcp)
    }

    /// Recounts connected agents and tells every editor.
    fn broadcast_status(&self, mcp: &mut McpState) {
        for status in mcp.agents.values_mut() {
            status.connected = false;
            status.sessions = 0;
        }
        let seen = mcp
            .sessions
            .values()
            .filter(|session| !session.closing)
            .filter_map(|session| session.agent.map(|agent| (agent, iso(session.last_seen))))
            .collect::<Vec<_>>();
        for (agent, last_seen) in seen {
            let status = mcp.agents.entry(agent).or_default();
            status.connected = true;
            status.sessions += 1;
            if status
                .last_seen_at
                .as_ref()
                .is_none_or(|known| last_seen > *known)
            {
                status.last_seen_at = Some(last_seen);
            }
        }
        let event = json!({ "type": "mcp", "status": self.status_json(mcp) });
        let _ = self.events.send(format!(
            "data: {}\n\n",
            pixelator_render::js::to_json_string(&event)
        ));
    }

    fn close_session(&self, mcp: &mut McpState, id: &str) {
        if let Some(session) = mcp.sessions.remove(id) {
            let _ = session.closed.send(true);
            self.broadcast_status(mcp);
        }
    }

    /// shortcut: clients without an open stream expire after five idle minutes; their next request must reinitialize.
    fn expire_sessions(&self) {
        let mut mcp = self
            .mcp
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let now = self.now_ms();
        let expired = mcp
            .sessions
            .iter()
            .filter(|(_, session)| {
                session.active_requests == 0
                    && !session.standalone_stream
                    && now - session.last_seen >= SESSION_IDLE_MS
            })
            .map(|(id, _)| id.clone())
            .collect::<Vec<_>>();
        for id in expired {
            self.close_session(&mut mcp, &id);
        }
    }

    fn base_url(&self) -> String {
        format!("http://127.0.0.1:{}", self.port)
    }
}

/// Runs store work off the async threads, one request at a time like the single-threaded TypeScript service.
pub(crate) async fn with_store<T: Send + 'static>(
    state: &Shared,
    work: impl FnOnce(&Store, &AppState) -> Result<T, AppError> + Send + 'static,
) -> Result<T, AppError> {
    let state = state.clone();
    tokio::task::spawn_blocking(move || {
        let store = state
            .store
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        work(&store, &state)
    })
    .await
    .map_err(internal)?
}

pub struct ApiError(pub AppError);

impl From<AppError> for ApiError {
    fn from(error: AppError) -> Self {
        ApiError(error)
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        // Unexpected failures keep their details in the log, as the TypeScript service did.
        if self.0.status >= 500 {
            if self.0.message != crate::store::INTERNAL_MESSAGE {
                eprintln!("pixelator: {}", self.0);
            }
            return json_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                &json!({ "error": { "code": "INTERNAL_ERROR", "message": crate::store::INTERNAL_MESSAGE } }),
            );
        }
        let status =
            StatusCode::from_u16(self.0.status).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR);
        let mut error = json!({ "code": self.0.code, "message": self.0.message });
        if let Some(index) = self.0.operation_index {
            error["operationIndex"] = json!(index);
        }
        json_response(status, &json!({ "error": error }))
    }
}

type ApiResult = Result<Response, ApiError>;

fn json_response(status: StatusCode, value: &Value) -> Response {
    let mut response = (status, pixelator_render::js::to_json_string(value)).into_response();
    response.headers_mut().insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("application/json; charset=utf-8"),
    );
    response
}

fn ok_json<T: serde::Serialize>(value: T) -> ApiResult {
    json_ok(&value)
}

/// A 200 response with the value as JSON, numbers written like JavaScript writes them.
pub(crate) fn json_ok<T: serde::Serialize + ?Sized>(value: &T) -> ApiResult {
    let mut response =
        (StatusCode::OK, pixelator_render::js::to_json_string(value)).into_response();
    response.headers_mut().insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("application/json; charset=utf-8"),
    );
    Ok(response)
}

fn no_store(mut response: Response) -> Response {
    response
        .headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    response
}

pub(crate) fn bytes_response(mime: &str, bytes: Vec<u8>) -> Response {
    let mut response = Response::new(Body::from(bytes));
    response.headers_mut().insert(
        header::CONTENT_TYPE,
        HeaderValue::from_str(mime).unwrap_or(HeaderValue::from_static("application/octet-stream")),
    );
    response
}

pub(crate) fn png_response(bytes: Vec<u8>) -> Response {
    let mut response = bytes_response("image/png", bytes);
    response
        .headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-cache"));
    response
}

fn unreadable(status: u16) -> AppError {
    AppError::with_status(
        "INVALID_REQUEST",
        "The request could not be read. Check the JSON and Content-Type.",
        status,
    )
}

/// Request bodies as Fastify read them: JSON by content type, text as a string, nothing as undefined.
pub(crate) fn read_body(headers: &HeaderMap, bytes: &Bytes) -> Result<Option<Value>, AppError> {
    let content_type = headers
        .get(header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .unwrap_or("")
        .to_ascii_lowercase();
    let essence = content_type
        .split(';')
        .next()
        .unwrap_or("")
        .trim()
        .to_string();
    if essence.is_empty() {
        return Ok(None);
    }
    if essence == "application/json" || essence.ends_with("+json") {
        if bytes.iter().all(u8::is_ascii_whitespace) {
            return Err(unreadable(400));
        }
        return serde_json::from_slice(bytes)
            .map(Some)
            .map_err(|_| unreadable(400));
    }
    if essence.starts_with("text/plain") {
        return Ok(Some(Value::String(
            String::from_utf8_lossy(bytes).into_owned(),
        )));
    }
    if bytes.is_empty() {
        return Ok(None);
    }
    Err(unreadable(415))
}

/// The body of a route that expects a JSON object; a missing body fails like zod failed on undefined.
pub(crate) fn body_input(headers: &HeaderMap, bytes: &Bytes) -> Result<Value, AppError> {
    read_body(headers, bytes)?.ok_or_else(|| {
        AppError::new(
            "INVALID_INPUT",
            ": Invalid input: expected object, received undefined",
        )
    })
}

/// Query parameters as Fastify passed them to zod: repeated keys become arrays.
pub(crate) fn query_object(raw: Option<String>) -> Value {
    let mut map = Map::new();
    for (key, value) in url_pairs(raw.as_deref().unwrap_or("")) {
        match map.get_mut(&key) {
            Some(Value::Array(items)) => items.push(Value::String(value)),
            Some(existing) => {
                let first = existing.take();
                *existing = Value::Array(vec![first, Value::String(value)]);
            }
            None => {
                map.insert(key, Value::String(value));
            }
        }
    }
    Value::Object(map)
}

fn url_pairs(query: &str) -> Vec<(String, String)> {
    query
        .split('&')
        .filter(|pair| !pair.is_empty())
        .map(|pair| {
            let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
            (percent_decode(key), percent_decode(value))
        })
        .collect()
}

fn percent_decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let hex = |byte: u8| (byte as char).to_digit(16).map(|digit| digit as u8);
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        match bytes[index] {
            b'+' => {
                out.push(b' ');
                index += 1;
            }
            b'%' if index + 3 <= bytes.len() => {
                match (hex(bytes[index + 1]), hex(bytes[index + 2])) {
                    (Some(high), Some(low)) => {
                        out.push(high * 16 + low);
                        index += 3;
                    }
                    _ => {
                        out.push(b'%');
                        index += 1;
                    }
                }
            }
            byte => {
                out.push(byte);
                index += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn parse_with(schema: &Schema, value: Value) -> Result<Value, AppError> {
    schema.parse(value).map_err(|issues| invalid_input(&issues))
}

/// Host and Origin guard: only local access, and only the editor's own origins.
async fn local_only(State(state): State<Shared>, request: Request, next: Next) -> Response {
    let host = request
        .headers()
        .get(header::HOST)
        .and_then(|value| value.to_str().ok())
        .unwrap_or("");
    let hostname = if host.starts_with('[') {
        host.split_inclusive(']').next().unwrap_or(host)
    } else {
        host.split(':').next().unwrap_or(host)
    };
    if !["127.0.0.1", "localhost", "[::1]"].contains(&hostname) {
        return ApiError(AppError::with_status(
            "HOST_DENIED",
            "Only local access is allowed.",
            403,
        ))
        .into_response();
    }
    if let Some(origin) = request.headers().get(header::ORIGIN) {
        let allowed = [
            format!("http://127.0.0.1:{}", state.port),
            format!("http://localhost:{}", state.port),
            "http://127.0.0.1:5173".to_string(),
            "http://localhost:5173".to_string(),
        ];
        let origin = origin.to_str().ok().and_then(normalize_origin);
        if !origin.is_some_and(|origin| allowed.contains(&origin)) {
            return ApiError(AppError::with_status(
                "ORIGIN_DENIED",
                "This browser origin is not allowed.",
                403,
            ))
            .into_response();
        }
    }
    next.run(request).await
}

/// The origin of a URL as the URL parser writes it (scheme://host[:port], default port left out).
fn normalize_origin(text: &str) -> Option<String> {
    let (scheme, rest) = text.split_once("://")?;
    let scheme = scheme.to_ascii_lowercase();
    if !["http", "https"].contains(&scheme.as_str()) {
        return None;
    }
    let authority = rest.split(['/', '?', '#']).next()?;
    let authority = authority.rsplit('@').next()?.to_ascii_lowercase();
    if authority.is_empty() {
        return None;
    }
    let (host, port) = if authority.starts_with('[') {
        let end = authority.find(']')?;
        (
            authority[..=end].to_string(),
            authority[end + 1..].strip_prefix(':').map(str::to_string),
        )
    } else {
        match authority.split_once(':') {
            Some((host, port)) => (host.to_string(), Some(port.to_string())),
            None => (authority.clone(), None),
        }
    };
    let default = if scheme == "http" { "80" } else { "443" };
    Some(
        match port.filter(|port| !port.is_empty() && port != default) {
            Some(port) => {
                let port: u16 = port.parse().ok()?;
                format!("{scheme}://{host}:{port}")
            }
            None => format!("{scheme}://{host}"),
        },
    )
}

pub fn create_app(options: Options) -> Result<(Router, Shared), AppError> {
    let database = options
        .database_path
        .clone()
        .unwrap_or_else(|| options.data_dir.join("pixelator.sqlite"));
    let mut store = Store::open_when_free(&database.to_string_lossy())?;
    let (events, _) = broadcast::channel(256);
    let sender = events.clone();
    store.on_change(Box::new(move |event| {
        let _ = sender.send(format!(
            "data: {}\n\n",
            pixelator_render::js::to_json_string(&event)
        ));
    }));
    let mut agents = HashMap::new();
    for agent in Agent::ALL {
        agents.insert(agent, AgentStatus::default());
    }
    let (shutdown, _) = watch::channel(false);
    let state = Arc::new(AppState {
        store: Arc::new(Mutex::new(store)),
        data_dir: options.data_dir.clone(),
        port: options.port,
        mcp: Mutex::new(McpState {
            running: true,
            started_at: Some(now()),
            requests: 0,
            tool_calls: 0,
            active_requests: 0,
            last_request_at: None,
            agents,
            sessions: HashMap::new(),
        }),
        events,
        shutdown,
        clock: AtomicI64::new(SYSTEM_CLOCK),
    });
    let api = Router::new()
        .route("/api/health", get(health))
        .route("/api/mcp/status", get(mcp_status))
        .route("/api/mcp/{action}", post(mcp_action))
        .route("/api/presets", get(presets))
        .route("/api/projects", get(list_projects).post(create_project))
        .route("/api/projects/overview", get(project_overview))
        .route(
            "/api/projects/import",
            // Every exported project must import again, however long its history.
            post(import_project).layer(DefaultBodyLimit::disable()),
        )
        .route(
            "/api/projects/{id}",
            axum::routing::patch(update_project).delete(delete_project),
        )
        .route(
            "/api/projects/{id}/contact-sheet",
            get(media::contact_sheet_route),
        )
        .route("/api/projects/{id}/export", get(export_project))
        .route("/api/assets", get(list_assets).post(create_asset))
        .route(
            "/api/assets/{id}",
            get(get_asset).patch(update_asset).delete(delete_asset),
        )
        .route("/api/assets/{id}/operations", post(apply))
        .route("/api/assets/{id}/revisions", get(list_revisions))
        .route(
            "/api/assets/{id}/revisions/{revision_id}",
            get(get_revision),
        )
        .route("/api/assets/{id}/restore", post(restore))
        .route("/api/assets/{id}/variant", post(variant))
        .route("/api/assets/{id}/png", get(media::png_route))
        .route("/api/assets/{id}/thumbnail", get(media::thumbnail_route))
        .route("/api/assets/{id}/export", get(media::export_route))
        .route("/api/import", post(media::import_route))
        .route("/api/runs", get(list_runs))
        .route("/api/events", get(events_route))
        .route("/mcp", post(mcp_route).get(mcp_route).delete(mcp_route))
        .layer(DefaultBodyLimit::max(BODY_LIMIT));
    let app = match options.web_dir.filter(|dir| dir.is_dir()) {
        Some(dir) => api.fallback_service(tower_http::services::ServeDir::new(dir).append_index_html_on_directories(true).fallback(axum::routing::any(not_found))),
        None => api.route("/", get(|| async { bytes_response("text/html", b"<p>Pixelator is running. Run <code>npm run build</code> first to open the editor.</p>".to_vec()) })).fallback(not_found),
    };
    let inner = app
        .layer(middleware::from_fn_with_state(state.clone(), local_only))
        .with_state(state.clone());
    // Outside the routes, so that it also sees the Allow header axum adds to answers for a known path.
    let app = Router::new()
        .fallback_service(inner)
        .layer(middleware::from_fn(body_errors));
    Ok((app, state))
}

/// Fastify's reply for a route that does not exist.
async fn not_found(method: Method, uri: axum::http::Uri) -> Response {
    json_response(
        StatusCode::NOT_FOUND,
        &json!({ "message": format!("Route {method}:{} not found", uri.path()), "error": "Not Found", "statusCode": 404 }),
    )
}

/// Fastify's answers where axum has its own: oversized bodies get the service's error, a known path with another
/// method is a missing route.
async fn body_errors(request: Request, next: Next) -> Response {
    let method = request.method().clone();
    let path = request.uri().path().to_string();
    let response = next.run(request).await;
    if response.status() == StatusCode::METHOD_NOT_ALLOWED
        && response.headers().get(header::CONTENT_TYPE).is_none()
    {
        return json_response(
            StatusCode::NOT_FOUND,
            &json!({ "message": format!("Route {method}:{path} not found"), "error": "Not Found", "statusCode": 404 }),
        );
    }
    if response.status() == StatusCode::NOT_FOUND && response.headers().contains_key(header::ALLOW)
    {
        let mut response = response;
        response.headers_mut().remove(header::ALLOW);
        return response;
    }
    if response.status() == StatusCode::PAYLOAD_TOO_LARGE
        && response
            .headers()
            .get(header::CONTENT_TYPE)
            .is_none_or(|value| !value.as_bytes().starts_with(b"application/json"))
    {
        return ApiError(AppError::with_status(
            "INVALID_REQUEST",
            "The request exceeds the size limit of this endpoint (project import: 128 MB; other requests: 16 MB).",
            413,
        ))
        .into_response();
    }
    response
}

async fn health(State(state): State<Shared>) -> ApiResult {
    ok_json(
        json!({ "ok": true, "name": "Pixelator", "version": "0.1.0", "mode": "external-agent", "dataDir": state.data_dir.to_string_lossy() }),
    )
}

async fn mcp_status(State(state): State<Shared>) -> ApiResult {
    state.expire_sessions();
    Ok(no_store(ok_json(state.status())?))
}

async fn mcp_action(State(state): State<Shared>, UrlPath(action): UrlPath<String>) -> ApiResult {
    let parsed = parse_with(
        &schema::object(vec![("action", schema::enumeration(&["start", "stop"]))]).strip_unknown(),
        json!({ "action": action }),
    )?;
    let running = parsed["action"] == "start";
    let mut mcp = state
        .mcp
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    if running != mcp.running {
        mcp.running = running;
        mcp.started_at = running.then(now);
        if !running {
            for session in mcp.sessions.values_mut() {
                session.closing = true;
            }
            let idle = mcp
                .sessions
                .iter()
                .filter(|(_, session)| session.active_requests == 0)
                .map(|(id, _)| id.clone())
                .collect::<Vec<_>>();
            for id in idle {
                state.close_session(&mut mcp, &id);
            }
        }
        state.broadcast_status(&mut mcp);
    }
    let status = state.status_json(&mcp);
    drop(mcp);
    Ok(no_store(ok_json(status)?))
}

async fn presets() -> ApiResult {
    let presets = style_presets()
        .into_iter()
        .map(|(style, preset)| (style.as_str().to_string(), json!(preset)))
        .collect::<Map<_, _>>();
    ok_json(presets)
}

async fn list_projects(State(state): State<Shared>) -> ApiResult {
    ok_json(with_store(&state, |store, _| store.list_projects()).await?)
}

async fn project_overview(State(state): State<Shared>) -> ApiResult {
    Ok(no_store(ok_json(
        with_store(&state, |store, _| store.project_overview()).await?,
    )?))
}

async fn create_project(State(state): State<Shared>, headers: HeaderMap, body: Bytes) -> ApiResult {
    let input = body_input(&headers, &body)?;
    ok_json(with_store(&state, move |store, _| store.create_project(input)).await?)
}

async fn update_project(
    State(state): State<Shared>,
    UrlPath(id): UrlPath<String>,
    headers: HeaderMap,
    body: Bytes,
) -> ApiResult {
    let input = body_input(&headers, &body)?;
    ok_json(with_store(&state, move |store, _| store.update_project(&id, input)).await?)
}

async fn delete_project(State(state): State<Shared>, UrlPath(id): UrlPath<String>) -> ApiResult {
    ok_json(with_store(&state, move |store, _| store.delete_project(&id)).await?)
}

async fn list_assets(State(state): State<Shared>, RawQuery(query): RawQuery) -> ApiResult {
    let query = query_object(query);
    if query
        .get("projectId")
        .is_none_or(|value| value.as_str() == Some(""))
    {
        return Err(AppError::new("PROJECT_REQUIRED", "projectId is required.").into());
    }
    let input = parse_with(&crate::contracts::asset_search(), query)?;
    ok_json(
        with_store(&state, move |store, _| {
            store.list_assets(
                mcp::str_of(&input, "projectId"),
                mcp::opt_str(&input, "q"),
                mcp::opt_str(&input, "type"),
            )
        })
        .await?,
    )
}

async fn create_asset(State(state): State<Shared>, headers: HeaderMap, body: Bytes) -> ApiResult {
    let input = body_input(&headers, &body)?;
    ok_json(with_store(&state, move |store, _| store.create_asset(input)).await?)
}

async fn get_asset(State(state): State<Shared>, UrlPath(id): UrlPath<String>) -> ApiResult {
    ok_json(with_store(&state, move |store, _| store.get_asset(&id)).await?)
}

async fn update_asset(
    State(state): State<Shared>,
    UrlPath(id): UrlPath<String>,
    headers: HeaderMap,
    body: Bytes,
) -> ApiResult {
    let input = body_input(&headers, &body)?;
    ok_json(with_store(&state, move |store, _| store.update_asset(&id, input)).await?)
}

async fn delete_asset(
    State(state): State<Shared>,
    UrlPath(id): UrlPath<String>,
    RawQuery(query): RawQuery,
) -> ApiResult {
    let query = parse_with(
        &schema::object(vec![("expectedName", crate::contracts::name().optional())]),
        query_object(query),
    )?;
    ok_json(
        with_store(&state, move |store, _| {
            store.delete_asset(&id, mcp::opt_str(&query, "expectedName"))
        })
        .await?,
    )
}

async fn apply(
    State(state): State<Shared>,
    UrlPath(id): UrlPath<String>,
    headers: HeaderMap,
    body: Bytes,
) -> ApiResult {
    let input = body_input(&headers, &body)?;
    let result = with_store(&state, move |store, _| store.apply(&id, input)).await?;
    let mut out =
        json!({ "asset": result.asset, "revision": result.revision, "diff": result.diff });
    if !result.warnings.is_empty() {
        out["warnings"] = json!(result.warnings);
    }
    ok_json(out)
}

async fn list_revisions(
    State(state): State<Shared>,
    UrlPath(id): UrlPath<String>,
    RawQuery(query): RawQuery,
) -> ApiResult {
    let query = parse_with(
        &schema::object(vec![(
            "summary",
            schema::enumeration(&["true", "false"]).optional(),
        )]),
        query_object(query),
    )?;
    let summary = query.get("summary").and_then(Value::as_str) == Some("true");
    if summary {
        ok_json(with_store(&state, move |store, _| store.list_revision_summaries(&id)).await?)
    } else {
        ok_json(with_store(&state, move |store, _| store.list_revisions(&id)).await?)
    }
}

async fn get_revision(
    State(state): State<Shared>,
    UrlPath((id, revision_id)): UrlPath<(String, String)>,
) -> ApiResult {
    ok_json(
        with_store(&state, move |store, _| {
            store.get_revision(&id, Some(&revision_id))
        })
        .await?,
    )
}

async fn restore(
    State(state): State<Shared>,
    UrlPath(id): UrlPath<String>,
    headers: HeaderMap,
    body: Bytes,
) -> ApiResult {
    let input = body_input(&headers, &body)?;
    ok_json(with_store(&state, move |store, _| store.restore(&id, input)).await?)
}

async fn variant(
    State(state): State<Shared>,
    UrlPath(id): UrlPath<String>,
    headers: HeaderMap,
    body: Bytes,
) -> ApiResult {
    let input = body_input(&headers, &body)?;
    let body = parse_with(
        &schema::object(vec![("name", schema::string().trim().min(1).max(160))]),
        input,
    )?;
    ok_json(
        with_store(&state, move |store, _| {
            store.create_variant(&id, mcp::str_of(&body, "name"))
        })
        .await?,
    )
}

async fn export_project(State(state): State<Shared>, UrlPath(id): UrlPath<String>) -> ApiResult {
    let project = with_store(&state, move |store, _| store.export_project(&id)).await?;
    let mut response = bytes_response(
        "application/json; charset=utf-8",
        pixelator_render::js::to_json_string(&project).into_bytes(),
    );
    response.headers_mut().insert(
        header::CONTENT_DISPOSITION,
        HeaderValue::from_static("attachment; filename=\"project.pixelator.json\""),
    );
    Ok(response)
}

/// The project file stays text until the import reads it.
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct ImportBody<'a> {
    #[serde(borrow)]
    project: &'a serde_json::value::RawValue,
}

async fn import_project(State(state): State<Shared>, headers: HeaderMap, body: Bytes) -> ApiResult {
    let json = headers
        .get(header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .is_some_and(|value| value.starts_with("application/json"));
    if !json {
        return Err(unreadable(415).into());
    }
    let import = tokio::task::spawn_blocking(move || {
        let body: ImportBody = serde_json::from_slice(&body).map_err(|error| {
            if error.is_data() {
                AppError::new("INVALID_INPUT", error.to_string())
            } else {
                unreadable(400)
            }
        })?;
        ProjectImport::parse(body.project.get())
    })
    .await
    .map_err(internal)??;
    ok_json(with_store(&state, move |store, _| store.import_project(import)).await?)
}

async fn list_runs(State(state): State<Shared>) -> ApiResult {
    ok_json(with_store(&state, |store, _| store.list_runs()).await?)
}

/// Server-sent events: the first chunks, then every broadcast message and a heartbeat comment, until shutdown.
fn event_stream(
    first: Vec<String>,
    events: broadcast::Receiver<String>,
    shutdown: watch::Receiver<bool>,
    comment: &'static str,
    every: Duration,
) -> impl Stream<Item = Result<Bytes, Infallible>> {
    let heartbeat = tokio::time::interval_at(tokio::time::Instant::now() + every, every);
    let rest = stream::unfold(
        (events, shutdown, heartbeat),
        move |(mut events, mut shutdown, mut heartbeat)| async move {
            loop {
                tokio::select! {
                    message = events.recv() => match message {
                        Ok(message) => return Some((message, (events, shutdown, heartbeat))),
                        Err(broadcast::error::RecvError::Lagged(_)) => continue,
                        Err(broadcast::error::RecvError::Closed) => return None,
                    },
                    _ = heartbeat.tick() => return Some((comment.to_string(), (events, shutdown, heartbeat))),
                    changed = shutdown.changed() => {
                        if changed.is_err() || *shutdown.borrow() {
                            return None;
                        }
                    }
                }
            }
        },
    );
    stream::iter(first)
        .chain(rest)
        .map(|chunk| Ok(Bytes::from(chunk)))
}

async fn events_route(State(state): State<Shared>) -> Response {
    let status = json!({ "type": "mcp", "status": state.status() });
    let first = vec![
        ": pixelator connected\n\n".to_string(),
        format!(
            "data: {}\n\n",
            pixelator_render::js::to_json_string(&status)
        ),
    ];
    let body = Body::from_stream(event_stream(
        first,
        state.events.subscribe(),
        state.shutdown.subscribe(),
        ": heartbeat\n\n",
        Duration::from_secs(25),
    ));
    let mut response = Response::new(body);
    let headers = response.headers_mut();
    headers.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("text/event-stream"),
    );
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-cache"));
    headers.insert(header::CONNECTION, HeaderValue::from_static("keep-alive"));
    response
}

fn rpc_error(status: StatusCode, code: i64, message: &str, id: Value) -> Response {
    let mut response = (
        status,
        pixelator_render::js::to_json_string(
            &json!({ "jsonrpc": "2.0", "error": { "code": code, "message": message }, "id": id }),
        ),
    )
        .into_response();
    response.headers_mut().insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("application/json"),
    );
    response
}

fn is_request(message: &Value) -> bool {
    message.get("method").is_some() && message.get("id").is_some()
}

/// zod's optional(): a missing key passes, a present value must match.
fn optional(object: &Map<String, Value>, key: &str, check: impl Fn(&Value) -> bool) -> bool {
    object.get(key).is_none_or(check)
}

/// An object whose listed keys, where present, hold objects.
fn objects_at(value: &Value, keys: &[&str]) -> bool {
    value.as_object().is_some_and(|object| {
        keys.iter()
            .all(|key| optional(object, key, Value::is_object))
    })
}

fn record_of_objects(value: &Value) -> bool {
    value
        .as_object()
        .is_some_and(|object| object.values().all(Value::is_object))
}

/// The SDK's ClientCapabilitiesSchema.
fn client_capabilities(value: &Value) -> bool {
    let Some(object) = value.as_object() else {
        return false;
    };
    let elicitation = |value: &Value| {
        objects_at(value, &["url"])
            && value.get("form").is_none_or(|form| {
                form.as_object()
                    .is_some_and(|form| optional(form, "applyDefaults", Value::is_boolean))
            })
    };
    let roots = |value: &Value| {
        value
            .as_object()
            .is_some_and(|roots| optional(roots, "listChanged", Value::is_boolean))
    };
    let tasks = |value: &Value| {
        objects_at(value, &["list", "cancel"])
            && value.get("requests").is_none_or(|requests| {
                requests.as_object().is_some_and(|requests| {
                    optional(requests, "sampling", |sampling| {
                        objects_at(sampling, &["createMessage"])
                    }) && optional(requests, "elicitation", |elicitation| {
                        objects_at(elicitation, &["create"])
                    })
                })
            })
    };
    optional(object, "experimental", record_of_objects)
        && optional(object, "sampling", |sampling| {
            objects_at(sampling, &["context", "tools"])
        })
        && optional(object, "elicitation", elicitation)
        && optional(object, "roots", roots)
        && optional(object, "tasks", tasks)
        && optional(object, "extensions", record_of_objects)
}

/// The SDK's ImplementationSchema, the shape of clientInfo.
fn implementation(value: &Value) -> bool {
    let Some(object) = value.as_object() else {
        return false;
    };
    let icon = |icon: &Value| {
        icon.as_object().is_some_and(|icon| {
            icon.get("src").is_some_and(Value::is_string)
                && optional(icon, "mimeType", Value::is_string)
                && optional(icon, "sizes", |sizes| {
                    sizes
                        .as_array()
                        .is_some_and(|sizes| sizes.iter().all(Value::is_string))
                })
                && optional(icon, "theme", |theme| theme == "light" || theme == "dark")
        })
    };
    object.get("name").is_some_and(Value::is_string)
        && object.get("version").is_some_and(Value::is_string)
        && optional(object, "title", Value::is_string)
        && optional(object, "websiteUrl", Value::is_string)
        && optional(object, "description", Value::is_string)
        && optional(object, "icons", |icons| {
            icons.as_array().is_some_and(|icons| icons.iter().all(icon))
        })
}

/// The SDK's InitializeRequestSchema: only an initialize request of this shape opens a session.
fn is_initialize_request(message: &Value) -> bool {
    let Some(params) = message.get("params").and_then(Value::as_object) else {
        return false;
    };
    let meta = |meta: &Value| {
        meta.as_object().is_some_and(|meta| {
            optional(meta, "progressToken", |token| {
                token.is_string() || token.as_f64().is_some_and(|number| number.fract() == 0.0)
            }) && optional(meta, "io.modelcontextprotocol/related-task", |task| {
                task.get("taskId").is_some_and(Value::is_string)
            })
        })
    };
    message.get("method").and_then(Value::as_str) == Some("initialize")
        && params.get("protocolVersion").is_some_and(Value::is_string)
        && params.get("capabilities").is_some_and(client_capabilities)
        && params.get("clientInfo").is_some_and(implementation)
        && optional(params, "_meta", meta)
}

/// A JSON-RPC 2.0 message as the SDK accepted it: a request or notification, or a response from the client.
fn valid_message(message: &Value) -> bool {
    let Some(object) = message.as_object() else {
        return false;
    };
    if object.get("jsonrpc").and_then(Value::as_str) != Some("2.0") {
        return false;
    }
    let id_ok = |id: Option<&Value>| {
        id.is_some_and(|id| {
            id.is_string() || id.as_f64().is_some_and(|number| number.fract() == 0.0)
        })
    };
    match object.get("method") {
        Some(Value::String(_)) => {
            (!object.contains_key("id") || id_ok(object.get("id")))
                && object.get("params").is_none_or(Value::is_object)
        }
        Some(_) => false,
        None => {
            id_ok(object.get("id"))
                && (object.contains_key("result") || object.contains_key("error"))
        }
    }
}

async fn mcp_route(
    State(state): State<Shared>,
    method: Method,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    match mcp_request(&state, method, &headers, &body).await {
        Ok(response) => response,
        Err(error) => ApiError(error).into_response(),
    }
}

async fn mcp_request(
    state: &Shared,
    method: Method,
    headers: &HeaderMap,
    raw: &Bytes,
) -> Result<Response, AppError> {
    let content_type = headers
        .get(header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .unwrap_or("");
    let json_body = content_type
        .split(';')
        .next()
        .unwrap_or("")
        .trim()
        .eq_ignore_ascii_case("application/json");
    let body = if method == Method::POST {
        read_body(headers, raw)?
    } else {
        None
    };
    let running = state
        .mcp
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .running;
    if !running && method != Method::DELETE {
        let id = body
            .as_ref()
            .and_then(|body| body.get("id"))
            .filter(|id| id.is_string() || id.is_number())
            .cloned()
            .unwrap_or(Value::Null);
        let mut response = (StatusCode::SERVICE_UNAVAILABLE, json!({ "jsonrpc": "2.0", "id": id, "error": { "code": -32000, "message": "The MCP server is stopped. Start it in Pixelator." } }).to_string()).into_response();
        response.headers_mut().insert(
            header::CONTENT_TYPE,
            HeaderValue::from_static("application/json; charset=utf-8"),
        );
        return Ok(response);
    }
    state.expire_sessions();
    let session_headers = headers.get_all("mcp-session-id").iter().collect::<Vec<_>>();
    if session_headers.len() > 1 {
        return Err(AppError::new("INVALID_SESSION", "Invalid MCP session."));
    }
    let session_id = session_headers
        .first()
        .and_then(|value| value.to_str().ok())
        .map(str::to_string);
    if let Some(id) = &session_id {
        let mcp = state
            .mcp
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if mcp.sessions.get(id).is_none_or(|session| session.closing) {
            let mut response = (StatusCode::NOT_FOUND, json!({ "jsonrpc": "2.0", "id": null, "error": { "code": -32001, "message": "MCP session ended. Please reconnect." } }).to_string()).into_response();
            response.headers_mut().insert(
                header::CONTENT_TYPE,
                HeaderValue::from_static("application/json; charset=utf-8"),
            );
            return Ok(response);
        }
    }
    if session_id.is_none() && method != Method::POST {
        let mut response = ApiError(AppError::with_status(
            "METHOD_NOT_ALLOWED",
            "Without an MCP session, use POST.",
            405,
        ))
        .into_response();
        response
            .headers_mut()
            .insert(header::ALLOW, HeaderValue::from_static("POST"));
        return Ok(response);
    }
    let top_method = body
        .as_ref()
        .and_then(|body| body.get("method"))
        .and_then(Value::as_str)
        .map(str::to_string);
    let post = method == Method::POST;
    {
        let mut mcp = state
            .mcp
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if let Some(id) = &session_id
            && let Some(session) = mcp.sessions.get_mut(id)
        {
            session.last_seen = state.now_ms();
            if post {
                session.active_requests += 1;
            }
        }
        if post {
            mcp.requests += 1;
            mcp.active_requests += 1;
            if top_method.as_deref() == Some("tools/call") {
                mcp.tool_calls += 1;
            }
            mcp.last_request_at = Some(now());
        }
        state.broadcast_status(&mut mcp);
    }
    Ok(match method {
        Method::POST => {
            let mut guard = RequestGuard {
                state: state.clone(),
                session_id: session_id.clone(),
            };
            mcp_post(
                state,
                &mut guard,
                session_id,
                headers,
                json_body,
                body,
                top_method.as_deref(),
            )
            .await
        }
        Method::GET => mcp_get(state, session_id.unwrap_or_default(), headers),
        Method::DELETE => mcp_delete(state, session_id.unwrap_or_default(), headers),
        _ => rpc_error(
            StatusCode::METHOD_NOT_ALLOWED,
            -32000,
            "Method not allowed.",
            Value::Null,
        ),
    })
}

/// Counts a running POST until it is answered or dropped, which hyper does when the client goes away.
struct RequestGuard {
    state: Shared,
    /// The session of the request; initialize sets the one it opens.
    session_id: Option<String>,
}

impl Drop for RequestGuard {
    fn drop(&mut self) {
        let mut mcp = self
            .state
            .mcp
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        mcp.active_requests -= 1;
        if let Some(id) = &self.session_id
            && let Some(session) = mcp.sessions.get_mut(id)
        {
            session.active_requests = session.active_requests.saturating_sub(1);
            if session.client.is_none() || (session.closing && session.active_requests == 0) {
                self.state.close_session(&mut mcp, id);
            }
        }
        self.state.broadcast_status(&mut mcp);
    }
}

fn protocol_error(headers: &HeaderMap) -> Option<Response> {
    let version = headers.get("mcp-protocol-version")?.to_str().unwrap_or("");
    if mcp::SUPPORTED_PROTOCOL_VERSIONS.contains(&version) {
        return None;
    }
    let message = format!(
        "Bad Request: Unsupported protocol version: {version} (supported versions: {})",
        mcp::SUPPORTED_PROTOCOL_VERSIONS.join(", ")
    );
    Some(rpc_error(
        StatusCode::BAD_REQUEST,
        -32000,
        &message,
        Value::Null,
    ))
}

async fn mcp_post(
    state: &Shared,
    guard: &mut RequestGuard,
    session_id: Option<String>,
    headers: &HeaderMap,
    json_body: bool,
    body: Option<Value>,
    top_method: Option<&str>,
) -> Response {
    let accept = headers
        .get(header::ACCEPT)
        .and_then(|value| value.to_str().ok())
        .unwrap_or("");
    if !accept.contains("application/json") || !accept.contains("text/event-stream") {
        return rpc_error(
            StatusCode::NOT_ACCEPTABLE,
            -32000,
            "Not Acceptable: Client must accept both application/json and text/event-stream",
            Value::Null,
        );
    }
    if !json_body {
        return rpc_error(
            StatusCode::UNSUPPORTED_MEDIA_TYPE,
            -32000,
            "Unsupported Media Type: Content-Type must be application/json",
            Value::Null,
        );
    }
    let Some(body) = body else {
        return rpc_error(
            StatusCode::BAD_REQUEST,
            -32700,
            "Parse error: Invalid JSON",
            Value::Null,
        );
    };
    let messages = match body {
        Value::Array(items) => {
            if items.len() > 100 {
                return rpc_error(
                    StatusCode::BAD_REQUEST,
                    -32600,
                    "Invalid Request: Batch must not exceed 100 messages",
                    Value::Null,
                );
            }
            items
        }
        single => vec![single],
    };
    if !messages.iter().all(valid_message) {
        return rpc_error(
            StatusCode::BAD_REQUEST,
            -32700,
            "Parse error: Invalid JSON-RPC message",
            Value::Null,
        );
    }
    let initializing = messages
        .iter()
        .any(|message| is_request(message) && is_initialize_request(message));
    // A new session starts with initialize; any other first request is answered without a session.
    let mut new_session = None;
    if initializing {
        if session_id.is_some() {
            return rpc_error(
                StatusCode::BAD_REQUEST,
                -32600,
                "Invalid Request: Server already initialized",
                Value::Null,
            );
        }
        if messages.len() > 1 {
            return rpc_error(
                StatusCode::BAD_REQUEST,
                -32600,
                "Invalid Request: Only one initialization request is allowed",
                Value::Null,
            );
        }
        if top_method == Some("initialize") {
            let id = uuid::Uuid::new_v4().to_string();
            let (closed, _) = watch::channel(false);
            let mut mcp = state
                .mcp
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            mcp.sessions.insert(
                id.clone(),
                Session {
                    agent: None,
                    last_seen: state.now_ms(),
                    active_requests: 1,
                    closing: false,
                    client: None,
                    standalone_stream: false,
                    closed,
                },
            );
            guard.session_id = Some(id.clone());
            new_session = Some(id);
        }
    } else {
        // An initialize the SDK's schema rejects reaches a session transport that never initialized.
        if session_id.is_none() && top_method == Some("initialize") {
            return rpc_error(
                StatusCode::BAD_REQUEST,
                -32000,
                "Bad Request: Server not initialized",
                Value::Null,
            );
        }
        if let Some(response) = protocol_error(headers) {
            return response;
        }
    }
    let current = session_id.clone().or(new_session.clone());
    if !messages.iter().any(is_request) {
        let response = Response::builder()
            .status(StatusCode::ACCEPTED)
            .body(Body::empty())
            .unwrap_or_default();
        return response;
    }
    let base_url = state.base_url();
    let export_dir = state.data_dir.join("exports");
    let handled = with_store(state, move |store, _| {
        let context = ToolContext {
            store,
            export_dir: &export_dir,
            base_url: Some(&base_url),
        };
        Ok(messages
            .iter()
            .filter_map(|message| {
                mcp::handle_message(&context, message).map(|response| (message.clone(), response))
            })
            .collect::<Vec<_>>())
    })
    .await;
    let handled = match handled {
        Ok(handled) => handled,
        Err(error) => {
            eprintln!("pixelator: {error}");
            return rpc_error(
                StatusCode::INTERNAL_SERVER_ERROR,
                -32603,
                "Internal server error",
                Value::Null,
            );
        }
    };
    if let Some(id) = &current {
        let mut mcp = state
            .mcp
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if let Some(session) = mcp.sessions.get_mut(id) {
            for (message, response) in &handled {
                if message.get("method").and_then(Value::as_str) == Some("initialize")
                    && response.get("result").is_some()
                {
                    let name = message
                        .pointer("/params/clientInfo/name")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_string();
                    session.agent = Agent::from_client(&name);
                    session.client = Some(name);
                }
            }
        }
    }
    let responses = handled
        .into_iter()
        .map(|(_, response)| response)
        .collect::<Vec<_>>();
    let payload = if responses.len() == 1 {
        responses.into_iter().next().unwrap_or(Value::Null)
    } else {
        Value::Array(responses)
    };
    let mut response = (
        StatusCode::OK,
        pixelator_render::js::to_json_string(&payload),
    )
        .into_response();
    response.headers_mut().insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("application/json"),
    );
    if let Some(id) = current.filter(|_| session_id.is_some() || new_session.is_some())
        && let Ok(value) = HeaderValue::from_str(&id)
    {
        response.headers_mut().insert("mcp-session-id", value);
    }
    response
}

/// The standalone stream a session may hold for server messages; Pixelator sends none but keeps it alive.
fn mcp_get(state: &Shared, session_id: String, headers: &HeaderMap) -> Response {
    let accept = headers
        .get(header::ACCEPT)
        .and_then(|value| value.to_str().ok())
        .unwrap_or("");
    if !accept.contains("text/event-stream") {
        return rpc_error(
            StatusCode::NOT_ACCEPTABLE,
            -32000,
            "Not Acceptable: Client must accept text/event-stream",
            Value::Null,
        );
    }
    if let Some(response) = protocol_error(headers) {
        return response;
    }
    let closed = {
        let mut mcp = state
            .mcp
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let Some(session) = mcp.sessions.get_mut(&session_id) else {
            return rpc_error(
                StatusCode::NOT_FOUND,
                -32001,
                "Session not found",
                Value::Null,
            );
        };
        if session.standalone_stream {
            return rpc_error(
                StatusCode::CONFLICT,
                -32000,
                "Conflict: Only one SSE stream is allowed per session",
                Value::Null,
            );
        }
        session.standalone_stream = true;
        session.last_seen = state.now_ms();
        let receiver = session.closed.subscribe();
        state.broadcast_status(&mut mcp);
        receiver
    };
    let guard = StreamGuard {
        state: state.clone(),
        session_id: session_id.clone(),
    };
    let keepalive = stream::unfold(
        (closed, state.shutdown.subscribe(), guard),
        |(mut closed, mut shutdown, guard)| async move {
            let tick = tokio::time::sleep(Duration::from_secs(15));
            tokio::select! {
                _ = tick => Some((Ok::<_, Infallible>(Bytes::from_static(b": keepalive\n\n")), (closed, shutdown, guard))),
                _ = closed.changed() => None,
                _ = shutdown.changed() => None,
            }
        },
    );
    let mut response = Response::new(Body::from_stream(keepalive));
    let headers = response.headers_mut();
    headers.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("text/event-stream"),
    );
    headers.insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static("no-cache, no-transform"),
    );
    headers.insert(header::CONNECTION, HeaderValue::from_static("keep-alive"));
    headers.insert("x-accel-buffering", HeaderValue::from_static("no"));
    if let Ok(value) = HeaderValue::from_str(&session_id) {
        headers.insert("mcp-session-id", value);
    }
    response
}

/// Counts an open standalone stream until the client goes away.
struct StreamGuard {
    state: Shared,
    session_id: String,
}

impl Drop for StreamGuard {
    fn drop(&mut self) {
        let mut mcp = self
            .state
            .mcp
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if let Some(session) = mcp.sessions.get_mut(&self.session_id) {
            session.standalone_stream = false;
            session.last_seen = self.state.now_ms();
        }
        self.state.broadcast_status(&mut mcp);
    }
}

fn mcp_delete(state: &Shared, session_id: String, headers: &HeaderMap) -> Response {
    if let Some(response) = protocol_error(headers) {
        return response;
    }
    let mut mcp = state
        .mcp
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    state.close_session(&mut mcp, &session_id);
    Response::builder()
        .status(StatusCode::OK)
        .body(Body::empty())
        .unwrap_or_default()
}

/// Expires idle sessions every ten seconds while the service runs.
pub fn spawn_session_cleanup(state: Shared) {
    tokio::spawn(async move {
        let mut shutdown = state.shutdown.subscribe();
        let mut ticker = tokio::time::interval(Duration::from_secs(10));
        loop {
            tokio::select! {
                _ = ticker.tick() => state.expire_sessions(),
                _ = shutdown.changed() => break,
            }
        }
    });
}

/// Ends event streams and MCP sessions so the server can stop.
pub fn begin_shutdown(state: &Shared) {
    let _ = state.shutdown.send(true);
    let mut mcp = state
        .mcp
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let ids = mcp.sessions.keys().cloned().collect::<Vec<_>>();
    for id in ids {
        state.close_session(&mut mcp, &id);
    }
}

/// Where this executable finds the editor and keeps its projects.
pub struct Folders {
    pub web: PathBuf,
    pub data: PathBuf,
}

/// A release has the editor in `web` beside the executable and its projects in the user's own folder, so an update
/// replaces the one without touching the other. In the repository both lie in its folder.
pub fn folders() -> Folders {
    if std::env::var_os("PIXELATOR_ROOT").is_none()
        && let Some(web) = web_beside_executable()
    {
        return Folders {
            web,
            data: user_data_dir(),
        };
    }
    match repository_dir() {
        Some(root) => Folders {
            web: root.join("dist").join("web"),
            data: root.join("data"),
        },
        None => Folders {
            web: PathBuf::from("web"),
            data: user_data_dir(),
        },
    }
}

fn executable() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    // macOS reports the link a program was started through; Windows would only gain a \\?\ prefix.
    Some(if cfg!(unix) {
        exe.canonicalize().unwrap_or(exe)
    } else {
        exe
    })
}

fn web_beside_executable() -> Option<PathBuf> {
    let web = executable()?.parent()?.join("web");
    web.join("index.html").is_file().then_some(web)
}

/// The repository folder: PIXELATOR_ROOT, else the folder above the executable's target directory, else the folder
/// this crate was built in.
fn repository_dir() -> Option<PathBuf> {
    if let Ok(root) = std::env::var("PIXELATOR_ROOT") {
        return Some(PathBuf::from(root));
    }
    let looks_like_root =
        |dir: &Path| dir.join("skills").is_dir() && dir.join("package.json").is_file();
    if let Some(root) = executable().and_then(|exe| {
        exe.ancestors()
            .skip(1)
            .find(|dir| looks_like_root(dir))
            .map(Path::to_path_buf)
    }) {
        return Some(root);
    }
    let built = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    looks_like_root(&built).then(|| built.canonicalize().unwrap_or(built))
}

/// The folder for application data the platform gives every user.
fn user_data_dir() -> PathBuf {
    let folder = |name: &str| {
        std::env::var_os(name)
            .filter(|value| !value.is_empty())
            .map(PathBuf::from)
    };
    let base = if cfg!(windows) {
        folder("LOCALAPPDATA")
    } else if cfg!(target_os = "macos") {
        folder("HOME").map(|home| home.join("Library").join("Application Support"))
    } else {
        folder("XDG_DATA_HOME")
            .or_else(|| folder("HOME").map(|home| home.join(".local").join("share")))
    };
    base.map_or_else(|| PathBuf::from("data"), |base| base.join("Pixelator"))
}
