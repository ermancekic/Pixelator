//! The editor's REST API: projects, assets, revisions, runs, the MCP switch and the event stream.
use std::convert::Infallible;
use std::time::Duration;

use axum::body::Body as Stream;
use axum::extract::{Path, State};
use axum::http::header;
use axum::response::IntoResponse;
use futures_util::StreamExt;
use futures_util::stream;
use pixelator_engine::AppError;
use pixelator_engine::presets::style_presets;
use pixelator_engine::rules::MAX_ID;
use pixelator_engine::types::*;
use serde::de::IntoDeserializer;
use serde::{Deserialize, Deserializer};
use serde_json::value::RawValue;
use serde_json::{Map, Value, json};
use tokio::sync::broadcast::error::RecvError;

use super::answers::{ApiError, Body, Json, JsonText, Query};
use super::sessions::McpServer;
use super::{Shared, blocking};
use crate::contracts::{
    ApplyRequest, AssetUpdate, CreateAssetInput, ProjectInput, ProjectUpdate, RestoreRequest,
    asset_type, input, name, search,
};
use crate::schema::{choice, literal, object, text, union};
use crate::store::{ProjectImport, Store};

type Answer<T> = Result<Json<T>, ApiError>;

const NO_STORE: [(header::HeaderName, &str); 1] = [(header::CACHE_CONTROL, "no-store")];

/// Answers what the store returns.
async fn from_store<T: Send + 'static>(
    state: Shared,
    work: impl FnOnce(&Store) -> Result<T, AppError> + Send + 'static,
) -> Answer<T> {
    Ok(Json(blocking(move || work(&state.store())).await?))
}

pub async fn health(State(state): State<Shared>) -> Json<Value> {
    Json(
        json!({ "ok": true, "name": "Pixelator", "version": env!("CARGO_PKG_VERSION"), "mode": "external-agent", "dataDir": state.data_dir.to_string_lossy() }),
    )
}

pub async fn mcp_status(State(state): State<Shared>) -> impl IntoResponse {
    state.mcp.expire_idle();
    (NO_STORE, Json(state.mcp.status()))
}

pub async fn mcp_action(
    State(state): State<Shared>,
    Path(action): Path<String>,
) -> Result<impl IntoResponse, ApiError> {
    let running = match action.as_str() {
        "start" => true,
        "stop" => false,
        _ => {
            return Err(AppError::new(
                "INVALID_INPUT",
                format!("action: expected one of \"start\", \"stop\", received {action:?}"),
            )
            .into());
        }
    };
    Ok((NO_STORE, Json(state.mcp.set_running(running))))
}

pub async fn presets() -> Json<Value> {
    let presets = style_presets()
        .into_iter()
        .map(|(style, preset)| (style.as_str().to_string(), json!(preset)))
        .collect::<Map<_, _>>();
    Json(Value::Object(presets))
}

pub async fn list_projects(State(state): State<Shared>) -> Answer<Vec<Project>> {
    from_store(state, |store| store.list_projects()).await
}

pub async fn project_overview(State(state): State<Shared>) -> Result<impl IntoResponse, ApiError> {
    let overview = from_store(state, |store| store.project_overview()).await?;
    Ok((NO_STORE, overview))
}

pub async fn create_project(
    State(state): State<Shared>,
    Body(input): Body<ProjectInput>,
) -> Answer<Project> {
    from_store(state, move |store| store.create_project(input)).await
}

pub async fn update_project(
    State(state): State<Shared>,
    Path(id): Path<String>,
    Body(changes): Body<ProjectUpdate>,
) -> Answer<Project> {
    from_store(state, move |store| store.update_project(&id, changes)).await
}

pub async fn delete_project(State(state): State<Shared>, Path(id): Path<String>) -> Answer<Value> {
    from_store(state, move |store| store.delete_project(&id)).await
}

pub async fn export_project(
    State(state): State<Shared>,
    Path(id): Path<String>,
) -> Result<impl IntoResponse, ApiError> {
    let project = from_store(state, move |store| store.export_project(&id)).await?;
    let name = "attachment; filename=\"project.pixelator.json\"";
    Ok(([(header::CONTENT_DISPOSITION, name)], project))
}

/// The project file stays text until the import reads it.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ImportBody<'a> {
    #[serde(borrow)]
    project: &'a RawValue,
}

