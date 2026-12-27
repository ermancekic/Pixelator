//! The requests of the HTTP API and the MCP tools. Each is a type with the schema that checks it, so a handler only sees
//! requests that are complete and within the limits.
use pixelator_engine::AppError;
use pixelator_engine::raster_text::MAX_COLORS;
use pixelator_engine::rules::{
    MAX_COLLISION_AREAS, MAX_COLOR_NAME, MAX_FRAME_MS, MAX_ID, MAX_NAME, MAX_RAMPS,
    MAX_TILE_PROBABILITY, MAX_TILE_TEXT, MIN_FRAME_MS, RAMP_COLORS,
};
use pixelator_engine::tiles::{MAX_TERRAINS, TERRAIN_SLOTS};
use pixelator_engine::types::PixelStyle;
use serde::de::DeserializeOwned;
use serde_json::Value;

use crate::schema::*;

mod operations;
mod project_file;
mod requests;

use operations::operation_error;
pub use project_file::{document, project_file};
pub use requests::*;

/// A request that a schema checks before it is read as its type.
pub trait Input: DeserializeOwned {
    fn schema() -> &'static Schema;
}

/// Names the schema of an input type; it is built once.
macro_rules! input {
    ($type:ty, $schema:expr) => {
        impl $crate::contracts::Input for $type {
            fn schema() -> &'static $crate::schema::Schema {
                static SCHEMA: std::sync::LazyLock<$crate::schema::Schema> =
                    std::sync::LazyLock::new(|| $schema);
                &SCHEMA
            }
        }
    };
}
pub(crate) use input;

/// Checks a JSON request and reads it. What is wrong inside a batch is reported at its operation, as the editor's
/// preview reports it.
pub fn parse<T: Input>(value: &Value) -> Result<T, AppError> {
    let checked = T::schema().parse(value).map_err(|issues| {
        operation_error(&issues, value).unwrap_or_else(|| invalid_input(&issues))
    })?;
    read(checked)
}

/// Checks and reads the query of a URL.
pub fn parse_query<T: Input>(query: &str) -> Result<T, AppError> {
    let checked = T::schema()
        .parse_query(query)
        .map_err(|issues| invalid_input(&issues))?;
    read(checked)
}

fn read<T: DeserializeOwned>(checked: Value) -> Result<T, AppError> {
    serde_json::from_value(checked)
        .map_err(|error| AppError::new("INVALID_INPUT", error.to_string()))
}

pub fn invalid_input(issues: &[Issue]) -> AppError {
    let issues: Vec<String> = issues.iter().map(ToString::to_string).collect();
    AppError::new("INVALID_INPUT", issues.join("; "))
}

/// Palette entries, the transparent one included.
const MAX_PALETTE: usize = MAX_COLORS as usize + 1;

fn coordinate() -> Schema {
    int(0..)
}
pub fn size() -> Schema {
    int(1..)
}
fn offset() -> Schema {
    int(..)
}
fn color() -> Schema {
    int(0..=MAX_COLORS)
}
pub fn id() -> Schema {
    text(1..=MAX_ID).unlisted_length()
}
pub fn name() -> Schema {
    trimmed(1..=MAX_NAME)
}
/// The name of an animation tag in a request that selects its frames.
pub fn tag_name() -> Schema {
    text(1..=MAX_NAME)
}
pub fn asset_type() -> Schema {
    choice(["character", "item", "prop", "ui", "tileset"])
}
pub fn asset_tags() -> Schema {
    list(text(..=80), ..=30)
}
/// Words to search assets for.
pub fn search() -> Schema {
    text(..=300)
}
fn preset() -> Schema {
    choice(PixelStyle::ALL.map(PixelStyle::as_str))
}
fn color_name() -> Schema {
    text(..=MAX_COLOR_NAME)
}
fn palette_names() -> Schema {
    list(color_name(), ..=MAX_PALETTE).describe(
        r#"Role names parallel to the palette, "" for unnamed; entry 0 belongs to transparency."#,
    )
}
fn ramps() -> Schema {
    let indices =
        list(int(1..=MAX_COLORS), RAMP_COLORS).describe("Palette indices from dark to light.");
    let ramp = object(vec![
        ("name", trimmed(1..=MAX_COLOR_NAME)),
        ("indices", indices),
    ]);
    list(ramp, ..=MAX_RAMPS).describe("Named shading ramps of palette indices, dark to light.")
}
fn palette() -> Schema {
    let color = pattern(
        "^#[0-9a-fA-F]{6}([0-9a-fA-F]{2})?$",
        "a color #RRGGBB or #RRGGBBAA",
    );
    list(color, 2..=MAX_PALETTE)
}
pub fn rect() -> Schema {
    object(vec![
        ("x", coordinate()),
        ("y", coordinate()),
        ("width", size()),
        ("height", size()),
    ])
}
fn project_style() -> Schema {
    object(vec![
        ("preset", preset()),
        ("palette", palette()),
        ("maxColors", int(1..=MAX_COLORS)),
        ("paletteLocked", boolean()),
        ("width", size()),
        ("height", size()),
        (
            "perspective",
            choice(["front", "side", "top-down", "three-quarter", "isometric"]),
        ),
        ("lighting", text(..=300)),
        ("outline", text(..=300)),
        ("theme", text(..=1000)),
        ("paletteNames", palette_names().optional()),
        ("ramps", ramps().optional()),
    ])
}
pub fn duration_ms() -> Schema {
    int(MIN_FRAME_MS..=MAX_FRAME_MS)
}
fn tag_direction() -> Schema {
    choice(["forward", "reverse", "pingpong"])
}
fn tag_input() -> Schema {
    object(vec![
        ("name", name()),
        ("from", int(0..)),
        ("to", int(0..)),
        ("direction", tag_direction().optional()),
        ("loop", boolean().optional()),
    ])
}
fn terrain_mode() -> Schema {
    choice(["corner", "edge", "mixed"])
}
fn terrain_type() -> Schema {
    object(vec![("name", name()), ("color", rgb())])
}
/// An opaque color.
pub fn rgb() -> Schema {
    pattern("^#[0-9a-fA-F]{6}$", "a color #RRGGBB")
}
fn tile_text() -> Schema {
    trimmed(1..=MAX_TILE_TEXT)
}
fn tile_probability() -> Schema {
    number(0.0..=MAX_TILE_PROBABILITY)
}
fn tile_collision() -> Schema {
    list(rect(), ..=MAX_COLLISION_AREAS)
}
fn tile_terrain() -> Schema {
    list(int(0..=MAX_TERRAINS as i64), TERRAIN_SLOTS..=TERRAIN_SLOTS)
}
