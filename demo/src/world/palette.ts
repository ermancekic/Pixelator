import type { ColorRamp } from '../../../web/core/types';

/** The locked project palette of the town: index 0 is transparent, every asset of the pack uses the same 32 colors. */
const COLORS = [
  ['', '#00000000'],
  ['ink', '#191a33'],
  ['night', '#2b3260'],
  ['slate', '#4a5b90'],
  ['shadow', '#86a0d2'],
  ['shade', '#bccfee'],
  ['snow', '#e4eefb'],
  ['white', '#ffffff'],
  ['deep', '#13325a'],
  ['sea', '#1c5c88'],
  ['shoal', '#3796b8'],
  ['ice', '#98dfe8'],
  ['wine', '#571d3b'],
  ['red', '#a83040'],
  ['vermilion', '#e4593f'],
  ['salmon', '#f79c7c'],
  ['umber', '#87452b'],
  ['amber', '#df8d31'],
  ['yellow', '#f9cd57'],
  ['pine', '#123940'],
  ['fir', '#236a5a'],
  ['moss', '#58a062'],
  ['lichen', '#b1d68c'],
  ['bark', '#3a2839'],
  ['wood', '#734a41'],
  ['timber', '#b37a58'],
  ['tan', '#dfa683'],
  ['cream', '#f9e1c0'],
  ['stone', '#545870'],
  ['pebble', '#9095a9'],
  ['violet', '#7a579f'],
  ['dim', '#ffb04a'],
  ['glow', '#ffeaa6'],
] as const;

export const HARBOR: string[] = COLORS.map(([, hex]) => hex);
export const HARBOR_NAMES: string[] = COLORS.map(([name]) => name);
const ramp = (name: string, ...colors: (typeof COLORS)[number][0][]): ColorRamp => ({
  name,
  indices: colors.map(color => HARBOR_NAMES.indexOf(color)),
});
export const HARBOR_RAMPS: ColorRamp[] = [
  ramp('snow', 'ink', 'night', 'slate', 'shadow', 'shade', 'snow', 'white'),
  ramp('sea', 'ink', 'deep', 'sea', 'shoal', 'ice', 'white'),
  ramp('red', 'ink', 'wine', 'red', 'vermilion', 'salmon', 'cream'),
  ramp('gold', 'wine', 'umber', 'amber', 'yellow', 'glow'),
  ramp('green', 'ink', 'pine', 'fir', 'moss', 'lichen'),
  ramp('wood', 'ink', 'bark', 'wood', 'timber', 'tan', 'cream'),
  ramp('stone', 'ink', 'stone', 'pebble', 'shade'),
  ramp('violet', 'night', 'violet', 'shadow'),
  ramp('light', 'umber', 'dim', 'glow', 'white'),
];

/** The two colors that are light: window glass by day, lit by night. */
export const DIM = HARBOR_NAMES.indexOf('dim');
export const GLOW = HARBOR_NAMES.indexOf('glow');
/** What the two look like while the light is off. */
export const GLASS = { [DIM]: '#4d7299', [GLOW]: '#7fa9cc' };
