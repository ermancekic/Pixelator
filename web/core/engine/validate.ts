import {
  MAX_CANVAS_PIXELS,
  MAX_COLLISIONS,
  MAX_COLOR_NAME,
  MAX_COLORS,
  MAX_FRAMES,
  MAX_LAYERS,
  MAX_RAMPS,
  MAX_TAGS,
  MAX_TERRAINS,
  MAX_TILE_PROBABILITY,
  MAX_TILE_TEXT,
} from '../limits.js';
import { activeSlots, CENTER, TERRAIN_SLOTS } from '../tiles.js';
import type { PixelDocument, TerrainMode } from '../types.js';
import {
  duration,
  DURATION_MESSAGE,
  fail,
  fits,
  identifier,
  integer,
  label,
  object,
  rectangle,
  requireValue,
} from './checks.js';

const TAG_DIRECTIONS = ['forward', 'reverse', 'pingpong'];
const TERRAIN_MODES = ['corner', 'edge', 'mixed'];
const HEX_COLOR = /^#[0-9a-f]{6}$/i;

export function assertSize(width: unknown, height: unknown): void {
  requireValue(
    integer(width) && width >= 1 && integer(height) && height >= 1 && width * height <= MAX_CANVAS_PIXELS,
    'INVALID_SIZE',
    'Canvas width and height must be positive integers, together at most 16777216 pixels (4096×4096).',
  );
}

function assertPalette(palette: unknown, maxColors: number): asserts palette is string[] {
  const check = (condition: unknown, message: string) => requireValue(condition, 'INVALID_PALETTE', message);
  check(
    Array.isArray(palette) && palette.length >= 2 && palette.length <= maxColors + 1,
    `Palette must contain transparency and 1..${maxColors} opaque colors.`,
  );
  const colors = palette as unknown[];
  check(colors[0] === '#00000000', 'Palette index 0 must be #00000000.');
  check(
    Array.from(colors.slice(1)).every(color => typeof color === 'string' && HEX_COLOR.test(color)),
    'Opaque palette colors must be #RRGGBB.',
  );
  check(
    new Set(colors.map(color => (color as string).toUpperCase())).size === colors.length,
    'Palette colors must be unique.',
  );
}

/** Role names run parallel to the palette; ramps list existing opaque indices from dark to light. */
function assertPaletteInfo(names: unknown, ramps: unknown, paletteLength: number): void {
  const check = (condition: unknown, message: string) => requireValue(condition, 'INVALID_PALETTE_NAMES', message);
  check(
    names === undefined ||
      (Array.isArray(names) &&
        names.length === paletteLength &&
        names.every(item => typeof item === 'string' && item.length <= MAX_COLOR_NAME)),
    `paletteNames needs one text of at most ${MAX_COLOR_NAME} characters per palette entry ("" for unnamed).`,
  );
  if (ramps === undefined) return;
  check(Array.isArray(ramps) && ramps.length <= MAX_RAMPS, `ramps must be a list of at most ${MAX_RAMPS} entries.`);
  const seen = new Set<string>();
  for (const ramp of ramps as unknown[]) {
    if (!object(ramp) || !label(ramp.name, MAX_COLOR_NAME) || seen.has(ramp.name))
      fail('INVALID_PALETTE_NAMES', 'Each ramp needs a unique name.');
    seen.add(ramp.name);
    const { indices } = ramp;
    check(
      Array.isArray(indices) &&
        indices.length >= 2 &&
        indices.length <= 16 &&
        new Set(indices).size === indices.length &&
        indices.every(index => integer(index) && index >= 1 && index < paletteLength),
      `Ramp ${ramp.name} needs 2..16 different opaque palette indices below ${paletteLength}.`,
    );
  }
}

