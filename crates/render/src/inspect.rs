//! Aids for agents that review an image: detail views, shape and brightness checks, backgrounds, coordinate rulers and
//! contact sheets. None of them changes a document; grid lines, rulers, labels and backgrounds are not asset pixels.
use std::cell::RefCell;

use indexmap::IndexMap;
use pixelator_engine::engine::{composite, render_frame};
use pixelator_engine::errors::{AppError, AppResult};
use pixelator_engine::types::{Pivot, PixelDocument, PixelFrame, PixelLayer, Rect};
use serde::{Deserialize, Serialize};

use crate::export_layout::{Onion, PixelTransform, SheetLayout, SheetOptions, sheet_raster};
use crate::images::enlarge;
use crate::{js, pngjs};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum InspectMode {
    Color,
    Silhouette,
    Values,
}

/// Long edge above which common vision clients shrink an image and blur its pixels.
pub const VISION_EDGE: i64 = 1568;
/// Pixel count above which Claude's vision shrinks an image even with a shorter edge: about 1.15 megapixels, 1092×1092
/// for a square.
pub const VISION_PIXELS: i64 = 1092 * 1092;
/// The long edge the default zoom of an inspection aims for, well inside both limits.
pub const DEFAULT_IMAGE_EDGE: i64 = 1024;

/// Whether common vision clients shrink an image of this size, which blurs its pixel grid.
pub fn shrunk_by_vision(width: i64, height: i64) -> bool {
    width.max(height) > VISION_EDGE || width * height > VISION_PIXELS
}

/// The largest whole zoom from 1 to 16 that keeps an image of this native size within DEFAULT_IMAGE_EDGE.
pub fn default_zoom(width: i64, height: i64) -> i64 {
    (DEFAULT_IMAGE_EDGE / width.max(height).max(1)).clamp(1, 16)
}
pub const MAX_INSPECT_PIXELS: i64 = 4096 * 4096;
const CHECKER: [[u8; 4]; 2] = [[180, 180, 180, 255], [200, 200, 200, 255]];
const CHECKER_SIZE: i64 = 8;
// Cyan reads well as a thin line on most art; the others follow when the palette or the gutter already uses it.
const GRID_CANDIDATES: [&str; 6] = [
    "#00FFFF", "#FF00FF", "#FFFF00", "#00FF00", "#FF8000", "#8000FF",
];
// Magenta marks erased pixels in a comparison unless the art or the view already uses it.
const ERASED_CANDIDATES: [&str; 6] = [
    "#FF00FF", "#00FFFF", "#FFFF00", "#00FF00", "#FF8000", "#8000FF",
];
const INK: [u8; 4] = [0, 0, 0, 255];
const PAPER: [u8; 4] = [255, 255, 255, 255];

