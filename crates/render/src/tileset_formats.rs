//! Tileset layout and file formats behind the export plan (export_plan.rs).
use std::collections::{BTreeSet, HashMap, HashSet};

use pixelator_engine::engine::{assert_document, composite_indices, render_frame};
use pixelator_engine::errors::{AppError, AppResult};
use pixelator_engine::tiles::{CENTER, WANG_POSITIONS, effective_terrain, tile_grid, tile_rect};
use pixelator_engine::types::{PixelDocument, Rect, TerrainMode, TileInfo, Tileset};
use serde::Serialize;
use serde_json::{Map, Value, json};

use crate::js;

pub const TILED_VERSION: &str = "1.10";

/// Extruded edges and spacing in pixels; None means 0.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TilesetExportOptions {
    pub extrude: Option<i64>,
    pub spacing: Option<i64>,
}

/// Where tiles sit in the exported image. Frames of an animated tileset are stacked as further blocks of rows, so the
/// tile with local ID n in frame k has ID n + k * tilesPerFrame. Extruded edges and spacing become Tiled's
/// margin/spacing and Godot's margins/separation.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TilesetLayout {
    pub tile_width: i64,
    pub tile_height: i64,
    pub columns: i64,
    pub rows: i64,
    pub tiles_per_frame: i64,
    pub frames: i64,
    pub extrude: i64,
    pub margin: i64,
    pub spacing: i64,
    pub image_width: i64,
    pub image_height: i64,
    pub tile_count: i64,
    pub animated: Vec<i64>,
}

fn require_tileset(doc: &PixelDocument) -> AppResult<&Tileset> {
    doc.tileset
        .as_ref()
        .ok_or_else(|| AppError::new("NO_TILESET", "This asset has no tile grid."))
}

/// Tiles whose visible pixels change in any later frame.
pub fn animated_tiles(doc: &PixelDocument) -> AppResult<Vec<i64>> {
    let tileset = require_tileset(doc)?;
    let count = tile_grid(
        tileset.tile_width,
        tileset.tile_height,
        doc.width,
        doc.height,
    )
    .count;
    if doc.frames.len() < 2 {
        return Ok(Vec::new());
    }
    assert_document(doc)?;
    let rasters = doc
        .frames
        .iter()
        .map(|frame| composite_indices(doc, frame))
        .collect::<Vec<_>>();
    let width = doc.width as usize;
    let mut result = Vec::new();
    for id in 0..count {
        let area = tile_rect(tileset.tile_width, tileset.tile_height, doc.width, id);
        let changed = rasters[1..].iter().any(|raster| {
            (area.y..area.y + area.height).any(|y| {
                let start = y as usize * width + area.x as usize;
                raster[start..start + area.width as usize]
                    != rasters[0][start..start + area.width as usize]
            })
        });
        if changed {
            result.push(id);
        }
    }
    Ok(result)
}

pub fn tileset_layout(
    doc: &PixelDocument,
    options: &TilesetExportOptions,
) -> AppResult<TilesetLayout> {
    let tileset = require_tileset(doc)?;
    let extrude = options.extrude.unwrap_or(0);
    let spacing = options.spacing.unwrap_or(0);
    if !(0..=4).contains(&extrude) || !(0..=8).contains(&spacing) {
        return Err(AppError::new(
            "INVALID_LAYOUT",
            "Extrude must be 0–4 and spacing 0–8 pixels.",
        ));
    }
    let grid = tile_grid(
        tileset.tile_width,
        tileset.tile_height,
        doc.width,
        doc.height,
    );
    let animated = animated_tiles(doc)?;
    let frames = if animated.is_empty() {
        1
    } else {
        doc.frames.len() as i64
    };
    let gap = 2 * extrude + spacing;
    let total_rows = grid.rows * frames;
    Ok(TilesetLayout {
        tile_width: tileset.tile_width,
        tile_height: tileset.tile_height,
        columns: grid.columns,
        rows: grid.rows,
        tiles_per_frame: grid.count,
        frames,
        extrude,
        margin: extrude,
        spacing: gap,
        image_width: grid.columns * tileset.tile_width + (grid.columns - 1) * gap + 2 * extrude,
        image_height: total_rows * tileset.tile_height + (total_rows - 1) * gap + 2 * extrude,
        tile_count: grid.count * frames,
        animated,
    })
}

