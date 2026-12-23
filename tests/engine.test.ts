import { describe, expect, it } from 'vitest';
import {
  applyOperations,
  composite,
  createDocument,
  DEFAULT_PALETTE,
  frameView,
  insertFrameIntoTags,
  nearestColor,
  previewOperations,
  readIndices,
  removeFrameFromTags,
  STYLE_PRESETS,
  upgradeDocument,
  validateDocument,
} from '../web/core/engine.js';
import type { AnimationTag, EditScope, LegacyPixelDocument, Operation, PixelDocument } from '../web/core/types.js';
import { cel, setCel } from './helpers.js';

const palette = ['#00000000', '#FF0000', '#0000FF', '#FFFFFF'];
const make = (width = 4, height = 4) => createDocument({ width, height, palette });
/** Transparency plus `count` distinct opaque colors. */
const big = (count: number) => [
  '#00000000',
  ...Array.from({ length: count }, (_, i) => `#${(i + 1).toString(16).padStart(6, '0')}`),
];
const run = (
  doc: PixelDocument,
  operations: Operation[],
  scope: EditScope = { layerIds: doc.layers.map(layer => layer.id) },
) => applyOperations(doc, operations, scope);
const points = (data: [number, number, number][], layerId = 'base', frameId?: string): Operation => ({
  op: 'pixels',
  layerId,
  points: data,
  ...(frameId ? { frameId } : {}),
});
const get = (doc: PixelDocument, x: number, y: number, layer = 0) => cel(doc, layer)[y * doc.width + x];

describe('pixel document validation and composition', () => {
  it('creates independent transparent rasters and valid style presets', () => {
    const a = make();
    const b = make();
    cel(a, 0)[0] = 1;
    expect(get(b, 0, 0)).toBe(0);
    expect(b.pivot).toEqual({ x: 2, y: 2 });
    expect([...composite(b)]).toEqual(new Array(64).fill(0));
    expect(DEFAULT_PALETTE).toHaveLength(17);
    for (const style of Object.values(STYLE_PRESETS)) {
      expect(validateDocument(createDocument(style)).valid).toBe(true);
    }
    expect(STYLE_PRESETS['1-bit'].maxColors).toBe(2);
    expect(STYLE_PRESETS['game-boy'].maxColors).toBe(4);
  });

  it.each([0, -1, 2.5, NaN, Infinity, Number.MAX_SAFE_INTEGER + 1])('rejects invalid canvas dimension %s', width => {
    expect(() => createDocument({ width, height: 4 })).toThrow('INVALID_SIZE');
  });

  it('limits a canvas to 4096 by 4096 pixels in any shape', () => {
    expect(() => createDocument({ width: 4096 * 4096 + 1, height: 1 })).toThrow('INVALID_SIZE');
    expect(() => createDocument({ width: 4096, height: 4097 })).toThrow('INVALID_SIZE');
  });

  it('rejects an unsafe total pixel count before allocating the raster', () => {
    expect(() => createDocument({ width: Number.MAX_SAFE_INTEGER, height: 2 })).toThrow('INVALID_SIZE');
  });

  it('draws and moves pixels beyond the old canvas, coordinate and point-count limits', () => {
    const doc = make(5000, 2);
    const painted = run(doc, [points(Array.from({ length: 5000 }, (_, x) => [x, 0, 1]))]);
    expect(painted.diff.changedPixels).toBe(5000);
    const moved = run(painted.document, [
      { op: 'move', layerId: 'base', dx: -4999, dy: 1, rect: { x: 4999, y: 0, width: 1, height: 1 } },
    ]);
    expect(get(moved.document, 0, 1)).toBe(1);
    expect(get(moved.document, 4999, 0)).toBe(0);
    expect(moved.validation.valid).toBe(true);
  });

  it('enforces binary alpha, palette budget and exact raster lengths', () => {
    expect(() => createDocument({ width: 4, height: 4, palette: ['#00000000', '#FF000080'] })).toThrow(
      'INVALID_PALETTE',
    );
    expect(() => createDocument({ width: 4, height: 4, palette, maxColors: 2 })).toThrow('INVALID_PALETTE');
    expect(() => createDocument({ width: 4, height: 4, maxColors: 256 })).toThrow('INVALID_COLOR_LIMIT');
    expect(createDocument({ width: 4, height: 4, palette: big(255) }).maxColors).toBe(255);
    expect(() => createDocument({ width: 4, height: 4, palette: big(256) })).toThrow();
    const doc = make();
    cel(doc, 0).pop();
    expect(validateDocument(doc).issues[0].code).toBe('INVALID_PIXELS');
    expect(() => composite(doc)).toThrow('INVALID_PIXELS');
  });

  it('rejects malformed and sparse documents instead of throwing incidental errors', () => {
    expect(validateDocument(null as unknown as PixelDocument).valid).toBe(false);
    const doc = make();
    delete cel(doc, 0)[0];
    expect(validateDocument(doc).issues[0].code).toBe('INVALID_PIXELS');
    expect(() => createDocument({ width: 4, height: 4, palette: ['#00000000', '#FFFFFF', '#ffffff'] })).toThrow(
      'INVALID_PALETTE',
    );
    expect(() =>
      createDocument({
        width: 4,
        height: 4,
        layers: [
          { id: 'base', name: 'A' },
          { id: 'base', name: 'B' },
        ],
      }),
    ).toThrow('INVALID_LAYER_ID');
  });

  it('composites topmost visible opaque pixels and reports bounding box', () => {
    let doc = createDocument({
      width: 4,
      height: 4,
      palette,
      layers: [
        { id: 'body', name: 'Body' },
        { id: 'sword', name: 'Sword' },
      ],
    });
    doc = run(doc, [points([[1, 1, 1]], 'body'), points([[1, 1, 2]], 'sword')]).document;
    expect([...composite(doc).slice(20, 24)]).toEqual([0, 0, 255, 255]);
    expect(validateDocument(doc)).toMatchObject({
      colorCount: 1,
      opaquePixels: 1,
      boundingBox: { x: 1, y: 1, width: 1, height: 1 },
      isolatedPixels: 1,
    });
    const removed = run(doc, [{ op: 'remove_layer', layerId: 'sword' }], {
      layerIds: ['body', 'sword'],
      allowLayerChanges: true,
    }).document;
    expect([...composite(removed).slice(20, 24)]).toEqual([255, 0, 0, 255]);
  });

  it('counts diagonal neighbors without wrapping across canvas edges', () => {
    const doc = make(5, 3);
    setCel(doc, 0, [0, 0, 0, 0, 1, 2, 0, 0, 0, 0, 0, 3, 0, 0, 0]);
    expect(validateDocument(doc)).toMatchObject({
      valid: true,
      colorCount: 3,
      opaquePixels: 3,
      isolatedPixels: 1,
      boundingBox: { x: 0, y: 0, width: 5, height: 3 },
    });
  });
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
    expect(get(a.document, 7, 7)).toBe(0);
    expect(get(a.document, 6, 7)).toBe(3);
    expect(a.validation.valid).toBe(true);
  });

  it('writes compact rows identically to patch and keeps pixels under "." in over mode', () => {
    const pixels = [1, 0, 3, 2, 2, 0];
    const patched = run(make(), [{ op: 'patch', layerId: 'base', x: 1, y: 1, width: 3, height: 2, pixels }]);
    const rows = run(make(), [{ op: 'rows', layerId: 'base', x: 1, y: 1, rows: ['1.3', '22.'] }]);
    expect(rows.document).toEqual(patched.document);
    expect(rows.diff).toEqual(patched.diff);
    const over = run(patched.document, [
      { op: 'rows', layerId: 'base', x: 1, y: 1, rows: ['..2', '.3.'], mode: 'over' },
    ]).document;
    expect(cel(over, 0).slice(4, 12)).toEqual([0, 1, 0, 2, 0, 2, 3, 0]);
    const wide = createDocument({
      width: 2,
      height: 1,
      palette: ['#00000000', ...Array.from({ length: 32 }, (_, i) => `#0000${(i + 1).toString(16).padStart(2, '0')}`)],
    });
    expect(cel(run(wide, [{ op: 'rows', layerId: 'base', x: 0, y: 0, rows: ['aw'] }]).document, 0)).toEqual([10, 32]);
  });

  it('writes indices above 32 with hex rows, ".." or "00" as transparency', () => {
    const doc = createDocument({ width: 3, height: 2, palette: big(255) });
    const hex = run(doc, [
      { op: 'rows', layerId: 'base', x: 0, y: 0, rows: ['ff2101', '..00A0'], encoding: 'hex' },
    ]).document;
    expect(cel(hex, 0)).toEqual([255, 33, 1, 0, 0, 160]);
    const over = run(hex, [
      { op: 'rows', layerId: 'base', x: 0, y: 0, rows: ['..0280', '7f....'], encoding: 'hex', mode: 'over' },
    ]).document;
    expect(cel(over, 0)).toEqual([255, 2, 128, 127, 0, 160]);
    expect(validateDocument(over)).toMatchObject({ valid: true, colorCount: 5 });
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
    const doc = run(make(), [{ op: 'line', layerId: 'base', x1: 0, y1: 0, x2: 3, y2: 3, color: 1 }]).document;
    expect(cel(doc, 0)).toEqual([1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1]);
  });

  it('fills four connected cells only, including a selection boundary', () => {
    const initial = run(make(3, 3), [
      { op: 'patch', layerId: 'base', x: 0, y: 0, width: 3, height: 3, pixels: [0, 1, 0, 1, 0, 1, 0, 1, 0] },
    ]).document;
    const filled = run(initial, [{ op: 'fill', layerId: 'base', x: 0, y: 0, color: 2 }]).document;
    expect(get(filled, 0, 0)).toBe(2);
    expect(get(filled, 1, 1)).toBe(0);
    const selected = run(make(), [{ op: 'fill', layerId: 'base', x: 1, y: 1, color: 2 }], {
      layerIds: ['base'],
      rect: { x: 1, y: 1, width: 2, height: 2 },
    });
    expect(selected.diff.changedPixels).toBe(4);
    expect(get(selected.document, 0, 0)).toBe(0);
  });

  it('fills a million-pixel document with exact diagnostics and an independent result', () => {
    const doc = make(1024, 1024);
    const filled = run(doc, [{ op: 'fill', layerId: 'base', x: 1023, y: 1023, color: 2 }]);
    expect(filled.diff).toEqual({
      changedPixels: 1024 * 1024,
      changedLayers: ['base'],
      changedFrames: ['frame-1'],
      boundingBox: { x: 0, y: 0, width: 1024, height: 1024 },
    });
    expect(filled.validation).toMatchObject({
      valid: true,
      colorCount: 1,
      opaquePixels: 1024 * 1024,
      isolatedPixels: 0,
    });
    expect(cel(filled.document, 0).every(value => value === 2)).toBe(true);
    expect(cel(doc, 0).every(value => value === 0)).toBe(true);
  });

  it('fills disconnected equal indices globally within the selection', () => {
    const doc = run(make(5, 1), [
      points([
        [0, 0, 1],
        [2, 0, 1],
        [4, 0, 1],
      ]),
    ]).document;
    const selected = run(doc, [{ op: 'fill', layerId: 'base', x: 2, y: 0, color: 2, contiguous: false }], {
      layerIds: ['base'],
      rect: { x: 1, y: 0, width: 4, height: 1 },
    });
    expect(cel(selected.document, 0)).toEqual([1, 0, 2, 0, 2]);
    expect(cel(doc, 0)).toEqual([1, 0, 1, 0, 1]);
    expect(selected.diff.changedPixels).toBe(2);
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
    ]).document;
    const before = structuredClone(outlined);
    const filled = run(outlined, [{ op: 'fill', layerId: 'color', x: 1, y: 1, color: 2, reference: 'composite' }], {
      layerIds: ['color'],
    });
    expect(cel(filled.document, 0)).toEqual([0, 0, 0, 0, 0, 0, 2, 2, 2, 0, 0, 0, 0, 0, 0]);
    expect(filled.document.layers[1]).toEqual(before.layers[1]);
    expect(cel(filled.document, 1)).toEqual(cel(before, 1));
    expect(outlined).toEqual(before);
    expect(filled.diff.changedLayers).toEqual(['color']);
    expect(
      run(outlined, [{ op: 'fill', layerId: 'color', x: 1, y: 1, color: 2 }], { layerIds: ['color'] }).diff
        .changedPixels,
    ).toBe(15);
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
    expect(cel(run(doc, [operation], { layerIds: ['paint'] }).document, 1)).toEqual([1, 0, 0, 0]);
    const global = run(doc, [{ ...operation, contiguous: false }], { layerIds: ['paint'] });
    expect(cel(global.document, 1)).toEqual([1, 0, 1, 0]);
    expect(global.document.layers).toEqual(doc.layers);
    expect(Object.entries(global.document.frames[0].cels).filter(([id]) => id !== 'paint')).toEqual(
      Object.entries(doc.frames[0].cels).filter(([id]) => id !== 'paint'),
    );
    const selected = run(doc, [{ ...operation, x: 2, contiguous: false }], {
      layerIds: ['paint'],
      rect: { x: 1, y: 0, width: 3, height: 1 },
    });
    expect(cel(selected.document, 1)).toEqual([0, 0, 1, 0]);
  });

  it('keeps composite flood traversal inside the edit rectangle and respects target locks', () => {
    const doc = make();
    const operation: Operation = { op: 'fill', layerId: 'base', x: 1, y: 1, color: 2, reference: 'composite' };
    const selected = run(doc, [operation], { layerIds: ['base'], rect: { x: 1, y: 1, width: 2, height: 2 } });
    expect(selected.diff.changedPixels).toBe(4);
    expect(selected.diff.boundingBox).toEqual({ x: 1, y: 1, width: 2, height: 2 });
    expect(() => run(doc, [operation], { layerIds: ['base'], rect: { x: 0, y: 0, width: 1, height: 1 } })).toThrow(
      'SCOPE_VIOLATION',
    );
    doc.layers[0].locked = true;
    expect(() => run(doc, [operation])).toThrow('LAYER_LOCKED');
  });

  it('adds exactly one eight-neighbor outline without expanding the source repeatedly', () => {
    const doc = run(make(5, 5), [points([[2, 2, 1]]), { op: 'outline', layerId: 'base', color: 2 }]).document;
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
    expect(() => run(make(), [{ op: 'explode' } as unknown as Operation])).toThrow('UNKNOWN_OPERATION');
  });
});

