import { terrainMap } from '../../../web/core/tiles';
import type { Tileset } from '../../../web/core/types';

export const TILE = 16;
export const ROWS = 32;
/** Row of the ground surface at height 0. */
export const BASE = 26;
export const WATER_Y = BASE * TILE + 38;
/** How much of the view lies below the ground surface at height 0. */
export const BELOW = 86;

/** The ground from left to right: [columns, height in tiles]; null is a gap with paint water. */
const GROUND: [number, number | null][] = [
  [18, 0],
  [4, 1],
  [4, 2],
  [4, null],
  [14, 1],
  [11, null],
  [6, 1],
  [6, 3],
  [7, 5],
  [15, 2],
  [16, null],
  [24, 2],
  [4, 5],
  [4, 8],
  [14, 10],
  [20, null],
  [9, 2],
  [3, 4],
  [14, 2],
  [16, null],
  [9, 2],
  [30, 2],
  [12, 2],
];
/** Floating ground: column, height of its surface, width, thickness. */
const ISLANDS: [number, number, number, number][] = [
  [80, 10, 7, 2],
  [186, 7, 5, 2],
  [206, 10, 4, 2],
];

export type EnemyKind = 'crumb' | 'smudge' | 'sharpener';
export interface Platform {
  x: number;
  y: number;
  width: number;
  kind: 'pencil' | 'sketch';
  painted: boolean;
  since: number;
  home: number;
  travel: number;
  speed: number;
  dx: number;
}
export interface Prop {
  key: string;
  frame: number;
  x: number;
  y: number;
  flip: boolean;
  sway: number;
  behind: boolean;
}
export type HintId = 'move' | 'jump' | 'paint' | 'sketch' | 'bounce' | 'boss';

export interface Level {
  columns: number;
  width: number;
  height: number;
  solid: Uint8Array;
  tiles: Int16Array;
  surface: Int16Array;
  /** Tiles to the nearest open cell; earth darkens with it. */
  depth: Uint8Array;
  platforms: Platform[];
  props: Prop[];
  spikes: { x: number; y: number }[];
  springs: { x: number; y: number; open: number; used: number }[];
  jars: { x: number; y: number; lit: number }[];
  pigments: { x: number; y: number; paint: number; taken: boolean }[];
  hearts: { x: number; y: number; taken: boolean }[];
  slimes: { x: number; y: number; look: number; free: number; shot: number; still: number }[];
  enemies: { kind: EnemyKind; x: number; y: number }[];
  hints: { x: number; y: number; id: HintId }[];
  arena: { left: number; right: number; floor: number };
  start: { x: number; y: number };
}

export const hash = (n: number) => {
  const s = Math.sin(n * 127.1 + 311.7) * 43758.5453;
  return s - Math.floor(s);
};

