import type { Rect } from '../types.js';

// Turning pixel art by any angle without new colors, like crates/engine/src/rotation.rs, which explains the steps. Both
// count in whole numbers, so that they always pick the same pixel.
const UNIT = 65536;
const PARTS = 16;
const LEVELS = 2;
const FINE = 9;

/** The pixels of one area of a raster; around it nothing shows. */
interface Source {
  pixels: ArrayLike<number>;
  /** Width of the whole raster. */
  width: number;
  area: Rect;
}

/** A pixel of the source after refining it level times with Scale3x. */
function refined(source: Source, level: number, x: number, y: number): number {
  if (level === 0) {
    const { area, pixels, width } = source;
    const inside = x >= area.x && y >= area.y && x < area.x + area.width && y < area.y + area.height;
    return inside ? pixels[y * width + x] : 0;
  }
  const cx = Math.floor(x / 3);
  const cy = Math.floor(y / 3);
  const at = (dx: number, dy: number) => refined(source, level - 1, cx + dx, cy + dy);
  const own = at(0, 0);
  const column = x - cx * 3 - 1;
  const row = y - cy * 3 - 1;
  if (column === 0 && row === 0) return own;
  const [top, left, right, bottom] = [at(0, -1), at(-1, 0), at(1, 0), at(0, 1)];
  if (top === bottom || left === right) return own;
  const side = (dx: number) => (dx < 0 ? left : right);
  const end = (dy: number) => (dy < 0 ? top : bottom);
  if (column !== 0 && row !== 0) return side(column) === end(row) ? side(column) : own;
  const edge = row === 0 ? side(column) : end(row);
  const follows = [-1, 1].some(step => {
    const near = row === 0 ? end(step) : side(step);
    const far = row === 0 ? at(column, -step) : at(-step, row);
    return near === edge && far !== own;
  });
  return follows ? edge : own;
}

/** Every opaque pixel of the source turned clockwise around a pivot in canvas pixels, with its position, row by row. */
export function rotated(source: Source, degrees: number, pivot: [number, number]): [number, number, number][] {
  const radians = degrees * (Math.PI / 180);
  const sin = Math.round(Math.sin(radians) * UNIT);
  const cos = Math.round(Math.cos(radians) * UNIT);
  const [px, py] = pivot.map(value => Math.round(value * PARTS));
  const { x, y, width, height } = source.area;
  const corners = [
    [x, y],
    [x + width, y],
    [x, y + height],
    [x + width, y + height],
  ].map(([cornerX, cornerY]) => {
    const dx = cornerX * PARTS - px;
    const dy = cornerY * PARTS - py;
    return [px * UNIT + cos * dx - sin * dy, py * UNIT + sin * dx + cos * dy];
  });
  const pixel = PARTS * UNIT;
  const range = (axis: 0 | 1) => {
    const values = corners.map(corner => corner[axis]);
    return [Math.floor(Math.min(...values) / pixel), Math.floor(Math.max(...values) / pixel)];
  };
  const [left, right] = range(0);
  const [top, bottom] = range(1);
  const out: [number, number, number][] = [];
  for (let toY = top; toY <= bottom; toY++)
    for (let toX = left; toX <= right; toX++) {
      const dx = toX * PARTS + PARTS / 2 - px;
      const dy = toY * PARTS + PARTS / 2 - py;
      const fromX = px * UNIT + cos * dx + sin * dy;
      const fromY = py * UNIT - sin * dx + cos * dy;
      const value = refined(source, LEVELS, Math.floor((fromX * FINE) / pixel), Math.floor((fromY * FINE) / pixel));
      if (value !== 0) out.push([toX, toY, value]);
    }
  return out;
}