/// The top-left image pixel of a tile.
pub fn tile_origin(layout: &TilesetLayout, id: i64) -> (i64, i64) {
    (
        layout.margin + id % layout.columns * (layout.tile_width + layout.spacing),
        layout.margin + id / layout.columns * (layout.tile_height + layout.spacing),
    )
}

/// The tileset image and the layout it follows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TilesetImage {
    pub rgba: Vec<u8>,
    pub layout: TilesetLayout,
}

/// The tileset image as RGBA: every tile at its grid place, edges repeated outward by extrude pixels against texture
/// bleeding. A layout already computed for these options is reused.
pub fn tileset_rgba(
    doc: &PixelDocument,
    options: &TilesetExportOptions,
    layout: Option<TilesetLayout>,
) -> AppResult<TilesetImage> {
    let layout = match layout {
        Some(layout) => layout,
        None => tileset_layout(doc, options)?,
    };
    let tileset = require_tileset(doc)?;
    let (tw, th, e) = (layout.tile_width, layout.tile_height, layout.extrude);
    assert_document(doc)?;
    let mut rgba = vec![0u8; (layout.image_width * layout.image_height * 4) as usize];
    for f in 0..layout.frames {
        let frame = render_frame(doc, &doc.frames[f as usize]);
        for local in 0..layout.tiles_per_frame {
            let source = tile_rect(tileset.tile_width, tileset.tile_height, doc.width, local);
            let (ox, oy) = tile_origin(&layout, local + f * layout.tiles_per_frame);
            for y in -e..th + e {
                for x in -e..tw + e {
                    let sx = source.x + x.clamp(0, tw - 1);
                    let sy = source.y + y.clamp(0, th - 1);
                    let from = ((sy * doc.width + sx) * 4) as usize;
                    let to = (((oy + y) * layout.image_width + ox + x) * 4) as usize;
                    rgba[to..to + 4].copy_from_slice(&frame[from..from + 4]);
                }
            }
        }
    }
    Ok(TilesetImage { rgba, layout })
}

fn truthy(text: &Option<String>) -> Option<&str> {
    text.as_deref().filter(|text| !text.is_empty())
}

/// One tile entry of a Tiled tileset; only tiles with something to say are listed.
struct TiledTile<'a> {
    id: i64,
    kind: Option<&'a str>,
    probability: Option<f64>,
    name: Option<&'a str>,
    collision: Option<&'a [Rect]>,
    animation: Option<Vec<(i64, i64)>>,
}

/// The Wang set of a Tiled tileset: tiles labeled on any of the eight Wang positions.
struct TiledWangSet<'a> {
    mode: TerrainMode,
    tileset: &'a Tileset,
    tiles: Vec<(i64, &'a [i64])>,
}

/// Tile metadata by ID; the first entry wins like `tiles.find(tile => tile.id === id)`.
fn tile_infos(tileset: &Tileset) -> HashMap<i64, &TileInfo> {
    let mut infos = HashMap::with_capacity(tileset.tiles.len());
    for tile in &tileset.tiles {
        infos.entry(tile.id).or_insert(tile);
    }
    infos
}

