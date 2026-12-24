import { getFrame } from './core/engine';
import type { Pattern } from './core/paint';
import type { EditScope, Operation, PixelDocument, Rect, ShapeOperation } from './core/types';
import {
  appendStroke,
  mirroredShapes,
  patternPoints,
  shadePoints,
  strokePixels,
  wrappedRegion,
} from './drawing-helpers';
import type { Wrap } from './drawing-helpers';
import { selectionContains, selectionScope, transformSelection, unionRect } from './selection-helpers';
import type { Selection, SelectionMode } from './selection-helpers';
import { BRUSH_TOOLS } from './tools';
import type { Point, Tool } from './view-helpers';

/** Settings captured when a stroke or polygon starts, so later option changes do not alter it. */
export interface DrawContext {
  base: PixelDocument;
  layerId: string;
  frameId: string;
  selection: Selection | null;
  color: number;
  secondary: number | null;
  filled: boolean;
  mirrorX: boolean;
  mirrorY: boolean;
  pixelPerfect: boolean;
  brush: [number, number][];
  pattern: Pattern;
  shade: { ramp: number[]; direction: 1 | -1 };
  wrap: Wrap;
}
/** A stroke while the pointer is down. */
export interface Stroke extends DrawContext {
  pointerId: number;
  tool: Tool;
  start: Point;
  last: Point;
  /** The path of a brush or lasso. */
  points: Point[];
  operations: Operation[];
  scope: EditScope;
  copy: boolean;
  selectMode: SelectionMode;
}

const allowed = (selection: Selection | null) =>
  selection ? (x: number, y: number) => selectionContains(selection, x, y) : undefined;

/** The rectangle between two corner pixels. */
export const rectBetween = (a: Point, b: Point): Rect => ({
  x: Math.min(a.x, b.x),
  y: Math.min(a.y, b.y),
  width: Math.abs(a.x - b.x) + 1,
  height: Math.abs(a.y - b.y) + 1,
});

export const pixelsOperation = (layerId: string, frameId: string, points: [number, number, number][]): Operation[] =>
  points.length ? [{ op: 'pixels', layerId, frameId, points }] : [];

/** Erases what is painted in an area. A rectangle is one operation at any size, a shaped area lists its pixels. */
export function clearOperations(base: PixelDocument, layerId: string, frameId: string, area: Selection): Operation[] {
  const pixels = getFrame(base, frameId).cels[layerId];
  const { rect } = area;
  const points: [number, number, number][] = [];
  for (let y = rect.y; y < rect.y + rect.height; y++)
    for (let x = rect.x; x < rect.x + rect.width; x++)
      if (pixels[y * base.width + x] && selectionContains(area, x, y)) points.push([x, y, 0]);
  return area.mask || !points.length
    ? pixelsOperation(layerId, frameId, points)
    : [{ op: 'rect', layerId, frameId, ...rect, color: 0 }];
}

/** The layer, the frame and the selected area a drawing may change. */
export const drawingScope = ({
  layerId,
  frameId,
  selection,
}: Pick<DrawContext, 'layerId' | 'frameId' | 'selection'>): EditScope => ({
  layerIds: [layerId],
  frameIds: [frameId],
  ...(selection ? selectionScope(selection) : {}),
});

/** The dither of a fill or shape operation; a solid one needs no fields for it. */
export const patternFields = ({ pattern, secondary }: DrawContext): { pattern?: Pattern; secondary?: number } =>
  pattern === 'solid' ? {} : { pattern, ...(secondary === null ? {} : { secondary }) };

/**
 * Final operations for a shape and its mirror images: the shapes themselves, which the engine draws with their pattern, or
 * their cells where a selection or seamless mode changes the outline. A line has no pattern in the engine, so a patterned
 * one is drawn as cells.
 */
function shapeOperations(shape: ShapeOperation, context: DrawContext): Operation[] {
  const { base, layerId, frameId, selection, wrap, pattern, color, secondary } = context;
  const shapes = mirroredShapes(shape, base.width, base.height, context.mirrorX, context.mirrorY);
  if (!selection && !wrap.x && !wrap.y && (pattern === 'solid' || shape.op !== 'line'))
    return shapes.map(item => ({ ...item, ...patternFields(context) }));
  const cells = wrappedRegion(base.width, base.height, shapes, wrap, allowed(selection));
  return pixelsOperation(layerId, frameId, patternPoints(cells, pattern, color, secondary));
}

