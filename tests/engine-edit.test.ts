import { describe, expect, it } from 'vitest';
import { composite, createDocument, previewOperations } from '../web/core/engine.js';
import { insertFrameIntoTags } from '../web/core/engine/structure.js';
import type { AnimationTag, EditScope, Operation, PixelDocument } from '../web/core/types.js';
import { cel, changes, get, make, palette, points, run, setCel } from './helpers.js';

describe('copy on write', () => {
  const deepFreeze = <T>(value: T): T => {
    if (value && typeof value === 'object') Object.values(Object.freeze(value)).forEach(deepFreeze);
    return value;
  };
  const animation = () =>
    createDocument({
      width: 4,
      height: 4,
      palette,
      layers: [
        { id: 'base', name: 'Base' },
        { id: 'top', name: 'Top' },
      ],
      frames: [{ id: 'a' }, { id: 'b' }],
      tags: [{ name: 't', from: 0, to: 1 }],
    });

  it('copies only the rasters a batch writes and shares the others', () => {
    const doc = deepFreeze(animation());
    const edited = run(doc, [points([[0, 0, 1]], 'top', 'b'), points([[1, 0, 2]], 'top', 'b')]);
    expect(edited.frames[1].cels.top.slice(0, 3)).toEqual([1, 2, 0]);
    expect(doc.frames[1].cels.top.every(value => value === 0)).toBe(true);
    expect(edited.frames[0].cels.base).toBe(doc.frames[0].cels.base);
    expect(edited.frames[0].cels.top).toBe(doc.frames[0].cels.top);
    expect(edited.frames[1].cels.base).toBe(doc.frames[1].cels.base);
    // Painting what is already there writes nothing.
    expect(run(edited, [points([[0, 0, 1]], 'top', 'b')]).frames[1].cels.top).toBe(edited.frames[1].cels.top);
  });

  it('never changes the input, whatever the batch does', () => {
    const doc = createDocument({
      width: 16,
      height: 4,
      palette,
      layers: [
        { id: 'base', name: 'Base' },
        { id: 'top', name: 'Top' },
      ],
      frames: [{ id: 'a' }, { id: 'b' }],
      tags: [{ name: 't', from: 0, to: 1 }],
      tileSize: { width: 2, height: 2 },
    });
    doc.tileset!.terrains = [];
    doc.tileset!.tiles = [{ id: 0, name: 'Tor' }];
    deepFreeze(doc);
    const at = { layerId: 'base', frameId: 'a' };
    const edited = run(
      doc,
      [
        { op: 'fill', ...at, x: 0, y: 0, color: 1, pattern: 'checker' },
        { op: 'autotile', ...at, template: 'edge' },
        { op: 'move', ...at, dx: 0, dy: 1, clip: true },
        { op: 'outline', layerId: 'base', frameIds: 'all', color: 2 },
        { op: 'duplicate_frame', frameId: 'a', id: 'c' },
        { op: 'add_frame', id: 'd' },
        { op: 'add_layer', id: 'fx', name: 'FX' },
        { op: 'reorder_layers', layerIds: ['fx', 'top', 'base'] },
        { op: 'set_tags', tags: [{ name: 'u', from: 1, to: 2 }] },
      ],
      { layerIds: ['base', 'top'], allowLayerChanges: true, allowFrameChanges: true },
    );
    expect(edited.frames.map(frame => frame.id)).toEqual(['a', 'c', 'b', 'd']);
    expect(edited.tileset!.tiles).toHaveLength(16);
    expect(doc.tileset!.tiles).toEqual([{ id: 0, name: 'Tor' }]);
  });

  it('keeps a duplicated frame independent of its source in the same batch', () => {
    const doc = animation();
    const scope = { layerIds: ['base', 'top'], allowFrameChanges: true };
    const edited = run(
      doc,
      [
        points([[0, 0, 1]], 'base', 'a'),
        { op: 'duplicate_frame', frameId: 'a', id: 'copy' },
        points([[1, 0, 2]], 'base', 'a'),
        points([[2, 0, 3]], 'base', 'copy'),
        points([[3, 0, 3]], 'top', 'copy'),
      ],
      scope,
    );
    expect(edited.frames[0].cels.base.slice(0, 4)).toEqual([1, 2, 0, 0]);
    expect(edited.frames[1].cels.base.slice(0, 4)).toEqual([1, 0, 3, 0]);
    expect(edited.frames[0].cels.top[3]).toBe(0);
    expect(doc).toEqual(animation());
  });
});