/// A copy limited to a region and to some layers, so every renderer can show a detail without knowing about it.
pub fn view_document(
    document: &PixelDocument,
    rect: Option<Rect>,
    layer_ids: Option<&[String]>,
) -> AppResult<PixelDocument> {
    if let Some(missing) =
        layer_ids.and_then(|ids| ids.iter().find(|id| document.layer(id).is_none()))
    {
        return Err(AppError::new(
            "UNKNOWN_LAYER",
            format!("Layer {missing} does not exist."),
        ));
    }
    let layers: Vec<PixelLayer> = document
        .layers
        .iter()
        .map(|layer| match layer_ids {
            Some(ids) => PixelLayer {
                visible: ids.contains(&layer.id),
                ..layer.clone()
            },
            None => layer.clone(),
        })
        .collect();
    let Some(rect) = rect else {
        return Ok(PixelDocument {
            layers,
            ..document.clone()
        });
    };
    // The input schema keeps x and y at 0 or more and sizes at 1 or more; anything else lies outside the canvas too.
    if rect.x + rect.width > document.width
        || rect.y + rect.height > document.height
        || rect.x < 0
        || rect.y < 0
        || rect.width < 1
        || rect.height < 1
    {
        return Err(AppError::new(
            "INVALID_RECT",
            "The area must lie inside the canvas.",
        ));
    }
    let empty = vec![0u8; (rect.width * rect.height) as usize];
    let crop = |pixels: &[u8]| -> AppResult<Vec<u8>> {
        let mut out = Vec::with_capacity(empty.len());
        for y in 0..rect.height {
            let start = ((rect.y + y) * document.width + rect.x) as usize;
            out.extend_from_slice(
                pixels
                    .get(start..start + rect.width as usize)
                    .ok_or_else(crate::internal_error)?,
            );
        }
        Ok(out)
    };
    let clamp = |value: f64, max: i64| value.clamp(0.0, max as f64);
    let frames = document
        .frames
        .iter()
        .map(|frame| {
            // Hidden layers do not reach the image; they share one empty raster instead of being cropped.
            let cels = layers
                .iter()
                .map(|layer| {
                    let pixels = if layer.visible {
                        crop(
                            frame
                                .cels
                                .get(&layer.id)
                                .ok_or_else(crate::internal_error)?,
                        )?
                    } else {
                        empty.clone()
                    };
                    Ok((layer.id.clone(), pixels))
                })
                .collect::<AppResult<IndexMap<String, Vec<u8>>>>()?;
            Ok(PixelFrame {
                id: frame.id.clone(),
                duration_ms: frame.duration_ms,
                cels,
            })
        })
        .collect::<AppResult<Vec<PixelFrame>>>()?;
    Ok(PixelDocument {
        schema_version: document.schema_version,
        width: rect.width,
        height: rect.height,
        palette: document.palette.clone(),
        max_colors: document.max_colors,
        palette_locked: document.palette_locked,
        palette_names: document.palette_names.clone(),
        ramps: document.ramps.clone(),
        layers,
        frames,
        tags: document.tags.clone(),
        pivot: Pivot {
            x: clamp(document.pivot.x - rect.x as f64, rect.width),
            y: clamp(document.pivot.y - rect.y as f64, rect.height),
        },
        tileset: None,
    })
}

fn silhouette(pixels: &mut [u8]) {
    for pixel in pixels.as_chunks_mut::<4>().0 {
        if pixel[3] != 0 {
            pixel[..3].fill(0);
        }
    }
}

/// Perceived brightness (Rec. 601), to compare the contrast of neighboring materials without hue.
fn values(pixels: &mut [u8]) {
    for pixel in pixels.as_chunks_mut::<4>().0 {
        if pixel[3] != 0 {
            let gray = js::round(
                0.299 * pixel[0] as f64 + 0.587 * pixel[1] as f64 + 0.114 * pixel[2] as f64,
            ) as u8;
            pixel[..3].fill(gray);
        }
    }
}

/// Fills transparent pixels with a flat color or a checkerboard in image pixels.
fn paint_background(image: &mut [u8], width: i64, height: i64, background: &str) {
    let flat = (background != "checker").then(|| js::rgba_of(background));
    for y in 0..height {
        for x in 0..width {
            let i = ((y * width + x) * 4) as usize;
            if image[i + 3] == 0 {
                let color =
                    flat.unwrap_or(CHECKER[((x / CHECKER_SIZE + y / CHECKER_SIZE) % 2) as usize]);
                image[i..i + 4].copy_from_slice(&color);
            }
        }
    }
}

// 3×5 digits for rulers and labels, drawn twice as large.
const DIGITS: [&[u8; 15]; 10] = [
    b"111101101101111",
    b"010110010010111",
    b"111001111100111",
    b"111001111001111",
    b"101101111001001",
    b"111100111001111",
    b"111100111101111",
    b"111001010010010",
    b"111101111101111",
    b"111101111001111",
];
const GLYPH: i64 = 2;
const GLYPH_WIDTH: i64 = 3 * GLYPH;
const GLYPH_HEIGHT: i64 = 5 * GLYPH;
const ADVANCE: i64 = GLYPH_WIDTH + GLYPH;

fn text_width(text: &str) -> i64 {
    text.len() as i64 * ADVANCE - GLYPH
}

