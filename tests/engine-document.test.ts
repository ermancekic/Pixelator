import { describe, expect, it } from 'vitest';
import { assertDocument, composite, createDocument, nearestColor, readIndices } from '../web/core/engine.js';
import type { PixelDocument, Tileset } from '../web/core/types.js';
import { cel, get, make, palette, points, run, setCel } from './helpers.js';

/** Transparency plus `count` distinct opaque colors. */
const big = (count: number) => [
  '#00000000',
  ...Array.from({ length: count }, (_, i) => `#${(i + 1).toString(16).padStart(6, '0')}`),
];

describe('pixel document validation and composition', () => {
  it('creates independent transparent rasters', () => {
    const a = make();
    const b = make();
    cel(a, 0)[0] = 1;
    expect(get(b, 0, 0)).toBe(0);
    expect(b.pivot).toEqual({ x: 2, y: 2 });
    expect([...composite(b)]).toEqual(new Array(64).fill(0));
  });

  it.each([0, -1, 2.5, NaN, Infinity, Number.MAX_SAFE_INTEGER + 1])('rejects invalid canvas dimension %s', width => {
    expect(() => make(width, 4)).toThrow('INVALID_SIZE');
  });

  it('limits a canvas to 4096 by 4096 pixels in any shape', () => {
    expect(() => make(4096 * 4096 + 1, 1)).toThrow('INVALID_SIZE');
    expect(() => make(4096, 4097)).toThrow('INVALID_SIZE');
  });

  it('rejects an unsafe total pixel count before allocating the raster', () => {
    expect(() => make(Number.MAX_SAFE_INTEGER, 2)).toThrow('INVALID_SIZE');
  });

  it('enforces binary alpha, palette budget and exact raster lengths', () => {
    const size = { width: 4, height: 4 };
    expect(() => createDocument({ ...size, palette: ['#00000000', '#FF000080'] })).toThrow('INVALID_PALETTE');
    expect(() => createDocument({ ...size, palette, maxColors: 2 })).toThrow('INVALID_PALETTE');
    expect(() => createDocument({ ...size, palette, maxColors: 256 })).toThrow('INVALID_COLOR_LIMIT');
    expect(createDocument({ ...size, palette: big(255) }).maxColors).toBe(255);
    expect(() => createDocument({ ...size, palette: big(256) })).toThrow();
    const doc = make();
    cel(doc, 0).pop();
    expect(() => assertDocument(doc)).toThrow('INVALID_PIXELS');
    expect(() => composite(doc)).toThrow('INVALID_PIXELS');
  });

  it('rejects malformed and sparse documents instead of throwing incidental errors', () => {
    expect(() => assertDocument(null as unknown as PixelDocument)).toThrow('INVALID_DOCUMENT');
    const doc = make();
    const sparse = [...cel(doc)];
    delete sparse[0];
    setCel(doc, 0, sparse);
    expect(() => assertDocument(doc)).toThrow('INVALID_PIXELS');
    expect(() => createDocument({ width: 4, height: 4, palette: ['#00000000', '#FFFFFF', '#ffffff'] })).toThrow(
      'INVALID_PALETTE',
    );
    expect(() =>
      createDocument({
        width: 4,
        height: 4,
        palette,
        layers: [
          { id: 'base', name: 'A' },
          { id: 'base', name: 'B' },
        ],
      }),
    ).toThrow('INVALID_LAYER_ID');
  });

  it('checks a raster again when the palette it was checked with gets shorter', () => {
    const doc = make();
    setCel(doc, 0, new Array(16).fill(3));
    assertDocument(doc);
    expect(() => assertDocument({ ...doc, palette: palette.slice(0, 3) })).toThrow('INVALID_PIXELS');
    assertDocument({ ...doc, palette: [...palette, '#00FF00'], maxColors: 4 });
  });

  it('composites topmost visible opaque pixels', () => {
    let doc = createDocument({
      width: 4,
      height: 4,
      palette,
      layers: [
        { id: 'body', name: 'Body' },
        { id: 'sword', name: 'Sword' },
      ],
    });
    doc = run(doc, [points([[1, 1, 1]], 'body'), points([[1, 1, 2]], 'sword')]);
    expect([...composite(doc).slice(20, 24)]).toEqual([0, 0, 255, 255]);
    const hidden = { ...doc, layers: [doc.layers[0], { ...doc.layers[1], visible: false }] };
    expect([...composite(hidden).slice(20, 24)]).toEqual([255, 0, 0, 255]);
  });

  it('finds the perceptually nearest opaque palette color', () => {
    expect(nearestColor('#FE0101', palette)).toBe(1);
    expect(nearestColor('#000000', ['#00000000', '#101010', '#FFFFFF'])).toBe(1);
  });

  it('pads short name lists and rejects names or ramps that do not fit the palette', () => {
    const one = { width: 1, height: 1, palette };
    expect(createDocument({ ...one, paletteNames: ['', 'blood', 'water'] }).paletteNames).toEqual([
      '',
      'blood',
      'water',
      '',
    ]);
    expect(createDocument(one).paletteNames).toBeUndefined();
    expect(() => createDocument({ ...one, paletteNames: ['', 'a', 'b', 'c', 'd'] })).toThrow('INVALID_PALETTE_NAMES');
    expect(() => createDocument({ ...one, ramps: [{ name: 'bad', indices: [1, 9] }] })).toThrow(
      'INVALID_PALETTE_NAMES',
    );
    expect(() =>
      createDocument({
        ...one,
        ramps: [
          { name: 'x', indices: [1, 2] },
          { name: 'x', indices: [2, 3] },
        ],
      }),
    ).toThrow('unique name');
  });
});

