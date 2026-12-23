import { assertDocument, compositeIndices, renderUnchecked } from './engine.js';
import { AppError } from './errors.js';
import type { PixelDocument } from './types.js';

// Layout and pixels of frames in a sheet, shared by the export plan and the inspection images. Browser-safe.
// Onion tints follow Pixelorama's blue (previous) / red (next) mode and fade with distance.
export const ONION_COLORS = {
  before: ['#3060FF', '#7090FF', '#B0C0FF'],
  after: ['#FF4040', '#FF8080', '#FFC0C0'],
} as const;
export const GUTTER_CANDIDATES = ['#FF00FF', '#00FFFF', '#FFFF00', '#00FF00', '#FF8000', '#8000FF'];

/** background (#RRGGBB) fills transparent pixels of inspection renders; the gutter color avoids it as well as the palette. */
export interface SheetOptions {
  frameIds?: string[];
  columns?: number;
  scale?: number;
  gutter?: number;
  onion?: { before?: number; after?: number };
  background?: string;
}

/** The first gutter candidate that is neither a palette color nor the inspection background. */
export function gutterColorFor(palette: string[], background?: string): string {
  const taken = [...palette, ...(background ? [background] : [])].map(color => color.toUpperCase());
  const candidate = GUTTER_CANDIDATES.find(color => !taken.includes(color));
  if (candidate) return candidate;
  let rgb = 0xff00fe;
  while (taken.includes('#' + rgb.toString(16).toUpperCase())) rgb--;
  return '#' + rgb.toString(16).toUpperCase();
}
export interface SheetCell {
  frameId: string;
  column: number;
  row: number;
  x: number;
  y: number;
  width: number;
  height: number;
  durationMs: number;
}
export interface SheetLayout {
  columns: number;
  rows: number;
  gutter: number;
  gutterColor: string | null;
  width: number;
  height: number;
  cells: SheetCell[];
}

/** Positions of the frames in a sheet, in source pixels (before scaling). */
export function sheetLayout(
  document: PixelDocument,
  { frameIds, columns, gutter = 0, background }: SheetOptions = {},
): SheetLayout {
  const ids = frameIds ?? document.frames.map(frame => frame.id);
  if (!ids.length) throw new AppError('INVALID_FRAMES', 'At least one frame is required.');
  const frames = ids.map(id => {
    const frame = document.frames.find(item => item.id === id);
    if (!frame) throw new AppError('UNKNOWN_FRAME', `Frame ${id} does not exist.`);
    return frame;
  });
  const count = Math.max(1, Math.min(columns ?? frames.length, frames.length));
  if (!Number.isInteger(count) || !Number.isInteger(gutter) || gutter < 0 || gutter > 8)
    throw new AppError('INVALID_LAYOUT', 'Columns and spacing must be valid whole numbers.');
  const rows = Math.ceil(frames.length / count);
  const gutterColor = gutter ? gutterColorFor(document.palette, background) : null;
  return {
    columns: count,
    rows,
    gutter,
    gutterColor,
    width: count * document.width + (count - 1) * gutter,
    height: rows * document.height + (rows - 1) * gutter,
    cells: frames.map((frame, index) => {
      const column = index % count;
      const row = Math.floor(index / count);
      return {
        frameId: frame.id,
        column,
        row,
        x: column * (document.width + gutter),
        y: row * (document.height + gutter),
        width: document.width,
        height: document.height,
        durationMs: frame.durationMs,
      };
    }),
  };
}

/** Frames of a tag in timeline order, or all frames. */
export function framesFor(document: PixelDocument, tagName?: string): string[] {
  if (tagName === undefined) return document.frames.map(frame => frame.id);
  const tag = document.tags.find(item => item.name === tagName);
  if (!tag) throw new AppError('UNKNOWN_TAG', `Tag ${tagName} does not exist.`);
  return document.frames.slice(tag.from, tag.to + 1).map(frame => frame.id);
}

/** Frame order of an animated GIF: all frames or one tag, played in the tag's direction. */
export function gifFrameIds(document: PixelDocument, tagName?: string): string[] {
  const tag = tagName === undefined ? undefined : document.tags.find(item => item.name === tagName);
  const ids = framesFor(document, tagName);
  if (tag?.direction === 'reverse') return [...ids].reverse();
  if (tag?.direction === 'pingpong' && ids.length > 2) return [...ids, ...ids.slice(1, -1).reverse()];
  return ids;
}

/** #RRGGBB as opaque RGBA bytes. */
export const rgbaOf = (hex: string) => [
  parseInt(hex.slice(1, 3), 16),
  parseInt(hex.slice(3, 5), 16),
  parseInt(hex.slice(5, 7), 16),
  255,
];

/** Paints an inspection background under transparent pixels, so clients need not guess how to flatten alpha. */
export function fillTransparent(rgba: Uint8Array | Uint8ClampedArray, background?: string) {
  if (!background) return;
  const color = rgbaOf(background);
  for (let i = 0; i < rgba.length; i += 4) if (!rgba[i + 3]) rgba.set(color, i);
}

/** Frames side by side at native size. transform changes a frame's pixels before onion tints; gutters and tints are inspection aids, not asset pixels. */
export function sheetRaster(
  document: PixelDocument,
  options: SheetOptions = {},
  transform?: (rgba: Uint8Array) => void,
): { rgba: Uint8Array; width: number; height: number; layout: SheetLayout } {
  const layout = sheetLayout(document, options);
  const { width, height } = layout;
  assertDocument(document);
  const out = new Uint8Array(width * height * 4);
  if (layout.gutterColor) {
    const color = rgbaOf(layout.gutterColor);
    for (let i = 0; i < out.length; i += 4) out.set(color, i);
    for (const cell of layout.cells)
      for (let y = cell.y; y < cell.y + cell.height; y++)
        out.fill(0, (y * width + cell.x) * 4, (y * width + cell.x + cell.width) * 4);
  }
  const before = Math.min(3, options.onion?.before ?? 0);
  const after = Math.min(3, options.onion?.after ?? 0);
  for (const cell of layout.cells) {
    const index = document.frames.findIndex(frame => frame.id === cell.frameId);
    const rgba = renderUnchecked(document, document.frames[index]);
    transform?.(rgba);
    if (before || after) {
      const ghosts: { frame: number; color: string }[] = [];
      // Nearer frames are drawn last; at equal distance the previous frame wins because the inspected pose continues from it.
      for (let distance = Math.max(before, after); distance >= 1; distance--) {
        if (distance <= after && index + distance < document.frames.length)
          ghosts.push({ frame: index + distance, color: ONION_COLORS.after[distance - 1] });
        if (distance <= before && index - distance >= 0)
          ghosts.push({ frame: index - distance, color: ONION_COLORS.before[distance - 1] });
      }
      const visible = compositeIndices(document, document.frames[index]);
      for (const ghost of ghosts) {
        const mask = compositeIndices(document, document.frames[ghost.frame]);
        const color = rgbaOf(ghost.color);
        for (let i = 0; i < mask.length; i++) if (mask[i] && !visible[i]) rgba.set(color, i * 4);
      }
    }
    fillTransparent(rgba, options.background);
    for (let y = 0; y < document.height; y++)
      out.set(rgba.subarray(y * document.width * 4, (y + 1) * document.width * 4), ((cell.y + y) * width + cell.x) * 4);
  }
  return { rgba: out, width, height, layout };
}
