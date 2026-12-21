//! The data model shared by the engine, the renderers and the server. Field names and optional fields serialize like
//! the JSON that Pixelator has always stored, so existing databases and project files stay readable.
use indexmap::IndexMap;
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value;

use crate::json::{Patch, js_number, js_number_option};
use crate::paint::{Direction, Pattern};

/// One raster per layer ID, in layer creation order: palette indices, row by row.
pub type Cels = IndexMap<String, Vec<u8>>;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AssetType {
    Character,
    Item,
    Prop,
    Ui,
    Tileset,
}

impl AssetType {
    pub fn as_str(self) -> &'static str {
        match self {
            AssetType::Character => "character",
            AssetType::Item => "item",
            AssetType::Prop => "prop",
            AssetType::Ui => "ui",
            AssetType::Tileset => "tileset",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum PixelStyle {
    #[serde(rename = "1-bit")]
    OneBit,
    #[serde(rename = "game-boy")]
    GameBoy,
    #[serde(rename = "8-bit")]
    EightBit,
    #[serde(rename = "16-bit")]
    SixteenBit,
}

impl PixelStyle {
    pub const ALL: [PixelStyle; 4] = [
        PixelStyle::OneBit,
        PixelStyle::GameBoy,
        PixelStyle::EightBit,
        PixelStyle::SixteenBit,
    ];
    pub fn as_str(self) -> &'static str {
        match self {
            PixelStyle::OneBit => "1-bit",
            PixelStyle::GameBoy => "game-boy",
            PixelStyle::EightBit => "8-bit",
            PixelStyle::SixteenBit => "16-bit",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Perspective {
    Front,
    Side,
    TopDown,
    ThreeQuarter,
    Isometric,
}

/// A named run of palette indices from dark to light, for shading one material consistently.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ColorRamp {
    pub name: String,
    pub indices: Vec<i64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Rect {
    pub x: i64,
    pub y: i64,
    pub width: i64,
    pub height: i64,
}

impl Rect {
    pub fn new(x: i64, y: i64, width: i64, height: i64) -> Self {
        Self {
            x,
            y,
            width,
            height,
        }
    }
    pub fn contains(&self, x: i64, y: i64) -> bool {
        x >= self.x && y >= self.y && x < self.x + self.width && y < self.y + self.height
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PixelLayer {
    pub id: String,
    pub name: String,
    pub visible: bool,
    pub locked: bool,
}

/// One frame of the animation; cels hold one raster per layer ID.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PixelFrame {
    pub id: String,
    pub duration_ms: i64,
    pub cels: Cels,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TagDirection {
    Forward,
    Reverse,
    Pingpong,
}

/// A named frame range; from/to are zero-based and inclusive.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AnimationTag {
    pub name: String,
    pub from: i64,
    pub to: i64,
    pub direction: TagDirection,
    #[serde(rename = "loop")]
    pub looping: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AnimationTagInput {
    pub name: String,
    pub from: i64,
    pub to: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub direction: Option<TagDirection>,
    #[serde(rename = "loop", default, skip_serializing_if = "Option::is_none")]
    pub looping: Option<bool>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TerrainMode {
    Corner,
    Edge,
    Mixed,
}

impl TerrainMode {
    pub fn as_str(self) -> &'static str {
        match self {
            TerrainMode::Corner => "corner",
            TerrainMode::Edge => "edge",
            TerrainMode::Mixed => "mixed",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TerrainType {
    pub name: String,
    pub color: String,
}

/// Metadata of one grid tile; id counts row by row. terrain has nine slots: Tiled's Wang ID order (top, top-right,
/// right, bottom-right, bottom, bottom-left, left, top-left) plus the center; 0 is unset, n refers to terrains[n - 1].
/// collision rectangles use pixel coordinates inside the tile.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TileInfo {
    pub id: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(rename = "type", default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
    #[serde(
        with = "js_number_option",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub probability: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub collision: Option<Vec<Rect>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub terrain: Option<Vec<i64>>,
}

impl TileInfo {
    pub fn bare(id: i64) -> Self {
        Self {
            id,
            name: None,
            kind: None,
            probability: None,
            collision: None,
            terrain: None,
        }
    }
    /// Whether anything besides the id is set.
    pub fn has_metadata(&self) -> bool {
        self.name.is_some()
            || self.kind.is_some()
            || self.probability.is_some()
            || self.collision.is_some()
            || self.terrain.is_some()
    }
}

/// A tile grid over the whole canvas, one terrain set and per-tile metadata; frames animate every tile together.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Tileset {
    pub tile_width: i64,
    pub tile_height: i64,
    pub terrain_mode: TerrainMode,
    pub terrains: Vec<TerrainType>,
    pub tiles: Vec<TileInfo>,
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

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AutotileTemplate {
    Blob,
    Edge,
    Corner,
}

impl AutotileTemplate {
    pub fn as_str(self) -> &'static str {
        match self {
            AutotileTemplate::Blob => "blob",
            AutotileTemplate::Edge => "edge",
            AutotileTemplate::Corner => "corner",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Pivot {
    #[serde(with = "js_number")]
    pub x: f64,
    #[serde(with = "js_number")]
    pub y: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PixelDocument {
    pub schema_version: i64,
    pub width: i64,
    pub height: i64,
    pub palette: Vec<String>,
    pub max_colors: i64,
    pub palette_locked: bool,
    /// Role names parallel to palette ("" = unnamed; index 0 is transparency).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub palette_names: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ramps: Option<Vec<ColorRamp>>,
    pub layers: Vec<PixelLayer>,
    pub frames: Vec<PixelFrame>,
    pub tags: Vec<AnimationTag>,
    pub pivot: Pivot,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tileset: Option<Tileset>,
}

impl PixelDocument {
    pub fn cells(&self) -> usize {
        (self.width * self.height) as usize
    }
    pub fn frame(&self, id: &str) -> Option<&PixelFrame> {
        self.frames.iter().find(|frame| frame.id == id)
    }
    pub fn layer(&self, id: &str) -> Option<&PixelLayer> {
        self.layers.iter().find(|layer| layer.id == id)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectStyle {
    pub preset: PixelStyle,
    pub palette: Vec<String>,
    pub max_colors: i64,
    pub palette_locked: bool,
    pub width: i64,
    pub height: i64,
    pub perspective: Perspective,
    pub lighting: String,
    pub outline: String,
    pub theme: String,
    /// Defaults for new assets that use the project palette.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub palette_names: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ramps: Option<Vec<ColorRamp>>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Project {
    pub id: String,
    pub name: String,
    pub style: ProjectStyle,
    pub created_at: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AssetPreview {
    pub id: String,
    pub name: String,
    pub head_revision_id: String,
}

/// A project with what its overview card shows: asset count, last change and the most recently changed assets.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectOverview {
    #[serde(flatten)]
    pub project: Project,
    pub asset_count: usize,
    pub updated_at: String,
    pub previews: Vec<AssetPreview>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Asset {
    pub id: String,
    pub project_id: String,
    pub name: String,
    #[serde(rename = "type")]
    pub kind: AssetType,
    pub tags: Vec<String>,
    pub head_revision_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_asset_id: Option<String>,
    pub style: ProjectStyle,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    Error,
    Warning,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Issue {
    pub code: String,
    pub severity: Severity,
    pub message: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layer_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub frame_id: Option<String>,
}

impl Issue {
    pub fn error(code: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            code: code.into(),
            severity: Severity::Error,
            message: message.into(),
            layer_id: None,
            frame_id: None,
        }
    }
    pub fn warning(code: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            code: code.into(),
            severity: Severity::Warning,
            message: message.into(),
            layer_id: None,
            frame_id: None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FrameReport {
    pub frame_id: String,
    pub opaque_pixels: i64,
    pub bounding_box: Option<Rect>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ValidationReport {
    pub valid: bool,
    pub issues: Vec<Issue>,
    pub color_count: i64,
    pub opaque_pixels: i64,
    pub bounding_box: Option<Rect>,
    pub isolated_pixels: i64,
    /// Opaque pixels with no pixel of their own color within two pixels; reports stored before it read as 0.
    #[serde(default)]
    pub stray_pixels: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub frames: Option<Vec<FrameReport>>,
}

/// changedPixels counts changed (frame, position) pairs; boundingBox covers all frames.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PixelDiff {
    pub changed_pixels: i64,
    pub changed_layers: Vec<String>,
    pub changed_frames: Vec<String>,
    pub bounding_box: Option<Rect>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Actor {
    Human,
    Agent,
    Import,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Revision {
    pub id: String,
    pub asset_id: String,
    pub parent_id: Option<String>,
    pub document: PixelDocument,
    pub label: String,
    pub actor: Actor,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub run_id: Option<String>,
    /// The operations as the request gave them; history only, never replayed.
    pub operations: Vec<Value>,
    pub validation: ValidationReport,
    pub created_at: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RevisionSummary {
    pub id: String,
    pub asset_id: String,
    pub parent_id: Option<String>,
    pub label: String,
    pub actor: Actor,
    pub created_at: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AssetDetail {
    pub asset: Asset,
    pub revision: Revision,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EditScope {
    pub layer_ids: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rect: Option<Rect>,
    /// Writable pixels inside rect, one string per row: "#" writable, "." protected.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mask: Option<Vec<String>>,
    /// Writable frames; omitted means every frame.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub frame_ids: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub allow_palette_changes: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub allow_layer_changes: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub allow_frame_changes: Option<bool>,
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
                    _ => Err(serde::de::Error::custom("frameIds must list frame IDs")),
                })
                .collect::<Result<Vec<_>, _>>()
                .map(FrameIds::List),
            _ => Err(serde::de::Error::custom(
                r#"frameIds must be a list or "all""#,
            )),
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

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RowsMode {
    Replace,
    Over,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RowEncoding {
    Char,
    Hex,
}

impl RowEncoding {
    pub fn as_str(self) -> &'static str {
        match self {
            RowEncoding::Char => "char",
            RowEncoding::Hex => "hex",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Reference {
    Layer,
    Composite,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Axis {
    X,
    Y,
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

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct LayerInput {
    pub id: String,
    pub name: String,
}

/// One edit of a batch. Drawing operations carry `draw`; the others change layers, frames, tags, palette or tiles.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum Operation {
    Pixels {
        #[serde(flatten)]
        draw: Draw,
        points: Vec<[i64; 3]>,
    },
    Patch {
        #[serde(flatten)]
        draw: Draw,
        x: i64,
        y: i64,
        width: i64,
        height: i64,
        pixels: Vec<i64>,
    },
    Rows {
        #[serde(flatten)]
        draw: Draw,
        x: i64,
        y: i64,
        rows: Vec<String>,
        #[serde(default)]
        mode: Option<RowsMode>,
        #[serde(default)]
        encoding: Option<RowEncoding>,
    },
    Line {
        #[serde(flatten)]
        draw: Draw,
        x1: i64,
        y1: i64,
        x2: i64,
        y2: i64,
        color: i64,
    },
    Rect {
        #[serde(flatten)]
        draw: Draw,
        x: i64,
        y: i64,
        width: i64,
        height: i64,
        color: i64,
        #[serde(default)]
        filled: Option<bool>,
        #[serde(default)]
        pattern: Option<Pattern>,
        #[serde(default)]
        secondary: Option<i64>,
    },
    Ellipse {
        #[serde(flatten)]
        draw: Draw,
        x: i64,
        y: i64,
        width: i64,
        height: i64,
        color: i64,
        #[serde(default)]
        filled: Option<bool>,
        #[serde(default)]
        pattern: Option<Pattern>,
        #[serde(default)]
        secondary: Option<i64>,
    },
    Polygon {
        #[serde(flatten)]
        draw: Draw,
        points: Vec<[i64; 2]>,
        color: i64,
        #[serde(default)]
        filled: Option<bool>,
        #[serde(default)]
        pattern: Option<Pattern>,
        #[serde(default)]
        secondary: Option<i64>,
    },
    Curve {
        #[serde(flatten)]
        draw: Draw,
        points: Vec<[i64; 2]>,
        color: i64,
    },
    Fill {
        #[serde(flatten)]
        draw: Draw,
        x: i64,
        y: i64,
        color: i64,
        #[serde(default)]
        reference: Option<Reference>,
        #[serde(default)]
        contiguous: Option<bool>,
        #[serde(default)]
        pattern: Option<Pattern>,
        #[serde(default)]
        secondary: Option<i64>,
    },
    #[serde(rename_all = "camelCase")]
    Gradient {
        #[serde(flatten)]
        draw: Draw,
        x: i64,
        y: i64,
        width: i64,
        height: i64,
        colors: Vec<i64>,
        #[serde(default)]
        direction: Option<Direction>,
        #[serde(default)]
        dither: Option<bool>,
        #[serde(default)]
        preserve_transparency: Option<bool>,
    },
    Move {
        #[serde(flatten)]
        draw: Draw,
        dx: i64,
        dy: i64,
        #[serde(default)]
        rect: Option<Rect>,
    },
    Copy {
        #[serde(flatten)]
        draw: Draw,
        dx: i64,
        dy: i64,
        #[serde(default)]
        rect: Option<Rect>,
    },
    Flip {
        #[serde(flatten)]
        draw: Draw,
        axis: Axis,
        #[serde(default)]
        rect: Option<Rect>,
    },
    Rotate {
        #[serde(flatten)]
        draw: Draw,
        turns: i64,
        #[serde(default)]
        rect: Option<Rect>,
    },
    Replace {
        #[serde(flatten)]
        draw: Draw,
        from: i64,
        to: i64,
        #[serde(default)]
        rect: Option<Rect>,
    },
    Outline {
        #[serde(flatten)]
        draw: Draw,
        #[serde(default)]
        color: Option<i64>,
        #[serde(default)]
        rect: Option<Rect>,
        #[serde(default)]
        reference: Option<Reference>,
        #[serde(default)]
        corners: Option<bool>,
        #[serde(default)]
        darken: Option<i64>,
    },
    Shift {
        #[serde(flatten)]
        draw: Draw,
        dx: i64,
        dy: i64,
        #[serde(default)]
        rect: Option<Rect>,
    },
    Autotile {
        #[serde(flatten)]
        draw: Draw,
        template: AutotileTemplate,
        #[serde(default)]
        x: Option<i64>,
        #[serde(default)]
        y: Option<i64>,
        #[serde(default)]
        terrain: Option<i64>,
    },
    #[serde(rename_all = "camelCase")]
    Stamp {
        #[serde(flatten)]
        draw: Draw,
        #[serde(default)]
        source_asset_id: Option<String>,
        #[serde(default)]
        source_layer_id: Option<String>,
        #[serde(default)]
        source_frame_id: Option<String>,
        #[serde(default)]
        rect: Option<Rect>,
        #[serde(default)]
        dx: Option<i64>,
        #[serde(default)]
        dy: Option<i64>,
        #[serde(default)]
        mode: Option<StampMode>,
        #[serde(default)]
        color_match: Option<ColorMatch>,
    },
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
    TileProperties {
        tiles: Vec<TileInfoInput>,
    },
}

impl Operation {
    /// The name in the request's "op" field.
    pub fn name(&self) -> &'static str {
        match self {
            Operation::Pixels { .. } => "pixels",
            Operation::Patch { .. } => "patch",
            Operation::Rows { .. } => "rows",
            Operation::Line { .. } => "line",
            Operation::Rect { .. } => "rect",
            Operation::Ellipse { .. } => "ellipse",
            Operation::Polygon { .. } => "polygon",
            Operation::Curve { .. } => "curve",
            Operation::Fill { .. } => "fill",
            Operation::Gradient { .. } => "gradient",
            Operation::Move { .. } => "move",
            Operation::Copy { .. } => "copy",
            Operation::Flip { .. } => "flip",
            Operation::Rotate { .. } => "rotate",
            Operation::Replace { .. } => "replace",
            Operation::Outline { .. } => "outline",
            Operation::Shift { .. } => "shift",
            Operation::Autotile { .. } => "autotile",
            Operation::Stamp { .. } => "stamp",
            Operation::AddFrame { .. } => "add_frame",
            Operation::DuplicateFrame { .. } => "duplicate_frame",
            Operation::RemoveFrame { .. } => "remove_frame",
            Operation::ReorderFrames { .. } => "reorder_frames",
            Operation::FrameDuration { .. } => "frame_duration",
            Operation::SetTags { .. } => "set_tags",
            Operation::AddLayer { .. } => "add_layer",
            Operation::DuplicateLayer { .. } => "duplicate_layer",
            Operation::RemoveLayer { .. } => "remove_layer",
            Operation::UpdateLayer { .. } => "update_layer",
            Operation::ReorderLayers { .. } => "reorder_layers",
            Operation::MergeLayers { .. } => "merge_layers",
            Operation::ResizeCanvas { .. } => "resize_canvas",
            Operation::Palette { .. } => "palette",
            Operation::PaletteNames { .. } => "palette_names",
            Operation::Pivot { .. } => "pivot",
            Operation::Tileset { .. } => "tileset",
            Operation::RemoveTileset { .. } => "remove_tileset",
            Operation::TileProperties { .. } => "tile_properties",
        }
    }

    /// The target of a drawing operation; None for structure, palette and tile operations.
    pub fn draw(&self) -> Option<&Draw> {
        match self {
            Operation::Pixels { draw, .. }
            | Operation::Patch { draw, .. }
            | Operation::Rows { draw, .. }
            | Operation::Line { draw, .. }
            | Operation::Rect { draw, .. }
            | Operation::Ellipse { draw, .. }
            | Operation::Polygon { draw, .. }
            | Operation::Curve { draw, .. }
            | Operation::Fill { draw, .. }
            | Operation::Gradient { draw, .. }
            | Operation::Move { draw, .. }
            | Operation::Copy { draw, .. }
            | Operation::Flip { draw, .. }
            | Operation::Rotate { draw, .. }
            | Operation::Replace { draw, .. }
            | Operation::Outline { draw, .. }
            | Operation::Shift { draw, .. }
            | Operation::Autotile { draw, .. }
            | Operation::Stamp { draw, .. } => Some(draw),
            _ => None,
        }
    }

    pub fn draw_mut(&mut self) -> Option<&mut Draw> {
        match self {
            Operation::Pixels { draw, .. }
            | Operation::Patch { draw, .. }
            | Operation::Rows { draw, .. }
            | Operation::Line { draw, .. }
            | Operation::Rect { draw, .. }
            | Operation::Ellipse { draw, .. }
            | Operation::Polygon { draw, .. }
            | Operation::Curve { draw, .. }
            | Operation::Fill { draw, .. }
            | Operation::Gradient { draw, .. }
            | Operation::Move { draw, .. }
            | Operation::Copy { draw, .. }
            | Operation::Flip { draw, .. }
            | Operation::Rotate { draw, .. }
            | Operation::Replace { draw, .. }
            | Operation::Outline { draw, .. }
            | Operation::Shift { draw, .. }
            | Operation::Autotile { draw, .. }
            | Operation::Stamp { draw, .. } => Some(draw),
            _ => None,
        }
    }
}

/// Options for a new document; what is left out gets the engine's defaults.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CreateDocumentInput {
    pub width: i64,
    pub height: i64,
    pub palette: Option<Vec<String>>,
    pub max_colors: Option<i64>,
    pub palette_locked: Option<bool>,
    pub palette_names: Option<Vec<String>>,
    pub ramps: Option<Vec<ColorRamp>>,
    pub layers: Option<Vec<LayerInput>>,
    pub pivot: Option<Pivot>,
    pub frames: Option<Vec<FrameInput>>,
    pub tags: Option<Vec<AnimationTagInput>>,
    /// Tile width and height of a new tile grid.
    pub tile_size: Option<(i64, i64)>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FrameInput {
    pub id: String,
    #[serde(default)]
    pub duration_ms: Option<i64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RunQuality {
    Draft,
    Standard,
    Polished,
}

impl RunQuality {
    pub fn as_str(self) -> &'static str {
        match self {
            RunQuality::Draft => "draft",
            RunQuality::Standard => "standard",
            RunQuality::Polished => "polished",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Reviewer {
    #[serde(rename = "self")]
    Myself,
    Independent,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Review {
    pub revision_id: String,
    pub observations: String,
    pub issues: Vec<String>,
    /// Who looked: the drawing agent itself or a separate reviewer that saw only the image and the task.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reviewer: Option<Reviewer>,
    pub created_at: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RunStatus {
    Active,
    Completed,
    NeedsReview,
    Cancelled,
    Interrupted,
}

impl RunStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            RunStatus::Active => "active",
            RunStatus::Completed => "completed",
            RunStatus::NeedsReview => "needs_review",
            RunStatus::Cancelled => "cancelled",
            RunStatus::Interrupted => "interrupted",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ArtistRun {
    pub project_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub asset_id: Option<String>,
    pub prompt: String,
    /// Review and batch budget; missing means standard.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quality: Option<RunQuality>,
    pub id: String,
    pub status: RunStatus,
    pub reviews: Vec<Review>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub inspected_revision_id: Option<String>,
    /// Frames shown in full by the inspections of inspectedRevisionId so far.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub inspected_frame_ids: Option<Vec<String>>,
    pub batch_count: i64,
    pub created_at: String,
    pub updated_at: String,
}
