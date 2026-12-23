//! Everything that renders or writes images and files: the MCP tools import_png, inspect_asset, inspect_assets and
//! export_asset, and the editor's routes for PNGs, thumbnails, downloads, contact sheets and PNG import.
use std::fs;
use std::path::{Path, PathBuf};

use axum::body::Bytes;
use axum::extract::{Path as UrlPath, RawQuery, State};
use axum::http::{HeaderMap, HeaderValue, header};
use base64::Engine as _;
use base64::alphabet;
use base64::engine::{DecodePaddingMode, GeneralPurpose, GeneralPurposeConfig};
use pixelator_engine::AppError;
use pixelator_engine::types::*;
use pixelator_render::export_encode::encode_export;
use pixelator_render::export_layout::{Onion, SheetOptions, frames_for, sheet_layout};
use pixelator_render::export_plan::{
    ExportContent, ExportFormat, ExportKey, ExportNaming, ExportOptions, ExportPlace,
    ExportRequest, ExportSubject, TilesetTarget, export_file, plan_export,
};
use pixelator_render::images::{
    PngImportOptions, PreviewImage, document_from_png, render_png, render_terrain_preview,
    render_thumbnail, render_tile_sheet, render_wrap_preview,
};
use pixelator_render::inspect::{
    ContactSheetOptions, InspectMode, InspectionOptions, MAX_INSPECT_PIXELS, Origin, VISION_EDGE,
    default_zoom, render_comparison, render_contact_sheet, render_inspection, shrunk_by_vision,
    view_document,
};
use serde_json::{Map, Value, json};

use crate::contracts::{self, asset_type};
use crate::mcp::{
    ARTIST_GUIDE_URI, ARTIST_GUIDE_VERSION, ToolContext, opt_str, revision_summary, str_of,
};
use crate::schema::{self, enumeration, int, object, string};
use crate::server::{ApiError, AppState, query_object};
use crate::store::{Store, internal, invalid_input};

type Shared = std::sync::Arc<AppState>;
type ApiResult = Result<axum::response::Response, ApiError>;

const MAX_IMPORT_BYTES: u64 = 16 * 1024 * 1024;

/// Node's path.isAbsolute: on Windows a drive with a separator or a leading separator, elsewhere a leading slash.
fn is_absolute(path: &str) -> bool {
    if cfg!(windows) {
        let bytes = path.as_bytes();
        path.starts_with('/')
            || path.starts_with('\\')
            || (bytes.len() >= 3
                && bytes[0].is_ascii_alphabetic()
                && bytes[1] == b':'
                && (bytes[2] == b'/' || bytes[2] == b'\\'))
    } else {
        path.starts_with('/')
    }
}

/// Node's path.resolve for an absolute path: separators and dot segments normalized.
fn resolve(path: &str) -> PathBuf {
    std::path::absolute(path).unwrap_or_else(|_| PathBuf::from(path))
}

fn int_of(input: &Value, key: &str) -> Option<i64> {
    input.get(key).and_then(Value::as_i64)
}

fn base64_png(bytes: &[u8]) -> String {
    base64::engine::general_purpose::STANDARD.encode(bytes)
}

/// The file behind base64 text, which may carry a data URL prefix, line breaks and no padding. Unreadable text gives an
/// empty file, which the import refuses with PNG_REQUIRED.
fn png_from_base64(text: &str) -> Vec<u8> {
    const BASE64: GeneralPurpose = GeneralPurpose::new(
        &alphabet::STANDARD,
        GeneralPurposeConfig::new().with_decode_padding_mode(DecodePaddingMode::Indifferent),
    );
    let text = text.strip_prefix("data:image/png;base64,").unwrap_or(text);
    let text: String = text.split_whitespace().collect();
    BASE64.decode(text).unwrap_or_default()
}

fn image_content(png: &[u8]) -> Value {
    json!({ "type": "image", "data": base64_png(png), "mimeType": "image/png" })
}

fn rich_result(images: &[&[u8]], summary: Value) -> Value {
    let mut content = images
        .iter()
        .map(|png| image_content(png))
        .collect::<Vec<_>>();
    content.push(json!({ "type": "text", "text": summary.to_string() }));
    json!({ "content": content, "structuredContent": summary })
}

fn insert_all(target: &mut Map<String, Value>, source: Value) {
    if let Value::Object(map) = source {
        target.extend(map);
    }
}

