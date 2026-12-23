import { describe, expect, it } from 'vitest';
import { createDocument } from '../web/core/engine.js';
import { patternAt } from '../web/core/paint.js';
import type { Pattern } from '../web/core/paint.js';
import {
  appendStroke,
  brushOffsets,
  mirroredShapes,
  NO_WRAP,
  patternPoints,
  replaceOperations,
  shadePoints,
  shadeRamp,
  strokePixels,
  wrappedRegion,
} from '../web/drawing-helpers.js';
import { selectionContains } from '../web/selection-helpers.js';
import type { Selection } from '../web/selection-helpers.js';
import type { Point } from '../web/view-helpers.js';
import { cel, make, palette, run } from './helpers.js';

describe('color replacement', () => {
  it('replaces across 816 frame and layer pairs in one batch', () => {
    const layers = Array.from({ length: 17 }, (_, i) => ({ id: 'l' + i, name: 'Layer ' + i }));
    const frames = Array.from({ length: 48 }, (_, i) => ({ id: 'f' + i }));
    const doc = createDocument({ width: 1, height: 1, palette, layers, frames });
    const ops = replaceOperations(doc, doc.layers, doc.frames, 0, 1, null);
    expect(ops).toHaveLength(17);
    const result = run(doc, ops);
    expect(result.frames.flatMap(frame => Object.values(frame.cels).map(raster => raster[0]))).toEqual(
      Array(816).fill(1),
    );
  });

  it('only includes matches inside the selection on unlocked layers', () => {
    const doc = createDocument({
      width: 2,
      height: 1,
      palette,
      layers: [
        { id: 'a', name: 'A' },
        { id: 'b', name: 'B' },
      ],
      frames: [{ id: 'one' }, { id: 'two' }],
    });
    doc.layers[1].locked = true;
    doc.frames[0].cels.a[0] = 1;
    const selection: Selection = { rect: { x: 0, y: 0, width: 2, height: 1 }, mask: new Uint8Array([1, 0]) };
    expect(replaceOperations(doc, doc.layers, doc.frames, 0, 1, selection)).toEqual([
      { op: 'replace', layerId: 'a', frameIds: ['two'], from: 0, to: 1, rect: selection.rect },
    ]);
  });
});

describe('drawing symmetry', () => {
  it('reflects coordinates around even and odd canvas centers without duplicate middle pixels', () => {
    expect(strokePixels([{ x: 0, y: 1 }], 4, 4, true, true)).toEqual([
      [0, 1],
      [0, 2],
      [3, 1],
      [3, 2],
    ]);
    expect(strokePixels([{ x: 2, y: 2 }], 5, 5, true, true)).toEqual([[2, 2]]);
    expect(strokePixels([{ x: 1, y: 2 }], 5, 5, true, true)).toEqual([
      [1, 2],
      [3, 2],
    ]);
  });

  it('clips every reflected target to the selection', () => {
    const selection: Selection = { rect: { x: 0, y: 0, width: 2, height: 4 }, mask: null };
    const allow = (x: number, y: number) => selectionContains(selection, x, y);
    expect(strokePixels([{ x: 0, y: 1 }], 4, 4, true, true, { allow })).toEqual([
      [0, 1],
      [0, 2],
    ]);
    expect(strokePixels([{ x: 3, y: 1 }], 4, 4, true, false, { allow })).toEqual([[0, 1]]);
  });

  it('writes the mirrored target even if the source is already transparent or already the drawing color', () => {
    const doc = make(4, 2);
    const stroke = (color: number) => {
      const points = patternPoints(strokePixels([{ x: 0, y: 0 }], 4, 2, true, false), 'solid', color, null);
      return cel(run(doc, [{ op: 'pixels', layerId: 'base', points }]));
    };
    cel(doc)[3] = 2;
    expect(stroke(0)[3]).toBe(0);
    cel(doc)[0] = 2;
    cel(doc)[3] = 0;
    expect(stroke(2)[3]).toBe(2);
  });

  it('reflects shape geometry and preserves transparent drawing', () => {
    expect(
      mirroredShapes(
        { op: 'rect', layerId: 'a', x: 1, y: 2, width: 2, height: 3, color: 0, filled: false },
        8,
        9,
        true,
        true,
      ),
    ).toEqual([
      { op: 'rect', layerId: 'a', x: 1, y: 2, width: 2, height: 3, color: 0, filled: false },
      { op: 'rect', layerId: 'a', x: 1, y: 4, width: 2, height: 3, color: 0, filled: false },
      { op: 'rect', layerId: 'a', x: 5, y: 2, width: 2, height: 3, color: 0, filled: false },
      { op: 'rect', layerId: 'a', x: 5, y: 4, width: 2, height: 3, color: 0, filled: false },
    ]);
    expect(
      mirroredShapes({ op: 'line', layerId: 'a', x1: 1, y1: 2, x2: 3, y2: 4, color: 1 }, 8, 9, true, false)[1],
    ).toEqual({ op: 'line', layerId: 'a', x1: 6, y1: 2, x2: 4, y2: 4, color: 1 });
  });
});

