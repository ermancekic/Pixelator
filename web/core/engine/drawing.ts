import { MAX_POLYGON_POINTS } from '../limits.js';
import { curvePoints, gradientStep } from '../paint.js';
import type { Direction } from '../paint.js';
import { rowIndex } from '../raster-text.js';
import type { ColorRamp, DrawingOperation } from '../types.js';
import { autotile } from './autotile.js';
import { fail, inside, integer, requireValue } from './checks.js';
import { compositeIndices } from './document.js';
import type { Edit } from './edit.js';
import { fillRegion, visitShape } from './regions.js';
import { rotated } from './rotation.js';

type Op = DrawingOperation['op'];
type Drawing<K extends Op> = Extract<DrawingOperation, { op: K }>;

const DIRECTIONS: Direction[] = ['down', 'up', 'right', 'left'];
/** The eight neighbors of a pixel: sides first (top, left, right, bottom), then corners. */
const NEIGHBORS = [
  [0, -1],
  [-1, 0],
  [1, 0],
  [0, 1],
  [-1, -1],
  [1, -1],
  [-1, 1],
  [1, 1],
];
const requireOption = (condition: unknown, message: string) => requireValue(condition, 'INVALID_OPERATION', message);
const optionalFlag = (value: unknown, name: string) =>
  requireOption(value === undefined || typeof value === 'boolean', `${name} must be boolean.`);
const optionalReference = (value: unknown, name: string) =>
  requireOption(
    value === undefined || value === 'layer' || value === 'composite',
    `${name} reference must be layer or composite.`,
  );
const optionalMode = (value: unknown, message: string) =>
  requireOption(value === undefined || value === 'over' || value === 'replace', message);

function pixels(edit: Edit, operation: Drawing<'pixels'>): void {
  const target = edit.target(operation);
  const { points } = operation;
  requireValue(
    Array.isArray(points) && points.length > 0,
    'INVALID_POINTS',
    'Pixel batches must contain at least one point.',
  );
  for (const point of points) {
    if (!Array.isArray(point) || point.length !== 3) fail('INVALID_POINTS', 'A pixel point must contain x, y, color.');
    edit.write(target, edit.coordinate(point[0]), edit.coordinate(point[1]), edit.color(point[2]));
  }
}

function patch(edit: Edit, operation: Drawing<'patch'>): void {
  const target = edit.target(operation);
  const area = edit.box(operation);
  const { pixels } = operation;
  requireValue(
    Array.isArray(pixels) && pixels.length === area.width * area.height,
    'INVALID_PATCH',
    `Patch needs ${area.width}×${area.height} = ${area.width * area.height} pixels, got ${Array.isArray(pixels) ? pixels.length : 'none'}.`,
  );
  for (let i = 0; i < pixels.length; i++)
    edit.write(target, area.x + (i % area.width), area.y + Math.floor(i / area.width), edit.color(pixels[i]));
}

function rows(edit: Edit, operation: Drawing<'rows'>): void {
  const target = edit.target(operation);
  const { rows, mode, encoding = 'char' } = operation;
  optionalMode(mode, 'Rows mode must be replace or over.');
  requireOption(encoding === 'char' || encoding === 'hex', 'Rows encoding must be char or hex.');
  const step = encoding === 'hex' ? 2 : 1;
  requireValue(
    Array.isArray(rows) && rows.length > 0 && typeof rows[0] === 'string' && rows[0].length > 0,
    'INVALID_ROWS',
    'Rows must be non-empty strings of equal length.',
  );
  const { length } = rows[0];
  const uneven = Array.from(rows).findIndex(row => typeof row !== 'string' || row.length !== length);
  if (uneven >= 0)
    fail(
      'INVALID_ROWS',
      `Rows must be strings of equal length: row ${uneven} has ${typeof rows[uneven] === 'string' ? rows[uneven].length : 'no'} characters, row 0 has ${length}.`,
    );
  requireValue(length % step === 0, 'INVALID_ROWS', `Hex rows need two characters per pixel; row 0 has ${length}.`);
  const area = edit.box(
    { x: operation.x, y: operation.y, width: length / step, height: rows.length },
    'The rows block',
  );
  for (let y = 0; y < area.height; y++)
    for (let x = 0; x < area.width; x++) {
      const symbol = rows[y].slice(x * step, x * step + step);
      const value = rowIndex(symbol, encoding);
      if (value < 0)
        fail(
          'INVALID_ROWS',
          `Unknown row symbol "${symbol}" in row ${y}, column ${x}. ${encoding === 'hex' ? 'Use .. or 00 for transparent and 01-ff for palette indices 1-255.' : 'Use . for transparent and 1-9, a-w for palette indices 1-32; higher indices need encoding hex.'}`,
        );
      if (mode === 'over' && value === 0) continue;
      edit.write(target, area.x + x, area.y + y, edit.color(value));
    }
}