pub fn import_png(ctx: &ToolContext, input: Value) -> Result<Value, AppError> {
    let path = opt_str(&input, "path");
    let encoded = opt_str(&input, "pngBase64");
    if path.is_none() == encoded.is_none() {
        return Err(AppError::new(
            "INVALID_INPUT",
            "Give either path or pngBase64.",
        ));
    }
    let png = match path {
        Some(path) => {
            if !is_absolute(path) || !path.to_ascii_lowercase().ends_with(".png") {
                return Err(AppError::new(
                    "INVALID_PATH",
                    "path must be an absolute path to a .png file.",
                ));
            }
            let metadata = std::fs::metadata(path)
                .ok()
                .filter(|metadata| metadata.is_file());
            let Some(metadata) = metadata else {
                return Err(AppError::with_status(
                    "NOT_FOUND",
                    "No PNG file exists at this path.",
                    404,
                ));
            };
            if metadata.len() > MAX_IMPORT_BYTES {
                return Err(AppError::new(
                    "PNG_SIZE",
                    "The PNG file is larger than 16 MB.",
                ));
            }
            std::fs::read(path)
                .map_err(|_| AppError::new("PNG_UNREADABLE", "The PNG file could not be read."))?
        }
        None => png_from_base64(encoded.unwrap_or("")),
    };
    let project = ctx.store.get_project(str_of(&input, "projectId"))?;
    let kind: AssetType = serde_json::from_value(input["type"].clone()).map_err(internal)?;
    let options = PngImportOptions {
        frame_width: int_of(&input, "frameWidth"),
        frame_height: int_of(&input, "frameHeight"),
        frame_count: int_of(&input, "frameCount"),
        duration_ms: int_of(&input, "durationMs"),
        ..PngImportOptions::new(kind)
    };
    let document = document_from_png(
        &png,
        project.style.max_colors,
        project.style.palette_locked,
        &options,
    )?;
    let mut asset_input =
        json!({ "projectId": input["projectId"], "name": input["name"], "type": input["type"] });
    for key in ["tags", "runId"] {
        if let Some(value) = input.get(key) {
            asset_input[key] = value.clone();
        }
    }
    Ok(crate::mcp::detail_summary(
        &ctx.store.import_document(asset_input, document)?,
        false,
    ))
}

fn inspection_note() -> Value {
    json!({ "recorded": false, "reason": "Detail views (rect, layerIds), comparisons (compareRevision), terrain previews and the silhouette and values modes are aids. Inspect the frames in full to record them for review and completion." })
}

/// A note for images that common vision clients shrink, which blurs their pixel grid.
fn size_note(sizes: &[(i64, i64)], advice: &str) -> Option<String> {
    let (width, height) = sizes
        .iter()
        .copied()
        .find(|&(width, height)| shrunk_by_vision(width, height))?;
    Some(format!(
        "An image is {width}×{height} px. Many vision clients shrink images above about {VISION_EDGE} px on the long edge or about 1.2 megapixels (1092×1092), which blurs pixels. {advice}"
    ))
}

