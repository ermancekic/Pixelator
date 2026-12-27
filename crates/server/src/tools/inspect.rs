//! inspect_asset and inspect_assets: the images an agent judges its work by.
use std::borrow::Cow;

use pixelator_engine::AppError;
use pixelator_engine::rules::{MAX_FRAMES, MAX_LAYERS};
use pixelator_engine::tiles::MAX_TERRAINS;
use pixelator_engine::types::*;
use pixelator_render::export_layout::{Onion, SheetOptions, frames_for, sheet_layout};
use pixelator_render::images::{
    MAX_ZOOM, render_terrain_preview, render_tile_sheet, render_wrap_preview,
};
use pixelator_render::inspect::{
    ContactSheet, ContactSheetOptions, InspectMode, InspectionImage, InspectionOptions,
    MAX_INSPECT_PIXELS, Margin, Origin, VISION_EDGE, default_zoom, render_comparison,
    render_contact_sheet, render_inspection, shrunk_by_vision, view_document,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::assets::revision_summary;
use super::{Images, ToolContext};
use crate::contracts::{asset_type, id, input, rect, rgb, search, tag_name};
use crate::guide::artist_guide_reference;
use crate::schema::{Schema, choice, int, list, literal, object, union};
use crate::store::ApplyResult;

/// Zoom factors of one call.
pub const MAX_SCALES: usize = 3;
/// Assets of a project that inspect_assets shows.
const MAX_COMPARED: usize = 32;
/// Canvas pixels around a change that show how it fits in.
const CHANGE_MARGIN: i64 = 4;

#[derive(Clone, Copy, Debug, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
enum Preview {
    Tiles,
    Wrap,
    Terrain,
}

#[derive(Clone, Copy, Debug, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
enum Layout {
    Frame,
    Sheet,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InspectInput {
    asset_id: String,
    preview: Option<Preview>,
    terrain: Option<i64>,
    revision_id: Option<String>,
    run_id: Option<String>,
    scale: Option<i64>,
    scales: Option<Vec<i64>>,
    frame_id: Option<String>,
    frame_ids: Option<Vec<String>>,
    tag: Option<String>,
    layout: Option<Layout>,
    columns: Option<i64>,
    onion: Option<Onion>,
    rect: Option<Rect>,
    layer_ids: Option<Vec<String>>,
    mode: Option<InspectMode>,
    background: Option<String>,
    compare_revision: Option<String>,
    grid: Option<i64>,
}

/// What lies behind the assets of a contact sheet.
pub fn contact_background() -> Schema {
    union(vec![literal("checker"), rgb()])
}

fn zoom() -> Schema {
    int(1..=MAX_ZOOM)
}

input!(InspectInput, {
    let onion = object(vec![
        ("before", int(0..=3).optional()),
        ("after", int(0..=3).optional()),
    ]);
    object(vec![
        ("assetId", id()),
        ("preview", choice(["tiles", "wrap", "terrain"]).optional()),
        ("terrain", int(1..=MAX_TERRAINS as i64).optional()),
        ("revisionId", id().optional()),
        ("runId", id().optional().describe("Records the frames shown in full for record_review and finish_run. Inspections of the same revision add up.")),
        ("scale", zoom().optional()),
        ("scales", list(zoom(), 1..=MAX_SCALES).optional().describe("Up to three integer zoom factors in one call, e.g. [1, 8].")),
        ("frameId", id().optional()),
        ("frameIds", list(id(), 1..=MAX_FRAMES).optional()),
        ("tag", tag_name().optional()),
        ("layout", choice(["frame", "sheet"]).optional()),
        ("columns", int(1..=MAX_FRAMES as i64).optional()),
        ("onion", onion.optional()),
        ("rect", rect().optional().describe("Show only this canvas region, to zoom into a detail at a high scale. A detail view; it is not recorded as inspection.")),
        ("layerIds", list(id(), 1..=MAX_LAYERS).optional().describe("Show only these layers, hidden ones included. A detail view like rect.")),
        (
            "mode",
            choice(["color", "silhouette", "values"])
                .optional()
                .describe("silhouette paints every opaque pixel black on white to judge the shape alone; values shows brightness only, to judge contrast between neighboring materials. Both are aids and are not recorded as inspection."),
        ),
        (
            "background",
            union(vec![literal("checker"), literal("none"), rgb()])
                .optional()
                .describe(r#"What shows behind transparent pixels: a flat #RRGGBB color, ideally the game background, "checker", or "none" for real transparency (clients then flatten it unpredictably). Default: checker; white in silhouette mode, magenta in values mode, #808080 for previews."#),
        ),
        (
            "compareRevision",
            id()
                .optional()
                .describe("Show what changed since this earlier revision of the same asset: unchanged pixels faded, changed pixels at full strength, erased pixels in a marker color. To check a local edit; not recorded as inspection."),
        ),
        (
            "grid",
            int(1..=256)
                .optional()
                .describe("Coordinate grid every N canvas pixels with numbered rulers at the top and left, to read exact x/y positions. Lines are drawn from scale 3. Use 8 for a whole sprite, 1 to 4 with rect at a high scale."),
        ),
    ])
});

impl InspectInput {
    /// The color behind transparent pixels, "checker" or "none". Clients flatten real transparency to white or black,
    /// which hides light or dark edges; without a choice the views paint a known background, one that the mode's own
    /// colors cannot be mistaken for.
    fn background(&self) -> String {
        match (&self.background, self.preview, self.mode) {
            (Some(background), ..) if background.starts_with('#') => background.to_uppercase(),
            (Some(background), ..) => background.clone(),
            (None, Some(_), _) => "#808080".into(),
            (None, None, Some(InspectMode::Silhouette)) => "#FFFFFF".into(),
            (None, None, Some(InspectMode::Values)) => "#FF00FF".into(),
            (None, None, _) => "checker".into(),
        }
    }

    fn mode(&self) -> InspectMode {
        self.mode.unwrap_or(InspectMode::Color)
    }

    /// Whether the view shows part of the canvas or some layers only.
    fn cropped(&self) -> bool {
        self.rect.is_some() || self.layer_ids.is_some()
    }

    /// Whether the view is an aid that does not show frames in full.
    fn detail(&self) -> bool {
        self.cropped()
            || self.mode() != InspectMode::Color
            || self.compare_revision.is_some()
            || self.preview == Some(Preview::Terrain)
    }

    /// The zooms to show an image of this native size at.
    fn scales(&self, width: i64, height: i64, advice: &str) -> Result<Vec<i64>, AppError> {
        let scales = self.scales.clone().unwrap_or_else(|| {
            let scale = self.scale.unwrap_or_else(|| default_zoom(width, height));
            vec![scale]
        });
        let too_large = |scale: &i64| width * scale * height * scale > MAX_INSPECT_PIXELS;
        if scales.iter().any(too_large) {
            return Err(AppError::new(
                "RENDER_SIZE",
                format!("The inspection image would be too large. Choose a smaller zoom{advice}."),
            ));
        }
        Ok(scales)
    }
}

/// The document of an inspected revision and what the input shows of it.
struct Source<'a> {
    document: &'a PixelDocument,
    /// The document limited to rect and layerIds.
    view: Cow<'a, PixelDocument>,
    background: String,
}

impl Source<'_> {
    /// The background as the renderers paint it, which also keep the gutter color away from it; they leave real
    /// transparency without one.
    fn flat(&self) -> Option<&str> {
        Some(self.background.as_str()).filter(|background| background.starts_with('#'))
    }
}

struct Zoomed {
    scale: i64,
    width: i64,
    height: i64,
    png: Vec<u8>,
    /// The rulers of a coordinate grid.
    margin: Option<Margin>,
}

/// The images of one call, how they are laid out and which frames they show.
struct Shown {
    images: Vec<Zoomed>,
    view: Value,
    frame_ids: Vec<String>,
}

pub fn inspect_asset(context: &ToolContext, input: InspectInput) -> Result<Images, AppError> {
    let (asset, revision) = {
        let store = context.store();
        let revision = store.get_revision(&input.asset_id, input.revision_id.as_deref())?;
        (store.asset_metadata(&input.asset_id)?, revision)
    };
    let Images {
        pngs,
        summary: shown,
    } = show(context, &input, &revision)?;
    let mut summary = revision_summary(&revision, false);
    summary["asset"] = json!({ "id": asset.id, "name": asset.name, "type": asset.kind, "style": art_direction(&asset.style) });
    summary["artistGuide"] = artist_guide_reference();
    if let (Value::Object(summary), Value::Object(shown)) = (&mut summary, shown) {
        summary.extend(shown);
    }
    Ok(Images { pngs, summary })
}

/// What apply_operations shows of its result.
#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ResultView {
    /// The changed area in the changed frames.
    Changes,
    /// Every frame, like inspect_asset without options.
    Full,
}