describe('local edit guarantees and atomicity', () => {
  it('previews the same raster while retaining validation, scope and atomicity', () => {
    const doc = createDocument({
      width: 4,
      height: 4,
      palette,
      layers: [
        { id: 'base', name: 'Base' },
        { id: 'top', name: 'Top' },
      ],
    });
    const operations: Operation[] = [{ op: 'rect', layerId: 'base', x: 1, y: 1, width: 2, height: 2, color: 1 }];
    const scope = { layerIds: ['base'], rect: { x: 1, y: 1, width: 2, height: 2 } };
    const preview = previewOperations(doc, operations, scope);
    expect(preview).toEqual(run(doc, operations, scope).document);
    cel(preview, 1)[0] = 3;
    preview.palette[1] = '#00FF00';
    preview.pivot.x = 0;
    expect(cel(doc, 1)[0]).toBe(0);
    expect(doc.palette[1]).toBe('#FF0000');
    expect(doc.pivot.x).toBe(2);
    expect(() => previewOperations(doc, [points([[0, 0, 1]])], scope)).toThrow('SCOPE_VIOLATION');
    expect(() => previewOperations(doc, [points([[1, 1, 1]]), points([[9, 9, 1]])], scope)).toThrow('OUT_OF_BOUNDS');
    expect(cel(doc, 0).every(value => value === 0)).toBe(true);
    cel(doc, 0)[0] = 3;
    expect(() =>
      previewOperations(doc, [{ op: 'palette', colors: ['#00000000', '#FF0000'] }], {
        layerIds: ['base', 'top'],
        allowPaletteChanges: true,
      }),
    ).toThrow('INVALID_PIXELS');
    delete cel(doc, 0)[0];
    expect(() => previewOperations(doc, operations, scope)).toThrow('INVALID_PIXELS');
  });

  it('rejects a missing palette mapping even when 255 is a valid index', () => {
    const doc = make(1, 1);
    cel(doc)[0] = 2;
    const ops: Operation[] = [
      { op: 'palette', colors: big(1) },
      { op: 'palette', colors: big(255), maxColors: 255, remap: 'nearest' },
    ];
    const scope = { layerIds: ['base'], allowPaletteChanges: true };
    for (const apply of [applyOperations, previewOperations]) {
      expect(() => apply(doc, ops, scope)).toThrow(
        'INVALID_PIXELS: operations[1] (palette): Pixels must contain exactly one valid palette index per canvas cell.',
      );
    }
    expect(cel(doc)[0]).toBe(2);
  });

  it('includes rendered visibility changes and stored palette changes in the pixel diff', () => {
    const doc = createDocument({
      width: 3,
      height: 1,
      palette,
      layers: [
        { id: 'base', name: 'Base' },
        { id: 'top', name: 'Top' },
      ],
    });
    setCel(doc, 0, [1, 0, 1]);
    setCel(doc, 1, [2, 2, 0]);
    const hidden = run(doc, [{ op: 'update_layer', layerId: 'top', visible: false }], {
      layerIds: ['base', 'top'],
      allowLayerChanges: true,
    });
    expect(hidden.diff).toEqual({
      changedPixels: 2,
      changedLayers: ['top'],
      changedFrames: ['frame-1'],
      boundingBox: { x: 0, y: 0, width: 2, height: 1 },
    });
    const changed = run(doc, [{ op: 'palette', colors: ['#00000000', '#ff0000', '#0000FF', '#FFFFFF'] }], {
      layerIds: ['base', 'top'],
      allowPaletteChanges: true,
    });
    expect(composite(changed.document)).toEqual(composite(doc));
    expect(changed.diff).toEqual({
      changedPixels: 2,
      changedLayers: ['base'],
      changedFrames: ['frame-1'],
      boundingBox: { x: 0, y: 0, width: 3, height: 1 },
    });
  });

  it('recolors only the selected red armor, leaving equal red eye pixels unchanged', () => {
    const initial = run(make(), [
      points([
        [0, 0, 1],
        [1, 2, 1],
        [2, 2, 1],
      ]),
    ]).document;
    const edited = run(initial, [{ op: 'replace', layerId: 'base', from: 1, to: 2 }], {
      layerIds: ['base'],
      rect: { x: 1, y: 2, width: 2, height: 1 },
    });
    expect(get(edited.document, 0, 0)).toBe(1);
    expect(get(edited.document, 1, 2)).toBe(2);
    expect(edited.diff).toEqual({
      changedPixels: 2,
      changedLayers: ['base'],
      changedFrames: ['frame-1'],
      boundingBox: { x: 1, y: 2, width: 2, height: 1 },
    });
    expect(edited.document.palette).toEqual(initial.palette);
  });

  it('rejects changes outside scope even when a top layer hides them', () => {
    const doc = createDocument({
      width: 3,
      height: 3,
      palette,
      layers: [
        { id: 'body', name: 'Body' },
        { id: 'cover', name: 'Cover' },
      ],
    });
    const covered = run(doc, [points([[2, 2, 2]], 'cover')]).document;
    expect(() =>
      run(covered, [points([[2, 2, 1]], 'body')], { layerIds: ['body'], rect: { x: 0, y: 0, width: 1, height: 1 } }),
    ).toThrow('SCOPE_VIOLATION');
    expect(() => run(covered, [points([[0, 0, 1]], 'cover')], { layerIds: ['body'] })).toThrow('SCOPE_VIOLATION');
    const hidden = run(covered, [points([[2, 2, 1]], 'body')], { layerIds: ['body'] });
    expect(composite(hidden.document)).toEqual(composite(covered));
    expect(hidden.diff.changedPixels).toBe(1);
    expect(hidden.diff.changedLayers).toEqual(['body']);
  });

  it('does not mutate the input when a later operation fails', () => {
    const doc = make();
    const before = structuredClone(doc);
    expect(() => run(doc, [points([[0, 0, 1]]), points([[9, 9, 1]])])).toThrow('OUT_OF_BOUNDS');
    expect(doc).toEqual(before);
    expect(() => run(doc, new Array(513).fill(points([])))).toThrow('INVALID_BATCH');
  });

  it('enforces locks while allowing an explicit full-scope unlock', () => {
    const doc = make();
    doc.layers[0].locked = true;
    expect(() => run(doc, [points([[0, 0, 1]])])).toThrow('LAYER_LOCKED');
    const unlocked = run(doc, [{ op: 'update_layer', layerId: 'base', locked: false }, points([[0, 0, 1]])], {
      layerIds: ['base'],
      allowLayerChanges: true,
    });
    expect(get(unlocked.document, 0, 0)).toBe(1);
  });

  it('requires full explicit permission for palette and metadata changes', () => {
    const doc = make();
    doc.paletteLocked = false;
    const colors = ['#00000000', '#00FF00', '#0000FF', '#FFFFFF'];
    expect(() => run(doc, [{ op: 'palette', colors }])).toThrow('PALETTE_CHANGE_FORBIDDEN');
    expect(() =>
      run(doc, [{ op: 'palette', colors }], {
        layerIds: ['base'],
        rect: { x: 0, y: 0, width: 1, height: 1 },
        allowPaletteChanges: true,
      }),
    ).toThrow('PALETTE_CHANGE_FORBIDDEN');
    const locked = make();
    locked.paletteLocked = true;
    expect(() => run(locked, [{ op: 'palette', colors }], { layerIds: ['base'], allowPaletteChanges: true })).toThrow(
      'PALETTE_LOCKED',
    );
    expect(
      run(doc, [{ op: 'palette', colors }], { layerIds: ['base'], allowPaletteChanges: true }).document.palette,
    ).toEqual(colors);
    expect(() => run(doc, [{ op: 'pivot', x: 2, y: 4 }])).toThrow('LAYER_CHANGE_FORBIDDEN');
    expect(
      run(doc, [{ op: 'pivot', x: 2, y: 4 }], { layerIds: ['base'], allowLayerChanges: true }).document.pivot,
    ).toEqual({ x: 2, y: 4 });
    expect(() => run(doc, [{ op: 'pivot', x: 5, y: 4 }], { layerIds: ['base'], allowLayerChanges: true })).toThrow(
      'INVALID_PIVOT',
    );
  });

  it('protects a locked hidden layer from global palette recoloring', () => {
    const doc = run(make(), [points([[0, 0, 1]])]).document;
    doc.layers[0].locked = true;
    doc.layers[0].visible = false;
    expect(() =>
      run(doc, [{ op: 'palette', colors: ['#00000000', '#00FF00', '#0000FF', '#FFFFFF'] }], {
        layerIds: ['base'],
        allowPaletteChanges: true,
      }),
    ).toThrow('LAYER_LOCKED');
    expect(
      run(doc, [{ op: 'palette', colors: ['#00000000', '#FF0000', '#00FF00', '#FFFFFF'] }], {
        layerIds: ['base'],
        allowPaletteChanges: true,
      }).validation.valid,
    ).toBe(true);
  });
});

