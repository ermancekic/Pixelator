//! The operations of a batch. A request spells each one as a flat JSON object whose "op" names its kind.
use serde::de::Error;
use serde::{Deserialize, Deserializer};
use serde_json::Value;

use crate::json::Patch;
use crate::paint::{Direction, Pattern};
use crate::types::{
    AnimationTagInput, AutotileTemplate, ColorRamp, Rect, RowEncoding, TerrainMode, TerrainType,
};

/// One edit of a batch.
#[derive(Clone, Debug, PartialEq)]
pub enum Operation {
    /// Draws on a layer, once per target frame.
    Draw(Draw, DrawOp),
    /// Changes layers, frames, tags, the palette, the canvas or tiles, or poses several layers at once.
    Structure(StructureOp),
}

impl Operation {
    /// The name in the request's "op" field.
    pub fn name(&self) -> &'static str {
        match self {
            Operation::Draw(_, op) => op.name(),
            Operation::Structure(op) => op.name(),
        }
    }
}

impl<'de> Deserialize<'de> for Operation {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let request = Value::deserialize(deserializer)?;
        let draws = request
            .get("op")
            .and_then(Value::as_str)
            .is_some_and(|name| DrawOp::NAMES.contains(&name));
        if draws {
            Draw::deserialize(&request)
                .and_then(|draw| Ok(Operation::Draw(draw, DrawOp::deserialize(request)?)))
        } else {
            StructureOp::deserialize(request).map(Operation::Structure)
        }
        .map_err(D::Error::custom)
    }
}

/// Frames a drawing operation repeats on: a list, or every frame the edit scope allows.
#[derive(Clone, Debug, PartialEq)]
pub enum FrameIds {
    All,
    List(Vec<String>),
}

impl<'de> Deserialize<'de> for FrameIds {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        match Value::deserialize(deserializer)? {
            Value::String(text) if text == "all" => Ok(FrameIds::All),
            Value::Array(items) => items
                .into_iter()
                .map(|item| match item {
                    Value::String(id) => Ok(id),
                    _ => Err(Error::custom("frameIds must list frame IDs")),
                })
                .collect::<Result<Vec<_>, _>>()
                .map(FrameIds::List),
            _ => Err(Error::custom(r#"frameIds must be a list or "all""#)),
        }
    }
}

/// The layer and frames a drawing operation writes. clip drops opaque pixels beyond the canvas instead of failing.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Draw {
    pub layer_id: String,
    #[serde(default)]
    pub frame_id: Option<String>,
    #[serde(default)]
    pub frame_ids: Option<FrameIds>,
    #[serde(default)]
    pub clip: Option<bool>,
}

impl Draw {
    /// A single layer without further options.
    pub(crate) fn on(layer_id: &str) -> Self {
        Self {
            layer_id: layer_id.to_string(),
            frame_id: None,
            frame_ids: None,
            clip: None,
        }
    }
}

/// The color a shape is painted with; a pattern leaves gaps, which take the secondary color or stay as they are.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
pub struct Paint {
    pub color: i64,
    #[serde(default)]
    pub pattern: Option<Pattern>,
    #[serde(default)]
    pub secondary: Option<i64>,
}

/// A rectangle or the ellipse inside it, filled unless filled is false.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Shape {
    #[serde(flatten)]
    pub area: Rect,
    #[serde(flatten)]
    pub paint: Paint,
    #[serde(default)]
    pub filled: Option<bool>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RowsMode {
    Replace,
    Over,
}

/// Pixels as text, one string per row.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Rows {
    pub x: i64,
    pub y: i64,
    pub rows: Vec<String>,
    #[serde(default)]
    pub mode: Option<RowsMode>,
    #[serde(default)]
    pub encoding: Option<RowEncoding>,
}

/// Which pixels a fill or an outline looks at: those of the target layer or of the visible image.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Reference {
    Layer,
    Composite,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Fill {
    pub x: i64,
    pub y: i64,
    #[serde(flatten)]
    pub paint: Paint,
    #[serde(default)]
    pub reference: Option<Reference>,
    #[serde(default)]
    pub contiguous: Option<bool>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Gradient {
    #[serde(flatten)]
    pub area: Rect,
    pub colors: Vec<i64>,
    #[serde(default)]
    pub direction: Option<Direction>,
    #[serde(default)]
    pub dither: Option<bool>,
    #[serde(default)]
    pub preserve_transparency: Option<bool>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Axis {
    X,
    Y,
}

/// darken takes each outline pixel's color from the ramp of the color it touches; color is then only the fallback.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Outline {
    #[serde(default)]
    pub color: Option<i64>,
    #[serde(default)]
    pub rect: Option<Rect>,
    #[serde(default)]
    pub reference: Option<Reference>,
    #[serde(default)]
    pub corners: Option<bool>,
    #[serde(default)]
    pub darken: Option<i64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum StampMode {
    Over,
    Replace,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ColorMatch {
    Exact,
    Nearest,
}

/// Copies a region from another layer or frame, or from another asset, whose colors are matched to this palette.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Stamp {
    #[serde(default)]
    pub source_asset_id: Option<String>,
    #[serde(default)]
    pub source_layer_id: Option<String>,
    #[serde(default)]
    pub source_frame_id: Option<String>,
    #[serde(default)]
    pub rect: Option<Rect>,
    #[serde(default)]
    pub dx: Option<i64>,
    #[serde(default)]
    pub dy: Option<i64>,
    #[serde(default)]
    pub mode: Option<StampMode>,
    #[serde(default)]
    pub color_match: Option<ColorMatch>,
}

/// Completes a tile template from its key tiles, which start at tile column x and row y.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Autotile {
    pub template: AutotileTemplate,
    #[serde(default)]
    pub x: Option<i64>,
    #[serde(default)]
    pub y: Option<i64>,
    #[serde(default)]
    pub terrain: Option<i64>,
}

/// The half that a mirror operation copies onto the opposite one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Side {
    Left,
    Right,
    Top,
    Bottom,
}

