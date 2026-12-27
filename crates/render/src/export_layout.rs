//! Layout and pixels of frames in a sheet, shared by the export plan and the inspection images.
//! Onion tints follow Pixelorama's blue (previous) / red (next) mode and fade with distance.
use pixelator_engine::color::rgb;
use pixelator_engine::document::{composite_indices, render_frame};
use pixelator_engine::errors::{AppError, AppResult};
use pixelator_engine::types::{PixelDocument, PixelFrame, TagDirection};
use pixelator_engine::validate::assert_document;
use serde::{Deserialize, Serialize};

/// Tints of the previous and the next frames, nearest first.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OnionColors {
    pub before: [&'static str; 3],
    pub after: [&'static str; 3],
}

pub const ONION_COLORS: OnionColors = OnionColors {
    before: ["#3060FF", "#7090FF", "#B0C0FF"],
    after: ["#FF4040", "#FF8080", "#FFC0C0"],
};
pub const GUTTER_CANDIDATES: [&str; 6] = [
    "#FF00FF", "#00FFFF", "#FFFF00", "#00FF00", "#FF8000", "#8000FF",
];

/// How many neighboring frames an inspection tints behind each frame (at most 3 each way).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Onion {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub before: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub after: Option<i64>,
}

/// background (#RRGGBB) fills transparent pixels of inspection renders; the gutter color avoids it as well as the palette.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SheetOptions {
    pub frame_ids: Option<Vec<String>>,
    pub columns: Option<i64>,
    pub gutter: Option<i64>,
    pub onion: Option<Onion>,
    pub background: Option<String>,
}

/// The first gutter candidate that is neither a palette color nor the inspection background.
pub fn gutter_color_for(palette: &[String], background: Option<&str>) -> String {
    unused_color(
        &GUTTER_CANDIDATES,
        palette.iter().map(String::as_str).chain(background),
    )
}

