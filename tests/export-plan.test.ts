import { describe, expect, it } from 'vitest';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { PNG } from 'pngjs';
import { applyOperations, composite, createDocument, STYLE_PRESETS } from '../src/engine.js';
import { encodeExport } from '../src/export-encode.js';
import { exportFile, exportUrl, planExport } from '../src/export-plan.js';
import type { ExportContent, ExportFile, ExportNaming, ExportRequest, ExportSubject, ImageContent } from '../src/export-plan.js';
import { createApp } from '../src/server.js';
import type { ApplyResult, AssetDetail, EditScope, Operation, PixelDocument, Project } from '../src/types.js';

const palette = ['#00000000', '#FF0000', '#0000FF', '#FFFFFF'];
const paint = (doc: PixelDocument, operations: Operation[]) => {
  const scope: EditScope = { layerIds: doc.layers.map(layer => layer.id), allowLayerChanges: true, allowFrameChanges: true };
  return applyOperations(doc, operations, scope).document;
};
/** One 2×2 frame. */
const still = () => paint(createDocument({ width: 2, height: 2, palette, pivot: { x: 1, y: 2 } }), [{ op: 'rows', layerId: 'base', x: 0, y: 0, rows: ['1.', '23'] }]);
/** Three 2×1 frames with an idle tag and a ping-pong walk tag. */
const walk = () => paint(createDocument({
  width: 2, height: 1, palette, layers: [{ id: 'body', name: 'Body' }], pivot: { x: 1, y: 1 },
  frames: [{ id: 'idle', durationMs: 300 }, { id: 'walk_1' }, { id: 'walk_2', durationMs: 120 }],
  tags: [{ name: 'idle', from: 0, to: 0 }, { name: 'walk', from: 1, to: 2, direction: 'pingpong' }],
}), [
  { op: 'rows', layerId: 'body', frameId: 'idle', x: 0, y: 0, rows: ['1.'] },
  { op: 'rows', layerId: 'body', frameId: 'walk_1', x: 0, y: 0, rows: ['.2'] },
  { op: 'rows', layerId: 'body', frameId: 'walk_2', x: 0, y: 0, rows: ['33'] },
]);
/** Two 2×2 tiles; tile 1 changes in the second frame. */
const tiles = () => paint(createDocument({ width: 4, height: 2, palette, tileSize: { width: 2, height: 2 }, frames: [{ id: 'a', durationMs: 120 }, { id: 'b', durationMs: 80 }] }), [
  { op: 'rows', layerId: 'base', frameId: 'a', x: 0, y: 0, rows: ['1122', '1122'] }, { op: 'rows', layerId: 'base', frameId: 'b', x: 0, y: 0, rows: ['1111', '1111'] },
  { op: 'tile_properties', tiles: [{ id: 0, name: 'Wall', collision: [{ x: 0, y: 1, width: 2, height: 1 }] }] },
]);
const subject = (document: PixelDocument, name = 'Hero Knight #1'): ExportSubject => ({ asset: { id: 'asset_0123456789abcdef', name }, revision: { id: 'rev_fedcba9876543210', document } });
const plan = (document: PixelDocument, request: ExportRequest, naming?: ExportNaming) => planExport(subject(document), request, naming);
const keys = (files: ExportFile[]) => files.map(file => file.key);
const names = (files: ExportFile[]) => files.map(file => file.name);
function image(file: ExportFile): ImageContent {
  const content = file.content();
  if (content.kind !== 'image') throw new Error(`${file.name} is no image`);
  return content;
}
function data(file: ExportFile): Record<string, any> {
  const content = file.content();
  if (content.kind !== 'data') throw new Error(`${file.name} holds no JSON data`);
  return content.value as Record<string, any>;
}
const text = (file: ExportFile) => (file.content() as Extract<ExportContent, { kind: 'text' }>).text;
const decode = (file: ExportFile) => PNG.sync.read(encodeExport(image(file)));
const pixel = (png: PNG, x: number, y: number) => [...png.data.subarray((y * png.width + x) * 4, (y * png.width + x) * 4 + 4)];
/** The preview enlarged by nearest neighbor, as the downloaded file shows it. */
function enlarged({ rgba, width, height, scale }: ImageContent): Buffer {
  const out = Buffer.alloc(width * scale * height * scale * 4);
  for (let y = 0; y < height * scale; y++) for (let x = 0; x < width * scale; x++) out.set(rgba.subarray((Math.floor(y / scale) * width + Math.floor(x / scale)) * 4, (Math.floor(y / scale) * width + Math.floor(x / scale)) * 4 + 4), (y * width * scale + x) * 4);
  return out;
}

