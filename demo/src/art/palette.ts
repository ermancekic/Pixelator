import type { ColorRamp } from '../../../web/core/types';

/** The locked project palette of "Paint It Back": index 0 is transparent, every asset uses the same 32 colors. */
export const PALETTE = ['#00000000', '#16101f', '#2a1a40', '#46296b', '#6d3f9c', '#a45bc4', '#d9a0ec', '#5c1f4a', '#a82a68',
  '#e8487f', '#ff8fa8', '#ffcdc9', '#8c3a2e', '#d9602f', '#ff9a3d', '#ffc94f', '#fff0a8', '#123f45', '#1a6b5c',
  '#2ea35f', '#7ed04f', '#d2f07a', '#1c2a5e', '#2b56ab', '#3a93e0', '#5fd4f0', '#c2f5f4', '#3b3f5c', '#656c8f',
  '#98a2c0', '#cdd5e4', '#ffffff', '#c98a5a'];

export const PALETTE_NAMES = ['', 'ink', 'night plum', 'plum', 'violet', 'orchid', 'lilac', 'wine', 'magenta', 'rose', 'pink', 'blush',
  'rust', 'ember', 'amber', 'gold', 'cream', 'pine', 'teal', 'leaf', 'lime', 'spring', 'navy', 'blue', 'azure',
  'cyan', 'ice', 'slate dark', 'slate', 'steel', 'silver', 'white', 'tan'];

export const RAMPS: ColorRamp[] = [
  { name: 'violet earth', indices: [1, 2, 3, 4, 5, 6] },
  { name: 'rose', indices: [1, 7, 8, 9, 10, 11, 31] },
  { name: 'fire', indices: [7, 12, 13, 14, 15, 16] },
  { name: 'foliage', indices: [2, 17, 18, 19, 20, 21, 16] },
  { name: 'water', indices: [1, 22, 23, 24, 25, 26, 31] },
  { name: 'metal', indices: [1, 27, 28, 29, 30, 31] },
  { name: 'wood', indices: [7, 12, 32, 15] },
];

/** The three shades every piece of wet paint is drawn with (dark, base, light); the game swaps them for other colors. */
export const PAINT_SHADES = [8, 9, 10] as const;
export const PAINTS = [
  { name: 'rose', dark: 7, shades: [8, 9, 10] },
  { name: 'gold', dark: 12, shades: [13, 15, 16] },
  { name: 'lime', dark: 18, shades: [19, 20, 21] },
  { name: 'cyan', dark: 22, shades: [23, 25, 26] },
  { name: 'orchid', dark: 3, shades: [4, 5, 6] },
] as const;