/// The images of an applied batch. A run records them when they show frames in full.
pub fn show_result(
    context: &ToolContext,
    result: &ApplyResult,
    view: ResultView,
    run_id: Option<String>,
) -> Result<Images, AppError> {
    let document = &result.revision.document;
    let mut input = InspectInput {
        asset_id: result.asset.id.clone(),
        run_id,
        ..InspectInput::default()
    };
    if let ResultView::Changes = view {
        let mut frame_ids = result.diff.changed_frames.clone();
        frame_ids.retain(|id| document.frame(id).is_some());
        let Some(changed) = result.diff.bounding_box.filter(|_| !frame_ids.is_empty()) else {
            return Ok(Images {
                pngs: Vec::new(),
                summary: json!({ "note": "No remaining frame changed, so there is nothing to show." }),
            });
        };
        input.frame_ids = Some(frame_ids);
        let area = with_margin(changed, document.canvas());
        if area != document.canvas() {
            input.rect = Some(area);
            // A detail is not recorded, which the answer need not repeat for every batch.
            input.run_id = None;
        }
    }
    show(context, &input, &result.revision)
}

/// The area with CHANGE_MARGIN around it, as far as the canvas goes.
fn with_margin(area: Rect, canvas: Rect) -> Rect {
    let (x, y) = (
        (area.x - CHANGE_MARGIN).max(0),
        (area.y - CHANGE_MARGIN).max(0),
    );
    let right = (area.x + area.width + CHANGE_MARGIN).min(canvas.width);
    let bottom = (area.y + area.height + CHANGE_MARGIN).min(canvas.height);
    Rect::new(x, y, right - x, bottom - y)
}