describe('local edit guarantees and atomicity', () => {
  it('previews a raster while retaining validation, scope and atomicity', () => {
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
    expect(changes(doc, run(doc, operations, scope))).toHaveLength(4);
    expect(() => previewOperations(doc, [points([[0, 0, 1]])], scope)).toThrow('SCOPE_VIOLATION');
    expect(() => previewOperations(doc, [points([[1, 1, 1]]), points([[9, 9, 1]])], scope)).toThrow('OUT_OF_BOUNDS');
    expect(cel(doc, 0).every(value => value === 0)).toBe(true);
    const sparse = [...cel(doc)];
    delete sparse[0];
    setCel(doc, 0, sparse);
    expect(() => previewOperations(doc, operations, scope)).toThrow('INVALID_PIXELS');
  });

  it('recolors only the selected red armor, leaving equal red eye pixels unchanged', () => {
    const initial = run(make(), [
      points([
        [0, 0, 1],
        [1, 2, 1],
        [2, 2, 1],
      ]),
    ]);
    const edited = run(initial, [{ op: 'replace', layerId: 'base', from: 1, to: 2 }], {
      layerIds: ['base'],
      rect: { x: 1, y: 2, width: 2, height: 1 },
    });
    expect(get(edited, 0, 0)).toBe(1);
    expect(get(edited, 1, 2)).toBe(2);
    expect(changes(initial, edited)).toHaveLength(2);
    expect(edited.palette).toEqual(initial.palette);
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
    const covered = run(doc, [points([[2, 2, 2]], 'cover')]);
    expect(() =>
      run(covered, [points([[2, 2, 1]], 'body')], { layerIds: ['body'], rect: { x: 0, y: 0, width: 1, height: 1 } }),
    ).toThrow('SCOPE_VIOLATION');
    expect(() => run(covered, [points([[0, 0, 1]], 'cover')], { layerIds: ['body'] })).toThrow('SCOPE_VIOLATION');
    const hidden = run(covered, [points([[2, 2, 1]], 'body')], { layerIds: ['body'] });
    expect(composite(hidden)).toEqual(composite(covered));
    expect(changes(covered, hidden)).toEqual(['frame-1 body 2,2']);
  });

  it('does not mutate the input when a later operation fails', () => {
    const doc = make();
    const before = structuredClone(doc);
    expect(() => run(doc, [points([[0, 0, 1]]), points([[9, 9, 1]])])).toThrow('OUT_OF_BOUNDS');
    expect(doc).toEqual(before);
    expect(() => run(doc, new Array(513).fill(points([])))).toThrow('INVALID_BATCH');
  });

  it('enforces locks', () => {
    const doc = make();
    doc.layers[0].locked = true;
    expect(() => run(doc, [points([[0, 0, 1]])])).toThrow('LAYER_LOCKED');
  });

  it('writes only masked pixels and keeps fill, replace and outline inside the mask', () => {
    const doc = make();
    const scope: EditScope = { layerIds: ['base'], rect: { x: 0, y: 0, width: 2, height: 2 }, mask: ['#.', '##'] };
    expect(() => run(doc, [points([[1, 0, 1]])], scope)).toThrow('SCOPE_VIOLATION');
    const filled = run(doc, [{ op: 'fill', layerId: 'base', x: 0, y: 0, color: 1 }], scope);
    expect(changes(doc, filled)).toHaveLength(3);
    expect([get(filled, 0, 0), get(filled, 1, 0), get(filled, 0, 1), get(filled, 1, 1)]).toEqual([1, 0, 1, 1]);
    const global = run(doc, [{ op: 'fill', layerId: 'base', x: 0, y: 1, color: 2, contiguous: false }], scope);
    expect(changes(doc, global)).toHaveLength(3);
    const replaced = run(filled, [{ op: 'replace', layerId: 'base', from: 1, to: 2 }], {
      layerIds: ['base'],
      rect: { x: 0, y: 0, width: 2, height: 2 },
      mask: ['##', '.#'],
    });
    expect([get(replaced, 0, 0), get(replaced, 0, 1), get(replaced, 1, 1)]).toEqual([2, 1, 2]);
    const dot = run(make(5, 5), [points([[2, 2, 1]])]);
    const outlined = run(dot, [{ op: 'outline', layerId: 'base', color: 2 }], {
      layerIds: ['base'],
      rect: { x: 1, y: 1, width: 3, height: 1 },
      mask: ['#.#'],
    });
    expect(changes(dot, outlined)).toHaveLength(2);
    expect(() => run(doc, [points([[0, 0, 1]])], { layerIds: ['base'], mask: ['#'] })).toThrow('INVALID_SCOPE');
    expect(() =>
      run(doc, [points([[0, 0, 1]])], { layerIds: ['base'], rect: { x: 0, y: 0, width: 2, height: 1 }, mask: ['#'] }),
    ).toThrow('INVALID_SCOPE');
  });
});