describe('selection transforms and layer operations', () => {
  it('duplicates a layer directly above its source with independent pixels and unchanged source data', () => {
    const doc = createDocument({
      width: 2,
      height: 1,
      palette,
      layers: [
        { id: 'base', name: 'Base' },
        { id: 'top', name: 'Top' },
      ],
    });
    setCel(doc, 0, [1, 2]);
    const before = structuredClone(doc);
    const duplicate: Operation = { op: 'duplicate_layer', layerId: 'base', id: 'copy', name: 'Copy' };
    const copied = run(doc, [duplicate], { layerIds: ['base', 'top'], allowLayerChanges: true });
    expect(copied.document.layers.map(layer => layer.id)).toEqual(['base', 'copy', 'top']);
    expect(copied.document.layers[1]).toEqual({ ...before.layers[0], id: 'copy', name: 'Copy' });
    expect(cel(copied.document, 1)).toEqual(cel(before, 0));
    expect(cel(copied.document, 1)).not.toBe(cel(copied.document, 0));
    const edited = run(doc, [duplicate, points([[0, 0, 3]], 'copy')], {
      layerIds: ['base', 'top'],
      allowLayerChanges: true,
    });
    expect(edited.document.layers[0]).toEqual(before.layers[0]);
    expect(cel(edited.document, 1)).toEqual([3, 2]);
    expect(doc).toEqual(before);
  });

  it('retains hidden and locked flags when duplicating and prevents edits to a locked copy', () => {
    const doc = make();
    cel(doc, 0)[0] = 1;
    doc.layers[0].visible = false;
    doc.layers[0].locked = true;
    const before = structuredClone(doc);
    const duplicate: Operation = { op: 'duplicate_layer', layerId: 'base', id: 'copy', name: 'Copy' };
    const scope = { layerIds: ['base'], allowLayerChanges: true };
    const copied = run(doc, [duplicate], scope);
    expect(copied.document.layers[1]).toMatchObject({ visible: false, locked: true });
    expect(cel(copied.document, 1)).toEqual(cel(doc, 0));
    expect(() => run(doc, [duplicate, points([[0, 0, 2]], 'copy')], scope)).toThrow('LAYER_LOCKED');
    expect(doc).toEqual(before);
  });

  it('requires full metadata scope, a unique valid ID and room below the layer limit to duplicate', () => {
    const doc = createDocument({
      width: 1,
      height: 1,
      palette,
      layers: [
        { id: 'base', name: 'Base' },
        { id: 'top', name: 'Top' },
      ],
    });
    const duplicate: Operation = { op: 'duplicate_layer', layerId: 'base', id: 'copy', name: 'Copy' };
    const scope = { layerIds: ['base', 'top'], allowLayerChanges: true };
    expect(() => run(doc, [duplicate])).toThrow('LAYER_CHANGE_FORBIDDEN');
    expect(() => run(doc, [duplicate], { layerIds: ['base'], allowLayerChanges: true })).toThrow(
      'LAYER_CHANGE_FORBIDDEN',
    );
    expect(() => run(doc, [duplicate], { ...scope, rect: { x: 0, y: 0, width: 1, height: 1 } })).toThrow(
      'LAYER_CHANGE_FORBIDDEN',
    );
    expect(() => run(doc, [{ ...duplicate, id: 'top' }], scope)).toThrow('INVALID_LAYERS');
    expect(() => run(doc, [{ ...duplicate, id: 'bad id' }], scope)).toThrow('INVALID_LAYER');
    expect(() => run(doc, [{ ...duplicate, layerId: 'missing' }], scope)).toThrow('UNKNOWN_LAYER');
    const full = createDocument({
      width: 1,
      height: 1,
      palette,
      layers: Array.from({ length: 32 }, (_, i) => ({ id: `layer_${i}`, name: `Layer ${i}` })),
    });
    expect(() =>
      run(full, [{ ...duplicate, layerId: 'layer_0' }], {
        layerIds: full.layers.map(layer => layer.id),
        allowLayerChanges: true,
      }),
    ).toThrow('INVALID_LAYERS');
  });

  it('moves overlapping rectangles from a stable source snapshot and clears the source', () => {
    const doc = run(make(), [
      points([
        [0, 0, 1],
        [1, 0, 2],
      ]),
    ]).document;
    const moved = run(doc, [
      { op: 'move', layerId: 'base', dx: 1, dy: 0, rect: { x: 0, y: 0, width: 2, height: 1 } },
    ]).document;
    expect(cel(moved, 0).slice(0, 4)).toEqual([0, 1, 2, 0]);
    const copied = run(doc, [
      { op: 'copy', layerId: 'base', dx: 0, dy: 1, rect: { x: 0, y: 0, width: 2, height: 1 } },
    ]).document;
    expect(cel(copied, 0).slice(0, 6)).toEqual([1, 2, 0, 0, 1, 2]);
  });

  it('rejects clipped opaque transforms atomically but permits discarded transparent padding', () => {
    const doc = run(make(), [points([[3, 0, 1]])]).document;
    const before = structuredClone(doc);
    for (const op of ['move', 'copy'] as const)
      expect(() => run(doc, [{ op, layerId: 'base', dx: 1, dy: 0 }])).toThrow('OUT_OF_BOUNDS');
    expect(doc).toEqual(before);
    const small = run(make(), [points([[0, 0, 1]])]).document;
    expect(get(run(small, [{ op: 'move', layerId: 'base', dx: 1, dy: 0 }]).document, 1, 0)).toBe(1);
  });

  it('flips a selection and rotates clockwise at its origin into swapped dimensions', () => {
    const doc = run(make(), [
      { op: 'patch', layerId: 'base', x: 0, y: 0, width: 2, height: 3, pixels: [1, 2, 3, 0, 2, 1] },
    ]).document;
    const rotated = run(doc, [
      { op: 'rotate', layerId: 'base', turns: 1, rect: { x: 0, y: 0, width: 2, height: 3 } },
    ]).document;
    expect(cel(rotated, 0).slice(0, 4)).toEqual([2, 3, 1, 0]);
    expect(cel(rotated, 0).slice(4, 8)).toEqual([1, 0, 2, 0]);
    expect(cel(rotated, 0).slice(8, 12)).toEqual([0, 0, 0, 0]);
    const flipped = run(doc, [
      { op: 'flip', layerId: 'base', axis: 'x', rect: { x: 0, y: 0, width: 2, height: 3 } },
    ]).document;
    expect(cel(flipped, 0).slice(0, 4)).toEqual([2, 1, 0, 0]);
    const halfTurn = run(doc, [
      { op: 'rotate', layerId: 'base', turns: 2, rect: { x: 0, y: 0, width: 2, height: 3 } },
    ]).document;
    expect(cel(halfTurn, 0).slice(0, 4)).toEqual([1, 2, 0, 0]);
    expect(cel(halfTurn, 0).slice(4, 8)).toEqual([0, 3, 0, 0]);
    const counterClockwise = run(doc, [
      { op: 'rotate', layerId: 'base', turns: 3, rect: { x: 0, y: 0, width: 2, height: 3 } },
    ]).document;
    expect(cel(counterClockwise, 0).slice(0, 4)).toEqual([2, 0, 1, 0]);
    expect(cel(counterClockwise, 0).slice(4, 8)).toEqual([1, 3, 2, 0]);
    const verticalFlip = run(doc, [
      { op: 'flip', layerId: 'base', axis: 'y', rect: { x: 0, y: 0, width: 2, height: 3 } },
    ]).document;
    expect(cel(verticalFlip, 0).slice(0, 4)).toEqual([2, 1, 0, 0]);
  });

  it('adds, edits, reorders and removes layers using one full-scope batch', () => {
    const result = run(
      make(),
      [
        { op: 'add_layer', id: 'sword', name: 'Sword' },
        points([[2, 2, 1]], 'sword'),
        { op: 'update_layer', layerId: 'sword', name: 'Weapon', visible: false },
        { op: 'reorder_layers', layerIds: ['sword', 'base'] },
        { op: 'remove_layer', layerId: 'base' },
      ],
      { layerIds: ['base'], allowLayerChanges: true },
    );
    expect(result.document.layers.map(layer => layer.id)).toEqual(['sword']);
    expect(result.document.layers[0]).toMatchObject({ name: 'Weapon', visible: false });
    expect(result.validation.opaquePixels).toBe(0);
    expect(() =>
      run(make(), [{ op: 'remove_layer', layerId: 'base' }], { layerIds: ['base'], allowLayerChanges: true }),
    ).toThrow('INVALID_LAYERS');
  });
});

