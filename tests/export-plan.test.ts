import { describe, expect, it } from 'vitest';
import { composite, createDocument } from '../web/core/engine.js';
import { exportUrl, gifDelayMs, planExport } from '../web/core/export-plan.js';
import type { ExportFile, ExportRequest, ExportSubject, ImageContent } from '../web/core/export-plan.js';
import type { PixelDocument } from '../web/core/types.js';
import { make, palette, run } from './helpers.js';

/** One 2×2 frame. */
const still = () => run(make(2, 2), [{ op: 'rows', layerId: 'base', x: 0, y: 0, rows: ['1.', '23'] }]);
/** Three 2×1 frames with an idle tag and a ping-pong walk tag. */
const walk = () =>
  run(
    createDocument({
      width: 2,
      height: 1,
      palette,
      layers: [{ id: 'body', name: 'Body' }],
      frames: [{ id: 'idle', durationMs: 300 }, { id: 'walk_1' }, { id: 'walk_2', durationMs: 120 }],
      tags: [
        { name: 'idle', from: 0, to: 0 },
        { name: 'walk', from: 1, to: 2, direction: 'pingpong' },
      ],
    }),
    [
      { op: 'rows', layerId: 'body', frameId: 'idle', x: 0, y: 0, rows: ['1.'] },
      { op: 'rows', layerId: 'body', frameId: 'walk_1', x: 0, y: 0, rows: ['.2'] },
      { op: 'rows', layerId: 'body', frameId: 'walk_2', x: 0, y: 0, rows: ['33'] },
    ],
  );
/** Two 2×2 tiles; tile 1 changes in the second frame. */
const tiles = () => {
  const doc = run(
    createDocument({
      width: 4,
      height: 2,
      palette,
      tileSize: { width: 2, height: 2 },
      frames: [
        { id: 'a', durationMs: 120 },
        { id: 'b', durationMs: 80 },
      ],
    }),
    [
      { op: 'rows', layerId: 'base', frameId: 'a', x: 0, y: 0, rows: ['1122', '1122'] },
      { op: 'rows', layerId: 'base', frameId: 'b', x: 0, y: 0, rows: ['1111', '1111'] },
    ],
  );
  return { ...doc, tileset: { ...doc.tileset!, tiles: [{ id: 0, name: 'Wall' }] } };
};
const subject = (document: PixelDocument, name = 'Hero Knight #1'): ExportSubject => ({
  asset: { id: 'asset_0123456789abcdef', name },
  revision: { id: 'rev_fedcba9876543210', document },
});
const plan = (document: PixelDocument, request: ExportRequest) => planExport(subject(document), request);
const keys = (files: ExportFile[]) => files.map(file => file.key);
const names = (files: ExportFile[]) => files.map(file => file.name);
function image(file: ExportFile): ImageContent {
  const content = file.content();
  if (content.kind !== 'image') throw new Error(`${file.name} is no image`);
  return content;
}
function text(file: ExportFile): string {
  const content = file.content();
  if (content.kind !== 'text') throw new Error(`${file.name} is no text`);
  return content.text;
}
/** The image as the service writes it: the preview enlarged by its scale. */
const decode = (file: ExportFile) => {
  const content = image(file);
  return { width: content.width * content.scale, height: content.height * content.scale, data: enlarged(content) };
};
const pixel = (png: { width: number; data: Uint8Array }, x: number, y: number) => [
  ...png.data.subarray((y * png.width + x) * 4, (y * png.width + x) * 4 + 4),
];
/** The preview enlarged by nearest neighbor, as the downloaded file shows it. */
function enlarged({ rgba, width, height, scale }: ImageContent): Buffer {
  const out = Buffer.alloc(width * scale * height * scale * 4);
  for (let y = 0; y < height * scale; y++)
    for (let x = 0; x < width * scale; x++)
      out.set(
        rgba.subarray(
          (Math.floor(y / scale) * width + Math.floor(x / scale)) * 4,
          (Math.floor(y / scale) * width + Math.floor(x / scale)) * 4 + 4,
        ),
        (y * width * scale + x) * 4,
      );
  return out;
}

