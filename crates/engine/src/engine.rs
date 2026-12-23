//! The document engine: validation, creation, rendering and the operations the editor and agents apply. Everything here
//! is pure. The editor keeps a TypeScript copy of this engine for previews, so behavior, pixels and every error message
//! (the editor translates them by their exact text) match it.
use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use indexmap::{IndexMap, IndexSet};
use serde::Serialize;
use serde_json::{Map, Value};

use crate::errors::{AppError, AppResult, require};
use crate::json::Patch;
use crate::paint::{Direction, Pattern, curve_points, gradient_step, line_points, pattern_at};
use crate::raster_text::{MAX_COLORS, row_index};
use crate::tiles::{
    CENTER, KeyTile, KeyTiles, MAX_TERRAINS, MAX_TILE_TEXT, TEMPLATE_COLUMNS, TERRAIN_COLORS,
    TERRAIN_SLOTS, active_slots, autotile_layout, compose_tile, missing_combinations,
    template_mode, template_rows, tile_grid, wang_of,
};
use crate::types::{
    AnimationTag, AnimationTagInput, Axis, ColorMatch, ColorRamp, CreateDocumentInput, Draw,
    EditScope, FrameIds, FrameInput, FrameReport, Issue, LayerInput, Operation, Perspective, Pivot,
    PixelDiff, PixelDocument, PixelFrame, PixelLayer, PixelStyle, ProjectStyle, Rect, Reference,
    Remap, RowEncoding, RowsMode, Severity, StampMode, TagDirection, TerrainMode, TerrainType,
    TileInfo, Tileset, ValidationReport,
};

pub const DEFAULT_PALETTE: [&str; 17] = [
    "#00000000",
    "#140C1C",
    "#442434",
    "#30346D",
    "#4E4A4E",
    "#854C30",
    "#346524",
    "#D04648",
    "#757161",
    "#597DCE",
    "#D27D2C",
    "#8595A1",
    "#6DAA2C",
    "#D2AA99",
    "#6DC2CA",
    "#DAD45E",
    "#DEEED6",
];

/// DawnBringer 32, the larger sibling of the 16-color default.
pub const PALETTE_32: [&str; 33] = [
    "#00000000",
    "#000000",
    "#222034",
    "#45283C",
    "#663931",
    "#8F563B",
    "#DF7126",
    "#D9A066",
    "#EEC39A",
    "#FBF236",
    "#99E550",
    "#6ABE30",
    "#37946E",
    "#4B692F",
    "#524B24",
    "#323C39",
    "#3F3F74",
    "#306082",
    "#5B6EE1",
    "#639BFF",
    "#5FCDE4",
    "#CBDBFC",
    "#FFFFFF",
    "#9BADB7",
    "#847E87",
    "#696A6A",
    "#595652",
    "#76428A",
    "#AC3232",
    "#D95763",
    "#D77BBA",
    "#8F974A",
    "#8A6F30",
];

// Names and ramps are starting points for shading; projects can rename colors and define their own ramps.
const NAMES_16: [&str; 16] = [
    "black",
    "maroon",
    "navy",
    "dark gray",
    "brown",
    "dark green",
    "red",
    "gray",
    "blue",
    "orange",
    "light gray",
    "green",
    "peach",
    "cyan",
    "yellow",
    "white",
];
const RAMPS_16: [(&str, &[i64]); 5] = [
    ("warm", &[2, 5, 10, 13, 16]),
    ("foliage", &[1, 6, 12, 15]),
    ("water", &[3, 9, 14, 16]),
    ("stone", &[1, 4, 8, 11, 16]),
    ("fire", &[7, 10, 15]),
];
const NAMES_32: [&str; 32] = [
    "black",
    "night",
    "dark plum",
    "dark brown",
    "brown",
    "orange",
    "tan",
    "peach",
    "yellow",
    "lime",
    "green",
    "teal",
    "dark green",
    "dark olive",
    "dark slate",
    "indigo",
    "steel blue",
    "blue",
    "sky blue",
    "cyan",
    "pale blue",
    "white",
    "light gray",
    "gray",
    "dark gray",
    "charcoal",
    "purple",
    "red",
    "rose",
    "pink",
    "olive",
    "ochre",
];
const RAMPS_32: [(&str, &[i64]); 7] = [
    ("skin and wood", &[3, 4, 5, 7, 8]),
    ("foliage", &[15, 13, 11, 10]),
    ("water", &[2, 16, 18, 19, 20, 21]),
    ("stone", &[1, 26, 25, 24, 23, 22]),
    ("fire", &[28, 6, 9]),
    ("gold", &[14, 32, 7, 9]),
    ("magic", &[3, 27, 30]),
];

fn preset(
    preset: PixelStyle,
    palette: &[&str],
    names: &[&str],
    ramps: &[(&str, &[i64])],
) -> ProjectStyle {
    ProjectStyle {
        preset,
        palette: strings(palette),
        max_colors: palette.len() as i64 - 1,
        palette_locked: false,
        width: 32,
        height: 32,
        perspective: Perspective::Side,
        lighting: "upper-left".to_string(),
        outline: "single-pixel".to_string(),
        theme: "neutral".to_string(),
        palette_names: Some(
            std::iter::once("")
                .chain(names.iter().copied())
                .map(String::from)
                .collect(),
        ),
        ramps: Some(
            ramps
                .iter()
                .map(|(name, indices)| ColorRamp {
                    name: name.to_string(),
                    indices: indices.to_vec(),
                })
                .collect(),
        ),
    }
}

/// The project settings of one style preset (STYLE_PRESETS[style] in TypeScript).
pub fn style_preset(style: PixelStyle) -> ProjectStyle {
    match style {
        PixelStyle::OneBit => preset(
            style,
            &["#00000000", "#171820", "#F4F4DC"],
            &["dark", "light"],
            &[],
        ),
        PixelStyle::GameBoy => preset(
            style,
            &["#00000000", "#0F380F", "#306230", "#8BAC0F", "#9BBC0F"],
            &["darkest", "dark", "light", "lightest"],
            &[("green", &[1, 2, 3, 4][..])],
        ),
        PixelStyle::EightBit => preset(style, &DEFAULT_PALETTE, &NAMES_16, &RAMPS_16),
        PixelStyle::SixteenBit => preset(style, &PALETTE_32, &NAMES_32, &RAMPS_32),
    }
}

/// Every style preset in the order of the TypeScript STYLE_PRESETS object: 1-bit, game-boy, 8-bit, 16-bit.
pub fn style_presets() -> Vec<(PixelStyle, ProjectStyle)> {
    PixelStyle::ALL
        .iter()
        .map(|&style| (style, style_preset(style)))
        .collect()
}

/// The document options a project style gives, like createDocument(style) or createDocument({ ...style }) in
/// TypeScript: size, palette, color budget, lock, role names and ramps.
pub fn style_input(style: &ProjectStyle) -> CreateDocumentInput {
    CreateDocumentInput {
        width: style.width,
        height: style.height,
        palette: Some(style.palette.clone()),
        max_colors: Some(style.max_colors),
        palette_locked: Some(style.palette_locked),
        palette_names: style.palette_names.clone(),
        ramps: style.ramps.clone(),
        ..CreateDocumentInput::default()
    }
}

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

// The request schema can reject these values before an operation reaches the engine.
pub const CURVE_POINTS_ERROR: &str = "Curves need 3 points (quadratic) or 4 points (cubic).";
pub const GRADIENT_COLORS_ERROR: &str = "A gradient needs 2..16 colors.";
pub const DARKEN_ERROR: &str = "darken must be 1..15 ramp steps.";
pub const COORDINATE_ERROR: &str = "Coordinates must be safe integers.";

/// Number.MAX_SAFE_INTEGER: larger integers are not safe integers in JavaScript, and the engine rejects them.
const MAX_SAFE: i64 = 9_007_199_254_740_991;
/// The largest canvas, 4096×4096 pixels. Everything drawn, composed or encoded from it still fits in memory.
const MAX_CANVAS_PIXELS: i64 = 4096 * 4096;
const SIZE_MESSAGE: &str = "Canvas width and height must be positive integers, together at most 16777216 pixels (4096×4096).";

fn safe(value: i64) -> bool {
    (-MAX_SAFE..=MAX_SAFE).contains(&value)
}
/// The length of a string as JavaScript counts it, in UTF-16 units.
fn js_length(text: &str) -> usize {
    text.encode_utf16().count()
}
/// The characters String.prototype.trim removes.
pub(crate) fn is_js_whitespace(c: char) -> bool {
    (c.is_whitespace() && c != '\u{85}') || c == '\u{feff}'
}
/// Whether text.trim() is empty.
fn blank(text: &str) -> bool {
    text.chars().all(is_js_whitespace)
}
fn identifier(value: &str) -> bool {
    (1..=100).contains(&value.len())
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}
fn name(value: &str) -> bool {
    !blank(value) && js_length(value) <= 160
}
fn duration(value: i64) -> bool {
    (MIN_FRAME_MS..=MAX_FRAME_MS).contains(&value)
}
fn tile_text(value: &str) -> bool {
    !blank(value) && js_length(value) <= MAX_TILE_TEXT
}
/// #RRGGBB in either case.
fn hex_color(value: &str) -> bool {
    value.len() == 7 && value.starts_with('#') && value[1..].bytes().all(|b| b.is_ascii_hexdigit())
}
fn unique<T: Eq + std::hash::Hash>(items: &[T]) -> bool {
    let mut seen = HashSet::with_capacity(items.len());
    items.iter().all(|item| seen.insert(item))
}
fn positive_size(width: i64, height: i64) -> bool {
    width >= 1
        && height >= 1
        && width
            .checked_mul(height)
            .is_some_and(|cells| cells <= MAX_CANVAS_PIXELS)
}
fn strings(items: &[&str]) -> Vec<String> {
    items.iter().map(|item| item.to_string()).collect()
}
fn fail<T>(code: &str, message: impl Into<String>) -> AppResult<T> {
    Err(AppError::new(code, message))
}
fn error_of(issue: Issue) -> AppError {
    AppError::new(issue.code, issue.message)
}

/// A transparent raster. Many layers and frames can still exceed the memory, which fails instead of aborting the process.
// try_reserve_exact before filling is the point: vec![0; n] would abort on a failed allocation.
#[allow(clippy::slow_vector_initialization)]
fn blank_raster(cells: i64) -> AppResult<Vec<u8>> {
    let mut raster = Vec::new();
    match usize::try_from(cells) {
        Ok(length) if raster.try_reserve_exact(length).is_ok() => {
            raster.resize(length, 0);
            Ok(raster)
        }
        _ => Err(AppError::with_status(
            "INTERNAL_ERROR",
            "Not enough memory for the raster.",
            500,
        )),
    }
}

/// parseInt(text.slice(start, end), 16) of JavaScript: the leading hex digits after optional whitespace, sign and 0x,
/// NaN when there are none. Palette colors are validated, so only documents that are not see anything but two digits.
pub(crate) fn parse_hex_slice(text: &str, start: usize, end: usize) -> f64 {
    let slice: Cow<str> = if text.is_ascii() {
        Cow::Borrowed(
            text.get(start.min(text.len())..end.min(text.len()).max(start.min(text.len())))
                .unwrap_or(""),
        )
    } else {
        Cow::Owned(String::from_utf16_lossy(
            &text
                .encode_utf16()
                .skip(start)
                .take(end.saturating_sub(start))
                .collect::<Vec<_>>(),
        ))
    };
    let rest = slice.trim_start_matches(is_js_whitespace);
    let negative = rest.starts_with('-');
    let rest = rest.strip_prefix(['-', '+']).unwrap_or(rest);
    let rest = rest
        .strip_prefix("0x")
        .or_else(|| rest.strip_prefix("0X"))
        .unwrap_or(rest);
    let digits = &rest[..rest
        .find(|c: char| !c.is_ascii_hexdigit())
        .unwrap_or(rest.len())];
    if digits.is_empty() {
        return f64::NAN;
    }
    let value = digits.chars().fold(0.0, |value, digit| {
        value * 16.0 + f64::from(digit.to_digit(16).unwrap_or(0))
    });
    if negative { -value } else { value }
}
/// A number stored into a Uint8ClampedArray.
pub(crate) fn to_clamped_u8(value: f64) -> u8 {
    if value.is_nan() {
        0
    } else {
        value.clamp(0.0, 255.0).round_ties_even() as u8
    }
}
/// A number stored into a Uint8Array.
fn to_uint8(value: f64) -> u8 {
    if value.is_finite() {
        (value.trunc() as i64).rem_euclid(256) as u8
    } else {
        0
    }
}
fn rgb_of(hex: &str) -> [f64; 3] {
    [
        parse_hex_slice(hex, 1, 3),
        parse_hex_slice(hex, 3, 5),
        parse_hex_slice(hex, 5, 7),
    ]
}

/// An error issue; the layer and frame IDs are kept when they are not empty.
fn issue_at(code: &str, message: String, layer_id: Option<&str>, frame_id: Option<&str>) -> Issue {
    Issue {
        code: code.to_string(),
        severity: Severity::Error,
        message,
        layer_id: layer_id.filter(|id| !id.is_empty()).map(String::from),
        frame_id: frame_id.filter(|id| !id.is_empty()).map(String::from),
    }
}

const INVALID_PIXELS: &str = "Pixels must contain exactly one valid palette index per canvas cell.";

fn palette_issues(palette: &[String], max_colors: i64) -> Option<Issue> {
    let issue = |message: String| Some(Issue::error("INVALID_PALETTE", message));
    if palette.len() < 2 || palette.len() as i64 > max_colors + 1 {
        return issue(format!(
            "Palette must contain transparency and 1..{max_colors} opaque colors."
        ));
    }
    if palette[0] != "#00000000" {
        return issue("Palette index 0 must be #00000000.".to_string());
    }
    if palette[1..].iter().any(|color| !hex_color(color)) {
        return issue("Opaque palette colors must be #RRGGBB.".to_string());
    }
    if palette
        .iter()
        .map(|color| color.to_uppercase())
        .collect::<HashSet<_>>()
        .len()
        != palette.len()
    {
        return issue("Palette colors must be unique.".to_string());
    }
    None
}

/// Role names run parallel to the palette; ramps list existing opaque indices from dark to light.
fn palette_info_issues(
    names: Option<&[String]>,
    ramps: Option<&[ColorRamp]>,
    palette_len: usize,
) -> Option<Issue> {
    let issue = |message: String| Some(Issue::error("INVALID_PALETTE_NAMES", message));
    if names.is_some_and(|names| {
        names.len() != palette_len || names.iter().any(|name| js_length(name) > MAX_COLOR_NAME)
    }) {
        return issue(format!(
            "paletteNames needs one text of at most {MAX_COLOR_NAME} characters per palette entry (\"\" for unnamed)."
        ));
    }
    let ramps = ramps?;
    if ramps.len() > MAX_RAMPS {
        return issue(format!(
            "ramps must be a list of at most {MAX_RAMPS} entries."
        ));
    }
    let mut seen = HashSet::new();
    for ramp in ramps {
        if blank(&ramp.name)
            || js_length(&ramp.name) > MAX_COLOR_NAME
            || !seen.insert(ramp.name.as_str())
        {
            return issue("Each ramp needs a unique name.".to_string());
        }
        let count = ramp.indices.len();
        if !(2..=16).contains(&count)
            || !unique(&ramp.indices)
            || !ramp
                .indices
                .iter()
                .all(|&index| index >= 1 && index < palette_len as i64)
        {
            return issue(format!(
                "Ramp {} needs 2..16 different opaque palette indices below {palette_len}.",
                ramp.name
            ));
        }
    }
    None
}

/// Names and ramps that still fit a palette of the given length; None when nothing is left.
fn fit_palette_info(
    names: Option<Vec<String>>,
    ramps: Option<Vec<ColorRamp>>,
    palette_len: usize,
) -> (Option<Vec<String>>, Option<Vec<ColorRamp>>) {
    let fitted = names.map(|names| {
        (0..palette_len)
            .map(|index| {
                if index == 0 {
                    String::new()
                } else {
                    names.get(index).cloned().unwrap_or_default()
                }
            })
            .collect::<Vec<_>>()
    });
    let kept = ramps.map(|ramps| {
        ramps
            .into_iter()
            .map(|ramp| ColorRamp {
                name: ramp.name,
                indices: ramp
                    .indices
                    .into_iter()
                    .filter(|&index| index < palette_len as i64)
                    .collect(),
            })
            .filter(|ramp| ramp.indices.len() >= 2)
            .collect::<Vec<_>>()
    });
    (
        fitted.filter(|names| names.iter().any(|name| !name.is_empty())),
        kept.filter(|ramps| !ramps.is_empty()),
    )
}