fn tiled_parts<'a>(
    doc: &PixelDocument,
    tileset: &'a Tileset,
    layout: &TilesetLayout,
) -> (Vec<TiledTile<'a>>, Option<TiledWangSet<'a>>) {
    let ids: BTreeSet<i64> = tileset
        .tiles
        .iter()
        .map(|tile| tile.id)
        .chain(layout.animated.iter().copied())
        .collect();
    let infos = tile_infos(tileset);
    let animated: HashSet<i64> = layout.animated.iter().copied().collect();
    let tiles = ids
        .into_iter()
        .map(|id| {
            let info = infos.get(&id).copied();
            TiledTile {
                id,
                kind: info.and_then(|info| truthy(&info.kind)),
                probability: info.and_then(|info| info.probability),
                name: info.and_then(|info| truthy(&info.name)),
                collision: info.and_then(|info| info.collision.as_deref()),
                animation: animated.contains(&id).then(|| {
                    doc.frames
                        .iter()
                        .enumerate()
                        .map(|(k, frame)| {
                            (id + k as i64 * layout.tiles_per_frame, frame.duration_ms)
                        })
                        .collect()
                }),
            }
        })
        .filter(|tile| {
            tile.kind.is_some()
                || tile.probability.is_some()
                || tile.name.is_some()
                || tile.collision.is_some()
                || tile.animation.is_some()
        })
        .collect();
    let labeled: Vec<(i64, &[i64])> = tileset
        .tiles
        .iter()
        .filter_map(|tile| {
            let terrain = tile.terrain.as_deref()?;
            let positions = &terrain[..CENTER.min(terrain.len())];
            positions
                .iter()
                .any(|slot| *slot != 0)
                .then_some((tile.id, positions))
        })
        .collect();
    let wangs = (!tileset.terrains.is_empty() && !labeled.is_empty()).then_some(TiledWangSet {
        mode: tileset.terrain_mode,
        tileset,
        tiles: labeled,
    });
    (tiles, wangs)
}