/// Keep sheet and inspection markers distinct even when the art uses every preferred color.
pub(crate) fn unused_color<'a>(
    candidates: &[&str],
    colors: impl Iterator<Item = &'a str>,
) -> String {
    let taken: Vec<String> = colors.map(str::to_uppercase).collect();
    candidates
        .iter()
        .map(|&color| color.to_owned())
        .chain((0..=taken.len()).map(|index| format!("#{:06X}", 0xFF00FE - index)))
        .find(|color| !taken.contains(color))
        .expect("one more candidate than occupied colors")
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SheetCell {
    pub frame_id: String,
    pub column: i64,
    pub row: i64,
    pub x: i64,
    pub y: i64,
    pub width: i64,
    pub height: i64,
    pub duration_ms: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SheetLayout {
    pub columns: i64,
    pub rows: i64,
    pub gutter: i64,
    pub gutter_color: Option<String>,
    pub width: i64,
    pub height: i64,
    pub cells: Vec<SheetCell>,
}

/// Positions of the frames in a sheet, in source pixels (before scaling).
pub fn sheet_layout(document: &PixelDocument, options: &SheetOptions) -> AppResult<SheetLayout> {
    let ids: Vec<&str> = match &options.frame_ids {
        Some(ids) => ids.iter().map(String::as_str).collect(),
        None => document
            .frames
            .iter()
            .map(|frame| frame.id.as_str())
            .collect(),
    };
    if ids.is_empty() {
        return Err(AppError::new(
            "INVALID_FRAMES",
            "At least one frame is required.",
        ));
    }
    let frames = ids
        .iter()
        .map(|id| {
            document.frame(id).ok_or_else(|| {
                AppError::new("UNKNOWN_FRAME", format!("Frame {id} does not exist."))
            })
        })
        .collect::<AppResult<Vec<&PixelFrame>>>()?;
    let total = frames.len() as i64;
    let count = options.columns.unwrap_or(total).min(total).max(1);
    let gutter = options.gutter.unwrap_or(0);
    if !(0..=8).contains(&gutter) {
        return Err(AppError::new(
            "INVALID_LAYOUT",
            "Columns and spacing must be valid whole numbers.",
        ));
    }
    let rows = (total + count - 1) / count;
    let gutter_color =
        (gutter != 0).then(|| gutter_color_for(&document.palette, options.background.as_deref()));
    Ok(SheetLayout {
        columns: count,
        rows,
        gutter,
        gutter_color,
        width: count * document.width + (count - 1) * gutter,
        height: rows * document.height + (rows - 1) * gutter,
        cells: frames
            .iter()
            .enumerate()
            .map(|(index, frame)| {
                let (column, row) = (index as i64 % count, index as i64 / count);
                SheetCell {
                    frame_id: frame.id.clone(),
                    column,
                    row,
                    x: column * (document.width + gutter),
                    y: row * (document.height + gutter),
                    width: document.width,
                    height: document.height,
                    duration_ms: frame.duration_ms,
                }
            })
            .collect(),
    })
}

/// The frames from one position to another, both included, as far as the document has them.
pub(crate) fn tag_frames(document: &PixelDocument, from: i64, to: i64) -> &[PixelFrame] {
    let len = document.frames.len() as i64;
    let start = from.clamp(0, len) as usize;
    let end = (to + 1).clamp(0, len) as usize;
    &document.frames[start..end.max(start)]
}

/// Frames of a tag in timeline order, or all frames.
pub fn frames_for(document: &PixelDocument, tag_name: Option<&str>) -> AppResult<Vec<String>> {
    let Some(tag_name) = tag_name else {
        return Ok(document
            .frames
            .iter()
            .map(|frame| frame.id.clone())
            .collect());
    };
    let tag = document
        .tags
        .iter()
        .find(|tag| tag.name == tag_name)
        .ok_or_else(|| AppError::new("UNKNOWN_TAG", format!("Tag {tag_name} does not exist.")))?;
    Ok(tag_frames(document, tag.from, tag.to)
        .iter()
        .map(|frame| frame.id.clone())
        .collect())
}

/// Frame order of an animated GIF: all frames or one tag, played in the tag's direction.
pub fn gif_frame_ids(document: &PixelDocument, tag_name: Option<&str>) -> AppResult<Vec<String>> {
    let tag = tag_name.and_then(|name| document.tags.iter().find(|tag| tag.name == name));
    let ids = frames_for(document, tag_name)?;
    let direction = tag.map_or(TagDirection::Forward, |tag| tag.direction);
    Ok(playback(ids, direction))
}

/// Frames given in timeline order, as one round of a tag's direction plays them.
pub(crate) fn playback<T: Clone>(mut frames: Vec<T>, direction: TagDirection) -> Vec<T> {
    match direction {
        TagDirection::Reverse => frames.reverse(),
        TagDirection::Pingpong if frames.len() > 2 => {
            let back: Vec<T> = frames[1..frames.len() - 1].iter().rev().cloned().collect();
            frames.extend(back);
        }
        _ => {}
    }
    frames
}

/// #RRGGBB as opaque RGBA bytes.
pub fn rgba_of(hex: &str) -> [u8; 4] {
    let [red, green, blue] = rgb(hex);
    [red, green, blue, 255]
}

/// Paints an inspection background under transparent pixels, so clients need not guess how to flatten alpha.
pub fn fill_transparent(rgba: &mut [u8], background: Option<&str>) {
    let Some(color) = background.map(rgba_of) else {
        return;
    };
    for pixel in rgba.as_chunks_mut::<4>().0 {
        if pixel[3] == 0 {
            pixel.copy_from_slice(&color);
        }
    }
}

/// A sheet image at native size and where its frames sit.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SheetRaster {
    pub rgba: Vec<u8>,
    pub width: i64,
    pub height: i64,
    pub layout: SheetLayout,
}

/// Changes a frame's RGBA pixels in place, e.g. to a silhouette; it gets the frame ID with them.
pub type PixelTransform<'a> = &'a dyn Fn(&str, &mut [u8]);

/// Frames side by side at native size. transform changes a frame's pixels before onion tints; gutters and tints are
/// inspection aids, not asset pixels.
pub fn sheet_raster(
    document: &PixelDocument,
    options: &SheetOptions,
    transform: Option<PixelTransform<'_>>,
) -> AppResult<SheetRaster> {
    let layout = sheet_layout(document, options)?;
    assert_document(document)?;
    let (width, height) = (layout.width, layout.height);
    let mut out = vec![0u8; (width * height * 4) as usize];
    if let Some(gutter) = &layout.gutter_color {
        let color = rgba_of(gutter);
        for pixel in out.as_chunks_mut::<4>().0 {
            pixel.copy_from_slice(&color);
        }
        for cell in &layout.cells {
            for y in cell.y..cell.y + cell.height {
                let start = ((y * width + cell.x) * 4) as usize;
                out[start..start + (cell.width * 4) as usize].fill(0);
            }
        }
    }
    let onion = options.onion.unwrap_or_default();
    let before = onion.before.unwrap_or(0).min(3);
    let after = onion.after.unwrap_or(0).min(3);
    let row_bytes = (document.width * 4) as usize;
    for cell in &layout.cells {
        let index = document
            .frames
            .iter()
            .position(|frame| frame.id == cell.frame_id)
            .expect("layout contains document frames") as i64;
        let frame = &document.frames[index as usize];
        let mut rgba = render_frame(document, frame);
        if let Some(transform) = transform {
            transform(&frame.id, &mut rgba);
        }
        if before != 0 || after != 0 {
            let mut ghosts: Vec<(usize, &str)> = Vec::new();
            // Nearer frames are drawn last; at equal distance the previous frame wins because the inspected pose continues from it.
            let mut distance = before.max(after);
            while distance >= 1 {
                if distance <= after && index + distance < document.frames.len() as i64 {
                    ghosts.push((
                        (index + distance) as usize,
                        ONION_COLORS.after[(distance - 1) as usize],
                    ));
                }
                if distance <= before && index - distance >= 0 {
                    ghosts.push((
                        (index - distance) as usize,
                        ONION_COLORS.before[(distance - 1) as usize],
                    ));
                }
                distance -= 1;
            }
            let visible = composite_indices(document, frame);
            for (frame, color) in ghosts {
                let mask = composite_indices(document, &document.frames[frame]);
                let color = rgba_of(color);
                for (i, (&ghost, &shown)) in mask.iter().zip(visible.iter()).enumerate() {
                    if ghost != 0 && shown == 0 {
                        rgba[i * 4..i * 4 + 4].copy_from_slice(&color);
                    }
                }
            }
        }
        fill_transparent(&mut rgba, options.background.as_deref());
        for y in 0..document.height {
            let target = (((cell.y + y) * width + cell.x) * 4) as usize;
            let source = y as usize * row_bytes;
            out[target..target + row_bytes].copy_from_slice(&rgba[source..source + row_bytes]);
        }
    }
    Ok(SheetRaster {
        rgba: out,
        width,
        height,
        layout,
    })
}