/// A stored tag or a tag option: what the tag rules read.
trait TagRange {
    fn tag_name(&self) -> &str;
    fn range(&self) -> (i64, i64);
}
impl TagRange for AnimationTag {
    fn tag_name(&self) -> &str {
        &self.name
    }
    fn range(&self) -> (i64, i64) {
        (self.from, self.to)
    }
}
impl TagRange for AnimationTagInput {
    fn tag_name(&self) -> &str {
        &self.name
    }
    fn range(&self) -> (i64, i64) {
        (self.from, self.to)
    }
}

fn tag_issues<T: TagRange>(tags: &[T], frame_count: usize) -> Option<Issue> {
    let issue = |message: String| Some(Issue::error("INVALID_TAGS", message));
    if tags.len() > MAX_TAGS {
        return issue(format!(
            "Tags must be a list of at most {MAX_TAGS} entries."
        ));
    }
    let mut names = HashSet::new();
    for tag in tags {
        let tag_name = tag.tag_name();
        if !name(tag_name) {
            return issue("Each tag needs a name.".to_string());
        }
        if !names.insert(tag_name) {
            return issue(format!("Tag names must be unique: {tag_name}."));
        }
        let (from, to) = tag.range();
        if !safe(from) || !safe(to) || from < 0 || to < from || to >= frame_count as i64 {
            return issue(format!(
                "Tag {tag_name} must cover existing frames with 0 <= from <= to."
            ));
        }
    }
    None
}

/// Index of the opaque palette color closest to hex, weighted for perceived brightness; never the transparent index 0.
pub fn nearest_color<S: AsRef<str>>(hex: &str, palette: &[S]) -> usize {
    let [r, g, b] = rgb_of(hex);
    let mut best = 1;
    let mut distance = f64::INFINITY;
    for (index, color) in palette.iter().enumerate().skip(1) {
        let [pr, pg, pb] = rgb_of(color.as_ref());
        let d = 2.0 * (pr - r).powi(2) + 4.0 * (pg - g).powi(2) + 3.0 * (pb - b).powi(2);
        if d < distance {
            distance = d;
            best = index;
        }
    }
    best
}

fn tileset_issues(tileset: &Tileset, width: i64, height: i64) -> Option<Issue> {
    let issue = |message: String| Some(Issue::error("INVALID_TILESET", message));
    let (tile_width, tile_height) = (tileset.tile_width, tileset.tile_height);
    if !safe(tile_width) || tile_width < 1 || !safe(tile_height) || tile_height < 1 {
        return issue("Tile width and height must be positive integers.".to_string());
    }
    if width % tile_width != 0 || height % tile_height != 0 {
        return issue(format!(
            "Canvas {width}×{height} must be a multiple of the tile size {tile_width}×{tile_height}."
        ));
    }
    if tileset.terrains.len() > MAX_TERRAINS
        || !tileset
            .terrains
            .iter()
            .all(|terrain| name(&terrain.name) && hex_color(&terrain.color))
    {
        return issue(format!(
            "Terrains need a name and #RRGGBB color; at most {MAX_TERRAINS}."
        ));
    }
    let count = i128::from(width / tile_width) * i128::from(height / tile_height);
    let mut seen = HashSet::new();
    let slots = active_slots(tileset.terrain_mode);
    let terrains = tileset.terrains.len() as i64;
    for tile in &tileset.tiles {
        let id = tile.id;
        if !safe(id) || id < 0 || i128::from(id) >= count || !seen.insert(id) {
            return issue(format!("Tile IDs must be unique and below {count}."));
        }
        if tile.name.as_deref().is_some_and(|text| !tile_text(text))
            || tile.kind.as_deref().is_some_and(|text| !tile_text(text))
        {
            return issue(format!(
                "Tile {id}: name and type need 1..{MAX_TILE_TEXT} characters."
            ));
        }
        if tile.probability.is_some_and(|probability| {
            !probability.is_finite() || !(0.0..=1000.0).contains(&probability)
        }) {
            return issue(format!("Tile {id}: probability must be in 0..1000."));
        }
        let inside_tile = |area: &Rect| {
            [area.x, area.y, area.width, area.height]
                .into_iter()
                .all(safe)
                && area.x >= 0
                && area.y >= 0
                && area.width >= 1
                && area.height >= 1
                && area.x + area.width <= tile_width
                && area.y + area.height <= tile_height
        };
        if tile
            .collision
            .as_ref()
            .is_some_and(|collision| collision.len() > 8 || !collision.iter().all(inside_tile))
        {
            return issue(format!(
                "Tile {id}: collision needs up to 8 rectangles inside the tile."
            ));
        }
        let read = |value: i64, slot: usize| {
            safe(value)
                && value >= 0
                && value <= terrains
                && (value == 0 || slot == CENTER || slots.contains(&slot))
        };
        if tile.terrain.as_ref().is_some_and(|terrain| {
            terrain.len() != TERRAIN_SLOTS
                || !terrain
                    .iter()
                    .enumerate()
                    .all(|(slot, &value)| read(value, slot))
        }) {
            return issue(format!(
                "Tile {id}: terrain needs {TERRAIN_SLOTS} values in 0..{terrains}, set only on positions the {} mode reads.",
                tileset.terrain_mode.as_str()
            ));
        }
    }
    None
}

/// Clears terrain values the mode ignores or whose terrain no longer exists; drops labels that end up empty.
fn clean_tile(mut tile: TileInfo, mode: TerrainMode, terrains: usize) -> TileInfo {
    let Some(terrain) = tile.terrain.take() else {
        return tile;
    };
    let slots = active_slots(mode);
    let terrain: Vec<i64> = terrain
        .iter()
        .enumerate()
        .map(|(slot, &value)| {
            if value <= terrains as i64 && (slot == CENTER || slots.contains(&slot)) {
                value
            } else {
                0
            }
        })
        .collect();
    if terrain.iter().any(|&value| value != 0) {
        tile.terrain = Some(terrain);
    }
    tile
}

fn normalize_tag(tag: &AnimationTagInput) -> AnimationTag {
    AnimationTag {
        name: tag.name.clone(),
        from: tag.from,
        to: tag.to,
        direction: tag.direction.unwrap_or(TagDirection::Forward),
        looping: tag.looping.unwrap_or(true),
    }
}

/// Pixelorama's rule: a frame inserted inside a tag or directly after its last frame extends it; earlier frames shift it.
pub fn insert_frame_into_tags(tags: &[AnimationTag], index: i64) -> Vec<AnimationTag> {
    tags.iter()
        .map(|tag| {
            if index > tag.from && index <= tag.to + 1 {
                AnimationTag {
                    to: tag.to + 1,
                    ..tag.clone()
                }
            } else if index <= tag.from {
                AnimationTag {
                    from: tag.from + 1,
                    to: tag.to + 1,
                    ..tag.clone()
                }
            } else {
                tag.clone()
            }
        })
        .collect()
}

/// Removing a frame shrinks the tags containing it; a tag that loses its only frame disappears.
pub fn remove_frame_from_tags(tags: &[AnimationTag], index: i64) -> Vec<AnimationTag> {
    tags.iter()
        .filter_map(|tag| {
            if index < tag.from {
                Some(AnimationTag {
                    from: tag.from - 1,
                    to: tag.to - 1,
                    ..tag.clone()
                })
            } else if index > tag.to {
                Some(tag.clone())
            } else if tag.from == tag.to {
                None
            } else {
                Some(AnimationTag {
                    to: tag.to - 1,
                    ..tag.clone()
                })
            }
        })
        .collect()
}

/// Pixels of a canvas, 0 when the size is not a valid one.
fn cell_count(width: i64, height: i64) -> usize {
    width
        .checked_mul(height)
        .and_then(|cells| usize::try_from(cells).ok())
        .unwrap_or(0)
}

/// Palette indices of the visible image of one frame: the topmost opaque pixel of the visible layers.
pub fn composite_indices(doc: &PixelDocument, frame: &PixelFrame) -> Vec<u8> {
    let mut result = vec![0u8; cell_count(doc.width, doc.height)];
    for layer in doc.layers.iter().filter(|layer| layer.visible) {
        let Some(pixels) = frame.cels.get(&layer.id) else {
            continue;
        };
        for (target, &pixel) in result.iter_mut().zip(pixels) {
            if pixel != 0 {
                *target = pixel;
            }
        }
    }
    result
}

/// RGBA bytes of one frame without validating the document first (renderUnchecked in TypeScript); composite validates.
pub fn render_frame(doc: &PixelDocument, frame: &PixelFrame) -> Vec<u8> {
    let mut colors = vec![[0u8; 4]; doc.palette.len()];
    for (color, hex) in colors.iter_mut().zip(&doc.palette).skip(1) {
        let [r, g, b] = rgb_of(hex);
        *color = [to_uint8(r), to_uint8(g), to_uint8(b), 255];
    }
    let indices = composite_indices(doc, frame);
    let mut result = vec![0u8; indices.len() * 4];
    for (pixel, &index) in result.as_chunks_mut::<4>().0.iter_mut().zip(&indices) {
        if index != 0
            && let Some(color) = colors.get(index as usize)
        {
            pixel.copy_from_slice(color);
        }
    }
    result
}

fn validate_structure(doc: &PixelDocument) -> ValidationReport {
    let mut issues: Vec<Issue> = Vec::new();
    let mut report = ValidationReport {
        valid: false,
        issues: Vec::new(),
        color_count: 0,
        opaque_pixels: 0,
        bounding_box: None,
        isolated_pixels: 0,
        stray_pixels: 0,
        frames: None,
    };
    if doc.schema_version != 2 {
        issues.push(Issue::error("INVALID_SCHEMA", "schemaVersion must be 2."));
    }
    if !positive_size(doc.width, doc.height) {
        issues.push(Issue::error("INVALID_SIZE", SIZE_MESSAGE));
    }
    if !safe(doc.max_colors) || doc.max_colors < 1 || doc.max_colors > MAX_COLORS {
        issues.push(Issue::error(
            "INVALID_COLOR_LIMIT",
            format!("maxColors must be an integer in 1..{MAX_COLORS}."),
        ));
    }
    issues.extend(palette_issues(
        &doc.palette,
        if safe(doc.max_colors) {
            doc.max_colors
        } else {
            MAX_COLORS
        },
    ));
    issues.extend(palette_info_issues(
        doc.palette_names.as_deref(),
        doc.ramps.as_deref(),
        doc.palette.len(),
    ));
    let pivot = doc.pivot;
    let within = |value: f64, edge: i64| value.is_finite() && value >= 0.0 && value <= edge as f64;
    if !within(pivot.x, doc.width) || !within(pivot.y, doc.height) {
        issues.push(Issue::error(
            "INVALID_PIVOT",
            "Pivot must use pixel coordinates inside the canvas edges.",
        ));
    }
    if doc.layers.is_empty() || doc.layers.len() > MAX_LAYERS {
        issues.push(Issue::error(
            "INVALID_LAYERS",
            format!("Document must contain 1..{MAX_LAYERS} layers."),
        ));
        report.issues = issues;
        return report;
    }
    let mut ids: IndexSet<&str> = IndexSet::new();
    for layer in &doc.layers {
        if !identifier(&layer.id) || ids.contains(layer.id.as_str()) {
            issues.push(Issue::error(
                "INVALID_LAYER_ID",
                "Layer IDs must be unique identifiers.",
            ));
        } else {
            ids.insert(&layer.id);
        }
        if !name(&layer.name) {
            issues.push(issue_at(
                "INVALID_LAYER",
                "Layer name, visibility or lock is invalid.".to_string(),
                Some(&layer.id),
                None,
            ));
        }
    }
    if doc.frames.is_empty() || doc.frames.len() > MAX_FRAMES {
        issues.push(Issue::error(
            "INVALID_FRAMES",
            format!("Document must contain 1..{MAX_FRAMES} frames."),
        ));
        report.issues = issues;
        return report;
    }
    let cells = doc.width.checked_mul(doc.height);
    let mut frame_ids: HashSet<&str> = HashSet::new();
    for frame in &doc.frames {
        if !identifier(&frame.id) || frame_ids.contains(frame.id.as_str()) {
            issues.push(Issue::error(
                "INVALID_FRAME_ID",
                "Frame IDs must be unique identifiers.",
            ));
        } else {
            frame_ids.insert(&frame.id);
        }
        if !duration(frame.duration_ms) {
            issues.push(issue_at(
                "INVALID_DURATION",
                format!("Frame duration must be an integer in {MIN_FRAME_MS}..{MAX_FRAME_MS} ms."),
                None,
                Some(&frame.id),
            ));
        }
        if frame.cels.len() != ids.len() || frame.cels.keys().any(|id| !ids.contains(id.as_str())) {
            issues.push(issue_at(
                "INVALID_CELS",
                "Each frame needs exactly one raster per layer.".to_string(),
                None,
                Some(&frame.id),
            ));
            continue;
        }
        for &id in &ids {
            let pixels = &frame.cels[id];
            let valid = cells == Some(pixels.len() as i64)
                && pixels
                    .iter()
                    .all(|&pixel| (pixel as usize) < doc.palette.len());
            if !valid {
                issues.push(issue_at(
                    "INVALID_PIXELS",
                    INVALID_PIXELS.to_string(),
                    Some(id),
                    Some(&frame.id),
                ));
            }
        }
    }
    issues.extend(tag_issues(&doc.tags, doc.frames.len()));
    if let Some(tileset) = &doc.tileset {
        issues.extend(tileset_issues(tileset, doc.width, doc.height));
    }
    report.valid = !issues.iter().any(|issue| issue.severity == Severity::Error);
    report.issues = issues;
    report
}

/// How many pixel positions a validation warning lists before it only counts the rest.
pub const LISTED_PIXELS: usize = 10;

/// "(1, 2), (5, 3) and 4 more": the first listed positions of a warning and the count of the others.
fn pixel_list(spots: &[String], total: i64) -> String {
    let listed = spots.join(", ");
    let rest = total - spots.len() as i64;
    if rest > 0 {
        format!("{listed} and {rest} more")
    } else {
        listed
    }
}

