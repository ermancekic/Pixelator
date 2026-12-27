//! Documents as a whole: creating one, finding frames, and the visible image of a frame as palette indices or RGBA.
use std::borrow::Cow;

use indexmap::IndexMap;

use crate::color::rgb;
use crate::errors::{AppError, AppResult, require};
use crate::presets::DEFAULT_PALETTE;
use crate::rules::{DEFAULT_FRAME_MS, FIRST_FRAME_ID, MAX_FRAMES, MAX_LAYERS, check_canvas_size};
use crate::types::{
    AnimationTag, AnimationTagInput, CreateDocumentInput, FrameInput, LayerInput, Pivot,
    PixelDocument, PixelFrame, PixelLayer, Rect, TagDirection, TerrainMode, Tileset,
};
use crate::validate::{assert_document, check, tag_issue};

/// A raster of zeros: transparent pixels. Many layers and frames can exceed the memory, which must fail instead of
/// aborting the process as vec![0; cells] would.
#[allow(clippy::slow_vector_initialization)]
pub fn blank_raster(cells: usize) -> AppResult<Vec<u8>> {
    let mut raster = Vec::new();
    raster.try_reserve_exact(cells).map_err(|_| {
        AppError::with_status("INTERNAL_ERROR", "Not enough memory for the raster.", 500)
    })?;
    raster.resize(cells, 0);
    Ok(raster)
}

/// The smallest part of an area that holds its opaque pixels, None without any. width is that of the whole raster.
pub fn opaque_area(raster: &[u8], width: i64, area: Rect) -> Option<Rect> {
    let mut opaque = area
        .points()
        .filter(|(x, y)| raster[(y * width + x) as usize] != 0);
    let (x, y) = opaque.next()?;
    let (x0, y0, x1, y1) = opaque.fold((x, y, x, y), |(x0, y0, x1, y1), (x, y)| {
        (x0.min(x), y0.min(y), x1.max(x), y1.max(y))
    });
    Some(Rect::new(x0, y0, x1 - x0 + 1, y1 - y0 + 1))
}

pub(crate) fn normalize_tag(tag: &AnimationTagInput) -> AnimationTag {
    AnimationTag {
        name: tag.name.clone(),
        from: tag.from,
        to: tag.to,
        direction: tag.direction.unwrap_or(TagDirection::Forward),
        looping: tag.looping.unwrap_or(true),
    }
}

/// A new transparent document. Unset options get the defaults: DEFAULT_PALETTE, a "base" layer, one frame
/// "frame-1", no tags and the pivot in the middle.
pub fn create_document(input: &CreateDocumentInput) -> AppResult<PixelDocument> {
    check_canvas_size(input.width, input.height)?;
    let palette = input
        .palette
        .clone()
        .unwrap_or_else(|| DEFAULT_PALETTE.map(String::from).to_vec());
    let default_layers = [LayerInput {
        id: "base".to_string(),
        name: "Base".to_string(),
    }];
    let layer_options: &[LayerInput] = input.layers.as_deref().unwrap_or(&default_layers);
    require(
        (1..=MAX_LAYERS).contains(&layer_options.len()),
        "INVALID_LAYERS",
        || "Invalid layer list.".to_string(),
    )?;
    let default_frames = [FrameInput {
        id: FIRST_FRAME_ID.to_string(),
        duration_ms: None,
    }];
    let frame_options: &[FrameInput] = input.frames.as_deref().unwrap_or(&default_frames);
    require(
        (1..=MAX_FRAMES).contains(&frame_options.len()),
        "INVALID_FRAMES",
        || format!("Documents need 1..{MAX_FRAMES} frame objects."),
    )?;
    let tags: Vec<AnimationTag> = input.tags.iter().flatten().map(normalize_tag).collect();
    check(tag_issue(&tags, frame_options.len()))?;
    let cells = (input.width * input.height) as usize;
    let mut frames = Vec::with_capacity(frame_options.len());
    for frame in frame_options {
        let mut cels = IndexMap::with_capacity(layer_options.len());
        for layer in layer_options {
            cels.insert(layer.id.clone(), blank_raster(cells)?);
        }
        frames.push(PixelFrame {
            id: frame.id.clone(),
            duration_ms: frame.duration_ms.unwrap_or(DEFAULT_FRAME_MS),
            cels,
        });
    }
    // A shorter name list is padded, so a caller may name only the first colors.
    let palette_names = input
        .palette_names
        .as_ref()
        .filter(|names| names.iter().any(|name| !name.is_empty()))
        .map(|names| {
            if names.len() < palette.len() {
                (0..palette.len())
                    .map(|index| names.get(index).cloned().unwrap_or_default())
                    .collect()
            } else {
                names.clone()
            }
        });
    let doc = PixelDocument {
        schema_version: 2,
        width: input.width,
        height: input.height,
        max_colors: input.max_colors.unwrap_or(palette.len() as i64 - 1),
        palette,
        palette_locked: input.palette_locked.unwrap_or(false),
        palette_names,
        ramps: input.ramps.clone().filter(|ramps| !ramps.is_empty()),
        layers: layer_options
            .iter()
            .map(|layer| PixelLayer {
                id: layer.id.clone(),
                name: layer.name.clone(),
                visible: true,
                locked: false,
            })
            .collect(),
        frames,
        tags,
        pivot: input.pivot.unwrap_or(Pivot {
            x: input.width as f64 / 2.0,
            y: input.height as f64 / 2.0,
        }),
        tileset: input.tile_size.map(|(tile_width, tile_height)| Tileset {
            tile_width,
            tile_height,
            terrain_mode: TerrainMode::Mixed,
            terrains: Vec::new(),
            tiles: Vec::new(),
        }),
    };
    assert_document(&doc)?;
    Ok(doc)
}

