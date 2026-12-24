/** The plan of the town in tiles of 16 pixels: where land, streets and ice lie, and what stands where. */
export const TILE = 16;
export const COLUMNS = 128;
export const ROWS = 84;
export const WORLD = { width: COLUMNS * TILE, height: ROWS * TILE };

/** Terrains from the bottom up; each is an autotile of the pack. */
export const TERRAINS = ['shore', 'quay', 'cliff', 'ice', 'path', 'plaza', 'road'] as const;
export type Terrain = (typeof TERRAINS)[number];
/** Rows of rock below the edge of a plateau. */
const FACE = 2;

/** A repeatable random number from 0 to 1. */
export function dice(x: number, y = 0, seed = 1): number {
  let h = Math.imul(x | 0, 374761393) ^ Math.imul(y | 0, 668265263) ^ Math.imul(seed | 0, 1274126177);
  h = Math.imul(h ^ (h >>> 13), 1274126177);
  return ((h ^ (h >>> 16)) >>> 0) / 4294967296;
}
const smooth = (x: number, seed: number) => {
  const i = Math.floor(x);
  const f = x - i;
  const s = f * f * (3 - 2 * f);
  return dice(i, 0, seed) * (1 - s) + dice(i + 1, 0, seed) * s;
};

const grids = Object.fromEntries(TERRAINS.map(name => [name, new Uint8Array(COLUMNS * ROWS)])) as Record<
  Terrain,
  Uint8Array
>;
/** Whether a cell has a terrain; beyond the edges the last cells continue. */
export const has = (terrain: Terrain, column: number, row: number): boolean =>
  grids[terrain][Math.max(0, Math.min(ROWS - 1, row)) * COLUMNS + Math.max(0, Math.min(COLUMNS - 1, column))] === 1;
const set = (terrain: Terrain, column: number, row: number, on = 1) => {
  if (column >= 0 && row >= 0 && column < COLUMNS && row < ROWS) grids[terrain][row * COLUMNS + column] = on;
};
const box = (terrain: Terrain, x0: number, y0: number, x1: number, y1: number, on = 1) => {
  for (let y = y0; y <= y1; y++) for (let x = x0; x <= x1; x++) set(terrain, x, y, on);
};
/** A round area with a natural edge. */
const round = (terrain: Terrain, cx: number, cy: number, rx: number, ry: number, seed: number, on = 1) => {
  for (let y = Math.floor(cy - ry - 2); y <= cy + ry + 2; y++)
    for (let x = Math.floor(cx - rx - 2); x <= cx + rx + 2; x++) {
      const angle = Math.atan2((y - cy) / ry, (x - cx) / rx);
      const reach = 0.86 + 0.28 * smooth((angle / Math.PI + 1) * 5, seed);
      if (Math.hypot((x - cx) / rx, (y - cy) / ry) < reach) set(terrain, x, y, on);
    }
};
/** A way two tiles wide along straight pieces. */
const way = (terrain: Terrain, points: [number, number][], width = 2) => {
  points.slice(1).forEach(([x1, y1], index) => {
    const [x0, y0] = points[index];
    const steps = Math.max(Math.abs(x1 - x0), Math.abs(y1 - y0), 1);
    for (let i = 0; i <= steps; i++) {
      const x = Math.round(x0 + ((x1 - x0) * i) / steps);
      const y = Math.round(y0 + ((y1 - y0) * i) / steps);
      box(terrain, x, y, x + width - 1, y + width - 1);
    }
  });
};

/** The row where the land ends in the south. */
function coast(x: number): number {
  const bays: [number, number][] = [
    [-4, 45],
    [6, 48],
    [13, 53],
    [22, 55],
    [24, 55],
    [92, 55],
    [97, 57],
    [106, 60],
    [113, 65],
    [122, 66],
    [132, 67],
  ];
  const next = bays.findIndex(([at]) => at > x);
  const [[x0, y0], [x1, y1]] = [bays[next - 1], bays[next]];
  const straight = x > 22 && x < 93;
  return y0 + ((y1 - y0) * (x - x0)) / (x1 - x0) + (straight ? 0 : (smooth(x / 4, 5) - 0.5) * 4);
}