describe('animation frames and tags', () => {
  const animated = () =>
    createDocument({
      width: 4,
      height: 2,
      palette,
      layers: [
        { id: 'body', name: 'Body' },
        { id: 'sword', name: 'Sword' },
      ],
      frames: [{ id: 'idle_1' }, { id: 'idle_2', durationMs: 200 }, { id: 'idle_3' }],
      tags: [{ name: 'idle', from: 0, to: 2 }],
    });
  const all = (doc: PixelDocument, extra: Partial<EditScope> = {}): EditScope => ({
    layerIds: doc.layers.map(layer => layer.id),
    allowFrameChanges: true,
    ...extra,
  });
  const tag = (from: number, to: number): AnimationTag => ({
    name: `t${from}-${to}`,
    from,
    to,
    direction: 'forward',
    loop: true,
  });

  it('lifts a stored single-image document into one frame without changing a pixel', () => {
    const legacy: LegacyPixelDocument = {
      schemaVersion: 1,
      width: 2,
      height: 1,
      palette,
      maxColors: 3,
      paletteLocked: false,
      pivot: { x: 1, y: 1 },
      layers: [
        { id: 'body', name: 'Body', visible: true, locked: false, pixels: [1, 0] },
        { id: 'top', name: 'Top', visible: false, locked: true, pixels: [0, 2] },
      ],
    };
    const upgraded = upgradeDocument(legacy);
    expect(upgraded).toEqual({
      schemaVersion: 2,
      width: 2,
      height: 1,
      palette,
      maxColors: 3,
      paletteLocked: false,
      pivot: { x: 1, y: 1 },
      layers: [
        { id: 'body', name: 'Body', visible: true, locked: false },
        { id: 'top', name: 'Top', visible: false, locked: true },
      ],
      frames: [{ id: 'frame-1', durationMs: 100, cels: { body: [1, 0], top: [0, 2] } }],
      tags: [],
    });
    expect(validateDocument(upgraded).valid).toBe(true);
    expect(upgradeDocument(upgraded)).toBe(upgraded);
    expect(frameView(upgraded).layers.map(layer => layer.pixels)).toEqual([
      [1, 0],
      [0, 2],
    ]);
  });

  it('creates named frames with durations and normalized tags and validates every frame', () => {
    const doc = animated();
    expect(doc.frames.map(frame => [frame.id, frame.durationMs])).toEqual([
      ['idle_1', 100],
      ['idle_2', 200],
      ['idle_3', 100],
    ]);
    expect(doc.tags).toEqual([{ name: 'idle', from: 0, to: 2, direction: 'forward', loop: true }]);
    expect(doc.frames[0].cels.body).not.toBe(doc.frames[1].cels.body);
    expect(() => createDocument({ width: 1, height: 1, frames: [{ id: 'a' }, { id: 'a' }] })).toThrow(
      'INVALID_FRAME_ID',
    );
    expect(() => createDocument({ width: 1, height: 1, frames: [{ id: 'a', durationMs: 5 }] })).toThrow(
      'INVALID_DURATION',
    );
    expect(() =>
      createDocument({ width: 1, height: 1, frames: [{ id: 'a' }], tags: [{ name: 'run', from: 0, to: 1 }] }),
    ).toThrow('INVALID_TAGS');
    expect(() =>
      createDocument({ width: 1, height: 1, frames: Array.from({ length: 65 }, (_, i) => ({ id: `f${i}` })) }),
    ).toThrow('INVALID_FRAMES');
    const broken = animated();
    delete (broken.frames[1].cels as Record<string, number[]>).sword;
    expect(validateDocument(broken).issues[0]).toMatchObject({ code: 'INVALID_CELS', frameId: 'idle_2' });
    const extra = animated();
    extra.frames[0].cels.cape = [0, 0, 0, 0, 0, 0, 0, 0];
    expect(validateDocument(extra).issues[0].code).toBe('INVALID_CELS');
    const reversed = animated();
    reversed.tags[0] = { ...reversed.tags[0], from: 2, to: 1 };
    expect(validateDocument(reversed).issues[0].code).toBe('INVALID_TAGS');
  });

  it('reports colors, bounds and empty frames across the whole animation', () => {
    const doc = run(animated(), [points([[0, 0, 1]], 'body', 'idle_1'), points([[3, 1, 2]], 'body', 'idle_3')], {
      layerIds: ['body'],
    }).document;
    const report = validateDocument(doc);
    expect(report).toMatchObject({
      valid: true,
      colorCount: 2,
      opaquePixels: 2,
      boundingBox: { x: 0, y: 0, width: 4, height: 2 },
    });
    expect(report.frames).toEqual([
      { frameId: 'idle_1', opaquePixels: 1, boundingBox: { x: 0, y: 0, width: 1, height: 1 } },
      { frameId: 'idle_2', opaquePixels: 0, boundingBox: null },
      { frameId: 'idle_3', opaquePixels: 1, boundingBox: { x: 3, y: 1, width: 1, height: 1 } },
    ]);
    expect(report.issues.map(issue => issue.code)).toEqual(['EMPTY_FRAME', 'ISOLATED_PIXELS']);
    expect(Array.from(readIndices(doc, undefined, 'idle_3'))).toEqual([0, 0, 0, 0, 0, 0, 0, 2]);
    expect([...composite(doc, 'idle_3').slice(28)]).toEqual([0, 0, 255, 255]);
    expect(() => composite(doc, 'missing')).toThrow('UNKNOWN_FRAME');
  });

  it('draws only into the resolved frame and proves every other frame unchanged', () => {
    const doc = animated();
    expect(() => run(doc, [points([[0, 0, 1]], 'body')], { layerIds: ['body'] })).toThrow('FRAME_REQUIRED');
    const scoped = run(doc, [points([[0, 0, 1]], 'body')], { layerIds: ['body'], frameIds: ['idle_2'] });
    expect(scoped.document.frames.map(frame => frame.cels.body[0])).toEqual([0, 1, 0]);
    expect(scoped.diff).toEqual({
      changedPixels: 1,
      changedLayers: ['body'],
      changedFrames: ['idle_2'],
      boundingBox: { x: 0, y: 0, width: 1, height: 1 },
    });
    const explicit = run(doc, [
      points(
        [
          [1, 0, 1],
          [2, 0, 1],
        ],
        'body',
        'idle_1',
      ),
      points([[1, 1, 2]], 'sword', 'idle_3'),
    ]);
    expect(explicit.diff).toMatchObject({
      changedPixels: 3,
      changedLayers: ['body', 'sword'],
      changedFrames: ['idle_1', 'idle_3'],
    });
    expect(() =>
      run(doc, [points([[0, 0, 1]], 'body', 'idle_3')], { layerIds: ['body'], frameIds: ['idle_1', 'idle_2'] }),
    ).toThrow('SCOPE_VIOLATION');
    expect(() => run(doc, [points([[0, 0, 1]], 'body', 'idle_9')])).toThrow('UNKNOWN_FRAME');
    expect(() => run(doc, [points([[0, 0, 1]], 'body')], { layerIds: ['body'], frameIds: ['idle_9'] })).toThrow(
      'INVALID_SCOPE',
    );
    const filled = run(doc, [{ op: 'fill', layerId: 'body', frameId: 'idle_2', x: 0, y: 0, color: 3 }], {
      layerIds: ['body'],
      frameIds: ['idle_2'],
    }).document;
    expect(filled.frames.map(frame => frame.cels.body.filter(Boolean).length)).toEqual([0, 8, 0]);
  });

  it('adds, duplicates, removes, reorders and retimes frames atomically with explicit permission', () => {
    const painted = run(animated(), [points([[0, 0, 1]], 'body', 'idle_2')]).document;
    const added = run(
      painted,
      [{ op: 'add_frame', id: 'attack_1', durationMs: 80 }, points([[3, 0, 2]], 'sword', 'attack_1')],
      all(painted),
    );
    expect(added.document.frames.map(frame => frame.id)).toEqual(['idle_1', 'idle_2', 'idle_3', 'attack_1']);
    expect(added.document.frames[3]).toEqual({
      id: 'attack_1',
      durationMs: 80,
      cels: { body: [0, 0, 0, 0, 0, 0, 0, 0], sword: [0, 0, 0, 2, 0, 0, 0, 0] },
    });
    expect(added.diff.changedFrames).toEqual(['attack_1']);
    expect(added.document.tags[0]).toMatchObject({ from: 0, to: 3 });
    const copied = run(painted, [{ op: 'duplicate_frame', frameId: 'idle_2', id: 'idle_2b' }], all(painted)).document;
    expect(copied.frames.map(frame => [frame.id, frame.durationMs])).toEqual([
      ['idle_1', 100],
      ['idle_2', 200],
      ['idle_2b', 200],
      ['idle_3', 100],
    ]);
    expect(copied.frames[2].cels).toEqual(painted.frames[1].cels);
    expect(copied.frames[2].cels.body).not.toBe(copied.frames[1].cels.body);
    const reordered = run(
      painted,
      [
        { op: 'reorder_frames', frameIds: ['idle_3', 'idle_1', 'idle_2'] },
        { op: 'frame_duration', frameIds: ['idle_1', 'idle_3'], durationMs: 150 },
      ],
      all(painted),
    ).document;
    expect(reordered.frames.map(frame => [frame.id, frame.durationMs])).toEqual([
      ['idle_3', 150],
      ['idle_1', 150],
      ['idle_2', 200],
    ]);
    const removed = run(painted, [{ op: 'remove_frame', frameId: 'idle_2' }], all(painted));
    expect(removed.document.frames.map(frame => frame.id)).toEqual(['idle_1', 'idle_3']);
    expect(removed.diff).toMatchObject({
      changedPixels: 1,
      changedFrames: ['idle_1', 'idle_2', 'idle_3'].filter(id => id !== 'idle_1'),
    });
    expect(() =>
      run(painted, [{ op: 'add_frame', id: 'x' }], { layerIds: painted.layers.map(layer => layer.id) }),
    ).toThrow('FRAME_CHANGE_FORBIDDEN');
    expect(() => run(painted, [{ op: 'add_frame', id: 'x' }], { layerIds: ['body'], allowFrameChanges: true })).toThrow(
      'FRAME_CHANGE_FORBIDDEN',
    );
    expect(() =>
      run(painted, [{ op: 'add_frame', id: 'x' }], all(painted, { rect: { x: 0, y: 0, width: 1, height: 1 } })),
    ).toThrow('FRAME_CHANGE_FORBIDDEN');
    expect(() =>
      run(painted, [{ op: 'remove_frame', frameId: 'idle_2' }], all(painted, { frameIds: ['idle_1'] })),
    ).toThrow('SCOPE_VIOLATION');
    expect(() =>
      run(
        painted,
        [{ op: 'reorder_frames', frameIds: ['idle_2', 'idle_1', 'idle_3'] }],
        all(painted, { frameIds: ['idle_1', 'idle_2'] }),
      ),
    ).toThrow('SCOPE_VIOLATION');
    expect(() => run(painted, [{ op: 'reorder_frames', frameIds: ['idle_2', 'idle_1'] }], all(painted))).toThrow(
      'INVALID_FRAMES',
    );
    expect(() => run(painted, [{ op: 'add_frame', id: 'idle_1' }], all(painted))).toThrow('INVALID_FRAMES');
    expect(() => run(painted, [{ op: 'add_frame', id: 'late', index: 9 }], all(painted))).toThrow('INVALID_FRAMES');
    expect(() =>
      run(painted, [{ op: 'frame_duration', frameIds: ['idle_1'], durationMs: 70000 }], all(painted)),
    ).toThrow('INVALID_DURATION');
    const single = createDocument({ width: 1, height: 1 });
    expect(() => run(single, [{ op: 'remove_frame', frameId: 'frame-1' }], all(single))).toThrow('INVALID_FRAMES');
    const full = createDocument({
      width: 1,
      height: 1,
      frames: Array.from({ length: 64 }, (_, i) => ({ id: `f${i}` })),
    });
    expect(() => run(full, [{ op: 'duplicate_frame', frameId: 'f0', id: 'f64' }], all(full))).toThrow('INVALID_FRAMES');
    const before = structuredClone(painted);
    expect(() => run(painted, [{ op: 'add_frame', id: 'x' }, points([[9, 9, 1]], 'body', 'x')], all(painted))).toThrow(
      'OUT_OF_BOUNDS',
    );
    expect(painted).toEqual(before);
  });

  it('adjusts tags like Pixelorama when frames are inserted or removed', () => {
    const tags = [tag(1, 2), tag(4, 4)];
    expect(insertFrameIntoTags(tags, 0)).toEqual([tag(2, 3), tag(5, 5)].map((t, i) => ({ ...t, name: tags[i].name })));
    expect(insertFrameIntoTags(tags, 1).map(t => [t.from, t.to])).toEqual([
      [2, 3],
      [5, 5],
    ]);
    expect(insertFrameIntoTags(tags, 2).map(t => [t.from, t.to])).toEqual([
      [1, 3],
      [5, 5],
    ]);
    expect(insertFrameIntoTags(tags, 3).map(t => [t.from, t.to])).toEqual([
      [1, 3],
      [5, 5],
    ]);
    expect(insertFrameIntoTags(tags, 5).map(t => [t.from, t.to])).toEqual([
      [1, 2],
      [4, 5],
    ]);
    expect(removeFrameFromTags(tags, 0).map(t => [t.from, t.to])).toEqual([
      [0, 1],
      [3, 3],
    ]);
    expect(removeFrameFromTags(tags, 1).map(t => [t.from, t.to])).toEqual([
      [1, 1],
      [3, 3],
    ]);
    expect(removeFrameFromTags(tags, 4).map(t => [t.from, t.to])).toEqual([[1, 2]]);
    const doc = animated();
    const tagged = run(
      doc,
      [
        {
          op: 'set_tags',
          tags: [
            { name: 'start', from: 0, to: 0, direction: 'pingpong', loop: false },
            { name: 'end', from: 1, to: 2 },
          ],
        },
      ],
      all(doc),
    ).document;
    expect(tagged.tags).toEqual([
      { name: 'start', from: 0, to: 0, direction: 'pingpong', loop: false },
      { name: 'end', from: 1, to: 2, direction: 'forward', loop: true },
    ]);
    const shifted = run(
      tagged,
      [
        { op: 'duplicate_frame', frameId: 'idle_1', id: 'idle_1b' },
        { op: 'remove_frame', frameId: 'idle_3' },
      ],
      all(tagged),
    ).document;
    expect(shifted.tags.map(t => [t.name, t.from, t.to])).toEqual([
      ['start', 0, 1],
      ['end', 2, 2],
    ]);
    expect(() =>
      run(
        doc,
        [
          {
            op: 'set_tags',
            tags: [
              { name: 'a', from: 0, to: 0 },
              { name: 'a', from: 1, to: 1 },
            ],
          },
        ],
        all(doc),
      ),
    ).toThrow('INVALID_TAGS');
    expect(() => run(doc, [{ op: 'set_tags', tags: [{ name: 'a', from: 0, to: 3 }] }], all(doc))).toThrow(
      'INVALID_TAGS',
    );
    expect(() => run(doc, [{ op: 'set_tags', tags: [] }], { layerIds: ['body', 'sword'] })).toThrow(
      'FRAME_CHANGE_FORBIDDEN',
    );
  });

  it('stamps regions across frames and layers in over and replace mode', () => {
    let doc = animated();
    doc = run(doc, [
      { op: 'rows', layerId: 'body', frameId: 'idle_1', x: 0, y: 0, rows: ['12..', '.3..'] },
      { op: 'rows', layerId: 'sword', frameId: 'idle_2', x: 0, y: 0, rows: ['....', '2222'] },
    ]).document;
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
    expect(over.document.frames[1].cels.sword).toEqual([0, 1, 2, 0, 2, 2, 3, 2]);
    expect(over.document.frames[0]).toEqual(doc.frames[0]);
    expect(over.diff).toMatchObject({ changedFrames: ['idle_2'], changedLayers: ['sword'] });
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
    ).document;
    expect(replace.frames[1].cels.sword).toEqual([0, 1, 2, 0, 2, 0, 3, 2]);
    const inPlace = run(doc, [{ op: 'stamp', layerId: 'body', frameId: 'idle_3', sourceFrameId: 'idle_1' }], {
      layerIds: ['body'],
      frameIds: ['idle_3'],
    }).document;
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

  it('applies layer structure and palette rules to every frame', () => {
    const doc = run(animated(), [points([[0, 0, 1]], 'sword', 'idle_3')]).document;
    const layered = run(
      doc,
      [
        { op: 'duplicate_layer', layerId: 'sword', id: 'sword_copy', name: 'Copy' },
        { op: 'add_layer', id: 'fx', name: 'FX' },
        { op: 'remove_layer', layerId: 'body' },
      ],
      { layerIds: ['body', 'sword'], allowLayerChanges: true },
    ).document;
    expect(layered.frames.map(frame => Object.keys(frame.cels).sort())).toEqual(
      Array(3).fill(['fx', 'sword', 'sword_copy']),
    );
    expect(layered.frames[2].cels.sword_copy).toEqual(doc.frames[2].cels.sword);
    expect(() =>
      run(doc, [{ op: 'add_layer', id: 'fx', name: 'FX' }], {
        layerIds: ['body', 'sword'],
        frameIds: ['idle_1'],
        allowLayerChanges: true,
      }),
    ).toThrow('LAYER_CHANGE_FORBIDDEN');
    const locked = structuredClone(doc);
    locked.layers[1].locked = true;
    expect(() =>
      run(locked, [{ op: 'palette', colors: ['#00000000', '#00FF00', '#0000FF', '#FFFFFF'] }], {
        layerIds: ['body', 'sword'],
        allowPaletteChanges: true,
      }),
    ).toThrow('LAYER_LOCKED');
    expect(() =>
      run(doc, [{ op: 'palette', colors: ['#00000000', '#00FF00', '#0000FF', '#FFFFFF'] }], {
        layerIds: ['body', 'sword'],
        frameIds: ['idle_1'],
        allowPaletteChanges: true,
      }),
    ).toThrow('PALETTE_CHANGE_FORBIDDEN');
    const recolored = run(doc, [{ op: 'palette', colors: ['#00000000', '#00FF00', '#0000FF', '#FFFFFF'] }], {
      layerIds: ['body', 'sword'],
      allowPaletteChanges: true,
    });
    expect(recolored.diff).toMatchObject({ changedPixels: 1, changedFrames: ['idle_3'] });
  });
});

describe('selection masks, canvas size, merging and palette remapping', () => {
  const full = (doc: PixelDocument, extra: Partial<EditScope> = {}): EditScope => ({
    layerIds: doc.layers.map(layer => layer.id),
    allowLayerChanges: true,
    allowPaletteChanges: true,
    allowFrameChanges: true,
    ...extra,
  });
  const layered = () =>
    createDocument({
      width: 4,
      height: 4,
      palette,
      layers: [
        { id: 'a', name: 'A' },
        { id: 'b', name: 'B' },
        { id: 'c', name: 'C' },
      ],
    });

  it('writes only masked pixels and keeps fill, replace and outline inside the mask', () => {
    const doc = make();
    const scope: EditScope = { layerIds: ['base'], rect: { x: 0, y: 0, width: 2, height: 2 }, mask: ['#.', '##'] };
    expect(() => run(doc, [points([[1, 0, 1]])], scope)).toThrow('SCOPE_VIOLATION');
    const filled = run(doc, [{ op: 'fill', layerId: 'base', x: 0, y: 0, color: 1 }], scope);
    expect(filled.diff.changedPixels).toBe(3);
    expect([
      get(filled.document, 0, 0),
      get(filled.document, 1, 0),
      get(filled.document, 0, 1),
      get(filled.document, 1, 1),
    ]).toEqual([1, 0, 1, 1]);
    const global = run(doc, [{ op: 'fill', layerId: 'base', x: 0, y: 1, color: 2, contiguous: false }], scope);
    expect(global.diff.changedPixels).toBe(3);
    const replaced = run(filled.document, [{ op: 'replace', layerId: 'base', from: 1, to: 2 }], {
      layerIds: ['base'],
      rect: { x: 0, y: 0, width: 2, height: 2 },
      mask: ['##', '.#'],
    });
    expect([get(replaced.document, 0, 0), get(replaced.document, 0, 1), get(replaced.document, 1, 1)]).toEqual([
      2, 1, 2,
    ]);
    const dot = run(make(5, 5), [points([[2, 2, 1]])]).document;
    const outlined = run(dot, [{ op: 'outline', layerId: 'base', color: 2 }], {
      layerIds: ['base'],
      rect: { x: 1, y: 1, width: 3, height: 1 },
      mask: ['#.#'],
    });
    expect(outlined.diff.changedPixels).toBe(2);
    expect(() => run(doc, [points([[0, 0, 1]])], { layerIds: ['base'], mask: ['#'] })).toThrow('INVALID_SCOPE');
    expect(() =>
      run(doc, [points([[0, 0, 1]])], { layerIds: ['base'], rect: { x: 0, y: 0, width: 2, height: 1 }, mask: ['#'] }),
    ).toThrow('INVALID_SCOPE');
  });

  it('outlines four-neighbor, inside a rect and around the visible composite on another layer', () => {
    const dot = run(make(5, 5), [points([[2, 2, 1]])]).document;
    const plus = run(dot, [{ op: 'outline', layerId: 'base', color: 2, corners: false }]).document;
    expect(cel(plus, 0).filter(color => color === 2)).toHaveLength(4);
    const half = run(dot, [
      { op: 'outline', layerId: 'base', color: 2, rect: { x: 0, y: 0, width: 5, height: 2 } },
    ]).document;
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
    doc = run(doc, [
      points([[2, 2, 1]], 'art'),
      { op: 'outline', layerId: 'line', color: 3, reference: 'composite' },
    ]).document;
    expect(cel(doc, 0).filter(color => color === 3)).toHaveLength(8);
    expect(cel(doc, 1).filter(Boolean)).toHaveLength(1);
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
    ]).document;
    expect(cel(doc, 0).filter(Boolean)).toHaveLength(16);
    expect(get(doc, 2, 2)).toBe(0);
  });

  it('merges visible layers into the lowest one without changing the rendered image', () => {
    let doc = run(layered(), [
      points(
        [
          [0, 0, 1],
          [1, 0, 1],
        ],
        'a',
      ),
      points([[1, 0, 2]], 'b'),
      points([[2, 0, 3]], 'c'),
    ]).document;
    const before = composite(doc);
    const merged = run(doc, [{ op: 'merge_layers', layerIds: ['b', 'a'] }], full(doc));
    expect(merged.document.layers.map(layer => layer.id)).toEqual(['a', 'c']);
    expect(cel(merged.document, 0).slice(0, 3)).toEqual([1, 2, 0]);
    expect([...composite(merged.document)]).toEqual([...before]);
    expect(() => run(doc, [{ op: 'merge_layers', layerIds: ['a', 'c'] }], full(doc))).toThrow('Visible layers between');
    doc = run(doc, [{ op: 'update_layer', layerId: 'b', visible: false }], full(doc)).document;
    const skipping = run(doc, [{ op: 'merge_layers', layerIds: ['a', 'c'] }], full(doc)).document;
    expect(skipping.layers.map(layer => layer.id)).toEqual(['a', 'b']);
    expect(() => run(doc, [{ op: 'merge_layers', layerIds: ['a', 'b'] }], full(doc))).toThrow('Only visible layers');
    expect(() => run(doc, [{ op: 'merge_layers', layerIds: ['a', 'c'] }], { layerIds: ['a', 'b', 'c'] })).toThrow(
      'LAYER_CHANGE_FORBIDDEN',
    );
    doc.layers[0].locked = true;
    expect(() => run(doc, [{ op: 'merge_layers', layerIds: ['a', 'c'] }], full(doc))).toThrow('LAYER_LOCKED');
  });

  it('merges every frame of an animation', () => {
    let doc = createDocument({
      width: 2,
      height: 1,
      palette,
      layers: [
        { id: 'a', name: 'A' },
        { id: 'b', name: 'B' },
      ],
      frames: [{ id: 'f1' }, { id: 'f2' }],
    });
    doc = run(doc, [points([[0, 0, 1]], 'a', 'f1'), points([[1, 0, 2]], 'b', 'f2')]).document;
    const merged = run(doc, [{ op: 'merge_layers', layerIds: ['a', 'b'] }], full(doc)).document;
    expect(merged.frames.map(frame => frame.cels.a)).toEqual([
      [1, 0],
      [0, 2],
    ]);
    expect(Object.keys(merged.frames[1].cels)).toEqual(['a']);
  });

  it('pads, crops and shifts every layer and frame, moving the pivot', () => {
    let doc = createDocument({ width: 3, height: 2, palette, frames: [{ id: 'f1' }, { id: 'f2' }] });
    doc = run(doc, [
      points(
        [
          [0, 0, 1],
          [2, 1, 2],
        ],
        'base',
        'f1',
      ),
      points([[1, 1, 3]], 'base', 'f2'),
    ]).document;
    const padded = run(doc, [{ op: 'resize_canvas', width: 5, height: 4, offsetX: 1, offsetY: 1 }], full(doc));
    expect(padded.document).toMatchObject({ width: 5, height: 4, pivot: { x: 2.5, y: 2 } });
    expect(padded.document.frames[0].cels.base[1 * 5 + 1]).toBe(1);
    expect(padded.document.frames[0].cels.base[2 * 5 + 3]).toBe(2);
    expect(padded.document.frames[1].cels.base[2 * 5 + 2]).toBe(3);
    expect(padded.diff).toMatchObject({
      changedPixels: 40,
      changedFrames: ['f1', 'f2'],
      boundingBox: { x: 0, y: 0, width: 5, height: 4 },
    });
    const cropped = run(
      doc,
      [{ op: 'resize_canvas', width: 2, height: 1, offsetX: -1, offsetY: -1 }],
      full(doc),
    ).document;
    expect(cropped.frames.map(frame => frame.cels.base)).toEqual([
      [0, 2],
      [3, 0],
    ]);
    expect(cropped.pivot).toEqual({ x: 0.5, y: 0 });
    expect(validateDocument(cropped).valid).toBe(true);
    const drawn = run(
      doc,
      [{ op: 'resize_canvas', width: 6, height: 2 }, points([[5, 1, 1]], 'base', 'f2')],
      full(doc),
    ).document;
    expect(drawn.frames[1].cels.base[11]).toBe(1);
    expect(() => run(doc, [{ op: 'resize_canvas', width: 2, height: 2 }], { layerIds: ['base'] })).toThrow(
      'LAYER_CHANGE_FORBIDDEN',
    );
    expect(() => run(doc, [{ op: 'resize_canvas', width: 0, height: 2 }], full(doc))).toThrow('INVALID_SIZE');
    doc.layers[0].locked = true;
    expect(() => run(doc, [{ op: 'resize_canvas', width: 2, height: 2 }], full(doc))).toThrow('LAYER_LOCKED');
    expect(run(doc, [{ op: 'resize_canvas', width: 4, height: 2 }], full(doc)).document.width).toBe(4);
  });

  it('remaps pixels to the nearest colors of a new palette and keeps locked layers exact', () => {
    let doc = createDocument({
      width: 3,
      height: 1,
      palette,
      layers: [
        { id: 'a', name: 'A' },
        { id: 'b', name: 'B' },
      ],
    });
    doc = run(doc, [
      points(
        [
          [0, 0, 1],
          [1, 0, 2],
          [2, 0, 3],
        ],
        'a',
      ),
    ]).document;
    const remapped = run(
      doc,
      [{ op: 'palette', colors: ['#00000000', '#F0F0F0', '#EE1010'], remap: 'nearest' }],
      full(doc),
    ).document;
    expect(cel(remapped, 0)).toEqual([2, 2, 1]);
    expect(() => run(doc, [{ op: 'palette', colors: ['#00000000', '#F0F0F0', '#EE1010'] }], full(doc))).toThrow(
      'INVALID_PIXELS',
    );
    doc.layers[0].locked = true;
    expect(() =>
      run(doc, [{ op: 'palette', colors: ['#00000000', '#F0F0F0', '#EE1010'], remap: 'nearest' }], full(doc)),
    ).toThrow('LAYER_LOCKED');
    const reordered = run(
      doc,
      [{ op: 'palette', colors: ['#00000000', '#FFFFFF', '#0000FF', '#FF0000'], remap: 'nearest' }],
      full(doc),
    ).document;
    expect(cel(reordered, 0)).toEqual([3, 2, 1]);
  });

  it('finds the perceptually nearest opaque palette color', () => {
    expect(nearestColor('#FE0101', palette)).toBe(1);
    expect(nearestColor('#000000', ['#00000000', '#101010', '#FFFFFF'])).toBe(1);
  });

  it('raises and lowers the color budget together with the palette', () => {
    const doc = run(make(), [
      points([
        [0, 0, 1],
        [1, 0, 3],
      ]),
    ]).document;
    expect(doc.maxColors).toBe(3);
    const grown = [...palette, '#00FF00', '#FFFF00'];
    expect(() => run(doc, [{ op: 'palette', colors: grown }], full(doc))).toThrow('INVALID_PALETTE');
    const raised = run(doc, [{ op: 'palette', colors: grown, maxColors: 24 }], full(doc));
    expect(raised.document).toMatchObject({ maxColors: 24, palette: grown });
    expect(cel(raised.document, 0)).toEqual(cel(doc, 0));
    expect(raised.diff.changedPixels).toBe(0);
    expect(run(raised.document, [{ op: 'palette', colors: grown, maxColors: 5 }], full(doc)).document.maxColors).toBe(
      5,
    );
    expect(() => run(raised.document, [{ op: 'palette', colors: grown, maxColors: 4 }], full(doc))).toThrow(
      'INVALID_PALETTE',
    );
    expect(run(doc, [{ op: 'palette', colors: big(200), maxColors: 255 }], full(doc)).document).toMatchObject({
      maxColors: 255,
      palette: big(200),
    });
    expect(() => run(doc, [{ op: 'palette', colors: palette, maxColors: 256 }], full(doc))).toThrow(
      'INVALID_COLOR_LIMIT',
    );
    expect(() => run(doc, [{ op: 'palette', colors: grown, maxColors: 24 }], { layerIds: ['base'] })).toThrow(
      'PALETTE_CHANGE_FORBIDDEN',
    );
    const locked = { ...doc, paletteLocked: true };
    expect(() => run(locked, [{ op: 'palette', colors: palette, maxColors: 24 }], full(locked))).toThrow(
      'PALETTE_LOCKED',
    );
  });
});