describe('export plan', () => {
  it('lists the files each format writes for the asset at hand', () => {
    const listed = (files: ExportFile[]) => files.map(file => [file.key, file.name]);
    expect(listed(plan(still(), { format: 'png' }))).toEqual([['png', 'Hero_Knight_1.png']]);
    expect(listed(plan(walk(), { format: 'sheet' }))).toEqual([
      ['sheet', 'Hero_Knight_1.sheet.png'],
      ['sheet-json', 'Hero_Knight_1.sheet.json'],
    ]);
    expect(keys(plan(walk(), { format: 'sheet', sheetJson: false }))).toEqual(['sheet']);
    expect(listed(plan(walk(), { format: 'gif' }))).toEqual([['gif', 'Hero_Knight_1.gif']]);
    expect(listed(plan(still(), { format: 'unity' }))).toEqual([
      ['png', 'Hero_Knight_1.png'],
      ['unity', 'Hero_Knight_1.unity.json'],
    ]);
    expect(keys(plan(walk(), { format: 'unity' }))).toEqual(['sheet', 'unity']);
    expect(keys(plan(tiles(), { format: 'unity' }))).toEqual(['tileset', 'unity']);
    expect(listed(plan(walk(), { format: 'godot' }))).toEqual([
      ['sheet', 'Hero_Knight_1.sheet.png'],
      ['tres', 'Hero_Knight_1.tres'],
    ]);
    expect(keys(plan(still(), { format: 'godot' }))).toEqual(['sheet', 'tres']);
    expect(keys(plan(tiles(), { format: 'godot' }))).toEqual(['tileset', 'tres']);
    expect(listed(plan(tiles(), { format: 'tileset', targets: ['tsj', 'tsx', 'tres', 'unity'] }))).toEqual([
      ['tileset', 'Hero_Knight_1.tileset.png'],
      ['tsj', 'Hero_Knight_1.tsj'],
      ['tsx', 'Hero_Knight_1.tsx'],
      ['tres', 'Hero_Knight_1.tres'],
      ['unity', 'Hero_Knight_1.unity.json'],
    ]);
    expect(listed(plan(still(), { format: 'palette' }))).toEqual([['gpl', 'Hero_Knight_1.gpl']]);
    expect(listed(plan(still(), { format: 'palette', palette: 'pal' }))).toEqual([['pal', 'Hero_Knight_1.pal']]);
    expect(listed(plan(walk(), { format: 'aseprite' }))).toEqual([['aseprite', 'Hero_Knight_1.aseprite']]);
    const [project] = plan(still(), { format: 'project' });
    expect([project.key, project.name, project.content()]).toEqual([
      'json',
      'Hero_Knight_1.pixelator.json',
      { kind: 'listed' },
    ]);
  });

  it('names files like the download route', () => {
    const doc = walk();
    expect(names(plan(doc, { format: 'sheet', tag: 'walk' }))).toEqual([
      'Hero_Knight_1.sheet.png',
      'Hero_Knight_1.sheet.json',
    ]);
    expect(names(planExport(subject(doc, `${'Long name '.repeat(9)}end`), { format: 'png' }))).toEqual([
      `${'Long_name_'.repeat(8)}.png`,
    ]);
    expect(names(planExport(subject(doc, ''), { format: 'png' }))).toEqual(['asset.png']);
  });

  it('writes Unity textures at 1× and leaves scale out of their links only', () => {
    const [texture, manifest] = plan(walk(), { format: 'unity', tag: 'walk', scale: 4 });
    expect([texture.key, texture.unscaled, image(texture).scale, manifest.unscaled]).toEqual([
      'sheet',
      true,
      1,
      undefined,
    ]);
    expect(exportUrl(subject(walk()), texture, { tag: 'walk', scale: 4 })).toBe(
      '/api/assets/asset_0123456789abcdef/export?format=sheet&revisionId=rev_fedcba9876543210&assetName=Hero+Knight+%231&tag=walk',
    );
    expect(exportUrl(subject(walk()), manifest, { tag: 'walk', scale: 4 })).toBe(
      '/api/assets/asset_0123456789abcdef/export?format=unity&revisionId=rev_fedcba9876543210&assetName=Hero+Knight+%231&tag=walk&scale=4',
    );
    const [single] = plan(still(), { format: 'unity', scale: 4 });
    expect([single.key, single.unscaled, image(single).scale, decode(single).width]).toEqual(['png', true, 1, 2]);
    expect(image(plan(still(), { format: 'png', scale: 4 })[0]).scale).toBe(4);
    // Links list the route's options in its order and leave out empty ones; 0 is a value.
    expect(
      exportUrl(
        subject(walk()),
        { key: 'tileset' },
        { spacing: 0, extrude: 1, scale: 3, columns: 2, tag: undefined, frameId: '' },
      ),
    ).toBe(
      '/api/assets/asset_0123456789abcdef/export?format=tileset&revisionId=rev_fedcba9876543210&assetName=Hero+Knight+%231&columns=2&scale=3&extrude=1&spacing=0',
    );
  });

  it('points tileset descriptions at the tileset image of the same plan', () => {
    const [tileset, tsj, tsx, tres] = plan(tiles(), {
      format: 'tileset',
      targets: ['tsj', 'tsx', 'tres'],
      extrude: 1,
      spacing: 1,
    });
    expect(tsj.content()).toMatchObject({ kind: 'data', value: { image: tileset.name, margin: 1, spacing: 3 } });
    expect(text(tsx)).toContain(`<image source="${tileset.name}"`);
    expect(text(tres)).toContain(`[ext_resource type="Texture2D" path="${tileset.name}" id="1_texture"]`);
    expect(image(tileset)).toMatchObject({ width: 2 * 2 + 3 + 2, height: 2 * 2 + 3 + 2, scale: 1, tiles: 4 });
  });

  it('checks the tile grid while planning and frames or tags when rendering', () => {
    expect(() => plan(still(), { format: 'tileset' })).toThrow(expect.objectContaining({ code: 'NO_TILESET' }));
    const [png] = plan(still(), { format: 'png', frameId: 'missing' });
    expect(png.name).toBe('Hero_Knight_1.png');
    expect(() => png.content()).toThrow('Unknown frame: missing.');
    for (const format of ['sheet', 'gif', 'unity'] as const)
      expect(() => plan(walk(), { format, tag: 'run' })[0].content()).toThrow(
        expect.objectContaining({ code: 'UNKNOWN_TAG' }),
      );
    // A single frame needs no tag: its Unity export is the frame itself.
    expect(plan(still(), { format: 'unity', tag: 'run' }).map(file => file.content().kind)).toEqual([
      'image',
      'listed',
    ]);
  });

  it('enlarges PNG and sheet files', () => {
    const [frame] = plan(walk(), { format: 'png', frameId: 'walk_1', scale: 4 });
    expect(image(frame).rgba).toEqual(composite(walk(), 'walk_1'));
    const png = decode(frame);
    expect([png.width, png.height, pixel(png, 3, 3), pixel(png, 4, 3)]).toEqual([8, 4, [0, 0, 0, 0], [0, 0, 255, 255]]);
    const walking = decode(plan(walk(), { format: 'sheet', tag: 'walk', scale: 3 })[0]);
    expect([walking.width, walking.height, pixel(walking, 2, 2), pixel(walking, 3, 0), pixel(walking, 11, 2)]).toEqual([
      12,
      3,
      [0, 0, 0, 0],
      [0, 0, 255, 255],
      [255, 255, 255, 255],
    ]);
  });

  it('lays sheet frames out row by row and leaves the last cells empty', () => {
    const sheet = decode(plan(walk(), { format: 'sheet', columns: 2 })[0]);
    expect([sheet.width, sheet.height]).toEqual([4, 2]);
    expect([pixel(sheet, 0, 0), pixel(sheet, 3, 0), pixel(sheet, 0, 1), pixel(sheet, 2, 1)]).toEqual([
      [255, 0, 0, 255],
      [0, 0, 255, 255],
      [255, 255, 255, 255],
      [0, 0, 0, 0],
    ]);
  });

  it('plays a GIF in the direction and loop of its tag with the delays the encoder writes', () => {
    const doc = createDocument({
      width: 4096,
      height: 1,
      palette,
      frames: [
        { id: 'a', durationMs: 10 },
        { id: 'b', durationMs: 35 },
        { id: 'c', durationMs: 100 },
      ],
      tags: [
        { name: 'once', from: 0, to: 1, loop: false },
        { name: 'back', from: 0, to: 2, direction: 'pingpong' },
      ],
    });
    const oversized = plan(doc, { format: 'gif', scale: 16 });
    expect(() => oversized[0].content()).toThrow(
      expect.objectContaining({
        code: 'RENDER_SIZE',
        message: 'Scaled GIF dimensions must be between 1 and 65535 pixels.',
      }),
    );
    const gif = (tag: string) => {
      const content = plan(doc, { format: 'gif', scale: 8, tag })[0].content();
      if (content.kind !== 'gif') throw new Error('Expected GIF');
      return content;
    };
    expect(gif('once').loop).toBe(false);
    expect(gif('once').frames.map(frame => frame.durationMs)).toEqual([10, 35]);
    expect(gif('once').frames.map(frame => gifDelayMs(frame.durationMs))).toEqual([20, 40]);
    expect(gif('back').loop).toBe(true);
    expect(gif('back').frames.map(frame => frame.frameId)).toEqual(['a', 'b', 'c', 'b']);
  });

  it('writes palette files under the asset name', () => {
    const doc = createDocument({
      width: 1,
      height: 1,
      palette: ['#00000000', '#0F380F', '#306230', '#8BAC0F', '#9BBC0F'],
    });
    const file = (format: 'gpl' | 'hex' | 'pal') =>
      text(planExport(subject(doc, 'Coin'), { format: 'palette', palette: format })[0]);
    expect(file('gpl').split('\n').slice(0, 5)).toEqual([
      'GIMP Palette',
      'Name: Coin',
      'Columns: 8',
      '#',
      ' 15  56  15\t#0F380F',
    ]);
    expect(file('hex')).toBe('0F380F\n306230\n8BAC0F\n9BBC0F\n');
    expect(file('pal').split('\r\n').slice(0, 4)).toEqual(['JASC-PAL', '0100', '4', '15 56 15']);
  });
});