// Land, islands and the harbor.
for (let x = 0; x < COLUMNS; x++) box('shore', x, 0, x, Math.round(coast(x)));
round('shore', 15, 67, 8, 4.6, 3);
round('shore', 28, 74.6, 3.4, 2.4, 8);
round('shore', 120.4, 72, 5.2, 2.6, 4);
box('quay', 23, 55, 92, 59);
box('quay', 47, 60, 49, 71);
box('quay', 66, 60, 68, 73);
box('quay', 78, 60, 92, 64);
box('quay', 17, 55, 21, 57);

// The mountain in the west with a gap for the slope, and the plateau of the station in the east.
box('cliff', 0, 0, 9, 8);
round('cliff', 4, 8, 7, 2.4, 21);
box('cliff', 23, 0, 48, 4);
round('cliff', 35, 4, 13, 3.4, 22);
round('cliff', 62, 1, 13, 5, 23);
box('cliff', 84, 1, 127, 15);
round('cliff', 106, 14, 23, 4, 24);
box('cliff', 0, 0, COLUMNS - 1, 1);
box('cliff', 10, 0, 22, 3, 0);

round('ice', 106, 49, 9.6, 4, 31);
// The hole of the ice bather, in front of the sauna.
round('ice', 13, 50.5, 2.6, 1.7, 4);

// Streets: the main street with the tram beside it, one down to the harbor.
box('road', 0, 38, COLUMNS - 1, 41);
box('road', 66, 42, 69, 54);
box('quay', 66, 54, 69, 54);
// The way of the fire engines, and the car park.
box('road', 22, 34, 26, 37);
box('road', 104, 33, 111, 37);
box('plaza', 52, 22, 79, 35);
way('path', [
  [0, 34],
  [51, 34],
]);
way('path', [
  [80, 34],
  [127, 34],
]);
way('path', [
  [0, 42],
  [127, 42],
]);
way('path', [
  [2, 22],
  [20, 23],
  [34, 22],
  [51, 23],
]);
way('path', [
  [18, 23],
  [18, 34],
]);
// From the cable car down to the street.
way('path', [
  [28, 15],
  [28, 22],
]);
way('path', [
  [38, 23],
  [38, 34],
]);
way('path', [
  [80, 25],
  [92, 24],
  [101, 24],
  [101, 20],
]);
way('path', [
  [92, 24],
  [92, 34],
]);
way('path', [
  [36, 52],
  [78, 52],
]);
way('path', [
  [78, 51],
  [92, 51],
  [92, 53],
]);
// The houses in the south-west, and down to the boats.
way('path', [
  [17, 50],
  [35, 50],
]);
way('path', [
  [22, 51],
  [22, 54],
]);
way('path', [
  [35, 42],
  [35, 53],
]);
way('path', [
  [78, 42],
  [78, 53],
]);
way('path', [
  [92, 53],
  [104, 55],
  [112, 57],
]);
way('path', [
  [101, 17],
  [101, 9],
]);
way('path', [
  [89, 9],
  [125, 9],
]);
way('path', [
  [15, 68],
  [9, 69],
]);

/** Fences from corner to corner, with gaps for the gates. */
const FENCES: [number, number][][] = [
  // The pen of the sheep.
  [
    [11, 44],
    [9, 44],
    [9, 48],
    [15, 48],
    [15, 44],
    [14, 44],
  ],
  // The playground behind the school.
  [
    [27, 27],
    [27, 25],
    [31, 25],
  ],
  [
    [34, 25],
    [37, 25],
    [37, 27],
  ],
  // The front garden with the dog.
  [
    [1, 31],
    [2, 31],
  ],
  [
    [5, 31],
    [8, 31],
  ],
  // The meadow of the reindeer below the rock.
  [
    [84, 19],
    [81, 19],
    [81, 23],
    [85, 23],
  ],
  [
    [88, 23],
    [91, 23],
    [91, 20],
  ],
];
const fences = new Set<number>();
for (const fence of FENCES)
  fence.slice(1).forEach(([x1, y1], index) => {
    const [x0, y0] = fence[index];
    for (let y = Math.min(y0, y1); y <= Math.max(y0, y1); y++)
      for (let x = Math.min(x0, x1); x <= Math.max(x0, x1); x++) fences.add(y * COLUMNS + x);
  });
