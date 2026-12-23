import { assertDocument, composite, compositeIndices, getFrame } from './engine.js';
import { AppError } from './errors.js';
import { framesFor, gifFrameIds, sheetLayout, sheetRaster } from './export-layout.js';
import type { SheetLayout } from './export-layout.js';
import { writePalette } from './palette-formats.js';
import type { PaletteFormat } from './palette-formats.js';
import {
  godotTileset,
  tiledTileset,
  tiledTilesetXml,
  tilesetLayout,
  tilesetRgba,
  unityTilesetManifest,
} from './tileset-formats.js';
import type { AnimationTag, PixelDocument } from './types.js';

// Which files an export writes, what each one is called and what it contains. export_asset writes the files, the
// download route serves one of them and the export window lists and previews them, so all three read this plan.
// Browser-safe: export-encode.ts turns image and GIF contents into bytes on the server.

/** The download route's format value. Each key names one kind of file with a fixed extension and MIME type. */
export type ExportKey =
  | 'png'
  | 'json'
  | 'unity'
  | 'sheet'
  | 'sheet-json'
  | 'gif'
  | 'gpl'
  | 'hex'
  | 'pal'
  | 'tileset'
  | 'tsj'
  | 'tsx'
  | 'tres';
/** What an export produces; one format can write several files. */
export type ExportFormat = 'png' | 'sheet' | 'gif' | 'unity' | 'tileset' | 'palette' | 'project';
export type TilesetTarget = 'tsx' | 'tsj' | 'tres' | 'unity';
/** Options of the download route, in the order its links list them. */
export interface ExportOptions {
  frameId?: string;
  tag?: string;
  columns?: number;
  scale?: number;
  extrude?: number;
  spacing?: number;
  pixelsPerUnit?: number;
}
export interface ExportRequest extends ExportOptions {
  format: ExportFormat;
  /** sheet: add the Aseprite JSON (default true). */
  sheetJson?: boolean;
  /** tileset: description files next to the image, in this order. */
  targets?: TilesetTarget[];
  /** palette: the file format (default gpl). */
  palette?: PaletteFormat;
}
/**
 * download (default): the asset name, as the browser saves it. exports: plus asset and revision IDs and the tag, so
 * revisions sit side by side. folder: plus the tag, stable so the next export replaces the files. fileName replaces all of it.
 */
export interface ExportNaming {
  place?: 'download' | 'exports' | 'folder';
  fileName?: string;
}
export interface ExportSubject {
  asset: { id: string; name: string };
  revision: { id: string; document: PixelDocument };
}
/** RGBA at 1× and the scale to write it at; tiles counts the tiles of a tileset image. */
export interface ImageContent {
  kind: 'image';
  width: number;
  height: number;
  rgba: Uint8Array;
  scale: number;
  tiles?: number;
}
/** Frames in playback order; indices reads a frame's 1× raster only when the GIF is encoded. loop follows the tag. */
export interface GifContent {
  kind: 'gif';
  width: number;
  height: number;
  palette: string[];
  scale: number;
  loop: boolean;
  frames: { frameId: string; durationMs: number; indices: () => ArrayLike<number> }[];
}
/** Callers serialize data as JSON and write text as is; project stands for the asset's project file, which the store supplies. */
export type ExportContent =
  ImageContent | GifContent | { kind: 'data'; value: unknown } | { kind: 'text'; text: string } | { kind: 'project' };
export interface ExportFile {
  key: ExportKey;
  name: string;
  mime: string;
  /** Written at 1× whatever scale was asked (Unity textures), so its link drops scale. */
  unscaled?: true;
  /** Renders the file. Frame and tag options are checked here; the tile grid is checked while planning. */
  content(): ExportContent;
}

