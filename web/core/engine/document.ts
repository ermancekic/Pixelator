import { DEFAULT_FRAME_MS, MAX_FRAMES, MAX_LAYERS } from '../limits.js';
import type { AnimationTag, AnimationTagInput, ColorRamp, PixelDocument, PixelFrame } from '../types.js';
import { requireValue } from './checks.js';
import { assertDocument, assertSize, assertTags } from './validate.js';

export const normalizeTag = (tag: AnimationTagInput): AnimationTag => ({
  name: tag.name,
  from: tag.from,
  to: tag.to,
  direction: tag.direction ?? 'forward',
  loop: tag.loop ?? true,
});

export function createDocument(input: {
  width: number;
  height: number;
  palette: string[];
  maxColors?: number;
  paletteLocked?: boolean;
  paletteNames?: string[];
  ramps?: ColorRamp[];
  layers?: { id: string; name: string }[];
  frames?: { id: string; durationMs?: number }[];
  tags?: AnimationTagInput[];
  tileSize?: { width: number; height: number };
}): PixelDocument {
  const {
    width,
    height,
    palette,
    paletteNames,
    ramps,
    layers = [{ id: 'base', name: 'Base' }],
    frames = [{ id: 'frame-1' }],
    tags = [],
    tileSize,
  } = input;
  // Size and counts are checked before any raster is allocated, everything else on the finished document.
  assertSize(width, height);
  requireValue(layers.length >= 1 && layers.length <= MAX_LAYERS, 'INVALID_LAYERS', 'Invalid layer list.');
  requireValue(
    frames.length >= 1 && frames.length <= MAX_FRAMES,
    'INVALID_FRAMES',
    `Documents need 1..${MAX_FRAMES} frame objects.`,
  );
  assertTags(tags, frames.length);
  const doc: PixelDocument = {
    schemaVersion: 2,
    width,
    height,
    palette: [...palette],
    maxColors: input.maxColors ?? palette.length - 1,
    paletteLocked: input.paletteLocked ?? false,
    // A shorter name list is padded, so a caller may name only the first colors.
    ...(paletteNames?.some(Boolean)
      ? {
          paletteNames:
            paletteNames.length < palette.length
              ? palette.map((_, index) => paletteNames[index] ?? '')
              : [...paletteNames],
        }
      : {}),
    ...(ramps?.length ? { ramps: ramps.map(ramp => ({ name: ramp.name, indices: [...ramp.indices] })) } : {}),
    layers: layers.map(layer => ({ id: layer.id, name: layer.name, visible: true, locked: false })),
    frames: frames.map(frame => ({
      id: frame.id,
      durationMs: frame.durationMs ?? DEFAULT_FRAME_MS,
      cels: Object.fromEntries(layers.map(layer => [layer.id, new Array(width * height).fill(0)])),
    })),
    tags: tags.map(normalizeTag),
    pivot: { x: width / 2, y: height / 2 },
    ...(tileSize
      ? {
          tileset: {
            tileWidth: tileSize.width,
            tileHeight: tileSize.height,
            terrainMode: 'mixed' as const,
            terrains: [],
            tiles: [],
          },
        }
      : {}),
  };
  assertDocument(doc);
  return doc;
}

/** The requested frame, or the first frame when no ID is given. */
export function getFrame(doc: PixelDocument, frameId?: string): PixelFrame {
  const frame = frameId === undefined ? doc.frames[0] : doc.frames.find(item => item.id === frameId);
  requireValue(frame, 'UNKNOWN_FRAME', `Unknown frame: ${frameId}.`);
  return frame;
}

/** Palette indices of one layer, or of the visible composite when no layer is given. */
export function readIndices(doc: PixelDocument, layerId?: string, frameId?: string): ArrayLike<number> {
  assertDocument(doc);
  const frame = getFrame(doc, frameId);
  if (layerId === undefined) return compositeIndices(doc, frame);
  requireValue(
    doc.layers.some(item => item.id === layerId),
    'UNKNOWN_LAYER',
    `Unknown layer: ${layerId}.`,
  );
  return frame.cels[layerId];
}

export function compositeIndices(doc: PixelDocument, frame: PixelFrame): Uint8Array {
  const result = new Uint8Array(doc.width * doc.height);
  for (const layer of doc.layers) {
    if (!layer.visible) continue;
    const pixels = frame.cels[layer.id];
    for (let i = 0; i < pixels.length; i++) {
      if (pixels[i] !== 0) result[i] = pixels[i];
    }
  }
  return result;
}

/** One frame as RGBA. The caller has checked the document. */
export function renderUnchecked(doc: PixelDocument, frame: PixelFrame): Uint8Array {
  const result = new Uint8Array(doc.width * doc.height * 4);
  const pixels = new Uint32Array(result.buffer);
  const paletteBytes = new Uint8Array(doc.palette.length * 4);
  for (let i = 1; i < doc.palette.length; i++) paletteBytes.set([...rgbOf(doc.palette[i]), 255], i * 4);
  const palette = new Uint32Array(paletteBytes.buffer);
  const indices = compositeIndices(doc, frame);
  for (let i = 0; i < indices.length; i++) {
    if (indices[i] !== 0) pixels[i] = palette[indices[i]];
  }
  return result;
}

export function composite(doc: PixelDocument, frameId?: string): Uint8Array {
  assertDocument(doc);
  return renderUnchecked(doc, getFrame(doc, frameId));
}

const rgbOf = (hex: string) => [
  parseInt(hex.slice(1, 3), 16),
  parseInt(hex.slice(3, 5), 16),
  parseInt(hex.slice(5, 7), 16),
];
/** Index of the opaque palette color closest to hex, weighted for perceived brightness; never the transparent index 0. */
export function nearestColor(hex: string, palette: string[]): number {
  const [r, g, b] = rgbOf(hex);
  let best = 1;
  let distance = Infinity;
  for (let i = 1; i < palette.length; i++) {
    const [pr, pg, pb] = rgbOf(palette[i]);
    const d = 2 * (pr - r) ** 2 + 4 * (pg - g) ** 2 + 3 * (pb - b) ** 2;
    if (d < distance) {
      distance = d;
      best = i;
    }
  }
  return best;
}