export const fenced = (column: number, row: number): boolean =>
  column >= 0 && column < COLUMNS && fences.has(row * COLUMNS + column);

/** Whether rock stands here: the rows below the edge of a plateau. */
export const face = (column: number, row: number): number => {
  if (has('cliff', column, row)) return 0;
  for (let up = 1; up <= FACE; up++) if (row - up >= 0 && has('cliff', column, row - up)) return up;
  return 0;
};
/** Stairs lead through the rock. */
const STAIRS = [101, 102];
/** Where nobody can walk: water without a deck, and rock. */
export const blocked = (column: number, row: number): boolean => {
  if (column < 0 || row < 0 || column >= COLUMNS || row >= ROWS) return true;
  if ((!has('shore', column, row) && !has('quay', column, row)) || fenced(column, row)) return true;
  if (STAIRS.includes(column) && row > 14 && row < 23) return false;
  return face(column, row) > 0 || has('cliff', column, row) !== has('cliff', column, row + 1);
};
export const water = (column: number, row: number): boolean => !has('shore', column, row) && !has('quay', column, row);

/** The ground a thing covers, in pixels. */
export interface Foot {
  left: number;
  right: number;
  top: number;
  bottom: number;
}
/** What a thing at (x, y) covers; null if one can walk over it. */
export function footAt(
  { x, y, flip }: { x: number; y: number; flip?: boolean },
  { width, foot }: { width: number; foot?: readonly [number, number, number] },
): Foot | null {
  if (!foot || foot[2] < 3) return null;
  const [from, wide, depth] = foot;
  const left = x - width / 2 + (flip ? width - from - wide : from);
  return { left, right: left + wide, top: y - depth, bottom: y };
}
/** Whether a person can stand at a point: not in water, on rock or inside anything. */
export function standable(x: number, y: number, feet: readonly Foot[]): boolean {
  for (const [dx, dy] of [
    [-5, 0],
    [5, 0],
    [-5, -5],
    [5, -5],
  ])
    if (blocked(Math.floor((x + dx) / TILE), Math.floor((y + dy) / TILE))) return false;
  return !feet.some(({ left, right, top, bottom }) => x + 5 > left && x - 5 < right && y > top && y - 4 < bottom);
}
/** Where the visitor starts to walk, in tiles. */
export const START = [65.6, 35.5] as const;

export interface Place {
  key: string;
  /** Middle of the lowest row, in tiles. */
  x: number;
  y: number;
  flip?: boolean;
  tag?: string;
  /** Another coat of paint, see looks.ts. */
  coat?: number;
  /** Drawn over the ground, below everything that stands. */
  flat?: boolean;
  /** Pixels above the ground, for wires and signs. */
  lift?: number;
}
type Row = [key: string, x: number, y: number, more?: Omit<Place, 'key' | 'x' | 'y'>];

