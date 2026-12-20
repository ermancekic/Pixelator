//! PNG rendering and lossless PNG import of documents, plus the inspection previews of tilesets and seamless images.
use std::collections::HashMap;

use pixelator_engine::engine::{
    DEFAULT_FRAME_MS, MAX_FRAMES, composite, create_document, read_indices,
};
use pixelator_engine::errors::{AppError, AppResult};
use pixelator_engine::json::is_whole;
use pixelator_engine::tiles::{
    PREVIEW_SHAPE, TerrainMap, render_terrain_map, terrain_map, tile_grid,
};
use pixelator_engine::types::{
    AssetType, CreateDocumentInput, FrameInput, LayerInput, Pivot, PixelDocument,
};

use crate::export_layout::{fill_transparent, gutter_color_for, rgba_of};
use crate::pngjs;

/// The PNG bytes of an import: raw file bytes, or base64 text with an optional `data:image/png;base64,` prefix.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PngSource<'a> {
    Base64(&'a str),
    Bytes(&'a [u8]),
}

impl<'a> From<&'a str> for PngSource<'a> {
    fn from(text: &'a str) -> Self {
        PngSource::Base64(text)
    }
}

impl<'a> From<&'a String> for PngSource<'a> {
    fn from(text: &'a String) -> Self {
        PngSource::Base64(text)
    }
}

impl<'a> From<&'a [u8]> for PngSource<'a> {
    fn from(bytes: &'a [u8]) -> Self {
        PngSource::Bytes(bytes)
    }
}

impl<'a> From<&'a Vec<u8>> for PngSource<'a> {
    fn from(bytes: &'a Vec<u8>) -> Self {
        PngSource::Bytes(bytes)
    }
}

/// A rendered preview; tile sheets name their gutter color and terrain previews their map.
#[derive(Clone, Debug)]
pub struct PreviewImage {
    pub png: Vec<u8>,
    pub width: i64,
    pub height: i64,
    pub gutter_color: Option<String>,
    pub map: Option<TerrainMap>,
}

fn valid_scale(scale: f64) -> AppResult<i64> {
    if !scale.is_finite() || scale.fract() != 0.0 || !(1.0..=32.0).contains(&scale) {
        return Err(AppError::new(
            "RENDER_SIZE",
            "Zoom must be a whole number from 1 to 32.",
        ));
    }
    Ok(scale as i64)
}

/// An RGBA raster enlarged by nearest neighbor; scale 1 returns it unchanged.
pub(crate) fn enlarge(source: Vec<u8>, width: i64, height: i64, scale: i64) -> Vec<u8> {
    if scale == 1 {
        return source;
    }
    let (width, height, scale) = (width as usize, height as usize, scale as usize);
    let row = width * scale * 4;
    let mut out = vec![0u8; row * height * scale];
    for y in 0..height {
        let start = y * scale * row;
        for x in 0..width {
            let pixel = &source[(y * width + x) * 4..(y * width + x) * 4 + 4];
            for dx in 0..scale {
                out[start + (x * scale + dx) * 4..start + (x * scale + dx) * 4 + 4]
                    .copy_from_slice(pixel);
            }
        }
        for dy in 1..scale {
            out.copy_within(start..start + row, start + dy * row);
        }
    }
    out
}

/// background (#RRGGBB) paints under transparent pixels for inspection; exports keep real transparency. scale is a
/// JavaScript number (the PNG route passes the query value): anything but a whole number from 1 to 32 fails with
/// RENDER_SIZE.
pub fn render_png(
    document: &PixelDocument,
    scale: f64,
    frame_id: Option<&str>,
    background: Option<&str>,
) -> AppResult<Vec<u8>> {
    let scale = valid_scale(scale)?;
    let mut rgba = composite(document, frame_id)?;
    fill_transparent(&mut rgba, background);
    pngjs::write(
        document.width * scale,
        document.height * scale,
        &enlarge(rgba, document.width, document.height, scale),
    )
}

/// A preview at most max_size pixels on its long edge (TypeScript default 96), never enlarged.
pub fn render_thumbnail(document: &PixelDocument, max_size: f64) -> AppResult<Vec<u8>> {
    if !is_whole(max_size) || max_size < 1.0 {
        return Err(AppError::new(
            "RENDER_SIZE",
            "The preview size must be a positive whole number.",
        ));
    }
    let rgba = composite(document, None)?;
    let factor = (max_size / document.width.max(document.height) as f64).min(1.0);
    let width = (crate::js::round(document.width as f64 * factor) as i64).max(1);
    let height = (crate::js::round(document.height as f64 * factor) as i64).max(1);
    let mut out = vec![0u8; (width * height * 4) as usize];
    for y in 0..height {
        for x in 0..width {
            let src = (((y * document.height / height) * document.width
                + x * document.width / width)
                * 4) as usize;
            let dest = ((y * width + x) * 4) as usize;
            out[dest..dest + 4].copy_from_slice(&rgba[src..src + 4]);
        }
    }
    pngjs::write(width, height, &out)
}