describe('layers', () => {
  it('adds and reorders layers in every frame using one full-scope batch', () => {
    const doc = createDocument({ width: 4, height: 4, palette, frames: [{ id: 'a' }, { id: 'b' }] });
    const scope = { layerIds: ['base'], allowLayerChanges: true };
    const add: Operation = { op: 'add_layer', id: 'sword', name: 'Sword' };
    const result = run(
      doc,
      [add, points([[2, 2, 1]], 'sword', 'b'), { op: 'reorder_layers', layerIds: ['sword', 'base'] }],
      scope,
    );
    expect(result.layers).toEqual([{ id: 'sword', name: 'Sword', visible: true, locked: false }, doc.layers[0]]);
    expect(result.frames.map(frame => Object.keys(frame.cels).sort())).toEqual(Array(2).fill(['base', 'sword']));
    expect(
      changes(
        {
          ...result,
          frames: result.frames.map(frame => ({ ...frame, cels: { ...frame.cels, sword: doc.frames[0].cels.base } })),
        },
        result,
      ),
    ).toEqual(['b sword 2,2']);
    expect(() => run(doc, [{ ...add, id: 'base' }], scope)).toThrow('INVALID_LAYERS');
    expect(() => run(doc, [{ ...add, id: 'bad id' }], scope)).toThrow('INVALID_LAYER');
    expect(() => run(doc, [{ op: 'reorder_layers', layerIds: ['base', 'base'] }], scope)).toThrow('INVALID_LAYERS');
    const full = createDocument({
      width: 1,
      height: 1,
      palette,
      layers: Array.from({ length: 32 }, (_, i) => ({ id: `layer_${i}`, name: `Layer ${i}` })),
    });
    expect(() => run(full, [add], { layerIds: full.layers.map(layer => layer.id), allowLayerChanges: true })).toThrow(
      'INVALID_LAYERS',
    );
  });

  it('requires the full scope and permission to change layers', () => {
    const doc = createDocument({
      width: 1,
      height: 1,
      palette,
      layers: [
        { id: 'base', name: 'Base' },
        { id: 'top', name: 'Top' },
      ],
      frames: [{ id: 'a' }, { id: 'b' }],
    });
    const scope = { layerIds: ['base', 'top'], allowLayerChanges: true };
    for (const narrow of [
      { layerIds: ['base', 'top'] },
      { ...scope, layerIds: ['base'] },
      { ...scope, frameIds: ['a'] },
      { ...scope, rect: { x: 0, y: 0, width: 1, height: 1 } },
    ])
      expect(() => run(doc, [{ op: 'add_layer', id: 'fx', name: 'FX' }], narrow)).toThrow('LAYER_CHANGE_FORBIDDEN');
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

  it('draws only into the resolved frame and proves every other frame unchanged', () => {
    const doc = animated();
    expect(() => run(doc, [points([[0, 0, 1]], 'body')], { layerIds: ['body'] })).toThrow('FRAME_REQUIRED');
    const scoped = run(doc, [points([[0, 0, 1]], 'body')], { layerIds: ['body'], frameIds: ['idle_2'] });
    expect(scoped.frames.map(frame => frame.cels.body[0])).toEqual([0, 1, 0]);
    expect(changes(doc, scoped)).toEqual(['idle_2 body 0,0']);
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
    expect(changes(doc, explicit)).toEqual(['idle_1 body 1,0', 'idle_1 body 2,0', 'idle_3 sword 1,1']);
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
    });
    expect(filled.frames.map(frame => frame.cels.body.filter(Boolean).length)).toEqual([0, 8, 0]);
  });

  it('adds and duplicates frames atomically with explicit permission', () => {
    const painted = run(animated(), [points([[0, 0, 1]], 'body', 'idle_2')]);
    const added = run(
      painted,
      [{ op: 'add_frame', id: 'attack_1', durationMs: 80 }, points([[3, 0, 2]], 'sword', 'attack_1')],
      all(painted),
    );
    expect(added.frames.map(frame => frame.id)).toEqual(['idle_1', 'idle_2', 'idle_3', 'attack_1']);
    expect(added.frames[3]).toEqual({
      id: 'attack_1',
      durationMs: 80,
      cels: { body: [0, 0, 0, 0, 0, 0, 0, 0], sword: [0, 0, 0, 2, 0, 0, 0, 0] },
    });
    expect(added.tags[0]).toMatchObject({ from: 0, to: 3 });
    const copied = run(painted, [{ op: 'duplicate_frame', frameId: 'idle_2', id: 'idle_2b' }], all(painted));
    expect(copied.frames.map(frame => [frame.id, frame.durationMs])).toEqual([
      ['idle_1', 100],
      ['idle_2', 200],
      ['idle_2b', 200],
      ['idle_3', 100],
    ]);
    expect(copied.frames[2].cels).toEqual(painted.frames[1].cels);
    const add: Operation = { op: 'add_frame', id: 'x' };
    for (const narrow of [
      { layerIds: ['body', 'sword'] },
      { layerIds: ['body'], allowFrameChanges: true },
      all(painted, { rect: { x: 0, y: 0, width: 1, height: 1 } }),
    ])
      expect(() => run(painted, [add], narrow)).toThrow('FRAME_CHANGE_FORBIDDEN');
    expect(() => run(painted, [{ ...add, id: 'idle_1' }], all(painted))).toThrow('INVALID_FRAMES');
    expect(() => run(painted, [{ ...add, index: 9 }], all(painted))).toThrow('INVALID_FRAMES');
    expect(() => run(painted, [{ ...add, durationMs: 70000 }], all(painted))).toThrow('INVALID_DURATION');
    const full = createDocument({
      width: 1,
      height: 1,
      palette,
      frames: Array.from({ length: 64 }, (_, i) => ({ id: `f${i}` })),
    });
    expect(() => run(full, [{ op: 'duplicate_frame', frameId: 'f0', id: 'f64' }], all(full))).toThrow('INVALID_FRAMES');
    const before = structuredClone(painted);
    expect(() => run(painted, [add, points([[9, 9, 1]], 'body', 'x')], all(painted))).toThrow('OUT_OF_BOUNDS');
    expect(painted).toEqual(before);
  });

  it('adjusts tags like Pixelorama when frames are inserted', () => {
    const tag = (from: number, to: number): AnimationTag => ({ name: 't', from, to, direction: 'forward', loop: true });
    const inserted = (index: number) =>
      insertFrameIntoTags([tag(1, 2), tag(4, 4)], index).map(item => [item.from, item.to]);
    expect(insertFrameIntoTags([tag(1, 2)], 0)).toEqual([tag(2, 3)]);
    expect([0, 1, 2, 3, 5].map(inserted)).toEqual([
      [
        [2, 3],
        [5, 5],
      ],
      [
        [2, 3],
        [5, 5],
      ],
      [
        [1, 3],
        [5, 5],
      ],
      [
        [1, 3],
        [5, 5],
      ],
      [
        [1, 2],
        [4, 5],
      ],
    ]);
  });

  it('sets tags and keeps them on their frames', () => {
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
    );
    expect(tagged.tags).toEqual([
      { name: 'start', from: 0, to: 0, direction: 'pingpong', loop: false },
      { name: 'end', from: 1, to: 2, direction: 'forward', loop: true },
    ]);
    const shifted = run(tagged, [{ op: 'duplicate_frame', frameId: 'idle_1', id: 'idle_1b' }], all(tagged));
    expect(shifted.tags.map(tag => [tag.name, tag.from, tag.to])).toEqual([
      ['start', 0, 1],
      ['end', 2, 3],
    ]);
    const twice = [
      { name: 'a', from: 0, to: 0 },
      { name: 'a', from: 1, to: 1 },
    ];
    expect(() => run(doc, [{ op: 'set_tags', tags: twice }], all(doc))).toThrow('INVALID_TAGS');
    expect(() => run(doc, [{ op: 'set_tags', tags: [{ name: 'a', from: 0, to: 3 }] }], all(doc))).toThrow(
      'INVALID_TAGS',
    );
    expect(() => run(doc, [{ op: 'set_tags', tags: [] }], { layerIds: ['body', 'sword'] })).toThrow(
      'FRAME_CHANGE_FORBIDDEN',
    );
  });
});