/// The images of a revision and what they show; with a run, frames shown in full are recorded.
fn show(
    context: &ToolContext,
    input: &InspectInput,
    revision: &Revision,
) -> Result<Images, AppError> {
    if input.compare_revision.is_some()
        && (input.preview.is_some() || input.mode() != InspectMode::Color || input.onion.is_some())
    {
        return Err(AppError::new(
            "INVALID_VIEW",
            "compareRevision cannot be combined with preview, mode or onion.",
        ));
    }
    let document = &revision.document;
    let source = Source {
        document,
        view: if input.cropped() {
            Cow::Owned(view_document(
                document,
                input.rect,
                input.layer_ids.as_deref(),
            )?)
        } else {
            Cow::Borrowed(document)
        },
        background: input.background(),
    };
    let shown = match input.preview {
        Some(preview) => render_preview(input, &source, preview)?,
        None => render_frames(context, input, &source)?,
    };

    let mut summary = json!({
        "scale": shown.images[0].scale,
        "imageWidth": shown.images[0].width,
        "imageHeight": shown.images[0].height,
    });
    let images = shown.images.iter().map(|image| {
        let mut out = json!({ "scale": image.scale, "width": image.width, "height": image.height });
        if let Some(margin) = image.margin {
            out["margin"] = json!({ "left": margin.left, "top": margin.top });
        }
        out
    });
    summary["images"] = images.collect();
    summary["view"] = shown.view;
    let mut sizes = shown.images.iter().map(|image| (image.width, image.height));
    if let Some(note) = sizes.find_map(|size| {
        size_note(
            size,
            "Use rect, fewer frames or columns, or a smaller scale.",
        )
    }) {
        summary["notes"] = json!([note]);
    }
    if let Some(run_id) = &input.run_id {
        summary["inspection"] = if input.detail() {
            json!({ "recorded": false, "reason": "Detail views (rect, layerIds), comparisons (compareRevision), terrain previews and the silhouette and values modes are aids. Inspect the frames in full to record them for review and completion." })
        } else {
            // The store refuses this when the asset has changed while the images were made.
            let seen = context.store().inspected(
                run_id,
                &input.asset_id,
                &revision.id,
                Some(&shown.frame_ids),
            )?;
            json!({ "recorded": true, "inspectedFrameIds": seen.inspected_frame_ids, "missingFrameIds": seen.missing_frame_ids })
        };
    }
    Ok(Images {
        pngs: shown.images.into_iter().map(|image| image.png).collect(),
        summary,
    })
}