fn rect_json(area: &Rect) -> [(&'static str, Value); 4] {
    [
        ("x", area.x.into()),
        ("y", area.y.into()),
        ("width", area.width.into()),
        ("height", area.height.into()),
    ]
}

/// Tiled tileset (.tsj): collision as object groups, names as string properties, frames as tile animations, terrains as
/// one Wang set.
pub fn tiled_tileset(
    doc: &PixelDocument,
    name: &str,
    image: &str,
    layout: &TilesetLayout,
) -> AppResult<Value> {
    let tileset = require_tileset(doc)?;
    let (tiles, wangs) = tiled_parts(doc, tileset, layout);
    let mut out = Map::new();
    for (key, value) in [
        ("type", json!("tileset")),
        ("version", json!(TILED_VERSION)),
        ("tiledversion", json!("1.11.2")),
        ("name", json!(name)),
        ("image", json!(image)),
        ("imagewidth", json!(layout.image_width)),
        ("imageheight", json!(layout.image_height)),
        ("tilewidth", json!(layout.tile_width)),
        ("tileheight", json!(layout.tile_height)),
        ("tilecount", json!(layout.tile_count)),
        ("columns", json!(layout.columns)),
        ("margin", json!(layout.margin)),
        ("spacing", json!(layout.spacing)),
    ] {
        out.insert(key.into(), value);
    }
    if !tiles.is_empty() {
        let entries = tiles
            .iter()
            .map(|tile| {
                let mut entry = Map::new();
                entry.insert("id".into(), tile.id.into());
                if let Some(kind) = tile.kind {
                    entry.insert("type".into(), kind.into());
                }
                if let Some(probability) = tile.probability {
                    entry.insert("probability".into(), js::number_value(probability));
                }
                if let Some(name) = tile.name {
                    entry.insert("properties".into(), json!([{ "name": "name", "type": "string", "value": name }]));
                }
                if let Some(collision) = tile.collision {
                    let objects: Vec<Value> = collision
                        .iter()
                        .enumerate()
                        .map(|(i, area)| {
                            let mut object = Map::new();
                            for (key, value) in [("id", json!(i + 1)), ("name", json!("")), ("type", json!("")), ("rotation", json!(0)), ("visible", json!(true))] {
                                object.insert(key.into(), value);
                            }
                            for (key, value) in rect_json(area) {
                                object.insert(key.into(), value);
                            }
                            Value::Object(object)
                        })
                        .collect();
                    entry.insert(
                        "objectgroup".into(),
                        json!({ "draworder": "index", "id": 2, "name": "", "objects": objects, "opacity": 1, "type": "objectgroup", "visible": true, "x": 0, "y": 0 }),
                    );
                }
                if let Some(animation) = &tile.animation {
                    entry.insert("animation".into(), animation.iter().map(|(tileid, duration)| json!({ "tileid": tileid, "duration": duration })).collect());
                }
                Value::Object(entry)
            })
            .collect();
        out.insert("tiles".into(), Value::Array(entries));
    }
    if let Some(set) = wangs {
        out.insert(
            "wangsets".into(),
            json!([{
                "name": "Terrain",
                "type": set.mode,
                "tile": -1,
                "colors": set.tileset.terrains.iter().map(|terrain| json!({ "name": terrain.name, "color": terrain.color, "probability": 1, "tile": -1 })).collect::<Vec<_>>(),
                "wangtiles": set.tiles.iter().map(|(id, wangid)| json!({ "tileid": id, "wangid": wangid })).collect::<Vec<_>>(),
            }]),
        );
    }
    Ok(Value::Object(out))
}

/// `String(value).replace(/&/g, '&amp;')...`: text safe inside an XML attribute.
fn xml(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// The same tileset as Tiled XML (.tsx), the format most engine importers read.
pub fn tiled_tileset_xml(
    doc: &PixelDocument,
    name: &str,
    image: &str,
    layout: &TilesetLayout,
) -> AppResult<String> {
    let tileset = require_tileset(doc)?;
    let (tiles, wangs) = tiled_parts(doc, tileset, layout);
    let mut lines = vec![
        r#"<?xml version="1.0" encoding="UTF-8"?>"#.to_string(),
        format!(
            r#"<tileset version="{TILED_VERSION}" tiledversion="1.11.2" name="{}" tilewidth="{}" tileheight="{}" spacing="{}" margin="{}" tilecount="{}" columns="{}">"#,
            xml(name),
            layout.tile_width,
            layout.tile_height,
            layout.spacing,
            layout.margin,
            layout.tile_count,
            layout.columns
        ),
        format!(
            r#" <image source="{}" width="{}" height="{}"/>"#,
            xml(image),
            layout.image_width,
            layout.image_height
        ),
    ];
    for tile in &tiles {
        let kind = tile
            .kind
            .map(|kind| format!(r#" type="{}""#, xml(kind)))
            .unwrap_or_default();
        let probability = tile
            .probability
            .map(|probability| format!(r#" probability="{}""#, js::number_string(probability)))
            .unwrap_or_default();
        lines.push(format!(r#" <tile id="{}"{kind}{probability}>"#, tile.id));
        if let Some(name) = tile.name {
            lines.push("  <properties>".into());
            lines.push(format!(
                r#"   <property name="name" value="{}"/>"#,
                xml(name)
            ));
            lines.push("  </properties>".into());
        }
        if let Some(collision) = tile.collision {
            lines.push(r#"  <objectgroup draworder="index" id="2">"#.into());
            for (i, area) in collision.iter().enumerate() {
                lines.push(format!(
                    r#"   <object id="{}" x="{}" y="{}" width="{}" height="{}"/>"#,
                    i + 1,
                    area.x,
                    area.y,
                    area.width,
                    area.height
                ));
            }
            lines.push("  </objectgroup>".into());
        }
        if let Some(animation) = &tile.animation {
            lines.push("  <animation>".into());
            for (tileid, duration) in animation {
                lines.push(format!(
                    r#"   <frame tileid="{tileid}" duration="{duration}"/>"#
                ));
            }
            lines.push("  </animation>".into());
        }
        lines.push(" </tile>".into());
    }
    if let Some(set) = wangs {
        lines.push(" <wangsets>".into());
        lines.push(format!(
            r#"  <wangset name="Terrain" type="{}" tile="-1">"#,
            set.mode.as_str()
        ));
        for terrain in &set.tileset.terrains {
            lines.push(format!(
                r#"   <wangcolor name="{}" color="{}" tile="-1" probability="1"/>"#,
                xml(&terrain.name),
                terrain.color.to_lowercase()
            ));
        }
        for (id, wangid) in &set.tiles {
            let ids: Vec<String> = wangid.iter().map(i64::to_string).collect();
            lines.push(format!(
                r#"   <wangtile tileid="{id}" wangid="{}"/>"#,
                ids.join(",")
            ));
        }
        lines.push("  </wangset>".into());
        lines.push(" </wangsets>".into());
    }
    lines.push("</tileset>".into());
    Ok(lines.join("\n") + "\n")
}

// Godot's CellNeighbor names for Tiled's Wang positions, in WANG_POSITIONS order.
const GODOT_NEIGHBORS: [&str; 8] = [
    "top_side",
    "top_right_corner",
    "right_side",
    "bottom_right_corner",
    "bottom_side",
    "bottom_left_corner",
    "left_side",
    "top_left_corner",
];

fn godot_mode(mode: TerrainMode) -> i64 {
    match mode {
        TerrainMode::Mixed => 0,
        TerrainMode::Corner => 1,
        TerrainMode::Edge => 2,
    }
}

fn godot_string(value: &str) -> String {
    format!("\"{}\"", value.replace('\\', "\\\\").replace('"', "\\\""))
}

fn godot_color(hex: &str) -> String {
    let channels = [1, 3, 5].map(|at| match js::channel(hex, at) {
        // +(value / 255).toFixed(4): four decimals, then printed as the shortest number.
        Some(value) => js::number_string(
            format!("{:.4}", value as f64 / 255.0)
                .parse::<f64>()
                .unwrap_or(f64::NAN),
        ),
        None => "NaN".to_string(),
    });
    format!("Color({}, 1)", channels.join(", "))
}

/// Godot 4 TileSet resource (.tres) with one atlas source. The texture path is relative, which Godot resolves next to the
/// .tres file. Terrain mode mixed/corner/edge maps to match corners and sides / corners / sides; animated tiles use
/// their frames' rows below (animation_separation in grid tiles); collision rectangles become polygons around the tile
/// center.
pub fn godot_tileset(
    doc: &PixelDocument,
    image: &str,
    layout: &TilesetLayout,
) -> AppResult<String> {
    let tileset = require_tileset(doc)?;
    let (tw, th) = (layout.tile_width, layout.tile_height);
    assert_document(doc)?;
    let rasters = doc
        .frames
        .iter()
        .take(layout.frames.max(0) as usize)
        .map(|frame| composite_indices(doc, frame))
        .collect::<Vec<_>>();
    let width = doc.width as usize;
    let used = |id: i64| {
        let area = tile_rect(tileset.tile_width, tileset.tile_height, doc.width, id);
        rasters.iter().any(|raster| {
            (area.y..area.y + area.height).any(|y| {
                let start = y as usize * width + area.x as usize;
                raster[start..start + area.width as usize]
                    .iter()
                    .any(|index| *index != 0)
            })
        })
    };
    let named = tileset
        .tiles
        .iter()
        .any(|tile| truthy(&tile.name).is_some());
    let typed = tileset
        .tiles
        .iter()
        .any(|tile| truthy(&tile.kind).is_some());
    let colliding = tileset.tiles.iter().any(|tile| {
        tile.collision
            .as_ref()
            .is_some_and(|areas| !areas.is_empty())
    });
    let mut atlas = vec![
        r#"[sub_resource type="TileSetAtlasSource" id="TileSetAtlasSource_1"]"#.to_string(),
        r#"texture = ExtResource("1_texture")"#.to_string(),
        format!("margins = Vector2i({}, {})", layout.margin, layout.margin),
        format!(
            "separation = Vector2i({}, {})",
            layout.spacing, layout.spacing
        ),
        format!("texture_region_size = Vector2i({tw}, {th})"),
    ];
    let infos = tile_infos(tileset);
    let animated: HashSet<i64> = layout.animated.iter().copied().collect();
    for id in 0..layout.tiles_per_frame {
        let info: Option<&TileInfo> = infos.get(&id).copied();
        if info.is_none() && !used(id) {
            continue;
        }
        let key = format!("{}:{}", id % layout.columns, id / layout.columns);
        if animated.contains(&id) {
            atlas.push(format!("{key}/animation_columns = 1"));
            atlas.push(format!(
                "{key}/animation_separation = Vector2i(0, {})",
                layout.rows - 1
            ));
            for (k, frame) in doc.frames.iter().enumerate() {
                atlas.push(format!(
                    "{key}/animation_frame_{k}/duration = {}",
                    js::number_string(frame.duration_ms as f64 / 1000.0)
                ));
            }
        }
        atlas.push(format!("{key}/0 = 0"));
        if let Some(probability) = info.and_then(|info| info.probability) {
            atlas.push(format!(
                "{key}/0/probability = {}",
                js::number_string(probability)
            ));
        }
        let terrain = effective_terrain(
            info.and_then(|info| info.terrain.as_deref()),
            tileset.terrain_mode,
        );
        if let Some(terrain) = terrain.as_deref().filter(|_| !tileset.terrains.is_empty()) {
            atlas.push(format!("{key}/0/terrain_set = 0"));
            atlas.push(format!("{key}/0/terrain = {}", terrain[CENTER] - 1));
            for slot in 0..WANG_POSITIONS.len() {
                if terrain[slot] != 0 {
                    atlas.push(format!(
                        "{key}/0/terrains_peering_bit/{} = {}",
                        GODOT_NEIGHBORS[slot],
                        terrain[slot] - 1
                    ));
                }
            }
        }
        if let Some(collision) = info.and_then(|info| info.collision.as_deref()) {
            for (i, area) in collision.iter().enumerate() {
                let left = area.x as f64 - tw as f64 / 2.0;
                let top = area.y as f64 - th as f64 / 2.0;
                let right = left + area.width as f64;
                let bottom = top + area.height as f64;
                let points: Vec<String> = [left, top, right, top, right, bottom, left, bottom]
                    .into_iter()
                    .map(js::number_string)
                    .collect();
                atlas.push(format!(
                    "{key}/0/physics_layer_0/polygon_{i}/points = PackedVector2Array({})",
                    points.join(", ")
                ));
            }
        }
        if let Some(name) = info.and_then(|info| truthy(&info.name)).filter(|_| named) {
            atlas.push(format!("{key}/0/custom_data_0 = {}", godot_string(name)));
        }
        if let Some(kind) = info.and_then(|info| truthy(&info.kind)).filter(|_| typed) {
            atlas.push(format!(
                "{key}/0/custom_data_{} = {}",
                if named { 1 } else { 0 },
                godot_string(kind)
            ));
        }
    }
    let mut resource = vec![
        "[resource]".to_string(),
        format!("tile_size = Vector2i({tw}, {th})"),
    ];
    if colliding {
        resource.push("physics_layer_0/collision_layer = 1".into());
    }
    if !tileset.terrains.is_empty() {
        resource.push(format!(
            "terrain_set_0/mode = {}",
            godot_mode(tileset.terrain_mode)
        ));
        for (i, terrain) in tileset.terrains.iter().enumerate() {
            resource.push(format!(
                "terrain_set_0/terrain_{i}/name = {}",
                godot_string(&terrain.name)
            ));
            resource.push(format!(
                "terrain_set_0/terrain_{i}/color = {}",
                godot_color(&terrain.color)
            ));
        }
    }
    let layers = [named.then_some("name"), typed.then_some("type")];
    for (i, layer) in layers.into_iter().flatten().enumerate() {
        resource.push(format!(
            "custom_data_layer_{i}/name = {}",
            godot_string(layer)
        ));
        resource.push(format!("custom_data_layer_{i}/type = 4"));
    }
    resource.push(r#"sources/0 = SubResource("TileSetAtlasSource_1")"#.into());
    let mut lines = vec![
        r#"[gd_resource type="TileSet" load_steps=3 format=3]"#.to_string(),
        String::new(),
        format!(
            r#"[ext_resource type="Texture2D" path={} id="1_texture"]"#,
            godot_string(image)
        ),
        String::new(),
    ];
    lines.extend(atlas);
    lines.push(String::new());
    lines.extend(resource);
    Ok(lines.join("\n") + "\n")
}

/// Manual Unity import settings: one sprite per tile at one unit per tile (unless pixels_per_unit says otherwise), plus
/// animated tiles and tile metadata.
pub fn unity_tileset_manifest(
    asset_id: &str,
    revision_id: &str,
    name: &str,
    doc: &PixelDocument,
    image: &str,
    layout: &TilesetLayout,
    pixels_per_unit: Option<i64>,
) -> AppResult<Value> {
    let tileset = require_tileset(doc)?;
    let sprite = |id: i64| format!("{name}_{id}");
    let rect = |id: i64| {
        let (x, y) = tile_origin(layout, id);
        json!({ "x": x, "y": layout.image_height - y - layout.tile_height, "width": layout.tile_width, "height": layout.tile_height })
    };
    let tiles: Vec<Value> = tileset
        .tiles
        .iter()
        .filter_map(|tile| {
            let mut entry = Map::new();
            entry.insert("sprite".into(), sprite(tile.id).into());
            if let Some(tile_name) = truthy(&tile.name) {
                entry.insert("name".into(), tile_name.into());
            }
            if let Some(kind) = truthy(&tile.kind) {
                entry.insert("type".into(), kind.into());
            }
            if let Some(collision) = &tile.collision {
                let areas: Vec<Value> = collision
                    .iter()
                    .map(|area| json!({ "x": area.x, "y": layout.tile_height - area.y - area.height, "width": area.width, "height": area.height }))
                    .collect();
                entry.insert("collision".into(), areas.into());
            }
            (entry.len() > 1).then_some(Value::Object(entry))
        })
        .collect();
    Ok(json!({
        "schemaVersion": 1,
        "assetId": asset_id,
        "revisionId": revision_id,
        "name": name,
        "texture": image,
        "textureWidth": layout.image_width,
        "textureHeight": layout.image_height,
        "tileWidth": layout.tile_width,
        "tileHeight": layout.tile_height,
        "pixelsPerUnit": pixels_per_unit.unwrap_or(layout.tile_width),
        "textureImporter": {
            "textureType": "Sprite", "spriteMode": "Multiple", "filterMode": "Point", "textureCompression": "Uncompressed",
            "mipmapEnabled": false, "alphaIsTransparency": true, "wrapMode": "Clamp", "spriteMeshType": "FullRect",
        },
        "rectCoordinateSystem": "pixels, bottom-left origin",
        "sprites": (0..layout.tile_count).map(|id| json!({ "name": sprite(id), "rect": rect(id), "pivot": { "x": 0.5, "y": 0.5 } })).collect::<Vec<_>>(),
        "animatedTiles": layout.animated.iter().map(|&id| json!({
            "tile": sprite(id),
            "frames": doc.frames.iter().enumerate().map(|(k, frame)| json!({ "sprite": sprite(id + k as i64 * layout.tiles_per_frame), "durationMs": frame.duration_ms })).collect::<Vec<_>>(),
        })).collect::<Vec<_>>(),
        "tiles": tiles,
    }))
}
