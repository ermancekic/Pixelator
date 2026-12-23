//! Changing the tile grid, its terrains and the metadata of its tiles, and completing autotile templates.
use std::collections::BTreeMap;

use super::{Edit, Target};
use crate::errors::{AppError, AppResult, require};
use crate::operations::{Autotile, TileInfoInput};
use crate::rules::{coordinate, fail};
use crate::tiles::{
    CENTER, KeyTile, KeyTiles, MAX_TERRAINS, TEMPLATE_COLUMNS, TERRAIN_COLORS, active_slots,
    autotile_layout, compose_tile, template_mode, template_rows, tile_grid, wang_of,
};
use crate::types::{Rect, TerrainMode, TerrainType, TileInfo, Tileset};
use crate::validate::{check, terrain_issue};

/// Clears terrain values the mode ignores or whose terrain no longer exists; drops labels that end up empty.
fn clean_tile(mut tile: TileInfo, mode: TerrainMode, terrains: usize) -> TileInfo {
    let Some(terrain) = tile.terrain.take() else {
        return tile;
    };
    let slots = active_slots(mode);
    let terrain: Vec<i64> = terrain
        .iter()
        .enumerate()
        .map(|(slot, &value)| {
            if value <= terrains as i64 && (slot == CENTER || slots.contains(&slot)) {
                value
            } else {
                0
            }
        })
        .collect();
    if terrain.iter().any(|&value| value != 0) {
        tile.terrain = Some(terrain);
    }
    tile
}

/// Takes the tiles out of a tileset, by ID.
fn take_tiles(tileset: &mut Tileset) -> BTreeMap<i64, TileInfo> {
    let tiles = tileset.tiles.drain(..);
    tiles.map(|tile| (tile.id, tile)).collect()
}

/// Puts one tile back, unless nothing but its ID is left.
fn put_tile(tiles: &mut BTreeMap<i64, TileInfo>, tile: TileInfo) {
    if tile.has_metadata() {
        tiles.insert(tile.id, tile);
    }
}

