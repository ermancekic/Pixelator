import { GLASS, HARBOR, HARBOR_NAMES } from './palette';

type Name = string;
const COATS: [from: Name[], to: Name[]][] = [
  [[], []],
  // Red paint turned blue, yellow, green and violet.
  [
    ['wine', 'red', 'vermilion', 'salmon'],
    ['deep', 'sea', 'shoal', 'ice'],
  ],
  [
    ['wine', 'red', 'vermilion', 'salmon'],
    ['umber', 'amber', 'yellow', 'cream'],
  ],
  [
    ['wine', 'red', 'vermilion', 'salmon'],
    ['pine', 'fir', 'moss', 'lichen'],
  ],
  [
    ['wine', 'red', 'vermilion', 'salmon'],
    ['night', 'violet', 'violet', 'shadow'],
  ],
  // Blue paint turned red and green.
  [
    ['deep', 'sea', 'shoal'],
    ['wine', 'red', 'vermilion'],
  ],
  [
    ['deep', 'sea', 'shoal'],
    ['pine', 'fir', 'moss'],
  ],
  // Violet paint turned green.
  [['violet'], ['fir']],
];

/** Rows of the palette texture: the pack's own colors, other coats of paint, and at the end unlit glass. */
export const coats = (): string[][] => [
  ...COATS.map(([from, to]) => {
    const row = [...HARBOR];
    from.forEach((name, at) => {
      row[HARBOR_NAMES.indexOf(name)] = HARBOR[HARBOR_NAMES.indexOf(to[at])];
    });
    return row;
  }),
  HARBOR.map((hex, index) => GLASS[index] ?? hex),
];