describe('tilesets', () => {
  const full = (doc: PixelDocument): EditScope => ({
    layerIds: doc.layers.map(layer => layer.id),
    allowLayerChanges: true,
  });
  const tiled = (columns = 8, rows = 6, size = 2) =>
    createDocument({ width: columns * size, height: rows * size, palette, tileSize: { width: size, height: size } });

  it('sets, validates and removes a tile grid with terrains and per-tile metadata', () => {
    const doc = make(8, 4);
    expect(() => run(doc, [{ op: 'tileset', tileWidth: 3, tileHeight: 4 }], full(doc))).toThrow('TILE_GRID');
    expect(() => run(doc, [{ op: 'tileset', tileWidth: 4, tileHeight: 4 }], { layerIds: ['base'] })).toThrow(
      'LAYER_CHANGE_FORBIDDEN',
    );
    let next = run(
      doc,
      [
        {
          op: 'tileset',
          tileWidth: 4,
          tileHeight: 4,
          terrainMode: 'edge',
          terrains: [{ name: 'Weg', color: '#aa5500' }],
        },
      ],
      full(doc),
    ).document;
    expect(next.tileset).toEqual({
      tileWidth: 4,
      tileHeight: 4,
      terrainMode: 'edge',
      terrains: [{ name: 'Weg', color: '#AA5500' }],
      tiles: [],
    });
    next = run(
      next,
      [
        {
          op: 'tile_properties',
          tiles: [
            {
              id: 1,
              name: 'Weg',
              type: 'ground',
              probability: 0.5,
              collision: [{ x: 0, y: 2, width: 4, height: 2 }],
              terrain: [1, 0, 1, 0, 0, 0, 0, 0, 1],
            },
          ],
        },
      ],
      full(next),
    ).document;
    expect(next.tileset!.tiles).toEqual([
      {
        id: 1,
        name: 'Weg',
        type: 'ground',
        probability: 0.5,
        collision: [{ x: 0, y: 2, width: 4, height: 2 }],
        terrain: [1, 0, 1, 0, 0, 0, 0, 0, 1],
      },
    ]);
    expect(validateDocument(next).valid).toBe(true);
    const cleared = run(
      next,
      [
        {
          op: 'tile_properties',
          tiles: [{ id: 1, name: null, collision: null, probability: null, type: null, terrain: null }],
        },
      ],
      full(next),
    ).document;
    expect(cleared.tileset!.tiles).toEqual([]);
    expect(() => run(next, [{ op: 'tile_properties', tiles: [{ id: 2, name: 'x' }] }], full(next))).toThrow(
      'INVALID_TILE',
    );
    expect(() =>
      run(next, [{ op: 'tile_properties', tiles: [{ id: 0, terrain: [0, 1, 0, 0, 0, 0, 0, 0, 0] }] }], full(next)),
    ).toThrow('INVALID_TILESET');
    expect(() =>
      run(
        next,
        [{ op: 'tile_properties', tiles: [{ id: 0, collision: [{ x: 2, y: 0, width: 3, height: 1 }] }] }],
        full(next),
      ),
    ).toThrow('INVALID_TILESET');
    const mixed = run(next, [{ op: 'tileset', terrainMode: 'corner', terrains: [] }], full(next)).document;
    expect(mixed.tileset!.tiles).toEqual([
      { id: 1, name: 'Weg', type: 'ground', probability: 0.5, collision: [{ x: 0, y: 2, width: 4, height: 2 }] },
    ]);
    expect(run(next, [{ op: 'tileset', tileWidth: 2, tileHeight: 2 }], full(next)).document.tileset!.tiles).toEqual([]);
    expect(run(next, [{ op: 'remove_tileset' }], full(next)).document.tileset).toBeUndefined();
    expect(() => run(doc, [{ op: 'remove_tileset' }], full(doc))).toThrow('NO_TILESET');
  });

  it('keeps tile metadata with its pixels when the canvas grows or shrinks by whole tiles', () => {
    let doc = tiled(2, 2, 2);
    doc = run(
      doc,
      [
        {
          op: 'tile_properties',
          tiles: [
            { id: 1, name: 'b' },
            { id: 3, name: 'd' },
          ],
        },
      ],
      full(doc),
    ).document;
    const grown = run(doc, [{ op: 'resize_canvas', width: 6, height: 4, offsetX: 2 }], full(doc)).document;
    expect(grown.tileset!.tiles).toEqual([
      { id: 2, name: 'b' },
      { id: 5, name: 'd' },
    ]);
    const cropped = run(doc, [{ op: 'resize_canvas', width: 2, height: 4, offsetX: -2 }], full(doc)).document;
    expect(cropped.tileset!.tiles).toEqual([
      { id: 0, name: 'b' },
      { id: 1, name: 'd' },
    ]);
    expect(() => run(doc, [{ op: 'resize_canvas', width: 5, height: 4 }], full(doc))).toThrow('TILE_GRID');
  });

  it('offsets a region with wrap-around', () => {
    const doc = run(make(4, 1), [
      points([
        [0, 0, 1],
        [3, 0, 2],
      ]),
    ]).document;
    expect(cel(run(doc, [{ op: 'shift', layerId: 'base', dx: 1, dy: 0 }]).document, 0)).toEqual([2, 1, 0, 0]);
    expect(
      cel(
        run(doc, [{ op: 'shift', layerId: 'base', dx: -1, dy: 3, rect: { x: 0, y: 0, width: 2, height: 1 } }]).document,
        0,
      ),
    ).toEqual([0, 1, 0, 2]);
  });

  it('completes a blob template from five key tiles and labels it as a mixed terrain', () => {
    let doc = tiled();
    // Key tiles as 2x2 tiles in a single color each: single, horizontal, vertical, cross, fill.
    doc = run(doc, [{ op: 'rows', layerId: 'base', x: 0, y: 0, rows: ['1122331122', '1122331122'] }]).document;
    const filled = run(doc, [{ op: 'autotile', layerId: 'base', template: 'blob' }], full(doc));
    const result = filled.document;
    expect(result.tileset!.terrainMode).toBe('mixed');
    expect(result.tileset!.terrains).toEqual([{ name: 'Terrain 1', color: '#6DAA2C' }]);
    expect(result.tileset!.tiles).toHaveLength(47);
    expect(result.tileset!.tiles[0]).toEqual({ id: 0, terrain: [0, 0, 0, 0, 0, 0, 0, 0, 1] });
    expect(validateDocument(result).issues.some(issue => issue.code === 'TERRAIN_INCOMPLETE')).toBe(false);
    expect(filled.diff.changedPixels).toBeGreaterThan(100);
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
    ).document;
    expect(edge.tileset).toMatchObject({
      terrainMode: 'edge',
      terrains: [{ name: 'Terrain 1' }, { name: 'Terrain 2' }],
    });
    expect(edge.tileset!.tiles.map(tile => tile.id)).toEqual(Array.from({ length: 16 }, (_, i) => 8 + i));
    const incomplete = run(
      result,
      [{ op: 'tile_properties', tiles: [{ id: 46, terrain: null }] }],
      full(result),
    ).document;
    expect(validateDocument(incomplete).issues.find(issue => issue.code === 'TERRAIN_INCOMPLETE')?.message).toContain(
      '1 mixed combinations',
    );
  });
});

