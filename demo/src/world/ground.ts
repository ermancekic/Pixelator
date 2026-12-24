import type { Tileset } from '../../../web/core/types';
import { COLUMNS, ROWS, TERRAINS, TILE, WORLD, dice, face, fenced, has, type Terrain } from './plan';

/** The full sheet of one tileset in palette indices. */
export interface Tiles {
  width: number;
  pixels: Uint8Array;
  tileset: Tileset;
}
/** Kinds of ground the renderer treats differently; water adds its distance to land. */
const KIND = { land: 0, ice: 1, water: 128 } as const;
/** Tiles per row of every sheet. */
const ACROSS = 8;
/** Neighbors in the order of terrain labels: top, top-right, right and so on. */
const AROUND = [
  [0, -1],
  [1, -1],
  [1, 0],
  [1, 1],
  [0, 1],
  [-1, 1],
  [-1, 0],
  [-1, -1],
] as const;

/** The tile of an autotile for each combination of equal neighbors. */
function lookup({ tiles }: Tileset): Map<number, number> {
  const found = new Map<number, number>();
  for (const { id, terrain } of tiles) {
    if (!terrain?.[8]) continue;
    const mask = AROUND.reduce((bits, _, slot) => bits | (terrain[slot] ? 1 << slot : 0), 0);
    if (!found.has(mask)) found.set(mask, id);
  }
  return found;
}
/** Which neighbors a cell shares its terrain with; a corner only counts between two connected sides. */
function neighbors(terrain: Terrain, column: number, row: number): number {
  let mask = 0;
  AROUND.forEach(([dx, dy], slot) => {
    if (has(terrain, column + dx, row + dy)) mask |= 1 << slot;
  });
  for (const slot of [1, 3, 5, 7])
    if (!(mask & (1 << (slot - 1))) || !(mask & (1 << ((slot + 1) % 8)))) mask &= ~(1 << slot);
  return mask;
}
const INSIDE = 255;
/** Other versions of the inside of a terrain, and how often one of them takes its place. */
const VARIETY: Partial<Record<Terrain, { tiles: readonly number[]; share: number }>> = {
  // Slabs and boards of different lengths, all equally common.
  plaza: { tiles: [47, 48, 49, 50, 51], share: 5 / 6 },
  quay: { tiles: [47, 48, 49, 50, 51, 52, 53], share: 7 / 8 },
  path: { tiles: [47, 48, 49, 50, 51, 52, 53, 54, 55], share: 0.34 },
  ice: { tiles: [48, 49, 50, 51, 53, 54, 55], share: 0.2 },
  road: { tiles: [58, 59, 60, 61, 61, 62], share: 0.07 },
};
/** The straight lower edge of an autotile, and what else can take its place so that long walls do not repeat. */
const EDGE = 37;
const EDGES: Partial<Record<Terrain, readonly number[]>> = { shore: [37, 37, 47, 48, 49, 50, 51], cliff: [37, 37, 47] };
/** Stones and lumps of ice that stand in shallow water. */
const STONES = [52, 53, 54, 55];