describe('animated documents', () => {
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

  it('creates named frames with durations and normalized tags and validates every frame', () => {
    const doc = animated();
    expect(doc.frames.map(frame => [frame.id, frame.durationMs])).toEqual([
      ['idle_1', 100],
      ['idle_2', 200],
      ['idle_3', 100],
    ]);
    expect(doc.tags).toEqual([{ name: 'idle', from: 0, to: 2, direction: 'forward', loop: true }]);
    expect(doc.frames[0].cels.body).not.toBe(doc.frames[1].cels.body);
    const one = { width: 1, height: 1, palette };
    expect(() => createDocument({ ...one, frames: [{ id: 'a' }, { id: 'a' }] })).toThrow('INVALID_FRAME_ID');
    expect(() => createDocument({ ...one, frames: [{ id: 'a', durationMs: 5 }] })).toThrow('INVALID_DURATION');
    expect(() => createDocument({ ...one, frames: [{ id: 'a' }], tags: [{ name: 'run', from: 0, to: 1 }] })).toThrow(
      'INVALID_TAGS',
    );
    expect(() => createDocument({ ...one, frames: Array.from({ length: 65 }, (_, i) => ({ id: `f${i}` })) })).toThrow(
      'INVALID_FRAMES',
    );
    const broken = animated();
    delete (broken.frames[1].cels as Record<string, number[]>).sword;
    expect(() => assertDocument(broken)).toThrow('INVALID_CELS');
    const extra = animated();
    extra.frames[0].cels.cape = [0, 0, 0, 0, 0, 0, 0, 0];
    expect(() => assertDocument(extra)).toThrow('INVALID_CELS');
    const reversed = animated();
    reversed.tags[0] = { ...reversed.tags[0], from: 2, to: 1 };
    expect(() => assertDocument(reversed)).toThrow('INVALID_TAGS');
  });

  it('reads and composites one frame', () => {
    const doc = run(animated(), [points([[0, 0, 1]], 'body', 'idle_1'), points([[3, 1, 2]], 'body', 'idle_3')]);
    expect(Array.from(readIndices(doc, undefined, 'idle_3'))).toEqual([0, 0, 0, 0, 0, 0, 0, 2]);
    expect(readIndices(doc, 'body', 'idle_1')).toEqual([1, 0, 0, 0, 0, 0, 0, 0]);
    expect([...composite(doc, 'idle_3').slice(28)]).toEqual([0, 0, 255, 255]);
    expect(() => composite(doc, 'missing')).toThrow('UNKNOWN_FRAME');
    expect(() => readIndices(doc, 'cape')).toThrow('UNKNOWN_LAYER');
  });
});

describe('tile grids', () => {
  const grid = (tileset: Partial<Tileset>): PixelDocument => ({
    ...make(8, 4),
    tileset: {
      tileWidth: 4,
      tileHeight: 4,
      terrainMode: 'edge',
      terrains: [{ name: 'Weg', color: '#AA5500' }],
      tiles: [],
      ...tileset,
    },
  });

  it('checks the grid, its terrains and the metadata of its tiles', () => {
    const tile = {
      id: 1,
      name: 'Weg',
      type: 'ground',
      probability: 0.5,
      collision: [{ x: 0, y: 2, width: 4, height: 2 }],
      terrain: [1, 0, 1, 0, 0, 0, 0, 0, 1],
    };
    assertDocument(grid({ tiles: [tile] }));
    for (const broken of [
      { tileWidth: 3 },
      { terrains: [{ name: 'Weg', color: 'red' }] },
      { tiles: [tile, tile] },
      { tiles: [{ id: 2, name: 'x' }] },
      { tiles: [{ id: 0, name: 'x'.repeat(81) }] },
      { tiles: [{ id: 0, probability: 1001 }] },
      { tiles: [{ id: 0, terrain: [0, 1, 0, 0, 0, 0, 0, 0, 0] }] },
      { tiles: [{ id: 0, collision: [{ x: 2, y: 0, width: 3, height: 1 }] }] },
    ])
      expect(() => assertDocument(grid(broken)), JSON.stringify(broken)).toThrow('INVALID_TILESET');
  });
});