const BUILT: Row[] = [
  // The square.
  ['hotel', 56.4, 22.4],
  ['town-hall', 65.8, 22.2],
  ['cinema', 75.2, 22.4],
  ['town-tree', 65.8, 31],
  ['fountain', 58.6, 28.4],
  ['bear-statue', 73, 28.4],
  ['stall-food', 54.8, 32.3],
  ['stall-wool', 59, 32.4],
  ['stall-toys', 72.2, 32.3],
  ['food-truck', 76.8, 32.1],
  ['cafe-table', 58.9, 23.8],
  ['bench', 72.5, 23.6],
  ['fire-bowl', 62.6, 33.6],
  ['fire-bowl', 69, 33.6],
  ['string-lights', 56.8, 27.05, { lift: 21 }],
  ['string-lights', 60.8, 27.05, { lift: 21 }],
  ['string-lights', 70.8, 27.05, { lift: 21 }],
  ['string-lights', 74.8, 27.05, { lift: 21 }],
  ['flag', 53, 27.4],
  ['flag', 78.6, 27.4],
  ['clock-post', 64, 35.2],
  ['signpost', 67.6, 35.6],
  ['phone-booth', 77, 35.5],
  ['mailbox', 61.4, 35.2],
  ['tram-stop', 73.4, 35.9],
  ['planter', 61.1, 23.2],
  ['planter', 70.6, 23.2],

  // Along the main street, north side.
  ['cafe', 48.5, 33.6],
  ['bakery', 42.6, 33.6],
  ['school', 32.4, 33.6],
  ['fire-station', 23.4, 33.6],
  ['apartments', 13.2, 33.6],
  ['grocery', 116.2, 33.6],
  ['noodle-bar', 83, 33.6],
  ['arcade', 88.4, 33.6],
  ['concert-hall', 99, 33.6],
  ['car-parked', 105.8, 34.9],
  ['car-parked', 108, 34.9, { coat: 2 }],
  ['car-parked', 110.2, 34.9, { coat: 1 }],
  ['hydrant', 20.7, 34.4],
  ['bin', 70.2, 35.7],
  ['cafe-table', 48.4, 34.9],
  ['bus-sign', 8.6, 42.6],
  ['mailbox', 37.5, 34.9],
  ['snow-fort', 58.4, 46.4],
  ['swing', 29.8, 27],
  ['slide', 34.4, 27.2],

  // Houses in the north-west.
  ['house-blue', 4.3, 22],
  ['cabin-red', 24.2, 22.2],
  ['house-mint', 17.5, 22.4],
  ['tiny-house', 32.1, 22.2],
  ['house-yellow', 10.8, 22],
  ['house-white', 37.7, 22],
  ['row-houses', 46.1, 22.4],
  ['garage', 33.4, 13.6],
  ['cabin-red', 4, 29.6, { coat: 1 }],
  ['greenhouse', 24.6, 27.3],
  ['shed', 43.6, 26.8],
  ['dog-house', 7.9, 30],
  ['treehouse', 50.3, 17.5],
  ['snowman', 31.6, 16.4],
  ['snowman', 49.4, 27.2],
  ['bird-table', 21.7, 26.7],
  ['firewood', 116.8, 60.8],
  ['firewood', 46.2, 26.6],
  ['sled', 19, 15.4],
  ['bike', 64.4, 51.8],
  ['mailbox', 7.3, 22.4],

  // South of the street, shops that look at the harbor.
  ['bookshop', 39.4, 52],
  ['flower-shop', 45.2, 52],
  ['pharmacy', 50.6, 52],
  ['bike-shop', 56.4, 52],
  ['kiosk', 61.6, 52],
  ['harbor-office', 74, 52],
  ['post-office', 83.4, 50.6],
  ['cabin-red', 90, 50.6, { coat: 1 }],
  ['tiny-house', 31, 50, { coat: 7 }],
  ['cabin-red', 25, 49.8, { coat: 2 }],
  ['house-blue', 18.4, 49.8, { coat: 5 }],
  ['sauna', 7, 46.8],

  // The harbor.
  ['fish-hall', 29, 57.4],
  ['boat-house', 19.4, 56.7],
  ['warehouse', 83, 58.8],
  ['crane', 88, 64.6],
  ['containers', 81, 63.6],
  ['containers', 90.8, 58.6, { flip: true }],
  ['container-open', 74.6, 58],
  ['forklift', 72, 58.4],
  ['fish-kiosk', 62, 57.6],
  ['crate-stack', 53.2, 56.9],
  ['crate', 55.4, 57.7],
  ['barrel-stack', 57.3, 56.6],
  ['barrel', 70.6, 56.8],
  ['pallet', 70.6, 59.2],
  ['net-rack', 45.2, 57.3],
  ['lobster-pots', 33.4, 59.4],
  ['fish-rack', 41, 57],
  ['fish-crates', 36.2, 58],
  ['rope-coil', 68, 69.4],
  ['anchor', 50.6, 57.4],
  ['bollard', 26, 59.7],
  ['bollard', 39, 59.7],
  ['bollard', 52, 59.7],
  ['bollard', 58, 59.7],
  ['bollard', 64, 59.7],
  ['bollard', 75.6, 59.7],
  ['bollard', 83.4, 64.7],
  ['life-ring', 66.4, 63],
  ['fuel-pump', 67.8, 66.6],
  ['beacon', 67.6, 73.6],
  ['beacon', 48.6, 71.6],
  ['lighthouse', 14.6, 68.4],
  ['trawler', 40.4, 63.2],
  ['tug', 53.4, 63.8],
  ['fishing-boat', 73.2, 63.6],
  ['container-ship', 85.4, 69],
  ['sailboat', 61.8, 64],
  ['motorboat', 31, 62.4],
  ['rowboat', 23.4, 60.6],
  ['rowboat', 9.4, 72.6, { flip: true }],
  ['submarine', 57.6, 70.6],
  ['buoy', 25.2, 65.6],
  ['buoy', 73.4, 75.2],
  ['buoy', 97, 71],
  ['iceberg-large', 6, 80.4],
  ['iceberg-mid', 44.4, 80.5],
  ['iceberg-arch', 102, 74],
  ['iceberg-large', 113.6, 80.4],
  ['iceberg-mid', 2, 57],
  ['floe-large', 22, 79.6, { flat: true }],
  ['floe-large', 27.4, 80.6, { flat: true }],
  ['floe-large', 108.6, 69.4, { flat: true }],
  ['floe-small', 104.6, 67, { flat: true }],
  ['floe-small', 112.6, 71.6, { flat: true }],
  ['floe-large', 4.2, 73.6, { flat: true }],

  // The pond.
  ['hockey-goal', 100.6, 49],
  ['hockey-goal', 111.6, 49, { flip: true }],
  ['kiosk', 118.4, 45.4, { coat: 1 }],
  ['bench', 97.6, 45.4],
  ['fire-bowl', 100.2, 45.7],

  // The research station.
  ['command-module', 101.8, 8.6],
  ['lab-module', 92.4, 8.4],
  ['lab-module', 111.6, 8.4, { flip: true }],
  ['habitat-dome', 119, 8.8],
  ['greenhouse-dome', 93, 15],
  ['observatory', 125, 14.4],
  ['radar-dish', 86.6, 9],
  ['radome', 108, 16.8],
  ['antenna-mast', 106.6, 8],
  ['wind-turbine', 81.7, 16],
  ['wind-turbine', 77.6, 10],
  ['solar-panel', 111.6, 13],
  ['solar-panel', 114.8, 13],
  ['solar-panel', 111.6, 15.4],
  ['solar-panel', 114.8, 15.4],
  ['helipad', 119.4, 15.6, { flat: true }],
  ['generator', 97.8, 14.6],
  ['supply-sled', 104.7, 17.2],
  ['drill-rig', 87.2, 15.7],
  ['weather-station', 89.8, 12.6],
  ['weather-balloon', 96.7, 8.6],
  ['windsock', 117.2, 12],
  ['sat-dish', 104.6, 14.6],
  ['rover', 108.4, 10.8],
  ['hangar', 114.4, 24.6],
  ['ski-plane', 108.4, 28.8],
  ['fuel-tanks', 122.6, 28.4],
  ['tent-orange', 113, 56.2],
  ['tent-dome', 117.4, 57.6],
  ['igloo', 109.4, 58.4],
  ['campfire', 114.8, 58.8],
  ['supply-sled', 121.4, 60.4],
  ['cliff-stairs', 102, 20.4],

  // The slope.
  ['ski-hut', 4.8, 8],
  ['cable-station', 26.4, 14.6, { flip: true }],
  ['cable-pylon', 17.4, 10.6],
  ['ski-rack', 9.6, 8.5],
  ['slope-gate', 14.4, 7.1],
  ['slope-gate', 13.4, 10.2],
  ['slope-gate', 14.4, 13.3],
  // The tram leaves the town through the rock on both sides.
  ['tunnel', 2, 37],
  ['tunnel', 126, 37, { flip: true }],
];