fn draw_text(
    image: &mut [u8],
    width: i64,
    height: i64,
    text: &str,
    left: i64,
    top: i64,
    color: [u8; 4],
) {
    for (position, digit) in text.chars().enumerate() {
        let Some(glyph) = digit.to_digit(10).map(|digit| DIGITS[digit as usize]) else {
            continue;
        };
        for (i, bit) in glyph.iter().enumerate() {
            if *bit != b'1' {
                continue;
            }
            let i = i as i64;
            for dy in 0..GLYPH {
                for dx in 0..GLYPH {
                    let x = left + position as i64 * ADVANCE + (i % 3) * GLYPH + dx;
                    let y = top + (i / 3) * GLYPH + dy;
                    if x >= 0 && y >= 0 && x < width && y < height {
                        let at = ((y * width + x) * 4) as usize;
                        image[at..at + 4].copy_from_slice(&color);
                    }
                }
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn fill_rect(
    image: &mut [u8],
    width: i64,
    height: i64,
    left: i64,
    top: i64,
    w: i64,
    h: i64,
    color: [u8; 4],
) {
    for y in top.max(0)..height.min(top + h) {
        for x in left.max(0)..width.min(left + w) {
            let at = ((y * width + x) * 4) as usize;
            image[at..at + 4].copy_from_slice(&color);
        }
    }
}

/// Canvas position of a view's top-left pixel.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Origin {
    pub x: i64,
    pub y: i64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InspectionOptions {
    pub frame_ids: Vec<String>,
    pub columns: i64,
    pub gutter: i64,
    pub scale: i64,
    pub onion: Option<Onion>,
    pub mode: Option<InspectMode>,
    pub background: Option<String>,
    pub grid: Option<i64>,
    /// Canvas position of the view's top-left pixel, for ruler labels of a cropped view.
    pub origin: Option<Origin>,
}

impl InspectionOptions {
    pub fn new(frame_ids: Vec<String>, columns: i64, gutter: i64, scale: i64) -> Self {
        Self {
            frame_ids,
            columns,
            gutter,
            scale,
            onion: None,
            mode: None,
            background: None,
            grid: None,
            origin: None,
        }
    }
}

/// Ruler margins in image pixels.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Margin {
    pub left: i64,
    pub top: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GridInfo {
    pub spacing: i64,
    pub color: String,
    pub lines: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InspectionImage {
    pub png: Vec<u8>,
    pub width: i64,
    pub height: i64,
    pub layout: SheetLayout,
    /// Canvas pixel (x, y) of a frame view starts at (left + (x - origin.x) * scale, top + (y - origin.y) * scale).
    pub margin: Margin,
    pub grid: Option<GridInfo>,
}

fn validate_zoom(scale: i64) -> AppResult<()> {
    if !(1..=32).contains(&scale) {
        return Err(AppError::new(
            "RENDER_SIZE",
            "Zoom must be a whole number from 1 to 32.",
        ));
    }
    Ok(())
}

/// What changed in an inspected view since an earlier revision. Positions are view pixels; the frames of a sheet share
/// them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChangeReport {
    pub changed_pixels: i64,
    pub bounding_box: Option<Rect>,
    pub changed_frame_ids: Vec<String>,
    /// The marker color of pixels that were opaque before and are transparent now.
    pub erased_color: String,
}

/// One inspection image: frames in a sheet, optionally as silhouette or brightness, on a background and with a
/// coordinate grid.
pub fn render_inspection(
    document: &PixelDocument,
    options: &InspectionOptions,
) -> AppResult<InspectionImage> {
    render(document, options, None).map(|(image, _)| image)
}

/// An inspection image that shows what changed since `before`, a view of an earlier revision with the same size:
/// unchanged pixels faded toward white, changed pixels at full strength and erased ones in a marker color. Frames
/// missing in `before` count as transparent there.
pub fn render_comparison(
    document: &PixelDocument,
    before: &PixelDocument,
    options: &InspectionOptions,
) -> AppResult<(InspectionImage, ChangeReport)> {
    if before.width != document.width || before.height != document.height {
        return Err(AppError::new(
            "INVALID_VIEW",
            "A comparison needs two views of the same size.",
        ));
    }
    let (image, report) = render(document, options, Some(before))?;
    Ok((image, report.ok_or_else(crate::internal_error)?))
}

/// Faded toward white, so the pixels that changed stand out at full strength.
fn fade(channel: u8) -> u8 {
    ((2 * u32::from(channel) + 3 * 255) / 5) as u8
}

fn render(
    document: &PixelDocument,
    options: &InspectionOptions,
    before: Option<&PixelDocument>,
) -> AppResult<(InspectionImage, Option<ChangeReport>)> {
    let scale = options.scale;
    let origin = options.origin.unwrap_or_default();
    validate_zoom(scale)?;
    // A flat background goes through the sheet renderer, which fills each frame and keeps the gutter color away from it;
    // the checkerboard is laid over the enlarged image.
    let background = options
        .background
        .as_deref()
        .or((options.mode == Some(InspectMode::Silhouette)).then_some("#FFFFFF"));
    let flat = background.filter(|background| *background != "checker");
    let sheet_options = SheetOptions {
        frame_ids: Some(options.frame_ids.clone()),
        columns: Some(options.columns),
        gutter: Some(options.gutter),
        onion: options.onion,
        background: flat.map(str::to_string),
    };
    let flat_upper = flat.map(str::to_uppercase);
    let in_use = |candidate: &str, gutter: Option<&str>| {
        document
            .palette
            .iter()
            .chain(before.map_or(&[][..], |before| &before.palette[..]))
            .any(|color| color.eq_ignore_ascii_case(candidate))
            || gutter == Some(candidate)
            || flat_upper.as_deref() == Some(candidate)
    };
    let erased = match before {
        Some(_) => {
            let gutter = crate::export_layout::sheet_layout(document, &sheet_options)?.gutter_color;
            Some(
                ERASED_CANDIDATES
                    .into_iter()
                    .find(|candidate| !in_use(candidate, gutter.as_deref()))
                    .unwrap_or(ERASED_CANDIDATES[0]),
            )
        }
        None => None,
    };
    // Changed pixels per frame: count and bounds in view pixels.
    let changes: RefCell<(i64, Option<Rect>, Vec<String>)> = RefCell::new((0, None, Vec::new()));
    let compare = |frame_id: &str, rgba: &mut [u8]| {
        let Some(before) = before else { return };
        let earlier = before
            .frame(frame_id)
            .map(|frame| render_frame(before, frame));
        let marker = js::rgba_of(erased.unwrap_or(ERASED_CANDIDATES[0]));
        let width = document.width;
        let mut changes = changes.borrow_mut();
        let mut frame_changed = false;
        for (i, pixel) in rgba.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            let old = earlier.as_ref().map_or([0; 4], |earlier| {
                [
                    earlier[i * 4],
                    earlier[i * 4 + 1],
                    earlier[i * 4 + 2],
                    earlier[i * 4 + 3],
                ]
            });
            if *pixel == old {
                if pixel[3] != 0 {
                    for channel in &mut pixel[..3] {
                        *channel = fade(*channel);
                    }
                }
                continue;
            }
            let (x, y) = (i as i64 % width, i as i64 / width);
            changes.0 += 1;
            changes.1 = Some(match changes.1 {
                None => Rect::new(x, y, 1, 1),
                Some(r) => {
                    let (x0, y0) = (r.x.min(x), r.y.min(y));
                    let (x1, y1) = ((r.x + r.width).max(x + 1), (r.y + r.height).max(y + 1));
                    Rect::new(x0, y0, x1 - x0, y1 - y0)
                }
            });
            frame_changed = true;
            if pixel[3] == 0 {
                *pixel = marker;
            }
        }
        if frame_changed {
            changes.2.push(frame_id.to_string());
        }
    };
    let silhouette_view = |_: &str, rgba: &mut [u8]| silhouette(rgba);
    let values_view = |_: &str, rgba: &mut [u8]| values(rgba);
    let transform: Option<PixelTransform<'_>> = match options.mode {
        _ if before.is_some() => Some(&compare),
        Some(InspectMode::Silhouette) => Some(&silhouette_view),
        Some(InspectMode::Values) => Some(&values_view),
        _ => None,
    };
    let sheet = sheet_raster(document, &sheet_options, transform)?;
    let layout = sheet.layout;
    let report = erased.map(|erased| {
        let (changed_pixels, bounding_box, changed_frame_ids) = changes.borrow().clone();
        ChangeReport {
            changed_pixels,
            bounding_box,
            changed_frame_ids,
            erased_color: erased.to_string(),
        }
    });
    let (width, height) = (sheet.width * scale, sheet.height * scale);
    let mut image = enlarge(sheet.rgba, sheet.width, sheet.height, scale);
    if background == Some("checker") {
        paint_background(&mut image, width, height, "checker");
    }
    let Some(spacing) = options.grid.filter(|grid| *grid != 0) else {
        let image = InspectionImage {
            png: pngjs::write(width, height, &image)?,
            width,
            height,
            layout,
            margin: Margin::default(),
            grid: None,
        };
        return Ok((image, report));
    };
    let color = GRID_CANDIDATES
        .into_iter()
        .find(|candidate| {
            !in_use(candidate, layout.gutter_color.as_deref()) && erased != Some(*candidate)
        })
        .unwrap_or(GRID_CANDIDATES[0]);
    // Lines sit on the left and top edge of the pixel they name; below scale 3 they would hide too much of it.
    let lines = scale >= 3;
    let line = js::rgba_of(color);
    if lines {
        for cell in &layout.cells {
            for x in 1..cell.width {
                if (origin.x + x) % spacing == 0 {
                    fill_rect(
                        &mut image,
                        width,
                        height,
                        (cell.x + x) * scale,
                        cell.y * scale,
                        1,
                        cell.height * scale,
                        line,
                    );
                }
            }
            for y in 1..cell.height {
                if (origin.y + y) % spacing == 0 {
                    fill_rect(
                        &mut image,
                        width,
                        height,
                        cell.x * scale,
                        (cell.y + y) * scale,
                        cell.width * scale,
                        1,
                        line,
                    );
                }
            }
        }
    }
    let left = (origin.y + document.height - 1).to_string().len() as i64 * ADVANCE + 6;
    let top = GLYPH_HEIGHT + 6;
    let (total_width, total_height) = (width + left, height + top);
    let mut out = vec![0u8; (total_width * total_height * 4) as usize];
    fill_rect(
        &mut out,
        total_width,
        total_height,
        0,
        0,
        total_width,
        total_height,
        PAPER,
    );
    let row = (width * 4) as usize;
    for y in 0..height {
        let to = (((top + y) * total_width + left) * 4) as usize;
        out[to..to + row].copy_from_slice(&image[y as usize * row..(y as usize + 1) * row]);
    }
    // Each column and row of cells gets its own rulers; a label names the pixel that starts at its tick.
    for cell in layout.cells.iter().filter(|cell| cell.row == 0) {
        let mut free = 0;
        let end = left + (cell.x + cell.width) * scale;
        for x in 0..cell.width {
            if x != 0 && (origin.x + x) % spacing != 0 {
                continue;
            }
            let tick = left + (cell.x + x) * scale;
            let label = (origin.x + x).to_string();
            fill_rect(
                &mut out,
                total_width,
                total_height,
                tick,
                top - 4,
                1,
                4,
                INK,
            );
            if tick + 2 < free || tick + 2 + text_width(&label) > end {
                continue;
            }
            draw_text(
                &mut out,
                total_width,
                total_height,
                &label,
                tick + 2,
                1,
                INK,
            );
            free = tick + 2 + text_width(&label) + 4;
        }
    }
    for cell in layout.cells.iter().filter(|cell| cell.column == 0) {
        let mut free = 0;
        let end = top + (cell.y + cell.height) * scale;
        for y in 0..cell.height {
            if y != 0 && (origin.y + y) % spacing != 0 {
                continue;
            }
            let tick = top + (cell.y + y) * scale;
            let label = (origin.y + y).to_string();
            fill_rect(
                &mut out,
                total_width,
                total_height,
                left - 4,
                tick,
                4,
                1,
                INK,
            );
            if tick + 2 < free || tick + 2 + GLYPH_HEIGHT > end {
                continue;
            }
            draw_text(
                &mut out,
                total_width,
                total_height,
                &label,
                left - 6 - text_width(&label),
                tick + 2,
                INK,
            );
            free = tick + 2 + GLYPH_HEIGHT + 3;
        }
    }
    let image = InspectionImage {
        png: pngjs::write(total_width, total_height, &out)?,
        width: total_width,
        height: total_height,
        layout,
        margin: Margin { left, top },
        grid: Some(GridInfo {
            spacing,
            color: color.to_string(),
            lines,
        }),
    };
    Ok((image, report))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContactCell {
    pub label: i64,
    pub x: i64,
    pub y: i64,
    pub width: i64,
    pub height: i64,
}

/// scale for every asset, the shared background ("checker" by default) and the widest row (default 1280).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ContactSheetOptions {
    pub scale: i64,
    pub background: Option<String>,
    pub max_width: Option<i64>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ContactSheet {
    pub png: Vec<u8>,
    pub width: i64,
    pub height: i64,
    pub cells: Vec<ContactCell>,
}

/// Several assets at one scale on a shared background, bottom-aligned per row and numbered, to compare a family's style.
pub fn render_contact_sheet(
    documents: &[&PixelDocument],
    options: &ContactSheetOptions,
) -> AppResult<ContactSheet> {
    let scale = options.scale;
    let max_width = options.max_width.unwrap_or(1280);
    let pad = 8;
    let label_height = GLYPH_HEIGHT + 6;
    if documents.is_empty() {
        return Err(AppError::new(
            "ASSET_REQUIRED",
            "A contact sheet needs at least one asset.",
        ));
    }
    validate_zoom(scale)?;
    let mut cells: Vec<ContactCell> = Vec::with_capacity(documents.len());
    let (mut x, mut top, mut row_height, mut row_start, mut sheet_width) = (pad, pad, 0, 0, 0);
    // Sprites of different height stand on one line, like characters on the ground.
    let close_row = |cells: &mut Vec<ContactCell>,
                     x: &mut i64,
                     top: &mut i64,
                     row_height: &mut i64,
                     row_start: &mut usize| {
        for cell in &mut cells[*row_start..] {
            cell.y = *top + *row_height - cell.height;
        }
        *top += *row_height + label_height + pad;
        *x = pad;
        *row_height = 0;
        *row_start = cells.len();
    };
    for (index, document) in documents.iter().enumerate() {
        let (width, height) = (document.width * scale, document.height * scale);
        if x > pad && x + width + pad > max_width {
            close_row(
                &mut cells,
                &mut x,
                &mut top,
                &mut row_height,
                &mut row_start,
            );
        }
        cells.push(ContactCell {
            label: index as i64 + 1,
            x,
            y: 0,
            width,
            height,
        });
        x += width + pad;
        row_height = row_height.max(height);
        sheet_width = sheet_width.max(x);
    }
    close_row(
        &mut cells,
        &mut x,
        &mut top,
        &mut row_height,
        &mut row_start,
    );
    let (width, height) = (sheet_width, top);
    if width * height > MAX_INSPECT_PIXELS {
        return Err(AppError::new(
            "RENDER_SIZE",
            "The contact sheet would be too large. Choose a smaller zoom or fewer assets.",
        ));
    }
    let mut out = vec![0u8; (width * height * 4) as usize];
    paint_background(
        &mut out,
        width,
        height,
        options.background.as_deref().unwrap_or("checker"),
    );
    for (cell, document) in cells.iter().zip(documents) {
        let pixels = enlarge(
            composite(document, None)?,
            document.width,
            document.height,
            scale,
        );
        for y in 0..cell.height {
            for px in 0..cell.width {
                let source = ((y * cell.width + px) * 4) as usize;
                if pixels[source + 3] != 0 {
                    let target = (((cell.y + y) * width + cell.x + px) * 4) as usize;
                    out[target..target + 4].copy_from_slice(&pixels[source..source + 4]);
                }
            }
        }
        let label = cell.label.to_string();
        let plate = cell.y + cell.height + 2;
        fill_rect(
            &mut out,
            width,
            height,
            cell.x,
            plate,
            text_width(&label) + 4,
            GLYPH_HEIGHT + 4,
            PAPER,
        );
        draw_text(&mut out, width, height, &label, cell.x + 2, plate + 2, INK);
    }
    Ok(ContactSheet {
        png: pngjs::write(width, height, &out)?,
        width,
        height,
        cells,
    })
}