function line(edit: Edit, operation: Drawing<'line'>): void {
  const target = edit.target(operation);
  const ends = [edit.point(operation.x1, operation.y1), edit.point(operation.x2, operation.y2)];
  const color = edit.color(operation.color);
  requireValue(
    edit.clip || ends.every(([x, y]) => inside(edit.canvas, x, y)),
    'OUT_OF_BOUNDS',
    'Line endpoints must be inside the canvas.',
  );
  visitShape(operation, (x, y) => edit.write(target, x, y, color));
}

function box(edit: Edit, operation: Drawing<'rect' | 'ellipse'>): void {
  const target = edit.target(operation);
  edit.box(operation);
  const ink = edit.ink(operation);
  optionalFlag(operation.filled, 'filled');
  visitShape(operation, (x, y) => edit.paint(target, x, y, ink));
}

function polygon(edit: Edit, operation: Drawing<'polygon'>): void {
  const target = edit.target(operation);
  const ink = edit.ink(operation);
  optionalFlag(operation.filled, 'filled');
  const { points } = operation;
  requireValue(
    Array.isArray(points) && points.length >= 3 && points.length <= MAX_POLYGON_POINTS,
    'INVALID_POINTS',
    `Polygons need 3..${MAX_POLYGON_POINTS} vertices.`,
  );
  for (const point of points) {
    if (!Array.isArray(point) || point.length !== 2) fail('INVALID_POINTS', 'A polygon vertex must contain x, y.');
    const [x, y] = edit.point(point[0], point[1]);
    requireValue(
      edit.clip || inside(edit.canvas, x, y),
      'OUT_OF_BOUNDS',
      'Polygon vertices must be inside the canvas.',
    );
  }
  visitShape(operation, (x, y) => edit.paint(target, x, y, ink));
}

/** Control points may lie off the canvas; the curve's pixels may not unless clipped. */
function curve(edit: Edit, operation: Drawing<'curve'>): void {
  const target = edit.target(operation);
  const color = edit.color(operation.color);
  const { points } = operation;
  requireValue(
    Array.isArray(points) && (points.length === 3 || points.length === 4),
    'INVALID_POINTS',
    'Curves need 3 points (quadratic) or 4 points (cubic).',
  );
  for (const point of points) {
    if (!Array.isArray(point) || point.length !== 2) fail('INVALID_POINTS', 'A curve point must contain x, y.');
    if (!edit.near(edit.coordinate(point[0]), edit.coordinate(point[1])))
      fail(
        'OUT_OF_BOUNDS',
        `Curve points may lie at most one canvas size beyond the ${edit.canvas.width}×${edit.canvas.height} canvas.`,
      );
  }
  for (const [x, y] of curvePoints(points)) edit.write(target, x, y, color);
}

