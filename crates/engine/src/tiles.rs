//! Tile grids, terrain labels and autotile templates.
//!
//! Terrain labels follow Tiled's Wang ID order (top, top-right, right, bottom-right, bottom, bottom-left, left,
//! top-left); slot 8 holds the center terrain that Godot needs and Tiled does not store. 0 means unset, n means
//! terrains[n - 1].
//!
//! Grid functions take the tile size as numbers (tile_width, tile_height) rather than a Tileset, so callers can address
//! a grid that is not stored yet.
use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::engine::{parse_hex_slice, to_clamped_u8};
use crate::types::{AutotileTemplate, Rect, TerrainMode, TileInfo, Tileset};

pub const WANG_POSITIONS: [&str; 8] = [
    "top",
    "top-right",
    "right",
    "bottom-right",
    "bottom",
    "bottom-left",
    "left",
    "top-left",
];
pub const TERRAIN_SLOTS: usize = 9;
pub const CENTER: usize = 8;
pub const MAX_TERRAINS: usize = 8;
pub const MAX_TILE_TEXT: usize = 80;
pub const TERRAIN_COLORS: [&str; 8] = [
    "#6DAA2C", "#D27D2C", "#597DCE", "#D04648", "#DAD45E", "#8595A1", "#D2AA99", "#6DC2CA",
];
const SIDES: [usize; 4] = [0, 2, 4, 6];
const CORNERS: [usize; 4] = [1, 3, 5, 7];
const ALL: [usize; 8] = [0, 1, 2, 3, 4, 5, 6, 7];