describe('batch errors an agent can act on', () => {
  const failure = (action: () => unknown) => {
    try {
      action();
    } catch (error) {
      return error as Error & { operationIndex?: number };
    }
    throw new Error('expected a failure');
  };

  it('names the failing operation, its index and the offending position', () => {
    const doc = make(8, 8);
    const ok: Operation = { op: 'rect', layerId: 'base', x: 0, y: 0, width: 2, height: 2, color: 1 };
    const clipped = failure(() => run(doc, [ok, ok, points([[9, 3, 1]]), ok]));
    expect(clipped.message).toBe(
      'OUT_OF_BOUNDS: operations[2] (pixels): Operation would clip an opaque pixel at (9, 3); the canvas is 8×8.',
    );
    expect(clipped.operationIndex).toBe(2);
    const invalidClip = failure(() => run(doc, [ok, { ...ok, clip: 'yes' } as unknown as Operation]));
    expect(invalidClip.message).toBe('INVALID_OPERATION: operations[1] (rect): clip must be boolean.');
    expect(invalidClip.operationIndex).toBe(1);
    expect(
      failure(() => run(doc, [ok, { op: 'rows', layerId: 'base', x: 0, y: 0, rows: ['1111', '111', '1111'] }])).message,
    ).toBe(
      'INVALID_ROWS: operations[1] (rows): Rows must be strings of equal length: row 1 has 3 characters, row 0 has 4.',
    );
    expect(failure(() => run(doc, [{ op: 'rows', layerId: 'base', x: 5, y: 0, rows: ['1111'] }])).message).toContain(
      'INVALID_RECT: operations[0] (rows): The rows block (x 5, y 0, 4×1) must have positive integer dimensions inside the 8×8 canvas.',
    );
    expect(failure(() => run(doc, [points([[1, 1, 7]])])).message).toContain(
      'Color 7 must be an existing palette index (0..3).',
    );
    expect(
      failure(() => run(doc, [points([[4, 4, 1]])], { layerIds: ['base'], rect: { x: 0, y: 0, width: 2, height: 2 } }))
        .message,
    ).toContain('SCOPE_VIOLATION: operations[0] (pixels): Operation changes the pixel at (4, 4)');
    expect(
      failure(() => run(doc, [{ op: 'patch', layerId: 'base', x: 0, y: 0, width: 2, height: 2, pixels: [1, 1, 1] }]))
        .message,
    ).toContain('Patch needs 2×2 = 4 pixels, got 3.');
  });
});

