//! The MCP server agents talk to: JSON-RPC handling, the tool definitions with their input schemas, and the tool
//! handlers. Transport and sessions live in server.rs.
use std::path::Path;
use std::sync::OnceLock;

use pixelator_engine::AppError;
use pixelator_engine::document::read_indices;
use pixelator_engine::presets::style_presets;
use pixelator_engine::raster_text::{
    MAX_COLORS, MAX_READ_CELLS, ROW_ALPHABET, encode_rows, row_encoding_for, row_legend,
};
use pixelator_engine::rules::{MAX_FRAMES, MAX_TAGS};
use pixelator_engine::types::*;
use pixelator_engine::validate::validate_document;
use serde_json::{Map, Value, json};

use crate::contracts::{self, asset_type};
use crate::media;
use crate::schema::*;
use crate::store::{ApplyResult, Store, run_budget, run_limits_json};
use crate::tool_text as text;

pub const LATEST_PROTOCOL_VERSION: &str = "2025-11-25";
pub const SUPPORTED_PROTOCOL_VERSIONS: [&str; 5] = [
    "2025-11-25",
    "2025-06-18",
    "2025-03-26",
    "2024-11-05",
    "2024-10-07",
];

pub const WORKFLOW: &str = include_str!("../../../skills/pixel-artist/SKILL.md");
pub const ARTIST_GUIDE_TEXT: &str =
    include_str!("../../../skills/pixel-artist/references/artist-guide.md");
pub const ARTIST_GUIDE_VERSION: &str = "2026-12-21.1";
pub const ARTIST_GUIDE_URI: &str = "pixelator://artist-guide";

pub fn artist_guide() -> Value {
    json!({ "version": ARTIST_GUIDE_VERSION, "uri": ARTIST_GUIDE_URI, "text": ARTIST_GUIDE_TEXT })
}

/// What a tool needs besides its input.
pub struct ToolContext<'a> {
    pub store: &'a Store,
    pub export_dir: &'a Path,
    /// Where the service serves downloads; None without one.
    pub base_url: Option<&'a str>,
}

/// A failed request as clients see it: {code, message, status, operationIndex?}.
pub fn public_error(error: &AppError) -> Value {
    if error.status >= 500 {
        if error.message != crate::store::INTERNAL_MESSAGE {
            eprintln!("pixelator: {error}");
        }
        return json!({ "code": "INTERNAL_ERROR", "message": crate::store::INTERNAL_MESSAGE, "status": 500 });
    }
    let mut out = json!({ "code": error.code, "message": error.message, "status": error.status });
    if let Some(index) = error.operation_index {
        out["operationIndex"] = json!(index);
    }
    out
}

type Handler = fn(&ToolContext, Value) -> Result<Value, AppError>;

pub struct Tool {
    pub name: &'static str,
    pub description: &'static str,
    pub schema: Schema,
    pub read_only: bool,
    handler: Handler,
    /// Image tools build their own result with image content; the others return JSON.
    raw: bool,
}

fn identifier() -> Schema {
    string().min(1).max(100)
}
fn asset_id_input() -> Schema {
    object(vec![("assetId", identifier())])
}
fn run_id_input() -> Schema {
    object(vec![("runId", identifier())])
}
fn hex_color() -> Schema {
    string().regex_message("^#[0-9a-fA-F]{6}$", "Use #RRGGBB.")
}
pub fn background_input() -> Schema {
    union(vec![literal("checker"), hex_color()])
}
/// inspect_asset also accepts "none", to keep transparency real.
fn inspect_background() -> Schema {
    union(vec![literal("checker"), literal("none"), hex_color()])
}

/// Tools whose repeated call with the same arguments changes nothing more: reads, and writes that a requestId or the
/// target state makes repeatable.
const IDEMPOTENT: [&str; 6] = [
    "update_project",
    "update_asset",
    "inspect_asset",
    "apply_operations",
    "restore_revision",
    "export_asset",
];

fn tool(
    name: &'static str,
    description: &'static str,
    schema: Schema,
    handler: Handler,
    read_only: bool,
) -> Tool {
    Tool {
        name,
        description,
        schema,
        read_only,
        handler,
        raw: false,
    }
}

