import { describe, expect, it } from 'vitest';
import { createDocument } from '../web/core/engine.js';
import { missingCombinations } from '../web/core/tiles.js';
import type { EditScope, Operation, PixelDocument } from '../web/core/types.js';
import { rectSelection, selectionScope } from '../web/selection-helpers.js';
import type { Selection } from '../web/selection-helpers.js';
import { cel, changes, get, make, palette, points, rowsOf, run, setCel } from './helpers.js';

/** Transparency plus `count` distinct opaque colors. */
const big = (count: number) => [
  '#00000000',
  ...Array.from({ length: count }, (_, i) => `#${(i + 1).toString(16).padStart(6, '0')}`),
];

const ramped = createDocument({
  width: 4,
  height: 4,
  palette: ['#00000000', '#301010', '#803030', '#F08080', '#FFFFFF'],
  ramps: [{ name: 'red', indices: [1, 2, 3] }],
});

describe('deterministic drawing', () => {
  it('replays line, rectangle, ellipse, polygon and patch without changing the input', () => {
    const doc = make(8, 8);
    const before = structuredClone(doc);
    const operations: Operation[] = [
      { op: 'line', layerId: 'base', x1: 0, y1: 0, x2: 7, y2: 7, color: 1 },
      { op: 'rect', layerId: 'base', x: 1, y: 1, width: 4, height: 3, color: 2, filled: false },
      { op: 'ellipse', layerId: 'base', x: 4, y: 0, width: 4, height: 5, color: 3 },
      {
        op: 'polygon',
        layerId: 'base',
        points: [
          [0, 5],
          [3, 5],
          [0, 7],
        ],
        color: 2,
      },
      { op: 'patch', layerId: 'base', x: 6, y: 6, width: 2, height: 2, pixels: [1, 2, 3, 0] },
    ];
    const a = run(doc, operations);
    const b = run(doc, operations);
    expect(a).toEqual(b);
    expect(doc).toEqual(before);
    expect(get(a, 7, 7)).toBe(0);
    expect(get(a, 6, 7)).toBe(3);
  });

  it('draws and moves pixels on a canvas thousands of pixels wide', () => {
    const doc = make(5000, 2);
    const painted = run(doc, [points(Array.from({ length: 5000 }, (_, x) => [x, 0, 1]))]);
    expect(changes(doc, painted)).toHaveLength(5000);
    const moved = run(painted, [
      { op: 'move', layerId: 'base', dx: -4999, dy: 1, rect: { x: 4999, y: 0, width: 1, height: 1 } },
    ]);
    expect(get(moved, 0, 1)).toBe(1);
    expect(get(moved, 4999, 0)).toBe(0);
  });

  it('writes compact rows identically to patch and keeps pixels under "." in over mode', () => {
    const pixels = [1, 0, 3, 2, 2, 0];
    const patched = run(make(), [{ op: 'patch', layerId: 'base', x: 1, y: 1, width: 3, height: 2, pixels }]);
    const rows = run(make(), [{ op: 'rows', layerId: 'base', x: 1, y: 1, rows: ['1.3', '22.'] }]);
    expect(rows).toEqual(patched);
    const over = run(patched, [{ op: 'rows', layerId: 'base', x: 1, y: 1, rows: ['..2', '.3.'], mode: 'over' }]);
    expect(cel(over, 0).slice(4, 12)).toEqual([0, 1, 0, 2, 0, 2, 3, 0]);
    const wide = createDocument({
      width: 2,
      height: 1,
      palette: ['#00000000', ...Array.from({ length: 32 }, (_, i) => `#0000${(i + 1).toString(16).padStart(2, '0')}`)],
    });
    expect(cel(run(wide, [{ op: 'rows', layerId: 'base', x: 0, y: 0, rows: ['aw'] }]), 0)).toEqual([10, 32]);
  });

  it('writes indices above 32 with hex rows, ".." or "00" as transparency', () => {
    const doc = createDocument({ width: 3, height: 2, palette: big(255) });
    const hex = run(doc, [{ op: 'rows', layerId: 'base', x: 0, y: 0, rows: ['ff2101', '..00A0'], encoding: 'hex' }]);
    expect(cel(hex, 0)).toEqual([255, 33, 1, 0, 0, 160]);
    const over = run(hex, [
      { op: 'rows', layerId: 'base', x: 0, y: 0, rows: ['..0280', '7f....'], encoding: 'hex', mode: 'over' },
    ]);
    expect(cel(over, 0)).toEqual([255, 2, 128, 127, 0, 160]);
    expect(() => run(doc, [{ op: 'rows', layerId: 'base', x: 0, y: 0, rows: ['fff'], encoding: 'hex' }])).toThrow(
      'INVALID_ROWS',
    );
    expect(() => run(doc, [{ op: 'rows', layerId: 'base', x: 0, y: 0, rows: ['g1'], encoding: 'hex' }])).toThrow(
      'INVALID_ROWS',
    );
    expect(() =>
      run(doc, [{ op: 'rows', layerId: 'base', x: 0, y: 0, rows: ['1'], encoding: 'wide' } as unknown as Operation]),
    ).toThrow('INVALID_OPERATION');
    expect(() =>
      run(createDocument({ width: 2, height: 1, palette: big(40) }), [
        { op: 'rows', layerId: 'base', x: 0, y: 0, rows: ['29'], encoding: 'hex' },
      ]),
    ).toThrow('INVALID_COLOR');
  });

  it('rejects malformed, unknown, out-of-palette or clipped rows atomically', () => {
    expect(() => run(make(), [{ op: 'rows', layerId: 'base', x: 0, y: 0, rows: ['11', '1'] }])).toThrow('INVALID_ROWS');
    expect(() => run(make(), [{ op: 'rows', layerId: 'base', x: 0, y: 0, rows: ['1A'] }])).toThrow('INVALID_ROWS');
    expect(() => run(make(), [{ op: 'rows', layerId: 'base', x: 0, y: 0, rows: [] }])).toThrow('INVALID_ROWS');
    expect(() => run(make(), [{ op: 'rows', layerId: 'base', x: 0, y: 0, rows: ['4'] }])).toThrow('INVALID_COLOR');
    expect(() => run(make(), [{ op: 'rows', layerId: 'base', x: 3, y: 0, rows: ['11'] }])).toThrow('INVALID_RECT');
    expect(() =>
      run(make(), [{ op: 'rows', layerId: 'base', x: 0, y: 0, rows: ['1'], mode: 'under' } as unknown as Operation]),
    ).toThrow('INVALID_OPERATION');
    expect(() =>
      run(make(), [{ op: 'rows', layerId: 'base', x: 0, y: 0, rows: ['1'] }], {
        layerIds: ['base'],
        rect: { x: 1, y: 1, width: 1, height: 1 },
      }),
    ).toThrow('SCOPE_VIOLATION');
  });

  it('uses exact Bresenham pixels for a line', () => {
    const doc = run(make(), [{ op: 'line', layerId: 'base', x1: 0, y1: 0, x2: 3, y2: 3, color: 1 }]);
    expect(cel(doc, 0)).toEqual([1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1]);
  });

  it('fills four connected cells only, including a selection boundary', () => {
    const initial = run(make(3, 3), [
      { op: 'patch', layerId: 'base', x: 0, y: 0, width: 3, height: 3, pixels: [0, 1, 0, 1, 0, 1, 0, 1, 0] },
    ]);
    const filled = run(initial, [{ op: 'fill', layerId: 'base', x: 0, y: 0, color: 2 }]);
    expect(get(filled, 0, 0)).toBe(2);
    expect(get(filled, 1, 1)).toBe(0);
    const selected = run(make(), [{ op: 'fill', layerId: 'base', x: 1, y: 1, color: 2 }], {
      layerIds: ['base'],
      rect: { x: 1, y: 1, width: 2, height: 2 },
    });
    expect(changes(make(), selected)).toHaveLength(4);
    expect(get(selected, 0, 0)).toBe(0);
  });

  it('fills a million-pixel document with an independent result', () => {
    const doc = make(1024, 1024);
    const filled = run(doc, [{ op: 'fill', layerId: 'base', x: 1023, y: 1023, color: 2 }]);
    expect(cel(filled, 0).every(value => value === 2)).toBe(true);
    expect(cel(doc, 0).every(value => value === 0)).toBe(true);
  });

  it('fills disconnected equal indices globally within the selection', () => {
    const doc = run(make(5, 1), [
      points([
        [0, 0, 1],
        [2, 0, 1],
        [4, 0, 1],
      ]),
    ]);
    const selected = run(doc, [{ op: 'fill', layerId: 'base', x: 2, y: 0, color: 2, contiguous: false }], {
      layerIds: ['base'],
      rect: { x: 1, y: 0, width: 4, height: 1 },
    });
    expect(cel(selected, 0)).toEqual([1, 0, 2, 0, 2]);
    expect(cel(doc, 0)).toEqual([1, 0, 1, 0, 1]);
    expect(changes(doc, selected)).toHaveLength(2);
  });

  it('fills a blank layer inside a separate visible outline without changing the reference layer', () => {
    const doc = createDocument({
      width: 5,
      height: 3,
      palette,
      layers: [
        { id: 'color', name: 'Color' },
        { id: 'outline', name: 'Outline' },
      ],
    });
    const outlined = run(doc, [
      { op: 'rect', layerId: 'outline', x: 0, y: 0, width: 5, height: 3, color: 1, filled: false },
    ]);
    const before = structuredClone(outlined);
    const filled = run(outlined, [{ op: 'fill', layerId: 'color', x: 1, y: 1, color: 2, reference: 'composite' }], {
      layerIds: ['color'],
    });
    expect(cel(filled, 0)).toEqual([0, 0, 0, 0, 0, 0, 2, 2, 2, 0, 0, 0, 0, 0, 0]);
    expect(filled.layers[1]).toEqual(before.layers[1]);
    expect(cel(filled, 1)).toEqual(cel(before, 1));
    expect(outlined).toEqual(before);
    const layerOnly = run(outlined, [{ op: 'fill', layerId: 'color', x: 1, y: 1, color: 2 }], { layerIds: ['color'] });
    expect(changes(outlined, layerOnly)).toHaveLength(15);
  });

  it('samples topmost visible indices through transparency even when paint matches the sampled color', () => {
    const doc = createDocument({
      width: 4,
      height: 1,
      palette,
      layers: [
        { id: 'background', name: 'Background' },
        { id: 'paint', name: 'Paint' },
        { id: 'cover', name: 'Cover' },
        { id: 'hidden', name: 'Hidden' },
      ],
    });
    setCel(doc, 0, [1, 1, 1, 1]);
    setCel(doc, 2, [0, 2, 0, 2]);
    setCel(doc, 3, [3, 3, 3, 3]);
    doc.layers[3].visible = false;
    const operation: Operation = { op: 'fill', layerId: 'paint', x: 0, y: 0, color: 1, reference: 'composite' };
    expect(cel(run(doc, [operation], { layerIds: ['paint'] }), 1)).toEqual([1, 0, 0, 0]);
    const global = run(doc, [{ ...operation, contiguous: false }], { layerIds: ['paint'] });
    expect(cel(global, 1)).toEqual([1, 0, 1, 0]);
    expect(global.layers).toEqual(doc.layers);
    expect(Object.entries(global.frames[0].cels).filter(([id]) => id !== 'paint')).toEqual(
      Object.entries(doc.frames[0].cels).filter(([id]) => id !== 'paint'),
    );
    const selected = run(doc, [{ ...operation, x: 2, contiguous: false }], {
      layerIds: ['paint'],
      rect: { x: 1, y: 0, width: 3, height: 1 },
    });
    expect(cel(selected, 1)).toEqual([0, 0, 1, 0]);
  });

  it('keeps composite flood traversal inside the edit rectangle and respects target locks', () => {
    const doc = make();
    const operation: Operation = { op: 'fill', layerId: 'base', x: 1, y: 1, color: 2, reference: 'composite' };
    const selected = run(doc, [operation], { layerIds: ['base'], rect: { x: 1, y: 1, width: 2, height: 2 } });
    expect(rowsOf(selected)).toEqual(['....', '.22.', '.22.', '....']);
    expect(() => run(doc, [operation], { layerIds: ['base'], rect: { x: 0, y: 0, width: 1, height: 1 } })).toThrow(
      'SCOPE_VIOLATION',
    );
    doc.layers[0].locked = true;
    expect(() => run(doc, [operation])).toThrow('LAYER_LOCKED');
  });

  it('adds exactly one eight-neighbor outline without expanding the source repeatedly', () => {
    const doc = run(make(5, 5), [points([[2, 2, 1]]), { op: 'outline', layerId: 'base', color: 2 }]);
    expect(cel(doc, 0).filter(color => color === 2)).toHaveLength(8);
    expect(get(doc, 2, 2)).toBe(1);
    expect(get(doc, 0, 0)).toBe(0);
  });

  it('rejects unsafe, fractional, off-canvas or malformed point/patch operations', () => {
    expect(() => run(make(), [points([[4, 0, 1]])])).toThrow('OUT_OF_BOUNDS');
    expect(() => run(make(), [points([[0.5, 0, 1]])])).toThrow('INVALID_COORDINATE');
    expect(() => run(make(), [points([[0, 0, 9]])])).toThrow('INVALID_COLOR');
    expect(() => run(make(), [points([[Number.MAX_SAFE_INTEGER + 1, 0, 1]])])).toThrow('INVALID_COORDINATE');
    expect(() => run(make(), [points([])])).toThrow('INVALID_POINTS');
    expect(() =>
      run(make(), [{ op: 'line', layerId: 'base', x1: 0, y1: 0, x2: Number.MAX_SAFE_INTEGER, y2: 0, color: 0 }]),
    ).toThrow('OUT_OF_BOUNDS');
    expect(() => run(make(), [{ op: 'patch', layerId: 'base', x: 0, y: 0, width: 2, height: 2, pixels: [1] }])).toThrow(
      'INVALID_PATCH',
    );
    expect(() =>
      run(make(), [{ op: 'patch', layerId: 'base', x: 0, y: 0, width: 1, height: 1, pixels: new Array(1) }]),
    ).toThrow('INVALID_COLOR');
    expect(() =>
      run(make(), [
        { op: 'fill', layerId: 'base', x: 0, y: 0, color: 1, reference: 'unknown' } as unknown as Operation,
      ]),
    ).toThrow('INVALID_OPERATION');
    expect(() =>
      run(make(), [{ op: 'fill', layerId: 'base', x: 0, y: 0, color: 1, contiguous: 1 } as unknown as Operation]),
    ).toThrow('INVALID_OPERATION');
  });

  it('draws polygon outlines without filling the interior', () => {
    const doc = run(make(5, 5), [
      {
        op: 'polygon',
        layerId: 'base',
        points: [
          [0, 0],
          [4, 0],
          [4, 4],
          [0, 4],
        ],
        color: 1,
        filled: false,
      },
    ]);
    expect(cel(doc, 0).filter(Boolean)).toHaveLength(16);
    expect(get(doc, 2, 2)).toBe(0);
  });

  it('outlines four-neighbor, inside a rect and around the visible composite on another layer', () => {
    const dot = run(make(5, 5), [points([[2, 2, 1]])]);
    const plus = run(dot, [{ op: 'outline', layerId: 'base', color: 2, corners: false }]);
    expect(cel(plus, 0).filter(color => color === 2)).toHaveLength(4);
    const half = run(dot, [{ op: 'outline', layerId: 'base', color: 2, rect: { x: 0, y: 0, width: 5, height: 2 } }]);
    expect(cel(half, 0).filter(color => color === 2)).toHaveLength(3);
    let doc = createDocument({
      width: 5,
      height: 5,
      palette,
      layers: [
        { id: 'line', name: 'Line' },
        { id: 'art', name: 'Art' },
      ],
    });
    doc = run(doc, [points([[2, 2, 1]], 'art'), { op: 'outline', layerId: 'line', color: 3, reference: 'composite' }]);
    expect(cel(doc, 0).filter(color => color === 3)).toHaveLength(8);
    expect(cel(doc, 1).filter(Boolean)).toHaveLength(1);
  });

  it('dithers fills and shapes with the patterns of the editor', () => {
    const checker = run(make(), [
      { op: 'fill', layerId: 'base', x: 0, y: 0, color: 1, pattern: 'checker', secondary: 2 },
    ]);
    expect(rowsOf(checker)).toEqual(['1212', '2121', '1212', '2121']);
    const lines = run(checker, [
      { op: 'rect', layerId: 'base', x: 0, y: 0, width: 4, height: 2, color: 3, pattern: 'lines-v' },
    ]);
    expect(rowsOf(lines)).toEqual(['3232', '3131', '1212', '2121']);
    // A plain fill with the color under the start point changes nothing; a pattern still fills its gaps.
    const gaps = run(make(), [{ op: 'fill', layerId: 'base', x: 0, y: 0, color: 0, pattern: 'checker', secondary: 1 }]);
    expect(rowsOf(gaps)).toEqual(['.1.1', '1.1.', '.1.1', '1.1.']);
    const ring = run(make(), [
      { op: 'ellipse', layerId: 'base', x: 0, y: 0, width: 4, height: 4, color: 3, pattern: 'bayer-25', secondary: 1 },
    ]);
    expect(rowsOf(ring)).toEqual(['.13.', '1111', '3131', '.11.']);
  });

  it('draws pixel-perfect Bézier curves whose control points may lie off the canvas', () => {
    const doc = make(8, 8);
    const arc = run(doc, [
      {
        op: 'curve',
        layerId: 'base',
        points: [
          [0, 7],
          [0, 0],
          [7, 0],
        ],
        color: 1,
      },
    ]);
    expect(rowsOf(arc)).toEqual([
      '....1111',
      '...1....',
      '..1.....',
      '.1......',
      '.1......',
      '1.......',
      '1.......',
      '1.......',
    ]);
    const cubic = run(doc, [
      {
        op: 'curve',
        layerId: 'base',
        points: [
          [0, 7],
          [0, 0],
          [7, 7],
          [7, 0],
        ],
        color: 1,
      },
    ]);
    expect(rowsOf(cubic)).toEqual([
      '.......1',
      '.......1',
      '......1.',
      '....11..',
      '..11....',
      '.1......',
      '1.......',
      '1.......',
    ]);
    const wide = [
      {
        op: 'curve',
        layerId: 'base',
        points: [
          [0, 7],
          [-4, -4],
          [7, 0],
        ],
        color: 1,
      } as Operation,
    ];
    expect(() => run(doc, wide)).toThrow('OUT_OF_BOUNDS');
    const clipped = run(doc, [{ ...wide[0], clip: true } as Operation]);
    expect(rowsOf(clipped)).toEqual([
      '1.....11',
      '........',
      '........',
      '........',
      '........',
      '........',
      '1.......',
      '1.......',
    ]);
    expect(() =>
      run(doc, [
        {
          op: 'curve',
          layerId: 'base',
          points: [
            [0, 7],
            [-9, 0],
            [7, 0],
          ],
          color: 1,
        },
      ]),
    ).toThrow(
      'OUT_OF_BOUNDS: operations[0] (curve): Curve points may lie at most one canvas size beyond the 8×8 canvas.',
    );
    expect(() =>
      run(doc, [
        {
          op: 'curve',
          layerId: 'base',
          points: [
            [0, 0],
            [7, 7],
          ],
          color: 1,
        },
      ]),
    ).toThrow('INVALID_POINTS: operations[0] (curve): Curves need 3 points (quadratic) or 4 points (cubic).');
  });

  it('fills a box with an even or dithered gradient, optionally only over opaque pixels', () => {
    const doc = make(4, 8);
    const box: Extract<Operation, { op: 'gradient' }> = {
      op: 'gradient',
      layerId: 'base',
      x: 0,
      y: 0,
      width: 4,
      height: 8,
      colors: [1, 2, 3],
    };
    expect(rowsOf(run(doc, [{ ...box, dither: false }]))).toEqual([
      '1111',
      '1111',
      '1111',
      '2222',
      '2222',
      '2222',
      '3333',
      '3333',
    ]);
    const bands = { ...box, dither: false, height: 1, direction: 'right' as const };
    expect(rowsOf(run(make(12, 1), [{ ...bands, width: 12 }]))).toEqual(['111122223333']);
    expect(rowsOf(run(make(2, 1), [{ ...bands, width: 2 }]))).toEqual(['13']);
    expect(rowsOf(run(doc, [box]))).toEqual(['1111', '1211', '2122', '1222', '3232', '2323', '3333', '3333']);
    expect(rowsOf(run(doc, [{ ...box, colors: [1, 3], direction: 'left', dither: false }]))).toEqual(
      new Array(8).fill('3311'),
    );
    const shape = run(doc, [{ op: 'rect', layerId: 'base', x: 1, y: 0, width: 2, height: 8, color: 1 }]);
    expect(rowsOf(run(shape, [{ ...box, colors: [2, 3], dither: false, preserveTransparency: true }]))).toEqual([
      '.22.',
      '.22.',
      '.22.',
      '.22.',
      '.33.',
      '.33.',
      '.33.',
      '.33.',
    ]);
    expect(() => run(doc, [{ ...box, colors: [1] }])).toThrow(
      'INVALID_COLORS: operations[0] (gradient): A gradient needs 2..16 colors.',
    );
  });

  it('outlines a shape with darker shades of the ramp colors it touches', () => {
    const doc = run(ramped, [
      { op: 'rect', layerId: 'base', x: 1, y: 1, width: 2, height: 1, color: 3 },
      points([[2, 2, 4]]),
    ]);
    const outlined = run(doc, [{ op: 'outline', layerId: 'base', darken: 1, color: 1, corners: false }]);
    // Sides before corners and the top side first: (1, 2) takes the darker shade of the 3 above it, not the 4 beside it.
    expect(rowsOf(outlined)).toEqual(['.22.', '2332', '.241', '..1.']);
    expect(rowsOf(run(doc, [{ op: 'outline', layerId: 'base', darken: 9, color: 2, corners: false }]))).toEqual([
      '.11.',
      '1331',
      '.142',
      '..2.',
    ]);
    expect(() => run(doc, [{ op: 'outline', layerId: 'base', darken: 1 }])).toThrow(
      'NO_RAMP: operations[0] (outline): Palette index 4 is in no ramp; add it to a ramp with palette_names or pass color as a fallback.',
    );
    expect(() => run(doc, [{ op: 'outline', layerId: 'base' }])).toThrow(
      'INVALID_OPERATION: operations[0] (outline): Outline needs color, or darken to shade each outline pixel from the ramp of its neighbor.',
    );
  });
});