/// The style to judge an image by. Its colors stay out: they are the palette the asset began with, and the document beside
/// it names the current one.
fn art_direction(style: &ProjectStyle) -> Value {
    json!({
        "preset": style.preset,
        "perspective": style.perspective,
        "lighting": style.lighting,
        "outline": style.outline,
        "theme": style.theme,
        "paletteLocked": style.palette_locked,
    })
}

/// A note for images that common vision clients shrink, which blurs their pixel grid.
fn size_note((width, height): (i64, i64), advice: &str) -> Option<String> {
    shrunk_by_vision(width, height).then(|| {
        format!(
            "An image is {width}×{height} px. Many vision clients shrink images above about {VISION_EDGE} px on the long edge or about 1.2 megapixels (1092×1092), which blurs pixels. {advice}"
        )
    })
}

/// Names the region and the layers a view is limited to.
fn describe_crop(input: &InspectInput, view: &mut Value) {
    if let Some(rect) = &input.rect {
        view["rect"] = json!(rect);
    }
    if let Some(layer_ids) = &input.layer_ids {
        view["layerIds"] = json!(layer_ids);
    }
}

/// One frame shown differently: its tiles apart, repeated to reveal seams, or as a sample map of a terrain.
fn render_preview(
    input: &InspectInput,
    source: &Source,
    preview: Preview,
) -> Result<Shown, AppError> {
    if input.mode.is_some()
        || input.grid.is_some()
        || input.background.as_deref() == Some("checker")
    {
        return Err(AppError::new(
            "INVALID_VIEW",
            "preview cannot be combined with mode, grid or a checker background; it takes a #RRGGBB background.",
        ));
    }
    if preview != Preview::Wrap && input.cropped() {
        return Err(AppError::new(
            "INVALID_VIEW",
            "Only the wrap preview accepts rect and layerIds.",
        ));
    }
    let document = source.document;
    let frame_id = input.frame_id.as_ref().unwrap_or(&document.frames[0].id);
    let terrain = input.terrain.unwrap_or(1);
    let native = match preview {
        Preview::Wrap => render_wrap_preview(&source.view, Some(frame_id), source.flat())?,
        Preview::Tiles => render_tile_sheet(document, Some(frame_id), source.flat())?,
        Preview::Terrain => {
            render_terrain_preview(document, terrain, Some(frame_id), source.flat())?
        }
    };
    let images = input
        .scales(native.width, native.height, "")?
        .into_iter()
        .map(|scale| {
            Ok(Zoomed {
                scale,
                width: native.width * scale,
                height: native.height * scale,
                png: native.png(scale)?,
                margin: None,
            })
        })
        .collect::<Result<_, AppError>>()?;
    let mut view = json!({ "preview": preview, "frameId": frame_id });
    describe_crop(input, &mut view);
    if let Some(gutter) = &native.gutter_color {
        view["gutterColor"] = json!(gutter);
    }
    if let Some(map) = &native.map {
        view["terrain"] = json!(terrain);
        view["columns"] = json!(map.columns);
        view["rows"] = json!(map.rows);
        view["missingCells"] = json!(map.missing);
    }
    view["background"] = json!(source.background);
    Ok(Shown {
        images,
        view,
        frame_ids: vec![frame_id.clone()],
    })
}

/// The same region and layers of an earlier revision; layers it did not have yet show nothing.
fn earlier_view(
    context: &ToolContext,
    input: &InspectInput,
    document: &PixelDocument,
    revision_id: &str,
) -> Result<PixelDocument, AppError> {
    let earlier = context
        .store()
        .get_revision(&input.asset_id, Some(revision_id))?
        .document;
    if (earlier.width, earlier.height) != (document.width, document.height) {
        return Err(AppError::new(
            "INVALID_VIEW",
            format!(
                "Revision {revision_id} is {}×{}; compareRevision needs a revision with this canvas size ({}×{}).",
                earlier.width, earlier.height, document.width, document.height
            ),
        ));
    }
    let known = input.layer_ids.as_ref().map(|ids| {
        ids.iter()
            .filter(|id| earlier.layer(id).is_some())
            .cloned()
            .collect::<Vec<_>>()
    });
    view_document(&earlier, input.rect, known.as_deref())
}