/** Lamps along the ways, the same distance apart. */
const LAMPS: Row[] = [
  ...[8.4, 17.2, 28, 36.4, 44.8, 80.6, 86, 94, 103.4, 112.6, 120].map((x): Row => ['street-lamp', x, 35.9]),
  ...[5, 13, 21, 29, 37.6, 46, 54, 62, 72, 81, 90, 99, 108, 116, 125].map((x): Row => ['street-lamp', x, 44]),
  ...[37, 43, 48, 53.4, 59, 64.6, 71].map((x): Row => ['lamp-double', x, 54.8]),
  ...[54.8, 62.8, 68.8, 76.8].map((x): Row => ['lamp-double', x, 27]),
  ...[7.6, 13.9, 20.6, 27.3, 34.2, 41.2, 50].map((x): Row => ['street-lamp', x, 24.8]),
  ['street-lamp', 49.5, 62.8],
  ['street-lamp', 47.5, 68.2],
  // The street down to the harbor, and the way up to the station.
  ['street-lamp', 70.6, 49],
  ['street-lamp', 84, 27.4],
  ['street-lamp', 91.4, 27.2],
  ['street-lamp', 100.4, 23.6],
  ['street-lamp', 21.6, 50],
  ['street-lamp', 28.4, 50],
  ['street-lamp', 66.4, 69.6],
  ['street-lamp', 96.6, 50.8],
  ['street-lamp', 115.4, 51.6],
  ['street-lamp', 95, 11.2],
  ['street-lamp', 104.4, 11.2],
  ['street-lamp', 113.2, 11.2],
];