/// What a drawing operation does with its target.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum DrawOp {
    Pixels {
        points: Vec<[i64; 3]>,
    },
    Patch {
        #[serde(flatten)]
        area: Rect,
        pixels: Vec<i64>,
    },
    Rows(Rows),
    Line {
        x1: i64,
        y1: i64,
        x2: i64,
        y2: i64,
        color: i64,
    },
    Rect(Shape),
    Ellipse(Shape),
    Polygon {
        points: Vec<[i64; 2]>,
        #[serde(flatten)]
        paint: Paint,
        #[serde(default)]
        filled: Option<bool>,
    },
    Curve {
        points: Vec<[i64; 2]>,
        color: i64,
    },
    Fill(Fill),
    Gradient(Gradient),
    Move {
        dx: i64,
        dy: i64,
        #[serde(default)]
        rect: Option<Rect>,
    },
    Copy {
        dx: i64,
        dy: i64,
        #[serde(default)]
        rect: Option<Rect>,
    },
    Flip {
        axis: Axis,
        #[serde(default)]
        rect: Option<Rect>,
    },
    Mirror {
        from: Side,
        #[serde(default)]
        rect: Option<Rect>,
    },
    Rotate {
        turns: i64,
        #[serde(default)]
        rect: Option<Rect>,
    },
    RotateFree {
        degrees: f64,
        #[serde(default)]
        pivot: Option<(f64, f64)>,
        #[serde(default)]
        rect: Option<Rect>,
    },
    Replace {
        from: i64,
        to: i64,
        #[serde(default)]
        rect: Option<Rect>,
    },
    Outline(Outline),
    Shift {
        dx: i64,
        dy: i64,
        #[serde(default)]
        rect: Option<Rect>,
    },
    Autotile(Autotile),
    Stamp(Stamp),
}

impl DrawOp {
    /// Every name of a drawing operation; any other name is one of a structure operation.
    pub const NAMES: [&'static str; 21] = [
        "pixels",
        "patch",
        "rows",
        "line",
        "rect",
        "ellipse",
        "polygon",
        "curve",
        "fill",
        "gradient",
        "move",
        "copy",
        "flip",
        "mirror",
        "rotate",
        "rotate_free",
        "replace",
        "outline",
        "shift",
        "autotile",
        "stamp",
    ];

    pub fn name(&self) -> &'static str {
        match self {
            DrawOp::Pixels { .. } => "pixels",
            DrawOp::Patch { .. } => "patch",
            DrawOp::Rows(_) => "rows",
            DrawOp::Line { .. } => "line",
            DrawOp::Rect(_) => "rect",
            DrawOp::Ellipse(_) => "ellipse",
            DrawOp::Polygon { .. } => "polygon",
            DrawOp::Curve { .. } => "curve",
            DrawOp::Fill(_) => "fill",
            DrawOp::Gradient(_) => "gradient",
            DrawOp::Move { .. } => "move",
            DrawOp::Copy { .. } => "copy",
            DrawOp::Flip { .. } => "flip",
            DrawOp::Mirror { .. } => "mirror",
            DrawOp::Rotate { .. } => "rotate",
            DrawOp::RotateFree { .. } => "rotate_free",
            DrawOp::Replace { .. } => "replace",
            DrawOp::Outline(_) => "outline",
            DrawOp::Shift { .. } => "shift",
            DrawOp::Autotile(_) => "autotile",
            DrawOp::Stamp(_) => "stamp",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Remap {
    Index,
    Nearest,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct PaletteNameEntry {
    pub index: i64,
    pub name: Option<String>,
}

/// Per-tile metadata changes; null clears a field.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
pub struct TileInfoInput {
    pub id: i64,
    #[serde(default)]
    pub name: Patch<String>,
    #[serde(rename = "type", default)]
    pub kind: Patch<String>,
    #[serde(default)]
    pub probability: Patch<f64>,
    #[serde(default)]
    pub collision: Patch<Vec<Rect>>,
    #[serde(default)]
    pub terrain: Patch<Vec<i64>>,
}

/// A part of a figure: a layer that turns around a joint and follows its parent.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PosePart {
    pub layer_id: String,
    pub joint: (f64, f64),
    #[serde(default)]
    pub parent: Option<String>,
}

/// How a part turns and moves in one frame, on top of what its parents do.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PoseMove {
    pub layer_id: String,
    #[serde(default)]
    pub degrees: Option<f64>,
    #[serde(default)]
    pub dx: Option<i64>,
    #[serde(default)]
    pub dy: Option<i64>,
}

/// One frame to draw; ground is the canvas row that the lowest pixel of the figure stands on.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Pose {
    pub frame_id: String,
    #[serde(default)]
    pub moves: Vec<PoseMove>,
    #[serde(default)]
    pub ground: Option<i64>,
}