const EXTENSIONS: Record<ExportKey, string> = {
  png: 'png',
  json: 'pixelator.json',
  unity: 'unity.json',
  sheet: 'sheet.png',
  'sheet-json': 'sheet.json',
  gif: 'gif',
  gpl: 'gpl',
  hex: 'hex',
  pal: 'pal',
  tileset: 'tileset.png',
  tsj: 'tsj',
  tsx: 'tsx',
  tres: 'tres',
};
const JSON_TYPE = 'application/json';
const TEXT_TYPE = 'text/plain; charset=utf-8';
const MIME_TYPES: Record<ExportKey, string> = {
  png: 'image/png',
  json: JSON_TYPE,
  unity: JSON_TYPE,
  sheet: 'image/png',
  'sheet-json': JSON_TYPE,
  gif: 'image/gif',
  gpl: TEXT_TYPE,
  hex: TEXT_TYPE,
  pal: TEXT_TYPE,
  tileset: 'image/png',
  tsj: JSON_TYPE,
  tsx: 'application/xml; charset=utf-8',
  tres: TEXT_TYPE,
};
/** The smallest export that contains each file, so the download route can plan one file on its own. */
const FILE_SOURCES: Record<ExportKey, Omit<ExportRequest, keyof ExportOptions>> = {
  png: { format: 'png' },
  json: { format: 'project' },
  unity: { format: 'unity' },
  sheet: { format: 'sheet' },
  'sheet-json': { format: 'sheet' },
  gif: { format: 'gif' },
  gpl: { format: 'palette', palette: 'gpl' },
  hex: { format: 'palette', palette: 'hex' },
  pal: { format: 'palette', palette: 'pal' },
  tileset: { format: 'tileset' },
  tsj: { format: 'tileset', targets: ['tsj'] },
  tsx: { format: 'tileset', targets: ['tsx'] },
  tres: { format: 'tileset', targets: ['tres'] },
};
const LINK_OPTIONS = ['frameId', 'tag', 'columns', 'scale', 'extrude', 'spacing', 'pixelsPerUnit'] as const;

const safe = (text: string, length: number) => text.replace(/[^a-zA-Z0-9_-]+/g, '_').slice(0, length);
function stem(
  { asset, revision }: ExportSubject,
  tag: string | undefined,
  { place = 'download', fileName }: ExportNaming,
): string {
  if (fileName !== undefined) return fileName;
  const name = safe(asset.name, 80) || 'asset';
  if (place === 'download') return name;
  return `${name}${place === 'exports' ? `-${asset.id.slice(-8)}-${revision.id.slice(-8)}` : ''}${tag ? `-${safe(tag, 40)}` : ''}`;
}

/** The files one export writes, in writing order; descriptions name the image they describe as it is named here. */
export function planExport(subject: ExportSubject, request: ExportRequest, naming: ExportNaming = {}): ExportFile[] {
  const {
    asset,
    revision: { id: revisionId, document },
  } = subject;
  const base = stem(subject, request.tag, naming);
  const scale = request.scale ?? 1;
  const file = (key: ExportKey, content: () => ExportContent, unscaled = false): ExportFile => ({
    key,
    name: `${base}.${EXTENSIONS[key]}`,
    mime: MIME_TYPES[key],
    ...(unscaled ? { unscaled: true as const } : {}),
    content,
  });
  const data = (value: unknown): ExportContent => ({ kind: 'data', value });
  const text = (value: string): ExportContent => ({ kind: 'text', text: value });
  const frames = () => framesFor(document, request.tag);
  const sheet = () => sheetLayout(document, { frameIds: frames(), columns: request.columns });
  const frameImage = (frameId: string | undefined, at: number): ImageContent => ({
    kind: 'image',
    width: document.width,
    height: document.height,
    rgba: composite(document, frameId),
    scale: at,
  });
  const sheetImage = (at: number): ImageContent => {
    const { rgba, width, height } = sheetRaster(document, { frameIds: frames(), columns: request.columns });
    return { kind: 'image', width, height, rgba, scale: at };
  };
  const tilesetFiles = (targets: TilesetTarget[]): ExportFile[] => {
    const options = { extrude: request.extrude, spacing: request.spacing };
    // Reading the tile grid here makes an asset without one fail before any file is named.
    const layout = tilesetLayout(document, options);
    const image = file('tileset', () => ({
      kind: 'image',
      width: layout.imageWidth,
      height: layout.imageHeight,
      rgba: tilesetRgba(document, options, layout).rgba,
      scale: 1,
      tiles: layout.tileCount,
    }));
    return [
      image,
      ...targets.map(target =>
        target === 'tsj'
          ? file('tsj', () => data(tiledTileset(document, asset.name, image.name, layout)))
          : target === 'tsx'
            ? file('tsx', () => text(tiledTilesetXml(document, asset.name, image.name, layout)))
            : target === 'tres'
              ? file('tres', () => text(godotTileset(document, image.name, layout)))
              : file('unity', () =>
                  data(
                    unityTilesetManifest(
                      asset.id,
                      revisionId,
                      asset.name,
                      document,
                      image.name,
                      layout,
                      request.pixelsPerUnit,
                    ),
                  ),
                ),
      ),
    ];
  };
  switch (request.format) {
    case 'png':
      return [file('png', () => frameImage(request.frameId, scale))];
    case 'gif':
      return [file('gif', () => gifContent(document, request.tag, scale))];
    case 'sheet': {
      const image = file('sheet', () => sheetImage(scale));
      return request.sheetJson === false
        ? [image]
        : [image, file('sheet-json', () => data(sheetManifest(asset.name, image.name, document, sheet(), scale)))];
    }
    case 'unity': {
      if (document.tileset) return tilesetFiles(['unity']);
      // The texture comes along at 1×, so the manifest and its image always match.
      if (document.frames.length > 1) {
        const texture = file('sheet', () => sheetImage(1), true);
        return [
          texture,
          file('unity', () =>
            data(
              unitySheetManifest(
                asset.id,
                revisionId,
                asset.name,
                document,
                { image: texture.name, layout: sheet() },
                request.pixelsPerUnit,
              ),
            ),
          ),
        ];
      }
      return [
        file('png', () => frameImage(undefined, 1), true),
        file('unity', () => data(unityManifest(asset.id, revisionId, asset.name, document, request.pixelsPerUnit))),
      ];
    }
    case 'tileset':
      return tilesetFiles(request.targets ?? []);
    case 'palette': {
      const key = request.palette ?? 'gpl';
      return [file(key, () => text(writePalette(document.palette, key, asset.name)))];
    }
    default:
      return [file('json', () => ({ kind: 'project' }))];
  }
}