describe('drawing on several frames at once', () => {
  const animation = () =>
    createDocument({ width: 4, height: 2, palette, frames: [{ id: 'a' }, { id: 'b' }, { id: 'c' }] });
  const full: EditScope = { layerIds: ['base'] };

  it('repeats a drawing operation on listed frames and on all frames in scope', () => {
    const listed = run(
      animation(),
      [{ op: 'rows', layerId: 'base', frameIds: ['a', 'c'], x: 0, y: 0, rows: ['12'] }],
      full,
    );
    expect(listed.diff.changedFrames).toEqual(['a', 'c']);
    expect([
      cel(listed.document, 0, 0).slice(0, 2),
      cel(listed.document, 0, 1).slice(0, 2),
      cel(listed.document, 0, 2).slice(0, 2),
    ]).toEqual([
      [1, 2],
      [0, 0],
      [1, 2],
    ]);
    const all = run(
      animation(),
      [{ op: 'rect', layerId: 'base', frameIds: 'all', x: 0, y: 0, width: 4, height: 1, color: 3 }],
      full,
    );
    expect(all.diff).toMatchObject({ changedFrames: ['a', 'b', 'c'], changedPixels: 12 });
    const scoped = run(
      animation(),
      [{ op: 'rect', layerId: 'base', frameIds: 'all', x: 0, y: 0, width: 1, height: 1, color: 2 }],
      { layerIds: ['base'], frameIds: ['b', 'c'] },
    );
    expect(scoped.diff.changedFrames).toEqual(['b', 'c']);
  });

  it('includes frames added earlier in the batch and keeps a stamp source per frame', () => {
    const grown = run(
      animation(),
      [
        { op: 'pixels', layerId: 'base', frameId: 'a', points: [[0, 0, 1]] },
        { op: 'duplicate_frame', frameId: 'a', id: 'a2' },
        { op: 'pixels', layerId: 'base', frameIds: 'all', points: [[3, 1, 2]] },
        {
          op: 'stamp',
          layerId: 'base',
          frameIds: ['b', 'c'],
          sourceFrameId: 'a',
          rect: { x: 0, y: 0, width: 1, height: 1 },
          dx: 1,
        },
      ],
      { ...full, allowFrameChanges: true },
    ).document;
    expect(grown.frames.map(frame => frame.id)).toEqual(['a', 'a2', 'b', 'c']);
    expect(grown.frames.map(frame => frame.cels.base[7])).toEqual([2, 2, 2, 2]);
    expect(grown.frames.map(frame => frame.cels.base[1])).toEqual([0, 0, 1, 1]);
  });

  it('rejects ambiguous, repeated, unknown and out-of-scope frame targets', () => {
    const doc = animation();
    const draw = (extra: object): Operation =>
      ({ op: 'pixels', layerId: 'base', points: [[0, 0, 1]], ...extra }) as Operation;
    expect(() => run(doc, [draw({ frameId: 'a', frameIds: ['b'] })], full)).toThrow(
      'INVALID_OPERATION: operations[0] (pixels): Give frameId or frameIds, not both.',
    );
    expect(() => run(doc, [draw({ frameIds: ['a', 'a'] })], full)).toThrow('INVALID_FRAMES');
    expect(() => run(doc, [draw({ frameIds: ['a', 'zz'] })], full)).toThrow('UNKNOWN_FRAME');
    expect(() => run(doc, [draw({ frameIds: ['a', 'b'] })], { layerIds: ['base'], frameIds: ['a'] })).toThrow(
      'SCOPE_VIOLATION',
    );
    // Frame structure operations keep their own frameIds list.
    expect(
      run(doc, [{ op: 'frame_duration', frameIds: ['a', 'b'], durationMs: 200 }], {
        ...full,
        allowFrameChanges: true,
      }).document.frames.map(frame => frame.durationMs),
    ).toEqual([200, 200, 100]);
  });
});

describe('stamping from another asset', () => {
  const source = () => {
    const doc = createDocument({
      width: 3,
      height: 2,
      palette: ['#00000000', '#0000ff', '#00FF00', '#FF0000'],
      layers: [
        { id: 'body', name: 'Body' },
        { id: 'hat', name: 'Hat' },
      ],
      frames: [{ id: 'one' }, { id: 'two' }],
    });
    return applyOperations(
      doc,
      [
        { op: 'rows', layerId: 'body', frameId: 'one', x: 0, y: 0, rows: ['12.', '.3.'] },
        { op: 'rows', layerId: 'hat', frameId: 'one', x: 0, y: 0, rows: ['..3', '...'] },
        { op: 'rows', layerId: 'body', frameId: 'two', x: 0, y: 0, rows: ['333', '...'] },
      ],
      { layerIds: ['body', 'hat'] },
    ).document;
  };
  const context = {
    resolveAsset: (id: string) => {
      if (id !== 'other') throw new Error('NOT_FOUND: unknown asset');
      return source();
    },
  };
  const stamp = (doc: PixelDocument, extra: object) =>
    applyOperations(
      doc,
      [{ op: 'stamp', layerId: 'base', sourceAssetId: 'other', ...extra } as Operation],
      { layerIds: ['base'] },
      context,
    );

  it('copies the visible composite by color value, with offset, region, layer and frame choice', () => {
    // palette here: 1 red, 2 blue, 3 white — the source indices differ, so colors must be matched by hex.
    const target = createDocument({
      width: 6,
      height: 4,
      palette: ['#00000000', '#FF0000', '#0000FF', '#FFFFFF', '#00FF00'],
    });
    const whole = stamp(target, { dx: 2, dy: 1 }).document;
    expect([cel(whole).slice(6, 12), cel(whole).slice(12, 18)]).toEqual([
      [0, 0, 2, 4, 1, 0],
      [0, 0, 0, 1, 0, 0],
    ]);
    const layer = stamp(target, { sourceLayerId: 'hat' }).document;
    expect(cel(layer).slice(0, 3)).toEqual([0, 0, 1]);
    const region = stamp(target, {
      sourceFrameId: 'two',
      rect: { x: 1, y: 0, width: 2, height: 1 },
      dx: -1,
      dy: 3,
    }).document;
    expect(cel(region).slice(18, 24)).toEqual([1, 1, 0, 0, 0, 0]);
    const replaced = applyOperations(
      whole,
      [{ op: 'stamp', layerId: 'base', sourceAssetId: 'other', sourceLayerId: 'hat', dx: 2, dy: 1, mode: 'replace' }],
      { layerIds: ['base'] },
      context,
    ).document;
    expect(cel(replaced).slice(6, 12)).toEqual([0, 0, 0, 0, 1, 0]);
  });

  it('reports missing colors, approximates on request and explains bad sources', () => {
    const narrow = createDocument({ width: 6, height: 4, palette: ['#00000000', '#FF0000', '#000080'] });
    expect(() => stamp(narrow, {})).toThrow(
      'PALETTE_MISMATCH: operations[0] (stamp): The source uses #0000FF, #00FF00, which this palette lacks.',
    );
    expect(cel(stamp(narrow, { colorMatch: 'nearest' }).document).slice(0, 3)).toEqual([2, 2, 1]);
    expect(() => stamp(narrow, { sourceLayerId: 'cape', colorMatch: 'nearest' })).toThrow(
      'UNKNOWN_LAYER: operations[0] (stamp): The source asset has no layer cape; its layers are body, hat.',
    );
    expect(() => stamp(narrow, { sourceFrameId: 'nine', colorMatch: 'nearest' })).toThrow('its frames are one, two');
    expect(() => stamp(narrow, { rect: { x: 2, y: 0, width: 2, height: 1 }, colorMatch: 'nearest' })).toThrow(
      'INVALID_RECT: operations[0] (stamp): The source rect must lie inside the 3×2 source canvas.',
    );
    expect(() => stamp(narrow, { sourceLayerId: 'hat', dx: -7, clip: true })).toThrow(
      'OUT_OF_BOUNDS: operations[0] (stamp): With clip, points may lie at most one canvas size beyond the 6×4 canvas.',
    );
    expect(() =>
      stamp(createDocument({ width: 2, height: 2, palette: ['#00000000', '#0000FF', '#00FF00', '#FF0000'] }), {}),
    ).toThrow('OUT_OF_BOUNDS');
    expect(() => stamp(narrow, { sourceAssetId: 'gone' })).toThrow('NOT_FOUND: operations[0] (stamp): unknown asset');
    expect(() =>
      previewOperations(narrow, [{ op: 'stamp', layerId: 'base', sourceAssetId: 'other' }], { layerIds: ['base'] }),
    ).toThrow('INVALID_OPERATION');
  });
});

describe('palette roles and ramps', () => {
  const named = () =>
    createDocument({
      width: 2,
      height: 2,
      palette,
      maxColors: 8,
      paletteNames: ['', 'blood', 'water'],
      ramps: [{ name: 'cold', indices: [2, 3] }],
    });
  const meta: EditScope = { layerIds: ['base'], allowLayerChanges: true };
  const colors: EditScope = { layerIds: ['base'], allowPaletteChanges: true };

  it('gives every preset its own palette with named colors and valid ramps', () => {
    expect(STYLE_PRESETS['16-bit'].palette).not.toEqual(STYLE_PRESETS['8-bit'].palette);
    expect(STYLE_PRESETS['16-bit'].palette).toHaveLength(33);
    for (const style of Object.values(STYLE_PRESETS)) {
      const doc = createDocument(style);
      expect(doc.paletteNames).toHaveLength(style.palette.length);
      expect(doc.paletteNames!.slice(1).every(Boolean)).toBe(true);
      expect(validateDocument(doc).valid).toBe(true);
    }
  });

  it('pads short name lists and rejects names or ramps that do not fit the palette', () => {
    expect(named().paletteNames).toEqual(['', 'blood', 'water', '']);
    expect(createDocument({ width: 1, height: 1, palette }).paletteNames).toBeUndefined();
    expect(() => createDocument({ width: 1, height: 1, palette, paletteNames: ['', 'a', 'b', 'c', 'd'] })).toThrow(
      'INVALID_PALETTE_NAMES',
    );
    expect(() => createDocument({ width: 1, height: 1, palette, ramps: [{ name: 'bad', indices: [1, 9] }] })).toThrow(
      'INVALID_PALETTE_NAMES',
    );
    expect(() =>
      createDocument({
        width: 1,
        height: 1,
        palette,
        ramps: [
          { name: 'x', indices: [1, 2] },
          { name: 'x', indices: [2, 3] },
        ],
      }),
    ).toThrow('unique name');
  });

  it('names colors and replaces ramps without touching pixels, also on a locked palette', () => {
    const locked = { ...named(), paletteLocked: true };
    const result = run(
      locked,
      [
        {
          op: 'palette_names',
          names: [
            { index: 3, name: 'foam' },
            { index: 1, name: null },
          ],
          ramps: [{ name: 'sea', indices: [2, 3] }],
        },
      ],
      meta,
    );
    expect(result.document).toMatchObject({
      paletteNames: ['', '', 'water', 'foam'],
      ramps: [{ name: 'sea', indices: [2, 3] }],
    });
    expect(result.diff.changedPixels).toBe(0);
    expect(named().ramps).toEqual([{ name: 'cold', indices: [2, 3] }]);
    expect(() => run(named(), [{ op: 'palette_names', names: [{ index: 4, name: 'none' }] }], meta)).toThrow(
      'INVALID_PALETTE_NAMES',
    );
    expect(() => run(named(), [{ op: 'palette_names', ramps: [{ name: 'short', indices: [2] }] }], meta)).toThrow(
      'INVALID_PALETTE_NAMES',
    );
    expect(() => run(named(), [{ op: 'palette_names' }], meta)).toThrow('needs names or ramps');
    expect(() =>
      run(named(), [{ op: 'palette_names', names: [{ index: 1, name: 'x' }] }], { layerIds: ['base'] }),
    ).toThrow('LAYER_CHANGE_FORBIDDEN');
    const cleared = run(
      named(),
      [
        {
          op: 'palette_names',
          names: [
            { index: 1, name: null },
            { index: 2, name: null },
          ],
          ramps: [],
        },
      ],
      meta,
    ).document;
    expect(cleared.paletteNames).toBeUndefined();
    expect(cleared.ramps).toBeUndefined();
  });

  it('keeps roles with their palette slot, fits them to a shorter palette and drops them on a remap', () => {
    const recolored = run(
      named(),
      [{ op: 'palette', colors: ['#00000000', '#AA0000', '#000088', '#EEEEEE', '#123456'] }],
      colors,
    ).document;
    expect(recolored).toMatchObject({
      paletteNames: ['', 'blood', 'water', '', ''],
      ramps: [{ name: 'cold', indices: [2, 3] }],
    });
    const shorter = run(named(), [{ op: 'palette', colors: ['#00000000', '#AA0000', '#000088'] }], colors).document;
    expect(shorter.paletteNames).toEqual(['', 'blood', 'water']);
    expect(shorter.ramps).toBeUndefined();
    const remapped = run(
      named(),
      [{ op: 'palette', colors: ['#00000000', '#101010', '#F0F0F0'], remap: 'nearest' }],
      colors,
    ).document;
    expect(remapped.paletteNames).toBeUndefined();
    const renamed = run(
      named(),
      [
        {
          op: 'palette',
          colors: ['#00000000', '#101010', '#F0F0F0'],
          remap: 'nearest',
          names: [null, 'ink', 'paper'],
          ramps: [{ name: 'mono', indices: [1, 2] }],
        },
      ],
      colors,
    ).document;
    expect(renamed).toMatchObject({ paletteNames: ['', 'ink', 'paper'], ramps: [{ name: 'mono', indices: [1, 2] }] });
    expect(() =>
      run(
        named(),
        [{ op: 'palette', colors: ['#00000000', '#101010'], ramps: [{ name: 'gone', indices: [1, 3] }] }],
        colors,
      ),
    ).toThrow('INVALID_PALETTE_NAMES');
  });
});

