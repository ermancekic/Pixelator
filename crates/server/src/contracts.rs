//! The request schemas of the HTTP API and the MCP tools, ported from the zod definitions of the TypeScript service.
use pixelator_engine::AppError;
use pixelator_engine::engine::{
    COORDINATE_ERROR, CURVE_POINTS_ERROR, DARKEN_ERROR, GRADIENT_COLORS_ERROR,
};
use pixelator_engine::raster_text::{MAX_COLORS, ROW_PATTERN};
use serde_json::{Map, Value};

use crate::schema::*;

const MAX_PALETTE: f64 = MAX_COLORS as f64 + 1.0;

pub fn coordinate() -> Schema {
    int().min(0)
}
pub fn size() -> Schema {
    int().min(1)
}
pub fn offset() -> Schema {
    int()
}
pub fn color() -> Schema {
    int().min(0).max(MAX_COLORS as f64)
}
pub fn id() -> Schema {
    string().min(1).max(100)
}
pub fn name() -> Schema {
    string().trim().min(1).max(160)
}
pub fn asset_type() -> Schema {
    enumeration(&["character", "item", "prop", "ui", "tileset"])
}
pub fn preset() -> Schema {
    enumeration(&["1-bit", "game-boy", "8-bit", "16-bit"])
}
pub fn perspective() -> Schema {
    enumeration(&["front", "side", "top-down", "three-quarter", "isometric"])
}
pub fn run_quality() -> Schema {
    enumeration(&["draft", "standard", "polished"])
}
fn color_name() -> Schema {
    string().max(40)
}
fn palette_names() -> Schema {
    array(color_name()).max(MAX_PALETTE).describe(
        r#"Role names parallel to the palette, "" for unnamed; entry 0 belongs to transparency."#,
    )
}
pub fn ramp() -> Schema {
    object(vec![
        ("name", string().trim().min(1).max(40)),
        (
            "indices",
            array(int().min(1).max(MAX_COLORS as f64))
                .min(2)
                .max(16)
                .describe("Palette indices from dark to light."),
        ),
    ])
}
fn ramps() -> Schema {
    array(ramp())
        .max(16)
        .describe("Named shading ramps of palette indices, dark to light.")
}
pub fn palette() -> Schema {
    array(string().regex("^#[0-9a-fA-F]{6}([0-9a-fA-F]{2})?$"))
        .min(2)
        .max(MAX_PALETTE)
}
pub fn rect() -> Schema {
    object(vec![
        ("x", coordinate()),
        ("y", coordinate()),
        ("width", size()),
        ("height", size()),
    ])
}
pub fn project_style() -> Schema {
    object(vec![
        ("preset", preset()),
        ("palette", palette()),
        ("maxColors", int().min(1).max(MAX_COLORS as f64)),
        ("paletteLocked", boolean()),
        ("width", size()),
        ("height", size()),
        ("perspective", perspective()),
        ("lighting", string().max(300)),
        ("outline", string().max(300)),
        ("theme", string().max(1000)),
        ("paletteNames", palette_names().optional()),
        ("ramps", ramps().optional()),
    ])
}
fn pivot() -> Schema {
    object(vec![("x", number().min(0)), ("y", number().min(0))])
}
fn duration_ms() -> Schema {
    int().min(10).max(60000)
}
fn tag_direction() -> Schema {
    enumeration(&["forward", "reverse", "pingpong"])
}
pub fn tag_input() -> Schema {
    object(vec![
        ("name", name()),
        ("from", int().min(0)),
        ("to", int().min(0)),
        ("direction", tag_direction().optional()),
        ("loop", boolean().optional()),
    ])
}
fn legacy_document() -> Schema {
    object(vec![
        ("schemaVersion", literal(1)),
        ("width", size()),
        ("height", size()),
        ("palette", palette()),
        ("maxColors", int().min(1).max(MAX_COLORS as f64)),
        ("paletteLocked", boolean()),
        ("paletteNames", palette_names().optional()),
        ("ramps", ramps().optional()),
        (
            "layers",
            array(object(vec![
                ("id", id()),
                ("name", name()),
                ("visible", boolean()),
                ("locked", boolean()),
                ("pixels", array(color())),
            ]))
            .min(1)
            .max(32),
        ),
        ("pivot", pivot()),
    ])
}
fn terrain_mode() -> Schema {
    enumeration(&["corner", "edge", "mixed"])
}
fn terrain_type() -> Schema {
    object(vec![
        ("name", name()),
        ("color", string().regex("^#[0-9a-fA-F]{6}$")),
    ])
}
fn tile_text() -> Schema {
    string().trim().min(1).max(80)
}
fn tile_probability() -> Schema {
    number().min(0).max(1000)
}
fn tile_collision() -> Schema {
    array(object(vec![
        ("x", coordinate()),
        ("y", coordinate()),
        ("width", size()),
        ("height", size()),
    ]))
    .max(8)
}
fn tile_terrain() -> Schema {
    array(int().min(0).max(8)).length(9)
}
fn tile_info() -> Schema {
    object(vec![
        ("id", int().min(0)),
        ("name", tile_text().optional()),
        ("type", tile_text().optional()),
        ("probability", tile_probability().optional()),
        ("collision", tile_collision().optional()),
        ("terrain", tile_terrain().optional()),
    ])
}
fn tileset() -> Schema {
    object(vec![
        ("tileWidth", size()),
        ("tileHeight", size()),
        ("terrainMode", terrain_mode()),
        ("terrains", array(terrain_type()).max(8)),
        ("tiles", array(tile_info())),
    ])
}
fn document_v2() -> Schema {
    object(vec![
        ("schemaVersion", literal(2)),
        ("width", size()),
        ("height", size()),
        ("palette", palette()),
        ("maxColors", int().min(1).max(MAX_COLORS as f64)),
        ("paletteLocked", boolean()),
        ("paletteNames", palette_names().optional()),
        ("ramps", ramps().optional()),
        (
            "layers",
            array(object(vec![
                ("id", id()),
                ("name", name()),
                ("visible", boolean()),
                ("locked", boolean()),
            ]))
            .min(1)
            .max(32),
        ),
        (
            "frames",
            array(object(vec![
                ("id", id()),
                ("durationMs", duration_ms()),
                ("cels", record(array(color()))),
            ]))
            .min(1)
            .max(64),
        ),
        (
            "tags",
            array(object(vec![
                ("name", name()),
                ("from", int().min(0)),
                ("to", int().min(0)),
                ("direction", tag_direction()),
                ("loop", boolean()),
            ]))
            .max(32),
        ),
        ("pivot", pivot()),
        ("tileset", tileset().optional()),
    ])
}
/// Accepts documents written before animation support; callers upgrade them with upgrade_document.
pub fn document() -> Schema {
    discriminated("schemaVersion", vec![legacy_document(), document_v2()])
}

