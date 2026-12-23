import { linePoints } from '../paint.js';
import type { Rect, ShapeOperation } from '../types.js';
import { inside } from './checks.js';

/**
 * Visits every cell a shape covers, on the canvas or beyond it. A polygon visits its inside first and then its edges, so
 * some of its cells come twice.
 */
export function visitShape(shape: ShapeOperation, visit: (x: number, y: number) => void): void {
  if (shape.op === 'line') {
    for (const [x, y] of linePoints(shape.x1, shape.y1, shape.x2, shape.y2)) visit(x, y);
    return;
  }
  const filled = shape.filled !== false;
  if (shape.op === 'polygon') {
    const { points } = shape;
    if (filled) visitInside(points, visit);
    points.forEach(([x, y], i) => {
      const next = points[(i + 1) % points.length];
      for (const [px, py] of linePoints(x, y, next[0], next[1])) visit(px, py);
    });
    return;
  }
  const { x: left, y: top, width, height } = shape;
  const covers =
    shape.op === 'rect'
      ? (x: number, y: number) => x >= 0 && y >= 0 && x < width && y < height
      : (x: number, y: number) => {
          const dx = 2 * x + 1 - width;
          const dy = 2 * y + 1 - height;
          return dx * dx * height * height + dy * dy * width * width <= width * width * height * height;
        };
  for (let y = 0; y < height; y++)
    for (let x = 0; x < width; x++)
      if (covers(x, y) && (filled || !covers(x - 1, y) || !covers(x + 1, y) || !covers(x, y - 1) || !covers(x, y + 1)))
        visit(left + x, top + y);
}

/** Cells whose center lies inside a polygon by the even-odd rule. */
function visitInside(points: [number, number][], visit: (x: number, y: number) => void): void {
  const xs = points.map(point => point[0]);
  const ys = points.map(point => point[1]);
  const left = Math.min(...xs);
  const right = Math.max(...xs);
  const bottom = Math.max(...ys);
  for (let y = Math.min(...ys); y <= bottom; y++)
    for (let x = left; x <= right; x++) {
      let selected = false;
      for (let i = 0, j = points.length - 1; i < points.length; j = i++) {
        const [xi, yi] = points[i];
        const [xj, yj] = points[j];
        if (yi > y + 0.5 !== yj > y + 0.5 && x + 0.5 < ((xj - xi) * (y + 0.5 - yi)) / (yj - yi) + xi)
          selected = !selected;
      }
      if (selected) visit(x, y);
    }
}

/**
 * Where a fill from (x, y) reaches, as one flag per canvas cell: the 4-connected pixels of the start's index, or with
 * contiguous false every pixel of that index, inside area (default the canvas) and where writable allows. Pixels outside
 * either bound stop the flood. A start outside them reaches nothing.
 */
export function fillRegion(
  indices: ArrayLike<number>,
  width: number,
  height: number,
  x: number,
  y: number,
  {
    contiguous = true,
    area = { x: 0, y: 0, width, height },
    writable,
  }: { contiguous?: boolean; area?: Rect; writable?: (x: number, y: number) => boolean } = {},
): Uint8Array {
  const region = new Uint8Array(width * height);
  const from = indices[y * width + x];
  const reaches = (px: number, py: number) => indices[py * width + px] === from && (!writable || writable(px, py));
  if (!inside(area, x, y) || !reaches(x, y)) return region;
  if (!contiguous) {
    for (let py = area.y; py < area.y + area.height; py++)
      for (let px = area.x; px < area.x + area.width; px++) if (reaches(px, py)) region[py * width + px] = 1;
    return region;
  }
  const queue = [y * width + x];
  region[queue[0]] = 1;
  const visit = (px: number, py: number) => {
    const position = py * width + px;
    if (region[position] || !reaches(px, py)) return;
    region[position] = 1;
    queue.push(position);
  };
  for (let i = 0; i < queue.length; i++) {
    const px = queue[i] % width;
    const py = Math.floor(queue[i] / width);
    if (px > area.x) visit(px - 1, py);
    if (px + 1 < area.x + area.width) visit(px + 1, py);
    if (py > area.y) visit(px, py - 1);
    if (py + 1 < area.y + area.height) visit(px, py + 1);
  }
  return region;
}
