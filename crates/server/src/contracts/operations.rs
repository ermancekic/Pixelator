//! The schema of a batch's operations and edit scope, and how its errors read.
use pixelator_engine::AppError;
use pixelator_engine::raster_text::{MAX_COLORS, ROW_PATTERN, find_unknown_symbol};
use pixelator_engine::rules::{
    COORDINATE_ERROR, CURVE_POINTS, CURVE_POINTS_ERROR, DARKEN_ERROR, DARKEN_STEPS,
    GRADIENT_COLORS, GRADIENT_COLORS_ERROR, MAX_FRAMES, MAX_LAYERS, MAX_TAGS, POLYGON_POINTS,
};
use pixelator_engine::tiles::MAX_TERRAINS;
use pixelator_engine::types::RowEncoding;
use serde_json::Value;

use super::*;

/// The fields every drawing operation shares; apply_operations explains them once instead of per operation.
fn draw(op: &'static str, fields: Vec<(&'static str, Schema)>) -> Schema {
    let mut all = vec![
        ("op", literal(op)),
        ("layerId", id()),
        ("frameId", id().optional()),
        (
            "frameIds",
            union(vec![list(id(), 1..=MAX_FRAMES), literal("all")]).optional(),
        ),
        ("clip", boolean().optional()),
    ];
    all.extend(fields);
    object(all)
}
/// A position of drawn geometry: negative values reach beyond the top or left edge, which only clip allows.
fn position() -> Schema {
    int(..)
}
const PATTERNS: &[&str] = &[
    "solid", "checker", "bayer-12", "bayer-25", "bayer-75", "lines-h", "lines-v", "diagonal",
];
/// The dither fields of shapes and fills.
fn patterned(mut fields: Vec<(&'static str, Schema)>) -> Vec<(&'static str, Schema)> {
    fields.push(("pattern", choice(PATTERNS.iter().copied()).optional()));
    fields.push(("secondary", color().optional()));
    fields
}
/// [x, y] in canvas pixels, also between them.
fn point() -> Schema {
    tuple(vec![number(..), number(..)])
}
fn degrees() -> Schema {
    number(-360.0..=360.0)
}
fn op(op: &'static str, fields: Vec<(&'static str, Schema)>) -> Schema {
    let mut all = vec![("op", literal(op))];
    all.extend(fields);
    object(all)
}