describe('patterned fill', () => {
  /** A document from rows of palette indices. */
  const drawn = (rows: string[]) =>
    run(make(rows[0].length, rows.length), [{ op: 'rows', layerId: 'base', x: 0, y: 0, rows }]);
  const fill = (rows: string[], options: Partial<Extract<Operation, { op: 'fill' }>>, selection?: Selection) =>
    rowsOf(
      run(drawn(rows), [{ op: 'fill', layerId: 'base', x: 0, y: 0, color: 2, pattern: 'checker', ...options }], {
        layerIds: ['base'],
        ...(selection ? selectionScope(selection) : {}),
      }),
    );
  // A U of index 1: its arms meet only in the bottom row.
  const u = ['1.1..', '1.1..', '111..'];
  const top = rectSelection({ x: 0, y: 0, width: 3, height: 2 });

  it('fills the same pixels as the plain fill when a selection splits a region', () => {
    // A shaped selection over the whole canvas that leaves out the pixel joining the arms.
    const notch: Selection = {
      rect: { x: 0, y: 0, width: 5, height: 3 },
      mask: Uint8Array.from('11111' + '11111' + '10111', flag => Number(flag)),
    };
    expect(fill(u, { pattern: 'solid' }, top)).toEqual(['2.1..', '2.1..', '111..']);
    expect(fill(u, { secondary: 3 }, top)).toEqual(['2.1..', '3.1..', '111..']);
    expect(fill(u, { pattern: 'solid' }, notch)).toEqual(['2.1..', '2.1..', '211..']);
    expect(fill(u, { secondary: 3 }, notch)).toEqual(['2.1..', '3.1..', '211..']);
  });

  it('fills connected or all pixels of the color without a selection', () => {
    const rows = ['11.1', '1..1', '..1.'];
    expect(fill(rows, { secondary: 3 })).toEqual(['23.1', '3..1', '..1.']);
    expect(fill(rows, { contiguous: false })).toEqual(['21.1', '1..2', '..2.']);
    expect(fill(rows, { reference: 'composite', contiguous: false })).toEqual(['21.1', '1..2', '..2.']);
  });

  it('keeps the pattern aligned to the canvas, also over its own color', () => {
    expect(fill(u, { pattern: 'lines-h' }, top)).toEqual(['2.1..', '1.1..', '111..']);
    expect(fill(u, { pattern: 'lines-h', secondary: 3 }, top)).toEqual(['2.1..', '3.1..', '111..']);
    expect(fill(u, { pattern: 'diagonal' })).toEqual(['2.1..', '1.1..', '112..']);
    // A plain fill with the region's own color changes nothing; the pattern still lays the secondary color into the gaps.
    expect(fill(u, { pattern: 'lines-h', color: 1, secondary: 3 }, top)).toEqual(['1.1..', '3.1..', '111..']);
  });
});