pub fn inspect_asset(ctx: &ToolContext, input: Value) -> Result<Value, AppError> {
    let store = ctx.store;
    let asset_id = str_of(&input, "assetId");
    let revision = store.get_revision(asset_id, opt_str(&input, "revisionId"))?;
    let document = &revision.document;
    let asset = store.get_asset(asset_id)?.asset;
    let background_input = opt_str(&input, "background");
    let mode_text = opt_str(&input, "mode");
    let preview_input = opt_str(&input, "preview");
    // Clients flatten real transparency to white or black, which hides light or dark edges; without a choice the views
    // paint a known background, one that the mode's own colors cannot be mistaken for.
    let chosen = match background_input {
        Some(background) => background,
        None if preview_input.is_some() => "#808080",
        None if mode_text == Some("silhouette") => "#FFFFFF",
        None if mode_text == Some("values") => "#FF00FF",
        None => "checker",
    };
    // A flat color is painted by the renderers, which also keep the gutter color away from it; the checkerboard is an
    // overlay of frame and sheet views.
    let flat = (!matches!(chosen, "checker" | "none")).then(|| chosen.to_uppercase());
    let background = json!({ "background": flat.as_deref().unwrap_or(chosen) });
    let rect: Option<Rect> = input
        .get("rect")
        .map(|rect| serde_json::from_value(rect.clone()))
        .transpose()
        .map_err(internal)?;
    let layer_ids: Option<Vec<String>> = input
        .get("layerIds")
        .map(|ids| serde_json::from_value(ids.clone()))
        .transpose()
        .map_err(internal)?;
    let mode = match mode_text {
        Some("silhouette") => InspectMode::Silhouette,
        Some("values") => InspectMode::Values,
        _ => InspectMode::Color,
    };
    let compare_revision = opt_str(&input, "compareRevision");
    if compare_revision.is_some()
        && (preview_input.is_some() || mode != InspectMode::Color || input.get("onion").is_some())
    {
        return Err(AppError::new(
            "INVALID_VIEW",
            "compareRevision cannot be combined with preview, mode or onion.",
        ));
    }
    let detail = rect.is_some()
        || layer_ids.is_some()
        || mode != InspectMode::Color
        || compare_revision.is_some()
        || preview_input == Some("terrain");
    let view = if rect.is_some() || layer_ids.is_some() {
        view_document(document, rect, layer_ids.as_deref())?
    } else {
        document.clone()
    };
    let run_id = opt_str(&input, "runId");
    let record = |frame_ids: &[String]| -> Result<Value, AppError> {
        let Some(run_id) = run_id else {
            return Ok(json!({}));
        };
        if detail {
            return Ok(json!({ "inspection": inspection_note() }));
        }
        let seen = store.inspected(run_id, asset_id, &revision.id, Some(frame_ids))?;
        Ok(
            json!({ "inspection": { "recorded": true, "inspectedFrameIds": seen.inspected_frame_ids, "missingFrameIds": seen.missing_frame_ids } }),
        )
    };
    let sized = |sizes: &[(i64, i64)]| -> Value {
        match size_note(
            sizes,
            "Use rect, fewer frames or columns, or a smaller scale.",
        ) {
            Some(note) => json!({ "notes": [note] }),
            None => json!({}),
        }
    };
    let mut base = revision_summary(&revision, false)
        .as_object()
        .cloned()
        .unwrap_or_default();
    base.insert(
        "asset".into(),
        json!({ "id": asset.id, "name": asset.name, "type": asset.kind, "style": asset.style }),
    );
    base.insert(
        "artistGuide".into(),
        json!({ "version": ARTIST_GUIDE_VERSION, "uri": ARTIST_GUIDE_URI }),
    );
    let mut shown = Map::new();
    if let Some(rect) = &rect {
        shown.insert("rect".into(), json!(rect));
    }
    if let Some(layer_ids) = &layer_ids {
        shown.insert("layerIds".into(), json!(layer_ids));
    }
    let scales_input: Option<Vec<i64>> = input
        .get("scales")
        .and_then(Value::as_array)
        .map(|items| items.iter().filter_map(Value::as_i64).collect());
    let scale_input = int_of(&input, "scale");
    if let Some(preview) = preview_input {
        if mode_text.is_some() || input.get("grid").is_some() || background_input == Some("checker")
        {
            return Err(AppError::new(
                "INVALID_VIEW",
                "preview cannot be combined with mode, grid or a checker background; it takes a #RRGGBB background.",
            ));
        }
        if preview != "wrap" && (rect.is_some() || layer_ids.is_some()) {
            return Err(AppError::new(
                "INVALID_VIEW",
                "Only the wrap preview accepts rect and layerIds.",
            ));
        }
        let frame_id = opt_str(&input, "frameId")
            .map(str::to_string)
            .unwrap_or_else(|| document.frames[0].id.clone());
        let terrain = int_of(&input, "terrain").unwrap_or(1);
        let render = |scale: i64| -> Result<PreviewImage, AppError> {
            match preview {
                "wrap" => render_wrap_preview(&view, scale, Some(&frame_id), flat.as_deref()),
                "tiles" => render_tile_sheet(document, scale, Some(&frame_id), flat.as_deref()),
                _ => render_terrain_preview(
                    document,
                    terrain,
                    scale,
                    Some(&frame_id),
                    flat.as_deref(),
                ),
            }
        };
        let native = render(1)?;
        let scales = scales_input.unwrap_or_else(|| {
            vec![scale_input.unwrap_or_else(|| default_zoom(native.width, native.height))]
        });
        if scales
            .iter()
            .any(|scale| native.width * scale * native.height * scale > MAX_INSPECT_PIXELS)
        {
            return Err(AppError::new(
                "RENDER_SIZE",
                "The inspection image would be too large. Choose a smaller zoom.",
            ));
        }
        let mut images = Vec::new();
        for scale in &scales {
            images.push((
                *scale,
                if *scale == 1 {
                    native.clone()
                } else {
                    render(*scale)?
                },
            ));
        }
        let mut view_out = Map::new();
        view_out.insert("preview".into(), json!(preview));
        view_out.insert("frameId".into(), json!(frame_id));
        view_out.extend(shown.clone());
        if let Some(gutter) = &native.gutter_color {
            view_out.insert("gutterColor".into(), json!(gutter));
        }
        if let Some(map) = &native.map {
            view_out.insert("terrain".into(), json!(terrain));
            view_out.insert("columns".into(), json!(map.columns));
            view_out.insert("rows".into(), json!(map.rows));
            view_out.insert("missingCells".into(), json!(map.missing));
        }
        insert_all(&mut view_out, background.clone());
        let mut summary = base.clone();
        summary.insert("scale".into(), json!(images[0].0));
        summary.insert("imageWidth".into(), json!(images[0].1.width));
        summary.insert("imageHeight".into(), json!(images[0].1.height));
        summary.insert("images".into(), Value::Array(images.iter().map(|(scale, image)| json!({ "scale": scale, "width": image.width, "height": image.height })).collect()));
        summary.insert("view".into(), Value::Object(view_out));
        insert_all(
            &mut summary,
            sized(
                &images
                    .iter()
                    .map(|(_, image)| (image.width, image.height))
                    .collect::<Vec<_>>(),
            ),
        );
        insert_all(&mut summary, record(std::slice::from_ref(&frame_id))?);
        let pngs = images
            .iter()
            .map(|(_, image)| image.png.as_slice())
            .collect::<Vec<_>>();
        return Ok(rich_result(&pngs, Value::Object(summary)));
    }
    let frame_ids: Vec<String> = match (opt_str(&input, "frameId"), input.get("frameIds")) {
        (Some(frame_id), _) => vec![frame_id.to_string()],
        (None, Some(ids)) => serde_json::from_value(ids.clone()).map_err(internal)?,
        (None, None) => frames_for(document, opt_str(&input, "tag"))?,
    };
    let layout = opt_str(&input, "layout").unwrap_or(if frame_ids.len() > 1 {
        "sheet"
    } else {
        "frame"
    });
    if layout == "frame" && frame_ids.len() != 1 {
        return Err(AppError::new(
            "INVALID_LAYOUT",
            "layout frame shows exactly one frame; use layout sheet for several frames.",
        ));
    }
    // Wide frames get fewer columns so that a whole sheet stays within what a vision client shows unshrunk.
    let columns = int_of(&input, "columns").unwrap_or(if layout == "sheet" {
        1.max(
            (frame_ids.len() as i64)
                .min(8)
                .min((VISION_EDGE + 1) / (view.width + 1)),
        )
    } else {
        1
    });
    let gutter = if layout == "sheet" { 1 } else { 0 };
    let sheet = sheet_layout(
        &view,
        &SheetOptions {
            frame_ids: Some(frame_ids.clone()),
            columns: Some(columns),
            gutter: Some(gutter),
            onion: None,
            background: flat.clone(),
        },
    )?;
    let scales = scales_input.unwrap_or_else(|| {
        vec![scale_input.unwrap_or_else(|| default_zoom(sheet.width, sheet.height))]
    });
    if scales
        .iter()
        .any(|scale| sheet.width * scale * sheet.height * scale > MAX_INSPECT_PIXELS)
    {
        return Err(AppError::new(
            "RENDER_SIZE",
            "The inspection image would be too large. Choose a smaller zoom, fewer frames, a frameId or a rect.",
        ));
    }
    let onion = input.get("onion").and_then(|onion| {
        let before = onion.get("before").and_then(Value::as_i64);
        let after = onion.get("after").and_then(Value::as_i64);
        (before.unwrap_or(0) != 0 || after.unwrap_or(0) != 0).then_some(Onion { before, after })
    });
    let origin = Origin {
        x: rect.map_or(0, |rect| rect.x),
        y: rect.map_or(0, |rect| rect.y),
    };
    // The earlier revision seen through the same region and layers; layers it did not have yet show nothing.
    let earlier = match compare_revision {
        Some(id) => {
            let earlier = store.get_revision(asset_id, Some(id))?;
            let old = &earlier.document;
            if old.width != document.width || old.height != document.height {
                return Err(AppError::new(
                    "INVALID_VIEW",
                    format!(
                        "Revision {id} is {}×{}; compareRevision needs a revision with this canvas size ({}×{}).",
                        old.width, old.height, document.width, document.height
                    ),
                ));
            }
            let known = layer_ids.as_ref().map(|ids| {
                ids.iter()
                    .filter(|id| old.layer(id).is_some())
                    .cloned()
                    .collect::<Vec<_>>()
            });
            Some((
                earlier.id.clone(),
                view_document(old, rect, known.as_deref())?,
            ))
        }
        None => None,
    };
    let mut images = Vec::new();
    let mut changes = None;
    for scale in &scales {
        let options = InspectionOptions {
            onion,
            mode: Some(mode),
            background: Some(chosen.to_string()),
            grid: int_of(&input, "grid"),
            origin: Some(origin),
            ..InspectionOptions::new(frame_ids.clone(), sheet.columns, gutter, *scale)
        };
        match &earlier {
            Some((_, before)) => {
                let (image, report) = render_comparison(&view, before, &options)?;
                changes = Some(report);
                images.push((*scale, image));
            }
            None => images.push((*scale, render_inspection(&view, &options)?)),
        }
    }
    let mut view_out = Map::new();
    view_out.insert("layout".into(), json!(layout));
    view_out.insert("frameIds".into(), json!(frame_ids));
    view_out.extend(shown);
    if mode != InspectMode::Color {
        view_out.insert("mode".into(), json!(mode_text));
    }
    insert_all(&mut view_out, background);
    if let (Some((revision_id, _)), Some(report)) = (&earlier, &changes) {
        let bounding_box = report.bounding_box.map(|area| {
            Rect::new(
                area.x + origin.x,
                area.y + origin.y,
                area.width,
                area.height,
            )
        });
        view_out.insert(
            "compare".into(),
            json!({
                "revisionId": revision_id,
                "changedPixels": report.changed_pixels,
                "changedFrameIds": report.changed_frame_ids,
                "boundingBox": bounding_box,
                "erasedColor": report.erased_color,
                "note": "Unchanged pixels are faded toward white, changed pixels show at full strength and pixels erased since that revision in erasedColor. changedPixels counts positions over all shown frames; boundingBox is in canvas pixels.",
            }),
        );
    }
    if layout == "sheet" {
        view_out.insert("columns".into(), json!(sheet.columns));
        view_out.insert("rows".into(), json!(sheet.rows));
        view_out.insert("gutter".into(), json!(sheet.gutter));
        view_out.insert("gutterColor".into(), json!(sheet.gutter_color));
        view_out.insert(
            "cells".into(),
            Value::Array(
                sheet
                    .cells
                    .iter()
                    .map(|cell| json!({ "frameId": cell.frame_id, "column": cell.column, "row": cell.row, "x": cell.x, "y": cell.y, "durationMs": cell.duration_ms }))
                    .collect(),
            ),
        );
    }
    if let Some(onion) = &onion {
        view_out.insert("onion".into(), json!({ "before": onion.before.unwrap_or(0), "after": onion.after.unwrap_or(0), "note": "Blue tints show previous frames, red tints next frames." }));
    }
    if let Some(grid) = &images[0].1.grid {
        view_out.insert(
            "grid".into(),
            json!({
                "spacing": grid.spacing,
                "color": grid.color,
                "note": "A ruler label names the canvas pixel that starts at its tick; grid lines mark the left and top edge of every pixel whose coordinate is a multiple of the spacing. In each image, canvas pixel (x, y) of a frame starts at margin.left + (x - originX) * scale, margin.top + (y - originY) * scale.",
                "originX": origin.x,
                "originY": origin.y,
            }),
        );
    }
    let mut summary = base;
    summary.insert("scale".into(), json!(images[0].0));
    summary.insert("imageWidth".into(), json!(images[0].1.width));
    summary.insert("imageHeight".into(), json!(images[0].1.height));
    summary.insert(
        "images".into(),
        Value::Array(
            images
                .iter()
                .map(|(scale, image)| {
                    let mut out =
                        json!({ "scale": scale, "width": image.width, "height": image.height });
                    if image.grid.is_some() {
                        out["margin"] =
                            json!({ "left": image.margin.left, "top": image.margin.top });
                    }
                    out
                })
                .collect(),
        ),
    );
    summary.insert("view".into(), Value::Object(view_out));
    insert_all(
        &mut summary,
        sized(
            &images
                .iter()
                .map(|(_, image)| (image.width, image.height))
                .collect::<Vec<_>>(),
        ),
    );
    insert_all(&mut summary, record(&frame_ids)?);
    let pngs = images
        .iter()
        .map(|(_, image)| image.png.as_slice())
        .collect::<Vec<_>>();
    Ok(rich_result(&pngs, Value::Object(summary)))
}

