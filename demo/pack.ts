import { readFileSync, readdirSync } from 'node:fs';
import { crc32, deflateRawSync, deflateSync } from 'node:zlib';
import type { Plugin } from 'vite';
import { compositeIndices } from '../web/core/engine';
import { CREDIT } from '../web/core/export-plan';
import { writePalette } from '../web/core/palette-formats';
import { godotTileset, tiledTilesetXml, tilesetLayout } from '../web/core/tileset-formats';
import type { PixelDocument } from '../web/core/types';
import { type Recording, replay } from './src/art/replay';
import { HARBOR, HARBOR_NAMES, HARBOR_RAMPS } from './src/world/palette';

/** One drawn asset of the town with what the world needs to know about it. */
export interface PieceRecording extends Recording {
  title: [en: string, de: string];
  group: string;
  /** Which of the seven agents drew it. */
  artist: number;
  /** The eighth agent, who reviewed the pack, improved it. */
  revised?: boolean;
  /** First column, width and depth of the ground it covers. */
  foot?: [x: number, width: number, depth: number];
  smoke?: [x: number, y: number];
  floating?: boolean;
}

export const ARTISTS = ['ground', 'homes', 'town', 'harbor', 'station', 'people', 'animals'] as const;
const DOWNLOAD = 'polar-harbor.zip';
const folder = new URL('./pack/', import.meta.url);

export const packRecordings = (): PieceRecording[] =>
  readdirSync(folder)
    .sort()
    .map(name => JSON.parse(readFileSync(new URL(name, folder), 'utf8')) as PieceRecording);

/** What the page says about the pack in numbers. */
export const packFacts = (recordings: PieceRecording[]) => ({
  assets: recordings.length,
  frames: recordings.reduce((sum, { create }) => sum + (create.frames?.length ?? 1), 0),
});

/** An indexed PNG that keeps the palette of the pack; index 0 is transparent. */
export function indexedPng(width: number, height: number, pixels: Uint8Array): Buffer {
  const chunk = (type: string, data: Uint8Array) => {
    const body = Buffer.concat([Buffer.from(type), data]);
    const size = Buffer.alloc(4);
    const sum = Buffer.alloc(4);
    size.writeUInt32BE(data.length);
    sum.writeUInt32BE(crc32(body));
    return Buffer.concat([size, body, sum]);
  };
  const head = Buffer.alloc(13);
  head.writeUInt32BE(width, 0);
  head.writeUInt32BE(height, 4);
  head.set([8, 3, 0, 0, 0], 8);
  const lines = Buffer.alloc((width + 1) * height);
  for (let y = 0; y < height; y++) lines.set(pixels.subarray(y * width, (y + 1) * width), y * (width + 1) + 1);
  const colors = HARBOR.flatMap(hex => [1, 3, 5].map(at => parseInt(hex.slice(at, at + 2), 16)));
  return Buffer.concat([
    Buffer.from([137, 80, 78, 71, 13, 10, 26, 10]),
    chunk('IHDR', head),
    chunk('PLTE', Buffer.from(colors)),
    chunk('tRNS', Buffer.from([0])),
    chunk('tEXt', Buffer.from(`Copyright\0${CREDIT}`)),
    chunk('IDAT', deflateSync(lines, { level: 9 })),
    chunk('IEND', Buffer.alloc(0)),
  ]);
}

/** All frames of an asset in one image, one row per animation tag. */
function sheet(doc: PixelDocument): { width: number; height: number; pixels: Uint8Array; cells: [number, number][] } {
  const rows = doc.tags.length
    ? doc.tags.map(tag => doc.frames.slice(tag.from, tag.to + 1))
    : [doc.frames.slice(0, doc.frames.length)];
  const width = Math.max(...rows.map(row => row.length)) * doc.width;
  const pixels = new Uint8Array(width * rows.length * doc.height);
  const cells: [number, number][] = [];
  rows.forEach((row, line) =>
    row.forEach((frame, column) => {
      const raster = compositeIndices(doc, frame);
      const [left, top] = [column * doc.width, line * doc.height];
      cells[doc.frames.indexOf(frame)] = [left, top];
      for (let y = 0; y < doc.height; y++)
        pixels.set(raster.slice(y * doc.width, (y + 1) * doc.width), (top + y) * width + left);
    }),
  );
  return { width, height: rows.length * doc.height, pixels, cells };
}

