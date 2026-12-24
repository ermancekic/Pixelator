//! The local HTTP service: the editor's REST API, its event stream, the built editor itself and the MCP endpoint for
//! agents. Only local hosts and the editor's own origins are served.
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use axum::Router;
use axum::extract::DefaultBodyLimit;
use axum::middleware;
use axum::response::Html;
use axum::routing::{any, get, patch, post};
use pixelator_engine::AppError;
use tokio::sync::{broadcast, watch};
use tower_http::services::ServeDir;

use crate::errors::internal;
use crate::lock;
use crate::store::Store;

mod answers;
mod guards;
mod images;
mod routes;
mod sessions;
mod transport;

use sessions::McpServer;

pub const DEFAULT_PORT: u16 = 4317;
const BODY_LIMIT: usize = 16 * 1024 * 1024;

pub struct Options {
    pub data_dir: PathBuf,
    pub database_path: Option<PathBuf>,
    pub port: u16,
    /// The built editor; None serves a hint instead.
    pub web_dir: Option<PathBuf>,
}

pub struct AppState {
    store: Mutex<Store>,
    data_dir: PathBuf,
    port: u16,
    mcp: McpServer,
    /// Server-sent events for every open editor.
    events: broadcast::Sender<String>,
    shutdown: watch::Sender<bool>,
}

type Shared = Arc<AppState>;

impl AppState {
    /// The store, locked for every other request as long as the guard lives.
    pub fn store(&self) -> MutexGuard<'_, Store> {
        lock(&self.store)
    }

    /// Freezes the time of MCP sessions at ms milliseconds since the epoch, or lets it run again with None. Tests check
    /// the idle expiry with it.
    #[doc(hidden)]
    pub fn set_clock(&self, ms: Option<i64>) {
        self.mcp.set_clock(ms);
    }
}

/// Runs work that takes a while off the async threads.
async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, AppError> + Send + 'static,
) -> Result<T, AppError> {
    tokio::task::spawn_blocking(work).await.map_err(internal)?
}

pub fn create_app(options: Options) -> Result<(Router, Shared), AppError> {
    let database = options
        .database_path
        .unwrap_or_else(|| options.data_dir.join("pixelator.sqlite"));
    let mut store = Store::open_when_free(&database.to_string_lossy())?;
    let (events, _) = broadcast::channel(256);
    let sender = events.clone();
    store.on_change(Box::new(move |event| {
        let _ = sender.send(format!("data: {event}\n\n"));
    }));
    let state = Arc::new(AppState {
        store: Mutex::new(store),
        data_dir: options.data_dir,
        port: options.port,
        mcp: McpServer::new(options.port, events.clone()),
        events,
        shutdown: watch::channel(false).0,
    });
    let api = Router::new()
        .route("/api/health", get(routes::health))
        .route("/api/events", get(routes::events))
        .route("/api/mcp/status", get(routes::mcp_status))
        .route("/api/mcp/{action}", post(routes::mcp_action))
        .route("/api/presets", get(routes::presets))
        .route(
            "/api/projects",
            get(routes::list_projects).post(routes::create_project),
        )
        .route("/api/projects/overview", get(routes::project_overview))
        .route(
            "/api/projects/import",
            // Every exported project must import again, however long its history.
            post(routes::import_project).layer(DefaultBodyLimit::disable()),
        )
        .route(
            "/api/projects/{id}",
            patch(routes::update_project).delete(routes::delete_project),
        )
        .route(
            "/api/projects/{id}/contact-sheet",
            get(images::contact_sheet),
        )
        .route("/api/projects/{id}/export", get(routes::export_project))
        .route(
            "/api/assets",
            get(routes::list_assets).post(routes::create_asset),
        )
        .route(
            "/api/assets/{id}",
            get(routes::get_asset)
                .patch(routes::update_asset)
                .delete(routes::delete_asset),
        )
        .route("/api/assets/{id}/operations", post(routes::apply))
        .route("/api/assets/{id}/revisions", get(routes::list_revisions))
        .route(
            "/api/assets/{id}/revisions/{revision_id}",
            get(routes::get_revision),
        )
        .route("/api/assets/{id}/restore", post(routes::restore))
        .route("/api/assets/{id}/variant", post(routes::create_variant))
        .route("/api/assets/{id}/png", get(images::png))
        .route("/api/assets/{id}/thumbnail", get(images::thumbnail))
        .route("/api/assets/{id}/export", get(images::export))
        .route("/api/import", post(images::import))
        .route("/api/runs", get(routes::list_runs))
        .route(
            "/mcp",
            post(transport::post)
                .get(transport::get)
                .delete(transport::delete),
        )
        .layer(DefaultBodyLimit::max(BODY_LIMIT));
    let app = match options.web_dir.filter(|dir| dir.is_dir()) {
        Some(dir) => api.fallback_service(
            ServeDir::new(dir)
                .call_fallback_on_method_not_allowed(true)
                .fallback(any(answers::not_found)),
        ),
        None => {
            let hint = "<p>Pixelator is running. Run <code>npm run build</code> first to open the editor.</p>";
            api.route("/", get(Html(hint))).fallback(answers::not_found)
        }
    };
    let app = app
        .method_not_allowed_fallback(answers::method_not_allowed)
        .layer(middleware::from_fn_with_state(
            state.clone(),
            guards::local_only,
        ))
        .with_state(state.clone());
    Ok((app, state))
}

/// Expires idle sessions every ten seconds while the service runs.
pub fn spawn_session_cleanup(state: Shared) {
    tokio::spawn(async move {
        let mut shutdown = state.shutdown.subscribe();
        let mut ticker = tokio::time::interval(Duration::from_secs(10));
        loop {
            tokio::select! {
                _ = ticker.tick() => state.mcp.expire_idle(),
                _ = shutdown.changed() => break,
            }
        }
    });
}

/// Ends event streams and MCP sessions so the server can stop.
pub fn begin_shutdown(state: &Shared) {
    let _ = state.shutdown.send(true);
    state.mcp.close_all();
}