/** Pencil, eraser and shading cells of a brush stroke, mirrored and confined to the selection. */
function brushOperations(stroke: Stroke): Operation[] {
  const { base, layerId, frameId, tool, shade } = stroke;
  const region = strokePixels(stroke.points, base.width, base.height, stroke.mirrorX, stroke.mirrorY, {
    brush: stroke.brush,
    allow: allowed(stroke.selection),
    wrap: stroke.wrap,
  });
  const points =
    tool === 'shade'
      ? shadePoints(region, getFrame(base, frameId).cels[layerId], base.width, shade.ramp, shade.direction)
      : patternPoints(region, stroke.pattern, tool === 'eraser' ? 0 : stroke.color, stroke.secondary);
  return pixelsOperation(layerId, frameId, points);
}

/** A moved or copied selection, or the whole layer without one. A selection stops at the canvas edge. */
function moveResult(stroke: Stroke, pointer: Point): StrokeResult {
  const { base, layerId, frameId, selection, start, copy } = stroke;
  const rect = selection?.rect ?? { x: 0, y: 0, width: base.width, height: base.height };
  let dx = pointer.x - start.x,
    dy = pointer.y - start.y;
  if (selection) {
    dx = Math.max(-rect.x, Math.min(base.width - rect.x - rect.width, dx));
    dy = Math.max(-rect.y, Math.min(base.height - rect.y - rect.height, dy));
  }
  return {
    end: { x: start.x + dx, y: start.y + dy },
    operations: selection?.mask
      ? pixelsOperation(
          layerId,
          frameId,
          transformSelection(
            getFrame(base, frameId).cels[layerId],
            base.width,
            base.height,
            selection,
            { dx, dy },
            copy,
          ).points,
        )
      : [{ op: copy ? 'copy' : 'move', layerId, frameId, dx, dy, rect }],
    scope: {
      layerIds: [layerId],
      frameIds: [frameId],
      ...(selection ? { rect: unionRect(rect, { ...rect, x: rect.x + dx, y: rect.y + dy }) } : {}),
    },
  };
}

export interface StrokeResult {
  /** Where the stroke ends: the pointer, unless a moved selection reached the edge before. */
  end: Point;
  operations: Operation[];
  scope: EditScope;
}

/** Leads the path of a brush on to the next point. Other strokes have no path, only two ends. */
export function extendPath(stroke: Stroke, to: Point): void {
  if (!BRUSH_TOOLS.includes(stroke.tool)) return;
  const thin = stroke.tool === 'pencil' && stroke.pixelPerfect && stroke.brush.length === 1;
  appendStroke(stroke.points, stroke.last, to, thin);
  stroke.last = to;
}

/** What a stroke draws when it ends at the pointer. A brush draws its path, everything else depends on both ends. */
export function strokeResult(stroke: Stroke, pointer: Point): StrokeResult {
  const { layerId, frameId, tool, start, color, filled, scope } = stroke;
  if (tool === 'move') return moveResult(stroke, pointer);
  const shape: ShapeOperation | null =
    tool === 'line'
      ? { op: 'line', layerId, frameId, x1: start.x, y1: start.y, x2: pointer.x, y2: pointer.y, color }
      : tool === 'rect' || tool === 'ellipse'
        ? { op: tool, layerId, frameId, ...rectBetween(start, pointer), color, filled }
        : null;
  return { end: pointer, operations: shape ? shapeOperations(shape, stroke) : brushOperations(stroke), scope };
}

/** A polygon through the corners; two different corners give a line, one gives nothing. */
export function polygonOperations(context: DrawContext, corners: Point[]): Operation[] {
  const { layerId, frameId, color, filled } = context;
  const unique = corners.filter((point, i) => !i || point.x !== corners[i - 1].x || point.y !== corners[i - 1].y);
  if (unique.length < 2) return [];
  const [a, b] = unique;
  return shapeOperations(
    unique.length === 2
      ? { op: 'line', layerId, frameId, x1: a.x, y1: a.y, x2: b.x, y2: b.y, color }
      : { op: 'polygon', layerId, frameId, points: unique.map(({ x, y }) => [x, y]), color, filled },
    context,
  );
}