/** Checks tags as a caller may give them; a stored tag also has a direction and a loop flag. */
export function assertTags(tags: unknown, frameCount: number): void {
  const check = (condition: unknown, message: string) => requireValue(condition, 'INVALID_TAGS', message);
  check(Array.isArray(tags) && tags.length <= MAX_TAGS, `Tags must be a list of at most ${MAX_TAGS} entries.`);
  const names = new Set<string>();
  for (const tag of tags as unknown[]) {
    if (!object(tag) || !label(tag.name)) fail('INVALID_TAGS', 'Each tag needs a name.');
    check(!names.has(tag.name), `Tag names must be unique: ${tag.name}.`);
    names.add(tag.name);
    check(
      integer(tag.from) && integer(tag.to) && tag.from >= 0 && tag.to >= tag.from && tag.to < frameCount,
      `Tag ${tag.name} must cover existing frames with 0 <= from <= to.`,
    );
    check(
      tag.direction === undefined || TAG_DIRECTIONS.includes(tag.direction as string),
      'Tag direction must be forward, reverse or pingpong.',
    );
    check(tag.loop === undefined || typeof tag.loop === 'boolean', 'Tag loop must be boolean.');
  }
}

function assertTileset(tileset: unknown, width: number, height: number): void {
  const check = (condition: unknown, message: string) => requireValue(condition, 'INVALID_TILESET', message);
  if (!object(tileset)) fail('INVALID_TILESET', 'tileset must be an object.');
  const { tileWidth, tileHeight, terrainMode, terrains, tiles } = tileset;
  if (!integer(tileWidth) || tileWidth < 1 || !integer(tileHeight) || tileHeight < 1)
    fail('INVALID_TILESET', 'Tile width and height must be positive integers.');
  check(
    !(width % tileWidth) && !(height % tileHeight),
    `Canvas ${width}×${height} must be a multiple of the tile size ${tileWidth}×${tileHeight}.`,
  );
  check(TERRAIN_MODES.includes(terrainMode as string), 'terrainMode must be corner, edge or mixed.');
  if (
    !Array.isArray(terrains) ||
    terrains.length > MAX_TERRAINS ||
    !terrains.every(
      terrain =>
        object(terrain) && label(terrain.name) && typeof terrain.color === 'string' && HEX_COLOR.test(terrain.color),
    )
  )
    fail('INVALID_TILESET', `Terrains need a name and #RRGGBB color; at most ${MAX_TERRAINS}.`);
  if (!Array.isArray(tiles)) fail('INVALID_TILESET', 'tiles must be a list.');
  const count = (width / tileWidth) * (height / tileHeight);
  const slots = activeSlots(terrainMode as TerrainMode);
  const seen = new Set<number>();
  for (const tile of tiles as unknown[]) {
    if (!object(tile) || !integer(tile.id) || tile.id < 0 || tile.id >= count || seen.has(tile.id))
      fail('INVALID_TILESET', `Tile IDs must be unique and below ${count}.`);
    seen.add(tile.id);
    const { name, type, probability, collision, terrain } = tile;
    check(
      (name === undefined || label(name, MAX_TILE_TEXT)) && (type === undefined || label(type, MAX_TILE_TEXT)),
      `Tile ${tile.id}: name and type need 1..${MAX_TILE_TEXT} characters.`,
    );
    check(
      probability === undefined ||
        (typeof probability === 'number' && probability >= 0 && probability <= MAX_TILE_PROBABILITY),
      `Tile ${tile.id}: probability must be in 0..${MAX_TILE_PROBABILITY}.`,
    );
    check(
      collision === undefined ||
        (Array.isArray(collision) &&
          collision.length <= MAX_COLLISIONS &&
          collision.every(area => rectangle(area) && fits(area, tileWidth, tileHeight))),
      `Tile ${tile.id}: collision needs up to ${MAX_COLLISIONS} rectangles inside the tile.`,
    );
    check(
      terrain === undefined ||
        (Array.isArray(terrain) &&
          terrain.length === TERRAIN_SLOTS &&
          terrain.every(
            (value, slot) =>
              integer(value) &&
              value >= 0 &&
              value <= terrains.length &&
              (!value || slot === CENTER || slots.includes(slot)),
          )),
      `Tile ${tile.id}: terrain needs ${TERRAIN_SLOTS} values in 0..${terrains.length}, set only on positions the ${terrainMode} mode reads.`,
    );
  }
}

/**
 * The palette length each raster was found valid for. Rasters of a finished document never change, so one look at each is
 * enough: a pointer move or a replayed operation then reads only the raster the operation before it wrote.
 */