/// Wang positions a terrain mode reads: corners, sides, or both (Tiled corner/edge/mixed, Godot match
/// corners/sides/both).
pub fn active_slots(mode: TerrainMode) -> &'static [usize] {
    match mode {
        TerrainMode::Corner => &CORNERS,
        TerrainMode::Edge => &SIDES,
        TerrainMode::Mixed => &ALL,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TileGrid {
    pub columns: i64,
    pub rows: i64,
    pub count: i64,
}

/// Math.floor(value / divisor); 0 for a zero divisor, which a valid tile grid never has.
fn floor_div(value: i64, divisor: i64) -> i64 {
    if divisor == 0 {
        return 0;
    }
    let quotient = value / divisor;
    if value % divisor != 0 && (value < 0) != (divisor < 0) {
        quotient - 1
    } else {
        quotient
    }
}

/// The grid of whole tiles on a width×height canvas.
pub fn tile_grid(tile_width: i64, tile_height: i64, width: i64, height: i64) -> TileGrid {
    let columns = floor_div(width, tile_width);
    let rows = floor_div(height, tile_height);
    TileGrid {
        columns,
        rows,
        count: columns.saturating_mul(rows),
    }
}

/// The pixel rectangle of tile id on a canvas that is width pixels wide; ids count row by row.
pub fn tile_rect(tile_width: i64, tile_height: i64, width: i64, id: i64) -> Rect {
    let columns = floor_div(width, tile_width);
    let column = if columns == 0 { 0 } else { id % columns };
    Rect {
        x: column * tile_width,
        y: floor_div(id, columns) * tile_height,
        width: tile_width,
        height: tile_height,
    }
}

/// The id of the tile that contains pixel (x, y).
pub fn tile_at(tile_width: i64, tile_height: i64, width: i64, x: i64, y: i64) -> i64 {
    floor_div(y, tile_height) * floor_div(width, tile_width) + floor_div(x, tile_width)
}

const fn bit(slot: usize) -> u8 {
    1 << slot
}
const SIDE_MASK: u8 = bit(0) | bit(2) | bit(4) | bit(6);

/// Neighbor masks of the 47-tile blob set: a corner only counts when both sides next to it connect.
pub fn blob_masks() -> Vec<u8> {
    (0..=255u8)
        .filter(|&mask| {
            CORNERS.iter().all(|&slot| {
                mask & bit(slot) == 0
                    || (mask & bit(slot - 1) != 0 && mask & bit((slot + 1) % 8) != 0)
            })
        })
        .collect()
}
pub fn edge_masks() -> Vec<u8> {
    (0..=255u8).filter(|&mask| mask & !SIDE_MASK == 0).collect()
}
pub fn corner_masks() -> Vec<u8> {
    (0..=255u8)
        .filter(|&mask| mask != 0 && mask & SIDE_MASK == 0)
        .collect()
}
fn expected_masks(mode: TerrainMode) -> Vec<u8> {
    match mode {
        TerrainMode::Corner => corner_masks(),
        TerrainMode::Edge => edge_masks(),
        TerrainMode::Mixed => blob_masks(),
    }
}

/// Terrain slots of a tile whose connected neighbors are the mask bits.
pub fn wang_of(mask: u8, terrain: i64) -> Vec<i64> {
    let mut slots: Vec<i64> = ALL
        .iter()
        .map(|&slot| if mask & bit(slot) != 0 { terrain } else { 0 })
        .collect();
    slots.push(terrain);
    slots
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum KeyTile {
    Single,
    Horizontal,
    Vertical,
    Cross,
    Fill,
}

impl KeyTile {
    pub const ALL: [KeyTile; 5] = [
        KeyTile::Single,
        KeyTile::Horizontal,
        KeyTile::Vertical,
        KeyTile::Cross,
        KeyTile::Fill,
    ];
    pub fn as_str(self) -> &'static str {
        match self {
            KeyTile::Single => "single",
            KeyTile::Horizontal => "horizontal",
            KeyTile::Vertical => "vertical",
            KeyTile::Cross => "cross",
            KeyTile::Fill => "fill",
        }
    }
}

/// The terrain mode an autotile template labels its tiles with.
pub fn template_mode(template: AutotileTemplate) -> TerrainMode {
    match template {
        AutotileTemplate::Blob => TerrainMode::Mixed,
        AutotileTemplate::Edge => TerrainMode::Edge,
        AutotileTemplate::Corner => TerrainMode::Corner,
    }
}
pub const TEMPLATE_COLUMNS: i64 = 8;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct KeyTileMask {
    pub kind: KeyTile,
    pub mask: u8,
}

/// The five hand-drawn key tiles; each is itself a blob tile, and every quarter of every other tile is copied from one
/// of them.
pub const KEY_TILES: [KeyTileMask; 5] = [
    KeyTileMask {
        kind: KeyTile::Single,
        mask: 0,
    },
    KeyTileMask {
        kind: KeyTile::Horizontal,
        mask: bit(2) | bit(6),
    },
    KeyTileMask {
        kind: KeyTile::Vertical,
        mask: bit(0) | bit(4),
    },
    KeyTileMask {
        kind: KeyTile::Cross,
        mask: SIDE_MASK,
    },
    KeyTileMask {
        kind: KeyTile::Fill,
        mask: 255,
    },
];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TemplateCell {
    pub column: i64,
    pub row: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key: Option<KeyTile>,
    pub mask: Option<u8>,
}

/// Cell order of a template, 8 columns wide: the key tiles first, then every generated tile by ascending mask.
pub fn autotile_layout(template: AutotileTemplate) -> Vec<TemplateCell> {
    let keys: &[KeyTileMask] = if template == AutotileTemplate::Edge {
        &KEY_TILES[..4]
    } else {
        &KEY_TILES
    };
    let key_masks: Vec<u8> = keys.iter().map(|key| key.mask).collect();
    let generated: Vec<u8> = match template {
        AutotileTemplate::Blob => blob_masks()
            .into_iter()
            .filter(|mask| !key_masks.contains(mask))
            .collect(),
        AutotileTemplate::Edge => edge_masks()
            .into_iter()
            .filter(|mask| !key_masks.contains(mask))
            .collect(),
        AutotileTemplate::Corner => corner_masks(),
    };
    // The corner set's key tiles are only sources; they do not belong to the corner terrain.
    let cells = keys
        .iter()
        .map(|key| {
            (
                Some(key.kind),
                if template == AutotileTemplate::Corner {
                    None
                } else {
                    Some(key.mask)
                },
            )
        })
        .chain(generated.into_iter().map(|mask| (None, Some(mask))));
    cells
        .enumerate()
        .map(|(index, (key, mask))| {
            let index = index as i64;
            TemplateCell {
                column: index % TEMPLATE_COLUMNS,
                row: index / TEMPLATE_COLUMNS,
                key,
                mask,
            }
        })
        .collect()
}
pub fn template_rows(template: AutotileTemplate) -> i64 {
    autotile_layout(template)
        .len()
        .div_ceil(TEMPLATE_COLUMNS as usize) as i64
}

/// The pixels of the five key tiles, row by row.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct KeyTiles<T> {
    pub single: T,
    pub horizontal: T,
    pub vertical: T,
    pub cross: T,
    pub fill: T,
}