/// The requested frame, or the first frame when no ID is given.
pub fn get_frame<'a>(doc: &'a PixelDocument, frame_id: Option<&str>) -> AppResult<&'a PixelFrame> {
    match frame_id {
        None => Ok(&doc.frames[0]),
        Some(id) => doc
            .frame(id)
            .ok_or_else(|| AppError::new("UNKNOWN_FRAME", format!("Unknown frame: {id}."))),
    }
}

/// Palette indices of the visible image of one frame: the topmost opaque pixel of the visible layers.
pub fn composite_indices(doc: &PixelDocument, frame: &PixelFrame) -> Vec<u8> {
    let mut result = vec![0u8; doc.cells()];
    for layer in doc.layers.iter().filter(|layer| layer.visible) {
        for (target, &pixel) in result.iter_mut().zip(frame.raster(&layer.id)) {
            if pixel != 0 {
                *target = pixel;
            }
        }
    }
    result
}

/// RGBA bytes of one frame of a document that is known to be valid; composite validates it first.
pub fn render_frame(doc: &PixelDocument, frame: &PixelFrame) -> Vec<u8> {
    let colors = rgba_palette(&doc.palette);
    let indices = composite_indices(doc, frame);
    let mut result = vec![0u8; indices.len() * 4];
    for (pixel, &index) in result.as_chunks_mut::<4>().0.iter_mut().zip(&indices) {
        *pixel = colors[index as usize];
    }
    result
}

/// The RGBA color of every palette index; index 0 is transparent.
pub(crate) fn rgba_palette(palette: &[String]) -> Vec<[u8; 4]> {
    let mut colors: Vec<[u8; 4]> = palette
        .iter()
        .map(|hex| {
            let [red, green, blue] = rgb(hex);
            [red, green, blue, 255]
        })
        .collect();
    colors[0] = [0; 4];
    colors
}

/// RGBA bytes of the visible image of a frame (the first frame when no ID is given) of a valid document.
pub fn composite(doc: &PixelDocument, frame_id: Option<&str>) -> AppResult<Vec<u8>> {
    assert_document(doc)?;
    Ok(render_frame(doc, get_frame(doc, frame_id)?))
}

/// Palette indices of one layer, or of the visible composite when no layer is given.
pub fn read_indices<'a>(
    doc: &'a PixelDocument,
    layer_id: Option<&str>,
    frame_id: Option<&str>,
) -> AppResult<Cow<'a, [u8]>> {
    assert_document(doc)?;
    let frame = get_frame(doc, frame_id)?;
    let Some(layer_id) = layer_id else {
        return Ok(Cow::Owned(composite_indices(doc, frame)));
    };
    require(doc.layer(layer_id).is_some(), "UNKNOWN_LAYER", || {
        format!("Unknown layer: {layer_id}.")
    })?;
    Ok(Cow::Borrowed(frame.raster(layer_id)))
}