/// What a structure operation changes.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum StructureOp {
    #[serde(rename_all = "camelCase")]
    AddFrame {
        id: String,
        #[serde(default)]
        index: Option<i64>,
        #[serde(default)]
        duration_ms: Option<i64>,
    },
    #[serde(rename_all = "camelCase")]
    DuplicateFrame {
        frame_id: String,
        id: String,
        #[serde(default)]
        index: Option<i64>,
    },
    #[serde(rename_all = "camelCase")]
    RemoveFrame {
        frame_id: String,
    },
    #[serde(rename_all = "camelCase")]
    ReorderFrames {
        frame_ids: Vec<String>,
    },
    #[serde(rename_all = "camelCase")]
    FrameDuration {
        frame_ids: Vec<String>,
        duration_ms: i64,
    },
    SetTags {
        tags: Vec<AnimationTagInput>,
    },
    AddLayer {
        id: String,
        name: String,
    },
    #[serde(rename_all = "camelCase")]
    DuplicateLayer {
        layer_id: String,
        id: String,
        name: String,
    },
    #[serde(rename_all = "camelCase")]
    RemoveLayer {
        layer_id: String,
    },
    #[serde(rename_all = "camelCase")]
    UpdateLayer {
        layer_id: String,
        #[serde(default)]
        name: Option<String>,
        #[serde(default)]
        visible: Option<bool>,
        #[serde(default)]
        locked: Option<bool>,
    },
    #[serde(rename_all = "camelCase")]
    ReorderLayers {
        layer_ids: Vec<String>,
    },
    #[serde(rename_all = "camelCase")]
    MergeLayers {
        layer_ids: Vec<String>,
    },
    #[serde(rename_all = "camelCase")]
    ResizeCanvas {
        width: i64,
        height: i64,
        #[serde(default)]
        offset_x: Option<i64>,
        #[serde(default)]
        offset_y: Option<i64>,
    },
    #[serde(rename_all = "camelCase")]
    Palette {
        colors: Vec<String>,
        #[serde(default)]
        remap: Option<Remap>,
        #[serde(default)]
        max_colors: Option<i64>,
        #[serde(default)]
        names: Option<Vec<Option<String>>>,
        #[serde(default)]
        ramps: Option<Vec<ColorRamp>>,
    },
    PaletteNames {
        #[serde(default)]
        names: Option<Vec<PaletteNameEntry>>,
        #[serde(default)]
        ramps: Option<Vec<ColorRamp>>,
    },
    Pivot {
        x: f64,
        y: f64,
    },
    #[serde(rename_all = "camelCase")]
    Tileset {
        #[serde(default)]
        tile_width: Option<i64>,
        #[serde(default)]
        tile_height: Option<i64>,
        #[serde(default)]
        terrain_mode: Option<TerrainMode>,
        #[serde(default)]
        terrains: Option<Vec<TerrainType>>,
    },
    RemoveTileset {},
    /// Draws the parts of a figure into other frames, turned around their joints.
    #[serde(rename_all = "camelCase")]
    Pose {
        source_frame_id: String,
        parts: Vec<PosePart>,
        poses: Vec<Pose>,
    },
    TileProperties {
        tiles: Vec<TileInfoInput>,
    },
}

impl StructureOp {
    pub fn name(&self) -> &'static str {
        match self {
            StructureOp::AddFrame { .. } => "add_frame",
            StructureOp::DuplicateFrame { .. } => "duplicate_frame",
            StructureOp::RemoveFrame { .. } => "remove_frame",
            StructureOp::ReorderFrames { .. } => "reorder_frames",
            StructureOp::FrameDuration { .. } => "frame_duration",
            StructureOp::SetTags { .. } => "set_tags",
            StructureOp::AddLayer { .. } => "add_layer",
            StructureOp::DuplicateLayer { .. } => "duplicate_layer",
            StructureOp::RemoveLayer { .. } => "remove_layer",
            StructureOp::UpdateLayer { .. } => "update_layer",
            StructureOp::ReorderLayers { .. } => "reorder_layers",
            StructureOp::MergeLayers { .. } => "merge_layers",
            StructureOp::ResizeCanvas { .. } => "resize_canvas",
            StructureOp::Palette { .. } => "palette",
            StructureOp::PaletteNames { .. } => "palette_names",
            StructureOp::Pivot { .. } => "pivot",
            StructureOp::Tileset { .. } => "tileset",
            StructureOp::RemoveTileset { .. } => "remove_tileset",
            StructureOp::Pose { .. } => "pose",
            StructureOp::TileProperties { .. } => "tile_properties",
        }
    }
}