impl<T> KeyTiles<T> {
    pub fn get(&self, key: KeyTile) -> &T {
        match key {
            KeyTile::Single => &self.single,
            KeyTile::Horizontal => &self.horizontal,
            KeyTile::Vertical => &self.vertical,
            KeyTile::Cross => &self.cross,
            KeyTile::Fill => &self.fill,
        }
    }
}

/// Which key tile supplies a quarter: v and h are the connected neighbors beside it, d the one diagonal to it.
fn source_for(v: bool, h: bool, d: bool) -> KeyTile {
    match (v, h) {
        (true, true) if d => KeyTile::Fill,
        (true, true) => KeyTile::Cross,
        (true, false) => KeyTile::Vertical,
        (false, true) => KeyTile::Horizontal,
        (false, false) => KeyTile::Single,
    }
}
// For each quarter (top-left, top-right, bottom-left, bottom-right): its vertical, horizontal and diagonal neighbor slots.
const QUARTER_NEIGHBORS: [[usize; 3]; 4] = [[0, 6, 7], [0, 2, 1], [4, 6, 5], [4, 2, 3]];
// Corner tiles: the corner a quarter contains, and the corners toward which its terrain borders run (own, v, h, d).
const CORNER_QUARTERS: [[usize; 4]; 4] = [[7, 5, 1, 3], [1, 3, 7, 5], [5, 7, 3, 1], [3, 1, 5, 7]];

/// Composes one tile of a template from the key tiles (RPG Maker style quarter tiles). Blob and edge tiles copy each
/// quarter from the same quarter of a key tile; corner tiles sample the key tiles shifted by half a tile, because their
/// terrain borders run through the tile middle instead of along its edges. Tile sizes are even (the engine checks); a
/// pixel a key tile lacks reads as 0.
pub fn compose_tile<T: AsRef<[u8]>>(
    keys: &KeyTiles<T>,
    template: AutotileTemplate,
    mask: u8,
    width: i64,
    height: i64,
) -> Vec<u8> {
    let mut pixels = vec![0u8; (width.max(0) * height.max(0)) as usize];
    let connected = |slot: usize| mask & bit(slot) != 0;
    let read = |key: KeyTile, position: i64| {
        usize::try_from(position)
            .ok()
            .and_then(|position| AsRef::<[u8]>::as_ref(keys.get(key)).get(position).copied())
            .unwrap_or(0)
    };
    for y in 0..height {
        for x in 0..width {
            let quarter =
                (if y * 2 < height { 0 } else { 2 }) + (if x * 2 < width { 0 } else { 1 });
            if template == AutotileTemplate::Corner {
                let [own, v, h, d] = CORNER_QUARTERS[quarter];
                if !connected(own) {
                    continue;
                }
                let source = source_for(connected(v), connected(h), connected(d));
                pixels[(y * width + x) as usize] = read(
                    source,
                    (y + height / 2) % height * width + (x + width / 2) % width,
                );
            } else {
                let [v, h, d] = QUARTER_NEIGHBORS[quarter];
                pixels[(y * width + x) as usize] = read(
                    source_for(connected(v), connected(h), connected(d)),
                    y * width + x,
                );
            }
        }
    }
    pixels
}

/// Terrain slots with the center derived from the labeled positions when it is unset.
pub fn effective_terrain(terrain: Option<&[i64]>, mode: TerrainMode) -> Option<Vec<i64>> {
    let terrain = terrain.filter(|terrain| terrain.len() == TERRAIN_SLOTS)?;
    // The most frequent label wins, the lower terrain on a tie.
    let mut counts: Vec<(i64, usize)> = Vec::new();
    for &slot in active_slots(mode) {
        let value = terrain[slot];
        if value == 0 {
            continue;
        }
        match counts.iter_mut().find(|(label, _)| *label == value) {
            Some((_, count)) => *count += 1,
            None => counts.push((value, 1)),
        }
    }
    let center = if terrain[CENTER] != 0 {
        terrain[CENTER]
    } else {
        counts
            .iter()
            .min_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)))
            .map_or(0, |(label, _)| *label)
    };
    if center == 0 {
        return None;
    }
    let mut result = terrain[..CENTER].to_vec();
    result.push(center);
    Some(result)
}

