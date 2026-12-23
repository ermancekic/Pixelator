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

use crate::document::rgba_palette;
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

/// The grid of whole tiles on a width×height canvas.
pub fn tile_grid(tile_width: i64, tile_height: i64, width: i64, height: i64) -> TileGrid {
    let (columns, rows) = (width / tile_width, height / tile_height);
    TileGrid {
        columns,
        rows,
        count: columns.saturating_mul(rows),
    }
}

/// The pixel rectangle of tile id on a canvas that is width pixels wide; ids count row by row.
pub fn tile_rect(tile_width: i64, tile_height: i64, width: i64, id: i64) -> Rect {
    let columns = width / tile_width;
    Rect {
        x: id % columns * tile_width,
        y: id / columns * tile_height,
        width: tile_width,
        height: tile_height,
    }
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
struct KeyTileMask {
    kind: KeyTile,
    mask: u8,
}

/// The five hand-drawn key tiles; each is itself a blob tile, and every quarter of every other tile is copied from one
/// of them.
const KEY_TILES: [KeyTileMask; 5] = [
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
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KeyTiles {
    pub single: Vec<u8>,
    pub horizontal: Vec<u8>,
    pub vertical: Vec<u8>,
    pub cross: Vec<u8>,
    pub fill: Vec<u8>,
}

impl KeyTiles {
    fn get(&self, key: KeyTile) -> &[u8] {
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
/// terrain borders run through the tile middle instead of along its edges. Tile sizes are even; the engine checks that.
pub fn compose_tile(
    keys: &KeyTiles,
    template: AutotileTemplate,
    mask: u8,
    width: i64,
    height: i64,
) -> Vec<u8> {
    let connected = |slot: usize| mask & bit(slot) != 0;
    Rect::new(0, 0, width, height)
        .points()
        .map(|(x, y)| {
            let quarter = usize::from(y * 2 >= height) * 2 + usize::from(x * 2 >= width);
            let (key, x, y) = if template == AutotileTemplate::Corner {
                let [own, v, h, d] = CORNER_QUARTERS[quarter];
                if !connected(own) {
                    return 0;
                }
                (
                    source_for(connected(v), connected(h), connected(d)),
                    (x + width / 2) % width,
                    (y + height / 2) % height,
                )
            } else {
                let [v, h, d] = QUARTER_NEIGHBORS[quarter];
                (source_for(connected(v), connected(h), connected(d)), x, y)
            };
            keys.get(key)[(y * width + x) as usize]
        })
        .collect()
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
pub fn terrain_map(tileset: &Tileset, terrain: i64, shape: &[&str]) -> TerrainMap {
    let filled = |x: i64, y: i64| {
        let row = usize::try_from(y).ok().and_then(|y| shape.get(y));
        let column = usize::try_from(x).ok();
        row.zip(column)
            .is_some_and(|(row, x)| row.as_bytes().get(x) == Some(&b'#'))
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
            // 32-bit arithmetic, so the editor picks the same tiles.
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
pub fn render_terrain_map(
    map: &TerrainMap,
    tileset: &Tileset,
    indices: &[u8],
    palette: &[String],
    width: i64,
) -> (i64, i64, Vec<u8>) {
    let (tw, th) = (tileset.tile_width, tileset.tile_height);
    let (out_width, out_height) = (map.columns * tw, map.rows * th);
    let mut rgba = vec![0u8; (out_width * out_height * 4) as usize];
    let colors = rgba_palette(palette);
    for (cell, tile) in map.tiles.iter().enumerate() {
        let Some(tile) = *tile else { continue };
        let cell = cell as i64;
        let (cx, cy) = (cell % map.columns * tw, cell / map.columns * th);
        let source = (tile >= 0).then(|| tile_rect(tw, th, width, tile));
        for (x, y) in Rect::new(0, 0, tw, th).points() {
            let color = match source {
                Some(source) => {
                    let index = indices[((source.y + y) * width + source.x + x) as usize];
                    colors[usize::from(index)]
                }
                None if (x + y) % 4 < 2 => [255, 0, 255, 255],
                None => [0; 4],
            };
            let at = (((cy + y) * out_width + cx + x) * 4) as usize;
            rgba[at..at + 4].copy_from_slice(&color);
        }
    }
    (out_width, out_height, rgba)
}