describe('drawing beyond the canvas edge', () => {
  it('clips shapes at the canvas edge only on request', () => {
    const doc = make();
    expect(() => run(doc, [{ op: 'rect', layerId: 'base', x: 2, y: 2, width: 4, height: 4, color: 1 }])).toThrow(
      'INVALID_RECT: operations[0] (rect): Rectangle (x 2, y 2, 4×4) must have positive integer dimensions inside the 4×4 canvas.',
    );
    const clipped = run(doc, [
      { op: 'rect', layerId: 'base', x: 2, y: 2, width: 4, height: 4, color: 1, clip: true },
      { op: 'line', layerId: 'base', x1: -2, y1: 0, x2: 5, y2: 0, color: 2, clip: true },
    ]);
    expect(rowsOf(clipped)).toEqual(['2222', '....', '..11', '..11']);
    expect(() =>
      run(doc, [{ op: 'rect', layerId: 'base', x: 6, y: 0, width: 4, height: 1, color: 1, clip: true }]),
    ).toThrow(
      'INVALID_RECT: operations[0] (rect): Rectangle (x 6, y 0, 4×1) must have positive integer dimensions and reach at most one canvas size beyond the 4×4 canvas with clip.',
    );
    expect(() => run(doc, [{ op: 'line', layerId: 'base', x1: -2, y1: 0, x2: 3, y2: 0, color: 2 }])).toThrow(
      'OUT_OF_BOUNDS: operations[0] (line): Line endpoints must be inside the canvas.',
    );
    expect(() => run(doc, [{ op: 'pixels', layerId: 'base', points: [[-5, 0, 1]], clip: true }])).toThrow(
      'OUT_OF_BOUNDS: operations[0] (pixels): With clip, points may lie at most one canvas size beyond the 4×4 canvas.',
    );
  });

  it('bounds computed destinations even with clipping and keeps a rejected move atomic', () => {
    const doc = run(make(), [points([[3, 1, 1]])]);
    for (const op of ['move', 'copy', 'stamp'] as const) {
      expect(() => run(doc, [{ op, layerId: 'base', dx: 5, dy: 0, clip: true }])).toThrow(
        `OUT_OF_BOUNDS: operations[0] (${op}): With clip, points may lie at most one canvas size beyond the 4×4 canvas.`,
      );
      expect(get(doc, 3, 1)).toBe(1);
      expect(get(run(doc, [{ op, layerId: 'base', dx: 4, dy: 0, clip: true }]), 3, 1)).toBe(op === 'move' ? 0 : 1);
    }
    expect(() => run(make(), [{ op: 'stamp', layerId: 'base', dx: -5, clip: true }])).toThrow('OUT_OF_BOUNDS');
    const tall = run(make(2, 5), [points([[0, 0, 1]])]);
    expect(() => run(tall, [{ op: 'rotate', layerId: 'base', turns: 1, clip: true }])).toThrow('OUT_OF_BOUNDS');
  });
});