/** Frame rectangles, durations and tags in Aseprite's JSON format, as the service exports them. */
function sheetDescription(doc: PixelDocument, key: string, { width, height, cells }: ReturnType<typeof sheet>) {
  const size = { w: doc.width, h: doc.height };
  return {
    frames: doc.frames.map((frame, index) => ({
      filename: `${key} ${frame.id}`,
      frame: { x: cells[index][0], y: cells[index][1], ...size },
      rotated: false,
      trimmed: false,
      spriteSourceSize: { x: 0, y: 0, ...size },
      sourceSize: size,
      duration: frame.durationMs,
    })),
    meta: {
      app: 'https://github.com/ermancekic/Pixelator',
      image: `${key}.png`,
      format: 'I8',
      size: { w: width, h: height },
      scale: '1',
      frameTags: doc.tags.map(({ name, from, to, direction }) => ({ name, from, to, direction })),
    },
  };
}

/** Every asset as an editable project; the editor opens it with "Import project". */
function projectFile(pieces: { recording: PieceRecording; doc: PixelDocument }[]): string {
  const at = '2026-12-24T12:00:00.000Z';
  const style = {
    preset: '16-bit',
    palette: HARBOR,
    paletteNames: HARBOR_NAMES,
    ramps: HARBOR_RAMPS,
    maxColors: 32,
    paletteLocked: true,
    width: 32,
    height: 32,
    perspective: 'three-quarter',
    lighting: 'Winter sun from the upper left, cool blue shadows',
    outline: 'Darkest shade of each material; people and animals closed in ink',
    theme: 'A modern harbor town in the high north',
  };
  return JSON.stringify({
    kind: 'pixelator-project',
    schemaVersion: 2,
    project: { id: 'polar-harbor', name: 'Polar Harbor', style, createdAt: at },
    assets: pieces.map(({ recording: { key, group, create } }) => ({
      id: key,
      projectId: 'polar-harbor',
      name: key,
      type: create.type,
      tags: [group],
      headRevisionId: `${key}-1`,
      style: { ...style, width: create.width, height: create.height },
      createdAt: at,
      updatedAt: at,
    })),
    revisions: pieces.map(({ recording: { key }, doc }) => ({
      id: `${key}-1`,
      assetId: key,
      parentId: null,
      label: 'Polar Harbor',
      actor: 'agent',
      operations: [],
      document: doc,
      createdAt: at,
    })),
    runs: [],
  });
}

/** A ZIP archive; every file is deflated. */
function zip(files: [name: string, content: Buffer | string][]): Buffer {
  const parts: Buffer[] = [];
  const index: Buffer[] = [];
  let offset = 0;
  for (const [name, content] of files) {
    const raw = Buffer.from(content);
    const packed = deflateRawSync(raw, { level: 9 });
    const title = Buffer.from(name);
    const common = Buffer.alloc(26);
    // Version 2.0, UTF-8 names, deflate, midnight of 24 December 2026.
    [20, 0x800, 8, 0, ((2026 - 1980) << 9) | (12 << 5) | 24].forEach((value, at) =>
      common.writeUInt16LE(value, at * 2),
    );
    common.writeUInt32LE(crc32(raw), 10);
    common.writeUInt32LE(packed.length, 14);
    common.writeUInt32LE(raw.length, 18);
    common.writeUInt16LE(title.length, 22);
    const local = Buffer.concat([Buffer.from('PK\x03\x04', 'latin1'), common, title, packed]);
    const entry = Buffer.alloc(46);
    entry.write('PK\x01\x02', 'latin1');
    entry.writeUInt16LE(20, 4);
    common.copy(entry, 6, 0, 24);
    entry.writeUInt32LE(offset, 42);
    index.push(Buffer.concat([entry, title]));
    parts.push(local);
    offset += local.length;
  }
  const directory = Buffer.concat(index);
  const end = Buffer.alloc(22);
  end.write('PK\x05\x06', 'latin1');
  end.writeUInt16LE(files.length, 8);
  end.writeUInt16LE(files.length, 10);
  end.writeUInt32LE(directory.length, 12);
  end.writeUInt32LE(offset, 16);
  return Buffer.concat([...parts, directory, end]);
}