/// `Buffer.from(text, 'base64')` as Node decodes it: both alphabets (+/ and -_), every other character skipped (spaces,
/// punctuation and non-ASCII alike), decoding stops at the first "=" and a lone trailing sextet is dropped.
fn node_base64(text: &str) -> Vec<u8> {
    let sextet = |c: char| -> Option<u32> {
        Some(match c {
            'A'..='Z' => c as u32 - 'A' as u32,
            'a'..='z' => c as u32 - 'a' as u32 + 26,
            '0'..='9' => c as u32 - '0' as u32 + 52,
            '+' | '-' => 62,
            '/' | '_' => 63,
            _ => return None,
        })
    };
    let mut out = Vec::with_capacity(text.len() / 4 * 3 + 2);
    let (mut buffer, mut bits) = (0u32, 0u32);
    for c in text.chars() {
        if c == '=' {
            break;
        }
        let Some(value) = sextet(c) else { continue };
        buffer = (buffer << 6) | value;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((buffer >> bits) as u8);
            buffer &= (1 << bits) - 1;
        }
    }
    out
}

/// A PNG as a one-layer document with an exact palette: no quantization, binary alpha only.
pub fn import_png(
    source: PngSource<'_>,
    max_colors: i64,
    palette_locked: bool,
) -> AppResult<PixelDocument> {
    let decoded;
    let bytes: &[u8] = match source {
        PngSource::Base64(text) => {
            decoded = node_base64(text.strip_prefix("data:image/png;base64,").unwrap_or(text));
            &decoded
        }
        PngSource::Bytes(bytes) => bytes,
    };
    if bytes.len() < 33 || bytes[..8] != pngjs::SIGNATURE {
        return Err(AppError::new(
            "PNG_REQUIRED",
            "A valid PNG file is required.",
        ));
    }
    let width = u32::from_be_bytes([bytes[16], bytes[17], bytes[18], bytes[19]]) as i64;
    let height = u32::from_be_bytes([bytes[20], bytes[21], bytes[22], bytes[23]]) as i64;
    if width < 1 || height < 1 {
        return Err(AppError::new(
            "PNG_SIZE",
            "PNG dimensions must be positive.",
        ));
    }
    let image = pngjs::read(bytes)
        .map_err(|_| AppError::new("PNG_INVALID", "The PNG file could not be read losslessly."))?;
    let mut palette = vec!["#00000000".to_string()];
    let mut colors: HashMap<u32, usize> = HashMap::new();
    let mut pixels = Vec::with_capacity(image.data.len() / 4);
    for px in image.data.as_chunks::<4>().0 {
        let alpha = px[3];
        if alpha != 0 && alpha != 255 {
            return Err(AppError::new(
                "PARTIAL_ALPHA",
                "Semi-transparent pixels are not changed automatically. Convert them explicitly first.",
            ));
        }
        if alpha == 0 {
            pixels.push(0);
            continue;
        }
        let color = (px[0] as u32) << 16 | (px[1] as u32) << 8 | px[2] as u32;
        let index = *colors.entry(color).or_insert_with(|| {
            palette.push(format!("#{color:06X}"));
            palette.len() - 1
        });
        if palette.len() as i64 - 1 > max_colors {
            return Err(AppError::new(
                "PALETTE_LIMIT",
                format!(
                    "The image has more than {max_colors} colors. Pixelator does not quantize automatically."
                ),
            ));
        }
        // More than 255 colors only pass with a maxColors that create_document rejects, so the byte never lands.
        pixels.push(index as u8);
    }
    if palette.len() == 1 {
        palette.push("#000000".into());
    }
    let mut document = create_document(&CreateDocumentInput {
        width,
        height,
        palette: Some(palette),
        max_colors: Some(max_colors),
        palette_locked: Some(palette_locked),
        layers: Some(vec![LayerInput {
            id: "import".into(),
            name: "PNG (unsegmented)".into(),
        }]),
        ..CreateDocumentInput::default()
    })?;
    document.frames[0].cels.insert("import".into(), pixels);
    Ok(document)
}

