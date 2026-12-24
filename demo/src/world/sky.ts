import type { Sky } from './renderer';

type Moment = [
  hour: number,
  ambient: [number, number, number],
  sun: [number, number, number],
  /** How far lamps and windows are on. */
  lamps: number,
  aurora: number,
  lean: [number, number],
];
/** The light of a winter day in the north; between two moments it blends. */
const DAY: Moment[] = [
  [0, [0.17, 0.23, 0.48], [0.05, 0.07, 0.12], 1, 1, [0.5, 0.3]],
  [5, [0.17, 0.23, 0.48], [0.05, 0.07, 0.12], 1, 0.9, [0.5, 0.3]],
  [7.2, [0.31, 0.33, 0.6], [0.08, 0.05, 0.08], 1, 0.15, [1.5, 0.1]],
  [8.6, [0.58, 0.55, 0.76], [0.56, 0.31, 0.18], 0.4, 0, [1.4, 0.13]],
  [10.2, [0.73, 0.79, 0.94], [0.34, 0.27, 0.13], 0, 0, [0.9, 0.22]],
  [13, [0.77, 0.83, 0.96], [0.29, 0.23, 0.1], 0, 0, [0.6, 0.3]],
  [15.4, [0.71, 0.76, 0.9], [0.38, 0.26, 0.1], 0, 0, [0.9, 0.22]],
  [17, [0.57, 0.54, 0.75], [0.6, 0.34, 0.14], 0.55, 0, [1.5, 0.13]],
  [18.4, [0.37, 0.34, 0.63], [0.18, 0.08, 0.1], 1, 0.1, [1.5, 0.1]],
  [20.2, [0.2, 0.26, 0.52], [0.05, 0.06, 0.11], 1, 0.7, [0.5, 0.3]],
  [22, [0.17, 0.23, 0.48], [0.05, 0.07, 0.12], 1, 1, [0.5, 0.3]],
  [24, [0.17, 0.23, 0.48], [0.05, 0.07, 0.12], 1, 1, [0.5, 0.3]],
];

const blend = (a: number, b: number, share: number) => a + (b - a) * share;
const blendAll = <T extends number[]>(a: T, b: T, share: number) =>
  a.map((value, at) => blend(value, b[at], share)) as T;

/** Light, shadow and northern lights at an hour from 0 to 24. */
export function skyAt(hour: number, snow: number, wind: number): Sky & { lamps: number } {
  const next = Math.max(
    1,
    DAY.findIndex(([at]) => at > hour),
  );
  const [from, to] = [DAY[next - 1], DAY[next]];
  const share = Math.max(0, Math.min(1, (hour - from[0]) / (to[0] - from[0])));
  const lamps = blend(from[3], to[3], share);
  // Clouds that bring snow take the edge off the sun and hide the northern lights.
  const cover = Math.min(1, snow * 1.6);
  const sun = blendAll(from[2], to[2], share).map(value => value * (1 - cover * 0.75)) as [number, number, number];
  const ambient = blendAll(from[1], to[1], share).map((value, at) => value * (1 - cover * [0.05, 0.02, -0.02][at])) as [
    number,
    number,
    number,
  ];
  return {
    ambient,
    sun,
    lamps,
    night: lamps,
    aurora: blend(from[4], to[4], share) * (1 - cover),
    snow,
    wind,
    lean: blendAll(from[5], to[5], share),
  };
}
