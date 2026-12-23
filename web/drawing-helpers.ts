import { msg } from './i18n';
import { visitShape } from './core/engine';
import { linePoints, patternAt } from './core/paint';
import type { Pattern } from './core/paint';
import type { Operation, PixelDocument, ShapeOperation } from './core/types';
import { selectionContains } from './selection-helpers';
import type { Selection } from './selection-helpers';
import type { Point } from './view-helpers';

/** The service applies one replace to many frames. Skip untouched layers and frames entirely. */
export function replaceOperations(
  doc: PixelDocument,
  layers: PixelDocument['layers'],
  frames: PixelDocument['frames'],
  from: number,
  to: number,
  selection: Selection | null,
): Operation[] {
  const operations: Operation[] = [];
  for (const layer of layers) {
    if (layer.locked) continue;
    const frameIds = frames
      .filter(frame => {
        const pixels = frame.cels[layer.id];
        if (!selection) return pixels.includes(from);
        const area = selection.rect;
        for (let y = area.y; y < area.y + area.height; y++)
          for (let x = area.x; x < area.x + area.width; x++) {
            if (pixels[y * doc.width + x] === from && selectionContains(selection, x, y)) return true;
          }
        return false;
      })
      .map(frame => frame.id);
    if (frameIds.length)
      operations.push({
        op: 'replace',
        layerId: layer.id,
        frameIds,
        from,
        to,
        ...(selection ? { rect: selection.rect } : {}),
      });
  }
  return operations;
}

export function appendStroke(points: Point[], from: Point, to: Point, pixelPerfect = false): void {
  for (const [x, y] of linePoints(from.x, from.y, to.x, to.y)) {
    const last = points.at(-1);
    if (last && last.x === x && last.y === y) continue;
    const earlier = points.at(-2);
    if (
      pixelPerfect &&
      earlier &&
      last &&
      Math.abs(earlier.x - x) === 1 &&
      Math.abs(earlier.y - y) === 1 &&
      Math.abs(earlier.x - last.x) + Math.abs(earlier.y - last.y) === 1 &&
      Math.abs(last.x - x) + Math.abs(last.y - y) === 1
    )
      points.pop();
    points.push({ x, y });
  }
}

export type BrushShape = 'square' | 'circle';
/** Offsets of a brush of the given size around its hot spot; even sizes lean to the top left like Aseprite. */
export function brushOffsets(size: number, shape: BrushShape = 'square'): [number, number][] {
  if (size <= 1) return [[0, 0]];
  const start = -Math.floor(size / 2);
  const center = (size - 1) / 2;
  const limit = (size / 2) ** 2 - 0.5;
  const result: [number, number][] = [];
  for (let y = 0; y < size; y++)
    for (let x = 0; x < size; x++) {
      if (shape === 'circle' && (x - center) ** 2 + (y - center) ** 2 > limit) continue;
      result.push([start + x, start + y]);
    }
  return result;
}

export type Wrap = { x: boolean; y: boolean };
export const NO_WRAP: Wrap = { x: false, y: false };
type Allow = (x: number, y: number) => boolean;
const wrapped = (value: number, size: number) => ((value % size) + size) % size;
/** Brush cells of a stroke; with wrap, cells beyond an edge continue on the opposite side like a seamless texture. */
export function strokePixels(
  points: Point[],
  width: number,
  height: number,
  mirrorX: boolean,
  mirrorY: boolean,
  { brush = [[0, 0]], allow, wrap = NO_WRAP }: { brush?: [number, number][]; allow?: Allow; wrap?: Wrap } = {},
): [number, number][] {
  const result = new Map<number, [number, number]>();
  for (const point of points)
    for (const [bx, by] of brush) {
      const px = wrap.x ? wrapped(point.x + bx, width) : point.x + bx,
        py = wrap.y ? wrapped(point.y + by, height) : point.y + by;
      if (px < 0 || py < 0 || px >= width || py >= height) continue;
      const xs = mirrorX ? [px, width - 1 - px] : [px];
      const ys = mirrorY ? [py, height - 1 - py] : [py];
      for (const x of xs) for (const y of ys) if (!allow || allow(x, y)) result.set(y * width + x, [x, y]);
    }
  return [...result.values()];
}

