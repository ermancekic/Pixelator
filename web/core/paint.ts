// Pure drawing helpers the operations share: dither patterns, dithered gradients and curves. The Rust engine keeps the
// same code in crates/engine/src/paint.rs; both compute the same pixels.

/** A dither pattern aligned to the canvas: the primary color where it applies, the secondary color (or nothing) elsewhere. */
export type Pattern = 'solid' | 'checker' | 'bayer-12' | 'bayer-25' | 'bayer-75' | 'lines-h' | 'lines-v' | 'diagonal';
export const PATTERN_IDS: Pattern[] = ['solid', 'checker', 'bayer-12', 'bayer-25', 'bayer-75', 'lines-h', 'lines-v', 'diagonal'];

/** Ordered 4×4 Bayer thresholds 0..15. */
export const BAYER = [[0, 8, 2, 10], [12, 4, 14, 6], [3, 11, 1, 9], [15, 7, 13, 5]];
const bayer = (x: number, y: number) => BAYER[y & 3][x & 3];

/** Whether the pattern paints the primary color at a canvas position. */
export function patternAt(pattern: Pattern, x: number, y: number): boolean {
  switch (pattern) {
    case 'checker': return (x + y) % 2 === 0;
    case 'bayer-12': return bayer(x, y) < 2;
    case 'bayer-25': return bayer(x, y) < 4;
    case 'bayer-75': return bayer(x, y) < 12;
    case 'lines-h': return y % 2 === 0;
    case 'lines-v': return x % 2 === 0;
    case 'diagonal': return (x + y) % 4 === 0;
    default: return true;
  }
}

/** Where a gradient runs: down goes from the top edge to the bottom edge, and so on. */
export type Direction = 'down' | 'up' | 'right' | 'left';

/**
 * The position of a color in a gradient of `count` colors over `length` pixels, at `position` (0-based). Without dithering
 * every pixel takes the nearest color, which gives even bands; with it, a 4×4 Bayer threshold at the canvas position
 * (x, y) mixes neighboring colors. Integer arithmetic, so both engines agree exactly.
 */
export function gradientStep(position: number, length: number, count: number, dither: boolean, x: number, y: number): number {
  if (length <= 1 || count <= 1) return 0;
  const span = length - 1;
  const scaled = position * (count - 1);
  const index = Math.floor(scaled / span);
  const rest = scaled - index * span;
  const next = dither ? rest * 16 > bayer(x, y) * span : rest * 2 >= span;
  return Math.min(index + (next ? 1 : 0), count - 1);
}

/** A Bresenham line from (x1, y1) to (x2, y2), both end points included. */
export function linePoints(x1: number, y1: number, x2: number, y2: number): [number, number][] {
  const dx = Math.abs(x2 - x1); const dy = -Math.abs(y2 - y1);
  const sx = x1 < x2 ? 1 : -1; const sy = y1 < y2 ? 1 : -1;
  let error = dx + dy;
  const out: [number, number][] = [];
  for (;;) {
    out.push([x1, y1]);
    if (x1 === x2 && y1 === y2) return out;
    const twice = 2 * error;
    if (twice >= dy) { error += dy; x1 += sx; }
    if (twice <= dx) { error += dx; y1 += sy; }
  }
}

/**
 * A 1 px quadratic (three points) or cubic (four points) Bézier curve from the first to the last point; the middle points
 * pull the curve without lying on it. The path is connected and pixel-perfect: no L-shaped corners.
 */
export function curvePoints(points: [number, number][]): [number, number][] {
  let length = 0;
  for (let i = 1; i < points.length; i++) length += Math.max(Math.abs(points[i][0] - points[i - 1][0]), Math.abs(points[i][1] - points[i - 1][1]));
  const steps = Math.max(length * 4, 1);
  const at = (t: number): [number, number] => {
    const u = 1 - t;
    let x: number; let y: number;
    if (points.length === 3) {
      const [a, b, c] = points;
      x = u * u * a[0] + 2 * u * t * b[0] + t * t * c[0];
      y = u * u * a[1] + 2 * u * t * b[1] + t * t * c[1];
    } else {
      const [a, b, c, d] = points;
      x = u * u * u * a[0] + 3 * u * u * t * b[0] + 3 * u * t * t * c[0] + t * t * t * d[0];
      y = u * u * u * a[1] + 3 * u * u * t * b[1] + 3 * u * t * t * c[1] + t * t * t * d[1];
    }
    return [Math.floor(x + 0.5), Math.floor(y + 0.5)];
  };
  const path: [number, number][] = [];
  for (let step = 0; step <= steps; step++) {
    const point = at(step / steps); const last = path.at(-1);
    if (!last) { path.push(point); continue; }
    if (last[0] === point[0] && last[1] === point[1]) continue;
    // Samples are about a pixel apart; a line bridges the rare larger jump so the path stays connected.
    path.push(...linePoints(last[0], last[1], point[0], point[1]).slice(1));
  }
  const out: [number, number][] = [];
  for (const point of path) {
    if (out.length >= 2) {
      const a = out[out.length - 2]; const b = out[out.length - 1];
      // b is an L-shaped corner when a and the next point touch diagonally around it.
      if ((a[0] === b[0] || a[1] === b[1]) && (b[0] === point[0] || b[1] === point[1]) && Math.abs(a[0] - point[0]) === 1 && Math.abs(a[1] - point[1]) === 1) out.pop();
    }
    out.push(point);
  }
  return out;
}