/// Whether effective terrain slots match the wanted ones on every position the mode reads and in the center.
fn matches(terrain: &[i64], wanted: &[i64], mode: TerrainMode) -> bool {
    active_slots(mode)
        .iter()
        .all(|&slot| terrain[slot] == wanted[slot])
        && terrain[CENTER] == wanted[CENTER]
}

/// Expected neighbor combinations of one terrain against empty cells that no tile is labeled for. A tile counts when it is
/// labeled with exactly these terrains on the positions the mode reads.
pub fn missing_combinations(tileset: &Tileset, terrain: i64) -> Vec<u8> {
    let labeled: Vec<Vec<i64>> = tileset
        .tiles
        .iter()
        .filter_map(|tile| effective_terrain(tile.terrain.as_deref(), tileset.terrain_mode))
        .collect();
    expected_masks(tileset.terrain_mode)
        .into_iter()
        .filter(|&mask| {
            let wanted = wang_of(mask, terrain);
            !labeled
                .iter()
                .any(|labels| matches(labels, &wanted, tileset.terrain_mode))
        })
        .collect()
}

/// A built-in shape with islands, rings, bridges, single cells and diagonal contacts. "#" is terrain.
pub const PREVIEW_SHAPE: [&str; 9] = [
    "..............",
    ".###...####...",
    ".###...#..#.#.",
    ".###...####...",
    ".....#......#.",
    ".##...#.#####.",
    ".##..#..#...#.",
    ".....##.#####.",
    "..............",
];

/// tiles holds one entry per map cell, row by row: None for an empty cell, -1 for a combination without a labeled tile.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TerrainMap {
    pub columns: i64,
    pub rows: i64,
    pub tiles: Vec<Option<i64>>,
    pub missing: i64,
}

/// Chooses a tile for every map cell like a terrain brush: mixed and edge sets read the cell's neighbors, corner sets
/// read the shape as terrain at grid vertices. Equal candidates alternate deterministically, weighted by probability.
/// Callers without a shape of their own pass PREVIEW_SHAPE.
pub fn terrain_map<S: AsRef<str>>(tileset: &Tileset, terrain: i64, shape: &[S]) -> TerrainMap {
    // Shape rows are indexed like JavaScript strings, by UTF-16 unit.
    let shape: Vec<Vec<u16>> = shape
        .iter()
        .map(|row| row.as_ref().encode_utf16().collect())
        .collect();
    let filled = |x: i64, y: i64| {
        usize::try_from(y)
            .ok()
            .and_then(|y| shape.get(y))
            .zip(usize::try_from(x).ok())
            .and_then(|(row, x)| row.get(x))
            .is_some_and(|&unit| unit == u16::from(b'#'))
    };
    let corner = tileset.terrain_mode == TerrainMode::Corner;
    let columns = shape.first().map_or(0, |row| row.len() as i64) - i64::from(corner);
    let rows = shape.len() as i64 - i64::from(corner);
    let labeled: Vec<(&TileInfo, Vec<i64>)> = tileset
        .tiles
        .iter()
        .filter_map(|tile| {
            effective_terrain(tile.terrain.as_deref(), tileset.terrain_mode)
                .map(|terrain| (tile, terrain))
        })
        .collect();
    let mut by_mask: HashMap<u8, Vec<&TileInfo>> = HashMap::new();
    let mut tiles = Vec::new();
    let mut missing = 0;
    for y in 0..rows {
        for x in 0..columns {
            let mut mask = 0u8;
            if corner {
                for (vx, vy, slot) in [(x + 1, y, 1), (x + 1, y + 1, 3), (x, y + 1, 5), (x, y, 7)] {
                    if filled(vx, vy) {
                        mask |= bit(slot);
                    }
                }
                if mask == 0 {
                    tiles.push(None);
                    continue;
                }
            } else {
                if !filled(x, y) {
                    tiles.push(None);
                    continue;
                }
                const OFFSETS: [(i64, i64); 8] = [
                    (0, -1),
                    (1, -1),
                    (1, 0),
                    (1, 1),
                    (0, 1),
                    (-1, 1),
                    (-1, 0),
                    (-1, -1),
                ];
                for (slot, (dx, dy)) in OFFSETS.iter().enumerate() {
                    if filled(x + dx, y + dy) {
                        mask |= bit(slot);
                    }
                }
                mask = if tileset.terrain_mode == TerrainMode::Edge {
                    mask & SIDE_MASK
                } else {
                    reduce_blob(mask)
                };
            }
            let options = by_mask.entry(mask).or_insert_with(|| {
                let wanted = wang_of(mask, terrain);
                labeled
                    .iter()
                    .filter(|(_, labels)| matches(labels, &wanted, tileset.terrain_mode))
                    .map(|(tile, _)| *tile)
                    .collect()
            });
            if options.is_empty() {
                tiles.push(Some(-1));
                missing += 1;
                continue;
            }
            let weights: Vec<f64> = options
                .iter()
                .map(|tile| tile.probability.unwrap_or(1.0))
                .collect();
            let total: f64 = weights.iter().fold(0.0, |sum, value| sum + value);
            // JavaScript's ^ works on 32-bit integers and % keeps the sign of the dividend.
            let hash = ((x.wrapping_mul(73856093)) as i32) ^ ((y.wrapping_mul(19349663)) as i32);
            let mut pick = f64::from(hash % 1000) / 1000.0 * total;
            let mut chosen = options[0];
            for (option, weight) in options.iter().zip(&weights) {
                pick -= weight;
                if pick < 0.0 {
                    chosen = *option;
                    break;
                }
            }
            tiles.push(Some(chosen.id));
        }
    }
    TerrainMap {
        columns,
        rows,
        tiles,
        missing,
    }
}