export function buildLevel(): Level {
  const heights = GROUND.flatMap(([columns, height]) => Array.from({ length: columns }, () => height));
  const columns = heights.length;
  const solid = new Uint8Array(columns * ROWS);
  const surface = new Int16Array(columns).fill(-1);
  heights.forEach((height, x) => {
    if (height === null) return;
    surface[x] = BASE - height;
    for (let y = BASE - height; y < ROWS; y++) solid[y * columns + x] = 1;
  });
  for (const [x, height, width, thick] of ISLANDS)
    for (let i = 0; i < width; i++) for (let j = 0; j < thick; j++) solid[(BASE - height + j) * columns + x + i] = 1;

  const depth = new Uint8Array(columns * ROWS).fill(9);
  for (let y = 0; y < ROWS; y++)
    for (let x = 0; x < columns; x++) {
      if (!solid[y * columns + x]) {
        depth[y * columns + x] = 0;
        continue;
      }
      for (let j = -8; j <= 8; j++)
        for (let i = -8; i <= 8; i++) {
          const nx = x + i;
          const ny = y + j;
          if (nx < 0 || nx >= columns || ny < 0 || ny >= ROWS || solid[ny * columns + nx]) continue;
          depth[y * columns + x] = Math.min(depth[y * columns + x], Math.round(Math.hypot(i, j)));
        }
    }

  const top = (column: number) => surface[column] * TILE;
  const at = (height: number) => (BASE - height) * TILE;
  const middle = (column: number) => column * TILE + TILE / 2;
  const platform = (
    kind: Platform['kind'],
    column: number,
    height: number,
    width: number,
    travel = 0,
    speed = 0,
  ): Platform => ({
    x: column * TILE,
    y: at(height),
    width: width * TILE,
    kind,
    painted: kind === 'pencil',
    since: 0,
    home: column * TILE,
    travel: travel * TILE,
    speed,
    dx: 0,
  });
  const pencil = (column: number, height: number, width: number, travel?: number, speed?: number) =>
    platform('pencil', column, height, width, travel, speed);
  const sketch = (column: number, height: number, width: number) => platform('sketch', column, height, width);
  const platforms = [
    pencil(33, 5, 5),
    sketch(46, 1, 3),
    sketch(51, 2, 3),
    pencil(90, 4, 4),
    pencil(95, 6, 4),
    pencil(100, 4, 4),
    sketch(114, 5, 6),
    pencil(155, 9, 4, 3, 0.55),
    pencil(161, 7, 4, 2, 0.7),
    sketch(166, 5, 4),
    sketch(198, 3, 3),
    sketch(202, 5, 3),
    sketch(206, 4, 3),
    sketch(210, 3, 3),
    pencil(229, 6, 5),
    pencil(242, 6, 5),
  ];

  const pigments: Level['pigments'] = [];
  let tint = 0;
  const arc = (column: number, height: number, count: number, rise: number, spread = 1.4) => {
    for (let i = 0; i < count; i++) {
      const t = count > 1 ? (i / (count - 1)) * 2 - 1 : 0;
      pigments.push({
        x: middle(column) + (i - (count - 1) / 2) * spread * TILE,
        y: at(height) - (1 - t * t) * rise * TILE - 8,
        paint: tint++ % 5,
        taken: false,
      });
    }
  };
  arc(11, 2, 3, 0);
  arc(28, 3, 5, 2.4);
  arc(35, 6, 3, 0);
  arc(47, 3, 3, 0.4);
  arc(52, 4, 3, 0.4);
  arc(64, 5, 3, 0);
  arc(70, 7, 3, 0);
  arc(77, 7, 4, 0, 0);
  arc(82, 12, 3, 0);
  arc(92, 6, 3, 0.3);
  arc(97, 8, 3, 0.3);
  arc(102, 6, 3, 0.3);
  arc(117, 7, 4, 0.3);
  arc(131, 7, 2, 0);
  arc(135, 10, 2, 0);
  arc(144, 12, 5, 0.8);
  arc(154, 11, 3, 0);
  arc(161, 9, 3, 0);
  arc(168, 7, 3, 0);
  arc(177, 4, 3, 0.4);
  arc(181, 6, 2, 0);
  arc(188, 9, 3, 0);
  arc(199, 5, 2, 0);
  arc(203, 7, 2, 0);
  arc(207, 6, 2, 0);
  arc(211, 5, 2, 0);
  arc(207, 12, 3, 0);
  pigments.forEach((item, index) => {
    if (item.x === middle(77)) item.y = at(6 + (index % 4) * 1.5);
  });

  const props: Prop[] = [];
  const prop = (key: string, column: number, options: Partial<Prop> = {}) =>
    props.push({ key, frame: 0, x: middle(column), y: top(column), flip: false, sway: 0, behind: true, ...options });
  for (const column of [9, 33, 64, 85, 106, 139, 173, 220, 256])
    prop('tree', column, { sway: 2.2, flip: hash(column) > 0.5 });
  for (const column of [15, 69, 131, 146, 195]) prop('crayons', column, { flip: hash(column + 5) > 0.5 });
  for (const column of [23, 142]) prop('tubes', column, { flip: hash(column + 9) > 0.5 });
  for (const column of [12, 42, 104]) if (surface[column] > 0) prop('sign', column);
  prop('easel', 3, { behind: true });
  const spikes = [109, 110, 111, 115, 116, 117, 118, 178];
  const springs = [77, 126, 193];
  const jars = [57, 124, 216];
  // Behind a jar, a flower or spikes, grass would look like a part of them.
  const kept = new Set([...spikes, ...[...springs, ...jars].flatMap(column => [column - 1, column, column + 1])]);
  for (let x = 1; x < columns - 1; x++) {
    if (surface[x] < 0 || surface[x - 1] !== surface[x] || surface[x + 1] !== surface[x] || kept.has(x)) continue;
    const roll = hash(x * 3.7);
    if (roll < 0.42)
      prop('flora', x, {
        frame: roll < 0.24 ? Math.floor(roll / 0.12) : 2 + Math.floor(((roll - 0.24) / 0.18) * 6),
        x: x * TILE + 4 + hash(x) * 8,
        sway: roll < 0.24 ? 1.3 : 0.8,
        flip: hash(x * 1.3) > 0.5,
      });
  }

  const foe = (kind: EnemyKind, column: number, lift = 0) => ({
    kind,
    x: middle(column),
    y: (surface[column] < 0 ? at(2) : top(column)) - lift * TILE,
  });
  return {
    columns,
    width: columns * TILE,
    height: ROWS * TILE,
    solid,
    depth,
    tiles: new Int16Array(columns * ROWS).fill(-1),
    surface,
    platforms,
    props,
    spikes: spikes.map(column => ({ x: column * TILE, y: top(column) })),
    springs: springs.map(column => ({ x: middle(column), y: top(column), open: 0, used: -9 })),
    jars: jars.map(column => ({ x: middle(column), y: top(column), lit: 0 })),
    pigments,
    hearts: [
      { x: middle(143), y: at(11) - 10, taken: false },
      { x: middle(219), y: at(3) - 10, taken: false },
    ],
    slimes: [
      [36, 5],
      [84, 10],
      [149, 10],
      [188, 7],
      [208, 10],
    ].map(([column, height], look) => ({
      x: middle(column),
      y: at(height),
      look,
      free: 0,
      shot: 1.2 + look * 0.5,
      still: 9,
    })),
    enemies: [
      foe('crumb', 38),
      foe('crumb', 63),
      foe('crumb', 71),
      foe('smudge', 81, 4),
      foe('smudge', 97, 7),
      foe('sharpener', 107),
      foe('sharpener', 121),
      foe('crumb', 141),
      foe('smudge', 144, 4),
      foe('smudge', 162, 8),
      foe('crumb', 174),
      foe('crumb', 176),
      foe('sharpener', 184),
      foe('smudge', 187, 3),
      foe('crumb', 191),
    ],
    hints: [
      { x: middle(6), y: top(6), id: 'move' },
      { x: middle(19), y: top(19), id: 'jump' },
      { x: middle(33), y: top(33), id: 'paint' },
      { x: middle(43), y: top(43), id: 'sketch' },
      { x: middle(76), y: top(76), id: 'bounce' },
      { x: middle(217), y: top(217), id: 'boss' },
    ],
    arena: { left: 222 * TILE, right: 252 * TILE, floor: at(2) },
    start: { x: middle(6), y: top(6) },
  };
}