/** Lays all tiles into one picture of the world: palette index and kind for every pixel. */
export function bake(sheets: ReadonlyMap<string, Tiles>): Uint8Array {
  const { width, height } = WORLD;
  const index = new Uint8Array(width * height);
  const stamp: Stamp = (sheet, tile, x, y, from = 0, to = TILE) => {
    const tiles = sheets.get(sheet);
    if (!tiles) return;
    const sx = (tile % ACROSS) * TILE;
    const sy = Math.floor(tile / ACROSS) * TILE;
    if ((sy + TILE) * tiles.width > tiles.pixels.length) return;
    for (let j = Math.max(from, -y); j < to && y + j < height; j++)
      for (let i = Math.max(0, -x); i < TILE && x + i < width; i++) {
        const color = tiles.pixels[(sy + j) * tiles.width + sx + i];
        if (color) index[(y + j) * width + x + i] = color;
      }
  };
  for (const terrain of TERRAINS) {
    const sheet = sheets.get(terrain);
    if (!sheet) continue;
    const pick = lookup(sheet.tileset);
    for (let row = 0; row < ROWS; row++)
      for (let column = 0; column < COLUMNS; column++) {
        if (!has(terrain, column, row)) {
          if (terrain === 'cliff') rock(stamp, column, row);
          continue;
        }
        const mask = neighbors(terrain, column, row);
        let tile = pick.get(mask) ?? pick.get(INSIDE) ?? 4;
        const roll = dice(column, row, terrain.length + 60);
        const edges = EDGES[terrain];
        if (tile === EDGE && edges) tile = edges[Math.floor(roll * edges.length)];
        stamp(terrain, tile, column * TILE, row * TILE);
        if (mask !== INSIDE) continue;
        if (terrain === 'shore' || terrain === 'cliff') {
          // Open snow: mostly calm, sometimes a ripple, now and then something small.
          const kind = dice(column, row, 7);
          tile =
            kind < 0.84 ? Math.floor(roll * 12) : kind < 0.965 ? 12 + Math.floor(roll * 6) : 18 + Math.floor(roll * 6);
          stamp('snow', tile, column * TILE, row * TILE);
        } else {
          const { tiles, share } = VARIETY[terrain] ?? { tiles: [], share: 0 };
          if (dice(column, row, 61) < share)
            stamp(terrain, tiles[Math.floor(roll * tiles.length)], column * TILE, row * TILE);
        }
      }
  }
  streets(stamp);
  traces(stamp);
  const fence = sheets.get('fence');
  if (fence) {
    const pick = lookup(fence.tileset);
    for (let row = 0; row < ROWS; row++)
      for (let column = 0; column < COLUMNS; column++)
        if (fenced(column, row)) {
          const sides = [0, 2, 4, 6].filter(slot => fenced(column + AROUND[slot][0], row + AROUND[slot][1]));
          const mask = sides.reduce((bits, slot) => bits | (1 << slot), 0);
          stamp('fence', pick.get(mask) ?? 0, column * TILE, row * TILE);
        }
  }

  // Kinds, and how far every pixel of water is from the shore.
  const out = new Uint8Array(width * height * 2);
  const far = distances(index, width, height);
  for (let i = 0; i < index.length; i++) {
    out[i * 2] = index[i];
    const column = Math.floor((i % width) / TILE);
    const row = Math.floor(i / width / TILE);
    out[i * 2 + 1] = index[i] ? (has('ice', column, row) ? KIND.ice : KIND.land) : KIND.water + far[i];
  }
  return out;
}
/** Copies a tile into the world, or only some of its rows. */
type Stamp = (sheet: string, tile: number, x: number, y: number, from?: number, to?: number) => void;

/** The rock below a plateau: seamless middle pieces, their ends and the foot in the snow. */
function rock(stamp: Stamp, column: number, row: number): void {
  const step = face(column, row);
  if (!step) return;
  const line = step === 2 ? 7 : 6;
  const end =
    face(column - 1, row) !== step ? 0 : face(column + 1, row) !== step ? 7 : 1 + Math.floor(dice(column, row, 9) * 6);
  stamp('cliff', line * ACROSS + end, column * TILE, row * TILE);
}

/** Where people cross the main street. */
const CROSSINGS = [35, 64, 78];
const crossing = (column: number) => CROSSINGS.some(from => column >= from && column < from + 2);

function streets(stamp: Stamp): void {
  const at = (sheet: string, tile: number, column: number, row: number) =>
    stamp(sheet, tile, Math.round(column * TILE), Math.round(row * TILE));
  for (let column = 0; column < COLUMNS; column++) {
    // The line in the middle of the street lies between two tiles.
    if (!crossing(column)) at('road', 48, column, 39.5);
    else [50, 56, 56, 51].forEach((tile, row) => at('road', tile, column, 38 + row));
    at(
      'rails',
      crossing(column) ? 6 : has('road', column, 36) ? 4 + (column % 2) : Math.floor(dice(column, 1, 3) * 4),
      column,
      36,
    );
  }
  for (let row = 43; row < 54; row++) at('road', 49, 67.5, row);
  for (const [column, row] of [
    [18, 39],
    [48, 40],
    [84, 39],
    [106, 40],
    [66.45, 48],
  ])
    at('road', 54, column, row);
  // The snowflake in the middle of the square lies in front of the tree.
  [0, 1, 2, 3].forEach(part => at('plaza', 52 + part, 65 + (part % 2), 32 + Math.floor(part / 2)));
  at('ice', 52, 108, 52);
}

/** Tiles of the sheet "tracks". */
const TRACK = {
  boots: [0, 1, 2, 3],
  paws: [4, 5, 6, 7],
  skis: 9,
  sled: 10,
  tires: 12,
  litter: [14, 15, 16, 17, 18, 29],
  mitten: 19,
  angel: [20, 21],
  hopscotch: 22,
  hare: 26,
  bird: 27,
  reindeer: 28,
  snowballs: 30,
  letter: 31,
} as const;