/// The fields every drawing operation shares; apply_operations explains them once instead of per operation.
fn draw(op: &'static str, fields: Vec<(&'static str, Schema)>) -> Schema {
    let mut all = vec![
        ("op", literal(op)),
        ("layerId", id()),
        ("frameId", id().optional()),
        (
            "frameIds",
            union(vec![array(id()).min(1).max(64), literal("all")]).optional(),
        ),
        ("clip", boolean().optional()),
    ];
    all.extend(fields);
    object(all)
}
/// A position of drawn geometry: negative values reach beyond the top or left edge, which only clip allows.
fn position() -> Schema {
    int()
}
const PATTERNS: &[&str] = &[
    "solid", "checker", "bayer-12", "bayer-25", "bayer-75", "lines-h", "lines-v", "diagonal",
];
/// The dither fields of shapes and fills.
fn patterned(mut fields: Vec<(&'static str, Schema)>) -> Vec<(&'static str, Schema)> {
    fields.push(("pattern", enumeration(PATTERNS).optional()));
    fields.push(("secondary", color().optional()));
    fields
}
fn op(op: &'static str, fields: Vec<(&'static str, Schema)>) -> Schema {
    let mut all = vec![("op", literal(op))];
    all.extend(fields);
    object(all)
}

pub fn operation() -> Schema {
    let area = || rect().optional();
    discriminated(
        "op",
        vec![
            draw("pixels", vec![("points", array(tuple(vec![position(), position(), color()])).min(1))])
                .describe("Set single pixels; each point is [x, y, paletteIndex], index 0 erases."),
            draw("patch", vec![("x", position()), ("y", position()), ("width", size()), ("height", size()), ("pixels", array(color()))])
                .describe("Write a width×height block from a flat list of palette indices, row by row. Prefer rows."),
            draw(
                "rows",
                vec![
                    ("x", position()),
                    ("y", position()),
                    (
                        "rows",
                        array(string().regex_message(
                            ROW_PATTERN,
                            "Use . for transparent and 1-9, a-w for palette indices 1-32, or with encoding hex two characters per pixel: .. transparent, 01-ff.",
                        ))
                        .min(1),
                    ),
                    ("mode", enumeration(&["replace", "over"]).optional()),
                    ("encoding", enumeration(&["char", "hex"]).optional()),
                ],
            )
            .describe(r#"Write a block as text with its top-left at (x, y): one string per row, "." transparent, 1-9 and a-w = palette index 1-32, all rows equally long. encoding hex (for indices above 32) spells each pixel with two characters: ".." transparent, 01-ff = index 1-255. mode replace (default) also writes the transparent cells; over keeps existing pixels under "." or ".."."#),
            draw("line", vec![("x1", position()), ("y1", position()), ("x2", position()), ("y2", position()), ("color", color())])
                .describe("1 px line from (x1, y1) to (x2, y2), both end points included."),
            draw("rect", patterned(vec![("x", position()), ("y", position()), ("width", size()), ("height", size()), ("color", color()), ("filled", boolean().optional())]))
                .describe("Rectangle with top-left (x, y); filled (default) or, with filled false, a 1 px border."),
            draw("ellipse", patterned(vec![("x", position()), ("y", position()), ("width", size()), ("height", size()), ("color", color()), ("filled", boolean().optional())]))
                .describe("Ellipse inscribed in the box with top-left (x, y) and the given width and height (not center and radius); filled (default) or a 1 px ring."),
            draw("polygon", patterned(vec![("points", array(tuple(vec![position(), position()])).min(3).max(128)), ("color", color()), ("filled", boolean().optional())]))
                .describe("Closed polygon through the [x, y] vertices; filled (default) or outline only."),
            draw("curve", vec![("points", array(tuple(vec![position(), position()])).min(3).max(4)), ("color", color())])
                .describe("1 px pixel-perfect Bézier curve from the first to the last point: three points make a quadratic curve, four a cubic one; the middle points pull the curve without lying on it and may lie off the canvas (at most one canvas size beyond it). Use it for flowing contours such as manes, tails, hair, horns and cloth edges."),
            draw(
                "fill",
                patterned(vec![
                    ("x", coordinate()),
                    ("y", coordinate()),
                    ("color", color()),
                    ("reference", enumeration(&["layer", "composite"]).optional()),
                    ("contiguous", boolean().optional()),
                ]),
            )
            .describe("Flood fill from (x, y) over 4-connected pixels of the same index. contiguous false recolors every matching pixel in scope. reference composite reads the visible image but writes only this layer, e.g. to color under an outline layer. With pattern the region is dithered: color where the pattern applies, secondary (or the old pixels) in its gaps."),
            draw(
                "gradient",
                vec![
                    ("x", position()),
                    ("y", position()),
                    ("width", size()),
                    ("height", size()),
                    ("colors", array(color()).min(2).max(16).describe("Palette indices from start to end, e.g. a ramp from dark to light.")),
                    ("direction", enumeration(&["down", "up", "right", "left"]).optional().describe("down (default) runs from the top edge of the box to the bottom edge.")),
                    ("dither", boolean().optional().describe("true (default) mixes neighboring colors with an ordered 4×4 Bayer dither aligned to the canvas; false gives even bands.")),
                    ("preserveTransparency", boolean().optional().describe("Paint only pixels that are already opaque on this layer, e.g. to shade a drawn shape.")),
                ],
            )
            .describe("Fill the box with a gradient through the colors, e.g. a sky that lightens toward the horizon or volume on a body."),
            draw("move", vec![("dx", offset()), ("dy", offset()), ("rect", area())])
                .describe("Move the layer content (or rect) by dx/dy. The source area is cleared and the destination overwritten, including by transparent pixels; opaque pixels must stay on the canvas."),
            draw("copy", vec![("dx", offset()), ("dy", offset()), ("rect", area())])
                .describe("Copy the layer content (or rect) by dx/dy, overwriting the destination including with transparent pixels. Use stamp to keep what lies under transparency."),
            draw("flip", vec![("axis", enumeration(&["x", "y"])), ("rect", area())])
                .describe("Mirror the layer (or rect) in place: axis x swaps left and right, y swaps top and bottom."),
            draw("rotate", vec![("turns", union(vec![literal(1), literal(2), literal(3)])), ("rect", area())])
                .describe("Rotate the layer (or rect) clockwise by quarter turns, anchored at its top-left; a non-square area changes its footprint."),
            draw("replace", vec![("from", color()), ("to", color()), ("rect", area())])
                .describe("Recolor every pixel of palette index from to index to, inside rect or the edit scope."),
            draw(
                "outline",
                vec![
                    ("color", color().optional()),
                    ("rect", area()),
                    ("reference", enumeration(&["layer", "composite"]).optional()),
                    ("corners", boolean().optional()),
                    ("darken", int().min(1).max(15).optional()),
                ],
            )
            .describe("Draw a 1 px outline on the transparent pixels around the shape. reference composite outlines all visible layers onto this layer; corners false leaves out diagonal neighbors (thinner, 4-connected). darken n gives each outline pixel the color n shades darker along the ramp of the shape color it touches (a selective outline instead of one dark color); color is then the fallback for colors in no ramp, and without it such a color fails."),
            draw("shift", vec![("dx", offset()), ("dy", offset()), ("rect", area())])
                .describe("Offset the layer (or rect) with wrap-around, to bring tile edges into the middle for seam cleanup."),
            draw(
                "autotile",
                vec![
                    ("template", enumeration(&["blob", "edge", "corner"])),
                    ("x", coordinate().optional()),
                    ("y", coordinate().optional()),
                    ("terrain", int().min(1).max(8).optional()),
                ],
            )
            .describe("Complete an autotile template eight tiles wide from the hand-drawn key tiles in its first row (single, horizontal, vertical, cross, fill): blob 47 tiles, edge 16, corner keys plus 15. x/y are the template origin in tiles. Needs allowLayerChanges, full scope and even tile sizes."),
            draw(
                "stamp",
                vec![
                    ("sourceAssetId", id().optional()),
                    ("sourceLayerId", id().optional()),
                    ("sourceFrameId", id().optional()),
                    ("rect", rect().optional().describe("Source area; defaults to the whole source canvas.")),
                    ("dx", offset().optional()),
                    ("dy", offset().optional()),
                    ("mode", enumeration(&["over", "replace"]).optional()),
                    ("colorMatch", enumeration(&["exact", "nearest"]).optional()),
                ],
            )
            .describe("Copy a region from another layer, frame or asset. Destination = source position + dx/dy. sourceLayerId defaults to the target layer and sourceFrameId to the target frame. With sourceAssetId the source is that asset's current revision: sourceLayerId then defaults to its visible composite, sourceFrameId to its first frame, and colors are matched by hex (colorMatch exact, default, fails on missing colors) or to the closest palette color (nearest). mode over (default) skips transparent source pixels; replace copies them too."),
            op("add_layer", vec![("id", id()), ("name", name())])
                .describe("Add an empty layer on top. Needs allowLayerChanges and full scope, like every layer and document metadata operation."),
            op("duplicate_layer", vec![("layerId", id()), ("id", id()), ("name", name())]).describe("Insert an independent copy of layerId directly above it, in every frame."),
            op("remove_layer", vec![("layerId", id())]),
            op("update_layer", vec![("layerId", id()), ("name", name().optional()), ("visible", boolean().optional()), ("locked", boolean().optional())]),
            op("reorder_layers", vec![("layerIds", array(id()).min(1).max(32))]).describe("New order of all layers, bottom to top."),
            op("merge_layers", vec![("layerIds", array(id()).min(2).max(32))])
                .describe("Combine visible layers into the lowest of them; visible layers in between must be included."),
            op("resize_canvas", vec![("width", size()), ("height", size()), ("offsetX", offset().optional()), ("offsetY", offset().optional())])
                .describe("Set the canvas size and place the old content at offsetX/offsetY; negative offsets crop. Moves the pivot along."),
            op("add_frame", vec![("id", id()), ("index", int().min(0).optional()), ("durationMs", duration_ms().optional())])
                .describe("Add an empty frame at index (default: end). Frame operations need allowFrameChanges, every layer in scope and no rect."),
            op("duplicate_frame", vec![("frameId", id()), ("id", id()), ("index", int().min(0).optional())])
                .describe("Copy a frame with all its layers, by default directly after the source."),
            op("remove_frame", vec![("frameId", id())]),
            op("reorder_frames", vec![("frameIds", array(id()).min(1).max(64))]).describe("New order of all frames."),
            op("frame_duration", vec![("frameIds", array(id()).min(1).max(64)), ("durationMs", duration_ms())]).describe("Set the display time of the listed frames."),
            op("set_tags", vec![("tags", array(tag_input()).max(32))]).describe("Replace all animation tags; from/to are zero-based and inclusive."),
            op(
                "palette",
                vec![
                    ("colors", palette()),
                    ("remap", enumeration(&["index", "nearest"]).optional()),
                    ("maxColors", int().min(1).max(MAX_COLORS as f64).optional()),
                    ("names", array(color_name().nullable()).max(MAX_PALETTE).optional().describe(r#"Role names parallel to colors; null or "" for unnamed."#)),
                    ("ramps", ramps().optional()),
                ],
            )
            .describe("Replace the palette (colors[0] must be #00000000). remap index (default) keeps every pixel's index, so changing a color recolors its pixels; nearest moves each pixel to the closest new color. maxColors (1..255) changes the color budget of the asset, which is otherwise fixed at creation. Needs allowPaletteChanges, full scope and an unlocked palette. Without names/ramps, index keeps the existing ones and nearest drops them."),
            op(
                "palette_names",
                vec![
                    ("names", array(object(vec![("index", int().min(1).max(MAX_COLORS as f64)), ("name", color_name().nullable())])).min(1).max(MAX_COLORS as f64).optional()),
                    ("ramps", ramps().optional()),
                ],
            )
            .describe(r#"Name palette colors by role (e.g. "skin shadow") and define shading ramps without changing a pixel; null clears a name, ramps replaces all ramps. Works on a locked palette; needs allowLayerChanges and full scope."#),
            op("pivot", vec![("x", number().min(0)), ("y", number().min(0))]).describe("Set the pivot in canvas pixels (characters default to bottom center)."),
            op(
                "tileset",
                vec![
                    ("tileWidth", size().optional()),
                    ("tileHeight", size().optional()),
                    ("terrainMode", terrain_mode().optional()),
                    ("terrains", array(terrain_type()).max(8).optional()),
                ],
            )
            .describe("Set the tile grid (canvas must be a multiple of the tile size; a new size drops tile metadata), the terrain mode and up to 8 terrains."),
            op("remove_tileset", vec![]),
            op(
                "tile_properties",
                vec![(
                    "tiles",
                    array(object(vec![
                        ("id", int().min(0)),
                        ("name", tile_text().nullable().optional()),
                        ("type", tile_text().nullable().optional()),
                        ("probability", tile_probability().nullable().optional()),
                        ("collision", tile_collision().nullable().optional()),
                        ("terrain", tile_terrain().nullable().optional()),
                    ]))
                    .min(1)
                    .max(4096),
                )],
            )
            .describe("Set per-tile metadata by tile id (row by row): name, type, probability, collision rectangles in tile pixels and terrain as nine values in Tiled Wang order top, top-right, right, bottom-right, bottom, bottom-left, left, top-left plus center (0 unset, n = terrains[n-1]); null clears a field."),
        ],
    )
}

pub fn edit_scope() -> Schema {
    object(vec![
        ("layerIds", array(id()).max(32).describe("Layers this batch may change; all others are protected.")),
        ("rect", rect().optional().describe("Only pixels inside this rectangle may change.")),
        (
            "mask",
            array(string().regex_message("^[.#]+$", "Use # for writable and . for protected pixels."))
                .min(1)
                .optional()
                .describe(r##"Irregular region inside rect: one string per rect row, "#" writable, "." protected."##),
        ),
        ("frameIds", array(id()).min(1).max(64).optional().describe("Frames this batch may change; omitted means all.")),
        ("allowPaletteChanges", boolean().optional()),
        ("allowLayerChanges", boolean().optional()),
        ("allowFrameChanges", boolean().optional()),
    ])
}

fn actor() -> Schema {
    enumeration(&["human", "agent"])
}

pub const LABEL_LIMIT: usize = 300;

/// Report a schema failure inside a batch at the same operation as the editor preview.
pub(crate) fn operation_error(issues: &[Issue], partial: &Value) -> Option<AppError> {
    use PathSegment::{Index, Key};
    let issue = issues.first()?;
    let [Key(key), Index(index), path @ ..] = issue.path.as_slice() else {
        return None;
    };
    if key != "operations" {
        return None;
    }
    let op = partial["operations"][*index]["op"].as_str();
    let (field, rest) = match path {
        [Key(field), rest @ ..] => (field.as_str(), rest),
        _ => ("", path),
    };
    let error = match (op.unwrap_or_default(), field, rest) {
        ("curve", "points", []) => AppError::new("INVALID_POINTS", CURVE_POINTS_ERROR),
        ("curve", "points", [_]) => {
            AppError::new("INVALID_POINTS", "A curve point must contain x, y.")
        }
        ("curve", "points", [_, _]) => AppError::new("INVALID_COORDINATE", COORDINATE_ERROR),
        ("gradient", "colors", []) => AppError::new("INVALID_COLORS", GRADIENT_COLORS_ERROR),
        ("gradient", "direction", []) => AppError::new(
            "INVALID_OPERATION",
            "direction must be down, up, right or left.",
        ),
        ("outline", "darken", []) => AppError::new("INVALID_OPERATION", DARKEN_ERROR),
        (_, "clip" | "dither" | "preserveTransparency" | "filled" | "corners", []) => {
            AppError::new("INVALID_OPERATION", format!("{field} must be boolean."))
        }
        (_, "pattern", []) => AppError::new(
            "INVALID_OPERATION",
            format!("pattern must be one of {}.", PATTERNS.join(", ")),
        ),
        _ => {
            let mut relative = issue.clone();
            relative.path.drain(..2);
            AppError::new("INVALID_INPUT", tool_message(&[relative]))
        }
    };
    Some(error.at_operation(*index, op))
}

pub fn apply_request() -> Schema {
    object(vec![
        ("expectedRevision", id()),
        ("requestId", id()),
        ("label", string().max(LABEL_LIMIT as f64).optional()),
        ("actor", actor().optional()),
        ("runId", id().optional()),
        ("editScope", edit_scope()),
        ("operations", array(operation()).min(1).max(512)),
    ])
}

pub fn create_asset_input() -> Schema {
    object(vec![
        ("projectId", id()),
        ("name", name()),
        ("type", asset_type()),
        ("tags", array(string().max(80)).max(30).optional()),
        ("width", size().optional()),
        ("height", size().optional()),
        ("palette", palette().optional()),
        ("maxColors", int().min(1).max(MAX_COLORS as f64).optional()),
        ("paletteNames", palette_names().optional()),
        ("ramps", ramps().optional()),
        (
            "layers",
            array(object(vec![("id", id()), ("name", name())]))
                .min(1)
                .max(32)
                .optional(),
        ),
        (
            "frames",
            array(object(vec![
                ("id", id()),
                ("durationMs", duration_ms().optional()),
            ]))
            .min(1)
            .max(64)
            .optional(),
        ),
        ("animationTags", array(tag_input()).max(32).optional()),
        ("tileWidth", size().optional()),
        ("tileHeight", size().optional()),
        ("sourceAssetId", id().optional()),
        ("runId", id().optional()),
    ])
}

pub fn asset_update() -> Schema {
    object(vec![
        ("name", name().optional()),
        ("tags", array(string().max(80)).max(30).optional()),
    ])
}
pub fn project_input() -> Schema {
    object(vec![("name", name()), ("preset", preset().optional())])
}
pub fn asset_search() -> Schema {
    object(vec![
        ("projectId", id()),
        ("q", string().max(300).optional()),
        ("type", union(vec![asset_type(), literal("")]).optional()),
    ])
}
pub fn project_update() -> Schema {
    object(vec![
        ("name", name().optional()),
        ("style", project_style().optional()),
    ])
}
pub fn restore_input() -> Schema {
    object(vec![
        ("revisionId", id()),
        ("expectedRevision", id()),
        ("requestId", id()),
        ("label", string().max(LABEL_LIMIT as f64).optional()),
        ("actor", actor().optional()),
    ])
}
pub fn run_input() -> Schema {
    object(vec![
        ("projectId", id()),
        ("assetId", id().optional()),
        ("prompt", string().trim().min(1).max(12000)),
        (
            "quality",
            run_quality().optional().describe("Review and batch budget: draft (quick sketch), standard (default) or polished (more correction rounds, no time target)."),
        ),
    ])
}
pub fn review_input() -> Schema {
    object(vec![
        ("revisionId", id()),
        ("observations", string().trim().min(1).max(6000)),
        ("issues", array(string().max(1000)).max(30)),
        (
            "reviewer",
            enumeration(&["self", "independent"]).optional().describe("independent when a separate agent that saw only the image and the task wrote these observations."),
        ),
    ])
}
fn run_status() -> Schema {
    enumeration(&[
        "active",
        "completed",
        "needs_review",
        "cancelled",
        "interrupted",
    ])
}
fn artist_run_import() -> Schema {
    run_input().extend(vec![
        ("id", id()),
        ("status", run_status()),
        (
            "reviews",
            array(review_input().extend(vec![("createdAt", string().datetime())])).max(8),
        ),
        ("inspectedRevisionId", id().optional()),
        ("inspectedFrameIds", array(id()).max(64).optional()),
        ("batchCount", int().min(0).max(400)),
        ("createdAt", string().datetime()),
        ("updatedAt", string().datetime()),
    ])
}

fn frame_size_together(input: &Map<String, Value>) -> Option<&'static str> {
    (input.contains_key("frameWidth") != input.contains_key("frameHeight"))
        .then_some("frameWidth and frameHeight belong together.")
}

pub fn import_png_input() -> Schema {
    object(vec![
        ("projectId", id()),
        ("name", name()),
        ("type", asset_type()),
        ("pngBase64", string().min(1)),
        ("frameWidth", size().optional()),
        ("frameHeight", size().optional()),
        ("frameCount", int().min(1).max(64).optional()),
        ("durationMs", duration_ms().optional()),
    ])
    .refine(frame_size_together)
}

/// A revision of a project file without its document, which is read apart from the rest.
fn revision_import() -> Schema {
    object(vec![
        ("id", id()),
        ("assetId", id()),
        ("parentId", id().nullable()),
        ("label", string().max(LABEL_LIMIT as f64)),
        ("actor", enumeration(&["human", "agent", "import"])),
        ("runId", id().optional()),
        ("operations", array(operation()).max(512)),
        ("validation", unknown().optional()),
        ("createdAt", string().datetime()),
    ])
}

/// A project file. It has no limits of its own, because every project that can be exported must import again.
pub fn project_bundle() -> Schema {
    object(vec![
        ("kind", literal("pixelator-project")),
        ("schemaVersion", union(vec![literal(1), literal(2)])),
        (
            "project",
            object(vec![
                ("id", id()),
                ("name", name()),
                ("style", project_style()),
                ("createdAt", string().datetime()),
            ]),
        ),
        (
            "assets",
            array(object(vec![
                ("id", id()),
                ("projectId", id()),
                ("name", name()),
                ("type", asset_type()),
                ("tags", array(string().max(80)).max(30)),
                ("headRevisionId", id()),
                ("sourceAssetId", id().optional()),
                ("style", project_style()),
                ("createdAt", string().datetime()),
                ("updatedAt", string().datetime()),
            ])),
        ),
        ("revisions", array(revision_import())),
        ("runs", array(artist_run_import()).optional()),
    ])
}
