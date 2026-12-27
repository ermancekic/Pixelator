//! Tools of an artist's workflow: the guide, runs and their reviews.
use pixelator_engine::AppError;
use pixelator_engine::presets::style_presets;
use pixelator_engine::raster_text::{MAX_COLORS, MAX_READ_CELLS, ROW_ALPHABET};
use pixelator_engine::rules::{
    MAX_CANVAS_PIXELS, MAX_FRAME_MS, MAX_FRAMES, MAX_LAYERS, MAX_OPERATIONS, MAX_TAGS, MIN_FRAME_MS,
};
use pixelator_engine::tiles::{MAX_TERRAINS, blob_masks, corner_masks, edge_masks};
use pixelator_engine::types::{ArtistRun, RunQuality, RunStatus};
use pixelator_render::inspect::{VISION_EDGE, VISION_PIXELS};
use serde::Deserialize;
use serde_json::{Map, Value, json};

use super::ToolContext;
use super::inspect::MAX_SCALES;
use crate::contracts::{ReviewInput, RunInput, id, input, run_status};
use crate::errors::internal;
use crate::guide::{WORKFLOW, artist_guide, artist_guide_reference};
use crate::run_limits::{run_budget, run_limits, run_limits_json};
use crate::schema::{choice, int, object};

/// Runs that list_runs answers without a limit.
const LISTED_RUNS: usize = 20;

#[derive(Deserialize)]
pub struct Nothing {}
input!(Nothing, object(vec![]));

pub fn get_workflow(_: &ToolContext, _: Nothing) -> Result<Value, AppError> {
    let presets = style_presets()
        .into_iter()
        .map(|(style, preset)| (style.as_str().to_string(), json!(preset)))
        .collect::<Map<_, _>>();
    let standard = run_limits(RunQuality::Standard);
    Ok(json!({
        "workflow": WORKFLOW,
        "artistGuide": artist_guide(),
        "presets": presets,
        "limits": {
            "canvas": format!("Positive integer dimensions, together at most {MAX_CANVAS_PIXELS} pixels (4096×4096 in any shape)"),
            "opaqueColors": MAX_COLORS,
            "layers": MAX_LAYERS,
            "operationsPerBatch": MAX_OPERATIONS,
            "batchesPerRun": standard.batches,
            "correctionRounds": standard.reviews - 1,
            "targetMinutes": standard.target_minutes,
            "runQuality": run_limits_json(),
            "readPixelsCells": MAX_READ_CELLS,
            "inspectScales": MAX_SCALES,
            "inspectImageEdge": VISION_EDGE,
            "inspectImagePixels": VISION_PIXELS,
            "frames": MAX_FRAMES,
            "tags": MAX_TAGS,
            "frameDurationMs": format!("{MIN_FRAME_MS}..{MAX_FRAME_MS}"),
            "terrains": MAX_TERRAINS,
            "autotileTemplates": { "blob": blob_masks().len(), "edge": edge_masks().len(), "corner": corner_masks().len() },
        },
        "rowAlphabet": ROW_ALPHABET,
        "hexRows": "encoding hex: two characters per pixel, .. transparent, 01-ff = indices 1-255",
    }))
}

fn with_budget(run: &ArtistRun) -> Result<Value, AppError> {
    let mut out = serde_json::to_value(run).map_err(internal)?;
    out["budget"] = run_budget(run);
    Ok(out)
}

/// get_workflow has just delivered the guide, so a new run only names the version to apply.
pub fn start_run(context: &ToolContext, input: RunInput) -> Result<Value, AppError> {
    let mut out = with_budget(&context.store().start_run(input)?)?;
    out["artistGuide"] = artist_guide_reference();
    out["artistGuide"]["note"] = json!(
        "Apply the Artist Guide from get_workflow throughout this run. Call get_workflow first if you have not read this version."
    );
    Ok(out)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RunId {
    run_id: String,
}
input!(RunId, object(vec![("runId", id())]));

pub fn get_run(context: &ToolContext, input: RunId) -> Result<Value, AppError> {
    with_budget(&context.store().get_run(&input.run_id)?)
}

/// A run goes on in a session that may not have read the guide, so it comes along in full.
pub fn resume_run(context: &ToolContext, input: RunId) -> Result<Value, AppError> {
    let mut out = with_budget(&context.store().resume_run(&input.run_id)?)?;
    out["artistGuide"] = artist_guide();
    Ok(out)
}

pub fn cancel_run(context: &ToolContext, input: RunId) -> Result<ArtistRun, AppError> {
    context
        .store()
        .finish_run(&input.run_id, RunStatus::Cancelled)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ListRuns {
    project_id: Option<String>,
    asset_id: Option<String>,
    status: Option<RunStatus>,
    limit: Option<usize>,
}
input!(
    ListRuns,
    object(vec![
        ("projectId", id().optional()),
        ("assetId", id().optional()),
        ("status", run_status().optional()),
        ("limit", int(1..=100).optional()),
    ])
);

pub fn list_runs(context: &ToolContext, input: ListRuns) -> Result<Value, AppError> {
    let mut runs = context.store().list_runs()?;
    runs.retain(|run| {
        let project = input.project_id.as_ref();
        let asset = input.asset_id.as_ref();
        project.is_none_or(|id| run.project_id == *id)
            && asset.is_none_or(|id| run.asset_id.as_ref() == Some(id))
            && input.status.is_none_or(|status| run.status == status)
    });
    let total = runs.len();
    runs.truncate(input.limit.unwrap_or(LISTED_RUNS));
    let runs = runs.iter().map(run_summary).collect::<Vec<_>>();
    Ok(json!({ "total": total, "runs": runs }))
}

fn run_summary(run: &ArtistRun) -> Value {
    let prompt: Vec<u16> = run.prompt.encode_utf16().collect();
    let prompt = if prompt.len() > 200 {
        format!("{}…", String::from_utf16_lossy(&prompt[..200]))
    } else {
        run.prompt.clone()
    };
    let mut out = json!({ "id": run.id, "projectId": run.project_id });
    if let Some(asset_id) = &run.asset_id {
        out["assetId"] = json!(asset_id);
    }
    out["status"] = json!(run.status);
    out["prompt"] = json!(prompt);
    out["quality"] = json!(run.quality.unwrap_or(RunQuality::Standard));
    out["batchCount"] = json!(run.batch_count);
    out["reviews"] = json!(run.reviews.len());
    out["openIssues"] = json!(run.reviews.last().map_or(0, |review| review.issues.len()));
    if let Some(revision_id) = &run.inspected_revision_id {
        out["inspectedRevisionId"] = json!(revision_id);
    }
    out["createdAt"] = json!(run.created_at);
    out["updatedAt"] = json!(run.updated_at);
    out
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RecordReview {
    run_id: String,
    #[serde(flatten)]
    review: ReviewInput,
}
input!(
    RecordReview,
    ReviewInput::schema().clone().extend(vec![("runId", id())])
);

pub fn record_review(context: &ToolContext, input: RecordReview) -> Result<ArtistRun, AppError> {
    context.store().record_review(&input.run_id, input.review)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FinishRun {
    run_id: String,
    status: RunStatus,
}
input!(
    FinishRun,
    object(vec![
        ("runId", id()),
        ("status", choice(["completed", "needs_review"])),
    ])
);

pub fn finish_run(context: &ToolContext, input: FinishRun) -> Result<ArtistRun, AppError> {
    context.store().finish_run(&input.run_id, input.status)
}