/// Checks a document's structure and reports colors, opaque pixels, bounds, isolated and stray pixels and per-frame
/// numbers. Warnings about single pixels name their positions, so they can be fixed without searching.
pub fn validate_document(doc: &PixelDocument) -> ValidationReport {
    let mut report = validate_structure(doc);
    if !report.valid {
        return report;
    }
    let (width, height) = (doc.width, doc.height);
    let mut colors = vec![false; doc.palette.len()];
    let mut frames = Vec::with_capacity(doc.frames.len());
    let (mut x0, mut y0, mut x1, mut y1) = (width, height, -1, -1);
    let several_frames = doc.frames.len() > 1;
    let (mut isolated_at, mut stray_at): (Vec<String>, Vec<String>) = (Vec::new(), Vec::new());
    for frame in &doc.frames {
        let indices = composite_indices(doc, frame);
        let index_at = |x: i64, y: i64| {
            ((0..width).contains(&x) && (0..height).contains(&y))
                .then(|| indices[(y * width + x) as usize])
        };
        let spot = |x: i64, y: i64| {
            if several_frames {
                format!("{} ({x}, {y})", frame.id)
            } else {
                format!("({x}, {y})")
            }
        };
        let mut opaque = 0;
        let (mut fx0, mut fy0, mut fx1, mut fy1) = (width, height, -1, -1);
        for (i, &index) in indices.iter().enumerate() {
            if index == 0 {
                continue;
            }
            opaque += 1;
            colors[index as usize] = true;
            let (x, y) = (i as i64 % width, i as i64 / width);
            (fx0, fy0, fx1, fy1) = (fx0.min(x), fy0.min(y), fx1.max(x), fy1.max(y));
            let around = |reach: i64, matches: &dyn Fn(u8) -> bool| {
                (-reach..=reach).any(|dy| {
                    (-reach..=reach).any(|dx| {
                        (dx != 0 || dy != 0) && index_at(x + dx, y + dy).is_some_and(matches)
                    })
                })
            };
            if !around(1, &|other| other != 0) {
                report.isolated_pixels += 1;
                if isolated_at.len() < LISTED_PIXELS {
                    isolated_at.push(spot(x, y));
                }
            } else if !around(2, &|other| other == index)
                // Sparse Bayer and diagonal patterns repeat at the same position in the next 4×4 tile.
                && index_at(x - 4, y) != Some(index)
                && index_at(x + 4, y) != Some(index)
                && index_at(x, y - 4) != Some(index)
                && index_at(x, y + 4) != Some(index)
            {
                report.stray_pixels += 1;
                if stray_at.len() < LISTED_PIXELS {
                    stray_at.push(spot(x, y));
                }
            }
        }
        report.opaque_pixels += opaque;
        let bounding_box = (fx1 >= 0).then(|| Rect::new(fx0, fy0, fx1 - fx0 + 1, fy1 - fy0 + 1));
        frames.push(FrameReport {
            frame_id: frame.id.clone(),
            opaque_pixels: opaque,
            bounding_box,
        });
        if fx1 >= 0 {
            (x0, y0, x1, y1) = (x0.min(fx0), y0.min(fy0), x1.max(fx1), y1.max(fy1));
        }
    }
    report.color_count = colors.iter().filter(|&&used| used).count() as i64;
    report.bounding_box = (x1 >= 0).then(|| Rect::new(x0, y0, x1 - x0 + 1, y1 - y0 + 1));
    if report.opaque_pixels == 0 {
        report.issues.push(Issue::warning(
            "EMPTY_ASSET",
            "Asset has no visible pixels.",
        ));
    } else {
        for frame in frames.iter().filter(|frame| frame.opaque_pixels == 0) {
            let mut issue = Issue::warning(
                "EMPTY_FRAME",
                format!("Frame {} has no visible pixels.", frame.frame_id),
            );
            issue.frame_id = Some(frame.frame_id.clone());
            report.issues.push(issue);
        }
    }
    report.frames = Some(frames);
    // Tiles repeat and meet their neighbors, so single pixels in one tile say little about the tiled image.
    if report.isolated_pixels > 0 && doc.tileset.is_none() {
        report.issues.push(Issue::warning(
            "ISOLATED_PIXELS",
            format!(
                "{} visible pixels have no opaque neighbor, at {}.",
                report.isolated_pixels,
                pixel_list(&isolated_at, report.isolated_pixels)
            ),
        ));
    }
    if report.stray_pixels > 0 && doc.tileset.is_none() {
        report.issues.push(Issue::warning(
            "STRAY_PIXELS",
            format!(
                "{} pixels have no pixel of their own color within two pixels (fine for intended details such as an eye or a highlight), at {}.",
                report.stray_pixels,
                pixel_list(&stray_at, report.stray_pixels)
            ),
        ));
    }
    if let Some(tileset) = &doc.tileset {
        let used: BTreeSet<i64> = tileset
            .tiles
            .iter()
            .flat_map(|tile| tile.terrain.iter().flatten().copied())
            .filter(|&terrain| terrain != 0)
            .collect();
        for terrain in used {
            let missing = missing_combinations(tileset, terrain).len();
            if missing > 0 {
                let terrain_name = usize::try_from(terrain - 1)
                    .ok()
                    .and_then(|index| tileset.terrains.get(index))
                    .map_or("undefined", |terrain| terrain.name.as_str());
                report.issues.push(Issue::warning(
                    "TERRAIN_INCOMPLETE",
                    format!("Terrain {terrain_name}: {missing} {} combinations against empty cells have no labeled tile.", tileset.terrain_mode.as_str()),
                ));
            }
        }
    }
    report
}

/// Fails with the first structural error of a document.
pub fn assert_document(doc: &PixelDocument) -> AppResult<()> {
    match validate_structure(doc)
        .issues
        .into_iter()
        .find(|issue| issue.severity == Severity::Error)
    {
        Some(issue) => Err(error_of(issue)),
        None => Ok(()),
    }
}

/// String(value) of JavaScript, for property keys.
fn js_string(value: Option<&Value>) -> String {
    match value {
        None => "undefined".to_string(),
        Some(Value::Null) => "null".to_string(),
        Some(Value::Bool(flag)) => flag.to_string(),
        Some(Value::Number(number)) => number.to_string(),
        Some(Value::String(text)) => text.clone(),
        Some(Value::Array(items)) => items
            .iter()
            .map(|item| {
                if item.is_null() {
                    String::new()
                } else {
                    js_string(Some(item))
                }
            })
            .collect::<Vec<_>>()
            .join(","),
        Some(Value::Object(_)) => "[object Object]".to_string(),
    }
}

/// Lifts a document stored before animation support (schemaVersion 1, one raster per layer) into the frame model
/// without changing a pixel. Anything else comes back untouched.
pub fn upgrade_document(doc: Value) -> Value {
    let legacy = match &doc {
        Value::Object(fields) => {
            fields.get("schemaVersion").and_then(Value::as_f64) == Some(1.0)
                && fields
                    .get("layers")
                    .and_then(Value::as_array)
                    .is_some_and(|layers| layers.iter().all(Value::is_object))
        }
        _ => false,
    };
    let Value::Object(mut fields) = doc else {
        return doc;
    };
    if !legacy {
        return Value::Object(fields);
    }
    let Some(Value::Array(layers)) = fields.shift_remove("layers") else {
        return Value::Object(fields);
    };
    fields.insert("schemaVersion".to_string(), Value::from(2));
    // Object.fromEntries: a repeated ID keeps its first position and its last raster; an undefined raster stays a key
    // until JavaScript writes the JSON, which leaves it out.
    let mut rasters: IndexMap<String, Option<Value>> = IndexMap::new();
    let layers: Vec<Value> = layers
        .into_iter()
        .map(|layer| {
            let Value::Object(mut layer) = layer else {
                return layer;
            };
            let pixels = layer.shift_remove("pixels");
            rasters.insert(js_string(layer.get("id")), pixels);
            Value::Object(layer)
        })
        .collect();
    let cels: Map<String, Value> = rasters
        .into_iter()
        .filter_map(|(key, pixels)| Some((key, pixels?)))
        .collect();
    fields.insert("layers".to_string(), Value::Array(layers));
    let mut frame = Map::new();
    frame.insert("id".to_string(), Value::from(FIRST_FRAME_ID));
    frame.insert("durationMs".to_string(), Value::from(DEFAULT_FRAME_MS));
    frame.insert("cels".to_string(), Value::Object(cels));
    fields.insert(
        "frames".to_string(),
        Value::Array(vec![Value::Object(frame)]),
    );
    fields.insert("tags".to_string(), Value::Array(Vec::new()));
    Value::Object(fields)
}

/// A new transparent document. Unset options get the defaults: DEFAULT_PALETTE, a "base" layer, one frame
/// "frame-1", no tags and the pivot in the middle.
pub fn create_document(input: &CreateDocumentInput) -> AppResult<PixelDocument> {
    require(
        positive_size(input.width, input.height),
        "INVALID_SIZE",
        || SIZE_MESSAGE.to_string(),
    )?;
    let palette = input
        .palette
        .clone()
        .unwrap_or_else(|| strings(&DEFAULT_PALETTE));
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
    let tags = input.tags.as_deref().unwrap_or(&[]);
    if let Some(issue) = tag_issues(tags, frame_options.len()) {
        return fail("INVALID_TAGS", issue.message);
    }
    let cells = input.width * input.height;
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
        tags: tags.iter().map(normalize_tag).collect(),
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
    let frame = match frame_id {
        None => doc.frames.first(),
        Some(id) => doc.frame(id),
    };
    frame.ok_or_else(|| {
        AppError::new(
            "UNKNOWN_FRAME",
            format!("Unknown frame: {}.", frame_id.unwrap_or("undefined")),
        )
    })
}

/// A layer with the raster of one frame, as drawing and rendering code sees it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RasterLayer<'a> {
    pub layer: &'a PixelLayer,
    /// Empty when the frame lacks the layer's raster, which a valid document never does.
    pub pixels: &'a [u8],
}

/// One frame with its rasters attached to the layers; borrows the document's rasters.
#[derive(Clone, Debug, PartialEq)]
pub struct FrameView<'a> {
    pub width: i64,
    pub height: i64,
    pub palette: &'a [String],
    pub layers: Vec<RasterLayer<'a>>,
}

pub fn frame_view<'a>(doc: &'a PixelDocument, frame_id: Option<&str>) -> AppResult<FrameView<'a>> {
    let frame = get_frame(doc, frame_id)?;
    let layers = doc
        .layers
        .iter()
        .map(|layer| RasterLayer {
            layer,
            pixels: frame.cels.get(&layer.id).map_or(&[][..], Vec::as_slice),
        })
        .collect();
    Ok(FrameView {
        width: doc.width,
        height: doc.height,
        palette: &doc.palette,
        layers,
    })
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
    Ok(Cow::Borrowed(
        frame.cels.get(layer_id).map_or(&[][..], Vec::as_slice),
    ))
}

/// Options of fill_region.
#[derive(Clone, Copy)]
pub struct FillOptions<'a> {
    /// false reaches every pixel of the start's index instead of only the 4-connected ones.
    pub contiguous: bool,
    /// The bound of the fill; None is the whole canvas.
    pub area: Option<Rect>,
    /// Pixels the fill may reach; None allows every pixel.
    pub writable: Option<&'a dyn Fn(i64, i64) -> bool>,
}

impl Default for FillOptions<'_> {
    fn default() -> Self {
        Self {
            contiguous: true,
            area: None,
            writable: None,
        }
    }
}

/// Where a fill from (x, y) reaches, as one flag per canvas cell: the 4-connected pixels of the start's index, or with
/// contiguous false every pixel of that index, inside area (default the canvas) and where writable allows. Pixels
/// outside either bound stop the flood. A start outside them reaches nothing.
pub fn fill_region(
    indices: &[u8],
    width: i64,
    height: i64,
    x: i64,
    y: i64,
    options: FillOptions,
) -> Vec<u8> {
    let mut region = vec![0u8; cell_count(width, height)];
    if width < 1 || height < 1 {
        return region;
    }
    let area = options.area.unwrap_or(Rect::new(0, 0, width, height));
    let cells = region.len();
    let position = |px: i64, py: i64| -> Option<usize> {
        let position = usize::try_from(py.checked_mul(width)?.checked_add(px)?).ok()?;
        (position < indices.len() && position < cells).then_some(position)
    };
    let Some(start) = position(x, y) else {
        return region;
    };
    let from = indices[start];
    let reaches = |px: i64, py: i64| {
        position(px, py).is_some_and(|at| indices[at] == from)
            && options.writable.is_none_or(|writable| writable(px, py))
    };
    if !area.contains(x, y) || !reaches(x, y) {
        return region;
    }
    if !options.contiguous {
        for py in area.y..area.y + area.height {
            for px in area.x..area.x + area.width {
                if reaches(px, py)
                    && let Some(at) = position(px, py)
                {
                    region[at] = 1;
                }
            }
        }
        return region;
    }
    let mut queue = vec![start];
    region[start] = 1;
    let mut next = 0;
    while next < queue.len() {
        let at = queue[next] as i64;
        next += 1;
        let (px, py) = (at % width, at / width);
        let mut neighbors = [None; 4];
        if px > area.x {
            neighbors[0] = Some((px - 1, py));
        }
        if px + 1 < area.x + area.width {
            neighbors[1] = Some((px + 1, py));
        }
        if py > area.y {
            neighbors[2] = Some((px, py - 1));
        }
        if py + 1 < area.y + area.height {
            neighbors[3] = Some((px, py + 1));
        }
        for (nx, ny) in neighbors.into_iter().flatten() {
            let Some(target) = position(nx, ny) else {
                continue;
            };
            if region[target] != 0 || !reaches(nx, ny) {
                continue;
            }
            region[target] = 1;
            queue.push(target);
        }
    }
    region
}

/// What a batch returns: the new document, what changed and its validation report.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct AppliedOperations {
    pub document: PixelDocument,
    pub diff: PixelDiff,
    pub validation: ValidationReport,
    /// Notes that did not stop the batch, such as opaque pixels clipped at the canvas edge.
    pub warnings: Vec<String>,
}

/// Reads another asset at its current revision, for a stamp with sourceAssetId (EditContext.resolveAsset).
pub type ResolveAsset<'a> = &'a dyn Fn(&str) -> AppResult<PixelDocument>;

/// Applies a batch atomically: every operation must succeed, the result must be valid and every changed pixel must lie
/// inside the edit scope. The input is never changed. An error inside the batch names its entry ("operations[i] (op): ").
pub fn apply_operations(
    original: &PixelDocument,
    operations: &[Operation],
    scope: &EditScope,
    resolve_asset: Option<ResolveAsset<'_>>,
) -> AppResult<AppliedOperations> {
    let edit = Edit::run(original, operations, scope, resolve_asset)?;
    let validation = validate_document(&edit.doc);
    if !validation.valid {
        let first = validation.issues.first();
        return fail(
            first.map_or("INVALID_DOCUMENT", |issue| issue.code.as_str()),
            first.map_or("Invalid operation result.", |issue| issue.message.as_str()),
        );
    }
    let diff = diff_documents(
        original,
        &edit.doc,
        &edit.allowed_layers,
        edit.allowed_frames.as_ref(),
        &edit.area,
    )?;
    Ok(AppliedOperations {
        document: edit.doc,
        diff,
        validation,
        warnings: edit.warnings,
    })
}

/// The raster a batch would produce, with the same validation, scope and atomicity as apply_operations but without a
/// diff; stamps from other assets are not available.
pub fn preview_operations(
    original: &PixelDocument,
    operations: &[Operation],
    scope: &EditScope,
) -> AppResult<PixelDocument> {
    let edit = Edit::run(original, operations, scope, None)?;
    assert_document(&edit.doc)?;
    Ok(edit.doc)
}

/// The pixels a batch may change: inside the scope rectangle and, with a mask, its "#" cells; everywhere without one.
struct WriteArea {
    rect: Option<Rect>,
    mask: Option<Vec<bool>>,
}

impl WriteArea {
    fn writable(&self, x: i64, y: i64) -> bool {
        let Some(rect) = self.rect else { return true };
        rect.contains(x, y)
            && self
                .mask
                .as_ref()
                .is_none_or(|mask| mask[((y - rect.y) * rect.width + x - rect.x) as usize])
    }
}

/// A color to paint with: the primary color where the pattern applies, elsewhere the secondary color or nothing.
#[derive(Clone, Copy)]
struct Ink {
    color: u8,
    secondary: Option<u8>,
    pattern: Pattern,
}

impl Ink {
    fn solid(color: u8) -> Self {
        Ink {
            color,
            secondary: None,
            pattern: Pattern::Solid,
        }
    }
    fn at(&self, x: i64, y: i64) -> Option<u8> {
        if pattern_at(self.pattern, x, y) {
            Some(self.color)
        } else {
            self.secondary
        }
    }
}

/// Clipped geometry may extend one canvas size beyond each edge.
fn near_canvas(x: i64, y: i64, width: i64, height: i64) -> bool {
    x >= -width && y >= -height && x < 2 * width && y < 2 * height
}

fn check_clip_point(x: i64, y: i64, width: i64, height: i64) -> AppResult<()> {
    require(near_canvas(x, y, width, height), "OUT_OF_BOUNDS", || {
        format!(
            "With clip, points may lie at most one canvas size beyond the {width}×{height} canvas."
        )
    })
}

/// One raster being drawn on, with the rules every write follows.
struct Pen<'a> {
    pixels: &'a mut [u8],
    width: i64,
    height: i64,
    area: &'a WriteArea,
    /// Drop opaque pixels beyond the canvas and count them, instead of failing.
    clip: bool,
    clipped: &'a mut i64,
    /// One bit per position across the 3×3 canvases reachable with clip, allocated on the first loss.
    clipped_positions: Vec<u8>,
}

