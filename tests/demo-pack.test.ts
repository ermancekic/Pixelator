import { inflateRawSync } from 'node:zlib';
import { describe, expect, it } from 'vitest';
import { ARTISTS, indexedPng, packDownload, packRecordings } from '../demo/pack';
import { checksum, frameIndices, replay } from '../demo/src/art/replay';
import { Camera } from '../demo/src/world/camera';
import { Life, WALKS } from '../demo/src/world/life';
import { SIGHTS, START, TERRAINS, TILE, WORLD, standable } from '../demo/src/world/plan';
import type { Renderer } from '../demo/src/world/renderer';
import { type Thing, Town, thing } from '../demo/src/world/town';
import { skyAt } from '../demo/src/world/sky';
import { Walker } from '../demo/src/world/walker';
import type { Piece } from '../demo/src/world/worker';
import { missingCombinations } from '../web/core/tiles';

const recordings = packRecordings();
const docs = new Map(recordings.map(recording => [recording.key, replay(recording)]));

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

it.each([
  ['dusk', 15, 19, 1],
  ['dawn', 6.8, 10.6, -1],
] as const)('lets the lights of a moving car change only in one direction at %s', (_, from, to, way) => {
  const lamps: number[] = [];
  const town = new Town({
    ...{ left: 0, top: 0, width: 4000, height: 300 },
    sprite: (_x: number, _y: number, _spot: unknown, look: { lamp?: number }) => lamps.push(look.lamp!),
    ...Object.fromEntries(
      ['uploadIndices', 'uploadPalettes', 'shadow', 'block', 'light'].map(name => [name, () => {}]),
    ),
  } as unknown as Renderer);
  const cel = { ms: 100, x: 0, y: 0, width: 1, height: 1, pixels: new Uint8Array(1), lamps: [] };
  town.add({ key: 'car', width: 1, height: 1, tags: [], frames: [cel] } as unknown as Piece);
  const car = thing('car', 0, 100);
  town.fixed.length = 0;
  Object.assign(town, { moving: [car], planned: false });
  for (let hour = from; hour < to; hour += 0.01) {
    car.x += 1;
    town.draw(skyAt(hour, 0, 0), 0, 0);
  }
  const steps = lamps.slice(1).map((lamp, index) => (lamp - lamps[index]) * way);
  expect(Math.min(...steps)).toBeGreaterThanOrEqual(0);
  expect(Math.max(...steps)).toBeLessThan(0.05);
  expect(Math.abs(lamps.at(-1)! - lamps[0])).toBe(1);
});