describe('pixel-perfect freehand', () => {
  it('keeps the engine rasterization for ordinary segments in every direction', () => {
    const doc = make(7, 7);
    for (let y = 0; y < 7; y++)
      for (let x = 0; x < 7; x++) {
        const path: Point[] = [];
        appendStroke(path, { x: 3, y: 3 }, { x, y });
        const raster = cel(run(doc, [{ op: 'line', layerId: 'base', x1: 3, y1: 3, x2: x, y2: y, color: 1 }]));
        const actual = new Set(path.map(p => p.y * 7 + p.x));
        expect([...actual].sort((a, b) => a - b)).toEqual(raster.flatMap((value, i) => (value ? [i] : [])));
      }
  });

  it('removes local L corners but preserves ordinary strokes and repeated endpoints', () => {
    const normal: Point[] = [],
      clean: Point[] = [];
    for (const path of [normal, clean]) {
      appendStroke(path, { x: 0, y: 0 }, { x: 1, y: 0 }, path === clean);
      appendStroke(path, { x: 1, y: 0 }, { x: 1, y: 1 }, path === clean);
      appendStroke(path, { x: 1, y: 1 }, { x: 1, y: 1 }, path === clean);
    }
    expect(normal).toEqual([
      { x: 0, y: 0 },
      { x: 1, y: 0 },
      { x: 1, y: 1 },
    ]);
    expect(clean).toEqual([
      { x: 0, y: 0 },
      { x: 1, y: 1 },
    ]);
  });

  it('bridges fast pointer moves and preserves straight lines and U-turns', () => {
    const path: Point[] = [];
    appendStroke(path, { x: 0, y: 0 }, { x: 3, y: 0 }, true);
    appendStroke(path, { x: 3, y: 0 }, { x: 2, y: 0 }, true);
    expect(path).toEqual([
      { x: 0, y: 0 },
      { x: 1, y: 0 },
      { x: 2, y: 0 },
      { x: 3, y: 0 },
      { x: 2, y: 0 },
    ]);
    const diagonal: Point[] = [];
    appendStroke(diagonal, { x: 0, y: 0 }, { x: 3, y: 3 }, true);
    expect(diagonal).toEqual([
      { x: 0, y: 0 },
      { x: 1, y: 1 },
      { x: 2, y: 2 },
      { x: 3, y: 3 },
    ]);
  });

  it('preserves the original color under removed corners, including with symmetry and a selection', () => {
    const doc = make(6, 3);
    cel(doc)[1] = 2;
    cel(doc)[4] = 3;
    const path: Point[] = [];
    appendStroke(path, { x: 0, y: 0 }, { x: 1, y: 0 }, true);
    appendStroke(path, { x: 1, y: 0 }, { x: 1, y: 1 }, true);
    const rect = { x: 0, y: 0, width: 6, height: 2 };
    const cells = strokePixels(path, 6, 3, true, false, { allow: (_, y) => y < rect.height });
    const points = patternPoints(cells, 'solid', 1, null);
    const drawn = run(doc, [{ op: 'pixels', layerId: 'base', points }], { layerIds: ['base'], rect });
    expect(cel(drawn)[1]).toBe(2);
    expect(cel(drawn)[4]).toBe(3);
    expect([0, 5, 7, 10].map(i => cel(drawn)[i])).toEqual([1, 1, 1, 1]);
    expect(cel(doc)[0]).toBe(0);
  });
});

