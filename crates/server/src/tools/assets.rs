//! Tools that read and change projects, assets and their revisions.
use pixelator_engine::AppError;
use pixelator_engine::document::read_indices;
use pixelator_engine::motion::motion;
use pixelator_engine::raster_text::{MAX_READ_CELLS, encode_rows, row_encoding_for, row_legend};
use pixelator_engine::rules::MAX_FRAMES;
use pixelator_engine::types::*;
use pixelator_engine::validate::validate_document;
use pixelator_render::export_plan::exported_tags;
use serde::Deserialize;
use serde_json::{Map, Value, json};

use super::inspect::{ResultView, show_result};
use super::runs::Nothing;
use super::{Images, ToolContext};
use crate::contracts::{
    ApplyRequest, AssetUpdate, CreateAssetInput, ProjectUpdate, RestoreRequest, asset_tags,
    asset_type, id, input, name, rect, search,
};
use crate::errors::{for_client, internal};
use crate::png_import::PngImport;
use crate::schema::{boolean, choice, list, object};
use crate::store::ApplyResult;

pub fn list_projects(context: &ToolContext, _: Nothing) -> Result<Value, AppError> {
    Ok(json!({ "projects": context.store().list_projects()? }))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateProject {
    project_id: String,
    #[serde(flatten)]
    changes: ProjectUpdate,
}
input!(
    UpdateProject,
    ProjectUpdate::schema()
        .clone()
        .extend(vec![("projectId", id())])
);

pub fn update_project(context: &ToolContext, input: UpdateProject) -> Result<Project, AppError> {
    context
        .store()
        .update_project(&input.project_id, input.changes)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FindAssets {
    project_id: String,
    q: Option<String>,
    #[serde(rename = "type")]
    kind: Option<AssetType>,
}
input!(
    FindAssets,
    object(vec![
        ("projectId", id()),
        ("q", search().optional()),
        ("type", asset_type().optional()),
    ])
);

pub fn find_assets(context: &ToolContext, input: FindAssets) -> Result<Value, AppError> {
    let assets = context
        .store()
        .list_assets(&input.project_id, input.q.as_deref(), input.kind)?;
    Ok(json!({ "assets": assets }))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateAsset {
    asset_id: String,
    #[serde(flatten)]
    changes: AssetUpdate,
}
input!(
    UpdateAsset,
    object(vec![
        ("assetId", id()),
        ("name", name().optional()),
        ("tags", asset_tags().optional()),
    ])
);

pub fn update_asset(context: &ToolContext, input: UpdateAsset) -> Result<Value, AppError> {
    let asset = context
        .store()
        .update_asset(&input.asset_id, input.changes)?;
    Ok(json!({ "asset": asset }))
}

pub fn import_png(context: &ToolContext, input: PngImport) -> Result<Value, AppError> {
    let imported = input.run(context.store)?;
    let mut out = detail_summary(&imported.detail, false);
    if !imported.notes.is_empty() {
        out["notes"] = json!(imported.notes);
    }
    Ok(out)
}

/// A new asset as agents may ask for it; copies are made with create_variant.
#[derive(Deserialize)]
#[serde(transparent)]
pub struct NewAsset(CreateAssetInput);
input!(
    NewAsset,
    CreateAssetInput::schema().clone().omit("sourceAssetId")
);

pub fn create_asset(context: &ToolContext, input: NewAsset) -> Result<Value, AppError> {
    let detail = context.store().create_asset(input.0)?;
    Ok(detail_summary(&detail, false))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GetAsset {
    asset_id: String,
    include_pixels: Option<bool>,
    frame_ids: Option<Vec<String>>,
}
input!(
    GetAsset,
    object(vec![
        ("assetId", id()),
        ("includePixels", boolean().optional()),
        ("frameIds", list(id(), 1..=MAX_FRAMES).optional()),
    ])
);

pub fn get_asset(context: &ToolContext, input: GetAsset) -> Result<Value, AppError> {
    let mut detail = context.store().get_asset(&input.asset_id)?;
    if let Some(frame_ids) = &input.frame_ids {
        let document = &mut detail.revision.document;
        if let Some(missing) = frame_ids.iter().find(|id| document.frame(id).is_none()) {
            return Err(AppError::new(
                "UNKNOWN_FRAME",
                format!("Frame {missing} does not exist."),
            ));
        }
        let selected: Vec<&str> = document
            .frames
            .iter()
            .map(|frame| frame.id.as_str())
            .filter(|id| frame_ids.iter().any(|wanted| wanted == id))
            .collect();
        document.tags = exported_tags(document, &selected);
        document
            .frames
            .retain(|frame| frame_ids.contains(&frame.id));
    }
    Ok(detail_summary(
        &detail,
        input.include_pixels.unwrap_or(false),
    ))
}

#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
enum Response {
    Compact,
    Full,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ApplyOperations {
    asset_id: String,
    response: Option<Response>,
    view: Option<ResultView>,
    #[serde(flatten)]
    request: ApplyRequest,
}
input!(
    ApplyOperations,
    ApplyRequest::schema().clone().omit("actor").extend(vec![
        ("assetId", id()),
        ("response", choice(["compact", "full"]).optional()),
        (
            "view",
            choice(["changes", "full"])
                .optional()
                .describe("Return an image of the result with the answer, which saves an inspect_asset call: changes shows the changed area enlarged, in the changed frames; full shows every frame like inspect_asset without options and, with runId, records the inspection."),
        ),
    ])
);

pub fn apply_operations(
    context: &ToolContext,
    mut input: ApplyOperations,
) -> Result<Images, AppError> {
    input.request.actor = Some(Actor::Agent);
    let run_id = input.request.run_id.clone();
    let result = context.store().apply(&input.asset_id, input.request)?;
    let mut out = match input.response {
        Some(Response::Full) => {
            let mut out = asset_summary(&result.asset, &result.revision, false);
            out["diff"] = json!(result.diff);
            out
        }
        _ => compact_apply_result(&result),
    };
    if !result.warnings.is_empty() {
        out["warnings"] = json!(result.warnings);
    }
    let mut pngs = Vec::new();
    if let Some(view) = input.view {
        // The batch is saved by now, so an image that cannot be made must not look like a failed batch.
        match show_result(context, &result, view, run_id) {
            Ok(shown) => {
                pngs = shown.pngs;
                out["shown"] = shown.summary;
            }
            Err(error) => {
                out["shown"] = json!({ "error": for_client(error).message, "note": "The batch is saved. Look at it with inspect_asset." });
            }
        }
    }
    Ok(Images { pngs, summary: out })
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReadPixels {
    asset_id: String,
    revision_id: Option<String>,
    frame_id: Option<String>,
    layer_id: Option<String>,
    rect: Option<Rect>,
}
input!(
    ReadPixels,
    object(vec![
        ("assetId", id()),
        ("revisionId", id().optional()),
        ("frameId", id().optional()),
        ("layerId", id().optional()),
        ("rect", rect().optional()),
    ])
);

pub fn read_pixels(context: &ToolContext, input: ReadPixels) -> Result<Value, AppError> {
    let revision = context
        .store()
        .get_revision(&input.asset_id, input.revision_id.as_deref())?;
    let document = &revision.document;
    let area = input.rect.unwrap_or(document.canvas());
    if !area.within(document.canvas()) {
        return Err(AppError::new(
            "INVALID_RECT",
            "The area must lie inside the canvas.",
        ));
    }
    if area.width * area.height > MAX_READ_CELLS {
        return Err(AppError::new(
            "REGION_TOO_LARGE",
            format!("At most {MAX_READ_CELLS} cells per call. Choose a smaller rect."),
        ));
    }
    let frame_id = input.frame_id.as_ref().unwrap_or(&document.frames[0].id);
    let layer_id = input.layer_id.as_deref();
    let encoding = row_encoding_for(document.palette.len());
    let indices = read_indices(document, layer_id, Some(frame_id))?;
    Ok(json!({
        "assetId": input.asset_id,
        "revisionId": revision.id,
        "frameId": frame_id,
        "source": layer_id.unwrap_or("composite"),
        "x": area.x,
        "y": area.y,
        "width": area.width,
        "height": area.height,
        "encoding": encoding,
        "legend": row_legend(&document.palette, document.palette_names.as_deref(), encoding),
        "rows": encode_rows(&indices, document.width, &area, encoding),
    }))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ValidateAsset {
    asset_id: String,
    revision_id: Option<String>,
}
input!(
    ValidateAsset,
    object(vec![("assetId", id()), ("revisionId", id().optional()),])
);

pub fn validate_asset(context: &ToolContext, input: ValidateAsset) -> Result<Value, AppError> {
    let revision = context
        .store()
        .get_revision(&input.asset_id, input.revision_id.as_deref())?;
    let document = &revision.document;
    let mut out = serde_json::to_value(validate_document(document)).map_err(internal)?;
    let motion = motion(document);
    if !motion.is_empty() {
        out["motion"] = json!(motion);
    }
    Ok(out)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ListRevisions {
    asset_id: String,
}
input!(ListRevisions, object(vec![("assetId", id())]));

pub fn list_revisions(context: &ToolContext, input: ListRevisions) -> Result<Value, AppError> {
    let revisions = context.store().revision_summaries(&input.asset_id, true)?;
    Ok(json!({ "revisions": revisions }))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RestoreRevision {
    asset_id: String,
    #[serde(flatten)]
    request: RestoreRequest,
}
input!(
    RestoreRevision,
    RestoreRequest::schema()
        .clone()
        .omit("actor")
        .extend(vec![("assetId", id())])
);

pub fn restore_revision(
    context: &ToolContext,
    mut input: RestoreRevision,
) -> Result<Value, AppError> {
    input.request.actor = Some(Actor::Agent);
    let detail = context.store().restore(&input.asset_id, input.request)?;
    Ok(detail_summary(&detail, false))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateVariant {
    asset_id: String,
    name: String,
}
input!(
    CreateVariant,
    object(vec![("assetId", id()), ("name", name())])
);

pub fn create_variant(context: &ToolContext, input: CreateVariant) -> Result<Value, AppError> {
    let detail = context
        .store()
        .create_variant(&input.asset_id, &input.name)?;
    Ok(detail_summary(&detail, false))
}

/// A revision for agents: without rasters unless asked, with an opaque pixel count per layer instead.
pub(super) fn revision_summary(revision: &Revision, include_pixels: bool) -> Value {
    let document = &revision.document;
    let mut out = Map::new();
    out.insert("id".into(), json!(revision.id));
    out.insert("parentId".into(), json!(revision.parent_id));
    out.insert("label".into(), json!(revision.label));
    out.insert("actor".into(), json!(revision.actor));
    if let Some(run_id) = &revision.run_id {
        out.insert("runId".into(), json!(run_id));
    }
    out.insert("createdAt".into(), json!(revision.created_at));
    out.insert("validation".into(), json!(revision.validation));
    let document_value = if include_pixels {
        json!(document)
    } else {
        let mut value = json!({
            "schemaVersion": document.schema_version,
            "width": document.width, "height": document.height,
            "palette": document.palette, "maxColors": document.max_colors,
            "paletteLocked": document.palette_locked,
        });
        if let Some(names) = &document.palette_names {
            value["paletteNames"] = json!(names);
        }
        if let Some(ramps) = &document.ramps {
            value["ramps"] = json!(ramps);
        }
        value["tags"] = json!(document.tags);
        value["pivot"] = json!(document.pivot);
        if let Some(tileset) = &document.tileset {
            value["tileset"] = json!(tileset);
        }
        let layers = document
            .layers
            .iter()
            .map(|layer| {
                let opaque: usize = document
                    .frames
                    .iter()
                    .map(|frame| {
                        frame.cels.get(&layer.id).map_or(0, |pixels| {
                            pixels.iter().filter(|&&index| index != 0).count()
                        })
                    })
                    .sum();
                let mut layer_value = json!(layer);
                layer_value["opaquePixels"] = json!(opaque);
                layer_value
            })
            .collect::<Vec<_>>();
        let frames = document
            .frames
            .iter()
            .map(|frame| json!({ "id": frame.id, "durationMs": frame.duration_ms }))
            .collect::<Vec<_>>();
        value["layers"] = Value::Array(layers);
        value["frames"] = Value::Array(frames);
        value
    };
    out.insert("document".into(), document_value);
    Value::Object(out)
}

fn asset_summary(asset: &Asset, revision: &Revision, include_pixels: bool) -> Value {
    json!({ "asset": asset, "revision": revision_summary(revision, include_pixels) })
}

fn detail_summary(detail: &AssetDetail, include_pixels: bool) -> Value {
    asset_summary(&detail.asset, &detail.revision, include_pixels)
}

fn compact_validation(report: &ValidationReport) -> Value {
    json!({
        "valid": report.valid,
        "colorCount": report.color_count,
        "opaquePixels": report.opaque_pixels,
        "boundingBox": report.bounding_box,
        "isolatedPixels": report.isolated_pixels,
        "strayPixels": report.stray_pixels,
        "issues": report.issues,
    })
}

/// Agents mostly need the new revision for the next expectedRevision; the full context stays available via
/// response=full or get_asset.
fn compact_apply_result(result: &ApplyResult) -> Value {
    let document = &result.revision.document;
    json!({
        "assetId": result.asset.id,
        "revisionId": result.revision.id,
        "parentId": result.revision.parent_id,
        "label": result.revision.label,
        "width": document.width,
        "height": document.height,
        "diff": result.diff,
        "validation": compact_validation(&result.revision.validation),
        "layers": document.layers.iter().map(|layer| json!({ "id": layer.id, "visible": layer.visible, "locked": layer.locked })).collect::<Vec<_>>(),
        "frames": document.frames.iter().map(|frame| json!({ "id": frame.id, "durationMs": frame.duration_ms })).collect::<Vec<_>>(),
        "tags": document.tags,
    })
}