export const PLACES: Place[] = [...BUILT, ...LAMPS].map(([key, x, y, more]) => ({ key, x, y, ...more }));

/** Woods and stones where nothing else is: thick at the edges, loose between the houses. */
export function wild(size: (place: Place) => readonly [width: number, depth: number] | null): Place[] {
  const taken = new Uint8Array(COLUMNS * ROWS);
  const block = (x0: number, y0: number, x1: number, y1: number) => {
    for (let y = Math.max(0, Math.floor(y0)); y <= Math.min(ROWS - 1, y1); y++)
      for (let x = Math.max(0, Math.floor(x0)); x <= Math.min(COLUMNS - 1, x1); x++) taken[y * COLUMNS + x] = 1;
  };
  for (const place of PLACES) {
    const covered = size(place);
    if (!covered) continue;
    const { x, y } = place;
    const half = covered[0] / 2 / TILE;
    // Room to the sides, behind, and more in front, where a crown would hide the door.
    block(x - half - 0.8, y - covered[1] / TILE - 0.6, x + half + 0.8, y + 3.4);
  }
  // The slope, the pond and the way of the sled dogs stay open.
  block(10, 0, 22, 16);
  block(95, 42, 117, 55);
  block(26, 9, 79, 15);
  // Nothing grows out of the roofs of the shops at the harbor.
  block(36, 46, 64, 51);
  block(71, 45, 77, 51);
  block(80, 44, 93, 50);
  // The rock of the puffins.
  block(24, 71, 32, 77);
  // The island of the polar bears.
  block(114, 68, 127, 76);
  // The way to the boat of the lighthouse.
  block(8, 68, 22, 72);
  // The sheep and the hole of the ice bather, down to the water.
  block(8, 43, 17, 53);
  // The camp and the lonely shore below it.
  block(106, 54, 123, 61);
  block(110, 61, 125, 66);
  // The meadow of the reindeer.
  block(80, 17, 92, 24);
  // The apron of the hangar.
  block(104, 22, 124, 30);
  const free = (x: number, y: number) =>
    !blocked(x, y) &&
    !taken[y * COLUMNS + x] &&
    !TERRAINS.slice(3).some(terrain => has(terrain, x, y) || has(terrain, x, y - 1) || has(terrain, x, y + 1)) &&
    !has('quay', x, y) &&
    !blocked(x, y + 1) &&
    !blocked(x - 1, y) &&
    !blocked(x + 1, y) &&
    !fenced(x, y - 1);
  const found: Place[] = [];
  for (let y = 2; y < ROWS; y++)
    for (let x = 1; x < COLUMNS - 1; x++) {
      if (!free(x, y)) continue;
      const wood = smooth(x / 7 + 30, 41) * 0.5 + smooth(y / 6 + 9 + x / 23, 42) * 0.5;
      const edge = y < 17 || x > 104 || (x < 34 && y > 43) || (x > 80 && y < 32) || (x < 8 && y > 28);
      const roll = dice(x, y, 77);
      const share = edge ? 0.08 + wood * 0.4 : 0.02 + wood * 0.1;
      if (roll > share) {
        if (dice(x, y, 78) < 0.045)
          found.push({
            key: ['dry-grass', 'bush', 'rock-small', 'snow-drift', 'dry-grass', 'stump', 'bush-berries', 'rock-mid'][
              Math.floor(dice(x, y, 79) * 8)
            ],
            x: x + 0.5,
            y: y + 0.6 + dice(x, y, 80) * 0.4,
            flip: dice(x, y, 81) > 0.5,
          });
        continue;
      }
      const kind = dice(x, y, 82);
      const key = edge
        ? kind < 0.34
          ? 'fir-tall'
          : kind < 0.6
            ? 'fir-mid'
            : kind < 0.74
              ? 'fir-pair'
              : kind < 0.86
                ? 'fir-young'
                : kind < 0.92
                  ? 'birch'
                  : kind < 0.96
                    ? 'rock-large'
                    : 'fallen-log'
        : kind < 0.22
          ? 'fir-mid'
          : kind < 0.4
            ? 'birch'
            : kind < 0.55
              ? 'rowan'
              : kind < 0.72
                ? 'fir-young'
                : kind < 0.88
                  ? 'birch-young'
                  : 'fir-tall';
      const wide = key === 'fir-pair' || key === 'rock-large' || key === 'fallen-log' ? 2 : 1;
      // Broad things must not reach over a path beside them.
      if (wide > 1 && ![-2, -1, 1, 2].every(aside => free(x + aside, y))) continue;
      const tree = { key, x: x + 0.5 + (dice(x, y, 83) - 0.5) * 0.7, y: y + 0.5 + dice(x, y, 84) * 0.45 };
      found.push({ ...tree, flip: dice(x, y, 85) > 0.5 });
      block(x - wide, y, x + wide, y + (edge ? 0 : 1));
    }
  return found;
}

/** The two cables of the cable car in pixels, from the wheel of its station over the pylon up the mountain. */
export const CABLES = {
  near: [
    [361, 166],
    [278, 77],
    [160, -60],
  ],
  far: [
    [361, 154],
    [278, 65],
    [160, -72],
  ],
} as const;

/** The parts of the town the page can take you to: the middle of the view in tiles. */
export const SIGHTS = {
  square: [65.8, 24.4],
  harbor: [54, 58],
  lighthouse: [16, 67],
  houses: [24, 24.6],
  slope: [15, 9],
  station: [105.5, 9.4],
  pond: [105, 48.4],
} as const;
export type Sight = keyof typeof SIGHTS;