pub fn operation() -> Schema {
    let area = || rect().optional();
    tagged(
        "op",
        vec![
            draw("pixels", vec![("points", list(tuple(vec![position(), position(), color()]), 1..))])
                .describe("Set single pixels; each point is [x, y, paletteIndex], index 0 erases."),
            draw("patch", vec![("x", position()), ("y", position()), ("width", size()), ("height", size()), ("pixels", list(color(), ..))])
                .describe("Write a width×height block from a flat list of palette indices, row by row. Prefer rows."),
            draw(
                "rows",
                vec![
                    ("x", position()),
                    ("y", position()),
                    (
                        "rows",
                        list(
                            pattern(
                                ROW_PATTERN,
                                "a row with . for transparent and 1-9, a-w for palette indices 1-32, or with encoding hex two characters per pixel: .. transparent, 01-ff",
                            ),
                            1..,
                        ),
                    ),
                    ("mode", choice(["replace", "over"]).optional()),
                    ("encoding", choice(["char", "hex"]).optional()),
                ],
            )
            .describe(r#"Write a block as text with its top-left at (x, y): one string per row, "." transparent, 1-9 and a-w = palette index 1-32, all rows equally long. encoding hex (for indices above 32) spells each pixel with two characters: ".." transparent, 01-ff = index 1-255. mode replace (default) also writes the transparent cells; over keeps existing pixels under "." or ".."."#),
            draw("line", vec![("x1", position()), ("y1", position()), ("x2", position()), ("y2", position()), ("color", color())])
                .describe("1 px line from (x1, y1) to (x2, y2), both end points included."),
            draw("rect", patterned(vec![("x", position()), ("y", position()), ("width", size()), ("height", size()), ("color", color()), ("filled", boolean().optional())]))
                .describe("Rectangle with top-left (x, y); filled (default) or, with filled false, a 1 px border."),
            draw("ellipse", patterned(vec![("x", position()), ("y", position()), ("width", size()), ("height", size()), ("color", color()), ("filled", boolean().optional())]))
                .describe("Ellipse inscribed in the box with top-left (x, y) and the given width and height (not center and radius); filled (default) or a 1 px ring."),
            draw("polygon", patterned(vec![("points", list(tuple(vec![position(), position()]), POLYGON_POINTS)), ("color", color()), ("filled", boolean().optional())]))
                .describe("Closed polygon through the [x, y] vertices; filled (default) or outline only."),
            draw("curve", vec![("points", list(tuple(vec![position(), position()]), CURVE_POINTS)), ("color", color())])
                .describe("1 px pixel-perfect Bézier curve from the first to the last point: three points make a quadratic curve, four a cubic one; the middle points pull the curve without lying on it and may lie off the canvas (at most one canvas size beyond it). Use it for flowing contours such as manes, tails, hair, horns and cloth edges."),
            draw(
                "fill",
                patterned(vec![
                    ("x", coordinate()),
                    ("y", coordinate()),
                    ("color", color()),
                    ("reference", choice(["layer", "composite"]).optional()),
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
                    ("colors", list(color(), GRADIENT_COLORS).describe("Palette indices from start to end, e.g. a ramp from dark to light.")),
                    ("direction", choice(["down", "up", "right", "left"]).optional().describe("down (default) runs from the top edge of the box to the bottom edge.")),
                    ("dither", boolean().optional().describe("true (default) mixes neighboring colors with an ordered 4×4 Bayer dither aligned to the canvas; false gives even bands.")),
                    ("preserveTransparency", boolean().optional().describe("Paint only pixels that are already opaque on this layer, e.g. to shade a drawn shape.")),
                ],
            )
            .describe("Fill the box with a gradient through the colors, e.g. a sky that lightens toward the horizon or volume on a body."),
            draw("move", vec![("dx", offset()), ("dy", offset()), ("rect", area())])
                .describe("Move the layer content (or rect) by dx/dy. The source area is cleared and the destination overwritten, including by transparent pixels; opaque pixels must stay on the canvas."),
            draw("copy", vec![("dx", offset()), ("dy", offset()), ("rect", area())])
                .describe("Copy the layer content (or rect) by dx/dy, overwriting the destination including with transparent pixels. Use stamp to keep what lies under transparency."),
            draw("flip", vec![("axis", choice(["x", "y"])), ("rect", area())])
                .describe("Mirror the layer (or rect) in place: axis x swaps left and right, y swaps top and bottom."),
            draw("mirror", vec![("from", choice(["left", "right", "top", "bottom"])), ("rect", area())])
                .describe("Make the layer (or rect) symmetric: copy the half named by from, mirrored, onto the opposite half and overwrite it, including with transparent pixels. Draw one half of a front-facing character, shield, door or emblem, then mirror it. The axis is the middle of rect; the middle column or row of an odd size stays."),
            draw("rotate", vec![("turns", union(vec![literal(1), literal(2), literal(3)])), ("rect", area())])
                .describe("Rotate the layer (or rect) clockwise by quarter turns, anchored at its top-left; a non-square area changes its footprint."),
            draw("rotate_free", vec![("degrees", degrees()), ("pivot", point().optional()), ("rect", area())])
                .describe("Turn the layer (or rect) clockwise by any angle around pivot and draw it over what lies there, e.g. a raised sword or a tilted head. Uses only the colors it finds; slanted edges stay clean steps. pivot is [x, y] in canvas pixels, x + 0.5 being the middle of pixel x; default: the middle of rect. Turn a straight drawing once instead of turning a result again, which wears it down."),
            draw("replace", vec![("from", color()), ("to", color()), ("rect", area())])
                .describe("Recolor every pixel of palette index from to index to, inside rect or the edit scope."),
            draw(
                "outline",
                vec![
                    ("color", color().optional()),
                    ("rect", area()),
                    ("reference", choice(["layer", "composite"]).optional()),
                    ("corners", boolean().optional()),
                    ("darken", int(DARKEN_STEPS).optional()),
                ],
            )
            .describe("Draw a 1 px outline on the transparent pixels around the shape. reference composite outlines all visible layers onto this layer; corners false leaves out diagonal neighbors (thinner, 4-connected). darken n gives each outline pixel the color n shades darker along the ramp of the shape color it touches (a selective outline instead of one dark color); color is then the fallback for colors in no ramp, and without it such a color fails."),
            draw("shift", vec![("dx", offset()), ("dy", offset()), ("rect", area())])
                .describe("Offset the layer (or rect) with wrap-around, to bring tile edges into the middle for seam cleanup."),
            draw(
                "autotile",
                vec![
                    ("template", choice(["blob", "edge", "corner"])),
                    ("x", coordinate().optional()),
                    ("y", coordinate().optional()),
                    ("terrain", int(1..=MAX_TERRAINS as i64).optional()),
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
                    ("mode", choice(["over", "replace"]).optional()),
                    ("colorMatch", choice(["exact", "nearest"]).optional()),
                ],
            )
            .describe("Copy a region from another layer, frame or asset. Destination = source position + dx/dy. sourceLayerId defaults to the target layer and sourceFrameId to the target frame. With sourceAssetId the source is that asset's current revision: sourceLayerId then defaults to its visible composite, sourceFrameId to its first frame, and colors are matched by hex (colorMatch exact, default, fails on missing colors) or to the closest palette color (nearest). mode over (default) skips transparent source pixels; replace copies them too."),
            op("add_layer", vec![("id", id()), ("name", name())])
                .describe("Add an empty layer on top. Needs allowLayerChanges and full scope, like every layer and document metadata operation."),
            op("duplicate_layer", vec![("layerId", id()), ("id", id()), ("name", name())]).describe("Insert an independent copy of layerId directly above it, in every frame."),
            op("remove_layer", vec![("layerId", id())]),
            op("update_layer", vec![("layerId", id()), ("name", name().optional()), ("visible", boolean().optional()), ("locked", boolean().optional())]),
            op("reorder_layers", vec![("layerIds", list(id(), 1..=MAX_LAYERS))]).describe("New order of all layers, bottom to top."),
            op("merge_layers", vec![("layerIds", list(id(), 2..=MAX_LAYERS))])
                .describe("Combine visible layers into the lowest of them; visible layers in between must be included."),
            op("resize_canvas", vec![("width", size()), ("height", size()), ("offsetX", offset().optional()), ("offsetY", offset().optional())])
                .describe("Set the canvas size and place the old content at offsetX/offsetY; negative offsets crop. Moves the pivot along."),
            op("add_frame", vec![("id", id()), ("index", int(0..).optional()), ("durationMs", duration_ms().optional())])
                .describe("Add an empty frame at index (default: end). Frame operations need allowFrameChanges, every layer in scope and no rect."),
            op("duplicate_frame", vec![("frameId", id()), ("id", id()), ("index", int(0..).optional())])
                .describe("Copy a frame with all its layers, by default directly after the source."),
            op("remove_frame", vec![("frameId", id())]),
            op("reorder_frames", vec![("frameIds", list(id(), 1..=MAX_FRAMES))]).describe("New order of all frames."),
            op("frame_duration", vec![("frameIds", list(id(), 1..=MAX_FRAMES)), ("durationMs", duration_ms())]).describe("Set the display time of the listed frames."),
            op("set_tags", vec![("tags", list(tag_input(), ..=MAX_TAGS))]).describe("Replace all animation tags; from/to are zero-based and inclusive."),
            op(
                "palette",
                vec![
                    ("colors", palette()),
                    ("remap", choice(["index", "nearest"]).optional()),
                    ("maxColors", int(1..=MAX_COLORS).optional()),
                    ("names", list(color_name().nullable(), ..=MAX_PALETTE).optional().describe(r#"Role names parallel to colors; null or "" for unnamed."#)),
                    ("ramps", ramps().optional()),
                ],
            )
            .describe("Replace the palette (colors[0] must be #00000000). remap index (default) keeps every pixel's index, so changing a color recolors its pixels; nearest moves each pixel to the closest new color. maxColors (1..255) changes the color budget of the asset, which is otherwise fixed at creation. Needs allowPaletteChanges, full scope and an unlocked palette. Without names/ramps, index keeps the existing ones and nearest drops them."),
            op(
                "palette_names",
                vec![
                    ("names", list(object(vec![("index", int(1..=MAX_COLORS)), ("name", color_name().nullable())]), 1..=MAX_COLORS as usize).optional()),
                    ("ramps", ramps().optional()),
                ],
            )
            .describe(r#"Name palette colors by role (e.g. "skin shadow") and define shading ramps without changing a pixel; null clears a name, ramps replaces all ramps. Works on a locked palette; needs allowLayerChanges and full scope."#),
            op("pivot", vec![("x", number(0.0..)), ("y", number(0.0..))]).describe("Set the pivot in canvas pixels (characters default to bottom center)."),
            op(
                "tileset",
                vec![
                    ("tileWidth", size().optional()),
                    ("tileHeight", size().optional()),
                    ("terrainMode", terrain_mode().optional()),
                    ("terrains", list(terrain_type(), ..=MAX_TERRAINS).optional()),
                ],
            )
            .describe("Set the tile grid (canvas must be a multiple of the tile size; a new size drops tile metadata), the terrain mode and up to 8 terrains."),
            op("remove_tileset", vec![]),
            op(
                "pose",
                vec![
                    ("sourceFrameId", id()),
                    (
                        "parts",
                        list(object(vec![("layerId", id()), ("joint", point()), ("parent", id().optional())]), 1..=MAX_LAYERS)
                            .describe("Layers that move, each with the point it turns around and the layer it hangs on, parents first."),
                    ),
                    (
                        "poses",
                        list(
                            object(vec![
                                ("frameId", id()),
                                (
                                    "moves",
                                    list(
                                        object(vec![("layerId", id()), ("degrees", degrees().optional()), ("dx", offset().optional()), ("dy", offset().optional())]),
                                        ..=MAX_LAYERS,
                                    )
                                    .optional(),
                                ),
                                ("ground", coordinate().optional().describe("Canvas row the lowest pixel of the parts stands on in this frame.")),
                            ]),
                            1..=MAX_FRAMES,
                        ),
                    ),
                ],
            )
            .describe("Draw a figure once with its limbs on layers of their own, then get every frame of a walk or an attack from it: each pose replaces the part layers of its frame with those of sourceFrameId, turned clockwise by degrees around their joints and moved by dx/dy. Parts follow their parent. Other layers and the frames' order stay; the frames must exist. Draw each part whole, also where a neighbor covers it, so that no gap opens at a joint."),
            op(
                "tile_properties",
                vec![(
                    "tiles",
                    list(object(vec![
                        ("id", int(0..)),
                        ("name", tile_text().nullable().optional()),
                        ("type", tile_text().nullable().optional()),
                        ("probability", tile_probability().nullable().optional()),
                        ("collision", tile_collision().nullable().optional()),
                        ("terrain", tile_terrain().nullable().optional()),
                    ]), 1..=4096),
                )],
            )
            .describe("Set per-tile metadata by tile id (row by row): name, type, probability, collision rectangles in tile pixels and terrain as nine values in Tiled Wang order top, top-right, right, bottom-right, bottom, bottom-left, left, top-left plus center (0 unset, n = terrains[n-1]); null clears a field."),
        ],
    )
}

pub fn edit_scope() -> Schema {
    object(vec![
        ("layerIds", list(id(), ..=MAX_LAYERS).describe("Layers this batch may change; all others are protected.")),
        ("rect", rect().optional().describe("Only pixels inside this rectangle may change.")),
        (
            "mask",
            list(pattern("^[.#]+$", "a row of # for writable and . for protected pixels"), 1..)
                .optional()
                .describe(r##"Irregular region inside rect: one string per rect row, "#" writable, "." protected."##),
        ),
        ("frameIds", list(id(), 1..=MAX_FRAMES).optional().describe("Frames this batch may change; omitted means all.")),
        ("allowPaletteChanges", boolean().optional()),
        ("allowLayerChanges", boolean().optional()),
        ("allowFrameChanges", boolean().optional()),
    ])
}

/// What the schema refuses inside a batch, with the code and message the engine gives it where the engine checks it too.
pub(super) fn operation_error(issues: &[Issue], request: &Value) -> Option<AppError> {
    use PathSegment::{Index, Key};
    let issue = issues.first()?;
    let [Key(key), Index(index), path @ ..] = issue.path.as_slice() else {
        return None;
    };
    if key != "operations" {
        return None;
    }
    let operation = &request["operations"][*index];
    let op = operation["op"].as_str();
    let op = op.filter(|_| !matches!(path, [Key(field)] if field == "op"));
    let (field, rest) = match path {
        [Key(field), rest @ ..] => (field.as_str(), rest),
        _ => ("", path),
    };
    let as_checked = || {
        invalid_input(&[Issue {
            path: path.to_vec(),
            message: issue.message.clone(),
        }])
    };
    // The engine names the first unknown symbol, which can stand in an earlier row than the one refused here.
    let unknown_symbol = || {
        let encoding = match operation["encoding"].as_str() {
            Some("hex") => RowEncoding::Hex,
            _ => RowEncoding::Char,
        };
        let mut rows = operation["rows"].as_array()?.iter().enumerate();
        rows.find_map(|(row, text)| find_unknown_symbol(text.as_str()?, row, encoding))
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
        ("rows", "rows", [Index(_)]) => unknown_symbol().unwrap_or_else(as_checked),
        _ => as_checked(),
    };
    Some(error.at_operation(*index, op))
}
