//! Limits of a document and the small checks that validation, creation and editing share.
use std::collections::HashSet;
use std::hash::Hash;
use std::ops::RangeInclusive;

use crate::errors::{AppError, AppResult};
use crate::types::{Pivot, Rect};

pub const MAX_ID: usize = 100;
pub const MAX_NAME: usize = 160;
pub const MAX_LAYERS: usize = 32;
pub const MAX_FRAMES: usize = 64;
pub const MAX_TAGS: usize = 32;
pub const DEFAULT_FRAME_MS: i64 = 100;
pub const MIN_FRAME_MS: i64 = 10;
pub const MAX_FRAME_MS: i64 = 60000;
pub const FIRST_FRAME_ID: &str = "frame-1";
pub const MAX_OPERATIONS: usize = 512;
pub const MAX_COLOR_NAME: usize = 40;
pub const MAX_RAMPS: usize = 16;
pub const RAMP_COLORS: RangeInclusive<usize> = 2..=16;
pub const MAX_TILE_TEXT: usize = 80;
pub const MAX_TILE_PROBABILITY: f64 = 1000.0;
pub const MAX_COLLISION_AREAS: usize = 8;
pub const POLYGON_POINTS: RangeInclusive<usize> = 3..=128;
pub const CURVE_POINTS: RangeInclusive<usize> = 3..=4;
pub const GRADIENT_COLORS: RangeInclusive<usize> = 2..=16;
pub const DARKEN_STEPS: RangeInclusive<i64> = 1..=15;

// The request schema can reject these values before an operation reaches the engine.
pub const CURVE_POINTS_ERROR: &str = "Curves need 3 points (quadratic) or 4 points (cubic).";
pub const GRADIENT_COLORS_ERROR: &str = "A gradient needs 2..16 colors.";
pub const DARKEN_ERROR: &str = "darken must be 1..15 ramp steps.";
pub const COORDINATE_ERROR: &str = "Coordinates must be safe integers.";

/// The largest integer the editor's numbers hold exactly. Coordinates stay within it, so sums of them cannot overflow.
const MAX_SAFE: i64 = 9_007_199_254_740_991;
/// The largest canvas, 4096×4096 pixels. Everything drawn, composed or encoded from it still fits in memory.
pub const MAX_CANVAS_PIXELS: i64 = 4096 * 4096;
pub(crate) const SIZE_MESSAGE: &str = "Canvas width and height must be positive integers, together at most 16777216 pixels (4096×4096).";

pub(crate) fn coordinate(value: i64) -> AppResult<i64> {
    if (-MAX_SAFE..=MAX_SAFE).contains(&value) {
        Ok(value)
    } else {
        fail("INVALID_COORDINATE", COORDINATE_ERROR)
    }
}

/// The length of a text in UTF-16 units, which is how the editor and the stored limits count.
pub(crate) fn text_length(text: &str) -> usize {
    text.encode_utf16().count()
}

/// Whether nothing is left of a text once the editor trims it; its trim also removes U+FEFF and keeps U+0085.
pub(crate) fn blank(text: &str) -> bool {
    text.chars()
        .all(|c| (c.is_whitespace() && c != '\u{85}') || c == '\u{feff}')
}

/// An ID of a layer or frame: 1 to 100 letters, digits, "_" or "-".
pub(crate) fn identifier(value: &str) -> bool {
    (1..=MAX_ID).contains(&value.len())
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

/// A list of 1 to max different IDs.
pub(crate) fn id_list(ids: &[String], max: usize) -> bool {
    (1..=max).contains(&ids.len()) && ids.iter().all(|id| identifier(id)) && unique(ids)
}

pub(crate) fn name(value: &str) -> bool {
    !blank(value) && text_length(value) <= MAX_NAME
}

pub(crate) fn tile_text(value: &str) -> bool {
    !blank(value) && text_length(value) <= MAX_TILE_TEXT
}

pub(crate) fn duration(value: i64) -> bool {
    (MIN_FRAME_MS..=MAX_FRAME_MS).contains(&value)
}

pub(crate) fn duration_message() -> String {
    format!("Frame duration must be an integer in {MIN_FRAME_MS}..{MAX_FRAME_MS} ms.")
}

pub(crate) fn unique<T: Eq + Hash>(items: &[T]) -> bool {
    let mut seen = HashSet::with_capacity(items.len());
    items.iter().all(|item| seen.insert(item))
}

/// Fails with INVALID_SIZE unless a canvas may have this size.
pub fn check_canvas_size(width: i64, height: i64) -> AppResult<()> {
    if canvas_size(width, height) {
        return Ok(());
    }
    fail("INVALID_SIZE", SIZE_MESSAGE)
}

pub(crate) fn canvas_size(width: i64, height: i64) -> bool {
    width >= 1
        && height >= 1
        && width
            .checked_mul(height)
            .is_some_and(|cells| cells <= MAX_CANVAS_PIXELS)
}

/// Whether a pivot lies within the canvas edges.
pub(crate) fn pivot_inside(pivot: Pivot, width: i64, height: i64) -> bool {
    (0.0..=width as f64).contains(&pivot.x) && (0.0..=height as f64).contains(&pivot.y)
}

/// Clockwise degrees of a turn.
pub(crate) fn degrees(value: f64) -> AppResult<f64> {
    if (-360.0..=360.0).contains(&value) {
        return Ok(value);
    }
    fail(
        "INVALID_OPERATION",
        "degrees must be a number from -360 to 360.",
    )
}

/// A point to turn around, on the canvas or at most one canvas size beyond it.
pub(crate) fn turning_point(name: &str, (x, y): (f64, f64), canvas: Rect) -> AppResult<(f64, f64)> {
    let near = |value: f64, size: i64| (-size as f64..=2.0 * size as f64).contains(&value);
    if near(x, canvas.width) && near(y, canvas.height) {
        return Ok((x, y));
    }
    fail(
        "INVALID_OPERATION",
        format!("{name} must be [x, y], at most one canvas size beyond the canvas."),
    )
}

pub(crate) fn fail<T>(code: &str, message: impl Into<String>) -> AppResult<T> {
    Err(AppError::new(code, message))
}
