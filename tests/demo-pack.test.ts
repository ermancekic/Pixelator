import { inflateRawSync } from 'node:zlib';
import { describe, expect, it } from 'vitest';
import { ARTISTS, indexedPng, packDownload, packRecordings } from '../demo/pack';
import { checksum, frameIndices, replay } from '../demo/src/art/replay';
import { BUSY, WALKS } from '../demo/src/world/life';
import {
  PLACES,
  type Place,
  SIGHTS,
  START,
  TERRAINS,
  TILE,
  WORLD,
  footAt,
  standable,
  wild,
} from '../demo/src/world/plan';
import { missingCombinations } from '../web/core/tiles';

const recordings = packRecordings();
const docs = new Map(recordings.map(recording => [recording.key, replay(recording)]));
const keys = new Set(docs.keys());

describe('recordings of the asset pack', () => {
  it.each(recordings.map(recording => [recording.key, recording] as const))(
    '%s replays to the picture the MCP service stored',
    (key, recording) => {
      expect(checksum(docs.get(key)!)).toBe(recording.checksum);
    },
  );

  it('names every asset in both languages, its group and one of the seven agents', () => {
    for (const { key, title, group, artist } of recordings) {
      expect(title.length, key).toBe(2);
      expect(
        title.every(name => name.trim().length > 1),
        key,
      ).toBe(true);
      expect(group, key).toMatch(/^[a-z]+$/);
      expect(ARTISTS[artist - 1], key).toBeDefined();
    }
    expect(new Set(recordings.map(({ artist }) => artist)).size).toBe(ARTISTS.length);
  });

  it.each(recordings.filter(({ floating, create }) => !floating && !create.tileWidth).map(({ key }) => key))(
    '%s stands on the last row of its canvas',
    key => {
      const doc = docs.get(key)!;
      const last = doc.width * (doc.height - 1);
      expect(doc.frames.some(frame => frameIndices(doc, frame).slice(last).some(Boolean))).toBe(true);
    },
  );

  it.each([...TERRAINS])('%s has a tile for every neighbor combination', key => {
    expect(missingCombinations(docs.get(key)!.tileset!, 1)).toEqual([]);
  });
});

describe('plan of the town', () => {
  it('only uses assets that exist', () => {
    expect([...new Set(PLACES.map(({ key }) => key))].filter(key => !keys.has(key))).toEqual([]);
    expect([...new Set(wild(() => null).map(({ key }) => key))].filter(key => !keys.has(key))).toEqual([]);
  });

  it('keeps every sight and everything that stands inside the world', () => {
    for (const { key, x, y } of [...PLACES, ...Object.values(SIGHTS).map(([x, y]) => ({ key: 'sight', x, y }))]) {
      expect(x * TILE, key).toBeGreaterThanOrEqual(0);
      expect(x * TILE, key).toBeLessThanOrEqual(WORLD.width);
      expect(y * TILE, key).toBeLessThanOrEqual(WORLD.height);
    }
  });

  /** What everything in the town covers, the woods included. */
  const sizes = new Map(
    recordings.map(({ key, create, foot, floating }) => [key, { width: create.width, foot, floating }]),
  );
  const feet = [
    ...PLACES,
    ...wild(({ key, flat }: Place) => {
      const piece = sizes.get(key);
      return !piece || (piece.floating && !flat) ? null : ([piece.width, piece.foot?.[2] ?? 6] as const);
    }),
  ].flatMap(place => {
    const piece = sizes.get(place.key);
    const at = { ...place, x: place.x * TILE, y: place.y * TILE };
    return (piece && !place.flat && !place.lift && footAt(at, piece)) || [];
  });

  it.each(WALKS.map(walk => [walk.key, walk] as const))('gives %s a way without obstacles', (_, { route, round }) => {
    const points = round ? [...route, route[0]] : route;
    for (let i = 1; i < points.length; i++)
      for (let part = 0; part <= 40; part++) {
        const [x, y] = [0, 1].map(axis => points[i - 1][axis] + ((points[i][axis] - points[i - 1][axis]) * part) / 40);
        expect(standable(x * TILE, y * TILE, feet), `${x.toFixed(1)}, ${y.toFixed(1)}`).toBe(true);
      }
  });

  it('only calls animations that exist', () => {
    const tags = (key: string) => docs.get(key)?.tags.map(tag => tag.name) ?? [];
    for (const [key, , , tag] of BUSY) expect(tags(key), key).toContain(tag);
    for (const { key } of WALKS) expect(tags(key), key).toEqual(expect.arrayContaining(['down', 'up', 'side', 'idle']));
  });

  it('lets the visitor walk to every sight on land', () => {
    const step = 8;
    const id = (x: number, y: number) => `${x},${y}`;
    const start = START.map(value => Math.round((value * TILE) / step) * step) as [number, number];
    expect(standable(...start, feet)).toBe(true);
    const seen = new Set([id(...start)]);
    const queue = [start];
    for (let at = queue.pop(); at; at = queue.pop())
      for (const [dx, dy] of [
        [step, 0],
        [-step, 0],
        [0, step],
        [0, -step],
      ]) {
        const next: [number, number] = [at[0] + dx, at[1] + dy];
        if (seen.has(id(...next)) || !standable(...next, feet)) continue;
        seen.add(id(...next));
        queue.push(next);
      }
    const reached = Object.entries(SIGHTS).filter(([, [x, y]]) =>
      [...seen].some(spot => {
        const [sx, sy] = spot.split(',').map(Number);
        return Math.hypot(sx - x * TILE, sy - y * TILE) < 5 * TILE;
      }),
    );
    // The lighthouse stands on an island.
    expect(reached.map(([name]) => name).sort()).toEqual(
      Object.keys(SIGHTS)
        .filter(name => name !== 'lighthouse')
        .sort(),
    );
  });
});