describe('the town', () => {
  /** The town as the page builds it, only that nobody draws it. */
  const town = new Town({ uploadIndices() {}, uploadPalettes() {} } as unknown as Renderer);
  for (const { key, create, foot, floating } of recordings) {
    const { frames, tags } = docs.get(key)!;
    const cels = frames.map(({ durationMs }) => ({ ms: durationMs, width: 1, height: 1 }));
    const { width, height } = create;
    town.add({ key, width, height, foot, floating, tags, frames: cels } as unknown as Piece);
  }
  const life = new Life(town);
  town.plant();
  life.settle();

  it('only shows assets and animations that exist', () => {
    const tags = (key: string) => docs.get(key)?.tags.map(tag => tag.name) ?? [];
    for (const { key, tag } of [...town.fixed, ...town.moving]) {
      expect(docs.has(key), key).toBe(true);
      // A single picture has no animation to choose from.
      if (tag && tags(key).length) expect(tags(key), key).toContain(tag);
    }
    for (const { key } of WALKS) expect(tags(key), key).toEqual(expect.arrayContaining(['down', 'up', 'side', 'idle']));
  });

  it('keeps every sight and everything that stands inside the world', () => {
    const sights = Object.entries(SIGHTS).map(([key, [x, y]]) => ({ key, x: x * TILE, y: y * TILE }));
    for (const { key, x, y } of [...town.fixed, ...sights]) {
      expect(x, key).toBeGreaterThanOrEqual(0);
      expect(x, key).toBeLessThanOrEqual(WORLD.width);
      expect(y, key).toBeLessThanOrEqual(WORLD.height);
    }
  });

  it.each(WALKS.map(walk => [walk.key, walk] as const))('gives %s a way without obstacles', (_, { route, round }) => {
    const points = round ? [...route, route[0]] : route;
    for (let i = 1; i < points.length; i++)
      for (let part = 0; part <= 40; part++) {
        const [x, y] = [0, 1].map(axis => points[i - 1][axis] + ((points[i][axis] - points[i - 1][axis]) * part) / 40);
        expect(standable(x * TILE, y * TILE, town.feet), `${x.toFixed(1)}, ${y.toFixed(1)}`).toBe(true);
      }
  });

  describe('while it opens', () => {
    /** Two benches, and what is drawn of them in a second; the frost has passed only the left one. */
    const benches = (more: Partial<Thing>) => {
      const drawn: [what: string, x: number, alpha?: number][] = [];
      const renderer = {
        ...{ left: 0, top: 0, width: 400, height: 200 },
        uploadIndices() {},
        uploadPalettes() {},
        thawed: (x: number) => x < 200,
        sprite: (x: number, _y: number, _spot: object, { alpha }: { alpha: number }) =>
          drawn.push(['picture', x, alpha]),
        shadow: (x: number) => drawn.push(['shadow', x]),
      };
      const place = new Town(renderer as unknown as Renderer);
      place.planned = false;
      place.fixed.splice(0, Infinity, thing('bench', 100, 100, more), thing('bench', 300, 100, more));
      const cel = { ms: 100, x: 0, y: 0, width: 1, height: 1, lamps: [] };
      place.add({ key: 'bench', width: 0, height: 0, tags: [], frames: [cel] } as unknown as Piece);
      const noon = { wind: 0, lamps: 0, lean: [0, 0] } as unknown as Parameters<Town['draw']>[0];
      for (let i = 0; i < 20; i++) place.draw(noon, 0, 0.05);
      return drawn;
    };

    it('lets a plan grow once the frost has passed it', () => {
      const drawn = benches({ pending: true });
      expect(drawn[0][2]).toBeLessThan(0.2);
      expect(drawn.slice(-2)).toEqual([
        ['picture', 100, 1],
        ['picture', 300, 0],
      ]);
    });

    it('shows no shadow of whoever is not out yet', () => {
      expect(benches({ alpha: 0 })).toEqual([]);
      expect(benches({ alpha: 1 }).map(([what]) => what)).toContain('shadow');
    });
  });

  it('lets the visitor walk to every sight on land', () => {
    const step = 8;
    const id = (x: number, y: number) => `${x},${y}`;
    const start = START.map(value => Math.round((value * TILE) / step) * step) as [number, number];
    expect(standable(...start, town.feet)).toBe(true);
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
        if (seen.has(id(...next)) || !standable(...next, town.feet)) continue;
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

  it('stops when a key is let go during a shortcut, and leaves the keys of a slider alone', () => {
    const walker = new Walker(town, START[0] * TILE, START[1] * TILE);
    const key = (code: string, down: boolean, more: object = {}) =>
      walker.key({ code, ...more } as KeyboardEvent, down);
    const steps = () => {
      const { x } = walker.explorer;
      walker.update(0.1);
      return walker.explorer.x - x;
    };
    key('ArrowRight', true);
    expect(steps()).toBeGreaterThan(0);
    key('ControlLeft', true, { ctrlKey: true });
    key('ArrowRight', false, { ctrlKey: true });
    expect(steps()).toBe(0);
    expect(key('ArrowRight', true, { target: { tagName: 'INPUT' } })).toBe(false);
    expect(steps()).toBe(0);
  });

  it('makes traffic wait and is never driven through', () => {
    const fleet = town.moving.filter(({ key, tag }) => tag === 'drive' && key !== 'snowcat');
    expect(fleet).toHaveLength(9);
    for (const y of new Set(fleet.map(vehicle => vehicle.y))) {
      const lane = fleet.filter(vehicle => vehicle.y === y);
      const visitor = thing('explorer', lane[0].x + (lane[0].flip ? -200 : 200), y);
      town.guests = [visitor];
      for (let second = 0; second < 40; second += 0.05) {
        life.update(0.05);
        for (const { key, x } of lane)
          expect(Math.abs(x - visitor.x), key).toBeGreaterThan(town.pieces.get(key)!.width / 2);
      }
      const waiting = lane.map(({ x }) => x);
      town.guests = [];
      life.update(1);
      life.update(1);
      expect(lane.map(({ x }) => x)).not.toEqual(waiting);
    }
  });
});

describe('the camera of the town', () => {
  // Pictures of a phone, a laptop and a large screen, in art pixels.
  it.each([
    [260, 439],
    [720, 351],
    [1280, 430],
  ])('sees every sight on the tour of a picture with %i×%i pixels', (width, height) => {
    const camera = new Camera();
    camera.resize(width, height);
    // The slope is so close to the edge that it never gets to the middle of the picture.
    camera.look('slope', false);
    const seen = new Set<string>();
    for (let second = 0; second < 600; second += 0.1) {
      camera.update(0.1, true);
      const { left, top } = camera;
      expect(left >= 0 && top >= 0 && left + width <= WORLD.width && top + height <= WORLD.height).toBe(true);
      for (const [name, [x, y]] of Object.entries(SIGHTS))
        if (Math.abs(x * TILE - camera.x) <= width / 2 && Math.abs(y * TILE - camera.y) <= height / 2) seen.add(name);
    }
    expect([...seen].sort()).toEqual(Object.keys(SIGHTS).sort());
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