/// Drops corner bits whose two neighboring sides are not both connected.
fn reduce_blob(mask: u8) -> u8 {
    CORNERS.iter().fold(mask, |result, &slot| {
        if result & bit(slot - 1) != 0 && result & bit((slot + 1) % 8) != 0 {
            result
        } else {
            result & !bit(slot)
        }
    })
}

/// Renders a terrain map from the tile pixels of a composite raster (width pixels wide); missing combinations show as
/// magenta. Returns the image width, height and RGBA bytes.
pub fn render_terrain_map<S: AsRef<str>>(
    map: &TerrainMap,
    tileset: &Tileset,
    indices: &[u8],
    palette: &[S],
    width: i64,
) -> (i64, i64, Vec<u8>) {
    let (tw, th) = (tileset.tile_width, tileset.tile_height);
    let (out_width, out_height) = (map.columns.saturating_mul(tw), map.rows.saturating_mul(th));
    // JavaScript failed with a RangeError for a negative or huge image; such maps never come from terrain_map.
    let bytes = out_width
        .checked_mul(out_height)
        .and_then(|cells| cells.checked_mul(4));
    let mut rgba = vec![
        0u8;
        bytes
            .and_then(|bytes| usize::try_from(bytes).ok())
            .filter(|&bytes| bytes <= 1 << 32)
            .unwrap_or(0)
    ];
    let colors: Vec<[u8; 4]> = palette
        .iter()
        .map(|hex| {
            let hex = hex.as_ref();
            [
                to_clamped_u8(parse_hex_slice(hex, 1, 3)),
                to_clamped_u8(parse_hex_slice(hex, 3, 5)),
                to_clamped_u8(parse_hex_slice(hex, 5, 7)),
                255,
            ]
        })
        .collect();
    let columns = map.columns.max(1);
    for (cell, tile) in map.tiles.iter().enumerate() {
        let Some(tile) = *tile else { continue };
        let cell = cell as i64;
        let (cx, cy) = (cell % columns * tw, cell / columns * th);
        let source = (tile >= 0).then(|| tile_rect(tw, th, width, tile));
        for y in 0..th {
            for x in 0..tw {
                let Ok(at) = usize::try_from(((cy + y) * out_width + cx + x) * 4) else {
                    continue;
                };
                let Some(target) = rgba.get_mut(at..at + 4) else {
                    continue;
                };
                let Some(source) = source else {
                    if (x + y) % 4 < 2 {
                        target.copy_from_slice(&[255, 0, 255, 255]);
                    }
                    continue;
                };
                let position = (source.y + y) * width + source.x + x;
                let index = usize::try_from(position)
                    .ok()
                    .and_then(|position| indices.get(position))
                    .copied()
                    .unwrap_or(0);
                if index != 0
                    && let Some(color) = colors.get(index as usize)
                {
                    target.copy_from_slice(color);
                }
            }
        }
    }
    (out_width, out_height, rgba)
}