/** Lets the engine's own terrain brush choose a tile for every solid cell, then scatters the hand-drawn variants. */
export function autotile(level: Level, tileset: Tileset): void {
  const { columns, solid } = level;
  const filled = (x: number, y: number) =>
    y >= ROWS || (y >= 0 && solid[y * columns + Math.max(0, Math.min(columns - 1, x))] === 1);
  // One extra cell on every side, so the world continues past its edges.
  const shape = Array.from({ length: ROWS + 2 }, (_, y) =>
    Array.from({ length: columns + 2 }, (_, x) => (filled(x - 1, y - 1) ? '#' : '.')).join(''),
  );
  const map = terrainMap(tileset, 1, shape);
  for (let y = 0; y < ROWS; y++)
    for (let x = 0; x < columns; x++) {
      let id = map.tiles[(y + 1) * map.columns + x + 1] ?? -1;
      if (id >= 0) {
        const roll = hash(x * 7.3 + y * 131.9);
        const open = !filled(x, y - 1);
        const inside = [
          [-1, -1],
          [0, -1],
          [1, -1],
          [-1, 0],
          [1, 0],
          [-1, 1],
          [0, 1],
          [1, 1],
        ].every(([dx, dy]) => filled(x + dx, y + dy));
        if (inside && level.depth[y * columns + x] < 5 && roll < 0.12) id = 48 + Math.floor(roll / 0.03);
        else if (
          open &&
          roll < 0.4 &&
          filled(x - 1, y) &&
          filled(x + 1, y) &&
          filled(x - 1, y + 1) &&
          filled(x + 1, y + 1) &&
          filled(x, y + 1) &&
          !filled(x - 1, y - 1) &&
          !filled(x + 1, y - 1)
        )
          id = 52 + Math.floor(roll / 0.1);
      }
      level.tiles[y * columns + x] = id;
    }
}