describe('drawing on several frames at once', () => {
  const animation = () =>
    createDocument({ width: 4, height: 2, palette, frames: [{ id: 'a' }, { id: 'b' }, { id: 'c' }] });
  const full: EditScope = { layerIds: ['base'] };
  const changedFrames = (after: PixelDocument) => [
    ...new Set(changes(animation(), after).map(change => change.split(' ')[0])),
  ];

  it('repeats a drawing operation on listed frames and on all frames in scope', () => {
    const listed = run(
      animation(),
      [{ op: 'rows', layerId: 'base', frameIds: ['a', 'c'], x: 0, y: 0, rows: ['12'] }],
      full,
    );
    expect(changedFrames(listed)).toEqual(['a', 'c']);
    expect([cel(listed, 0, 0).slice(0, 2), cel(listed, 0, 1).slice(0, 2), cel(listed, 0, 2).slice(0, 2)]).toEqual([
      [1, 2],
      [0, 0],
      [1, 2],
    ]);
    const all = run(
      animation(),
      [{ op: 'rect', layerId: 'base', frameIds: 'all', x: 0, y: 0, width: 4, height: 1, color: 3 }],
      full,
    );
    expect(changedFrames(all)).toEqual(['a', 'b', 'c']);
    expect(changes(animation(), all)).toHaveLength(12);
    const scoped = run(
      animation(),
      [{ op: 'rect', layerId: 'base', frameIds: 'all', x: 0, y: 0, width: 1, height: 1, color: 2 }],
      { layerIds: ['base'], frameIds: ['b', 'c'] },
    );
    expect(changedFrames(scoped)).toEqual(['b', 'c']);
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
    );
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
  });
});

describe('batch errors', () => {
  const failure = (action: () => unknown) => {
    try {
      action();
    } catch (error) {
      return error as Error;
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
    const invalidClip = failure(() => run(doc, [ok, { ...ok, clip: 'yes' } as unknown as Operation]));
    expect(invalidClip.message).toBe('INVALID_OPERATION: operations[1] (rect): clip must be boolean.');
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

  it('leaves operations the editor never previews to the service', () => {
    const doc = make();
    const scope = { layerIds: ['base'], allowLayerChanges: true, allowPaletteChanges: true, allowFrameChanges: true };
    const names = [
      'palette',
      'palette_names',
      'pivot',
      'resize_canvas',
      'update_layer',
      'duplicate_layer',
      'remove_layer',
      'merge_layers',
      'remove_frame',
      'reorder_frames',
      'frame_duration',
      'tileset',
      'remove_tileset',
      'tile_properties',
      'explode',
    ];
    for (const op of names)
      expect(() => run(doc, [{ op } as unknown as Operation], scope)).toThrow(
        `UNKNOWN_OPERATION: operations[0] (${op}): Unknown operation: ${op}.`,
      );
  });
});
