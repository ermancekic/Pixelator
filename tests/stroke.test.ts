import { describe, expect, it } from 'vitest';
import { getFrame } from '../web/core/engine.js';
import { NO_WRAP } from '../web/drawing-helpers.js';
import { rectSelection } from '../web/selection-helpers.js';
import type { Selection } from '../web/selection-helpers.js';
import {
  clearOperations,
  drawingScope,
  extendPath,
  polygonOperations,
  rectBetween,
  strokeResult,
} from '../web/stroke.js';
import type { DrawContext, Stroke } from '../web/stroke.js';
import type { Tool } from '../web/view-helpers.js';
import { make, run } from './helpers.js';

const context = (changes: Partial<DrawContext> = {}): DrawContext => ({
  base: make(6, 6),
  layerId: 'base',
  frameId: 'frame-1',
  selection: null,
  color: 1,
  secondary: null,
  filled: false,
  mirrorX: false,
  mirrorY: false,
  pixelPerfect: false,
  brush: [[0, 0]],
  pattern: 'solid',
  shade: { ramp: [1, 2], direction: 1 },
  wrap: NO_WRAP,
  ...changes,
});
const stroke = (tool: Tool, changes: Partial<Stroke> = {}): Stroke => {
  const base = context(changes);
  const start = changes.start ?? { x: 1, y: 1 };
  return {
    pointerId: 1,
    tool,
    start,
    last: start,
    points: [],
    operations: [],
    scope: drawingScope(base),
    copy: false,
    selectMode: 'replace',
    ...base,
    ...changes,
  };
};
const at = { layerId: 'base', frameId: 'frame-1' };

describe('brush strokes', () => {
  it('draws the whole path and leaves the ends of other strokes alone', () => {
    const pencil = stroke('pencil');
    extendPath(pencil, { x: 1, y: 1 });
    extendPath(pencil, { x: 3, y: 1 });
    expect(strokeResult(pencil, pencil.last).operations).toEqual([
      {
        op: 'pixels',
        ...at,
        points: [
          [1, 1, 1],
          [2, 1, 1],
          [3, 1, 1],
        ],
      },
    ]);
    const line = stroke('line');
    extendPath(line, { x: 3, y: 1 });
    expect([line.points, line.last]).toEqual([[], { x: 1, y: 1 }]);
  });

  it('erases with transparency, keeps the pattern gaps and draws nothing outside the selection', () => {
    const erase = stroke('eraser');
    extendPath(erase, { x: 1, y: 1 });
    expect(strokeResult(erase, erase.last).operations).toMatchObject([{ points: [[1, 1, 0]] }]);
    const dither = stroke('pencil', { pattern: 'checker', secondary: 2 });
    extendPath(dither, { x: 2, y: 1 });
    expect(strokeResult(dither, dither.last).operations).toMatchObject([
      {
        points: [
          [1, 1, 1],
          [2, 1, 2],
        ],
      },
    ]);
    const outside = stroke('pencil', { selection: rectSelection({ x: 4, y: 4, width: 1, height: 1 }) });
    extendPath(outside, { x: 2, y: 1 });
    expect(strokeResult(outside, outside.last).operations).toEqual([]);
  });

  it('shades only opaque pixels', () => {
    const base = make(6, 6);
    getFrame(base).cels.base = base.frames[0].cels.base.map((_, i) => (i === 7 ? 1 : 0));
    const shade = stroke('shade', { base });
    extendPath(shade, { x: 3, y: 1 });
    expect(strokeResult(shade, shade.last).operations).toMatchObject([{ points: [[1, 1, 2]] }]);
  });
});