describe('download of the pack', () => {
  const archive = packDownload(recordings);
  /** Reads the archive back by its directory, as every unzip program does. */
  const files = new Map<string, Buffer>();
  const end = archive.lastIndexOf('PK\x05\x06', undefined, 'latin1');
  let at = archive.readUInt32LE(end + 16);
  for (let i = 0; i < archive.readUInt16LE(end + 10); i++) {
    const [size, nameLength] = [archive.readUInt32LE(at + 20), archive.readUInt16LE(at + 28)];
    const name = archive.subarray(at + 46, at + 46 + nameLength).toString();
    const local = archive.readUInt32LE(at + 42);
    const from = local + 30 + archive.readUInt16LE(local + 26) + archive.readUInt16LE(local + 28);
    files.set(name, inflateRawSync(archive.subarray(from, from + size)));
    at += 46 + nameLength;
  }

  it('holds a picture of every asset, palettes, license and an importable project', () => {
    for (const { key, artist } of recordings) expect(files.has(`${ARTISTS[artist - 1]}/${key}.png`), key).toBe(true);
    for (const name of ['README.txt', 'LICENSE.txt', 'polar-harbor.gpl', 'polar-harbor.hex'])
      expect(files.get(name)?.length, name).toBeGreaterThan(100);
    const project = JSON.parse(files.get('polar-harbor.pixelator.json')!.toString());
    expect(project.assets).toHaveLength(recordings.length);
    expect(project.revisions).toHaveLength(recordings.length);
  });

  it('describes every frame of an animation at its place on the sheet', () => {
    const husky = JSON.parse(files.get('animals/husky.json')!.toString());
    const doc = docs.get('husky')!;
    expect(husky.frames).toHaveLength(doc.frames.length);
    expect(husky.meta.frameTags.map((tag: { name: string }) => tag.name)).toEqual(doc.tags.map(tag => tag.name));
  });

  it('writes indexed PNG files with the 32 colors of the pack', () => {
    const png = indexedPng(2, 1, Uint8Array.from([0, 7]));
    expect(png.subarray(1, 4).toString()).toBe('PNG');
    expect(png[25]).toBe(3);
    expect(png.readUInt32BE(33)).toBe(33 * 3);
  });
});
