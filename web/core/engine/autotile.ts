import { MAX_TERRAINS } from '../limits.js';
import {
  activeSlots,
  autotileLayout,
  CENTER,
  composeTile,
  TEMPLATE_COLUMNS,
  TEMPLATE_MODE,
  templateRows,
  TERRAIN_COLORS,
  tileGrid,
  wangOf,
} from '../tiles.js';
import type { KeyTile } from '../tiles.js';
import type { DrawingOperation, TerrainMode, TileInfo } from '../types.js';
import { integer, requireValue } from './checks.js';
import type { Edit } from './edit.js';

/** Clears terrain values the mode ignores; drops labels that end up empty. */
function cleanTile(tile: TileInfo, mode: TerrainMode): TileInfo {
  if (!tile.terrain) return tile;
  const slots = activeSlots(mode);
  const { terrain: labels, ...rest } = tile;
  const terrain = labels.map((value, slot) => (slot === CENTER || slots.includes(slot) ? value : 0));
  return terrain.some(Boolean) ? { ...rest, terrain } : rest;
}

/** Draws every tile of a template from its key tiles and labels the tiles as one terrain. */
export function autotile(edit: Edit, operation: Extract<DrawingOperation, { op: 'autotile' }>): void {
  edit.requireLayerChanges();
  const target = edit.target(operation);
  const { tileset } = edit.doc;
  requireValue(tileset, 'NO_TILESET', 'This asset has no tile grid; set one with the tileset operation.');
  const { template, terrain = 1 } = operation;
  requireValue(
    template === 'blob' || template === 'edge' || template === 'corner',
    'INVALID_OPERATION',
    'Autotile template must be blob, edge or corner.',
  );
  const { tileWidth: tw, tileHeight: th } = tileset;
  requireValue(
    !(tw % 2) && !(th % 2),
    'TILE_SIZE',
    'Autotiles are built from quarter tiles and need an even tile width and height.',
  );
  const { width, height } = edit.canvas;
  const grid = tileGrid(tileset, width, height);
  const ox = edit.coordinate(operation.x ?? 0);
  const oy = edit.coordinate(operation.y ?? 0);
  const rows = templateRows(template);
  requireValue(
    ox >= 0 && oy >= 0 && ox + TEMPLATE_COLUMNS <= grid.columns && oy + rows <= grid.rows,
    'TEMPLATE_DOES_NOT_FIT',
    `The ${template} template needs ${TEMPLATE_COLUMNS}×${rows} tiles starting at tile column ${ox}, row ${oy}; the grid has ${grid.columns}×${grid.rows}.`,
  );
  requireValue(
    integer(terrain) && terrain >= 1 && terrain <= MAX_TERRAINS,
    'INVALID_TERRAIN',
    `terrain must be in 1..${MAX_TERRAINS}.`,
  );
  const layout = autotileLayout(template);
  const read = (column: number, row: number) => {
    const pixels: number[] = [];
    for (let y = 0; y < th; y++)
      for (let x = 0; x < tw; x++) pixels.push(target.pixels[((oy + row) * th + y) * width + (ox + column) * tw + x]);
    return pixels;
  };
  const keys = Object.fromEntries(
    layout.filter(cell => cell.key).map(cell => [cell.key, read(cell.column, cell.row)]),
  ) as Record<KeyTile, number[]>;
  keys.fill ??= keys.cross;
  for (const cell of layout) {
    if (cell.key) continue;
    composeTile(keys, template, cell.mask!, tw, th).forEach((value, i) =>
      edit.write(target, (ox + cell.column) * tw + (i % tw), (oy + cell.row) * th + Math.floor(i / tw), value),
    );
  }
  const terrains = [...tileset.terrains];
  while (terrains.length < terrain)
    terrains.push({ name: `Terrain ${terrains.length + 1}`, color: TERRAIN_COLORS[terrains.length] });
  const terrainMode = TEMPLATE_MODE[template];
  const kept =
    terrainMode === tileset.terrainMode ? tileset.tiles : tileset.tiles.map(tile => cleanTile(tile, terrainMode));
  const tiles = new Map(kept.map(tile => [tile.id, tile]));
  for (const cell of layout) {
    const id = (oy + cell.row) * grid.columns + ox + cell.column;
    const { terrain: _old, ...rest } = tiles.get(id) ?? { id };
    const next: TileInfo = cell.mask === null ? rest : { ...rest, terrain: wangOf(cell.mask, terrain) };
    if (Object.keys(next).length > 1) tiles.set(id, next);
    else tiles.delete(id);
  }
  edit.doc.tileset = {
    ...tileset,
    terrainMode,
    terrains,
    tiles: [...tiles.values()].sort((a, b) => a.id - b.id),
  };
}