/** The one file the download route serves under a key, named as the browser saves it. */
export function exportFile(subject: ExportSubject, key: ExportKey, options: ExportOptions = {}): ExportFile {
  return planExport(subject, { ...options, ...FILE_SOURCES[key] }).find(file => file.key === key)!;
}

/** The download route for one file: its key, then the given options in route order without empty ones; unscaled files drop scale, so the link serves what was written. */
export function exportUrl(
  { asset, revision }: ExportSubject,
  file: Pick<ExportFile, 'key' | 'unscaled'>,
  options: ExportOptions = {},
): string {
  const query = new URLSearchParams({ format: file.key, revisionId: revision.id, assetName: asset.name });
  for (const option of LINK_OPTIONS) {
    const value = options[option];
    if (value !== undefined && value !== '' && !(option === 'scale' && file.unscaled))
      query.append(option, String(value));
  }
  return `/api/assets/${asset.id}/export?${query}`;
}

/** The GIF encoder rounds to hundredths of a second and clamps short frames to 20 ms. */
export const gifDelayMs = (durationMs: number) => Math.max(2, Math.round(durationMs / 10)) * 10;

export function gifScaleFits(doc: PixelDocument, scale: number): boolean {
  return doc.width >= 1 && doc.height >= 1 && Math.max(doc.width, doc.height) * scale <= 65535;
}

/** All frames or one tag in its playback direction; a tag's loop flag decides whether the GIF loops. */
function gifContent(document: PixelDocument, tagName: string | undefined, scale: number): GifContent {
  if (!Number.isInteger(scale) || scale < 1 || scale > 16)
    throw new AppError('RENDER_SIZE', 'GIF zoom must be a whole number from 1 to 16.');
  if (!gifScaleFits(document, scale))
    throw new AppError('RENDER_SIZE', 'Scaled GIF dimensions must be between 1 and 65535 pixels.');
  assertDocument(document);
  const tag = tagName === undefined ? undefined : document.tags.find(item => item.name === tagName);
  return {
    kind: 'gif',
    width: document.width,
    height: document.height,
    palette: document.palette,
    scale,
    loop: tag?.loop ?? true,
    frames: gifFrameIds(document, tagName).map(id => {
      const frame = getFrame(document, id);
      return { frameId: id, durationMs: frame.durationMs, indices: () => compositeIndices(document, frame) };
    }),
  };
}

/** Tags fully contained in the exported frames, re-indexed to the sheet order. */
function exportedTags(document: PixelDocument, frameIds: string[]): AnimationTag[] {
  return document.tags.flatMap(tag => {
    const ids = document.frames.slice(tag.from, tag.to + 1).map(frame => frame.id);
    const from = frameIds.indexOf(ids[0]);
    return from >= 0 && ids.every((id, offset) => frameIds[from + offset] === id)
      ? [{ ...tag, from, to: from + ids.length - 1 }]
      : [];
  });
}