/** What people, animals and wheels left in the snow, and stones along the shore. */
function traces(stamp: Stamp): void {
  const at = (tile: number, x: number, y: number) => stamp('tracks', tile, Math.round(x * TILE), Math.round(y * TILE));
  const snow = (x: number, y: number) =>
    has('shore', x, y) && !TERRAINS.some(terrain => terrain !== 'shore' && has(terrain, x, y)) && !face(x, y);
  for (let row = 1; row < ROWS - 1; row++)
    for (let column = 1; column < COLUMNS - 1; column++) {
      const roll = dice(column, row, 91);
      const pick = dice(column, row, 92);
      if (!has('shore', column, row) && !has('quay', column, row)) {
        if (has('shore', column, row - 1) && roll < 0.16)
          stamp('shore', STONES[Math.floor(pick * 4)], column * TILE, row * TILE + 3 + Math.floor(roll * 40));
        continue;
      }
      if (!snow(column, row)) continue;
      const beside = has('path', column, row + 1) || has('path', column, row - 1);
      if (beside && roll < 0.14) at(TRACK.boots[Math.floor(pick * 4)], column, row);
      else if (roll > 0.982) at(TRACK.litter[Math.floor(pick * TRACK.litter.length)], column, row);
    }
  for (let x = 36; x < 79; x++) at(TRACK.sled, x, 11.05);
  for (let x = 93; x < 105; x++) at(TRACK.tires, x, 12.2);
  // Turns on the slope.
  for (let y = 0; y < 15; y++) at(TRACK.skis, 13.4 + Math.sin(((y + 0.5 - 1.95) / 3.1) * Math.PI) * 1.8, y);
  for (const [tile, x, y] of [
    [TRACK.reindeer, 85.6, 20.4],
    [TRACK.reindeer, 87.6, 19.6],
    [TRACK.reindeer, 82.6, 20.4],
    [TRACK.paws[3], 4.4, 31.6],
    [TRACK.paws[2], 6.6, 32],
    [TRACK.paws[1], 111, 59.4],
    [TRACK.paws[3], 112, 60],
    [TRACK.hare, 113.4, 62.6],
    [TRACK.hare, 116.4, 62.8],
    [TRACK.bird, 21.4, 26.9],
    [TRACK.bird, 53.2, 45.4],
    [TRACK.bird, 22.6, 27.4],
    [TRACK.angel[0], 54.8, 45],
    [TRACK.angel[1], 55.8, 45],
    [TRACK.hopscotch, 61.4, 30],
    [TRACK.snowballs, 60.6, 46.4],
    [TRACK.snowballs, 48.2, 25],
    [TRACK.mitten, 37, 43.9],
    [TRACK.letter, 86.6, 51.4],
  ] as const)
    at(tile, x, y);
}

/** Distance to the nearest land in pixels, up to 127 (two sweeps with steps of 3 and 4 thirds). */
function distances(index: Uint8Array, width: number, height: number): Uint8Array {
  const reach = new Uint16Array(width * height);
  const far = 127 * 3;
  for (let i = 0; i < reach.length; i++) reach[i] = index[i] ? 0 : far;
  const near = (i: number, from: number, cost: number) => {
    if (reach[from] + cost < reach[i]) reach[i] = reach[from] + cost;
  };
  for (let y = 0; y < height; y++)
    for (let x = 0; x < width; x++) {
      const i = y * width + x;
      if (!reach[i]) continue;
      if (x) near(i, i - 1, 3);
      if (y) {
        near(i, i - width, 3);
        if (x) near(i, i - width - 1, 4);
        if (x < width - 1) near(i, i - width + 1, 4);
      }
    }
  const out = new Uint8Array(width * height);
  for (let y = height - 1; y >= 0; y--)
    for (let x = width - 1; x >= 0; x--) {
      const i = y * width + x;
      if (reach[i]) {
        if (x < width - 1) near(i, i + 1, 3);
        if (y < height - 1) {
          near(i, i + width, 3);
          if (x < width - 1) near(i, i + width + 1, 4);
          if (x) near(i, i + width - 1, 4);
        }
      }
      out[i] = Math.min(127, Math.round(reach[i] / 3));
    }
  return out;
}