describe('brushes, dithering and shading', () => {
  it('builds square and round brushes leaning to the top left for even sizes', () => {
    expect(brushOffsets(1)).toEqual([[0, 0]]);
    expect(brushOffsets(2)).toEqual([
      [-1, -1],
      [0, -1],
      [-1, 0],
      [0, 0],
    ]);
    expect(brushOffsets(3, 'circle')).toEqual([
      [0, -1],
      [-1, 0],
      [0, 0],
      [1, 0],
      [0, 1],
    ]);
    expect(brushOffsets(4, 'circle')).toHaveLength(12);
    expect(brushOffsets(5)).toHaveLength(25);
  });

  it('expands strokes by the brush, clips them to the canvas and to a selection predicate', () => {
    expect(strokePixels([{ x: 0, y: 0 }], 4, 4, false, false, { brush: brushOffsets(3) })).toEqual([
      [0, 0],
      [1, 0],
      [0, 1],
      [1, 1],
    ]);
    expect(
      strokePixels([{ x: 1, y: 1 }], 4, 4, false, false, { brush: brushOffsets(3), allow: (x, y) => x === y }),
    ).toEqual([
      [0, 0],
      [1, 1],
      [2, 2],
    ]);
  });

  it('aligns dither patterns to the canvas and fills gaps only with a secondary color', () => {
    const row: [number, number][] = [
      [0, 0],
      [1, 0],
      [2, 0],
      [3, 0],
    ];
    expect(patternPoints(row, 'checker', 2, null)).toEqual([
      [0, 0, 2],
      [2, 0, 2],
    ]);
    expect(patternPoints(row, 'checker', 2, 3)).toEqual([
      [0, 0, 2],
      [1, 0, 3],
      [2, 0, 2],
      [3, 0, 3],
    ]);
    const coverage = (pattern: Pattern) =>
      Array.from({ length: 16 }, (_, i) => patternAt(pattern, i % 4, Math.floor(i / 4))).filter(Boolean).length;
    expect([
      coverage('solid'),
      coverage('bayer-75'),
      coverage('checker'),
      coverage('bayer-25'),
      coverage('bayer-12'),
    ]).toEqual([16, 12, 8, 4, 2]);
  });

  it('steps opaque pixels along the palette or brightness ramp and leaves transparency alone', () => {
    const palette = ['#00000000', '#FFFFFF', '#000000', '#808080'];
    expect(shadeRamp(palette, 'palette')).toEqual([1, 2, 3]);
    expect(shadeRamp(palette, 'luminance')).toEqual([2, 3, 1]);
    const pixels = [0, 2, 3, 1];
    const region: [number, number][] = [
      [0, 0],
      [1, 0],
      [2, 0],
      [3, 0],
    ];
    expect(shadePoints(region, pixels, 4, shadeRamp(palette, 'luminance'), 1)).toEqual([
      [1, 0, 3],
      [2, 0, 1],
    ]);
    expect(shadePoints(region, pixels, 4, shadeRamp(palette, 'luminance'), -1)).toEqual([
      [2, 0, 2],
      [3, 0, 3],
    ]);
  });

  it('finds the cells of shapes once and mirrors polygons', () => {
    const square = { op: 'rect' as const, layerId: 'a', x: 1, y: 1, width: 2, height: 2, color: 0 };
    const cells = [
      [1, 1],
      [2, 1],
      [1, 2],
      [2, 2],
    ];
    expect(wrappedRegion(4, 4, [square], NO_WRAP)).toEqual(cells);
    expect(wrappedRegion(4, 4, [square, { ...square, width: 1 }], NO_WRAP)).toEqual(cells);
    expect(wrappedRegion(4, 4, [square], NO_WRAP, x => x === 1)).toEqual([
      [1, 1],
      [1, 2],
    ]);
    expect(
      mirroredShapes(
        {
          op: 'polygon',
          layerId: 'a',
          points: [
            [0, 0],
            [2, 0],
            [0, 3],
          ],
          color: 1,
        },
        8,
        8,
        true,
        false,
      )[1],
    ).toEqual({
      op: 'polygon',
      layerId: 'a',
      points: [
        [7, 0],
        [5, 0],
        [7, 3],
      ],
      color: 1,
    });
  });
});

describe('seamless drawing', () => {
  it('continues strokes on the opposite side on wrapping axes only', () => {
    expect(
      strokePixels(
        [
          { x: 4, y: 1 },
          { x: -1, y: 1 },
        ],
        4,
        2,
        false,
        false,
        { wrap: { x: true, y: false } },
      ),
    ).toEqual([
      [0, 1],
      [3, 1],
    ]);
    expect(strokePixels([{ x: 1, y: 2 }], 4, 2, false, false, { wrap: { x: true, y: false } })).toEqual([]);
    expect(strokePixels([{ x: 1, y: 2 }], 4, 2, false, false, { wrap: { x: false, y: true } })).toEqual([[1, 0]]);
  });

  it('folds shapes that cross the canvas edge back onto the canvas', () => {
    expect(
      wrappedRegion(4, 2, [{ op: 'line', layerId: 'a', x1: 2, y1: 0, x2: 5, y2: 0, color: 3 }], { x: true, y: false }),
    ).toEqual([
      [2, 0],
      [3, 0],
      [0, 0],
      [1, 0],
    ]);
    expect(
      wrappedRegion(4, 4, [{ op: 'rect', layerId: 'a', x: -1, y: -1, width: 2, height: 2, color: 1 }], {
        x: true,
        y: true,
      }).sort(),
    ).toEqual([
      [0, 0],
      [0, 3],
      [3, 0],
      [3, 3],
    ]);
    expect(
      wrappedRegion(
        4,
        4,
        [{ op: 'rect', layerId: 'a', x: -1, y: 0, width: 2, height: 1, color: 1 }],
        { x: true, y: true },
        x => x === 0,
      ),
    ).toEqual([[0, 0]]);
  });

  it('wraps a shape around a canvas whose neighbors would exceed the largest canvas', () => {
    const line = { op: 'line' as const, layerId: 'a', x1: 2999, y1: 0, x2: 3001, y2: 0, color: 1 };
    expect(wrappedRegion(3000, 3000, [line], { x: true, y: true })).toEqual([
      [2999, 0],
      [0, 0],
      [1, 0],
    ]);
  });
});