/** Colors from start to end across a box, in even bands or mixed by an ordered dither aligned to the canvas. */
function gradient(edit: Edit, operation: Drawing<'gradient'>): void {
  const target = edit.target(operation);
  const area = edit.box(operation, 'The gradient box');
  const { direction = 'down', dither, preserveTransparency } = operation;
  requireValue(
    Array.isArray(operation.colors) && operation.colors.length >= 2 && operation.colors.length <= 16,
    'INVALID_COLORS',
    'A gradient needs 2..16 colors.',
  );
  const colors = Array.from(operation.colors, color => edit.color(color));
  requireOption(DIRECTIONS.includes(direction), 'direction must be down, up, right or left.');
  optionalFlag(dither, 'dither');
  optionalFlag(preserveTransparency, 'preserveTransparency');
  const vertical = direction === 'down' || direction === 'up';
  const length = vertical ? area.height : area.width;
  for (let y = area.y; y < area.y + area.height; y++)
    for (let x = area.x; x < area.x + area.width; x++) {
      if (preserveTransparency && !(inside(edit.canvas, x, y) && target.pixels[y * edit.canvas.width + x])) continue;
      const along = vertical ? y - area.y : x - area.x;
      const position = direction === 'down' || direction === 'right' ? along : length - 1 - along;
      edit.write(target, x, y, colors[gradientStep(position, length, colors.length, dither !== false, x, y)]);
    }
}

function fill(edit: Edit, operation: Drawing<'fill'>): void {
  const target = edit.target(operation);
  const ink = edit.ink(operation);
  const composite = operation.reference === 'composite';
  optionalReference(operation.reference, 'Fill');
  optionalFlag(operation.contiguous, 'contiguous');
  const x = edit.coordinate(operation.x);
  const y = edit.coordinate(operation.y);
  requireValue(inside(edit.canvas, x, y), 'OUT_OF_BOUNDS', 'Fill start must be inside the canvas.');
  requireValue(edit.writable(x, y), 'SCOPE_VIOLATION', 'Fill start must be inside the edit rectangle or mask.');
  const { width, height } = edit.canvas;
  const source = composite ? compositeIndices(edit.doc, target.frame) : target.pixels;
  // A plain fill of a region with its own color changes nothing; a pattern still mixes in its gaps.
  if (source[y * width + x] === ink.color && !composite && ink.pattern === 'solid') return;
  const area = edit.scopeRect ?? edit.canvas;
  const region = fillRegion(source, width, height, x, y, {
    contiguous: operation.contiguous !== false,
    area,
    writable: (px, py) => edit.writable(px, py),
  });
  for (let py = area.y; py < area.y + area.height; py++)
    for (let px = area.x; px < area.x + area.width; px++) if (region[py * width + px]) edit.paint(target, px, py, ink);
}

/** Moves, copies, flips or rotates an area of one raster in place. */
function transform(edit: Edit, operation: Drawing<'move' | 'copy' | 'flip' | 'rotate'>): void {
  const target = edit.target(operation);
  const area = operation.rect === undefined ? edit.canvas : edit.rect(operation.rect);
  const { width, height } = area;
  const source = edit.snapshot(target.pixels);
  let destination: (x: number, y: number) => [number, number];
  if (operation.op === 'flip') {
    const { axis } = operation;
    requireOption(axis === 'x' || axis === 'y', 'Flip axis must be x or y.');
    destination = axis === 'x' ? (x, y) => [width - 1 - x, y] : (x, y) => [x, height - 1 - y];
  } else if (operation.op === 'rotate') {
    const { turns } = operation;
    requireOption(
      turns === 1 || turns === 2 || turns === 3,
      'Rotation turns must be 1, 2 or 3 clockwise quarter turns.',
    );
    destination =
      turns === 1
        ? (x, y) => [height - 1 - y, x]
        : turns === 2
          ? (x, y) => [width - 1 - x, height - 1 - y]
          : (x, y) => [y, width - 1 - x];
  } else {
    const dx = edit.coordinate(operation.dx);
    const dy = edit.coordinate(operation.dy);
    destination = (x, y) => [x + dx, y + dy];
  }
  if (operation.op !== 'copy')
    for (let y = area.y; y < area.y + height; y++)
      for (let x = area.x; x < area.x + width; x++) edit.write(target, x, y, 0);
  for (let y = 0; y < height; y++)
    for (let x = 0; x < width; x++) {
      const [tx, ty] = destination(x, y);
      edit.write(target, area.x + tx, area.y + ty, source[(area.y + y) * edit.canvas.width + area.x + x]);
    }
}