/// frameCount and durationMs of a sheet import.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SliceOptions {
    pub frame_count: Option<i64>,
    pub duration_ms: Option<i64>,
}

/// Cuts an imported sheet into frames of equal size, row by row; without frame_count, trailing empty cells are dropped.
pub fn slice_sheet(
    sheet: &PixelDocument,
    frame_width: i64,
    frame_height: i64,
    options: &SliceOptions,
) -> AppResult<PixelDocument> {
    if frame_width < 1
        || frame_height < 1
        || sheet.width % frame_width != 0
        || sheet.height % frame_height != 0
    {
        return Err(AppError::new(
            "SHEET_SIZE",
            "Image width and height must be multiples of the frame size.",
        ));
    }
    let columns = sheet.width / frame_width;
    let rows = sheet.height / frame_height;
    let layer_id = &sheet.layers[0].id;
    let source = sheet.frames[0]
        .cels
        .get(layer_id)
        .ok_or_else(crate::internal_error)?;
    let cells: Vec<Vec<u8>> = (0..columns * rows)
        .map(|cell| {
            let left = cell % columns * frame_width;
            let top = cell / columns * frame_height;
            let mut pixels = Vec::with_capacity((frame_width * frame_height) as usize);
            for y in 0..frame_height {
                let start = ((top + y) * sheet.width + left) as usize;
                pixels.extend_from_slice(&source[start..start + frame_width as usize]);
            }
            pixels
        })
        .collect();
    let total = cells.len() as i64;
    let mut count = options.frame_count.unwrap_or(total);
    if options.frame_count.is_none() {
        while count > 1 && cells[(count - 1) as usize].iter().all(|index| *index == 0) {
            count -= 1;
        }
    }
    let max_frames = MAX_FRAMES as i64;
    if count < 1 || count > total || count > max_frames {
        return Err(AppError::new(
            "SHEET_FRAMES",
            format!(
                "The sheet yields {count} frames; 1 to {} are allowed.",
                total.min(max_frames)
            ),
        ));
    }
    let mut document = create_document(&CreateDocumentInput {
        width: frame_width,
        height: frame_height,
        palette: Some(sheet.palette.clone()),
        max_colors: Some(sheet.max_colors),
        palette_locked: Some(sheet.palette_locked),
        layers: Some(
            sheet
                .layers
                .iter()
                .map(|layer| LayerInput {
                    id: layer.id.clone(),
                    name: layer.name.clone(),
                })
                .collect(),
        ),
        frames: Some(
            (0..count)
                .map(|i| FrameInput {
                    id: format!("frame-{}", i + 1),
                    duration_ms: Some(options.duration_ms.unwrap_or(DEFAULT_FRAME_MS)),
                })
                .collect(),
        ),
        ..CreateDocumentInput::default()
    })?;
    for (frame, pixels) in document.frames.iter_mut().zip(cells) {
        frame.cels.insert(layer_id.clone(), pixels);
    }
    Ok(document)
}

/// What an import makes of the PNG: the asset type, and frame size, count and duration to cut a sheet.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PngImportOptions {
    pub kind: AssetType,
    pub frame_width: Option<i64>,
    pub frame_height: Option<i64>,
    pub frame_count: Option<i64>,
    pub duration_ms: Option<i64>,
}

impl PngImportOptions {
    pub fn new(kind: AssetType) -> Self {
        Self {
            kind,
            frame_width: None,
            frame_height: None,
            frame_count: None,
            duration_ms: None,
        }
    }
}

/// A PNG (base64 or bytes) as a document under the project's color rules (maxColors, paletteLocked), optionally cut into
/// frames; characters stand on the bottom center.
pub fn document_from_png(
    source: PngSource<'_>,
    max_colors: i64,
    palette_locked: bool,
    options: &PngImportOptions,
) -> AppResult<PixelDocument> {
    if options.frame_width.is_none() != options.frame_height.is_none() {
        return Err(AppError::new(
            "SHEET_SIZE",
            "frameWidth and frameHeight belong together.",
        ));
    }
    let image = import_png(source, max_colors, palette_locked)?;
    let mut doc = match (options.frame_width, options.frame_height) {
        (Some(width), Some(height)) if width != 0 && height != 0 => slice_sheet(
            &image,
            width,
            height,
            &SliceOptions {
                frame_count: options.frame_count,
                duration_ms: options.duration_ms,
            },
        )?,
        _ => image,
    };
    if options.kind == AssetType::Character {
        doc.pivot = Pivot {
            x: doc.width as f64 / 2.0,
            y: doc.height as f64,
        };
    }
    Ok(doc)
}