impl Edit<'_> {
    fn require_tileset(&mut self) -> AppResult<&mut Tileset> {
        self.doc.tileset.as_mut().ok_or_else(|| {
            AppError::new(
                "NO_TILESET",
                "This asset has no tile grid; set one with the tileset operation.",
            )
        })
    }

    pub(super) fn autotile(&mut self, target: &Target, autotile: &Autotile) -> AppResult<()> {
        let template = autotile.template;
        let tileset = self.require_tileset()?;
        let (tw, th) = (tileset.tile_width, tileset.tile_height);
        require(tw % 2 == 0 && th % 2 == 0, "TILE_SIZE", || {
            "Autotiles are built from quarter tiles and need an even tile width and height."
                .to_string()
        })?;
        let width = self.doc.width;
        let grid = tile_grid(tw, th, width, self.doc.height);
        let ox = coordinate(autotile.x.unwrap_or(0))?;
        let oy = coordinate(autotile.y.unwrap_or(0))?;
        let rows = template_rows(template);
        let place = Rect::new(ox, oy, TEMPLATE_COLUMNS, rows);
        require(
            place.within(Rect::new(0, 0, grid.columns, grid.rows)),
            "TEMPLATE_DOES_NOT_FIT",
            || {
                format!(
                    "The {} template needs {TEMPLATE_COLUMNS}×{rows} tiles starting at tile column {ox}, row {oy}; the grid has {}×{}.",
                    template.as_str(),
                    grid.columns,
                    grid.rows
                )
            },
        )?;
        let terrain = autotile.terrain.unwrap_or(1);
        require(
            (1..=MAX_TERRAINS as i64).contains(&terrain),
            "INVALID_TERRAIN",
            || format!("terrain must be in 1..{MAX_TERRAINS}."),
        )?;
        let layout = autotile_layout(template);
        let tile_area =
            |column: i64, row: i64| Rect::new((ox + column) * tw, (oy + row) * th, tw, th);
        let pixels = self.pixels(target);
        // The edge template has no fill key; its tiles never copy from one.
        let read = |key: KeyTile| -> Vec<u8> {
            let cells = layout.iter().filter(|cell| cell.key == Some(key));
            cells
                .flat_map(|cell| tile_area(cell.column, cell.row).points())
                .map(|(x, y)| pixels[(y * width + x) as usize])
                .collect()
        };
        let keys = KeyTiles {
            single: read(KeyTile::Single),
            horizontal: read(KeyTile::Horizontal),
            vertical: read(KeyTile::Vertical),
            cross: read(KeyTile::Cross),
            fill: read(KeyTile::Fill),
        };
        let mut pen = self.pen(target);
        for cell in &layout {
            let (None, Some(mask)) = (cell.key, cell.mask) else {
                continue;
            };
            let tile = compose_tile(&keys, template, mask, tw, th);
            let area = tile_area(cell.column, cell.row).points();
            for ((x, y), pixel) in area.zip(tile) {
                pen.write(x, y, pixel)?;
            }
        }
        let tileset = self.require_tileset()?;
        while (tileset.terrains.len() as i64) < terrain {
            let count = tileset.terrains.len();
            tileset.terrains.push(TerrainType {
                name: format!("Terrain {}", count + 1),
                color: TERRAIN_COLORS[count].to_string(),
            });
        }
        let mode = template_mode(template);
        let mut tiles = take_tiles(tileset);
        if tileset.terrain_mode != mode {
            tileset.terrain_mode = mode;
            let terrains = tileset.terrains.len();
            tiles = tiles
                .into_iter()
                .map(|(id, tile)| (id, clean_tile(tile, mode, terrains)))
                .collect();
        }
        for cell in &layout {
            let id = (oy + cell.row) * grid.columns + ox + cell.column;
            let mut tile = tiles.remove(&id).unwrap_or_else(|| TileInfo::bare(id));
            tile.terrain = cell.mask.map(|mask| wang_of(mask, terrain));
            put_tile(&mut tiles, tile);
        }
        tileset.tiles = tiles.into_values().collect();
        Ok(())
    }

    pub(super) fn tileset(
        &mut self,
        tile_width: Option<i64>,
        tile_height: Option<i64>,
        terrain_mode: Option<TerrainMode>,
        terrains: Option<&[TerrainType]>,
    ) -> AppResult<()> {
        self.require_layer_changes()?;
        let current = self.doc.tileset.as_ref();
        let tile_width = tile_width.or(current.map(|tileset| tileset.tile_width));
        let tile_height = tile_height.or(current.map(|tileset| tileset.tile_height));
        let (Some(tile_width), Some(tile_height)) = (
            tile_width.filter(|&size| size >= 1),
            tile_height.filter(|&size| size >= 1),
        ) else {
            return fail(
                "INVALID_TILESET",
                "A new tile grid needs tileWidth and tileHeight.",
            );
        };
        let (width, height) = (self.doc.width, self.doc.height);
        require(
            width % tile_width == 0 && height % tile_height == 0,
            "TILE_GRID",
            || {
                format!(
                    "Canvas {width}×{height} must be a multiple of the tile size {tile_width}×{tile_height}."
                )
            },
        )?;
        let terrain_mode = terrain_mode
            .or(current.map(|tileset| tileset.terrain_mode))
            .unwrap_or(TerrainMode::Mixed);
        let terrains: Vec<TerrainType> = terrains
            .map(<[TerrainType]>::to_vec)
            .or_else(|| current.map(|tileset| tileset.terrains.clone()))
            .unwrap_or_default();
        check(terrain_issue(&terrains))?;
        // Tile IDs depend on the grid, so a new tile size starts without per-tile metadata.
        let tiles = match current {
            Some(current)
                if current.tile_width == tile_width && current.tile_height == tile_height =>
            {
                current
                    .tiles
                    .iter()
                    .map(|tile| clean_tile(tile.clone(), terrain_mode, terrains.len()))
                    .collect()
            }
            _ => Vec::new(),
        };
        let terrains = terrains
            .into_iter()
            .map(|terrain| TerrainType {
                name: terrain.name,
                color: terrain.color.to_uppercase(),
            })
            .collect();
        self.doc.tileset = Some(Tileset {
            tile_width,
            tile_height,
            terrain_mode,
            terrains,
            tiles,
        });
        Ok(())
    }

    pub(super) fn remove_tileset(&mut self) -> AppResult<()> {
        self.require_layer_changes()?;
        self.require_tileset()?;
        self.doc.tileset = None;
        Ok(())
    }

    pub(super) fn tile_properties(&mut self, inputs: &[TileInfoInput]) -> AppResult<()> {
        self.require_layer_changes()?;
        let (width, height) = (self.doc.width, self.doc.height);
        let tileset = self.require_tileset()?;
        let count = tile_grid(tileset.tile_width, tileset.tile_height, width, height).count;
        require(!inputs.is_empty(), "INVALID_TILE", || {
            "tile_properties needs at least one tile.".to_string()
        })?;
        let mut tiles = take_tiles(tileset);
        for input in inputs {
            require((0..count).contains(&input.id), "INVALID_TILE", || {
                format!("Tile IDs must be in 0..{}.", count - 1)
            })?;
            let mut tile = tiles
                .remove(&input.id)
                .unwrap_or_else(|| TileInfo::bare(input.id));
            input.name.apply(&mut tile.name);
            input.kind.apply(&mut tile.kind);
            input.probability.apply(&mut tile.probability);
            input.collision.apply(&mut tile.collision);
            input.terrain.apply(&mut tile.terrain);
            put_tile(&mut tiles, tile);
        }
        tileset.tiles = tiles.into_values().collect();
        Ok(())
    }
}