pub fn tools() -> &'static [Tool] {
    static TOOLS: OnceLock<Vec<Tool>> = OnceLock::new();
    TOOLS.get_or_init(|| {
        let max_frames = MAX_FRAMES as f64;
        vec![
            tool("get_workflow", text::GET_WORKFLOW, object(vec![]), get_workflow, true),
            tool("list_projects", text::LIST_PROJECTS, object(vec![]), |ctx, _| Ok(json!({ "projects": ctx.store.list_projects()? })), true),
            tool("create_project", text::CREATE_PROJECT, contracts::project_input(), |ctx, input| to_json(ctx.store.create_project(input)?), false),
            tool(
                "update_project",
                text::UPDATE_PROJECT,
                contracts::project_update().extend(vec![("projectId", identifier())]),
                |ctx, input| {
                    let (project_id, rest) = take(input, "projectId");
                    to_json(ctx.store.update_project(&project_id, rest)?)
                },
                false,
            ),
            tool(
                "find_assets",
                text::FIND_ASSETS,
                object(vec![("projectId", identifier()), ("q", string().max(300).optional()), ("type", asset_type().optional())]),
                |ctx, input| Ok(json!({ "assets": ctx.store.list_assets(str_of(&input, "projectId"), opt_str(&input, "q"), opt_str(&input, "type"))? })),
                true,
            ),
            tool(
                "update_asset",
                text::UPDATE_ASSET,
                asset_id_input().extend(vec![("name", string().trim().min(1).max(160).optional()), ("tags", array(string().max(80)).max(30).optional())]),
                |ctx, input| {
                    let (asset_id, changes) = take(input, "assetId");
                    Ok(json!({ "asset": ctx.store.update_asset(&asset_id, changes)? }))
                },
                false,
            ),
            tool(
                "import_png",
                text::IMPORT_PNG,
                object(vec![
                    ("projectId", identifier()),
                    ("name", string().trim().min(1).max(160)),
                    ("type", asset_type()),
                    ("tags", array(string().max(80)).max(30).optional()),
                    ("path", string().min(1).max(1000).optional()),
                    ("pngBase64", string().min(1).optional()),
                    ("frameWidth", int().min(1).optional()),
                    ("frameHeight", int().min(1).optional()),
                    ("frameCount", int().min(1).max(max_frames).optional()),
                    ("durationMs", int().min(10).max(60000).optional()),
                    ("runId", identifier().optional()),
                ]),
                media::import_png,
                false,
            ),
            tool("create_asset", text::CREATE_ASSET, contracts::create_asset_input().omit(&["sourceAssetId"]), |ctx, input| Ok(detail_summary(&ctx.store.create_asset(input)?, false)), false),
            tool(
                "get_asset",
                text::GET_ASSET,
                asset_id_input().extend(vec![("includePixels", boolean().optional()), ("frameIds", array(identifier()).min(1).max(max_frames).optional())]),
                get_asset,
                true,
            ),
            tool(
                "apply_operations",
                text::APPLY_OPERATIONS,
                contracts::apply_request().omit(&["actor"]).extend(vec![("assetId", identifier()), ("response", enumeration(&["compact", "full"]).optional())]),
                apply_operations,
                false,
            ),
            tool(
                "read_pixels",
                text::READ_PIXELS,
                asset_id_input().extend(vec![
                    ("revisionId", identifier().optional()),
                    ("frameId", identifier().optional()),
                    ("layerId", identifier().optional()),
                    ("rect", contracts::rect().optional()),
                ]),
                read_pixels,
                true,
            ),
            Tool { raw: true, ..tool("inspect_asset", text::INSPECT_ASSET, inspect_input(), media::inspect_asset, false) },
            Tool { raw: true, ..tool("inspect_assets", text::INSPECT_ASSETS, contact_input(), media::inspect_assets, true) },
            tool(
                "validate_asset",
                text::VALIDATE_ASSET,
                asset_id_input().extend(vec![("revisionId", identifier().optional())]),
                |ctx, input| to_json(validate_document(&ctx.store.get_revision(str_of(&input, "assetId"), opt_str(&input, "revisionId"))?.document)),
                true,
            ),
            tool(
                "list_revisions",
                text::LIST_REVISIONS,
                asset_id_input(),
                |ctx, input| {
                    let revisions = ctx.store.revision_summaries(str_of(&input, "assetId"), true)?;
                    Ok(json!({ "revisions": revisions }))
                },
                true,
            ),
            tool(
                "restore_revision",
                text::RESTORE_REVISION,
                contracts::restore_input().omit(&["actor"]).extend(vec![("assetId", identifier())]),
                |ctx, input| {
                    let (asset_id, mut rest) = take(input, "assetId");
                    rest["actor"] = json!("agent");
                    Ok(detail_summary(&ctx.store.restore(&asset_id, rest)?, false))
                },
                false,
            ),
            tool(
                "create_variant",
                text::CREATE_VARIANT,
                asset_id_input().extend(vec![("name", string().trim().min(1).max(160))]),
                |ctx, input| Ok(detail_summary(&ctx.store.create_variant(str_of(&input, "assetId"), str_of(&input, "name"))?, false)),
                false,
            ),
            tool(
                "export_asset",
                text::EXPORT_ASSET,
                asset_id_input().extend(vec![
                    ("format", enumeration(&["png", "json", "unity", "sheet", "gif", "tiled", "godot"]).default_value("png")),
                    ("frameId", identifier().optional()),
                    ("tag", string().min(1).max(160).optional()),
                    ("columns", int().min(1).max(max_frames).optional()),
                    ("scale", int().min(1).max(16).optional()),
                    ("extrude", int().min(0).max(4).optional()),
                    ("spacing", int().min(0).max(8).optional()),
                    ("outputDir", string().min(1).max(1000).optional()),
                    ("fileName", string().regex_message("^[A-Za-z0-9_-]{1,80}$", "Use 1-80 letters, digits, _ or -, without extension.").optional()),
                    ("pixelsPerUnit", int().min(1).max(4096).optional()),
                ]),
                media::export_asset,
                false,
            ),
            tool(
                "start_run",
                text::START_RUN,
                contracts::run_input(),
                |ctx, input| {
                    let mut run = with_budget(&ctx.store.start_run(input)?);
                    run["artistGuide"] = artist_guide();
                    Ok(run)
                },
                false,
            ),
            tool("get_run", text::GET_RUN, run_id_input(), |ctx, input| Ok(with_budget(&ctx.store.get_run(str_of(&input, "runId"))?)), true),
            tool(
                "list_runs",
                text::LIST_RUNS,
                object(vec![
                    ("projectId", identifier().optional()),
                    ("assetId", identifier().optional()),
                    ("status", enumeration(&["active", "completed", "needs_review", "cancelled", "interrupted"]).optional()),
                    ("limit", int().min(1).max(100).optional()),
                ]),
                list_runs,
                true,
            ),
            tool(
                "resume_run",
                text::RESUME_RUN,
                run_id_input(),
                |ctx, input| {
                    let mut run = with_budget(&ctx.store.resume_run(str_of(&input, "runId"))?);
                    run["artistGuide"] = artist_guide();
                    Ok(run)
                },
                false,
            ),
            tool(
                "record_review",
                text::RECORD_REVIEW,
                contracts::review_input().extend(vec![("runId", identifier())]),
                |ctx, input| {
                    let (run_id, rest) = take(input, "runId");
                    to_json(ctx.store.record_review(&run_id, rest)?)
                },
                false,
            ),
            tool(
                "finish_run",
                text::FINISH_RUN,
                run_id_input().extend(vec![("status", enumeration(&["completed", "needs_review"]))]),
                |ctx, input| {
                    let status = if str_of(&input, "status") == "completed" { RunStatus::Completed } else { RunStatus::NeedsReview };
                    to_json(ctx.store.finish_run(str_of(&input, "runId"), status)?)
                },
                false,
            ),
            tool("cancel_run", text::CANCEL_RUN, run_id_input(), |ctx, input| to_json(ctx.store.finish_run(str_of(&input, "runId"), RunStatus::Cancelled)?), false),
        ]
    })
}