pub fn inspect_assets(ctx: &ToolContext, input: Value) -> Result<Value, AppError> {
    let store = ctx.store;
    let asset_ids = input.get("assetIds").and_then(Value::as_array);
    let project_id = opt_str(&input, "projectId");
    if asset_ids.is_none() == project_id.is_none() {
        return Err(AppError::new(
            "INVALID_INPUT",
            "Give either assetIds or projectId.",
        ));
    }
    let found = match asset_ids {
        Some(ids) => ids
            .iter()
            .filter_map(Value::as_str)
            .map(|id| store.get_asset(id))
            .collect::<Result<Vec<_>, _>>()?,
        None => store
            .list_assets(
                project_id.unwrap_or(""),
                opt_str(&input, "q"),
                opt_str(&input, "type"),
            )?
            .iter()
            .take(32)
            .map(|asset| store.get_asset(&asset.id))
            .collect::<Result<Vec<_>, _>>()?,
    };
    if found.is_empty() {
        return Err(AppError::new("ASSET_REQUIRED", "No asset matches."));
    }
    let largest = found
        .iter()
        .map(|detail| {
            detail
                .revision
                .document
                .width
                .max(detail.revision.document.height)
        })
        .max()
        .unwrap_or(1);
    let scale = int_of(&input, "scale").unwrap_or_else(|| 1.max(8.min(160 / largest.max(1))));
    let documents = found
        .iter()
        .map(|detail| &detail.revision.document)
        .collect::<Vec<_>>();
    let background = opt_str(&input, "background");
    let sheet = render_contact_sheet(
        &documents,
        &ContactSheetOptions {
            scale,
            background: background.map(str::to_string),
            max_width: None,
        },
    )?;
    let mut summary = json!({
        "scale": scale,
        "imageWidth": sheet.width,
        "imageHeight": sheet.height,
        "background": background.unwrap_or("checker"),
        "assets": found.iter().zip(&sheet.cells).map(|(detail, cell)| json!({
            "label": cell.label,
            "assetId": detail.asset.id,
            "name": detail.asset.name,
            "type": detail.asset.kind,
            "revisionId": detail.revision.id,
            "width": detail.revision.document.width,
            "height": detail.revision.document.height,
            "frames": detail.revision.document.frames.len(),
            "colorCount": detail.revision.validation.color_count,
            "x": cell.x,
            "y": cell.y,
        })).collect::<Vec<_>>(),
    });
    if let Some(note) = size_note(
        &[(sheet.width, sheet.height)],
        "Use a smaller scale or fewer assets.",
    ) {
        summary["notes"] = json!([note]);
    }
    Ok(rich_result(&[&sheet.png], summary))
}

