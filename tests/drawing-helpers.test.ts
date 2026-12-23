import { describe, expect, it } from 'vitest';
import { applyOperations, createDocument } from '../web/core/engine.js';
import {
  appendStroke,
  brushOffsets,
  ditheredFill,
  mirroredShapes,
  paintedRegion,
  patternAt,
  patternPoints,
  replaceOperations,
  shadePoints,
  shadeRamp,
  strokePixels,
  wrappedRegion,
} from '../web/drawing-helpers.js';
import type { DitheredFill } from '../web/drawing-helpers.js';
import { rectSelection, selectionScope } from '../web/selection-helpers.js';
import type { Selection } from '../web/selection-helpers.js';
import type { Pattern } from '../web/drawing-helpers.js';
import type { Point } from '../web/view-helpers.js';
import { cel } from './helpers.js';

describe('color replacement', () => {
  it('replaces across 816 frame and layer pairs in one batch', () => {
    const layers = Array.from({ length: 17 }, (_, i) => ({ id: 'l' + i, name: 'Layer ' + i }));
    const frames = Array.from({ length: 48 }, (_, i) => ({ id: 'f' + i }));
    const doc = createDocument({ width: 1, height: 1, layers, frames });
    const ops = replaceOperations(doc, doc.layers, doc.frames, 0, 1, null);
    expect(ops).toHaveLength(17);
    const result = applyOperations(doc, ops, { layerIds: layers.map(layer => layer.id) });
    expect(result.document.frames.flatMap(frame => Object.values(frame.cels).map(raster => raster[0]))).toEqual(
      Array(816).fill(1),
    );
  });

  it('only includes matches inside the selection on unlocked layers', () => {
    const doc = createDocument({
      width: 2,
      height: 1,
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
    expect(strokePixels([{ x: 0, y: 1 }], 4, 4, 2, true, true)).toEqual([
      [0, 1, 2],
      [0, 2, 2],
      [3, 1, 2],
      [3, 2, 2],
    ]);
    expect(strokePixels([{ x: 2, y: 2 }], 5, 5, 2, true, true)).toEqual([[2, 2, 2]]);
    expect(strokePixels([{ x: 1, y: 2 }], 5, 5, 2, true, true)).toEqual([
      [1, 2, 2],
      [3, 2, 2],
    ]);
  });

  it('clips every reflected target to the selection', () => {
    const selection = { x: 0, y: 0, width: 2, height: 4 };
    expect(strokePixels([{ x: 0, y: 1 }], 4, 4, 2, true, true, selection)).toEqual([
      [0, 1, 2],
      [0, 2, 2],
    ]);
    expect(strokePixels([{ x: 3, y: 1 }], 4, 4, 2, true, false, selection)).toEqual([[0, 1, 2]]);
  });

  it('writes the mirrored target even if the source is already transparent or already the drawing color', () => {
    const doc = createDocument({ width: 4, height: 2 });
    const layerId = doc.layers[0].id;
    const scope = { layerIds: [layerId] };
    cel(doc, 0)[3] = 2;
    const erased = applyOperations(
      doc,
      [{ op: 'pixels', layerId, points: strokePixels([{ x: 0, y: 0 }], 4, 2, 0, true, false) }],
      scope,
    ).document;
    expect(cel(erased, 0)[3]).toBe(0);
    cel(doc, 0)[0] = 2;
    cel(doc, 0)[3] = 0;
    const drawn = applyOperations(
      doc,
      [{ op: 'pixels', layerId, points: strokePixels([{ x: 0, y: 0 }], 4, 2, 2, true, false) }],
      scope,
    ).document;
    expect(cel(drawn, 0)[3]).toBe(2);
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
    const doc = createDocument({ width: 7, height: 7 });
    const layerId = doc.layers[0].id;
    for (let y = 0; y < 7; y++)
      for (let x = 0; x < 7; x++) {
        const path: Point[] = [];
        appendStroke(path, { x: 3, y: 3 }, { x, y });
        const raster = cel(
          applyOperations(doc, [{ op: 'line', layerId, x1: 3, y1: 3, x2: x, y2: y, color: 1 }], { layerIds: [layerId] })
            .document,
        );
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
    const doc = createDocument({ width: 6, height: 3 });
    const layerId = doc.layers[0].id;
    cel(doc, 0)[1] = 2;
    cel(doc, 0)[4] = 3;
    const path: Point[] = [];
    appendStroke(path, { x: 0, y: 0 }, { x: 1, y: 0 }, true);
    appendStroke(path, { x: 1, y: 0 }, { x: 1, y: 1 }, true);
    const selection = { x: 0, y: 0, width: 6, height: 2 };
    const points = strokePixels(path, 6, 3, 1, true, false, selection);
    const drawn = applyOperations(doc, [{ op: 'pixels', layerId, points }], {
      layerIds: [layerId],
      rect: selection,
    }).document;
    expect(cel(drawn, 0)[1]).toBe(2);
    expect(cel(drawn, 0)[4]).toBe(3);
    expect([0, 5, 7, 10].map(i => cel(drawn, 0)[i])).toEqual([1, 1, 1, 1]);
    expect(cel(doc, 0)[0]).toBe(0);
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
    expect(strokePixels([{ x: 0, y: 0 }], 4, 4, 1, false, false, null, { brush: brushOffsets(3) })).toEqual([
      [0, 0, 1],
      [1, 0, 1],
      [0, 1, 1],
      [1, 1, 1],
    ]);
    expect(
      strokePixels([{ x: 1, y: 1 }], 4, 4, 1, false, false, null, { brush: brushOffsets(3), allow: (x, y) => x === y }),
    ).toEqual([
      [0, 0, 1],
      [1, 1, 1],
      [2, 2, 1],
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

  it('finds the cells shapes would paint regardless of existing colors and mirrors polygons', () => {
    const doc = createDocument({ width: 4, height: 4 });
    cel(doc, 0).fill(1);
    const layerId = doc.layers[0].id;
    expect(
      paintedRegion(doc, [{ op: 'rect', layerId, x: 1, y: 1, width: 2, height: 2, color: 0 }], layerId, 'frame-1'),
    ).toEqual([
      [1, 1],
      [2, 1],
      [1, 2],
      [2, 2],
    ]);
    expect(
      paintedRegion(
        doc,
        [{ op: 'rect', layerId, x: 1, y: 1, width: 2, height: 2, color: 0 }],
        layerId,
        'frame-1',
        x => x === 1,
      ),
    ).toEqual([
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
        1,
        false,
        false,
        null,
        { wrap: { x: true, y: false } },
      ),
    ).toEqual([
      [0, 1, 1],
      [3, 1, 1],
    ]);
    expect(strokePixels([{ x: 1, y: 2 }], 4, 2, 1, false, false, null, { wrap: { x: true, y: false } })).toEqual([]);
    expect(strokePixels([{ x: 1, y: 2 }], 4, 2, 1, false, false, null, { wrap: { x: false, y: true } })).toEqual([
      [1, 0, 1],
    ]);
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
});

describe('dithered fill', () => {
  const palette = ['#00000000', '#FF0000', '#00FF00', '#0000FF'];
  /** Paints rows of palette indices onto the base layer. */
  const drawn = (rows: string[]) =>
    applyOperations(
      createDocument({ width: rows[0].length, height: rows.length, palette }),
      [{ op: 'rows', layerId: 'base', x: 0, y: 0, rows }],
      { layerIds: ['base'] },
    ).document;
  const fill = (rows: string[], options: Partial<DitheredFill>) =>
    ditheredFill(drawn(rows), {
      layerId: 'base',
      frameId: 'frame-1',
      x: 0,
      y: 0,
      reference: 'layer',
      contiguous: true,
      selection: null,
      pattern: 'checker',
      color: 2,
      secondary: null,
      ...options,
    });
  const cells = (operations: ReturnType<typeof ditheredFill>) =>
    operations
      .flatMap(operation => (operation.op === 'pixels' ? operation.points.map(([x, y]) => `${x},${y}`) : []))
      .sort();
  /** Pixels the plain fill changes from (0, 0) with the scope the editor gives it. */
  const solid = (rows: string[], selection: Selection) => {
    const doc = drawn(rows);
    const after = applyOperations(doc, [{ op: 'fill', layerId: 'base', x: 0, y: 0, color: 2 }], {
      layerIds: ['base'],
      ...selectionScope(selection),
    }).document;
    return cel(after)
      .flatMap((index, i) => (index !== cel(doc)[i] ? [`${i % doc.width},${Math.floor(i / doc.width)}`] : []))
      .sort();
  };
  // A U of index 1: its arms meet only in the bottom row.
  const u = ['1.1..', '1.1..', '111..'];

  it('fills the same pixels as the plain fill when a selection splits a region', () => {
    const top = rectSelection({ x: 0, y: 0, width: 3, height: 2 });
    // A shaped selection over the whole canvas that leaves out the pixel joining the arms.
    const notch: Selection = {
      rect: { x: 0, y: 0, width: 5, height: 3 },
      mask: Uint8Array.from('11111' + '11111' + '10111', flag => Number(flag)),
    };
    for (const [selection, region] of [
      [top, ['0,0', '0,1']],
      [notch, ['0,0', '0,1', '0,2']],
    ] as const) {
      const dithered = fill(u, { selection, secondary: 3 });
      expect(cells(dithered)).toEqual(region);
      expect(solid(u, selection)).toEqual(region);
      // The batch stays inside the scope the editor sends with it.
      expect(() =>
        applyOperations(drawn(u), dithered, { layerIds: ['base'], ...selectionScope(selection) }),
      ).not.toThrow();
    }
  });

  it('colors the region without a selection as before', () => {
    const rows = ['11.1', '1..1', '..1.'];
    expect(fill(rows, { secondary: 3 })).toEqual([
      {
        op: 'pixels',
        layerId: 'base',
        frameId: 'frame-1',
        points: [
          [0, 0, 2],
          [1, 0, 3],
          [0, 1, 3],
        ],
      },
    ]);
    expect(fill(rows, { contiguous: false })).toEqual([
      {
        op: 'pixels',
        layerId: 'base',
        frameId: 'frame-1',
        points: [
          [0, 0, 2],
          [3, 1, 2],
          [2, 2, 2],
        ],
      },
    ]);
    expect(fill(rows, { reference: 'composite', contiguous: false })).toEqual(fill(rows, { contiguous: false }));
  });

  it('still applies the pattern to the region', () => {
    const selection = rectSelection({ x: 0, y: 0, width: 3, height: 2 });
    expect(fill(u, { selection, pattern: 'lines-h' })).toEqual([
      { op: 'pixels', layerId: 'base', frameId: 'frame-1', points: [[0, 0, 2]] },
    ]);
    expect(fill(u, { selection, pattern: 'lines-h', secondary: 3 })).toEqual([
      {
        op: 'pixels',
        layerId: 'base',
        frameId: 'frame-1',
        points: [
          [0, 0, 2],
          [0, 1, 3],
        ],
      },
    ]);
    expect(fill(u, { pattern: 'diagonal' })).toEqual([
      {
        op: 'pixels',
        layerId: 'base',
        frameId: 'frame-1',
        points: [
          [0, 0, 2],
          [2, 2, 2],
        ],
      },
    ]);
    // A plain fill with the region's own color changes nothing; the pattern still lays the secondary color into the gaps.
    expect(fill(u, { selection, color: 1, secondary: 3 })).toEqual([
      {
        op: 'pixels',
        layerId: 'base',
        frameId: 'frame-1',
        points: [
          [0, 0, 1],
          [0, 1, 3],
        ],
      },
    ]);
  });
});