impl Pen<'_> {
    fn inside(&self, x: i64, y: i64) -> bool {
        x >= 0 && y >= 0 && x < self.width && y < self.height
    }
    /// Position of a pixel inside the canvas.
    fn at(&self, x: i64, y: i64) -> usize {
        (y * self.width + x) as usize
    }
    fn get(&self, x: i64, y: i64) -> u8 {
        self.pixels[self.at(x, y)]
    }
    /// The same clipping limit applies to explicit points and destinations computed by moves and stamps.
    fn write(&mut self, x: i64, y: i64, value: u8) -> AppResult<()> {
        if !self.inside(x, y) {
            if self.clip {
                check_clip_point(x, y, self.width, self.height)?;
                if value != 0 {
                    if self.clipped_positions.is_empty() {
                        self.clipped_positions =
                            blank_raster((9 * self.width * self.height + 7) / 8)?;
                    }
                    let bit = ((y + self.height) * 3 * self.width + x + self.width) as usize;
                    let byte = &mut self.clipped_positions[bit / 8];
                    let mask = 1 << (bit % 8);
                    if *byte & mask == 0 {
                        *byte |= mask;
                        *self.clipped += 1;
                    }
                }
            } else if value != 0 {
                return fail(
                    "OUT_OF_BOUNDS",
                    format!(
                        "Operation would clip an opaque pixel at ({x}, {y}); the canvas is {}×{}.",
                        self.width, self.height
                    ),
                );
            }
            return Ok(());
        }
        let index = self.at(x, y);
        if self.pixels[index] == value {
            return Ok(());
        }
        require(self.area.writable(x, y), "SCOPE_VIOLATION", || {
            format!("Operation changes the pixel at ({x}, {y}) outside the edit rectangle or mask.")
        })?;
        self.pixels[index] = value;
        Ok(())
    }
    /// Paints one pixel with an ink; a pattern gap without a secondary color stays as it is.
    fn paint(&mut self, x: i64, y: i64, ink: &Ink) -> AppResult<()> {
        match ink.at(x, y) {
            Some(value) => self.write(x, y, value),
            None => Ok(()),
        }
    }
    /// A Bresenham line, both end points included. With clip the caller has checked the end points.
    fn line(&mut self, x1: i64, y1: i64, x2: i64, y2: i64, ink: &Ink) -> AppResult<()> {
        require(
            self.clip || (self.inside(x1, y1) && self.inside(x2, y2)),
            "OUT_OF_BOUNDS",
            || "Line endpoints must be inside the canvas.".to_string(),
        )?;
        for (x, y) in line_points(x1, y1, x2, y2) {
            self.paint(x, y, ink)?;
        }
        Ok(())
    }
}

/// The raster a drawing operation writes: a frame by position and a layer by ID.
struct Target {
    frame: usize,
    layer: String,
}

fn coordinate(value: i64) -> AppResult<i64> {
    if safe(value) {
        Ok(value)
    } else {
        fail("INVALID_COORDINATE", COORDINATE_ERROR)
    }
}

fn color(value: i64, palette_len: usize) -> AppResult<u8> {
    match u8::try_from(value) {
        Ok(index) if (index as usize) < palette_len => Ok(index),
        _ => fail(
            "INVALID_COLOR",
            format!(
                "Color {value} must be an existing palette index (0..{}).",
                palette_len as i64 - 1
            ),
        ),
    }
}

/// The eight neighbors of a pixel: sides first (top, left, right, bottom), then corners.
const NEIGHBORS: [(i64, i64); 8] = [
    (0, -1),
    (-1, 0),
    (1, 0),
    (0, 1),
    (-1, -1),
    (1, -1),
    (-1, 1),
    (1, 1),
];

/// The color `steps` shades darker than `index` along the first ramp that holds it, at most its darkest color.
fn ramp_shade(ramps: &[ColorRamp], index: u8, steps: i64) -> Option<u8> {
    ramps.iter().find_map(|ramp| {
        let at = ramp
            .indices
            .iter()
            .position(|&entry| entry == i64::from(index))?;
        Some(ramp.indices[(at as i64 - steps).max(0) as usize] as u8)
    })
}

fn check_rect(width: i64, height: i64, rect: &Rect, what: &str) -> AppResult<Rect> {
    let valid = [rect.x, rect.y, rect.width, rect.height]
        .into_iter()
        .all(safe)
        && rect.width >= 1
        && rect.height >= 1
        && rect.x >= 0
        && rect.y >= 0
        && rect.x + rect.width <= width
        && rect.y + rect.height <= height;
    if valid {
        return Ok(*rect);
    }
    fail(
        "INVALID_RECT",
        format!(
            "{what} (x {}, y {}, {}×{}) must have positive integer dimensions inside the {width}×{height} canvas.",
            rect.x, rect.y, rect.width, rect.height
        ),
    )
}

/// The palette index of one row symbol given as UTF-16 units, like rowIndex on the JavaScript string.
fn symbol_index(symbol: &[u16], encoding: RowEncoding) -> i64 {
    let mut buffer = [0u8; 2];
    if symbol.len() > buffer.len() {
        return -1;
    }
    for (byte, &unit) in buffer.iter_mut().zip(symbol) {
        match u8::try_from(unit) {
            Ok(ascii) if ascii.is_ascii() => *byte = ascii,
            _ => return -1,
        }
    }
    std::str::from_utf8(&buffer[..symbol.len()]).map_or(-1, |text| row_index(text, encoding))
}

enum Transform {
    Move(i64, i64),
    Copy(i64, i64),
    Flip(Axis),
    Rotate(i64),
}

/// A batch in progress: the copy being edited and what the edit scope allows.
struct Edit<'a> {
    doc: PixelDocument,
    scope: &'a EditScope,
    area: WriteArea,
    /// Layers the batch may write; layers it adds join them.
    allowed_layers: HashSet<String>,
    /// Frames the batch may write, None for every frame; frames it adds join them.
    allowed_frames: Option<HashSet<String>>,
    /// No rect and every layer and frame in scope, as at the start of the batch.
    full_scope: bool,
    resolve_asset: Option<ResolveAsset<'a>>,
    /// Whether the running operation asked for clip, and how many opaque pixels it clipped so far.
    clip: bool,
    clipped: i64,
    warnings: Vec<String>,
}

impl<'a> Edit<'a> {
    fn run(
        original: &PixelDocument,
        operations: &[Operation],
        scope: &'a EditScope,
        resolve_asset: Option<ResolveAsset<'a>>,
    ) -> AppResult<Self> {
        assert_document(original)?;
        require(
            (1..=MAX_OPERATIONS).contains(&operations.len()),
            "INVALID_BATCH",
            || format!("A batch must contain 1..{MAX_OPERATIONS} operations."),
        )?;
        let ids_valid = |ids: &[String], max: usize| {
            !ids.is_empty()
                && ids.len() <= max
                && ids.iter().all(|id| identifier(id))
                && unique(ids)
        };
        require(
            ids_valid(&scope.layer_ids, MAX_LAYERS),
            "INVALID_SCOPE",
            || "Scope must contain unique layer IDs.".to_string(),
        )?;
        require(
            scope
                .frame_ids
                .as_deref()
                .is_none_or(|ids| ids_valid(ids, MAX_FRAMES)),
            "INVALID_SCOPE",
            || "frameIds must contain unique frame IDs.".to_string(),
        )?;
        let doc = original.clone();
        let rect = match &scope.rect {
            Some(rect) => Some(check_rect(doc.width, doc.height, rect, "Rectangle")?),
            None => None,
        };
        let mask = match &scope.mask {
            None => None,
            Some(rows) => {
                let fits = rect.is_some_and(|rect| {
                    rows.len() as i64 == rect.height
                        && rows.iter().all(|row| {
                            !row.is_empty()
                                && row.bytes().all(|b| b == b'.' || b == b'#')
                                && row.len() as i64 == rect.width
                        })
                });
                require(fits, "INVALID_SCOPE", || {
                    "mask needs rect and one row of # (writable) and . (protected) per rect row."
                        .to_string()
                })?;
                Some(
                    rows.iter()
                        .flat_map(|row| row.bytes().map(|b| b == b'#'))
                        .collect(),
                )
            }
        };
        require(
            scope.layer_ids.iter().all(|id| doc.layer(id).is_some()),
            "INVALID_SCOPE",
            || "Scope contains an unknown layer.".to_string(),
        )?;
        require(
            scope
                .frame_ids
                .as_ref()
                .is_none_or(|ids| ids.iter().all(|id| doc.frame(id).is_some())),
            "INVALID_SCOPE",
            || "Scope contains an unknown frame.".to_string(),
        )?;
        let mut edit = Edit {
            doc,
            scope,
            area: WriteArea { rect, mask },
            allowed_layers: scope.layer_ids.iter().cloned().collect(),
            allowed_frames: scope
                .frame_ids
                .as_ref()
                .map(|ids| ids.iter().cloned().collect()),
            full_scope: false,
            resolve_asset,
            clip: false,
            clipped: 0,
            warnings: Vec::new(),
        };
        edit.full_scope = edit.area.rect.is_none() && edit.all_layers() && edit.all_frames();
        for (index, operation) in operations.iter().enumerate() {
            edit.clip = operation.draw().is_some_and(|draw| draw.clip == Some(true));
            edit.clipped = 0;
            // Names the failing operation, so an agent can fix one entry of a rejected batch instead of guessing.
            edit.operation(operation)
                .map_err(|error| error.at_operation(index, Some(operation.name())))?;
            if edit.clipped > 0 {
                edit.warnings.push(format!(
                    "operations[{index}] ({}): {} opaque pixels beyond the {}×{} canvas were clipped.",
                    operation.name(),
                    edit.clipped,
                    edit.doc.width,
                    edit.doc.height
                ));
            }
        }
        Ok(edit)
    }

    fn all_layers(&self) -> bool {
        self.doc
            .layers
            .iter()
            .all(|layer| self.allowed_layers.contains(&layer.id))
    }
    fn all_frames(&self) -> bool {
        self.allowed_frames.as_ref().is_none_or(|allowed| {
            self.doc
                .frames
                .iter()
                .all(|frame| allowed.contains(&frame.id))
        })
    }
    fn frame_allowed(&self, id: &str) -> bool {
        self.allowed_frames
            .as_ref()
            .is_none_or(|allowed| allowed.contains(id))
    }
    fn canvas(&self) -> Rect {
        Rect::new(0, 0, self.doc.width, self.doc.height)
    }
    fn cells(&self) -> i64 {
        self.doc.width * self.doc.height
    }
    fn check(&self, rect: &Rect, what: &str) -> AppResult<Rect> {
        check_rect(self.doc.width, self.doc.height, rect, what)
    }
    /// Bound vertices before rasterizing edges, even when the ink is transparent.
    fn clip_point(&self, x: i64, y: i64) -> AppResult<(i64, i64)> {
        let (x, y) = (coordinate(x)?, coordinate(y)?);
        if self.clip {
            check_clip_point(x, y, self.doc.width, self.doc.height)?;
        }
        Ok((x, y))
    }
    /// Validate the whole stamp, including transparent borders skipped in over mode.
    fn stamp_offset(&self, area: Rect, dx: Option<i64>, dy: Option<i64>) -> AppResult<(i64, i64)> {
        let (dx, dy) = (coordinate(dx.unwrap_or(0))?, coordinate(dy.unwrap_or(0))?);
        if self.clip {
            let (x, y) = (area.x + dx, area.y + dy);
            check_clip_point(x, y, self.doc.width, self.doc.height)?;
            check_clip_point(
                x + area.width - 1,
                y + area.height - 1,
                self.doc.width,
                self.doc.height,
            )?;
        }
        Ok((dx, dy))
    }
    /// The box of a shape: on the canvas, or with clip at most one canvas size beyond its edges.
    fn shape_rect(&self, rect: &Rect, what: &str) -> AppResult<Rect> {
        if !self.clip {
            return self.check(rect, what);
        }
        let (width, height) = (self.doc.width, self.doc.height);
        let valid = [rect.x, rect.y, rect.width, rect.height]
            .into_iter()
            .all(safe)
            && rect.width >= 1
            && rect.height >= 1
            && near_canvas(rect.x, rect.y, width, height)
            && rect.x + rect.width <= 2 * width
            && rect.y + rect.height <= 2 * height;
        if valid {
            return Ok(*rect);
        }
        fail(
            "INVALID_RECT",
            format!(
                "{what} (x {}, y {}, {}×{}) must have positive integer dimensions and reach at most one canvas size beyond the {width}×{height} canvas with clip.",
                rect.x, rect.y, rect.width, rect.height
            ),
        )
    }
    /// A primary color, optionally patterned with a secondary color for the gaps.
    fn ink(&self, value: i64, pattern: Option<Pattern>, secondary: Option<i64>) -> AppResult<Ink> {
        let palette_len = self.doc.palette.len();
        Ok(Ink {
            color: color(value, palette_len)?,
            secondary: secondary
                .map(|value| color(value, palette_len))
                .transpose()?,
            pattern: pattern.unwrap_or(Pattern::Solid),
        })
    }
    /// A rectangle of the operation, or the whole canvas.
    fn area_or_canvas(&self, rect: &Option<Rect>) -> AppResult<Rect> {
        match rect {
            Some(rect) => self.check(rect, "Rectangle"),
            None => Ok(self.canvas()),
        }
    }
    fn require_layer_changes(&self) -> AppResult<()> {
        require(
            self.full_scope && self.scope.allow_layer_changes == Some(true),
            "LAYER_CHANGE_FORBIDDEN",
            || {
                "Layer and document metadata changes require full scope and allowLayerChanges."
                    .to_string()
            },
        )
    }
    fn require_frame_changes(&self) -> AppResult<()> {
        require(
            self.area.rect.is_none()
                && self.all_layers()
                && self.scope.allow_frame_changes == Some(true),
            "FRAME_CHANGE_FORBIDDEN",
            || {
                "Frame, timing and tag changes require every layer in scope, no rect and allowFrameChanges.".to_string()
            },
        )
    }
    fn require_tileset(&self) -> AppResult<()> {
        require(self.doc.tileset.is_some(), "NO_TILESET", || {
            "This asset has no tile grid; set one with the tileset operation.".to_string()
        })
    }