describe('moving, turning and stamping', () => {
  it('moves overlapping rectangles from a stable source snapshot and clears the source', () => {
    const doc = run(make(), [
      points([
        [0, 0, 1],
        [1, 0, 2],
      ]),
    ]);
    const moved = run(doc, [{ op: 'move', layerId: 'base', dx: 1, dy: 0, rect: { x: 0, y: 0, width: 2, height: 1 } }]);
    expect(cel(moved, 0).slice(0, 4)).toEqual([0, 1, 2, 0]);
    const copied = run(doc, [{ op: 'copy', layerId: 'base', dx: 0, dy: 1, rect: { x: 0, y: 0, width: 2, height: 1 } }]);
    expect(cel(copied, 0).slice(0, 6)).toEqual([1, 2, 0, 0, 1, 2]);
  });

  it('rejects clipped opaque transforms atomically but permits discarded transparent padding', () => {
    const doc = run(make(), [points([[3, 0, 1]])]);
    const before = structuredClone(doc);
    for (const op of ['move', 'copy'] as const)
      expect(() => run(doc, [{ op, layerId: 'base', dx: 1, dy: 0 }])).toThrow('OUT_OF_BOUNDS');
    expect(doc).toEqual(before);
    const small = run(make(), [points([[0, 0, 1]])]);
    expect(get(run(small, [{ op: 'move', layerId: 'base', dx: 1, dy: 0 }]), 1, 0)).toBe(1);
  });

  it('flips a selection and rotates clockwise at its origin into swapped dimensions', () => {
    const doc = run(make(), [
      { op: 'patch', layerId: 'base', x: 0, y: 0, width: 2, height: 3, pixels: [1, 2, 3, 0, 2, 1] },
    ]);
    const rotated = run(doc, [{ op: 'rotate', layerId: 'base', turns: 1, rect: { x: 0, y: 0, width: 2, height: 3 } }]);
    expect(cel(rotated, 0).slice(0, 4)).toEqual([2, 3, 1, 0]);
    expect(cel(rotated, 0).slice(4, 8)).toEqual([1, 0, 2, 0]);
    expect(cel(rotated, 0).slice(8, 12)).toEqual([0, 0, 0, 0]);
    const flipped = run(doc, [{ op: 'flip', layerId: 'base', axis: 'x', rect: { x: 0, y: 0, width: 2, height: 3 } }]);
    expect(cel(flipped, 0).slice(0, 4)).toEqual([2, 1, 0, 0]);
    const halfTurn = run(doc, [{ op: 'rotate', layerId: 'base', turns: 2, rect: { x: 0, y: 0, width: 2, height: 3 } }]);
    expect(cel(halfTurn, 0).slice(0, 4)).toEqual([1, 2, 0, 0]);
    expect(cel(halfTurn, 0).slice(4, 8)).toEqual([0, 3, 0, 0]);
    const counterClockwise = run(doc, [
      { op: 'rotate', layerId: 'base', turns: 3, rect: { x: 0, y: 0, width: 2, height: 3 } },
    ]);
    expect(cel(counterClockwise, 0).slice(0, 4)).toEqual([2, 0, 1, 0]);
    expect(cel(counterClockwise, 0).slice(4, 8)).toEqual([1, 3, 2, 0]);
    const verticalFlip = run(doc, [
      { op: 'flip', layerId: 'base', axis: 'y', rect: { x: 0, y: 0, width: 2, height: 3 } },
    ]);
    expect(cel(verticalFlip, 0).slice(0, 4)).toEqual([2, 1, 0, 0]);
  });

  it('mirrors one half onto the other and keeps the middle of an odd size', () => {
    const doc = run(make(), [
      { op: 'patch', layerId: 'base', x: 0, y: 0, width: 4, height: 2, pixels: [1, 2, 3, 0, 2, 2, 0, 0] },
    ]);
    const mirrored = (from: 'left' | 'right' | 'top' | 'bottom', width: number) =>
      cel(run(doc, [{ op: 'mirror', layerId: 'base', from, rect: { x: 0, y: 0, width, height: 2 } }]), 0).slice(0, 8);
    expect(mirrored('left', 4)).toEqual([1, 2, 2, 1, 2, 2, 2, 2]);
    expect(mirrored('right', 4)).toEqual([0, 3, 3, 0, 0, 0, 0, 0]);
    expect(mirrored('top', 4)).toEqual([1, 2, 3, 0, 1, 2, 3, 0]);
    expect(mirrored('bottom', 4)).toEqual([2, 2, 0, 0, 2, 2, 0, 0]);
    expect(mirrored('left', 3)).toEqual([1, 2, 1, 0, 2, 2, 2, 0]);
  });

  it('turns a drawing by any angle around a pivot, without new colors', () => {
    const doc = run(make(9, 9), [
      { op: 'rect', layerId: 'base', x: 4, y: 1, width: 1, height: 7, color: 1 },
      { op: 'pixels', layerId: 'base', points: [[4, 1, 2]] },
    ]);
    const turned = (degrees: number, pivot?: [number, number]) =>
      run(doc, [{ op: 'rotate_free', layerId: 'base', degrees, pivot }]);
    expect(turned(0)).toEqual(doc);
    const diagonal = turned(45);
    for (let i = 2; i <= 6; i++) expect(get(diagonal, 8 - i, i)).toBe(i === 2 ? 2 : 1);
    expect(new Set(cel(diagonal, 0))).toEqual(new Set([0, 1, 2]));
    expect(get(turned(90, [4.5, 4.5]), 7, 4)).toBe(2);
    expect(() => turned(400)).toThrow('degrees must be a number from -360 to 360.');
  });

  it('offsets a region with wrap-around', () => {
    const doc = run(make(4, 1), [
      points([
        [0, 0, 1],
        [3, 0, 2],
      ]),
    ]);
    expect(cel(run(doc, [{ op: 'shift', layerId: 'base', dx: 1, dy: 0 }]), 0)).toEqual([2, 1, 0, 0]);
    expect(
      cel(run(doc, [{ op: 'shift', layerId: 'base', dx: -1, dy: 3, rect: { x: 0, y: 0, width: 2, height: 1 } }]), 0),
    ).toEqual([0, 1, 0, 2]);
  });

  it('reads a raster the same batch has already written', () => {
    const doc = make(4, 1);
    const batch: Operation[] = [
      points([
        [0, 0, 1],
        [1, 0, 2],
      ]),
      { op: 'shift', layerId: 'base', dx: 1, dy: 0 },
      { op: 'stamp', layerId: 'base', dx: 1, rect: { x: 0, y: 0, width: 3, height: 1 } },
      { op: 'flip', layerId: 'base', axis: 'x' },
    ];
    expect(rowsOf(run(doc, batch))).toEqual(['211.']);
    expect(rowsOf(doc)).toEqual(['....']);
  });

  it('stamps regions across frames and layers in over and replace mode', () => {
    let doc = createDocument({
      width: 4,
      height: 2,
      palette,
      layers: [
        { id: 'body', name: 'Body' },
        { id: 'sword', name: 'Sword' },
      ],
      frames: [{ id: 'idle_1' }, { id: 'idle_2' }, { id: 'idle_3' }],
    });
    doc = run(doc, [
      { op: 'rows', layerId: 'body', frameId: 'idle_1', x: 0, y: 0, rows: ['12..', '.3..'] },
      { op: 'rows', layerId: 'sword', frameId: 'idle_2', x: 0, y: 0, rows: ['....', '2222'] },
    ]);
    const over = run(
      doc,
      [
        {
          op: 'stamp',
          layerId: 'sword',
          frameId: 'idle_2',
          sourceLayerId: 'body',
          sourceFrameId: 'idle_1',
          rect: { x: 0, y: 0, width: 2, height: 2 },
          dx: 1,
          dy: 0,
        },
      ],
      { layerIds: ['sword'], frameIds: ['idle_2'] },
    );
    expect(over.frames[1].cels.sword).toEqual([0, 1, 2, 0, 2, 2, 3, 2]);
    expect(over.frames[0]).toEqual(doc.frames[0]);
    expect(changes(doc, over).every(change => change.startsWith('idle_2 sword '))).toBe(true);
    const replace = run(
      doc,
      [
        {
          op: 'stamp',
          layerId: 'sword',
          frameId: 'idle_2',
          sourceLayerId: 'body',
          sourceFrameId: 'idle_1',
          rect: { x: 0, y: 0, width: 2, height: 2 },
          dx: 1,
          mode: 'replace',
        },
      ],
      { layerIds: ['sword'], frameIds: ['idle_2'] },
    );
    expect(replace.frames[1].cels.sword).toEqual([0, 1, 2, 0, 2, 0, 3, 2]);
    const inPlace = run(doc, [{ op: 'stamp', layerId: 'body', frameId: 'idle_3', sourceFrameId: 'idle_1' }], {
      layerIds: ['body'],
      frameIds: ['idle_3'],
    });
    expect(inPlace.frames[2].cels.body).toEqual(doc.frames[0].cels.body);
    expect(() =>
      run(doc, [{ op: 'stamp', layerId: 'body', frameId: 'idle_3', sourceFrameId: 'idle_1', dx: 3 }], {
        layerIds: ['body'],
      }),
    ).toThrow('OUT_OF_BOUNDS');
    expect(() =>
      run(doc, [{ op: 'stamp', layerId: 'body', frameId: 'idle_3', sourceFrameId: 'idle_1' }], {
        layerIds: ['body'],
        frameIds: ['idle_1'],
      }),
    ).toThrow('SCOPE_VIOLATION');
    expect(() =>
      run(doc, [{ op: 'stamp', layerId: 'body', frameId: 'idle_3', sourceLayerId: 'cape' }], { layerIds: ['body'] }),
    ).toThrow('UNKNOWN_LAYER');
    expect(() =>
      run(doc, [{ op: 'stamp', layerId: 'body', frameId: 'idle_3', mode: 'under' } as unknown as Operation]),
    ).toThrow('INVALID_OPERATION');
  });

  it('cannot read another asset', () => {
    expect(() => run(make(), [{ op: 'stamp', layerId: 'base', sourceAssetId: 'other' }])).toThrow(
      'INVALID_OPERATION: operations[0] (stamp): sourceAssetId needs a stored asset; it is not available in a preview.',
    );
  });
});