export const PATTERNS: { id: Pattern; label: string }[] = [
  { id: 'solid', label: msg('Voll') },
  { id: 'checker', label: msg('Schachbrett 50 %') },
  { id: 'bayer-25', label: msg('Raster 25 %') },
  { id: 'bayer-12', label: msg('Raster 12,5 %') },
  { id: 'bayer-75', label: msg('Raster 75 %') },
  { id: 'lines-h', label: msg('Linien waagerecht') },
  { id: 'lines-v', label: msg('Linien senkrecht') },
  { id: 'diagonal', label: 'Diagonal' },
];
/** Colors a painted region with a dither pattern: primary where it applies, otherwise secondary or untouched. */
export function patternPoints(
  region: Iterable<[number, number]>,
  pattern: Pattern,
  primary: number,
  secondary: number | null,
): [number, number, number][] {
  const result: [number, number, number][] = [];
  for (const [x, y] of region) {
    if (patternAt(pattern, x, y)) result.push([x, y, primary]);
    else if (secondary !== null) result.push([x, y, secondary]);
  }
  return result;
}

export type ShadeRamp = 'palette' | 'luminance';
/** Opaque palette indices from dark to light along the chosen ramp. */
export function shadeRamp(palette: string[], ramp: ShadeRamp): number[] {
  const indices = palette.map((_, index) => index).slice(1);
  if (ramp === 'palette') return indices;
  const luma = (hex: string) =>
    0.2126 * parseInt(hex.slice(1, 3), 16) +
    0.7152 * parseInt(hex.slice(3, 5), 16) +
    0.0722 * parseInt(hex.slice(5, 7), 16);
  return indices.sort((a, b) => luma(palette[a]) - luma(palette[b]) || a - b);
}

/** Shading ink: moves every opaque pixel of the region one step along the ramp (direction 1 lightens); transparent pixels stay. */
export function shadePoints(
  region: Iterable<[number, number]>,
  pixels: ArrayLike<number>,
  width: number,
  ramp: number[],
  direction: 1 | -1,
): [number, number, number][] {
  const position = new Map(ramp.map((index, at) => [index, at]));
  const result: [number, number, number][] = [];
  for (const [x, y] of region) {
    const at = position.get(pixels[y * width + x]);
    if (at === undefined) continue;
    const next = ramp[Math.max(0, Math.min(ramp.length - 1, at + direction))];
    if (next !== pixels[y * width + x]) result.push([x, y, next]);
  }
  return result;
}

export function mirroredShapes(
  operation: ShapeOperation,
  width: number,
  height: number,
  mirrorX: boolean,
  mirrorY: boolean,
): ShapeOperation[] {
  const result: ShapeOperation[] = [];
  for (const flipX of mirrorX ? [false, true] : [false])
    for (const flipY of mirrorY ? [false, true] : [false]) {
      if (operation.op === 'polygon')
        result.push({
          ...operation,
          points: operation.points.map(
            ([x, y]) => [flipX ? width - 1 - x : x, flipY ? height - 1 - y : y] as [number, number],
          ),
        });
      else if (operation.op === 'line')
        result.push({
          ...operation,
          x1: flipX ? width - 1 - operation.x1 : operation.x1,
          x2: flipX ? width - 1 - operation.x2 : operation.x2,
          y1: flipY ? height - 1 - operation.y1 : operation.y1,
          y2: flipY ? height - 1 - operation.y2 : operation.y2,
        });
      else
        result.push({
          ...operation,
          x: flipX ? width - operation.width - operation.x : operation.x,
          y: flipY ? height - operation.height - operation.y : operation.y,
        });
    }
  return result;
}

/** Cells of shapes on the canvas; with wrap, cells beyond an edge continue on the opposite side like a seamless texture. */
export function wrappedRegion(
  width: number,
  height: number,
  shapes: ShapeOperation[],
  wrap: Wrap,
  allow?: Allow,
): [number, number][] {
  const seen = new Uint8Array(width * height);
  const cells: [number, number][] = [];
  for (const shape of shapes)
    visitShape(shape, (px, py) => {
      const x = wrap.x ? wrapped(px, width) : px,
        y = wrap.y ? wrapped(py, height) : py;
      if (x < 0 || y < 0 || x >= width || y >= height || seen[y * width + x]) return;
      seen[y * width + x] = 1;
      if (!allow || allow(x, y)) cells.push([x, y]);
    });
  return cells;
}