pub async fn import_project(
    State(state): State<Shared>,
    JsonText(text): JsonText,
) -> Answer<Project> {
    let import = blocking(move || {
        let body: ImportBody = serde_json::from_slice(&text).map_err(|error| {
            if error.is_data() {
                AppError::new("INVALID_INPUT", error.to_string())
            } else {
                super::answers::unreadable(400)
            }
        })?;
        ProjectImport::parse(body.project.get())
    })
    .await?;
    from_store(state, move |store| store.import_project(import)).await
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AssetSearch {
    #[serde(default)]
    project_id: String,
    q: Option<String>,
    #[serde(rename = "type", default, deserialize_with = "any_type")]
    kind: Option<AssetType>,
}
input!(
    AssetSearch,
    object(vec![
        ("projectId", text(..=MAX_ID).optional()),
        ("q", search().optional()),
        ("type", union(vec![asset_type(), literal("")]).optional()),
    ])
);

/// The editor's type filter sends an empty text for every type.
fn any_type<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<AssetType>, D::Error> {
    let kind = String::deserialize(deserializer)?;
    if kind.is_empty() {
        return Ok(None);
    }
    AssetType::deserialize(kind.into_deserializer()).map(Some)
}

pub async fn list_assets(
    State(state): State<Shared>,
    Query(query): Query<AssetSearch>,
) -> Answer<Vec<Asset>> {
    if query.project_id.is_empty() {
        return Err(AppError::new("PROJECT_REQUIRED", "projectId is required.").into());
    }
    from_store(state, move |store| {
        store.list_assets(&query.project_id, query.q.as_deref(), query.kind)
    })
    .await
}

pub async fn create_asset(
    State(state): State<Shared>,
    Body(input): Body<CreateAssetInput>,
) -> Answer<AssetDetail> {
    from_store(state, move |store| store.create_asset(input)).await
}

pub async fn get_asset(State(state): State<Shared>, Path(id): Path<String>) -> Answer<AssetDetail> {
    from_store(state, move |store| store.get_asset(&id)).await
}

pub async fn update_asset(
    State(state): State<Shared>,
    Path(id): Path<String>,
    Body(changes): Body<AssetUpdate>,
) -> Answer<Asset> {
    from_store(state, move |store| store.update_asset(&id, changes)).await
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Deletion {
    /// The name the user confirmed; a renamed asset stays.
    expected_name: Option<String>,
}
input!(Deletion, object(vec![("expectedName", name().optional())]));

pub async fn delete_asset(
    State(state): State<Shared>,
    Path(id): Path<String>,
    Query(query): Query<Deletion>,
) -> Answer<Value> {
    from_store(state, move |store| {
        store.delete_asset(&id, query.expected_name.as_deref())
    })
    .await
}

pub async fn apply(
    State(state): State<Shared>,
    Path(id): Path<String>,
    Body(request): Body<ApplyRequest>,
) -> Answer<Value> {
    let result = blocking(move || state.store().apply(&id, request)).await?;
    let mut out =
        json!({ "asset": result.asset, "revision": result.revision, "diff": result.diff });
    if !result.warnings.is_empty() {
        out["warnings"] = json!(result.warnings);
    }
    Ok(Json(out))
}

#[derive(Deserialize)]
pub struct History {
    summary: Option<String>,
}
input!(
    History,
    object(vec![("summary", choice(["true", "false"]).optional())])
);

pub async fn list_revisions(
    State(state): State<Shared>,
    Path(id): Path<String>,
    Query(query): Query<History>,
) -> Result<axum::response::Response, ApiError> {
    Ok(if query.summary.as_deref() == Some("true") {
        from_store(state, move |store| store.list_revision_summaries(&id))
            .await?
            .into_response()
    } else {
        from_store(state, move |store| store.list_revisions(&id))
            .await?
            .into_response()
    })
}

pub async fn get_revision(
    State(state): State<Shared>,
    Path((id, revision_id)): Path<(String, String)>,
) -> Answer<Revision> {
    from_store(state, move |store| {
        store.get_revision(&id, Some(&revision_id))
    })
    .await
}

pub async fn restore(
    State(state): State<Shared>,
    Path(id): Path<String>,
    Body(request): Body<RestoreRequest>,
) -> Answer<AssetDetail> {
    from_store(state, move |store| store.restore(&id, request)).await
}

#[derive(Deserialize)]
pub struct Variant {
    name: String,
}
input!(Variant, object(vec![("name", name())]));

pub async fn create_variant(
    State(state): State<Shared>,
    Path(id): Path<String>,
    Body(input): Body<Variant>,
) -> Answer<AssetDetail> {
    from_store(state, move |store| store.create_variant(&id, &input.name)).await
}

pub async fn list_runs(State(state): State<Shared>) -> Answer<Vec<ArtistRun>> {
    from_store(state, |store| store.list_runs()).await
}

/// Server-sent events: the MCP status at once, then every change and a comment that keeps the connection open, until
/// the service stops.
pub async fn events(State(state): State<Shared>) -> impl IntoResponse {
    const PAUSE: Duration = Duration::from_secs(25);
    let events = state.events.subscribe();
    let shutdown = state.shutdown.subscribe();
    let first = [
        ": pixelator connected\n\n".to_string(),
        McpServer::status_event(state.mcp.status()),
    ];
    let heartbeat = tokio::time::interval_at(tokio::time::Instant::now() + PAUSE, PAUSE);
    let rest = stream::unfold(
        (events, shutdown, heartbeat),
        |(mut events, mut shutdown, mut heartbeat)| async move {
            let event = loop {
                tokio::select! {
                    event = events.recv() => match event {
                        Ok(event) => break event,
                        Err(RecvError::Lagged(_)) => {}
                        Err(RecvError::Closed) => return None,
                    },
                    _ = heartbeat.tick() => break ": heartbeat\n\n".to_string(),
                    _ = shutdown.changed() => return None,
                }
            };
            Some((event, (events, shutdown, heartbeat)))
        },
    );
    let headers = [
        (header::CONTENT_TYPE, "text/event-stream"),
        (header::CACHE_CONTROL, "no-cache"),
        (header::CONNECTION, "keep-alive"),
    ];
    let events = stream::iter(first).chain(rest).map(Ok::<_, Infallible>);
    (headers, Stream::from_stream(events))
}