/** Sheet metadata in Aseprite's JSON array format, which common engine importers read; rectangles address the image rendered at scale. */
function sheetManifest(name: string, image: string, document: PixelDocument, layout: SheetLayout, scale = 1) {
  const frameIds = layout.cells.map(cell => cell.frameId);
  return {
    frames: layout.cells.map(cell => ({
      filename: `${name} ${cell.frameId}`,
      frame: { x: cell.x * scale, y: cell.y * scale, w: cell.width * scale, h: cell.height * scale },
      rotated: false,
      trimmed: false,
      spriteSourceSize: { x: 0, y: 0, w: cell.width * scale, h: cell.height * scale },
      sourceSize: { w: cell.width * scale, h: cell.height * scale },
      duration: cell.durationMs,
    })),
    meta: {
      app: 'https://github.com/ermancekic/Pixelator',
      version: '0.1.0',
      image,
      format: 'RGBA8888',
      size: { w: layout.width * scale, h: layout.height * scale },
      scale: String(scale),
      frameTags: exportedTags(document, frameIds).map(({ name, from, to, direction }) => ({
        name,
        from,
        to,
        direction,
      })),
      layers: document.layers.map(layer => ({ name: layer.name, opacity: 255, blendMode: 'normal' })),
      slices: [],
      pivot: { x: document.pivot.x * scale, y: document.pivot.y * scale },
    },
  };
}

const importer = {
  textureType: 'Sprite',
  filterMode: 'Point',
  textureCompression: 'Uncompressed',
  mipmapEnabled: false,
  alphaIsTransparency: true,
  wrapMode: 'Clamp',
  spriteMeshType: 'FullRect',
};

// A game should use one pixelsPerUnit for sprites and tilesets, usually its tile size; 32 is only the fallback.
const unityBase = (assetId: string, revisionId: string, name: string, doc: PixelDocument, pixelsPerUnit = 32) => ({
  schemaVersion: 1,
  assetId,
  revisionId,
  name,
  width: doc.width,
  height: doc.height,
  pixelsPerUnit,
  pivot: { x: doc.pivot.x / doc.width, y: 1 - doc.pivot.y / doc.height },
  pivotCoordinateSystem: 'normalized, bottom-left origin',
});

/** Manual Unity import settings for a single sprite. */
function unityManifest(assetId: string, revisionId: string, name: string, doc: PixelDocument, pixelsPerUnit?: number) {
  return {
    ...unityBase(assetId, revisionId, name, doc, pixelsPerUnit),
    textureImporter: { ...importer, spriteMode: 'Single' },
  };
}

/** Manual Unity import settings for a sprite sheet: one sprite per frame and one clip per tag. */
function unitySheetManifest(
  assetId: string,
  revisionId: string,
  name: string,
  doc: PixelDocument,
  sheet: { image: string; layout: SheetLayout },
  pixelsPerUnit?: number,
) {
  const base = unityBase(assetId, revisionId, name, doc, pixelsPerUnit);
  const { pivot } = base;
  const { layout } = sheet;
  const frameIds = layout.cells.map(cell => cell.frameId);
  const spriteName = (frameId: string) => `${name}_${frameId}`;
  const clips = doc.tags.length
    ? exportedTags(doc, frameIds)
    : [{ name, from: 0, to: frameIds.length - 1, direction: 'forward' as const, loop: true }];
  return {
    ...base,
    texture: sheet.image,
    textureWidth: layout.width,
    textureHeight: layout.height,
    textureImporter: { ...importer, spriteMode: 'Multiple' },
    rectCoordinateSystem: 'pixels, bottom-left origin',
    sprites: layout.cells.map(cell => ({
      name: spriteName(cell.frameId),
      rect: { x: cell.x, y: layout.height - cell.y - cell.height, width: cell.width, height: cell.height },
      pivot,
    })),
    clips: clips.map(tag => ({
      name: tag.name,
      loop: tag.loop,
      direction: tag.direction,
      frames: layout.cells
        .slice(tag.from, tag.to + 1)
        .map(cell => ({ sprite: spriteName(cell.frameId), durationMs: cell.durationMs })),
    })),
  };
}
