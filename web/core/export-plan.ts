import { assertDocument, composite, getFrame } from './engine.js';
import { AppError } from './errors.js';
import { gifFrameIds, sheetRaster } from './export-layout.js';
import { writePalette } from './palette-formats.js';
import type { PaletteFormat } from './palette-formats.js';
import { godotTileset, tiledTileset, tiledTilesetXml, tilesetLayout, tilesetRgba } from './tileset-formats.js';
import type { PixelDocument } from './types.js';

// What the export window lists and previews before a download. The service plans the same files in
// crates/render/src/export_plan.rs and writes them, so names, order and shown contents must match.

/** The download route's format value. Each key names one kind of file with a fixed extension. */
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
  | 'tres'
  | 'aseprite';
/** What an export produces; one format can write several files. */
export type ExportFormat = 'png' | 'sheet' | 'gif' | 'unity' | 'godot' | 'tileset' | 'palette' | 'aseprite' | 'project';
export type TilesetTarget = 'tsx' | 'tsj' | 'tres' | 'unity';
/** Options of the download route, in the order its links list them. */
export interface ExportOptions {
  frameId?: string;
  tag?: string;
  columns?: number;
  scale?: number;
  extrude?: number;
  spacing?: number;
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
export interface ExportSubject {
  asset: { id: string; name: string };
  revision: { id: string; document: PixelDocument };
}
/** RGBA at 1× and the scale it is written at; tiles counts the tiles of a tileset image. */
export interface ImageContent {
  kind: 'image';
  width: number;
  height: number;
  rgba: Uint8Array;
  scale: number;
  tiles?: number;
}
/** Frames in playback order. loop follows the tag. */
export interface GifContent {
  kind: 'gif';
  width: number;
  height: number;
  scale: number;
  loop: boolean;
  frames: { frameId: string; durationMs: number }[];
}
/** The window shows data as JSON and text as is; a listed file has only its name here. */
export type ExportContent =
  ImageContent | GifContent | { kind: 'data'; value: unknown } | { kind: 'text'; text: string } | { kind: 'listed' };
export interface ExportFile {
  key: ExportKey;
  name: string;
  /** Written at 1× whatever scale was asked (Unity and Godot textures, Aseprite files), so its link drops scale. */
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
  aseprite: 'aseprite',
};
const LINK_OPTIONS = ['frameId', 'tag', 'columns', 'scale', 'extrude', 'spacing'] as const;

/** The files one export writes, in writing order; descriptions name the image they describe as it is named here. */
export function planExport({ asset, revision }: ExportSubject, request: ExportRequest): ExportFile[] {
  const { document } = revision;
  const base = asset.name.replace(/[^a-zA-Z0-9_-]+/g, '_').slice(0, 80) || 'asset';
  const scale = request.scale ?? 1;
  const file = (key: ExportKey, content: () => ExportContent, unscaled = false): ExportFile => ({
    key,
    name: `${base}.${EXTENSIONS[key]}`,
    ...(unscaled ? { unscaled: true as const } : {}),
    content,
  });
  const listed = (key: ExportKey) => file(key, () => ({ kind: 'listed' }));
  const text = (key: ExportKey, write: () => string) => file(key, () => ({ kind: 'text', text: write() }));
  const frameImage = (frameId: string | undefined, at: number): ImageContent => ({
    kind: 'image',
    width: document.width,
    height: document.height,
    rgba: composite(document, frameId),
    scale: at,
  });
  const sheetImage = (at: number): ImageContent => ({ kind: 'image', ...sheetRaster(document, request), scale: at });
  const tilesetFiles = (targets: TilesetTarget[]): ExportFile[] => {
    // Reading the tile grid here makes an asset without one fail before any file is named.
    const layout = tilesetLayout(document, request);
    const image = file('tileset', () => ({
      kind: 'image',
      width: layout.imageWidth,
      height: layout.imageHeight,
      rgba: tilesetRgba(document, layout),
      scale: 1,
      tiles: layout.tileCount,
    }));
    const describe = {
      tsj: () => file('tsj', () => ({ kind: 'data', value: tiledTileset(document, asset.name, image.name, layout) })),
      tsx: () => text('tsx', () => tiledTilesetXml(document, asset.name, image.name, layout)),
      tres: () => text('tres', () => godotTileset(document, image.name, layout)),
      unity: () => listed('unity'),
    };
    return [image, ...targets.map(target => describe[target]())];
  };
  switch (request.format) {
    case 'png':
      return [file('png', () => frameImage(request.frameId, scale))];
    case 'gif':
      return [file('gif', () => gifContent(document, request.tag, scale))];
    case 'sheet': {
      const image = file('sheet', () => sheetImage(scale));
      return request.sheetJson === false ? [image] : [image, listed('sheet-json')];
    }
    case 'unity':
      if (document.tileset) return tilesetFiles(['unity']);
      // The texture comes along at 1×, so the manifest and its image always match.
      return [
        document.frames.length > 1
          ? file('sheet', () => sheetImage(1), true)
          : file('png', () => frameImage(undefined, 1), true),
        listed('unity'),
      ];
    case 'godot':
      return document.tileset ? tilesetFiles(['tres']) : [file('sheet', () => sheetImage(1), true), listed('tres')];
    case 'tileset':
      return tilesetFiles(request.targets ?? []);
    case 'palette': {
      const format = request.palette ?? 'gpl';
      return [text(format, () => writePalette(document.palette, format, asset.name))];
    }
    case 'aseprite':
      return [file('aseprite', () => ({ kind: 'listed' }), true)];
    default:
      return [listed('json')];
  }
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
    scale,
    loop: tag?.loop ?? true,
    frames: gifFrameIds(document, tagName).map(id => ({ frameId: id, durationMs: getFrame(document, id).durationMs })),
  };
}