describe('autotiles', () => {
  const full = (doc: PixelDocument): EditScope => ({
    layerIds: doc.layers.map(layer => layer.id),
    allowLayerChanges: true,
  });
  const tiled = (columns = 8, rows = 6, size = 2) =>
    createDocument({ width: columns * size, height: rows * size, palette, tileSize: { width: size, height: size } });

  it('completes a blob template from five key tiles and labels it as a mixed terrain', () => {
    let doc = tiled();
    // Key tiles as 2x2 tiles in a single color each: single, horizontal, vertical, cross, fill.
    doc = run(doc, [{ op: 'rows', layerId: 'base', x: 0, y: 0, rows: ['1122331122', '1122331122'] }]);
    const result = run(doc, [{ op: 'autotile', layerId: 'base', template: 'blob' }], full(doc));
    expect(result.tileset!.terrainMode).toBe('mixed');
    expect(result.tileset!.terrains).toEqual([{ name: 'Terrain 1', color: '#6DAA2C' }]);
    expect(result.tileset!.tiles).toHaveLength(47);
    expect(result.tileset!.tiles[0]).toEqual({ id: 0, terrain: [0, 0, 0, 0, 0, 0, 0, 0, 1] });
    expect(missingCombinations(result.tileset!, 1)).toEqual([]);
    expect(changes(doc, result).length).toBeGreaterThan(100);
    expect(doc.tileset!.tiles).toEqual([]);
    expect(() => run(tiled(7, 6), [{ op: 'autotile', layerId: 'base', template: 'blob' }], full(tiled(7, 6)))).toThrow(
      'TEMPLATE_DOES_NOT_FIT',
    );
    expect(() =>
      run(tiled(8, 6, 3), [{ op: 'autotile', layerId: 'base', template: 'blob' }], full(tiled(8, 6, 3))),
    ).toThrow('TILE_SIZE');
    expect(() =>
      run(make(16, 12), [{ op: 'autotile', layerId: 'base', template: 'edge' }], full(make(16, 12))),
    ).toThrow('NO_TILESET');
    const edge = run(
      tiled(8, 3),
      [{ op: 'autotile', layerId: 'base', template: 'edge', y: 1, terrain: 2 }],
      full(tiled(8, 3)),
    );
    expect(edge.tileset).toMatchObject({
      terrainMode: 'edge',
      terrains: [{ name: 'Terrain 1' }, { name: 'Terrain 2' }],
    });
    expect(edge.tileset!.tiles.map(tile => tile.id)).toEqual(Array.from({ length: 16 }, (_, i) => 8 + i));
  });

  it('keeps the metadata of tiles outside the template and clears labels the new mode ignores', () => {
    const doc = tiled(8, 3);
    doc.tileset = {
      ...doc.tileset!,
      terrains: [{ name: 'Gras', color: '#00FF00' }],
      tiles: [
        { id: 0, name: 'Tor', terrain: [0, 1, 0, 0, 0, 0, 0, 0, 1] },
        { id: 8, name: 'Weg' },
      ],
    };
    const { tileset } = run(doc, [{ op: 'autotile', layerId: 'base', template: 'edge', y: 1 }], full(doc));
    expect(tileset!.terrains).toEqual([{ name: 'Gras', color: '#00FF00' }]);
    expect(tileset!.tiles.slice(0, 2)).toEqual([
      { id: 0, name: 'Tor', terrain: [0, 0, 0, 0, 0, 0, 0, 0, 1] },
      { id: 8, name: 'Weg', terrain: [0, 0, 0, 0, 0, 0, 0, 0, 1] },
    ]);
  });
});