describe('export plan', () => {
  it('lists the files each format writes for the asset at hand', () => {
    const listed = (files: ExportFile[]) => files.map(file => [file.key, file.name, file.mime]);
    expect(listed(plan(still(), { format: 'png' }))).toEqual([['png', 'Hero_Knight_1.png', 'image/png']]);
    expect(listed(plan(walk(), { format: 'sheet' }))).toEqual([['sheet', 'Hero_Knight_1.sheet.png', 'image/png'], ['sheet-json', 'Hero_Knight_1.sheet.json', 'application/json']]);
    expect(keys(plan(walk(), { format: 'sheet', sheetJson: false }))).toEqual(['sheet']);
    expect(listed(plan(walk(), { format: 'gif' }))).toEqual([['gif', 'Hero_Knight_1.gif', 'image/gif']]);
    expect(listed(plan(still(), { format: 'unity' }))).toEqual([['png', 'Hero_Knight_1.png', 'image/png'], ['unity', 'Hero_Knight_1.unity.json', 'application/json']]);
    expect(keys(plan(walk(), { format: 'unity' }))).toEqual(['sheet', 'unity']);
    expect(keys(plan(tiles(), { format: 'unity' }))).toEqual(['tileset', 'unity']);
    expect(listed(plan(tiles(), { format: 'tileset', targets: ['tsj', 'tsx', 'tres', 'unity'] }))).toEqual([
      ['tileset', 'Hero_Knight_1.tileset.png', 'image/png'], ['tsj', 'Hero_Knight_1.tsj', 'application/json'], ['tsx', 'Hero_Knight_1.tsx', 'application/xml; charset=utf-8'],
      ['tres', 'Hero_Knight_1.tres', 'text/plain; charset=utf-8'], ['unity', 'Hero_Knight_1.unity.json', 'application/json'],
    ]);
    expect(listed(plan(still(), { format: 'palette' }))).toEqual([['gpl', 'Hero_Knight_1.gpl', 'text/plain; charset=utf-8']]);
    expect(listed(plan(still(), { format: 'palette', palette: 'pal' }))).toEqual([['pal', 'Hero_Knight_1.pal', 'text/plain; charset=utf-8']]);
    const [project] = plan(still(), { format: 'project' });
    expect([project.key, project.name, project.content()]).toEqual(['json', 'Hero_Knight_1.pixelator.json', { kind: 'project' }]);
  });

  it('names files for a download, the exports folder or a game folder', () => {
    const doc = walk();
    expect(names(plan(doc, { format: 'sheet', tag: 'walk' }))).toEqual(['Hero_Knight_1.sheet.png', 'Hero_Knight_1.sheet.json']);
    expect(names(plan(doc, { format: 'png' }, { place: 'exports' }))).toEqual(['Hero_Knight_1-89abcdef-76543210.png']);
    expect(names(plan(doc, { format: 'sheet', tag: 'walk' }, { place: 'exports' }))).toEqual(['Hero_Knight_1-89abcdef-76543210-walk.sheet.png', 'Hero_Knight_1-89abcdef-76543210-walk.sheet.json']);
    expect(names(plan(doc, { format: 'png', tag: 'spin fast!' }, { place: 'folder' }))).toEqual(['Hero_Knight_1-spin_fast_.png']);
    expect(names(plan(doc, { format: 'unity', tag: 'walk' }, { place: 'folder', fileName: 'hero_v2' }))).toEqual(['hero_v2.sheet.png', 'hero_v2.unity.json']);
    expect(names(plan(doc, { format: 'png' }, { place: 'exports', fileName: 'hero_v2' }))).toEqual(['hero_v2.png']);
    expect(names(planExport(subject(doc, `${'Long name '.repeat(9)}end`), { format: 'png' }))).toEqual([`${'Long_name_'.repeat(8)}.png`]);
  });

  it('serves one file per route key, named and described as in its full export', () => {
    for (const [document, file] of [[still(), 'png'], [still(), 'json'], [walk(), 'sheet'], [walk(), 'sheet-json'], [walk(), 'gif'], [walk(), 'unity'], [still(), 'gpl'], [still(), 'hex'], [still(), 'pal'], [tiles(), 'tileset'], [tiles(), 'tsj'], [tiles(), 'tsx'], [tiles(), 'tres']] as const) {
      expect(exportFile(subject(document), file)).toMatchObject({ key: file, name: expect.stringMatching(/^Hero_Knight_1\./) });
    }
    expect(data(exportFile(subject(walk()), 'unity', { tag: 'walk' }))).toMatchObject({ texture: 'Hero_Knight_1.sheet.png', textureWidth: 4 });
    expect(data(exportFile(subject(walk()), 'sheet-json', { scale: 2 })).meta).toMatchObject({ image: 'Hero_Knight_1.sheet.png', scale: '2' });
    expect(image(exportFile(subject(walk()), 'png', { frameId: 'walk_1' })).rgba).toEqual(composite(walk(), 'walk_1'));
  });

  it('writes Unity textures at 1× and leaves scale out of their links only', () => {
    const [texture, manifest] = plan(walk(), { format: 'unity', tag: 'walk', scale: 4 });
    expect([texture.key, texture.unscaled, image(texture).scale, manifest.unscaled]).toEqual(['sheet', true, 1, undefined]);
    expect(exportUrl('asset_1', texture, { tag: 'walk', scale: 4 })).toBe('/api/assets/asset_1/export?format=sheet&tag=walk');
    expect(exportUrl('asset_1', manifest, { tag: 'walk', scale: 4 })).toBe('/api/assets/asset_1/export?format=unity&tag=walk&scale=4');
    const [single] = plan(still(), { format: 'unity', scale: 4 });
    expect([single.key, single.unscaled, image(single).scale, decode(single).width]).toEqual(['png', true, 1, 2]);
    expect(image(plan(still(), { format: 'png', scale: 4 })[0]).scale).toBe(4);
    // Links list the route's options in its order and leave out empty ones; 0 is a value.
    expect(exportUrl('a', { key: 'tileset' }, { pixelsPerUnit: 16, spacing: 0, extrude: 1, scale: 3, columns: 2, tag: undefined, frameId: '' })).toBe('/api/assets/a/export?format=tileset&columns=2&scale=3&extrude=1&spacing=0&pixelsPerUnit=16');
  });

  it('points tileset descriptions at the tileset image of the same plan', () => {
    for (const naming of [{}, { place: 'exports' }, { place: 'folder', fileName: 'meadow' }] as ExportNaming[]) {
      const [tileset, tsj, tsx, tres, unity] = plan(tiles(), { format: 'tileset', targets: ['tsj', 'tsx', 'tres', 'unity'], extrude: 1, spacing: 1 }, naming);
      expect(data(tsj)).toMatchObject({ image: tileset.name, margin: 1, spacing: 3 });
      expect(text(tsx)).toContain(`<image source="${tileset.name}"`);
      expect(text(tres)).toContain(`[ext_resource type="Texture2D" path="${tileset.name}" id="1_texture"]`);
      expect(data(unity)).toMatchObject({ texture: tileset.name, textureWidth: image(tileset).width });
    }
    expect(image(plan(tiles(), { format: 'tileset', extrude: 1, spacing: 1 })[0])).toMatchObject({ width: 2 * 2 + 3 + 2, height: 2 * 2 + 3 + 2, scale: 1, tiles: 4 });
  });

  it('checks the tile grid while planning and frames or tags when rendering', () => {
    expect(() => plan(still(), { format: 'tileset' })).toThrow(expect.objectContaining({ code: 'NO_TILESET' }));
    expect(() => exportFile(subject(walk()), 'tsx')).toThrow(expect.objectContaining({ code: 'NO_TILESET' }));
    const [png] = plan(still(), { format: 'png', frameId: 'missing' });
    expect(png.name).toBe('Hero_Knight_1.png');
    expect(() => png.content()).toThrow('Unknown frame: missing.');
    const [sheet, json] = plan(walk(), { format: 'sheet', tag: 'run' });
    for (const file of [sheet, json, ...plan(walk(), { format: 'gif', tag: 'run' }), ...plan(walk(), { format: 'unity', tag: 'run' })]) expect(() => file.content()).toThrow(expect.objectContaining({ code: 'UNKNOWN_TAG' }));
    // A single frame needs no tag: its Unity export is the frame itself.
    expect(plan(still(), { format: 'unity', tag: 'run' }).map(file => file.content().kind)).toEqual(['image', 'data']);
  });

  it('enlarges PNG and sheet files and addresses the enlarged sheet in its JSON', () => {
    const doc = paint(createDocument({ width: 2, height: 1, palette: STYLE_PRESETS['game-boy'].palette, frames: [{ id: 'a' }, { id: 'b' }] }), [{ op: 'rows', layerId: 'base', frameId: 'a', x: 0, y: 0, rows: ['1.'] }]);
    const png = decode(plan(doc, { format: 'png', scale: 4 })[0]);
    expect([png.width, png.height, pixel(png, 3, 3), pixel(png, 4, 3)]).toEqual([8, 4, [15, 56, 15, 255], [0, 0, 0, 0]]);
    const [sheet, json] = plan(doc, { format: 'sheet', scale: 3 });
    expect([decode(sheet).width, decode(sheet).height]).toEqual([12, 3]);
    expect(data(json)).toMatchObject({ frames: [{ frame: { x: 0, y: 0, w: 6, h: 3 } }, { frame: { x: 6, y: 0, w: 6, h: 3 } }], meta: { size: { w: 12, h: 3 }, scale: '3', pivot: { x: 3, y: 1.5 } } });
    const walking = decode(plan(walk(), { format: 'sheet', tag: 'walk', scale: 3 })[0]);
    expect([walking.width, walking.height, pixel(walking, 2, 2), pixel(walking, 3, 0), pixel(walking, 11, 2)]).toEqual([12, 3, [0, 0, 0, 0], [0, 0, 255, 255], [255, 255, 255, 255]]);
  });

  it('describes sheets in Aseprite array format and as Unity sprites with clips per tag', () => {
    const doc = walk(); const hero = (request: ExportRequest, document = doc) => planExport(subject(document, 'Hero'), request);
    const manifest = data(hero({ format: 'sheet' })[1]);
    expect(manifest.frames.map((frame: { filename: string; frame: unknown; duration: number }) => [frame.filename, frame.frame, frame.duration])).toEqual([
      ['Hero idle', { x: 0, y: 0, w: 2, h: 1 }, 300], ['Hero walk_1', { x: 2, y: 0, w: 2, h: 1 }, 100], ['Hero walk_2', { x: 4, y: 0, w: 2, h: 1 }, 120],
    ]);
    expect(manifest.meta).toMatchObject({ image: 'Hero.sheet.png', size: { w: 6, h: 1 }, frameTags: [{ name: 'idle', from: 0, to: 0, direction: 'forward' }, { name: 'walk', from: 1, to: 2, direction: 'pingpong' }], pivot: { x: 1, y: 1 } });
    expect(data(hero({ format: 'sheet', tag: 'walk' })[1]).meta.frameTags).toEqual([{ name: 'walk', from: 0, to: 1, direction: 'pingpong' }]);
    const unity = data(hero({ format: 'unity', columns: 1 })[1]);
    expect(unity).toMatchObject({ texture: 'Hero.sheet.png', textureWidth: 2, textureHeight: 3, textureImporter: { spriteMode: 'Multiple', filterMode: 'Point' }, pivot: { x: 0.5, y: 0 } });
    expect(unity.sprites.map((sprite: { name: string; rect: unknown }) => [sprite.name, sprite.rect])).toEqual([
      ['Hero_idle', { x: 0, y: 2, width: 2, height: 1 }], ['Hero_walk_1', { x: 0, y: 1, width: 2, height: 1 }], ['Hero_walk_2', { x: 0, y: 0, width: 2, height: 1 }],
    ]);
    expect(unity.clips).toEqual([
      { name: 'idle', loop: true, direction: 'forward', frames: [{ sprite: 'Hero_idle', durationMs: 300 }] },
      { name: 'walk', loop: true, direction: 'pingpong', frames: [{ sprite: 'Hero_walk_1', durationMs: 100 }, { sprite: 'Hero_walk_2', durationMs: 120 }] },
    ]);
    expect(data(hero({ format: 'unity' }, { ...doc, tags: [] })[1]).clips).toEqual([{ name: 'Hero', loop: true, direction: 'forward', frames: doc.frames.map(frame => ({ sprite: `Hero_${frame.id}`, durationMs: frame.durationMs })) }]);
  });

  it.each([
    [{ x: 4, y: 8 }, { x: 0.5, y: 0 }],
    [{ x: 2, y: 2 }, { x: 0.25, y: 0.75 }],
  ])('normalizes a top-left pixel pivot %j for Unity', (pivot, normalized) => {
    const doc = createDocument({ width: 8, height: 8, palette, pivot });
    const [, manifest] = planExport({ asset: { id: 'asset_1', name: 'Skeleton' }, revision: { id: 'rev_2', document: doc } }, { format: 'unity' });
    expect(data(manifest)).toMatchObject({
      assetId: 'asset_1', revisionId: 'rev_2', name: 'Skeleton', width: 8, height: 8,
      pixelsPerUnit: 32, pivot: normalized, pivotCoordinateSystem: 'normalized, bottom-left origin',
      textureImporter: { spriteMode: 'Single', filterMode: 'Point', textureCompression: 'Uncompressed', mipmapEnabled: false, alphaIsTransparency: true },
    });
    expect(doc.pivot).toEqual(pivot);
  });

  it('writes the requested Unity pixels per unit, 32 for sprites and the tile width for tilesets otherwise', () => {
    const ppu = (document: PixelDocument, pixelsPerUnit?: number) => data(plan(document, { format: 'unity', pixelsPerUnit })[1]).pixelsPerUnit;
    expect([ppu(still()), ppu(still(), 16), ppu(walk()), ppu(walk(), 16), ppu(tiles()), ppu(tiles(), 16)]).toEqual([32, 16, 32, 16, 2, 16]);
  });

  it('writes palette files under the asset name', () => {
    const doc = createDocument({ width: 1, height: 1, palette: STYLE_PRESETS['game-boy'].palette });
    const file = (format: 'gpl' | 'hex' | 'pal') => text(planExport(subject(doc, 'Coin'), { format: 'palette', palette: format })[0]);
    expect(file('gpl').split('\n').slice(0, 5)).toEqual(['GIMP Palette', 'Name: Coin', 'Columns: 8', '#', ' 15  56  15\t#0F380F']);
    expect(file('hex')).toBe('0F380F\n306230\n8BAC0F\n9BBC0F\n');
    expect(file('pal').split('\r\n').slice(0, 4)).toEqual(['JASC-PAL', '0100', '4', '15 56 15']);
  });
});