/** Reading another layer or frame does not need write scope, like a composite fill reference. */
function stamp(edit: Edit, operation: Drawing<'stamp'>): void {
  const target = edit.target(operation);
  const { mode, sourceLayerId = operation.layerId, sourceFrameId } = operation;
  optionalMode(mode, 'Stamp mode must be over or replace.');
  requireOption(
    operation.sourceAssetId === undefined,
    'sourceAssetId needs a stored asset; it is not available in a preview.',
  );
  requireValue(
    edit.doc.layers.some(layer => layer.id === sourceLayerId),
    'UNKNOWN_LAYER',
    `Unknown layer: ${sourceLayerId}.`,
  );
  const frame = sourceFrameId === undefined ? target.frame : edit.frame(sourceFrameId, { write: false });
  const area = operation.rect === undefined ? edit.canvas : edit.rect(operation.rect);
  const [dx, dy] = edit.offset(area, operation.dx, operation.dy);
  const source = edit.snapshot(frame.cels[sourceLayerId]);
  for (let y = area.y; y < area.y + area.height; y++)
    for (let x = area.x; x < area.x + area.width; x++) {
      const value = source[y * edit.canvas.width + x];
      if (mode === 'replace' || value !== 0) edit.write(target, x + dx, y + dy, value);
    }
}

function replace(edit: Edit, operation: Drawing<'replace'>): void {
  const target = edit.target(operation);
  const from = edit.color(operation.from);
  const to = edit.color(operation.to);
  const area = operation.rect === undefined ? (edit.scopeRect ?? edit.canvas) : edit.rect(operation.rect);
  for (let y = area.y; y < area.y + area.height; y++)
    for (let x = area.x; x < area.x + area.width; x++)
      if (target.pixels[y * edit.canvas.width + x] === from && edit.writable(x, y)) edit.write(target, x, y, to);
}

/** The color `steps` shades darker than `index` along the first ramp that holds it, at most its darkest color. */
function rampShade(ramps: ColorRamp[], index: number, steps: number): number | undefined {
  for (const ramp of ramps) {
    const at = ramp.indices.indexOf(index);
    if (at >= 0) return ramp.indices[Math.max(at - steps, 0)];
  }
  return undefined;
}

/** The outline grows around the reference shape and stays inside the rect, edit rectangle and mask. */
function outline(edit: Edit, operation: Drawing<'outline'>): void {
  const target = edit.target(operation);
  const { darken, corners = true } = operation;
  requireOption(
    operation.color !== undefined || darken !== undefined,
    'Outline needs color, or darken to shade each outline pixel from the ramp of its neighbor.',
  );
  const color = operation.color === undefined ? undefined : edit.color(operation.color);
  requireValue(color !== 0, 'INVALID_COLOR', 'Outline must use an opaque color.');
  requireOption(
    darken === undefined || (integer(darken) && darken >= 1 && darken <= 15),
    'darken must be 1..15 ramp steps.',
  );
  optionalReference(operation.reference, 'Outline');
  optionalFlag(corners, 'corners');
  const { width } = edit.canvas;
  const source =
    operation.reference === 'composite' ? compositeIndices(edit.doc, target.frame) : edit.snapshot(target.pixels);
  const area = operation.rect === undefined ? edit.canvas : edit.rect(operation.rect);
  for (let y = area.y; y < area.y + area.height; y++)
    for (let x = area.x; x < area.x + area.width; x++) {
      if (source[y * width + x] || target.pixels[y * width + x] || !edit.writable(x, y)) continue;
      // Sides before corners, so a darkened outline takes the color it touches most directly.
      let neighbor = 0;
      for (const [dx, dy] of NEIGHBORS) {
        if ((corners || !dx || !dy) && inside(edit.canvas, x + dx, y + dy))
          neighbor = source[(y + dy) * width + x + dx];
        if (neighbor) break;
      }
      if (!neighbor) continue;
      const shade = darken === undefined ? color : (rampShade(edit.doc.ramps ?? [], neighbor, darken) ?? color);
      requireValue(
        shade !== undefined,
        'NO_RAMP',
        `Palette index ${neighbor} is in no ramp; add it to a ramp with palette_names or pass color as a fallback.`,
      );
      edit.write(target, x, y, shade);
    }
}