describe('shapes', () => {
  it('sends the shape itself with its pattern and mirror image', () => {
    const rect = stroke('rect', { start: { x: 2, y: 3 }, mirrorX: true, pattern: 'checker', secondary: 2 });
    const { operations, end } = strokeResult(rect, { x: 1, y: 1 });
    const shape = { op: 'rect', ...at, y: 1, width: 2, height: 3, color: 1, filled: false };
    expect(operations).toEqual([
      { ...shape, x: 1, pattern: 'checker', secondary: 2 },
      { ...shape, x: 3, pattern: 'checker', secondary: 2 },
    ]);
    expect(end).toEqual({ x: 1, y: 1 });
  });

  it('sends cells for a patterned line, a selection and seamless mode', () => {
    const cells = (changes: Partial<Stroke>, x: number) =>
      strokeResult(stroke('line', changes), { x, y: 1 }).operations.flatMap(operation =>
        operation.op === 'pixels' ? operation.points : [],
      );
    expect(cells({ pattern: 'checker' }, 3)).toEqual([
      [1, 1, 1],
      [3, 1, 1],
    ]);
    expect(cells({ selection: rectSelection({ x: 2, y: 0, width: 1, height: 6 }) }, 3)).toEqual([[2, 1, 1]]);
    expect(cells({ start: { x: 5, y: 1 }, wrap: { x: true, y: false } }, 6)).toEqual([
      [5, 1, 1],
      [0, 1, 1],
    ]);
  });

  it('measures a rectangle between any two corners', () => {
    expect(rectBetween({ x: 4, y: 1 }, { x: 2, y: 1 })).toEqual({ x: 2, y: 1, width: 3, height: 1 });
  });

  it('turns two corners into a line, more into a polygon and one into nothing', () => {
    const corner = { x: 1, y: 1 };
    expect(polygonOperations(context(), [corner, corner])).toEqual([]);
    expect(polygonOperations(context(), [corner, corner, { x: 4, y: 1 }])).toEqual([
      { op: 'line', ...at, x1: 1, y1: 1, x2: 4, y2: 1, color: 1 },
    ]);
    expect(polygonOperations(context({ filled: true }), [corner, { x: 4, y: 1 }, { x: 4, y: 4 }])).toEqual([
      {
        op: 'polygon',
        ...at,
        points: [
          [1, 1],
          [4, 1],
          [4, 4],
        ],
        color: 1,
        filled: true,
      },
    ]);
  });
});

describe('moving', () => {
  it('moves the whole layer as far as the pointer goes', () => {
    expect(strokeResult(stroke('move', { copy: true }), { x: 9, y: 0 })).toEqual({
      end: { x: 9, y: 0 },
      operations: [{ op: 'copy', ...at, dx: 8, dy: -1, rect: { x: 0, y: 0, width: 6, height: 6 } }],
      scope: { layerIds: ['base'], frameIds: ['frame-1'] },
    });
  });

  it('stops a selection at the canvas edge and may write from its old to its new place', () => {
    const selection = rectSelection({ x: 1, y: 1, width: 2, height: 2 });
    expect(strokeResult(stroke('move', { selection }), { x: 9, y: 2 })).toEqual({
      end: { x: 4, y: 2 },
      operations: [{ op: 'move', ...at, dx: 3, dy: 1, rect: selection.rect }],
      scope: { layerIds: ['base'], frameIds: ['frame-1'], rect: { x: 1, y: 1, width: 5, height: 3 } },
    });
  });

  it('moves only the pixels of a shaped selection', () => {
    const base = make(6, 6);
    getFrame(base).cels.base = base.frames[0].cels.base.map((_, i) => (i === 7 || i === 8 ? 1 : 0));
    const selection: Selection = { rect: { x: 1, y: 1, width: 2, height: 1 }, mask: new Uint8Array([1, 0]) };
    const { operations } = strokeResult(stroke('move', { base, selection }), { x: 1, y: 3 });
    expect(operations).toEqual([
      {
        op: 'pixels',
        ...at,
        points: expect.arrayContaining([
          [1, 1, 0],
          [1, 3, 1],
        ]),
      },
    ]);
  });
});

describe('erasing a selection', () => {
  const painted = run(make(6, 6), [{ op: 'rect', layerId: 'base', x: 1, y: 1, width: 2, height: 2, color: 1 }]);
  const erase = (area: Selection) => clearOperations(painted, 'base', 'frame-1', area);

  it('takes one operation for a rectangle, however many pixels it holds', () => {
    const area = { x: 0, y: 0, width: 6, height: 6 };
    const operations = erase(rectSelection(area));
    expect(operations).toEqual([{ op: 'rect', ...at, ...area, color: 0 }]);
    expect(getFrame(run(painted, operations), 'frame-1').cels.base.every(index => index === 0)).toBe(true);
  });

  it('lists the painted pixels of a shaped selection and does nothing where nothing is painted', () => {
    const mask = Uint8Array.from([1, 0, 0, 1]);
    expect(erase({ rect: { x: 1, y: 1, width: 2, height: 2 }, mask })).toEqual([
      {
        op: 'pixels',
        ...at,
        points: [
          [1, 1, 0],
          [2, 2, 0],
        ],
      },
    ]);
    expect(erase(rectSelection({ x: 4, y: 4, width: 2, height: 2 }))).toEqual([]);
  });
});