fn export_options(input: &Value) -> ExportOptions {
    ExportOptions {
        frame_id: opt_str(input, "frameId").map(str::to_string),
        tag: opt_str(input, "tag").map(str::to_string),
        columns: int_of(input, "columns"),
        scale: int_of(input, "scale"),
        extrude: int_of(input, "extrude"),
        spacing: int_of(input, "spacing"),
        pixels_per_unit: int_of(input, "pixelsPerUnit"),
    }
}

/// The bytes of one export file: images and GIFs encoded, data as indented JSON, the project compact because it lists
/// every pixel of every revision.
fn file_bytes(store: &Store, asset_id: &str, content: &ExportContent) -> Result<Vec<u8>, AppError> {
    Ok(match content {
        ExportContent::Image(_) | ExportContent::Gif(_) => encode_export(content)?,
        ExportContent::Text(text) => text.clone().into_bytes(),
        ExportContent::Data(value) => format!("{value:#}").into_bytes(),
        ExportContent::Project => {
            serde_json::to_vec(&store.export_asset(asset_id)?).map_err(internal)?
        }
    })
}

// All files are staged on the destination volume. Keep originals until the last rename succeeds.
struct PendingFile {
    target: PathBuf,
    staged: PathBuf,
    backup: PathBuf,
}

