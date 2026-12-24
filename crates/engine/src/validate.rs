//! Validation of documents: the structural rules every stored document keeps, and the report about its visible pixels.
use std::collections::{BTreeSet, HashSet};

use indexmap::IndexSet;

use crate::color::hex_color;
use crate::document::composite_indices;
use crate::errors::{AppError, AppResult};
use crate::raster_text::MAX_COLORS;
use crate::rules::{
    MAX_COLLISION_AREAS, MAX_COLOR_NAME, MAX_FRAMES, MAX_LAYERS, MAX_RAMPS, MAX_TAGS,
    MAX_TILE_PROBABILITY, MAX_TILE_TEXT, RAMP_COLORS, SIZE_MESSAGE, blank, canvas_size, duration,
    duration_message, identifier, name, pivot_inside, text_length, tile_text, unique,
};
use crate::tiles::{
    CENTER, MAX_TERRAINS, TERRAIN_SLOTS, active_slots, missing_combinations, tile_grid,
};
use crate::types::{
    AnimationTag, ColorRamp, FrameReport, Issue, PixelDocument, Rect, Severity, TerrainType,
    Tileset, ValidationReport,
};

/// An error issue about a layer, a frame or one raster; an empty ID is left out.
fn issue_at(code: &str, message: String, layer_id: Option<&str>, frame_id: Option<&str>) -> Issue {
    Issue {
        layer_id: layer_id.filter(|id| !id.is_empty()).map(String::from),
        frame_id: frame_id.filter(|id| !id.is_empty()).map(String::from),
        ..Issue::error(code, message)
    }
}

/// Fails with an issue that a rule found.
pub(crate) fn check(issue: Option<Issue>) -> AppResult<()> {
    match issue {
        Some(issue) => Err(AppError::new(issue.code, issue.message)),
        None => Ok(()),
    }
}

pub(crate) const INVALID_PIXELS: &str =
    "Pixels must contain exactly one valid palette index per canvas cell.";

