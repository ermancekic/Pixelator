//! Images and files for the editor: PNGs, thumbnails, contact sheets, downloads and the PNG upload. The store is locked
//! only to load what they show, because rendering would keep every other request waiting.
use axum::extract::{Path, State};
use axum::http::header;
use axum::response::IntoResponse;
use pixelator_engine::AppError;
use pixelator_engine::types::{AssetDetail, AssetType};
use pixelator_render::export_plan::{ExportKey, ExportOptions, ExportSubject, export_file};
use pixelator_render::images::{MAX_ZOOM, render_png, render_thumbnail};
use serde::Deserialize;

use super::answers::{ApiError, Body, JSON_TYPE, Json, Query};
use super::{Shared, blocking};
use crate::contracts::{asset_type, id, input, name, search};
use crate::png_import::PngUpload;
use crate::schema::{choice, int, number, object};
use crate::tools::export::{file_bytes, option_fields};
use crate::tools::inspect::{contact_background, contact_sheet as render_contact_sheet};

/// Assets one contact sheet shows at most.
const MAX_SHEET_ASSETS: usize = 64;
const THUMBNAIL_SIZE: f64 = 96.0;

/// A PNG that the browser asks for again each time, because the asset behind it changes.
fn png_answer(png: Vec<u8>) -> impl IntoResponse {
    let headers = [
        (header::CONTENT_TYPE, "image/png"),
        (header::CACHE_CONTROL, "no-cache"),
    ];
    (headers, png)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PngQuery {
    revision_id: Option<String>,
    frame_id: Option<String>,
    scale: Option<f64>,
}
input!(
    PngQuery,
    object(vec![
        ("revisionId", id().optional()),
        ("frameId", id().optional()),
        ("scale", number(..).optional()),
    ])
);

pub async fn png(
    State(state): State<Shared>,
    Path(id): Path<String>,
    Query(query): Query<PngQuery>,
) -> Result<impl IntoResponse, ApiError> {
    let png = blocking(move || {
        let revision = state
            .store()
            .get_revision(&id, query.revision_id.as_deref())?;
        render_png(
            &revision.document,
            query.scale.unwrap_or(1.0),
            query.frame_id.as_deref(),
        )
    })
    .await?;
    Ok(png_answer(png))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ThumbnailQuery {
    revision_id: Option<String>,
}
input!(
    ThumbnailQuery,
    object(vec![("revisionId", id().optional())])
);

pub async fn thumbnail(
    State(state): State<Shared>,
    Path(id): Path<String>,
    Query(query): Query<ThumbnailQuery>,
) -> Result<impl IntoResponse, ApiError> {
    let png = blocking(move || {
        let revision = state
            .store()
            .get_revision(&id, query.revision_id.as_deref())?;
        render_thumbnail(&revision.document, THUMBNAIL_SIZE)
    })
    .await?;
    Ok(png_answer(png))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportQuery {
    revision_id: Option<String>,
    asset_name: Option<String>,
    format: ExportKey,
    #[serde(flatten)]
    options: ExportOptions,
}
input!(
    ExportQuery,
    object(vec![
        ("revisionId", id().optional()),
        ("assetName", name().optional()),
        (
            "format",
            choice(ExportKey::ALL.map(ExportKey::as_str)).default(ExportKey::Png.as_str())
        ),
    ])
    .extend(option_fields().to_vec())
);

/// One file of an export as a download.
pub async fn export(
    State(state): State<Shared>,
    Path(id): Path<String>,
    Query(query): Query<ExportQuery>,
) -> Result<impl IntoResponse, ApiError> {
    let (name, mime, bytes) = blocking(move || {
        let (asset, revision, project) = {
            let store = state.store();
            let asset = store.asset_metadata(&id)?;
            let head = &asset.head_revision_id;
            let revision_id = query.revision_id.as_ref().unwrap_or(head);
            let project_file = query.format == ExportKey::Json;
            // Project archives include mutable history. A changed name would also break file references.
            if (project_file && revision_id != head)
                || query.asset_name.is_some_and(|name| name != asset.name)
            {
                return Err(AppError::with_status(
                    "REVISION_CONFLICT",
                    "The asset has changed. Start a new export.",
                    409,
                ));
            }
            let revision = store.get_revision(&id, Some(revision_id))?;
            let project = project_file.then(|| store.export_asset(&id)).transpose()?;
            (asset, revision, project)
        };
        let subject = ExportSubject::of(&asset, &revision);
        let file = export_file(subject, query.format, &query.options)?;
        let bytes = file_bytes(&file.content()?, project.as_ref())?;
        Ok((file.name, file.mime, bytes))
    })
    .await?;
    let headers = [
        (
            header::CONTENT_TYPE,
            // JSON files name their charset like every other JSON answer.
            if mime == "application/json" {
                JSON_TYPE
            } else {
                mime
            }
            .to_string(),
        ),
        (
            header::CONTENT_DISPOSITION,
            format!("attachment; filename=\"{name}\""),
        ),
    ];
    Ok((headers, bytes))
}

#[derive(Deserialize)]
pub struct SheetQuery {
    scale: Option<i64>,
    background: Option<String>,
    q: Option<String>,
    #[serde(rename = "type")]
    kind: Option<AssetType>,
}
input!(
    SheetQuery,
    object(vec![
        ("scale", int(1..=MAX_ZOOM).optional()),
        ("background", contact_background().optional()),
        ("q", search().optional()),
        ("type", asset_type().optional()),
    ])
);

/// All assets of a project side by side, e.g. to compare two benchmark runs by eye.
pub async fn contact_sheet(
    State(state): State<Shared>,
    Path(id): Path<String>,
    Query(query): Query<SheetQuery>,
) -> Result<impl IntoResponse, ApiError> {
    let sheet = blocking(move || {
        let assets = {
            let store = state.store();
            let mut assets = store.list_assets(&id, query.q.as_deref(), query.kind)?;
            assets.truncate(MAX_SHEET_ASSETS);
            assets
                .iter()
                .rev()
                .map(|asset| store.get_asset(&asset.id))
                .collect::<Result<Vec<_>, _>>()?
        };
        let (_, sheet) = render_contact_sheet(&assets, query.scale, query.background)?;
        Ok(sheet)
    })
    .await?;
    Ok(png_answer(sheet.png))
}

pub async fn import(
    State(state): State<Shared>,
    Body(PngUpload(import)): Body<PngUpload>,
) -> Result<Json<AssetDetail>, ApiError> {
    Ok(Json(blocking(move || import.run(&state.store)).await?))
}