pub fn inspect_input() -> Schema {
    let max_frames = MAX_FRAMES as f64;
    asset_id_input().extend(vec![
        ("preview", enumeration(&["tiles", "wrap", "terrain"]).optional()),
        ("terrain", int().min(1).max(8).optional()),
        ("revisionId", identifier().optional()),
        ("runId", identifier().optional().describe("Records the frames shown in full for record_review and finish_run. Inspections of the same revision add up.")),
        ("scale", int().min(1).max(32).optional()),
        ("scales", array(int().min(1).max(32)).min(1).max(3).optional().describe("Up to three integer zoom factors in one call, e.g. [1, 8].")),
        ("frameId", identifier().optional()),
        ("frameIds", array(identifier()).min(1).max(max_frames).optional()),
        ("tag", string().min(1).max(160).optional()),
        ("layout", enumeration(&["frame", "sheet"]).optional()),
        ("columns", int().min(1).max(max_frames).optional()),
        ("onion", object(vec![("before", int().min(0).max(3).optional()), ("after", int().min(0).max(3).optional())]).optional()),
        ("rect", contracts::rect().optional().describe("Show only this canvas region, to zoom into a detail at a high scale. A detail view; it is not recorded as inspection.")),
        ("layerIds", array(identifier()).min(1).max(32).optional().describe("Show only these layers, hidden ones included. A detail view like rect.")),
        (
            "mode",
            enumeration(&["color", "silhouette", "values"])
                .optional()
                .describe("silhouette paints every opaque pixel black on white to judge the shape alone; values shows brightness only, to judge contrast between neighboring materials. Both are aids and are not recorded as inspection."),
        ),
        (
            "background",
            inspect_background()
                .optional()
                .describe(r#"What shows behind transparent pixels: a flat #RRGGBB color, ideally the game background, "checker", or "none" for real transparency (clients then flatten it unpredictably). Default: checker; white in silhouette mode, magenta in values mode, #808080 for previews."#),
        ),
        (
            "compareRevision",
            identifier()
                .optional()
                .describe("Show what changed since this earlier revision of the same asset: unchanged pixels faded, changed pixels at full strength, erased pixels in a marker color. To check a local edit; not recorded as inspection."),
        ),
        (
            "grid",
            int()
                .min(1)
                .max(256)
                .optional()
                .describe("Coordinate grid every N canvas pixels with numbered rulers at the top and left, to read exact x/y positions. Lines are drawn from scale 3. Use 8 for a whole sprite, 1 to 4 with rect at a high scale."),
        ),
    ])
}

pub fn contact_input() -> Schema {
    object(vec![
        ("assetIds", array(identifier()).min(1).max(32).optional().describe("Assets to show, in this order.")),
        ("projectId", identifier().optional().describe("Instead of assetIds: up to 32 assets of a project, newest first, optionally filtered by q and type.")),
        ("q", string().max(300).optional()),
        ("type", asset_type().optional()),
        ("scale", int().min(1).max(32).optional()),
        ("background", background_input().optional().describe(r#""checker" (default) or a flat #RRGGBB color, e.g. the game background."#)),
    ])
}

pub fn to_json<T: serde::Serialize>(value: T) -> Result<Value, AppError> {
    serde_json::to_value(value).map_err(crate::store::internal)
}

pub fn str_of<'a>(input: &'a Value, key: &str) -> &'a str {
    input.get(key).and_then(Value::as_str).unwrap_or("")
}

pub fn opt_str<'a>(input: &'a Value, key: &str) -> Option<&'a str> {
    input.get(key).and_then(Value::as_str)
}