    /// A layer by ID that the batch may use; writable also requires it to be unlocked.
    fn layer_for(&self, id: &str, writable: bool) -> AppResult<usize> {
        let index = self
            .doc
            .layers
            .iter()
            .position(|layer| layer.id == id)
            .ok_or_else(|| AppError::new("UNKNOWN_LAYER", format!("Unknown layer: {id}.")))?;
        require(self.allowed_layers.contains(id), "SCOPE_VIOLATION", || {
            format!("Layer {id} is outside the edit scope.")
        })?;
        if writable {
            require(!self.doc.layers[index].locked, "LAYER_LOCKED", || {
                format!("Layer {id} is locked.")
            })?;
        }
        Ok(index)
    }
    /// A frame by ID; without one, the only frame of the scope or of the document. writable requires it in scope.
    fn frame_for(&self, value: Option<&str>, writable: bool) -> AppResult<usize> {
        let id = match value {
            Some(id) => id,
            None => match self.scope.frame_ids.as_deref() {
                Some([only]) => only.as_str(),
                _ if self.doc.frames.len() == 1 => self.doc.frames[0].id.as_str(),
                _ => {
                    return fail(
                        "FRAME_REQUIRED",
                        "frameId is required when several frames are editable.",
                    );
                }
            },
        };
        let index = self
            .doc
            .frames
            .iter()
            .position(|frame| frame.id == id)
            .ok_or_else(|| AppError::new("UNKNOWN_FRAME", format!("Unknown frame: {id}.")))?;
        if writable {
            require(self.frame_allowed(id), "SCOPE_VIOLATION", || {
                format!("Frame {id} is outside the edit scope.")
            })?;
        }
        Ok(index)
    }
    fn raster(&self, layer_id: &str, frame_id: Option<&str>) -> AppResult<Target> {
        let layer = self.layer_for(layer_id, true)?;
        let frame = self.frame_for(frame_id, true)?;
        Ok(Target {
            frame,
            layer: self.doc.layers[layer].id.clone(),
        })
    }
    fn pixels(&self, target: &Target) -> &[u8] {
        self.doc.frames[target.frame]
            .cels
            .get(&target.layer)
            .expect("every frame keeps one raster per layer")
    }
    fn pen(&mut self, target: &Target) -> Pen<'_> {
        let (width, height) = (self.doc.width, self.doc.height);
        let pixels = self.doc.frames[target.frame]
            .cels
            .get_mut(&target.layer)
            .expect("every frame keeps one raster per layer");
        Pen {
            pixels,
            width,
            height,
            area: &self.area,
            clip: self.clip,
            clipped: &mut self.clipped,
            clipped_positions: Vec::new(),
        }
    }
    fn new_frame_id(&self, id: &str) -> AppResult<String> {
        require(identifier(id), "INVALID_FRAME_ID", || {
            "New frame needs a valid ID.".to_string()
        })?;
        require(
            self.doc.frames.len() < MAX_FRAMES && self.doc.frame(id).is_none(),
            "INVALID_FRAMES",
            || "Frame limit exceeded or ID already exists.".to_string(),
        )?;
        Ok(id.to_string())
    }
    fn insertion_index(&self, value: Option<i64>, fallback: usize) -> AppResult<usize> {
        let index = value.unwrap_or(fallback as i64);
        let count = self.doc.frames.len();
        require(
            safe(index) && index >= 0 && index <= count as i64,
            "INVALID_FRAMES",
            || format!("Frame index must be in 0..{count}."),
        )?;
        Ok(index as usize)
    }
    fn insert_frame(&mut self, index: usize, frame: PixelFrame) {
        if let Some(allowed) = &mut self.allowed_frames {
            allowed.insert(frame.id.clone());
        }
        self.doc.frames.insert(index, frame);
        self.doc.tags = insert_frame_into_tags(&self.doc.tags, index as i64);
    }
    /// A transparent raster for every layer, in layer order.
    fn blank_cels(&self) -> AppResult<IndexMap<String, Vec<u8>>> {
        let cells = self.cells();
        self.doc
            .layers
            .iter()
            .map(|layer| Ok((layer.id.clone(), blank_raster(cells)?)))
            .collect()
    }

    /// Runs one entry of the batch; a drawing operation with frameIds runs once per frame. "all" is resolved when it
    /// runs, so frames added earlier in the batch count.
    fn operation(&mut self, operation: &Operation) -> AppResult<()> {
        let frames = match operation.draw() {
            Some(Draw {
                frame_id,
                frame_ids: Some(frame_ids),
                ..
            }) => {
                require(frame_id.is_none(), "INVALID_OPERATION", || {
                    "Give frameId or frameIds, not both.".to_string()
                })?;
                match frame_ids {
                    FrameIds::All => self
                        .doc
                        .frames
                        .iter()
                        .filter(|frame| self.frame_allowed(&frame.id))
                        .map(|frame| frame.id.clone())
                        .collect(),
                    FrameIds::List(ids) => {
                        let valid = !ids.is_empty()
                            && ids.len() <= MAX_FRAMES
                            && ids.iter().all(|id| identifier(id))
                            && unique(ids);
                        require(valid, "INVALID_FRAMES", || {
                            "frameIds must list unique frame IDs or be \"all\".".to_string()
                        })?;
                        ids.clone()
                    }
                }
            }
            _ => return self.execute(operation, None),
        };
        for frame_id in &frames {
            self.execute(operation, Some(frame_id))?;
        }
        Ok(())
    }

    fn execute(&mut self, operation: &Operation, frame_override: Option<&str>) -> AppResult<()> {
        let frame =
            frame_override.or_else(|| operation.draw().and_then(|draw| draw.frame_id.as_deref()));
        match operation {
            Operation::Pixels { draw, points } => {
                let target = self.raster(&draw.layer_id, frame)?;
                require(!points.is_empty(), "INVALID_POINTS", || {
                    "Pixel batches must contain at least one point.".to_string()
                })?;
                let palette_len = self.doc.palette.len();
                let mut pen = self.pen(&target);
                for &[x, y, value] in points {
                    pen.write(coordinate(x)?, coordinate(y)?, color(value, palette_len)?)?;
                }
            }
            Operation::Patch {
                draw,
                x,
                y,
                width,
                height,
                pixels,
            } => {
                let target = self.raster(&draw.layer_id, frame)?;
                let area = self.shape_rect(&Rect::new(*x, *y, *width, *height), "Rectangle")?;
                let count = area.width * area.height;
                require(pixels.len() as i64 == count, "INVALID_PATCH", || {
                    format!(
                        "Patch needs {}×{} = {count} pixels, got {}.",
                        area.width,
                        area.height,
                        pixels.len()
                    )
                })?;
                let palette_len = self.doc.palette.len();
                let mut pen = self.pen(&target);
                for (i, &value) in pixels.iter().enumerate() {
                    let i = i as i64;
                    pen.write(
                        area.x + i % area.width,
                        area.y + i / area.width,
                        color(value, palette_len)?,
                    )?;
                }
            }
            Operation::Rows {
                draw,
                x,
                y,
                rows,
                mode,
                encoding,
            } => self.rows(draw, frame, *x, *y, rows, *mode, *encoding)?,
            Operation::Line {
                draw,
                x1,
                y1,
                x2,
                y2,
                color: value,
            } => {
                let target = self.raster(&draw.layer_id, frame)?;
                let ((x1, y1), (x2, y2)) = (self.clip_point(*x1, *y1)?, self.clip_point(*x2, *y2)?);
                let value = color(*value, self.doc.palette.len())?;
                self.pen(&target).line(x1, y1, x2, y2, &Ink::solid(value))?;
            }
            Operation::Rect {
                draw,
                x,
                y,
                width,
                height,
                color: value,
                filled,
                pattern,
                secondary,
            } => self.rect_or_ellipse(
                draw,
                frame,
                Rect::new(*x, *y, *width, *height),
                (*value, *pattern, *secondary),
                *filled,
                false,
            )?,
            Operation::Ellipse {
                draw,
                x,
                y,
                width,
                height,
                color: value,
                filled,
                pattern,
                secondary,
            } => self.rect_or_ellipse(
                draw,
                frame,
                Rect::new(*x, *y, *width, *height),
                (*value, *pattern, *secondary),
                *filled,
                true,
            )?,
            Operation::Polygon {
                draw,
                points,
                color: value,
                filled,
                pattern,
                secondary,
            } => self.polygon(draw, frame, points, (*value, *pattern, *secondary), *filled)?,
            Operation::Curve {
                draw,
                points,
                color: value,
            } => self.curve(draw, frame, points, *value)?,
            Operation::Fill {
                draw,
                x,
                y,
                color: value,
                reference,
                contiguous,
                pattern,
                secondary,
            } => self.fill(
                draw,
                frame,
                (*x, *y),
                (*value, *pattern, *secondary),
                *reference,
                *contiguous,
            )?,
            Operation::Gradient {
                draw,
                x,
                y,
                width,
                height,
                colors,
                direction,
                dither,
                preserve_transparency,
            } => self.gradient(
                draw,
                frame,
                Rect::new(*x, *y, *width, *height),
                colors,
                direction.unwrap_or(Direction::Down),
                (*dither != Some(false), *preserve_transparency == Some(true)),
            )?,
            Operation::Move { draw, dx, dy, rect } => {
                self.transform(draw, frame, rect, Transform::Move(*dx, *dy))?
            }
            Operation::Copy { draw, dx, dy, rect } => {
                self.transform(draw, frame, rect, Transform::Copy(*dx, *dy))?
            }
            Operation::Flip { draw, axis, rect } => {
                self.transform(draw, frame, rect, Transform::Flip(*axis))?
            }
            Operation::Rotate { draw, turns, rect } => {
                self.transform(draw, frame, rect, Transform::Rotate(*turns))?
            }
            Operation::Stamp {
                draw,
                source_asset_id,
                source_layer_id,
                source_frame_id,
                rect,
                dx,
                dy,
                mode,
                color_match,
            } => {
                let target = self.raster(&draw.layer_id, frame)?;
                let replace = *mode == Some(StampMode::Replace);
                match source_asset_id {
                    Some(asset_id) => self.stamp_asset(
                        &target,
                        asset_id,
                        source_layer_id.as_deref(),
                        source_frame_id.as_deref(),
                        rect,
                        *dx,
                        *dy,
                        replace,
                        *color_match,
                    )?,
                    None => {
                        // Reading another layer or frame does not need write scope, like a composite fill reference.
                        let source_layer = source_layer_id.as_deref().unwrap_or(&draw.layer_id);
                        require(
                            self.doc.layer(source_layer).is_some(),
                            "UNKNOWN_LAYER",
                            || format!("Unknown layer: {source_layer}."),
                        )?;
                        let source_frame = match source_frame_id {
                            None => target.frame,
                            Some(id) => self.frame_for(Some(id), false)?,
                        };
                        let area = self.area_or_canvas(rect)?;
                        let (dx, dy) = self.stamp_offset(area, *dx, *dy)?;
                        let source = self.doc.frames[source_frame]
                            .cels
                            .get(source_layer)
                            .expect("every frame keeps one raster per layer")
                            .clone();
                        let width = self.doc.width;
                        let mut pen = self.pen(&target);
                        for y in area.y..area.y + area.height {
                            for x in area.x..area.x + area.width {
                                let value = source[(y * width + x) as usize];
                                if !replace && value == 0 {
                                    continue;
                                }
                                pen.write(x + dx, y + dy, value)?;
                            }
                        }
                    }
                }
            }
            Operation::Replace {
                draw,
                from,
                to,
                rect,
            } => {
                let target = self.raster(&draw.layer_id, frame)?;
                let palette_len = self.doc.palette.len();
                let (from, to) = (color(*from, palette_len)?, color(*to, palette_len)?);
                let area = match rect {
                    Some(rect) => self.check(rect, "Rectangle")?,
                    None => self.area.rect.unwrap_or(self.canvas()),
                };
                let mut pen = self.pen(&target);
                for y in area.y..area.y + area.height {
                    for x in area.x..area.x + area.width {
                        if pen.get(x, y) == from && pen.area.writable(x, y) {
                            pen.write(x, y, to)?;
                        }
                    }
                }
            }
            Operation::Outline {
                draw,
                color: value,
                rect,
                reference,
                corners,
                darken,
            } => self.outline(draw, frame, *value, rect, *reference, (*corners, *darken))?,
            Operation::Shift { draw, dx, dy, rect } => {
                // Offsets with wrap-around, like an image offset filter, to bring tile edges into the middle.
                let target = self.raster(&draw.layer_id, frame)?;
                let area = self.area_or_canvas(rect)?;
                let (dx, dy) = (coordinate(*dx)?, coordinate(*dy)?);
                let source = self.pixels(&target).to_vec();
                let width = self.doc.width;
                let mut pen = self.pen(&target);
                for y in 0..area.height {
                    for x in 0..area.width {
                        let value = source[((area.y + y) * width + area.x + x) as usize];
                        pen.write(
                            area.x + (x + dx).rem_euclid(area.width),
                            area.y + (y + dy).rem_euclid(area.height),
                            value,
                        )?;
                    }
                }
            }
            Operation::Autotile {
                draw,
                template,
                x,
                y,
                terrain,
            } => self.autotile(draw, frame, *template, *x, *y, *terrain)?,
            Operation::Tileset {
                tile_width,
                tile_height,
                terrain_mode,
                terrains,
            } => self.tileset(
                *tile_width,
                *tile_height,
                *terrain_mode,
                terrains.as_deref(),
            )?,
            Operation::RemoveTileset { .. } => {
                self.require_layer_changes()?;
                self.require_tileset()?;
                self.doc.tileset = None;
            }
            Operation::TileProperties { tiles } => self.tile_properties(tiles)?,
            Operation::AddLayer {
                id,
                name: layer_name,
            } => {
                self.require_layer_changes()?;
                require(identifier(id) && name(layer_name), "INVALID_LAYER", || {
                    "New layer needs a valid ID and name.".to_string()
                })?;
                require(
                    self.doc.layers.len() < MAX_LAYERS && self.doc.layer(id).is_none(),
                    "INVALID_LAYERS",
                    || "Layer limit exceeded or ID already exists.".to_string(),
                )?;
                self.doc.layers.push(PixelLayer {
                    id: id.clone(),
                    name: layer_name.clone(),
                    visible: true,
                    locked: false,
                });
                let cells = self.cells();
                for frame in &mut self.doc.frames {
                    frame.cels.insert(id.clone(), blank_raster(cells)?);
                }
                self.allowed_layers.insert(id.clone());
            }
            Operation::DuplicateLayer {
                layer_id,
                id,
                name: layer_name,
            } => {
                self.require_layer_changes()?;
                let source = self.layer_for(layer_id, false)?;
                require(identifier(id) && name(layer_name), "INVALID_LAYER", || {
                    "New layer needs a valid ID and name.".to_string()
                })?;
                require(
                    self.doc.layers.len() < MAX_LAYERS && self.doc.layer(id).is_none(),
                    "INVALID_LAYERS",
                    || "Layer limit exceeded or ID already exists.".to_string(),
                )?;
                let copy = PixelLayer {
                    id: id.clone(),
                    name: layer_name.clone(),
                    ..self.doc.layers[source].clone()
                };
                let source_id = self.doc.layers[source].id.clone();
                self.doc.layers.insert(source + 1, copy);
                for frame in &mut self.doc.frames {
                    let pixels = frame
                        .cels
                        .get(&source_id)
                        .expect("every frame keeps one raster per layer")
                        .clone();
                    frame.cels.insert(id.clone(), pixels);
                }
                self.allowed_layers.insert(id.clone());
            }
            Operation::RemoveLayer { layer_id } => {
                self.require_layer_changes()?;
                self.layer_for(layer_id, true)?;
                require(self.doc.layers.len() > 1, "INVALID_LAYERS", || {
                    "Cannot remove the last layer.".to_string()
                })?;
                self.doc.layers.retain(|layer| &layer.id != layer_id);
                for frame in &mut self.doc.frames {
                    frame.cels.shift_remove(layer_id);
                }
            }
            Operation::UpdateLayer {
                layer_id,
                name: layer_name,
                visible,
                locked,
            } => {
                self.require_layer_changes()?;
                let index = self.layer_for(layer_id, false)?;
                if let Some(layer_name) = layer_name {
                    require(name(layer_name), "INVALID_LAYER", || {
                        "Invalid layer name.".to_string()
                    })?;
                    self.doc.layers[index].name = layer_name.clone();
                }
                if let Some(visible) = visible {
                    self.doc.layers[index].visible = *visible;
                }
                if let Some(locked) = locked {
                    self.doc.layers[index].locked = *locked;
                }
            }
            Operation::ReorderLayers { layer_ids } => {
                self.require_layer_changes()?;
                let complete = layer_ids.len() == self.doc.layers.len()
                    && unique(layer_ids)
                    && layer_ids.iter().all(|id| self.doc.layer(id).is_some());
                require(complete, "INVALID_LAYERS", || {
                    "Reorder must contain every layer exactly once.".to_string()
                })?;
                let mut layers: HashMap<String, PixelLayer> = self
                    .doc
                    .layers
                    .drain(..)
                    .map(|layer| (layer.id.clone(), layer))
                    .collect();
                self.doc.layers = layer_ids
                    .iter()
                    .filter_map(|id| layers.remove(id))
                    .collect();
            }
            Operation::MergeLayers { layer_ids } => self.merge_layers(layer_ids)?,
            Operation::ResizeCanvas {
                width,
                height,
                offset_x,
                offset_y,
            } => self.resize_canvas(*width, *height, *offset_x, *offset_y)?,
            Operation::AddFrame {
                id,
                index,
                duration_ms,
            } => {
                self.require_frame_changes()?;
                let id = self.new_frame_id(id)?;
                let index = self.insertion_index(*index, self.doc.frames.len())?;
                require(duration_ms.is_none_or(duration), "INVALID_DURATION", || {
                    format!(
                        "Frame duration must be an integer in {MIN_FRAME_MS}..{MAX_FRAME_MS} ms."
                    )
                })?;
                let cels = self.blank_cels()?;
                self.insert_frame(
                    index,
                    PixelFrame {
                        id,
                        duration_ms: duration_ms.unwrap_or(DEFAULT_FRAME_MS),
                        cels,
                    },
                );
            }
            Operation::DuplicateFrame {
                frame_id,
                id,
                index,
            } => {
                self.require_frame_changes()?;
                let source = self.frame_for(Some(frame_id), false)?;
                let id = self.new_frame_id(id)?;
                let index = self.insertion_index(*index, source + 1)?;
                let source = &self.doc.frames[source];
                let frame = PixelFrame {
                    id,
                    duration_ms: source.duration_ms,
                    cels: source.cels.clone(),
                };
                self.insert_frame(index, frame);
            }
            Operation::RemoveFrame { frame_id } => {
                self.require_frame_changes()?;
                let index = self.frame_for(Some(frame_id), true)?;
                require(self.doc.frames.len() > 1, "INVALID_FRAMES", || {
                    "Cannot remove the last frame.".to_string()
                })?;
                self.doc.frames.remove(index);
                self.doc.tags = remove_frame_from_tags(&self.doc.tags, index as i64);
            }
            Operation::ReorderFrames { frame_ids } => {
                self.require_frame_changes()?;
                require(self.all_frames(), "SCOPE_VIOLATION", || {
                    "Reordering frames requires every frame in scope.".to_string()
                })?;
                let complete = frame_ids.len() == self.doc.frames.len()
                    && unique(frame_ids)
                    && frame_ids.iter().all(|id| self.doc.frame(id).is_some());
                require(complete, "INVALID_FRAMES", || {
                    "Reorder must contain every frame exactly once.".to_string()
                })?;
                let mut frames: HashMap<String, PixelFrame> = self
                    .doc
                    .frames
                    .drain(..)
                    .map(|frame| (frame.id.clone(), frame))
                    .collect();
                self.doc.frames = frame_ids
                    .iter()
                    .filter_map(|id| frames.remove(id))
                    .collect();
            }
            Operation::FrameDuration {
                frame_ids,
                duration_ms,
            } => {
                self.require_frame_changes()?;
                require(
                    !frame_ids.is_empty() && unique(frame_ids),
                    "INVALID_FRAMES",
                    || "frameIds must list unique frames.".to_string(),
                )?;
                require(duration(*duration_ms), "INVALID_DURATION", || {
                    format!(
                        "Frame duration must be an integer in {MIN_FRAME_MS}..{MAX_FRAME_MS} ms."
                    )
                })?;
                for id in frame_ids {
                    let index = self.frame_for(Some(id), true)?;
                    self.doc.frames[index].duration_ms = *duration_ms;
                }
            }
            Operation::SetTags { tags } => {
                self.require_frame_changes()?;
                if let Some(issue) = tag_issues(tags, self.doc.frames.len()) {
                    return fail("INVALID_TAGS", issue.message);
                }
                self.doc.tags = tags.iter().map(normalize_tag).collect();
            }
            Operation::Palette {
                colors,
                remap,
                max_colors,
                names,
                ramps,
            } => self.palette(
                colors,
                *remap,
                *max_colors,
                names.as_deref(),
                ramps.as_deref(),
            )?,
            Operation::PaletteNames { names, ramps } => {
                self.require_layer_changes()?;
                require(
                    names.is_some() || ramps.is_some(),
                    "INVALID_PALETTE_NAMES",
                    || "palette_names needs names or ramps.".to_string(),
                )?;
                let palette_len = self.doc.palette.len();
                let mut list = self
                    .doc
                    .palette_names
                    .clone()
                    .unwrap_or_else(|| vec![String::new(); palette_len]);
                for entry in names.iter().flatten() {
                    let valid = entry.index >= 1
                        && entry.index < palette_len as i64
                        && entry
                            .name
                            .as_deref()
                            .is_none_or(|text| js_length(text) <= MAX_COLOR_NAME);
                    require(valid, "INVALID_PALETTE_NAMES", || {
                        format!(
                            "Each name needs an opaque palette index below {palette_len} and a text of at most {MAX_COLOR_NAME} characters or null."
                        )
                    })?;
                    let index = entry.index as usize;
                    if list.len() <= index {
                        list.resize(index + 1, String::new());
                    }
                    list[index] = entry.name.clone().unwrap_or_default();
                }
                let ramps = ramps.clone().or_else(|| self.doc.ramps.clone());
                if let Some(issue) = palette_info_issues(Some(&list), ramps.as_deref(), palette_len)
                {
                    return fail("INVALID_PALETTE_NAMES", issue.message);
                }
                (self.doc.palette_names, self.doc.ramps) =
                    fit_palette_info(Some(list), ramps, palette_len);
            }
            Operation::Pivot { x, y } => {
                self.require_layer_changes()?;
                let within = |value: f64, edge: i64| {
                    value.is_finite() && value >= 0.0 && value <= edge as f64
                };
                require(
                    within(*x, self.doc.width) && within(*y, self.doc.height),
                    "INVALID_PIVOT",
                    || "Pivot must lie within canvas edges.".to_string(),
                )?;
                self.doc.pivot = Pivot { x: *x, y: *y };
            }
        }
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    fn rows(
        &mut self,
        draw: &Draw,
        frame: Option<&str>,
        x: i64,
        y: i64,
        rows: &[String],
        mode: Option<RowsMode>,
        encoding: Option<RowEncoding>,
    ) -> AppResult<()> {
        let target = self.raster(&draw.layer_id, frame)?;
        let encoding = encoding.unwrap_or(RowEncoding::Char);
        let step = if encoding == RowEncoding::Hex { 2 } else { 1 };
        // Rows are measured and cut like JavaScript strings, in UTF-16 units.
        let rows: Vec<Vec<u16>> = rows
            .iter()
            .map(|row| row.encode_utf16().collect())
            .collect();
        require(
            rows.first().is_some_and(|row| !row.is_empty()),
            "INVALID_ROWS",
            || "Rows must be non-empty strings of equal length.".to_string(),
        )?;
        let length = rows[0].len();
        if let Some(uneven) = rows.iter().position(|row| row.len() != length) {
            return fail(
                "INVALID_ROWS",
                format!(
                    "Rows must be strings of equal length: row {uneven} has {} characters, row 0 has {length}.",
                    rows[uneven].len()
                ),
            );
        }
        require(length.is_multiple_of(step), "INVALID_ROWS", || {
            format!("Hex rows need two characters per pixel; row 0 has {length}.")
        })?;
        let area = self.shape_rect(
            &Rect::new(x, y, (length / step) as i64, rows.len() as i64),
            "The rows block",
        )?;
        let over = mode == Some(RowsMode::Over);
        let palette_len = self.doc.palette.len();
        let mut pen = self.pen(&target);
        for (row_number, row) in rows.iter().enumerate() {
            for column in 0..length / step {
                let symbol = &row[column * step..column * step + step];
                let value = symbol_index(symbol, encoding);
                if value < 0 {
                    let hint = match encoding {
                        RowEncoding::Hex => {
                            "Use .. or 00 for transparent and 01-ff for palette indices 1-255."
                        }
                        RowEncoding::Char => {
                            "Use . for transparent and 1-9, a-w for palette indices 1-32; higher indices need encoding hex."
                        }
                    };
                    let symbol = String::from_utf16_lossy(symbol);
                    return fail(
                        "INVALID_ROWS",
                        format!(
                            "Unknown row symbol \"{symbol}\" in row {row_number}, column {column}. {hint}"
                        ),
                    );
                }
                if over && value == 0 {
                    continue;
                }
                pen.write(
                    area.x + column as i64,
                    area.y + row_number as i64,
                    color(value, palette_len)?,
                )?;
            }
        }
        Ok(())
    }

    fn rect_or_ellipse(
        &mut self,
        draw: &Draw,
        frame: Option<&str>,
        rect: Rect,
        (value, pattern, secondary): (i64, Option<Pattern>, Option<i64>),
        filled: Option<bool>,
        ellipse: bool,
    ) -> AppResult<()> {
        let target = self.raster(&draw.layer_id, frame)?;
        let area = self.shape_rect(&rect, "Rectangle")?;
        let ink = self.ink(value, pattern, secondary)?;
        let filled = filled.unwrap_or(true);
        // The same floating point arithmetic as JavaScript, so large ellipses round identically.
        let (w, h) = (area.width as f64, area.height as f64);
        let ellipse_inside = |x: i64, y: i64| {
            let dx = 2.0 * x as f64 + 1.0 - w;
            let dy = 2.0 * y as f64 + 1.0 - h;
            dx * dx * h * h + dy * dy * w * w <= w * w * h * h
        };
        let mut pen = self.pen(&target);
        for y in 0..area.height {
            for x in 0..area.width {
                let selected = if ellipse {
                    ellipse_inside(x, y)
                        && (filled
                            || !ellipse_inside(x - 1, y)
                            || !ellipse_inside(x + 1, y)
                            || !ellipse_inside(x, y - 1)
                            || !ellipse_inside(x, y + 1))
                } else {
                    filled || x == 0 || y == 0 || x == area.width - 1 || y == area.height - 1
                };
                if selected {
                    pen.paint(area.x + x, area.y + y, &ink)?;
                }
            }
        }
        Ok(())
    }

    fn polygon(
        &mut self,
        draw: &Draw,
        frame: Option<&str>,
        points: &[[i64; 2]],
        (value, pattern, secondary): (i64, Option<Pattern>, Option<i64>),
        filled: Option<bool>,
    ) -> AppResult<()> {
        let target = self.raster(&draw.layer_id, frame)?;
        let ink = self.ink(value, pattern, secondary)?;
        require((3..=128).contains(&points.len()), "INVALID_POINTS", || {
            "Polygons need 3..128 vertices.".to_string()
        })?;
        let canvas = self.canvas();
        let vertices = points
            .iter()
            .map(|&[x, y]| {
                let (x, y) = self.clip_point(x, y)?;
                require(self.clip || canvas.contains(x, y), "OUT_OF_BOUNDS", || {
                    "Polygon vertices must be inside the canvas.".to_string()
                })?;
                Ok((x, y))
            })
            .collect::<AppResult<Vec<_>>>()?;
        let (min_x, max_x) = (
            vertices.iter().map(|v| v.0).min().unwrap_or(0),
            vertices.iter().map(|v| v.0).max().unwrap_or(0),
        );
        let (min_y, max_y) = (
            vertices.iter().map(|v| v.1).min().unwrap_or(0),
            vertices.iter().map(|v| v.1).max().unwrap_or(0),
        );
        let mut pen = self.pen(&target);
        if filled != Some(false) {
            // Even-odd rule at pixel centers, in JavaScript's floating point arithmetic.
            for y in min_y..=max_y {
                for x in min_x..=max_x {
                    let (cx, cy) = (x as f64 + 0.5, y as f64 + 0.5);
                    let mut selected = false;
                    // Each edge runs from the previous vertex to this one, starting with the closing edge.
                    let mut previous = vertices[vertices.len() - 1];
                    for &vertex in &vertices {
                        let (xi, yi) = (vertex.0 as f64, vertex.1 as f64);
                        let (xj, yj) = (previous.0 as f64, previous.1 as f64);
                        if (yi > cy) != (yj > cy) && cx < (xj - xi) * (cy - yi) / (yj - yi) + xi {
                            selected = !selected;
                        }
                        previous = vertex;
                    }
                    if selected {
                        pen.paint(x, y, &ink)?;
                    }
                }
            }
        }
        for (i, &(x, y)) in vertices.iter().enumerate() {
            let (nx, ny) = vertices[(i + 1) % vertices.len()];
            pen.line(x, y, nx, ny, &ink)?;
        }
        Ok(())
    }

    /// A 1 px quadratic or cubic Bézier curve; its control points may lie off the canvas, its pixels may not unless
    /// clipped.
    fn curve(
        &mut self,
        draw: &Draw,
        frame: Option<&str>,
        points: &[[i64; 2]],
        value: i64,
    ) -> AppResult<()> {
        let target = self.raster(&draw.layer_id, frame)?;
        let value = color(value, self.doc.palette.len())?;
        require((3..=4).contains(&points.len()), "INVALID_POINTS", || {
            CURVE_POINTS_ERROR.to_string()
        })?;
        let points = points
            .iter()
            .map(|&[x, y]| {
                let (x, y) = (coordinate(x)?, coordinate(y)?);
                require(
                    near_canvas(x, y, self.doc.width, self.doc.height),
                    "OUT_OF_BOUNDS",
                    || {
                        format!(
                            "Curve points may lie at most one canvas size beyond the {}×{} canvas.",
                            self.doc.width, self.doc.height
                        )
                    },
                )?;
                Ok((x, y))
            })
            .collect::<AppResult<Vec<_>>>()?;
        let mut pen = self.pen(&target);
        for (x, y) in curve_points(&points) {
            pen.write(x, y, value)?;
        }
        Ok(())
    }

    /// Colors from start to end across a box, in even bands or mixed by an ordered dither aligned to the canvas.
    fn gradient(
        &mut self,
        draw: &Draw,
        frame: Option<&str>,
        rect: Rect,
        colors: &[i64],
        direction: Direction,
        (dither, preserve_transparency): (bool, bool),
    ) -> AppResult<()> {
        let target = self.raster(&draw.layer_id, frame)?;
        let area = self.shape_rect(&rect, "The gradient box")?;
        require((2..=16).contains(&colors.len()), "INVALID_COLORS", || {
            GRADIENT_COLORS_ERROR.to_string()
        })?;
        let palette_len = self.doc.palette.len();
        let colors = colors
            .iter()
            .map(|&value| color(value, palette_len))
            .collect::<AppResult<Vec<u8>>>()?;
        let count = colors.len() as i64;
        let mut pen = self.pen(&target);
        for y in 0..area.height {
            for x in 0..area.width {
                let (px, py) = (area.x + x, area.y + y);
                if preserve_transparency && !(pen.inside(px, py) && pen.get(px, py) != 0) {
                    continue;
                }
                let (position, length) = match direction {
                    Direction::Down => (y, area.height),
                    Direction::Up => (area.height - 1 - y, area.height),
                    Direction::Right => (x, area.width),
                    Direction::Left => (area.width - 1 - x, area.width),
                };
                let step = gradient_step(position, length, count, dither, px, py);
                pen.write(px, py, colors[step])?;
            }
        }
        Ok(())
    }

    fn fill(
        &mut self,
        draw: &Draw,
        frame: Option<&str>,
        (x, y): (i64, i64),
        (value, pattern, secondary): (i64, Option<Pattern>, Option<i64>),
        reference: Option<Reference>,
        contiguous: Option<bool>,
    ) -> AppResult<()> {
        let target = self.raster(&draw.layer_id, frame)?;
        let ink = self.ink(value, pattern, secondary)?;
        let value = ink.color;
        let (x, y) = (coordinate(x)?, coordinate(y)?);
        require(self.canvas().contains(x, y), "OUT_OF_BOUNDS", || {
            "Fill start must be inside the canvas.".to_string()
        })?;
        require(self.area.writable(x, y), "SCOPE_VIOLATION", || {
            "Fill start must be inside the edit rectangle or mask.".to_string()
        })?;
        let composite_reference = reference == Some(Reference::Composite);
        let (width, height) = (self.doc.width, self.doc.height);
        let area = self.area.rect.unwrap_or(self.canvas());
        let region = {
            let source: Cow<[u8]> = if composite_reference {
                Cow::Owned(composite_indices(&self.doc, &self.doc.frames[target.frame]))
            } else {
                Cow::Borrowed(self.pixels(&target))
            };
            // A plain fill of a region with its own color changes nothing; a pattern still mixes in its gaps.
            if source[(y * width + x) as usize] == value
                && !composite_reference
                && ink.pattern == Pattern::Solid
            {
                return Ok(());
            }
            let writable = |px: i64, py: i64| self.area.writable(px, py);
            fill_region(
                &source,
                width,
                height,
                x,
                y,
                FillOptions {
                    contiguous: contiguous != Some(false),
                    area: Some(area),
                    writable: Some(&writable),
                },
            )
        };
        let mut pen = self.pen(&target);
        for py in area.y..area.y + area.height {
            for px in area.x..area.x + area.width {
                if region[(py * width + px) as usize] != 0 {
                    pen.paint(px, py, &ink)?;
                }
            }
        }
        Ok(())
    }

    fn transform(
        &mut self,
        draw: &Draw,
        frame: Option<&str>,
        rect: &Option<Rect>,
        transform: Transform,
    ) -> AppResult<()> {
        let target = self.raster(&draw.layer_id, frame)?;
        let area = self.area_or_canvas(rect)?;
        let source = self.pixels(&target).to_vec();
        let (dx, dy) = match transform {
            Transform::Move(dx, dy) | Transform::Copy(dx, dy) => (coordinate(dx)?, coordinate(dy)?),
            _ => (0, 0),
        };
        if let Transform::Rotate(turns) = transform {
            require((1..=3).contains(&turns), "INVALID_OPERATION", || {
                "Rotation turns must be 1, 2 or 3 clockwise quarter turns.".to_string()
            })?;
        }
        let width = self.doc.width;
        let mut pen = self.pen(&target);
        if !matches!(transform, Transform::Copy(..)) {
            for y in area.y..area.y + area.height {
                for x in area.x..area.x + area.width {
                    pen.write(x, y, 0)?;
                }
            }
        }
        for y in 0..area.height {
            for x in 0..area.width {
                let (tx, ty) = match transform {
                    Transform::Flip(axis) => (
                        if axis == Axis::X {
                            area.width - 1 - x
                        } else {
                            x
                        },
                        if axis == Axis::Y {
                            area.height - 1 - y
                        } else {
                            y
                        },
                    ),
                    Transform::Rotate(1) => (area.height - 1 - y, x),
                    Transform::Rotate(2) => (area.width - 1 - x, area.height - 1 - y),
                    Transform::Rotate(_) => (y, area.width - 1 - x),
                    Transform::Move(..) | Transform::Copy(..) => (x + dx, y + dy),
                };
                pen.write(
                    area.x + tx,
                    area.y + ty,
                    source[((area.y + y) * width + area.x + x) as usize],
                )?;
            }
        }
        Ok(())
    }

    /// Stamps from another asset, read at its current revision; its colors are matched to this palette by value, not
    /// by index.
    #[allow(clippy::too_many_arguments)]
    fn stamp_asset(
        &mut self,
        target: &Target,
        asset_id: &str,
        source_layer_id: Option<&str>,
        source_frame_id: Option<&str>,
        rect: &Option<Rect>,
        dx: Option<i64>,
        dy: Option<i64>,
        replace: bool,
        color_match: Option<ColorMatch>,
    ) -> AppResult<()> {
        let resolve = self.resolve_asset.ok_or_else(|| {
            AppError::new(
                "INVALID_OPERATION",
                "sourceAssetId needs a stored asset; it is not available in a preview.",
            )
        })?;
        let other = resolve(asset_id)?;
        let other_frame = match source_frame_id {
            None => other.frames.first(),
            Some(id) => other.frame(id),
        };
        let Some(other_frame) = other_frame else {
            let frames = other
                .frames
                .iter()
                .map(|frame| frame.id.as_str())
                .collect::<Vec<_>>()
                .join(", ");
            return fail(
                "UNKNOWN_FRAME",
                format!(
                    "The source asset has no frame {}; its frames are {frames}.",
                    source_frame_id.unwrap_or("undefined")
                ),
            );
        };
        if let Some(layer_id) = source_layer_id.filter(|id| other.layer(id).is_none()) {
            let layers = other
                .layers
                .iter()
                .map(|layer| layer.id.as_str())
                .collect::<Vec<_>>()
                .join(", ");
            return fail(
                "UNKNOWN_LAYER",
                format!("The source asset has no layer {layer_id}; its layers are {layers}."),
            );
        }
        let indices: Cow<[u8]> = match source_layer_id {
            None => Cow::Owned(composite_indices(&other, other_frame)),
            Some(layer_id) => Cow::Borrowed(
                other_frame
                    .cels
                    .get(layer_id)
                    .map_or(&[][..], Vec::as_slice),
            ),
        };
        let area = rect.unwrap_or(Rect::new(0, 0, other.width, other.height));
        let inside = [area.x, area.y, area.width, area.height]
            .into_iter()
            .all(safe)
            && area.width >= 1
            && area.height >= 1
            && area.x >= 0
            && area.y >= 0
            && area.x + area.width <= other.width
            && area.y + area.height <= other.height;
        require(inside, "INVALID_RECT", || {
            format!(
                "The source rect must lie inside the {}×{} source canvas.",
                other.width, other.height
            )
        })?;
        let (dx, dy) = self.stamp_offset(area, dx, dy)?;
        let colors: Vec<String> = self
            .doc
            .palette
            .iter()
            .map(|hex| hex.to_uppercase())
            .collect();
        let mapping: Vec<i64> = other
            .palette
            .iter()
            .enumerate()
            .map(|(index, hex)| {
                if index == 0 {
                    0
                } else if color_match == Some(ColorMatch::Nearest) {
                    nearest_color(hex, &self.doc.palette) as i64
                } else {
                    let hex = hex.to_uppercase();
                    colors
                        .iter()
                        .position(|color| *color == hex)
                        .map_or(-1, |position| position as i64)
                }
            })
            .collect();
        let mut missing: IndexSet<String> = IndexSet::new();
        let mut pen = self.pen(target);
        for y in area.y..area.y + area.height {
            for x in area.x..area.x + area.width {
                let value = indices
                    .get((y * other.width + x) as usize)
                    .copied()
                    .unwrap_or(0);
                if !replace && value == 0 {
                    continue;
                }
                match mapping.get(value as usize) {
                    Some(&mapped) if mapped >= 0 => pen.write(x + dx, y + dy, mapped as u8)?,
                    _ => {
                        missing.insert(
                            other
                                .palette
                                .get(value as usize)
                                .map_or_else(|| "undefined".to_string(), |hex| hex.to_uppercase()),
                        );
                    }
                }
            }
        }
        require(missing.is_empty(), "PALETTE_MISMATCH", || {
            let missing = missing
                .iter()
                .map(String::as_str)
                .collect::<Vec<_>>()
                .join(", ");
            format!(
                "The source uses {missing}, which this palette lacks. Add the colors first or pass colorMatch \"nearest\"."
            )
        })
    }

    fn outline(
        &mut self,
        draw: &Draw,
        frame: Option<&str>,
        value: Option<i64>,
        rect: &Option<Rect>,
        reference: Option<Reference>,
        (corners, darken): (Option<bool>, Option<i64>),
    ) -> AppResult<()> {
        let target = self.raster(&draw.layer_id, frame)?;
        require(
            value.is_some() || darken.is_some(),
            "INVALID_OPERATION",
            || {
                "Outline needs color, or darken to shade each outline pixel from the ramp of its neighbor.".to_string()
            },
        )?;
        let value = value
            .map(|value| color(value, self.doc.palette.len()))
            .transpose()?;
        require(value != Some(0), "INVALID_COLOR", || {
            "Outline must use an opaque color.".to_string()
        })?;
        require(
            darken.is_none_or(|steps| (1..=15).contains(&steps)),
            "INVALID_OPERATION",
            || DARKEN_ERROR.to_string(),
        )?;
        let ramps = self.doc.ramps.clone().unwrap_or_default();
        // The outline grows around the reference shape and stays inside the rect, edit rectangle and mask.
        let source = if reference == Some(Reference::Composite) {
            composite_indices(&self.doc, &self.doc.frames[target.frame])
        } else {
            self.pixels(&target).to_vec()
        };
        let area = self.area_or_canvas(rect)?;
        let corners = corners.unwrap_or(true);
        let width = self.doc.width;
        let mut pen = self.pen(&target);
        for y in area.y..area.y + area.height {
            for x in area.x..area.x + area.width {
                if source[(y * width + x) as usize] != 0
                    || pen.get(x, y) != 0
                    || !pen.area.writable(x, y)
                {
                    continue;
                }
                // Sides before corners, so a darkened outline takes the color it touches most directly.
                let neighbor = NEIGHBORS.iter().find_map(|&(dx, dy)| {
                    ((corners || dx == 0 || dy == 0) && pen.inside(x + dx, y + dy))
                        .then(|| source[((y + dy) * width + x + dx) as usize])
                        .filter(|&index| index != 0)
                });
                let Some(neighbor) = neighbor else { continue };
                let shade = match darken {
                    None => value,
                    Some(steps) => ramp_shade(&ramps, neighbor, steps).or(value),
                };
                let Some(shade) = shade else {
                    return fail(
                        "NO_RAMP",
                        format!(
                            "Palette index {neighbor} is in no ramp; add it to a ramp with palette_names or pass color as a fallback."
                        ),
                    );
                };
                pen.write(x, y, shade)?;
            }
        }
        Ok(())
    }

    fn autotile(
        &mut self,
        draw: &Draw,
        frame: Option<&str>,
        template: crate::types::AutotileTemplate,
        x: Option<i64>,
        y: Option<i64>,
        terrain: Option<i64>,
    ) -> AppResult<()> {
        self.require_layer_changes()?;
        let target = self.raster(&draw.layer_id, frame)?;
        self.require_tileset()?;
        let Some(tileset) = &self.doc.tileset else {
            return Ok(());
        };
        let (tw, th) = (tileset.tile_width, tileset.tile_height);
        require(tw % 2 == 0 && th % 2 == 0, "TILE_SIZE", || {
            "Autotiles are built from quarter tiles and need an even tile width and height."
                .to_string()
        })?;
        let grid = tile_grid(tw, th, self.doc.width, self.doc.height);
        let (ox, oy) = (coordinate(x.unwrap_or(0))?, coordinate(y.unwrap_or(0))?);
        let rows = template_rows(template);
        require(
            ox >= 0 && oy >= 0 && ox + TEMPLATE_COLUMNS <= grid.columns && oy + rows <= grid.rows,
            "TEMPLATE_DOES_NOT_FIT",
            || {
                format!(
                    "The {} template needs {TEMPLATE_COLUMNS}×{rows} tiles starting at tile column {ox}, row {oy}; the grid has {}×{}.",
                    template.as_str(),
                    grid.columns,
                    grid.rows
                )
            },
        )?;
        let terrain = terrain.unwrap_or(1);
        require(
            terrain >= 1 && terrain <= MAX_TERRAINS as i64,
            "INVALID_TERRAIN",
            || format!("terrain must be in 1..{MAX_TERRAINS}."),
        )?;
        let layout = autotile_layout(template);
        let width = self.doc.width;
        let pixels = self.pixels(&target);
        let read = |column: i64, row: i64| -> Vec<u8> {
            let mut tile = Vec::with_capacity((tw * th) as usize);
            for y in 0..th {
                for x in 0..tw {
                    tile.push(
                        pixels[(((oy + row) * th + y) * width + (ox + column) * tw + x) as usize],
                    );
                }
            }
            tile
        };
        let mut key_pixels: HashMap<KeyTile, Vec<u8>> = layout
            .iter()
            .filter_map(|cell| cell.key.map(|key| (key, read(cell.column, cell.row))))
            .collect();
        let cross = key_pixels.remove(&KeyTile::Cross).unwrap_or_default();
        // The edge template has no fill key; its tiles never need one, but the cross stands in like in TypeScript.
        let fill = key_pixels
            .remove(&KeyTile::Fill)
            .unwrap_or_else(|| cross.clone());
        let keys = KeyTiles {
            single: key_pixels.remove(&KeyTile::Single).unwrap_or_default(),
            horizontal: key_pixels.remove(&KeyTile::Horizontal).unwrap_or_default(),
            vertical: key_pixels.remove(&KeyTile::Vertical).unwrap_or_default(),
            cross,
            fill,
        };
        let mut pen = self.pen(&target);
        for cell in &layout {
            let (None, Some(mask)) = (cell.key, cell.mask) else {
                continue;
            };
            let tile = compose_tile(&keys, template, mask, tw, th);
            for (i, &pixel) in tile.iter().enumerate() {
                let i = i as i64;
                pen.write(
                    (ox + cell.column) * tw + i % tw,
                    (oy + cell.row) * th + i / tw,
                    pixel,
                )?;
            }
        }
        let Some(tileset) = &mut self.doc.tileset else {
            return Ok(());
        };
        while (tileset.terrains.len() as i64) < terrain {
            let count = tileset.terrains.len();
            tileset.terrains.push(TerrainType {
                name: format!("Terrain {}", count + 1),
                color: TERRAIN_COLORS[count].to_string(),
            });
        }
        let mode = template_mode(template);
        if tileset.terrain_mode != mode {
            tileset.terrain_mode = mode;
            let terrains = tileset.terrains.len();
            tileset.tiles = tileset
                .tiles
                .drain(..)
                .map(|tile| clean_tile(tile, mode, terrains))
                .collect();
        }
        let mut tiles: BTreeMap<i64, TileInfo> = tileset
            .tiles
            .drain(..)
            .map(|tile| (tile.id, tile))
            .collect();
        for cell in &layout {
            let id = (oy + cell.row) * grid.columns + ox + cell.column;
            let mut next = tiles.remove(&id).unwrap_or_else(|| TileInfo::bare(id));
            next.terrain = cell.mask.map(|mask| wang_of(mask, terrain));
            if next.has_metadata() {
                tiles.insert(id, next);
            }
        }
        tileset.tiles = tiles.into_values().collect();
        Ok(())
    }

    fn tileset(
        &mut self,
        tile_width: Option<i64>,
        tile_height: Option<i64>,
        terrain_mode: Option<TerrainMode>,
        terrains: Option<&[TerrainType]>,
    ) -> AppResult<()> {
        self.require_layer_changes()?;
        let current = self.doc.tileset.as_ref();
        let tile_width = tile_width.or(current.map(|tileset| tileset.tile_width));
        let tile_height = tile_height.or(current.map(|tileset| tileset.tile_height));
        let (Some(tile_width), Some(tile_height)) = (
            tile_width.filter(|&size| size >= 1 && safe(size)),
            tile_height.filter(|&size| size >= 1 && safe(size)),
        ) else {
            return fail(
                "INVALID_TILESET",
                "A new tile grid needs tileWidth and tileHeight.",
            );
        };
        let (width, height) = (self.doc.width, self.doc.height);
        require(
            width % tile_width == 0 && height % tile_height == 0,
            "TILE_GRID",
            || {
                format!(
                    "Canvas {width}×{height} must be a multiple of the tile size {tile_width}×{tile_height}."
                )
            },
        )?;
        let terrain_mode = terrain_mode
            .or(current.map(|tileset| tileset.terrain_mode))
            .unwrap_or(TerrainMode::Mixed);
        let terrains: Vec<TerrainType> = terrains
            .map(<[TerrainType]>::to_vec)
            .or_else(|| current.map(|tileset| tileset.terrains.clone()))
            .unwrap_or_default();
        require(
            terrains.len() <= MAX_TERRAINS
                && terrains
                    .iter()
                    .all(|terrain| name(&terrain.name) && hex_color(&terrain.color)),
            "INVALID_TILESET",
            || format!("Terrains need a name and #RRGGBB color; at most {MAX_TERRAINS}."),
        )?;
        // Tile IDs depend on the grid, so a new tile size starts without per-tile metadata.
        let tiles = match current {
            Some(current)
                if current.tile_width == tile_width && current.tile_height == tile_height =>
            {
                current
                    .tiles
                    .iter()
                    .map(|tile| clean_tile(tile.clone(), terrain_mode, terrains.len()))
                    .collect()
            }
            _ => Vec::new(),
        };
        let terrains = terrains
            .into_iter()
            .map(|terrain| TerrainType {
                name: terrain.name,
                color: terrain.color.to_uppercase(),
            })
            .collect();
        self.doc.tileset = Some(Tileset {
            tile_width,
            tile_height,
            terrain_mode,
            terrains,
            tiles,
        });
        Ok(())
    }

    fn tile_properties(&mut self, inputs: &[crate::types::TileInfoInput]) -> AppResult<()> {
        self.require_layer_changes()?;
        self.require_tileset()?;
        let (width, height) = (self.doc.width, self.doc.height);
        let Some(tileset) = &mut self.doc.tileset else {
            return Ok(());
        };
        let count = tile_grid(tileset.tile_width, tileset.tile_height, width, height).count;
        require(!inputs.is_empty(), "INVALID_TILE", || {
            "tile_properties needs at least one tile.".to_string()
        })?;
        fn patch<T: Clone>(field: &mut Option<T>, change: &Patch<T>) {
            match change {
                Patch::Absent => {}
                Patch::Null => *field = None,
                Patch::Value(value) => *field = Some(value.clone()),
            }
        }
        let mut tiles: BTreeMap<i64, TileInfo> = tileset
            .tiles
            .drain(..)
            .map(|tile| (tile.id, tile))
            .collect();
        for input in inputs {
            require(input.id >= 0 && input.id < count, "INVALID_TILE", || {
                format!("Tile IDs must be in 0..{}.", count - 1)
            })?;
            let mut next = tiles
                .remove(&input.id)
                .unwrap_or_else(|| TileInfo::bare(input.id));
            patch(&mut next.name, &input.name);
            patch(&mut next.kind, &input.kind);
            patch(&mut next.probability, &input.probability);
            patch(&mut next.collision, &input.collision);
            patch(&mut next.terrain, &input.terrain);
            if next.has_metadata() {
                tiles.insert(input.id, next);
            }
        }
        tileset.tiles = tiles.into_values().collect();
        Ok(())
    }

    fn merge_layers(&mut self, layer_ids: &[String]) -> AppResult<()> {
        self.require_layer_changes()?;
        require(
            layer_ids.len() >= 2 && unique(layer_ids),
            "INVALID_LAYERS",
            || "Merging needs at least two different layers.".to_string(),
        )?;
        let merged = layer_ids
            .iter()
            .map(|id| self.layer_for(id, true))
            .collect::<AppResult<Vec<_>>>()?;
        require(
            merged.iter().all(|&index| self.doc.layers[index].visible),
            "INVALID_LAYERS",
            || "Only visible layers can be merged.".to_string(),
        )?;
        let mut positions = merged;
        positions.sort_unstable();
        let (first, last) = (positions[0], positions[positions.len() - 1]);
        // A visible layer between the merged ones would change the rendered image once its neighbors collapse.
        require(
            self.doc.layers[first..=last]
                .iter()
                .all(|layer| !layer.visible || layer_ids.contains(&layer.id)),
            "INVALID_LAYERS",
            || "Visible layers between merged layers must be merged as well.".to_string(),
        )?;
        let target = self.doc.layers[first].id.clone();
        let sources: Vec<String> = positions[1..]
            .iter()
            .map(|&index| self.doc.layers[index].id.clone())
            .collect();
        for frame in &mut self.doc.frames {
            for source in &sources {
                let upper = frame.cels.shift_remove(source).unwrap_or_default();
                let pixels = frame
                    .cels
                    .get_mut(&target)
                    .expect("every frame keeps one raster per layer");
                for (pixel, &value) in pixels.iter_mut().zip(&upper) {
                    if value != 0 {
                        *pixel = value;
                    }
                }
            }
        }
        self.doc.layers.retain(|layer| !sources.contains(&layer.id));
        Ok(())
    }

    fn resize_canvas(
        &mut self,
        width: i64,
        height: i64,
        offset_x: Option<i64>,
        offset_y: Option<i64>,
    ) -> AppResult<()> {
        self.require_layer_changes()?;
        require(positive_size(width, height), "INVALID_SIZE", || {
            SIZE_MESSAGE.to_string()
        })?;
        let (dx, dy) = (
            coordinate(offset_x.unwrap_or(0))?,
            coordinate(offset_y.unwrap_or(0))?,
        );
        let target = Rect::new(0, 0, width, height);
        let (old_width, old_height) = (self.doc.width, self.doc.height);
        if let Some(tileset) = &mut self.doc.tileset {
            // Tile IDs follow the grid; whole-tile changes keep each tile's metadata with its pixels.
            let (tw, th) = (tileset.tile_width, tileset.tile_height);
            require(
                width % tw == 0 && height % th == 0 && dx % tw == 0 && dy % th == 0,
                "TILE_GRID",
                || {
                    format!(
                        "With a {tw}×{th} tile grid, size and offset must be multiples of the tile size. Remove the tile grid first for other sizes."
                    )
                },
            )?;
            let before = tile_grid(tw, th, old_width, old_height);
            let after = tile_grid(tw, th, width, height);
            let mut tiles: Vec<TileInfo> = tileset
                .tiles
                .drain(..)
                .filter_map(|tile| {
                    let column = tile.id % before.columns + dx / tw;
                    let row = tile.id.div_euclid(before.columns) + dy / th;
                    (column >= 0 && row >= 0 && column < after.columns && row < after.rows).then(
                        || TileInfo {
                            id: row * after.columns + column,
                            ..tile
                        },
                    )
                })
                .collect();
            tiles.sort_by_key(|tile| tile.id);
            tileset.tiles = tiles;
        }
        let cells = width * height;
        let PixelDocument { frames, layers, .. } = &mut self.doc;
        for frame in frames.iter_mut() {
            for layer in layers.iter() {
                let source = frame
                    .cels
                    .get(&layer.id)
                    .expect("every frame keeps one raster per layer");
                let mut pixels = blank_raster(cells)?;
                for (i, &value) in source.iter().enumerate() {
                    if value == 0 {
                        continue;
                    }
                    let (x, y) = (i as i64 % old_width + dx, i as i64 / old_width + dy);
                    if target.contains(x, y) {
                        pixels[(y * width + x) as usize] = value;
                    } else {
                        require(!layer.locked, "LAYER_LOCKED", || {
                            format!("Cropping would remove pixels of locked layer {}.", layer.id)
                        })?;
                    }
                }
                frame.cels.insert(layer.id.clone(), pixels);
            }
        }
        self.doc.width = width;
        self.doc.height = height;
        let pivot = self.doc.pivot;
        self.doc.pivot = Pivot {
            x: (pivot.x + dx as f64).min(width as f64).max(0.0),
            y: (pivot.y + dy as f64).min(height as f64).max(0.0),
        };
        Ok(())
    }

    fn palette(
        &mut self,
        colors: &[String],
        remap: Option<Remap>,
        max_colors: Option<i64>,
        names: Option<&[Option<String>]>,
        ramps: Option<&[ColorRamp]>,
    ) -> AppResult<()> {
        require(
            self.full_scope && self.scope.allow_palette_changes == Some(true),
            "PALETTE_CHANGE_FORBIDDEN",
            || "Palette changes require full scope and allowPaletteChanges.".to_string(),
        )?;
        require(!self.doc.palette_locked, "PALETTE_LOCKED", || {
            "This asset palette is locked.".to_string()
        })?;
        // maxColors raises or lowers the color budget; the new palette must fit it.
        let max_colors = max_colors.unwrap_or(self.doc.max_colors);
        require(
            (1..=MAX_COLORS).contains(&max_colors),
            "INVALID_COLOR_LIMIT",
            || format!("maxColors must be an integer in 1..{MAX_COLORS}."),
        )?;
        if let Some(issue) = palette_issues(colors, max_colors) {
            return fail("INVALID_PALETTE", issue.message);
        }
        // index keeps every pixel's index; nearest moves each color to the closest color of the new palette.
        let nearest = remap == Some(Remap::Nearest);
        let mapping: Vec<usize> = self
            .doc
            .palette
            .iter()
            .enumerate()
            .map(|(index, hex)| {
                if !nearest || index == 0 {
                    index
                } else {
                    nearest_color(hex, colors)
                }
            })
            .collect();
        // Whether a pixel of each index keeps its color, which a locked layer requires.
        let kept: Vec<bool> = self
            .doc
            .palette
            .iter()
            .zip(&mapping)
            .map(|(hex, &mapped)| {
                colors
                    .get(mapped)
                    .is_some_and(|color| color.to_uppercase() == hex.to_uppercase())
            })
            .collect();
        for layer in self.doc.layers.iter().filter(|layer| layer.locked) {
            for frame in &self.doc.frames {
                let pixels = frame
                    .cels
                    .get(&layer.id)
                    .expect("every frame keeps one raster per layer");
                for &index in pixels {
                    match kept.get(index as usize) {
                        Some(true) => {}
                        Some(false) => {
                            return fail(
                                "LAYER_LOCKED",
                                format!("Palette would change locked layer {}.", layer.id),
                            );
                        }
                        None => return fail("INVALID_PIXELS", INVALID_PIXELS),
                    }
                }
            }
        }
        if nearest {
            let PixelDocument { frames, layers, .. } = &mut self.doc;
            for frame in frames.iter_mut() {
                for layer in layers.iter() {
                    if let Some(pixels) = frame.cels.get_mut(&layer.id) {
                        for pixel in pixels.iter_mut() {
                            let mapped = mapping
                                .get(*pixel as usize)
                                .ok_or_else(|| AppError::new("INVALID_PIXELS", INVALID_PIXELS))?;
                            *pixel = *mapped as u8;
                        }
                    }
                }
            }
        }
        // Roles belong to palette slots: an index-preserving change keeps them, a remapped palette starts without them.
        let names_fit = names.is_none_or(|names| {
            names.len() <= colors.len()
                && names
                    .iter()
                    .flatten()
                    .all(|text| js_length(text) <= MAX_COLOR_NAME)
        });
        require(names_fit, "INVALID_PALETTE_NAMES", || {
            format!(
                "names runs parallel to colors, with texts of at most {MAX_COLOR_NAME} characters or null."
            )
        })?;
        if let Some(issue) = palette_info_issues(None, ramps, colors.len()) {
            return fail("INVALID_PALETTE_NAMES", issue.message);
        }
        let names = match names {
            Some(names) => Some(
                names
                    .iter()
                    .map(|text| text.clone().unwrap_or_default())
                    .collect(),
            ),
            None if nearest => None,
            None => self.doc.palette_names.clone(),
        };
        let ramps = match ramps {
            Some(ramps) => Some(ramps.to_vec()),
            None if nearest => None,
            None => self.doc.ramps.clone(),
        };
        self.doc.palette = colors.to_vec();
        self.doc.max_colors = max_colors;
        (self.doc.palette_names, self.doc.ramps) = fit_palette_info(names, ramps, colors.len());
        Ok(())
    }
}