/** Lifts an area, turns it by any angle around a pivot, by default its middle, and draws it over what lies there. */
function rotateFree(edit: Edit, operation: Drawing<'rotate_free'>): void {
  const target = edit.target(operation);
  const area = operation.rect === undefined ? edit.canvas : edit.rect(operation.rect);
  const { degrees, pivot = [area.x + area.width / 2, area.y + area.height / 2] } = operation;
  const { width, height } = edit.canvas;
  requireOption(
    typeof degrees === 'number' && degrees >= -360 && degrees <= 360,
    'degrees must be a number from -360 to 360.',
  );
  const near = (value: unknown, size: number) => typeof value === 'number' && value >= -size && value <= 2 * size;
  requireOption(
    Array.isArray(pivot) && pivot.length === 2 && near(pivot[0], width) && near(pivot[1], height),
    'pivot must be [x, y], at most one canvas size beyond the canvas.',
  );
  const pixels = rotated({ pixels: target.pixels, width, area }, degrees, pivot);
  for (let y = area.y; y < area.y + area.height; y++)
    for (let x = area.x; x < area.x + area.width; x++) edit.write(target, x, y, 0);
  for (const [x, y, value] of pixels) edit.write(target, x, y, value);
}

/** Copies one half onto the opposite one, mirrored. The middle line of an odd size has no counterpart and stays. */
function mirror(edit: Edit, operation: Drawing<'mirror'>): void {
  const target = edit.target(operation);
  const area = operation.rect === undefined ? edit.canvas : edit.rect(operation.rect);
  const { from } = operation;
  const across = from === 'left' || from === 'right';
  requireOption(across || from === 'top' || from === 'bottom', 'Mirror from must be left, right, top or bottom.');
  const right = area.x + area.width - 1;
  const bottom = area.y + area.height - 1;
  const width = across ? Math.floor(area.width / 2) : area.width;
  const height = across ? area.height : Math.floor(area.height / 2);
  const left = from === 'left' ? right - width + 1 : area.x;
  const top = from === 'top' ? bottom - height + 1 : area.y;
  const source = edit.snapshot(target.pixels);
  for (let y = top; y < top + height; y++)
    for (let x = left; x < left + width; x++) {
      const [fromX, fromY] = across ? [area.x + right - x, y] : [x, area.y + bottom - y];
      edit.write(target, x, y, source[fromY * edit.canvas.width + fromX]);
    }
}

/** Offsets with wrap-around, like an image offset filter, to bring tile edges into the middle. */
function shift(edit: Edit, operation: Drawing<'shift'>): void {
  const target = edit.target(operation);
  const area = operation.rect === undefined ? edit.canvas : edit.rect(operation.rect);
  const dx = edit.coordinate(operation.dx);
  const dy = edit.coordinate(operation.dy);
  const source = edit.snapshot(target.pixels);
  const wrap = (value: number, size: number) => ((value % size) + size) % size;
  for (let y = 0; y < area.height; y++)
    for (let x = 0; x < area.width; x++)
      edit.write(
        target,
        area.x + wrap(x + dx, area.width),
        area.y + wrap(y + dy, area.height),
        source[(area.y + y) * edit.canvas.width + area.x + x],
      );
}

const DRAWING: { [K in Op]: (edit: Edit, operation: DrawingOperation & { op: K }) => void } = {
  pixels,
  patch,
  rows,
  line,
  rect: box,
  ellipse: box,
  polygon,
  curve,
  fill,
  gradient,
  move: transform,
  copy: transform,
  flip: transform,
  mirror,
  rotate: transform,
  rotate_free: rotateFree,
  replace,
  outline,
  shift,
  autotile,
  stamp,
};

export const isDrawing = (operation: { op: string }): operation is DrawingOperation =>
  Object.hasOwn(DRAWING, operation.op);
export function draw(edit: Edit, operation: DrawingOperation): void {
  (DRAWING[operation.op] as (edit: Edit, operation: DrawingOperation) => void)(edit, operation);
}