describe('download links', () => {
  it('serve exactly what the export window previews for png, sheet, unity and tileset', async () => {
    const { app } = await createApp({ databasePath: ':memory:', dataDir: join(tmpdir(), 'pixelator-export-plan'), logger: false });
    try {
      const post = async <T>(url: string, payload: Record<string, unknown>) => {
        const response = await app.inject({ method: 'POST', url, payload });
        expect(response.statusCode, response.body).toBe(200);
        return response.json<T>();
      };
      const project = await post<Project>('/api/projects', { name: 'Previews', preset: 'game-boy' });
      const slime = await post<AssetDetail>('/api/assets', { projectId: project.id, name: 'Slime #2', type: 'character', width: 4, height: 3, frames: [{ id: 'up', durationMs: 150 }, { id: 'down' }, { id: 'land' }], animationTags: [{ name: 'hop', from: 1, to: 2 }] });
      const hopping = await post<ApplyResult>(`/api/assets/${slime.asset.id}/operations`, { expectedRevision: slime.revision.id, requestId: 'slime', editScope: { layerIds: ['body'] }, operations: [
        { op: 'rows', layerId: 'body', frameId: 'up', x: 0, y: 0, rows: ['.11.', '1221', '1111'] },
        { op: 'rows', layerId: 'body', frameId: 'down', x: 0, y: 0, rows: ['....', '1331', '1111'] },
        { op: 'rows', layerId: 'body', frameId: 'land', x: 0, y: 0, rows: ['....', '....', '4444'] },
      ] });
      const meadow = await post<AssetDetail>('/api/assets', { projectId: project.id, name: 'Meadow', type: 'tileset', width: 4, height: 2, tileWidth: 2, tileHeight: 2 });
      const grown = await post<ApplyResult>(`/api/assets/${meadow.asset.id}/operations`, { expectedRevision: meadow.revision.id, requestId: 'meadow', editScope: { layerIds: ['body'] }, operations: [{ op: 'rows', layerId: 'body', x: 0, y: 0, rows: ['1234', '4321'] }] });
      // The requests the export window builds for each format.
      const cases: [ExportSubject, ExportRequest][] = [
        [hopping, { format: 'png', frameId: 'down', scale: 1 }],
        [hopping, { format: 'png', frameId: 'land', scale: 3 }],
        [hopping, { format: 'sheet', tag: 'hop', columns: 1, scale: 2, sheetJson: true }],
        [hopping, { format: 'unity', tag: 'hop' }],
        [grown, { format: 'tileset', extrude: 1, spacing: 2, targets: ['tsx'] }],
      ];
      for (const [detail, request] of cases) {
        const [file] = planExport(detail, request); const preview = image(file);
        const response = await app.inject(exportUrl(detail.asset.id, file, request));
        expect([response.statusCode, response.headers['content-type'], response.headers['content-disposition']]).toEqual([200, file.mime, `attachment; filename="${file.name}"`]);
        const download = PNG.sync.read(response.rawPayload);
        expect([download.width, download.height]).toEqual([preview.width * preview.scale, preview.height * preview.scale]);
        expect(Buffer.from(download.data).equals(enlarged(preview)), `${file.name} differs from its preview`).toBe(true);
      }
    } finally { await app.close(); }
  });
});