fn publish(files: &[PendingFile]) -> std::io::Result<()> {
    let mut undo = Vec::new();
    let result = (|| {
        for file in files {
            let backup = match fs::symlink_metadata(&file.target) {
                Ok(metadata) => {
                    if !metadata.is_file() || metadata.permissions().readonly() {
                        return Err(std::io::Error::new(
                            std::io::ErrorKind::PermissionDenied,
                            "Export target is not a writable file.",
                        ));
                    }
                    fs::rename(&file.target, &file.backup)?;
                    Some(&file.backup)
                }
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
                Err(error) => return Err(error),
            };
            let installed = fs::rename(&file.staged, &file.target);
            if backup.is_some() || installed.is_ok() {
                undo.push((&file.target, backup));
            }
            installed?;
        }
        Ok(())
    })();
    if result.is_err() {
        for (target, backup) in undo.into_iter().rev() {
            let rollback = match backup {
                Some(path) => fs::rename(path, target),
                None => fs::remove_file(target),
            };
            if let Err(error) = rollback
                && error.kind() != std::io::ErrorKind::NotFound
            {
                eprintln!(
                    "Cannot restore {}: {error}. Backup: {backup:?}",
                    target.display()
                );
            }
        }
    }
    result
}

pub fn export_asset(ctx: &ToolContext, input: Value) -> Result<Value, AppError> {
    let detail = ctx.store.get_asset(str_of(&input, "assetId"))?;
    let output_dir = opt_str(&input, "outputDir");
    if let Some(dir) = output_dir
        && !is_absolute(dir)
    {
        return Err(AppError::new(
            "INVALID_PATH",
            "outputDir must be an absolute path.",
        ));
    }
    let options = export_options(&input);
    let (format, targets) = match str_of(&input, "format") {
        "json" => (ExportFormat::Project, None),
        "unity" => (ExportFormat::Unity, None),
        "sheet" => (ExportFormat::Sheet, None),
        "gif" => (ExportFormat::Gif, None),
        "tiled" => (
            ExportFormat::Tileset,
            Some(vec![TilesetTarget::Tsj, TilesetTarget::Tsx]),
        ),
        "godot" => (ExportFormat::Tileset, Some(vec![TilesetTarget::Tres])),
        _ => (ExportFormat::Png, None),
    };
    let request = ExportRequest {
        targets,
        ..ExportRequest::new(format, options.clone())
    };
    let naming = ExportNaming {
        place: Some(if output_dir.is_some() {
            ExportPlace::Folder
        } else {
            ExportPlace::Exports
        }),
        file_name: opt_str(&input, "fileName").map(str::to_string),
    };
    let files = plan_export(ExportSubject::from(&detail), &request, &naming)?;
    let dir = match output_dir {
        Some(dir) => resolve(dir),
        None => ctx.export_dir.to_path_buf(),
    };
    // Links repeat the request; an extrude or spacing of 0 stays out of them.
    let link = ExportOptions {
        extrude: options.extrude.filter(|value| *value != 0),
        spacing: options.spacing.filter(|value| *value != 0),
        ..options
    };
    fs::create_dir_all(&dir).map_err(internal)?;
    let staging = dir.join(format!(".pixelator-{}", uuid::Uuid::new_v4()));
    fs::create_dir(&staging).map_err(internal)?;
    let pending = files
        .iter()
        .enumerate()
        .map(|(i, file)| PendingFile {
            target: dir.join(&file.name),
            staged: staging.join(format!("new-{i}")),
            backup: staging.join(&file.name),
        })
        .collect::<Vec<_>>();
    let result = (|| {
        for (file, path) in files.iter().zip(&pending) {
            let bytes = file_bytes(ctx.store, &detail.asset.id, &file.content()?)?;
            fs::write(&path.staged, bytes).map_err(internal)?;
        }
        publish(&pending).map_err(internal)
    })();
    // Never delete an original if the OS prevented rollback.
    for path in &pending {
        let _ = fs::remove_file(if result.is_ok() {
            &path.backup
        } else {
            &path.staged
        });
    }
    if let Err(error) = fs::remove_dir(&staging) {
        eprintln!("Retained export files at {}: {error}", staging.display());
    }
    result?;
    let written = files
        .iter()
        .zip(&pending)
        .map(|(file, path)| {
            let mut entry = json!({ "path": path_text(&path.target) });
            if let Some(base_url) = ctx.base_url {
                entry["downloadUrl"] = json!(format!("{base_url}{}", file.url(&link)));
            }
            entry
        })
        .collect::<Vec<_>>();
    let mut out = json!({ "assetId": detail.asset.id, "revisionId": detail.revision.id });
    if let (Value::Object(out), Value::Object(first)) = (&mut out, &written[0]) {
        out.extend(first.clone());
    }
    out["files"] = json!(written);
    Ok(out)
}