/// Splits one field off a tool input; the rest goes to the store, which validates it again like the TypeScript did.
fn take(mut input: Value, key: &str) -> (String, Value) {
    let value = input
        .as_object_mut()
        .and_then(|map| map.shift_remove(key))
        .and_then(|value| value.as_str().map(str::to_string))
        .unwrap_or_default();
    (value, input)
}

fn with_budget(run: &ArtistRun) -> Value {
    let mut out = serde_json::to_value(run).unwrap_or(Value::Null);
    out["budget"] = run_budget(run);
    out
}

/// A revision for agents: without rasters unless asked, with an opaque pixel count per layer instead.
pub fn revision_summary(revision: &Revision, include_pixels: bool) -> Value {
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

pub fn detail_summary(detail: &AssetDetail, include_pixels: bool) -> Value {
    json!({ "asset": detail.asset, "revision": revision_summary(&detail.revision, include_pixels) })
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
pub fn compact_apply_result(result: &ApplyResult) -> Value {
    let document = &result.revision.document;
    let mut out = json!({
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
    });
    if !result.warnings.is_empty() {
        out["warnings"] = json!(result.warnings);
    }
    out
}

fn run_summary(run: &ArtistRun) -> Value {
    let prompt: Vec<u16> = run.prompt.encode_utf16().collect();
    let prompt = if prompt.len() > 200 {
        format!("{}…", String::from_utf16_lossy(&prompt[..200]))
    } else {
        run.prompt.clone()
    };
    let mut out = json!({
        "id": run.id,
        "projectId": run.project_id,
    });
    let map = out.as_object_mut().expect("object");
    if let Some(asset_id) = &run.asset_id {
        map.insert("assetId".into(), json!(asset_id));
    }
    map.insert("status".into(), json!(run.status));
    map.insert("prompt".into(), json!(prompt));
    map.insert(
        "quality".into(),
        json!(run.quality.unwrap_or(RunQuality::Standard)),
    );
    map.insert("batchCount".into(), json!(run.batch_count));
    map.insert("reviews".into(), json!(run.reviews.len()));
    map.insert(
        "openIssues".into(),
        json!(run.reviews.last().map_or(0, |review| review.issues.len())),
    );
    if let Some(revision_id) = &run.inspected_revision_id {
        map.insert("inspectedRevisionId".into(), json!(revision_id));
    }
    map.insert("createdAt".into(), json!(run.created_at));
    map.insert("updatedAt".into(), json!(run.updated_at));
    out
}

fn get_workflow(_: &ToolContext, _: Value) -> Result<Value, AppError> {
    let presets = style_presets()
        .into_iter()
        .map(|(style, preset)| (style.as_str().to_string(), json!(preset)))
        .collect::<Map<_, _>>();
    Ok(json!({
        "workflow": WORKFLOW,
        "artistGuide": artist_guide(),
        "presets": presets,
        "limits": {
            "canvas": "Positive integer dimensions; limited by available memory and runtime",
            "opaqueColors": MAX_COLORS,
            "layers": 32,
            "operationsPerBatch": 512,
            "batchesPerRun": 120,
            "correctionRounds": 3,
            "targetMinutes": 10,
            "runQuality": run_limits_json(),
            "readPixelsCells": MAX_READ_CELLS,
            "inspectScales": 3,
            "inspectImageEdge": pixelator_render::inspect::VISION_EDGE,
            "inspectImagePixels": pixelator_render::inspect::VISION_PIXELS,
            "frames": MAX_FRAMES,
            "tags": MAX_TAGS,
            "frameDurationMs": "10..60000",
            "terrains": 8,
            "autotileTemplates": { "blob": 47, "edge": 16, "corner": 15 },
        },
        "rowAlphabet": ROW_ALPHABET,
        "hexRows": "encoding hex: two characters per pixel, .. transparent, 01-ff = indices 1-255",
    }))
}

fn get_asset(ctx: &ToolContext, input: Value) -> Result<Value, AppError> {
    let mut detail = ctx.store.get_asset(str_of(&input, "assetId"))?;
    let include_pixels = input
        .get("includePixels")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let Some(frame_ids) = input.get("frameIds").and_then(Value::as_array) else {
        return Ok(detail_summary(&detail, include_pixels));
    };
    let frame_ids = frame_ids
        .iter()
        .filter_map(Value::as_str)
        .collect::<Vec<_>>();
    if let Some(missing) = frame_ids.iter().find(|id| {
        !detail
            .revision
            .document
            .frames
            .iter()
            .any(|frame| frame.id == **id)
    }) {
        return Err(AppError::new(
            "UNKNOWN_FRAME",
            format!("Frame {missing} does not exist."),
        ));
    }
    let doc = &mut detail.revision.document;
    let selected: Vec<&str> = doc
        .frames
        .iter()
        .filter(|frame| frame_ids.contains(&frame.id.as_str()))
        .map(|frame| frame.id.as_str())
        .collect();
    doc.tags = pixelator_render::export_plan::exported_tags(doc, &selected);
    doc.frames
        .retain(|frame| frame_ids.contains(&frame.id.as_str()));
    Ok(detail_summary(&detail, include_pixels))
}

fn apply_operations(ctx: &ToolContext, input: Value) -> Result<Value, AppError> {
    let (asset_id, mut request) = take(input, "assetId");
    let response = request
        .as_object_mut()
        .and_then(|map| map.shift_remove("response"));
    request["actor"] = json!("agent");
    let result = ctx.store.apply(&asset_id, request)?;
    if response.as_ref().and_then(Value::as_str) == Some("full") {
        let mut out = detail_summary(
            &AssetDetail {
                asset: result.asset.clone(),
                revision: result.revision.clone(),
            },
            false,
        );
        out["diff"] = json!(result.diff);
        if !result.warnings.is_empty() {
            out["warnings"] = json!(result.warnings);
        }
        Ok(out)
    } else {
        Ok(compact_apply_result(&result))
    }
}

fn read_pixels(ctx: &ToolContext, input: Value) -> Result<Value, AppError> {
    let asset_id = str_of(&input, "assetId");
    let revision = ctx
        .store
        .get_revision(asset_id, opt_str(&input, "revisionId"))?;
    let document = &revision.document;
    let area: Rect = match input.get("rect") {
        Some(rect) => serde_json::from_value(rect.clone()).map_err(crate::store::internal)?,
        None => Rect::new(0, 0, document.width, document.height),
    };
    if area.x + area.width > document.width || area.y + area.height > document.height {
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
    let frame_id = opt_str(&input, "frameId")
        .map(str::to_string)
        .unwrap_or_else(|| document.frames[0].id.clone());
    let encoding = row_encoding_for(document.palette.len());
    let layer_id = opt_str(&input, "layerId");
    let indices = read_indices(document, layer_id, Some(&frame_id))?;
    Ok(json!({
        "assetId": asset_id,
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

fn list_runs(ctx: &ToolContext, input: Value) -> Result<Value, AppError> {
    let project_id = opt_str(&input, "projectId");
    let asset_id = opt_str(&input, "assetId");
    let status = opt_str(&input, "status");
    let runs = ctx
        .store
        .list_runs()?
        .into_iter()
        .filter(|run| {
            project_id.is_none_or(|id| run.project_id == id)
                && asset_id.is_none_or(|id| run.asset_id.as_deref() == Some(id))
                && status.is_none_or(|status| run.status.as_str() == status)
        })
        .collect::<Vec<_>>();
    let limit = input.get("limit").and_then(Value::as_u64).unwrap_or(20) as usize;
    Ok(
        json!({ "total": runs.len(), "runs": runs.iter().take(limit).map(run_summary).collect::<Vec<_>>() }),
    )
}

/// A tool result with the value as text and as structured content.
pub fn json_result(value: Value) -> Value {
    let text = value.to_string();
    let structured = if value.is_object() {
        value
    } else {
        json!({ "result": value })
    };
    json!({ "content": [{ "type": "text", "text": text }], "structuredContent": structured })
}

pub fn error_result(error: &AppError) -> Value {
    json!({ "isError": true, "content": [{ "type": "text", "text": json!({ "error": public_error(error) }).to_string() }] })
}

pub fn tool_list() -> Value {
    let tools = tools()
        .iter()
        .map(|tool| {
            json!({
                "name": tool.name,
                "description": tool.description,
                "inputSchema": tool.schema.json_schema(),
                "annotations": {
                    "readOnlyHint": tool.read_only,
                    "destructiveHint": tool.name == "export_asset",
                    "idempotentHint": tool.read_only || IDEMPOTENT.contains(&tool.name),
                    "openWorldHint": false,
                },
            })
        })
        .collect::<Vec<_>>();
    json!({ "tools": tools })
}

/// tools/call: Ok is the CallToolResult, Err a JSON-RPC error (unknown tool).
pub fn call_tool(
    ctx: &ToolContext,
    name: &str,
    arguments: Option<Value>,
) -> Result<Value, RpcError> {
    let Some(tool) = tools().iter().find(|tool| tool.name == name) else {
        return Err(RpcError::new(-32602, format!("Tool {name} not found")));
    };
    let input = match tool
        .schema
        .parse_detailed(arguments.unwrap_or_else(|| json!({})))
    {
        Ok(input) => input,
        Err((issues, partial)) => {
            if let Some(error) = contracts::operation_error(&issues, &partial) {
                return Ok(error_result(&error));
            }
            return Ok(json!({
                "content": [{ "type": "text", "text": format!("Input validation error: Invalid arguments for tool {name}: {}", tool_message(&issues)) }],
                "isError": true,
            }));
        }
    };
    Ok(match (tool.handler)(ctx, input) {
        Ok(value) if tool.raw => value,
        Ok(value) => json_result(value),
        Err(error) => error_result(&error),
    })
}

pub fn initialize_result(requested: Option<&str>) -> Value {
    let version = requested
        .filter(|version| SUPPORTED_PROTOCOL_VERSIONS.contains(version))
        .unwrap_or(LATEST_PROTOCOL_VERSION);
    json!({
        "protocolVersion": version,
        "capabilities": { "tools": { "listChanged": true }, "resources": { "listChanged": true } },
        "serverInfo": { "name": "pixelator", "version": "0.1.0" },
        "instructions": text::INSTRUCTIONS,
    })
}

pub fn resource_list() -> Value {
    json!({ "resources": [
        { "uri": "pixelator://workflow", "name": "artist-workflow", "mimeType": "text/markdown", "description": "Portable Pixel Artist workflow for Codex, Claude and Antigravity" },
        { "uri": ARTIST_GUIDE_URI, "name": "artist-guide", "mimeType": "text/markdown", "description": "Source-backed Pixel Art best practices and visual review checklist for every artist task" },
    ] })
}

pub fn read_resource(uri: &str) -> Result<Value, RpcError> {
    let text = match uri {
        "pixelator://workflow" => WORKFLOW,
        ARTIST_GUIDE_URI => ARTIST_GUIDE_TEXT,
        _ => {
            return Err(RpcError {
                code: -32602,
                message: format!("Resource not found: {uri}"),
                data: Some(json!({ "uri": uri })),
            });
        }
    };
    Ok(json!({ "contents": [{ "uri": uri, "text": text }] }))
}

/// A JSON-RPC error: code, message and optional data.
pub struct RpcError {
    pub code: i64,
    pub message: String,
    pub data: Option<Value>,
}

impl RpcError {
    fn new(code: i64, message: impl Into<String>) -> Self {
        RpcError {
            code,
            message: message.into(),
            data: None,
        }
    }
}

/// One JSON-RPC message of a session. Requests get Some(response); notifications None.
pub fn handle_message(ctx: &ToolContext, message: &Value) -> Option<Value> {
    let method = message.get("method").and_then(Value::as_str)?;
    let id = message.get("id").cloned();
    let params = message.get("params");
    let outcome = match method {
        "initialize" => Ok(initialize_result(
            params
                .and_then(|params| params.get("protocolVersion"))
                .and_then(Value::as_str),
        )),
        "ping" => Ok(json!({})),
        "tools/list" => Ok(tool_list()),
        "tools/call" => {
            let name = params
                .and_then(|params| params.get("name"))
                .and_then(Value::as_str)
                .unwrap_or("");
            call_tool(
                ctx,
                name,
                params.and_then(|params| params.get("arguments")).cloned(),
            )
        }
        "resources/list" => Ok(resource_list()),
        "resources/templates/list" => Ok(json!({ "resourceTemplates": [] })),
        "resources/read" => read_resource(
            params
                .and_then(|params| params.get("uri"))
                .and_then(Value::as_str)
                .unwrap_or(""),
        ),
        _ if id.is_none() => return None,
        _ => Err(RpcError::new(-32601, "Method not found")),
    };
    let id = id?;
    Some(match outcome {
        Ok(result) => {
            let mut out = Map::new();
            out.insert("result".into(), result);
            out.insert("jsonrpc".into(), json!("2.0"));
            out.insert("id".into(), id);
            Value::Object(out)
        }
        Err(error) => {
            let mut body = json!({ "code": error.code, "message": error.message });
            if let Some(data) = error.data {
                body["data"] = data;
            }
            json!({ "jsonrpc": "2.0", "id": id, "error": body })
        }
    })
}