pub(crate) fn palette_issue(palette: &[String], max_colors: i64) -> Option<Issue> {
    let issue = |message: String| Some(Issue::error("INVALID_PALETTE", message));
    if palette.len() < 2 || palette.len() as i64 - 1 > max_colors {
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
pub(crate) fn palette_info_issue(
    names: Option<&[String]>,
    ramps: Option<&[ColorRamp]>,
    palette_len: usize,
) -> Option<Issue> {
    let issue = |message: String| Some(Issue::error("INVALID_PALETTE_NAMES", message));
    if names.is_some_and(|names| {
        names.len() != palette_len || names.iter().any(|name| text_length(name) > MAX_COLOR_NAME)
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
            || text_length(&ramp.name) > MAX_COLOR_NAME
            || !seen.insert(ramp.name.as_str())
        {
            return issue("Each ramp needs a unique name.".to_string());
        }
        let count = ramp.indices.len();
        if !RAMP_COLORS.contains(&count)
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

pub(crate) fn tag_issue(tags: &[AnimationTag], frame_count: usize) -> Option<Issue> {
    let issue = |message: String| Some(Issue::error("INVALID_TAGS", message));
    if tags.len() > MAX_TAGS {
        return issue(format!(
            "Tags must be a list of at most {MAX_TAGS} entries."
        ));
    }
    let mut names = HashSet::new();
    for tag in tags {
        if !name(&tag.name) {
            return issue("Each tag needs a name.".to_string());
        }
        if !names.insert(&tag.name) {
            return issue(format!("Tag names must be unique: {}.", tag.name));
        }
        if tag.from < 0 || tag.to < tag.from || tag.to >= frame_count as i64 {
            return issue(format!(
                "Tag {} must cover existing frames with 0 <= from <= to.",
                tag.name
            ));
        }
    }
    None
}

pub(crate) fn terrain_issue(terrains: &[TerrainType]) -> Option<Issue> {
    let valid = terrains.len() <= MAX_TERRAINS
        && terrains
            .iter()
            .all(|terrain| name(&terrain.name) && hex_color(&terrain.color));
    (!valid).then(|| {
        Issue::error(
            "INVALID_TILESET",
            format!("Terrains need a name and #RRGGBB color; at most {MAX_TERRAINS}."),
        )
    })
}

fn tileset_issue(tileset: &Tileset, width: i64, height: i64) -> Option<Issue> {
    let issue = |message: String| Some(Issue::error("INVALID_TILESET", message));
    let (tile_width, tile_height) = (tileset.tile_width, tileset.tile_height);
    if tile_width < 1 || tile_height < 1 {
        return issue("Tile width and height must be positive integers.".to_string());
    }
    if width % tile_width != 0 || height % tile_height != 0 {
        return issue(format!(
            "Canvas {width}×{height} must be a multiple of the tile size {tile_width}×{tile_height}."
        ));
    }
    if let Some(issue) = terrain_issue(&tileset.terrains) {
        return Some(issue);
    }
    let count = tile_grid(tile_width, tile_height, width, height).count;
    let tile_area = Rect::new(0, 0, tile_width, tile_height);
    let mut seen = HashSet::new();
    let slots = active_slots(tileset.terrain_mode);
    let terrains = tileset.terrains.len() as i64;
    for tile in &tileset.tiles {
        let id = tile.id;
        if !(0..count).contains(&id) || !seen.insert(id) {
            return issue(format!("Tile IDs must be unique and below {count}."));
        }
        if tile.name.as_deref().is_some_and(|text| !tile_text(text))
            || tile.kind.as_deref().is_some_and(|text| !tile_text(text))
        {
            return issue(format!(
                "Tile {id}: name and type need 1..{MAX_TILE_TEXT} characters."
            ));
        }
        if tile
            .probability
            .is_some_and(|probability| !(0.0..=MAX_TILE_PROBABILITY).contains(&probability))
        {
            return issue(format!("Tile {id}: probability must be in 0..1000."));
        }
        if tile.collision.as_ref().is_some_and(|collision| {
            collision.len() > MAX_COLLISION_AREAS
                || !collision.iter().all(|area| area.within(tile_area))
        }) {
            return issue(format!(
                "Tile {id}: collision needs up to 8 rectangles inside the tile."
            ));
        }
        let read = |value: i64, slot: usize| {
            (0..=terrains).contains(&value)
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
    if !canvas_size(doc.width, doc.height) {
        issues.push(Issue::error("INVALID_SIZE", SIZE_MESSAGE));
    }
    if !(1..=MAX_COLORS).contains(&doc.max_colors) {
        issues.push(Issue::error(
            "INVALID_COLOR_LIMIT",
            format!("maxColors must be an integer in 1..{MAX_COLORS}."),
        ));
    }
    issues.extend(palette_issue(&doc.palette, doc.max_colors));
    issues.extend(palette_info_issue(
        doc.palette_names.as_deref(),
        doc.ramps.as_deref(),
        doc.palette.len(),
    ));
    if !pivot_inside(doc.pivot, doc.width, doc.height) {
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
                duration_message(),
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
            let pixels = frame.raster(id);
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
    issues.extend(tag_issue(&doc.tags, doc.frames.len()));
    if let Some(tileset) = &doc.tileset {
        issues.extend(tileset_issue(tileset, doc.width, doc.height));
    }
    report.valid = !issues.iter().any(|issue| issue.severity == Severity::Error);
    report.issues = issues;
    report
}

/// How many pixel positions a validation warning lists before it only counts the rest.
const LISTED_PIXELS: usize = 10;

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
                let terrain_name = &tileset.terrains[terrain as usize - 1].name;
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
    check(
        validate_structure(doc)
            .issues
            .into_iter()
            .find(|issue| issue.severity == Severity::Error),
    )
}
