import { PAINTS, PAINT_SHADES, PALETTE } from '../art/palette';

/** Rows of the palette texture: one asset, many looks, no extra pixels. */
export const ROW = {
  paint: 0,
  hero: 5,
  slime: 10,
  bossPainted: 15,
  gold: 16,
  ink: 17,
  rose: 18,
  cyan: 19,
  steel: 20,
  deep: 21,
  locked: 23,
} as const;
export type HeroColors = { shell: string; boots: string; screen: string; eyes: string };
export const HERO_DEFAULT: HeroColors = {
  shell: PALETTE[29],
  boots: PALETTE[13],
  screen: PALETTE[22],
  eyes: PALETTE[25],
};

const SLIMES = [
  [22, 23, 24, 25, 26],
  [7, 8, 9, 10, 11],
  [12, 13, 14, 15, 16],
  [17, 18, 19, 20, 21],
  [2, 3, 4, 5, 6],
];
/** Rosy cheeks, darker on the rose slime, where they would vanish. */
const CHEEKS = [9, 8, 9, 9, 9];
const swap = (from: readonly number[], to: readonly (number | string)[], row = [...PALETTE]) => {
  from.forEach((index, at) => {
    const color = to[at];
    row[index] = typeof color === 'string' ? color : PALETTE[color];
  });
  return row;
};
const mix = (a: string, b: string, share: number) =>
  '#' +
  [1, 3, 5]
    .map(at =>
      Math.round(parseInt(a.slice(at, at + 2), 16) * (1 - share) + parseInt(b.slice(at, at + 2), 16) * share)
        .toString(16)
        .padStart(2, '0'),
    )
    .join('');

/** Dark to light shades around one chosen color, pulled toward plum and cream like the hand-made ramps. */
const shades = (color: string, steps: number[]) =>
  steps.map(step => (step < 0 ? mix(color, '#241338', -step) : mix(color, '#fffaf0', step)));

export function palettes(hero: HeroColors): string[][] {
  const base = (['shell', 'boots', 'screen', 'eyes'] as const).reduce(
    (row, part) => {
      if (hero[part] === HERO_DEFAULT[part]) return row;
      if (part === 'shell') return swap([27, 28, 29, 30, 31], shades(hero.shell, [-0.62, -0.32, 0, 0.42, 0.82]), row);
      if (part === 'boots') return swap([12, 13, 14], shades(hero.boots, [-0.4, 0, 0.35]), row);
      if (part === 'screen') return swap([22, 23], shades(hero.screen, [0, 0.22]), row);
      return swap([25, 26], shades(hero.eyes, [0, 0.55]), row);
    },
    [...PALETTE],
  );
  const rows: string[][] = [];
  for (const paint of PAINTS) rows.push(swap([7, ...PAINT_SHADES], [paint.dark, ...paint.shades]));
  for (const paint of PAINTS) rows.push(swap(PAINT_SHADES, paint.shades, [...base]));
  SLIMES.forEach((slime, index) => rows.push(swap([...SLIMES[0], 9], [...slime, CHEEKS[index]])));
  rows.push(swap([7, 8, 9, 10, 11, 22, 23, 24, 29, 30, 31], [17, 18, 19, 20, 21, 12, 13, 14, 24, 25, 16]));
  for (const color of [15, 1, 9, 25, 29]) rows.push(swap([31], [color]));
  // Earth sinks into shadow the further it lies below the grass.
  rows.push(
    swap(
      [3, 4, 5],
      [mix(PALETTE[3], PALETTE[2], 0.4), mix(PALETTE[4], PALETTE[3], 0.6), mix(PALETTE[5], PALETTE[4], 0.6)],
    ),
  );
  rows.push(swap([3, 4, 5], [mix(PALETTE[3], PALETTE[2], 0.8), mix(PALETTE[3], PALETTE[2], 0.45), PALETTE[3]]));
  rows.push(swap([9, 22, 23, 24, 25, 26, 31], [27, 27, 27, 28, 28, 29, 29]));
  return rows;
}