describe('agent drawing aids', () => {
  const rowsOf = (doc: PixelDocument) =>
    Array.from({ length: doc.height }, (_, y) =>
      Array.from({ length: doc.width }, (_, x) => get(doc, x, y) || '.').join(''),
    );
  const ramped = (width: number, height: number) =>
    createDocument({
      width,
      height,
      palette: ['#00000000', '#301010', '#803030', '#F08080', '#FFFFFF'],
      ramps: [{ name: 'red', indices: [1, 2, 3] }],
    });

  it('clips shapes at the canvas edge only on request and reports the dropped pixels', () => {
    const doc = make();
    expect(() => run(doc, [{ op: 'rect', layerId: 'base', x: 2, y: 2, width: 4, height: 4, color: 1 }])).toThrow(
      'INVALID_RECT: operations[0] (rect): Rectangle (x 2, y 2, 4×4) must have positive integer dimensions inside the 4×4 canvas.',
    );
    const clipped = run(doc, [
      { op: 'rect', layerId: 'base', x: 2, y: 2, width: 4, height: 4, color: 1, clip: true },
      { op: 'line', layerId: 'base', x1: -2, y1: 0, x2: 5, y2: 0, color: 2, clip: true },
    ]);
    expect(rowsOf(clipped.document)).toEqual(['2222', '....', '..11', '..11']);
    expect(clipped.warnings).toEqual([
      'operations[0] (rect): 12 opaque pixels beyond the 4×4 canvas were clipped.',
      'operations[1] (line): 4 opaque pixels beyond the 4×4 canvas were clipped.',
    ]);
    expect(run(doc, [points([[1, 1, 1]])]).warnings).toEqual([]);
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
    const doc = run(make(), [points([[3, 1, 1]])]).document;
    for (const op of ['move', 'copy', 'stamp'] as const) {
      expect(() => run(doc, [{ op, layerId: 'base', dx: 5, dy: 0, clip: true }])).toThrow(
        `OUT_OF_BOUNDS: operations[0] (${op}): With clip, points may lie at most one canvas size beyond the 4×4 canvas.`,
      );
      expect(get(doc, 3, 1)).toBe(1);
      expect(run(doc, [{ op, layerId: 'base', dx: 4, dy: 0, clip: true }]).warnings).toHaveLength(1);
    }
    expect(() => run(make(), [{ op: 'stamp', layerId: 'base', dx: -5, clip: true }])).toThrow('OUT_OF_BOUNDS');
    const tall = run(make(2, 5), [points([[0, 0, 1]])]).document;
    expect(() => run(tall, [{ op: 'rotate', layerId: 'base', turns: 1, clip: true }])).toThrow('OUT_OF_BOUNDS');
  });

  it('counts each clipped position once per frame, even where edges and fills overlap', () => {
    const doc = createDocument({ width: 4, height: 4, palette, frames: [{ id: 'a' }, { id: 'b' }] });
    for (const filled of [true, false]) {
      const result = run(doc, [
        {
          op: 'polygon',
          layerId: 'base',
          frameIds: 'all',
          points: [
            [-1, 0],
            [1, 0],
            [1, 2],
            [-1, 2],
          ],
          color: 1,
          filled,
          clip: true,
        },
      ]);
      expect(result.warnings).toEqual(['operations[0] (polygon): 6 opaque pixels beyond the 4×4 canvas were clipped.']);
    }
    const repeated = run(make(), [
      {
        op: 'pixels',
        layerId: 'base',
        clip: true,
        points: [
          [-1, 0, 1],
          [-1, 0, 2],
          [4, 0, 0],
        ],
      },
    ]);
    expect(repeated.warnings).toEqual(['operations[0] (pixels): 1 opaque pixels beyond the 4×4 canvas were clipped.']);
    const full = run(make(3, 3), [
      {
        op: 'polygon',
        layerId: 'base',
        clip: true,
        color: 1,
        points: [
          [-3, -3],
          [5, -3],
          [5, 5],
          [-3, 5],
        ],
      },
    ]);
    expect(full.warnings).toEqual(['operations[0] (polygon): 72 opaque pixels beyond the 3×3 canvas were clipped.']);
  });

  it('dithers fills and shapes with the patterns of the editor', () => {
    const checker = run(make(), [
      { op: 'fill', layerId: 'base', x: 0, y: 0, color: 1, pattern: 'checker', secondary: 2 },
    ]).document;
    expect(rowsOf(checker)).toEqual(['1212', '2121', '1212', '2121']);
    const lines = run(checker, [
      { op: 'rect', layerId: 'base', x: 0, y: 0, width: 4, height: 2, color: 3, pattern: 'lines-v' },
    ]).document;
    expect(rowsOf(lines)).toEqual(['3232', '3131', '1212', '2121']);
    // A plain fill with the color under the start point changes nothing; a pattern still fills its gaps.
    const gaps = run(make(), [
      { op: 'fill', layerId: 'base', x: 0, y: 0, color: 0, pattern: 'checker', secondary: 1 },
    ]).document;
    expect(rowsOf(gaps)).toEqual(['.1.1', '1.1.', '.1.1', '1.1.']);
    const ring = run(make(), [
      { op: 'ellipse', layerId: 'base', x: 0, y: 0, width: 4, height: 4, color: 3, pattern: 'bayer-25', secondary: 1 },
    ]).document;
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
    ]).document;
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
    ]).document;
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
    expect(rowsOf(clipped.document)).toEqual([
      '1.....11',
      '........',
      '........',
      '........',
      '........',
      '........',
      '1.......',
      '1.......',
    ]);
    expect(clipped.warnings).toEqual(['operations[0] (curve): 10 opaque pixels beyond the 8×8 canvas were clipped.']);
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
    expect(rowsOf(run(doc, [{ ...box, dither: false }]).document)).toEqual([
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
    expect(rowsOf(run(make(12, 1), [{ ...bands, width: 12 }]).document)).toEqual(['111122223333']);
    expect(rowsOf(run(make(2, 1), [{ ...bands, width: 2 }]).document)).toEqual(['13']);
    expect(rowsOf(run(doc, [box]).document)).toEqual(['1111', '1211', '2122', '1222', '3232', '2323', '3333', '3333']);
    expect(rowsOf(run(doc, [{ ...box, colors: [1, 3], direction: 'left', dither: false }]).document)).toEqual(
      new Array(8).fill('3311'),
    );
    const shape = run(doc, [{ op: 'rect', layerId: 'base', x: 1, y: 0, width: 2, height: 8, color: 1 }]).document;
    expect(
      rowsOf(run(shape, [{ ...box, colors: [2, 3], dither: false, preserveTransparency: true }]).document),
    ).toEqual(['.22.', '.22.', '.22.', '.22.', '.33.', '.33.', '.33.', '.33.']);
    expect(() => run(doc, [{ ...box, colors: [1] }])).toThrow(
      'INVALID_COLORS: operations[0] (gradient): A gradient needs 2..16 colors.',
    );
  });

  it('outlines a shape with darker shades of the ramp colors it touches', () => {
    const doc = run(ramped(4, 4), [
      { op: 'rect', layerId: 'base', x: 1, y: 1, width: 2, height: 1, color: 3 },
      points([[2, 2, 4]]),
    ]).document;
    const outlined = run(doc, [{ op: 'outline', layerId: 'base', darken: 1, color: 1, corners: false }]).document;
    // Sides before corners and the top side first: (1, 2) takes the darker shade of the 3 above it, not the 4 beside it.
    expect(rowsOf(outlined)).toEqual(['.22.', '2332', '.241', '..1.']);
    expect(
      rowsOf(run(doc, [{ op: 'outline', layerId: 'base', darken: 9, color: 2, corners: false }]).document),
    ).toEqual(['.11.', '1331', '.142', '..2.']);
    expect(() => run(doc, [{ op: 'outline', layerId: 'base', darken: 1 }])).toThrow(
      'NO_RAMP: operations[0] (outline): Palette index 4 is in no ramp; add it to a ramp with palette_names or pass color as a fallback.',
    );
    expect(() => run(doc, [{ op: 'outline', layerId: 'base' }])).toThrow(
      'INVALID_OPERATION: operations[0] (outline): Outline needs color, or darken to shade each outline pixel from the ramp of its neighbor.',
    );
  });

  it('names where isolated and stray pixels are and leaves dither patterns alone', () => {
    const doc = make(6, 6);
    setCel(
      doc,
      0,
      [1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 2, 2, 0, 0, 0, 0, 2, 3, 0, 0, 0, 0, 0, 0, 0],
    );
    const report = validateDocument(doc);
    expect(report).toMatchObject({ isolatedPixels: 1, strayPixels: 1 });
    expect(report.issues.map(issue => issue.message)).toEqual([
      '1 visible pixels have no opaque neighbor, at (0, 0).',
      '1 pixels have no pixel of their own color within two pixels (fine for intended details such as an eye or a highlight), at (4, 4).',
    ]);
    const sprinkled = make(12, 1);
    setCel(
      sprinkled,
      0,
      Array.from({ length: 12 }, (_, x) => (x % 2 ? 0 : 1)),
    );
    expect(validateDocument(sprinkled).issues[0].message).toBe(
      '6 visible pixels have no opaque neighbor, at (0, 0), (2, 0), (4, 0), (6, 0), (8, 0), (10, 0).',
    );
    const many = make(24, 1);
    setCel(
      many,
      0,
      Array.from({ length: 24 }, (_, x) => (x % 2 ? 0 : 1)),
    );
    expect(validateDocument(many).issues[0].message).toMatch(/, \(18, 0\) and 2 more\.$/);
    const dithered = run(make(8, 8), [
      { op: 'fill', layerId: 'base', x: 0, y: 0, color: 1, pattern: 'bayer-25', secondary: 2 },
    ]).document;
    expect(validateDocument(dithered)).toMatchObject({ isolatedPixels: 0, strayPixels: 0 });
    for (const direction of ['down', 'right'] as const) {
      const gradient = run(make(300, 300), [
        { op: 'gradient', layerId: 'base', x: 0, y: 0, width: 300, height: 300, colors: [1, 2], direction },
      ]);
      expect(gradient.validation.strayPixels).toBe(0);
    }
    for (const pattern of ['bayer-12', 'diagonal'] as const) {
      const strip = run(make(8, 2), [{ op: 'fill', layerId: 'base', x: 0, y: 0, color: 1, pattern, secondary: 2 }]);
      expect(strip.validation.strayPixels).toBe(0);
    }
    const unrelated = make(4, 1);
    setCel(unrelated, 0, [1, 2, 2, 1]);
    expect(validateDocument(unrelated).strayPixels).toBe(2);
  });
});