const README = (assets: number, frames: number) => `Polar Harbor
============

${assets} pixel art assets with ${frames} frames: a modern harbor town in the high north.
Seven AI agents (Claude Sonnet 5.6) drew it through the MCP server of Pixelator, an eighth
(Claude Opus 5.6) reviewed and improved it.

https://ermancekic.github.io/Pixelator/#world

- One folder per agent. PNG files are indexed and share one palette of 32 colors (polar-harbor.gpl, .hex).
- Animations are sheets with one row per tag; the JSON next to them is Aseprite's format.
- Tilesets are 16x16 with files for Tiled (.tsx) and Godot (.tres).
- The colors "dim" and "glow" are light: draw them as window glass by day (#4d7299, #7fa9cc).
- polar-harbor.pixelator.json opens the whole pack with all layers in Pixelator: "Import project".

CC BY 4.0, see LICENSE.txt: use it in any project, also commercially, with this line in the credits:
${CREDIT}
`;

const LICENSE = `Polar Harbor is licensed under Creative Commons Attribution 4.0 International (CC BY 4.0).
https://creativecommons.org/licenses/by/4.0/legalcode

You may share and change it, also commercially, as long as you give credit, link the license and say what you changed:
${CREDIT}
`;

/** The pack as a download for other games. */
export function packDownload(recordings: PieceRecording[]): Buffer {
  const pieces = recordings.map(recording => ({ recording, doc: replay(recording) }));
  const files: [string, Buffer | string][] = [];
  for (const { recording, doc } of pieces) {
    const base = `${ARTISTS[recording.artist - 1]}/${recording.key}`;
    const image = sheet(doc);
    files.push([`${base}.png`, indexedPng(image.width, image.height, image.pixels)]);
    if (doc.tileset) {
      const layout = tilesetLayout(doc, {});
      files.push([`${base}.tsx`, tiledTilesetXml(doc, recording.key, `${recording.key}.png`, layout)]);
      files.push([`${base}.tres`, godotTileset(doc, `${recording.key}.png`, layout)]);
    } else if (doc.frames.length > 1)
      files.push([`${base}.json`, JSON.stringify(sheetDescription(doc, recording.key, image), null, 1)]);
  }
  const { assets, frames } = packFacts(recordings);
  return zip([
    ['README.txt', README(assets, frames)],
    ['LICENSE.txt', LICENSE],
    ['polar-harbor.gpl', writePalette(HARBOR, 'gpl', 'Polar Harbor')],
    ['polar-harbor.hex', writePalette(HARBOR, 'hex', 'Polar Harbor')],
    ['polar-harbor.pixelator.json', projectFile(pieces)],
    ...files,
  ]);
}

/** Gives the page the recordings of each agent as one file (module "virtual:pack") and writes the download. */
export function pack(): Plugin {
  const MODULE = '\0virtual:pack';
  const bundles = () => {
    const recordings = packRecordings();
    return ARTISTS.map((_, index) => JSON.stringify(recordings.filter(({ artist }) => artist === index + 1)));
  };
  let building = false;
  return {
    name: 'pack',
    configResolved(config) {
      building = config.command === 'build';
    },
    resolveId: id => (id === 'virtual:pack' ? MODULE : undefined),
    load(id) {
      if (id !== MODULE) return;
      const urls = bundles().map((source, index) =>
        building
          ? `import.meta.ROLLUP_FILE_URL_${this.emitFile({ type: 'asset', name: `pack-${ARTISTS[index]}.json`, source })}`
          : JSON.stringify(`/pack-${index}.json`),
      );
      return `export default [${urls.join(', ')}];`;
    },
    generateBundle() {
      this.emitFile({ type: 'asset', fileName: DOWNLOAD, source: packDownload(packRecordings()) });
    },
    configureServer(server) {
      server.middlewares.use((request, response, next) => {
        const bundle = /^\/pack-(\d)\.json/.exec(request.url ?? '');
        if (!bundle && request.url !== `/${DOWNLOAD}`) return next();
        response.setHeader('content-type', bundle ? 'application/json' : 'application/zip');
        response.end(bundle ? bundles()[Number(bundle[1])] : packDownload(packRecordings()));
      });
    },
  };
}