/// Frames in a row or a sheet, as they are or as an aid to judge them.
fn render_frames(
    context: &ToolContext,
    input: &InspectInput,
    source: &Source,
) -> Result<Shown, AppError> {
    let view = source.view.as_ref();
    let frame_ids = match (&input.frame_id, &input.frame_ids) {
        (Some(frame_id), _) => vec![frame_id.clone()],
        (None, Some(frame_ids)) => frame_ids.clone(),
        (None, None) => frames_for(source.document, input.tag.as_deref())?,
    };
    let sheet_layout_chosen = match input.layout {
        Some(layout) => layout == Layout::Sheet,
        None => frame_ids.len() > 1,
    };
    if !sheet_layout_chosen && frame_ids.len() != 1 {
        return Err(AppError::new(
            "INVALID_LAYOUT",
            "layout frame shows exactly one frame; use layout sheet for several frames.",
        ));
    }
    // Wide frames get fewer columns so that a whole sheet stays within what a vision client shows unshrunk.
    let fitting = (VISION_EDGE + 1) / (view.width + 1);
    let columns = input.columns.unwrap_or(if sheet_layout_chosen {
        (frame_ids.len() as i64).min(8).min(fitting).max(1)
    } else {
        1
    });
    let gutter = i64::from(sheet_layout_chosen);
    let sheet = sheet_layout(
        view,
        &SheetOptions {
            frame_ids: Some(frame_ids.clone()),
            columns: Some(columns),
            gutter: Some(gutter),
            onion: None,
            background: source.flat().map(str::to_string),
        },
    )?;
    let scales = input.scales(
        sheet.width,
        sheet.height,
        ", fewer frames, a frameId or a rect",
    )?;
    let onion = input
        .onion
        .filter(|onion| onion.before.unwrap_or(0) != 0 || onion.after.unwrap_or(0) != 0);
    let origin = input.rect.map_or(Origin::default(), |rect| Origin {
        x: rect.x,
        y: rect.y,
    });
    let earlier = match &input.compare_revision {
        Some(id) => Some((id, earlier_view(context, input, source.document, id)?)),
        None => None,
    };

    let mut images = Vec::new();
    let mut grid = None;
    let mut changes = None;
    for scale in scales {
        let options = InspectionOptions {
            onion,
            mode: Some(input.mode()),
            background: Some(source.background.clone()),
            grid: input.grid,
            origin: Some(origin),
            ..InspectionOptions::new(frame_ids.clone(), sheet.columns, gutter, scale)
        };
        let image: InspectionImage = match &earlier {
            Some((id, before)) => {
                let (image, report) = render_comparison(view, before, &options)?;
                changes = Some((id, report));
                image
            }
            None => render_inspection(view, &options)?,
        };
        images.push(Zoomed {
            scale,
            width: image.width,
            height: image.height,
            png: image.png,
            margin: image.grid.is_some().then_some(image.margin),
        });
        grid = image.grid;
    }

    let mut out = json!({
        "layout": if sheet_layout_chosen { Layout::Sheet } else { Layout::Frame },
        "frameIds": frame_ids,
    });
    describe_crop(input, &mut out);
    if input.mode() != InspectMode::Color {
        out["mode"] = json!(input.mode());
    }
    out["background"] = json!(source.background);
    if let Some((revision_id, report)) = changes {
        let bounding_box = report.bounding_box.map(|area| Rect {
            x: area.x + origin.x,
            y: area.y + origin.y,
            ..area
        });
        out["compare"] = json!({
            "revisionId": revision_id,
            "changedPixels": report.changed_pixels,
            "changedFrameIds": report.changed_frame_ids,
            "boundingBox": bounding_box,
            "erasedColor": report.erased_color,
            "note": "Unchanged pixels are faded toward white, changed pixels show at full strength and pixels erased since that revision in erasedColor. changedPixels counts positions over all shown frames; boundingBox is in canvas pixels.",
        });
    }
    if sheet_layout_chosen {
        out["columns"] = json!(sheet.columns);
        out["rows"] = json!(sheet.rows);
        out["gutter"] = json!(sheet.gutter);
        out["gutterColor"] = json!(sheet.gutter_color);
        let cells = sheet.cells.iter().map(|cell| {
            json!({ "frameId": cell.frame_id, "column": cell.column, "row": cell.row, "x": cell.x, "y": cell.y, "durationMs": cell.duration_ms })
        });
        out["cells"] = cells.collect();
    }
    if let Some(onion) = onion {
        out["onion"] = json!({ "before": onion.before.unwrap_or(0), "after": onion.after.unwrap_or(0), "note": "Blue tints show previous frames, red tints next frames." });
    }
    if let Some(grid) = grid {
        out["grid"] = json!({
            "spacing": grid.spacing,
            "color": grid.color,
            "note": "A ruler label names the canvas pixel that starts at its tick; grid lines mark the left and top edge of every pixel whose coordinate is a multiple of the spacing. In each image, canvas pixel (x, y) of a frame starts at margin.left + (x - originX) * scale, margin.top + (y - originY) * scale.",
            "originX": origin.x,
            "originY": origin.y,
        });
    }
    Ok(Shown {
        images,
        view: out,
        frame_ids,
    })
}