/// Compares two valid documents and enforces that every changed pixel lies inside the write scope.
fn diff_documents(
    original: &PixelDocument,
    doc: &PixelDocument,
    layers: &HashSet<String>,
    frames: Option<&HashSet<String>>,
    area: &WriteArea,
) -> AppResult<PixelDiff> {
    let width = doc.width;
    let cells = cell_count(doc.width, doc.height);
    if original.width != doc.width || original.height != doc.height {
        // A resized canvas was authorized by resize_canvas, which requires full scope; every remaining pixel counts as changed.
        return Ok(PixelDiff {
            changed_pixels: cells as i64 * doc.frames.len() as i64,
            changed_layers: doc.layers.iter().map(|layer| layer.id.clone()).collect(),
            changed_frames: doc.frames.iter().map(|frame| frame.id.clone()).collect(),
            bounding_box: Some(Rect::new(0, 0, doc.width, doc.height)),
        });
    }
    // Rendered colors compare case-insensitively, so each distinct color gets one number.
    let mut color_numbers: HashMap<String, usize> = HashMap::new();
    let mut number_of = |hex: &String| {
        let next = color_numbers.len();
        *color_numbers.entry(hex.to_uppercase()).or_insert(next)
    };
    let before_palette: Vec<usize> = original.palette.iter().map(&mut number_of).collect();
    let after_palette: Vec<usize> = doc.palette.iter().map(&mut number_of).collect();
    // Stored pixels compare by index and by the exact color of that palette slot.
    let same_slot: Vec<bool> = (0..=u8::MAX as usize)
        .map(|index| original.palette.get(index) == doc.palette.get(index))
        .collect();
    let same_palette = original.palette == doc.palette;
    let mut layer_ids: IndexSet<&str> = original
        .layers
        .iter()
        .map(|layer| layer.id.as_str())
        .collect();
    layer_ids.extend(doc.layers.iter().map(|layer| layer.id.as_str()));
    let mut frame_ids: IndexSet<&str> = original
        .frames
        .iter()
        .map(|frame| frame.id.as_str())
        .collect();
    frame_ids.extend(doc.frames.iter().map(|frame| frame.id.as_str()));
    let mut changed_layers: HashSet<&str> = HashSet::new();
    for &id in &layer_ids {
        let old = original.layers.iter().position(|layer| layer.id == id);
        let new = doc.layers.iter().position(|layer| layer.id == id);
        let changed = match (old, new) {
            (Some(a), Some(b)) => {
                let (old, new) = (&original.layers[a], &doc.layers[b]);
                old.name != new.name
                    || old.visible != new.visible
                    || old.locked != new.locked
                    || a != b
            }
            _ => true,
        };
        if changed {
            changed_layers.insert(id);
        }
    }
    let position = |i: usize| (i as i64 % width, i as i64 / width);
    let mut union = vec![false; cells];
    let mut marks = vec![false; cells];
    let mut changed_pixels = 0i64;
    let mut changed_frames = Vec::new();
    for &frame_id in &frame_ids {
        let old_index = original
            .frames
            .iter()
            .position(|frame| frame.id == frame_id);
        let new_index = doc.frames.iter().position(|frame| frame.id == frame_id);
        let old_frame = old_index.map(|index| &original.frames[index]);
        let new_frame = new_index.map(|index| &doc.frames[index]);
        // Added and removed frames were authorized by their structure operation; existing frames are checked pixel by pixel.
        let checked = old_frame.is_some() && new_frame.is_some();
        let writable = frames.is_none_or(|frames| frames.contains(frame_id));
        let mut frame_changed = match (old_frame, new_frame) {
            (Some(old), Some(new)) => old.duration_ms != new.duration_ms || old_index != new_index,
            _ => true,
        };
        marks.fill(false);
        let before = old_frame.map(|frame| composite_indices(original, frame));
        let after = new_frame.map(|frame| composite_indices(doc, frame));
        for (i, mark) in marks.iter_mut().enumerate() {
            let a = match &before {
                Some(before) => before_palette.get(before[i] as usize),
                None => before_palette.first(),
            };
            let b = match &after {
                Some(after) => after_palette.get(after[i] as usize),
                None => after_palette.first(),
            };
            if a == b {
                continue;
            }
            if checked {
                let (x, y) = position(i);
                require(writable && area.writable(x, y), "SCOPE_VIOLATION", || {
                    "Rendered pixels changed outside the edit scope.".to_string()
                })?;
            }
            *mark = true;
        }
        for &layer_id in &layer_ids {
            let old_pixels = old_frame.and_then(|frame| frame.cels.get(layer_id));
            let new_pixels = new_frame.and_then(|frame| frame.cels.get(layer_id));
            if same_palette && old_pixels.is_some() && old_pixels == new_pixels {
                continue;
            }
            for (i, mark) in marks.iter_mut().enumerate() {
                let a = old_pixels
                    .and_then(|pixels| pixels.get(i))
                    .copied()
                    .unwrap_or(0);
                let b = new_pixels
                    .and_then(|pixels| pixels.get(i))
                    .copied()
                    .unwrap_or(0);
                if a == b && same_slot[a as usize] {
                    continue;
                }
                changed_layers.insert(layer_id);
                *mark = true;
                if checked {
                    let (x, y) = position(i);
                    require(
                        layers.contains(layer_id) && writable && area.writable(x, y),
                        "SCOPE_VIOLATION",
                        || "Stored pixels changed outside the edit scope.".to_string(),
                    )?;
                }
            }
        }
        for (marked, united) in marks.iter().zip(union.iter_mut()) {
            if *marked {
                changed_pixels += 1;
                *united = true;
                frame_changed = true;
            }
        }
        if frame_changed {
            changed_frames.push(frame_id.to_string());
        }
    }
    let (mut x0, mut y0, mut x1, mut y1) = (doc.width, doc.height, -1, -1);
    for (i, _) in union.iter().enumerate().filter(|(_, united)| **united) {
        let (x, y) = position(i);
        (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x), y1.max(y));
    }
    Ok(PixelDiff {
        changed_pixels,
        changed_layers: layer_ids
            .iter()
            .filter(|id| changed_layers.contains(*id))
            .map(|id| id.to_string())
            .collect(),
        changed_frames,
        bounding_box: (x1 >= 0).then(|| Rect::new(x0, y0, x1 - x0 + 1, y1 - y0 + 1)),
    })
}