/// An RGBA raster as PNG, enlarged by nearest neighbor.
pub fn encode_png(width: i64, height: i64, rgba: &[u8], scale: i64) -> AppResult<Vec<u8>> {
    let scale = valid_scale(scale as f64)?;
    let size = (width.max(0) * height.max(0) * 4) as usize;
    let source = rgba.get(..size).ok_or_else(crate::internal_error)?.to_vec();
    pngjs::write(
        width * scale,
        height * scale,
        &enlarge(source, width, height, scale),
    )
}

/// The frame repeated 3×3 so seams at the canvas edges become visible.
pub fn render_wrap_preview(
    document: &PixelDocument,
    scale: i64,
    frame_id: Option<&str>,
    background: Option<&str>,
) -> AppResult<PreviewImage> {
    let mut rgba = composite(document, frame_id)?;
    fill_transparent(&mut rgba, background);
    let (width, height) = (document.width * 3, document.height * 3);
    let mut out = vec![0u8; (width * height * 4) as usize];
    for y in 0..height {
        for x in 0..width {
            let from = (((y % document.height) * document.width + x % document.width) * 4) as usize;
            let to = ((y * width + x) * 4) as usize;
            out[to..to + 4].copy_from_slice(&rgba[from..from + 4]);
        }
    }
    Ok(PreviewImage {
        png: encode_png(width, height, &out, scale)?,
        width: width * scale,
        height: height * scale,
        gutter_color: None,
        map: None,
    })
}

/// Tiles separated by a one-pixel gutter in a color outside the palette, to judge every tile on its own.
pub fn render_tile_sheet(
    document: &PixelDocument,
    scale: i64,
    frame_id: Option<&str>,
    background: Option<&str>,
) -> AppResult<PreviewImage> {
    let tileset = document
        .tileset
        .as_ref()
        .ok_or_else(|| AppError::new("NO_TILESET", "This asset has no tile grid."))?;
    let (tw, th) = (tileset.tile_width, tileset.tile_height);
    let grid = tile_grid(tw, th, document.width, document.height);
    let width = grid.columns * tw + grid.columns - 1;
    let height = grid.rows * th + grid.rows - 1;
    let mut rgba = composite(document, frame_id)?;
    fill_transparent(&mut rgba, background);
    let gutter_color = gutter_color_for(&document.palette, background);
    let gutter = rgba_of(gutter_color);
    let mut out = vec![0u8; (width.max(0) * height.max(0) * 4) as usize];
    for pixel in out.as_chunks_mut::<4>().0 {
        pixel.copy_from_slice(&gutter);
    }
    for y in 0..document.height {
        for x in 0..document.width {
            let (tx, ty) = (x + x / tw, y + y / th);
            let from = ((y * document.width + x) * 4) as usize;
            let to = ((ty * width + tx) * 4) as usize;
            out[to..to + 4].copy_from_slice(&rgba[from..from + 4]);
        }
    }
    Ok(PreviewImage {
        png: encode_png(width, height, &out, scale)?,
        width: width * scale,
        height: height * scale,
        gutter_color: Some(gutter_color.to_string()),
        map: None,
    })
}

/// A sample map painted with the labeled tiles of one terrain (TypeScript default 1); magenta cells mark combinations
/// without a tile.
pub fn render_terrain_preview(
    document: &PixelDocument,
    terrain: i64,
    scale: i64,
    frame_id: Option<&str>,
    background: Option<&str>,
) -> AppResult<PreviewImage> {
    let tileset = document
        .tileset
        .as_ref()
        .ok_or_else(|| AppError::new("NO_TILESET", "This asset has no tile grid."))?;
    if terrain < 1 || terrain > tileset.terrains.len() as i64 {
        return Err(AppError::new(
            "UNKNOWN_TERRAIN",
            "This terrain does not exist.",
        ));
    }
    let map = terrain_map(tileset, terrain, &PREVIEW_SHAPE);
    let indices = read_indices(document, None, frame_id)?;
    let (width, height, mut rgba) =
        render_terrain_map(&map, tileset, &indices, &document.palette, document.width);
    fill_transparent(&mut rgba, background);
    let png = encode_png(width, height, &rgba, scale)?;
    Ok(PreviewImage {
        png,
        width: width * scale,
        height: height * scale,
        gutter_color: None,
        map: Some(map),
    })
}