/// Assets side by side, zoomed to a readable size unless a scale is given.
pub fn contact_sheet(
    assets: &[AssetDetail],
    scale: Option<i64>,
    background: Option<String>,
) -> Result<(i64, ContactSheet), AppError> {
    let documents: Vec<_> = assets
        .iter()
        .map(|detail| &detail.revision.document)
        .collect();
    let largest = documents
        .iter()
        .map(|document| document.width.max(document.height))
        .max()
        .ok_or_else(|| AppError::new("ASSET_REQUIRED", "No asset matches."))?;
    let scale = scale.unwrap_or_else(|| (160 / largest).clamp(1, 8));
    let options = ContactSheetOptions {
        scale,
        background,
        max_width: None,
    };
    Ok((scale, render_contact_sheet(&documents, &options)?))
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CompareInput {
    asset_ids: Option<Vec<String>>,
    project_id: Option<String>,
    q: Option<String>,
    #[serde(rename = "type")]
    kind: Option<AssetType>,
    scale: Option<i64>,
    background: Option<String>,
}
input!(
    CompareInput,
    object(vec![
        ("assetIds", list(id(), 1..=MAX_COMPARED).optional().describe("Assets to show, in this order.")),
        ("projectId", id().optional().describe("Instead of assetIds: up to 32 assets of a project, newest first, optionally filtered by q and type.")),
        ("q", search().optional()),
        ("type", asset_type().optional()),
        ("scale", zoom().optional()),
        ("background", contact_background().optional().describe(r#""checker" (default) or a flat #RRGGBB color, e.g. the game background."#)),
    ])
);

pub fn inspect_assets(context: &ToolContext, input: CompareInput) -> Result<Images, AppError> {
    let found = {
        let store = context.store();
        let ids = match (input.asset_ids, input.project_id) {
            (Some(ids), None) => ids,
            (None, Some(project_id)) => store
                .list_assets(&project_id, input.q.as_deref(), input.kind)?
                .into_iter()
                .take(MAX_COMPARED)
                .map(|asset| asset.id)
                .collect(),
            _ => {
                return Err(AppError::new(
                    "INVALID_INPUT",
                    "Give either assetIds or projectId.",
                ));
            }
        };
        ids.iter()
            .map(|id| store.get_asset(id))
            .collect::<Result<Vec<_>, _>>()?
    };
    let (scale, sheet) = contact_sheet(&found, input.scale, input.background.clone())?;
    let assets = found.iter().zip(&sheet.cells).map(|(detail, cell)| {
        json!({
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
        })
    });
    let mut summary = json!({
        "scale": scale,
        "imageWidth": sheet.width,
        "imageHeight": sheet.height,
        "background": input.background.as_deref().unwrap_or("checker"),
        "assets": assets.collect::<Value>(),
    });
    let size = (sheet.width, sheet.height);
    if let Some(note) = size_note(size, "Use a smaller scale or fewer assets.") {
        summary["notes"] = json!([note]);
    }
    Ok(Images {
        pngs: vec![sheet.png],
        summary,
    })
}