fn path_text(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

// ---- Routes of the editor

fn query_number(query: &Value, key: &str) -> Option<f64> {
    match query.get(key) {
        Some(Value::String(text)) if !text.is_empty() => Some(schema::js_number_from_str(text)),
        Some(Value::Array(_)) => Some(f64::NAN),
        _ => None,
    }
}

/// An image response; a failed rendering keeps the image route's no-cache header, as the TypeScript service set it
/// before rendering.
fn rendered(result: Result<Vec<u8>, AppError>) -> ApiResult {
    match result {
        Ok(png) => Ok(crate::server::png_response(png)),
        Err(error) => {
            let mut response = axum::response::IntoResponse::into_response(ApiError(error));
            response
                .headers_mut()
                .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-cache"));
            Ok(response)
        }
    }
}

pub async fn png_route(
    State(state): State<Shared>,
    UrlPath(id): UrlPath<String>,
    RawQuery(query): RawQuery,
) -> ApiResult {
    let query = query_object(query);
    let result = crate::server::with_store(&state, move |store, _| {
        let revision = store.get_revision(&id, opt_str(&query, "revisionId"))?;
        Ok(render_png(
            &revision.document,
            query_number(&query, "scale").unwrap_or(1.0),
            opt_str(&query, "frameId"),
        ))
    })
    .await?;
    rendered(result)
}

pub async fn thumbnail_route(
    State(state): State<Shared>,
    UrlPath(id): UrlPath<String>,
    RawQuery(query): RawQuery,
) -> ApiResult {
    let query = schema::object(vec![("revisionId", string().min(1).max(100).optional())])
        .parse(query_object(query))
        .map_err(|issues| invalid_input(&issues))?;
    let result = crate::server::with_store(&state, move |store, _| {
        let revision = store.get_revision(&id, opt_str(&query, "revisionId"))?;
        Ok(render_thumbnail(&revision.document, 96.0))
    })
    .await?;
    rendered(result)
}

fn export_query() -> schema::Schema {
    object(vec![
        ("revisionId", contracts::id().optional()),
        ("assetName", contracts::name().optional()),
        (
            "format",
            enumeration(&[
                "png",
                "json",
                "unity",
                "sheet",
                "sheet-json",
                "gif",
                "gpl",
                "hex",
                "pal",
                "tileset",
                "tsj",
                "tsx",
                "tres",
            ])
            .default_value("png"),
        ),
        ("frameId", string().min(1).max(100).optional()),
        ("tag", string().min(1).max(160).optional()),
        ("columns", int().min(1).max(64).coerce().optional()),
        ("scale", int().min(1).max(16).coerce().optional()),
        ("extrude", int().min(0).max(4).coerce().optional()),
        ("spacing", int().min(0).max(8).coerce().optional()),
        ("pixelsPerUnit", int().min(1).max(4096).coerce().optional()),
    ])
}

pub async fn export_route(
    State(state): State<Shared>,
    UrlPath(id): UrlPath<String>,
    RawQuery(query): RawQuery,
) -> ApiResult {
    let query = export_query()
        .parse(query_object(query))
        .map_err(|issues| invalid_input(&issues))?;
    let (name, mime, bytes) = crate::server::with_store(&state, move |store, _| {
        let asset = store.asset_metadata(&id)?;
        let revision_id = opt_str(&query, "revisionId").unwrap_or(&asset.head_revision_id);
        let key = ExportKey::parse(str_of(&query, "format")).unwrap_or(ExportKey::Png);
        // Project archives include mutable history. A changed name would also break file references.
        if (key == ExportKey::Json && revision_id != asset.head_revision_id)
            || opt_str(&query, "assetName").is_some_and(|name| name != asset.name)
        {
            return Err(AppError::with_status(
                "REVISION_CONFLICT",
                "The asset has changed. Start a new export.",
                409,
            ));
        }
        let revision = store.get_revision(&id, Some(revision_id))?;
        let subject = ExportSubject::new(&id, &asset.name, &revision.id, &revision.document);
        // A missing tile grid fails while planning, before the download is named; frame and tag errors come after the name.
        let file = export_file(subject, key, &export_options(&query))?;
        let bytes = file
            .content()
            .and_then(|content| file_bytes(store, &id, &content));
        Ok((file.name.clone(), file.mime, bytes))
    })
    .await?;
    let disposition = HeaderValue::from_str(&format!("attachment; filename=\"{name}\"")).ok();
    // Fastify sends serialized JSON with a charset unless the type names one.
    let mime = if mime.contains("json") && !mime.contains("charset") {
        format!("{mime}; charset=utf-8")
    } else {
        mime.to_string()
    };
    let mut response = match bytes {
        Ok(bytes) => crate::server::bytes_response(&mime, bytes),
        Err(error) => axum::response::IntoResponse::into_response(ApiError(error)),
    };
    if let Some(value) = disposition {
        response
            .headers_mut()
            .insert(header::CONTENT_DISPOSITION, value);
    }
    Ok(response)
}

/// All assets of a project side by side, e.g. to compare two benchmark runs by eye.
pub async fn contact_sheet_route(
    State(state): State<Shared>,
    UrlPath(id): UrlPath<String>,
    RawQuery(query): RawQuery,
) -> ApiResult {
    let schema = object(vec![
        ("scale", int().min(1).max(32).coerce().optional()),
        ("background", crate::mcp::background_input().optional()),
        ("q", string().max(300).optional()),
        ("type", asset_type().optional()),
    ]);
    let query = schema
        .parse(query_object(query))
        .map_err(|issues| invalid_input(&issues))?;
    let result = crate::server::with_store(&state, move |store, _| {
        let mut assets = store.list_assets(&id, opt_str(&query, "q"), opt_str(&query, "type"))?;
        assets.truncate(64);
        assets.reverse();
        let documents = assets
            .iter()
            .map(|asset| {
                store
                    .get_asset(&asset.id)
                    .map(|detail| detail.revision.document)
            })
            .collect::<Result<Vec<_>, _>>()?;
        if documents.is_empty() {
            return Err(AppError::new("ASSET_REQUIRED", "No asset matches."));
        }
        let largest = documents
            .iter()
            .map(|document| document.width.max(document.height))
            .max()
            .unwrap_or(1);
        let scale = int_of(&query, "scale").unwrap_or_else(|| 1.max(8.min(160 / largest.max(1))));
        let documents = documents.iter().collect::<Vec<_>>();
        Ok(render_contact_sheet(
            &documents,
            &ContactSheetOptions {
                scale,
                background: opt_str(&query, "background").map(str::to_string),
                max_width: None,
            },
        )
        .map(|sheet| sheet.png))
    })
    .await?;
    rendered(result)
}

pub async fn import_route(
    State(state): State<Shared>,
    headers: HeaderMap,
    body: Bytes,
) -> ApiResult {
    let input = crate::server::body_input(&headers, &body)?;
    let input = contracts::import_png_input()
        .parse(input)
        .map_err(|issues| invalid_input(&issues))?;
    let detail = crate::server::with_store(&state, move |store, _| {
        let project = store.get_project(str_of(&input, "projectId"))?;
        let kind: AssetType = serde_json::from_value(input["type"].clone()).map_err(internal)?;
        let options = PngImportOptions {
            frame_width: int_of(&input, "frameWidth"),
            frame_height: int_of(&input, "frameHeight"),
            frame_count: int_of(&input, "frameCount"),
            duration_ms: int_of(&input, "durationMs"),
            ..PngImportOptions::new(kind)
        };
        let document = document_from_png(&png_from_base64(str_of(&input, "pngBase64")), project.style.max_colors, project.style.palette_locked, &options)?;
        store.import_document(json!({ "projectId": input["projectId"], "name": input["name"], "type": input["type"] }), document)
    })
    .await?;
    crate::server::json_ok(&detail)
}