const checkedFor = new WeakMap<number[], number>();
function assertRaster(pixels: unknown, cells: number, colors: number): void {
  const message = 'Pixels must contain exactly one valid palette index per canvas cell.';
  if (!Array.isArray(pixels) || pixels.length !== cells) fail('INVALID_PIXELS', message);
  if ((checkedFor.get(pixels) ?? Infinity) <= colors) return;
  for (let i = 0; i < cells; i++) {
    const pixel = pixels[i];
    if (!integer(pixel) || pixel < 0 || pixel >= colors) fail('INVALID_PIXELS', message);
  }
  checkedFor.set(pixels, colors);
}

/** Fails with the first thing that makes a document unusable. */
export function assertDocument(doc: PixelDocument): void {
  requireValue(object(doc), 'INVALID_DOCUMENT', 'Document must be an object.');
  requireValue(doc.schemaVersion === 2, 'INVALID_SCHEMA', 'schemaVersion must be 2.');
  assertSize(doc.width, doc.height);
  requireValue(
    integer(doc.maxColors) && doc.maxColors >= 1 && doc.maxColors <= MAX_COLORS,
    'INVALID_COLOR_LIMIT',
    `maxColors must be an integer in 1..${MAX_COLORS}.`,
  );
  assertPalette(doc.palette, doc.maxColors);
  assertPaletteInfo(doc.paletteNames, doc.ramps, doc.palette.length);
  requireValue(typeof doc.paletteLocked === 'boolean', 'INVALID_DOCUMENT', 'paletteLocked must be boolean.');
  requireValue(
    object(doc.pivot) &&
      typeof doc.pivot.x === 'number' &&
      typeof doc.pivot.y === 'number' &&
      doc.pivot.x >= 0 &&
      doc.pivot.x <= doc.width &&
      doc.pivot.y >= 0 &&
      doc.pivot.y <= doc.height,
    'INVALID_PIVOT',
    'Pivot must use pixel coordinates inside the canvas edges.',
  );
  requireValue(
    Array.isArray(doc.layers) && doc.layers.length >= 1 && doc.layers.length <= MAX_LAYERS,
    'INVALID_LAYERS',
    `Document must contain 1..${MAX_LAYERS} layers.`,
  );
  const layerIds = new Set<string>();
  for (const layer of doc.layers) {
    requireValue(object(layer), 'INVALID_LAYER', 'Each layer must be an object.');
    requireValue(
      identifier(layer.id) && !layerIds.has(layer.id),
      'INVALID_LAYER_ID',
      'Layer IDs must be unique identifiers.',
    );
    layerIds.add(layer.id);
    requireValue(
      label(layer.name) && typeof layer.visible === 'boolean' && typeof layer.locked === 'boolean',
      'INVALID_LAYER',
      'Layer name, visibility or lock is invalid.',
    );
  }
  requireValue(
    Array.isArray(doc.frames) && doc.frames.length >= 1 && doc.frames.length <= MAX_FRAMES,
    'INVALID_FRAMES',
    `Document must contain 1..${MAX_FRAMES} frames.`,
  );
  const frameIds = new Set<string>();
  for (const frame of doc.frames) {
    requireValue(object(frame), 'INVALID_FRAME', 'Each frame must be an object.');
    requireValue(
      identifier(frame.id) && !frameIds.has(frame.id),
      'INVALID_FRAME_ID',
      'Frame IDs must be unique identifiers.',
    );
    frameIds.add(frame.id);
    requireValue(duration(frame.durationMs), 'INVALID_DURATION', DURATION_MESSAGE);
    requireValue(
      object(frame.cels) &&
        Object.keys(frame.cels).length === layerIds.size &&
        Object.keys(frame.cels).every(id => layerIds.has(id)),
      'INVALID_CELS',
      'Each frame needs exactly one raster per layer.',
    );
    for (const id of layerIds) assertRaster(frame.cels[id], doc.width * doc.height, doc.palette.length);
  }
  assertTags(doc.tags, doc.frames.length);
  if (doc.tileset !== undefined) assertTileset(doc.tileset, doc.width, doc.height);
  requireValue(
    doc.tags.every(tag => tag.direction !== undefined && tag.loop !== undefined),
    'INVALID_TAGS',
    'Stored tags need a direction and loop flag.',
  );
}
