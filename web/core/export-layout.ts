import { assertDocument, renderUnchecked } from './engine.js';
import { AppError } from './errors.js';
import type { PixelDocument } from './types.js';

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

/** The frames of a tag, or all of them, row by row in one image at native size. */
export function sheetRaster(
  document: PixelDocument,
  { tag, columns }: { tag?: string; columns?: number } = {},
): { rgba: Uint8Array; width: number; height: number } {
  const ids = framesFor(document, tag);
  const perRow = Math.max(1, Math.min(columns ?? ids.length, ids.length));
  if (!Number.isInteger(perRow))
    throw new AppError('INVALID_LAYOUT', 'Columns and spacing must be valid whole numbers.');
  assertDocument(document);
  const width = perRow * document.width;
  const height = Math.ceil(ids.length / perRow) * document.height;
  const rgba = new Uint8Array(width * height * 4);
  const bytes = document.width * 4;
  ids.forEach((id, index) => {
    const frame = renderUnchecked(
      document,
      document.frames.find(item => item.id === id)!,
    );
    const left = (index % perRow) * bytes;
    const top = Math.floor(index / perRow) * document.height;
    for (let y = 0; y < document.height; y++)
      rgba.set(frame.subarray(y * bytes, (y + 1) * bytes), (top + y) * width * 4 + left);
  });
  return { rgba, width, height };
}
