//! The schemas of project files.
use std::sync::LazyLock;

use pixelator_engine::raster_text::MAX_COLORS;
use pixelator_engine::rules::{MAX_FRAMES, MAX_LAYERS, MAX_OPERATIONS, MAX_TAGS};
use pixelator_engine::tiles::MAX_TERRAINS;
use pixelator_engine::types::RunQuality;

use super::operations::operation;
use super::*;
use crate::run_limits::run_limits;

fn pivot() -> Schema {
    object(vec![("x", number(0.0..)), ("y", number(0.0..))])
}

/// What documents of every version hold before their layers.
fn canvas(version: i64) -> Schema {
    object(vec![
        ("schemaVersion", literal(version)),
        ("width", size()),
        ("height", size()),
        ("palette", palette()),
        ("maxColors", int(1..=MAX_COLORS)),
        ("paletteLocked", boolean()),
        ("paletteNames", palette_names().optional()),
        ("ramps", ramps().optional()),
    ])
}

fn layer() -> Schema {
    object(vec![
        ("id", id()),
        ("name", name()),
        ("visible", boolean()),
        ("locked", boolean()),
    ])
}

fn legacy_document() -> Schema {
    let layer = layer().extend(vec![("pixels", list(color(), ..))]);
    canvas(1).extend(vec![
        ("layers", list(layer, 1..=MAX_LAYERS)),
        ("pivot", pivot()),
    ])
}

fn tileset() -> Schema {
    let tile = object(vec![
        ("id", int(0..)),
        ("name", tile_text().optional()),
        ("type", tile_text().optional()),
        ("probability", tile_probability().optional()),
        ("collision", tile_collision().optional()),
        ("terrain", tile_terrain().optional()),
    ]);
    object(vec![
        ("tileWidth", size()),
        ("tileHeight", size()),
        ("terrainMode", terrain_mode()),
        ("terrains", list(terrain_type(), ..=MAX_TERRAINS)),
        ("tiles", list(tile, ..)),
    ])
}

fn current_document() -> Schema {
    let frame = object(vec![
        ("id", id()),
        ("durationMs", duration_ms()),
        ("cels", record(list(color(), ..))),
    ]);
    let tag = object(vec![
        ("name", name()),
        ("from", int(0..)),
        ("to", int(0..)),
        ("direction", tag_direction()),
        ("loop", boolean()),
    ]);
    canvas(2).extend(vec![
        ("layers", list(layer(), 1..=MAX_LAYERS)),
        ("frames", list(frame, 1..=MAX_FRAMES)),
        ("tags", list(tag, ..=MAX_TAGS)),
        ("pivot", pivot()),
        ("tileset", tileset().optional()),
    ])
}

/// A document of any version; upgrade_document lifts those written before animation support.
pub fn document() -> &'static Schema {
    static DOCUMENT: LazyLock<Schema> =
        LazyLock::new(|| tagged("schemaVersion", vec![legacy_document(), current_document()]));
    &DOCUMENT
}

/// A point in time as the service writes it: ISO 8601 in UTC.
fn timestamp() -> Schema {
    pattern(
        r"^(?:(?:\d\d[2468][048]|\d\d[13579][26]|\d\d0[48]|[02468][048]00|[13579][26]00)-02-29|\d{4}-(?:(?:0[13578]|1[02])-(?:0[1-9]|[12]\d|3[01])|(?:0[469]|11)-(?:0[1-9]|[12]\d|30)|(?:02)-(?:0[1-9]|1\d|2[0-8])))T(?:(?:[01]\d|2[0-3]):[0-5]\d:[0-5]\d(?:\.\d+)?(?:Z))$",
        "an ISO 8601 time in UTC",
    )
}

fn asset() -> Schema {
    object(vec![
        ("id", id()),
        ("projectId", id()),
        ("name", name()),
        ("type", asset_type()),
        ("tags", asset_tags()),
        ("headRevisionId", id()),
        ("sourceAssetId", id().optional()),
        ("style", project_style()),
        ("createdAt", timestamp()),
        ("updatedAt", timestamp()),
    ])
}

/// A revision without its document, which is read apart from the rest.
fn revision() -> Schema {
    object(vec![
        ("id", id()),
        ("assetId", id()),
        ("parentId", id().nullable()),
        ("label", text(..=LABEL_LIMIT)),
        ("actor", choice(["human", "agent", "import"])),
        ("runId", id().optional()),
        ("operations", list(operation(), ..=MAX_OPERATIONS)),
        ("validation", any().optional()),
        ("createdAt", timestamp()),
    ])
}

fn run() -> Schema {
    // The largest budget of any quality.
    let limits = run_limits(RunQuality::Polished);
    let review = ReviewInput::schema()
        .clone()
        .extend(vec![("createdAt", timestamp())]);
    RunInput::schema().clone().extend(vec![
        ("id", id()),
        ("status", run_status()),
        ("reviews", list(review, ..=limits.reviews)),
        ("inspectedRevisionId", id().optional()),
        ("inspectedFrameIds", list(id(), ..=MAX_FRAMES).optional()),
        ("batchCount", int(0..=limits.batches)),
        ("createdAt", timestamp()),
        ("updatedAt", timestamp()),
    ])
}

/// A project file. It has no limits of its own, because every project that can be exported must import again.
pub fn project_file() -> Schema {
    let project = object(vec![
        ("id", id()),
        ("name", name()),
        ("style", project_style()),
        ("createdAt", timestamp()),
    ]);
    object(vec![
        ("kind", literal("pixelator-project")),
        ("schemaVersion", union(vec![literal(1), literal(2)])),
        ("project", project),
        ("assets", list(asset(), ..)),
        ("revisions", list(revision(), ..)),
        ("runs", list(run(), ..).optional()),
    ])
}
