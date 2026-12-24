import { compositeIndices, createDocument, previewOperations } from '../../../web/core/engine';
import type { EditScope, Operation, PixelDocument, PixelFrame } from '../../../web/core/types';
import { HARBOR, HARBOR_NAMES, HARBOR_RAMPS } from '../world/palette';
import { PALETTE, PALETTE_NAMES, RAMPS } from './palette';

/** The project palettes recordings were drawn with. */
const PALETTES = {
  paint: { palette: PALETTE, paletteNames: PALETTE_NAMES, ramps: RAMPS },
  harbor: { palette: HARBOR, paletteNames: HARBOR_NAMES, ramps: HARBOR_RAMPS },
};

/** One recorded apply_operations call. */
export interface Batch {
  label: string;
  rev?: string;
  scope?: Partial<EditScope>;
  ops: Operation[];
}

/** Everything an agent sent over MCP to draw one asset, in order. */
export interface Recording {
  key: string;
  /** The project it belongs to; the game's by default. */
  palette?: keyof typeof PALETTES;
  create: {
    type: string;
    width: number;
    height: number;
    layers?: { id: string; name: string }[];
    frames?: { id: string; durationMs?: number }[];
    animationTags?: {
      name: string;
      from: number;
      to: number;
      direction?: 'forward' | 'reverse' | 'pingpong';
      loop?: boolean;
    }[];
    tileWidth?: number;
    tileHeight?: number;
  };
  batches: Batch[];
  /** checksum() of the revision the service returned at the end. */
  checksum?: string;
}

/** The empty canvas that create_asset made. */
export function blank({ create, palette = 'paint' }: Recording): PixelDocument {
  return createDocument({
    width: create.width,
    height: create.height,
    ...PALETTES[palette],
    maxColors: 32,
    paletteLocked: true,
    layers: create.layers,
    frames: create.frames,
    tags: create.animationTags,
    ...(create.tileWidth && create.tileHeight
      ? { tileSize: { width: create.tileWidth, height: create.tileHeight } }
      : {}),
  });
}

/** Applies operations of a batch the way the service did, with the engine the editor uses. */
export function apply(doc: PixelDocument, batch: Batch, operations: Operation[] = batch.ops): PixelDocument {
  const full = !batch.scope?.rect && !batch.scope?.mask && !batch.scope?.frameIds && !batch.scope?.layerIds;
  return previewOperations(doc, operations, {
    layerIds: doc.layers.map(layer => layer.id),
    ...(full ? { allowLayerChanges: true, allowFrameChanges: true } : {}),
    ...batch.scope,
  });
}

export const replay = (recording: Recording): PixelDocument =>
  recording.batches.reduce((doc, batch) => apply(doc, batch), blank(recording));

/** Fingerprint of every frame's visible pixels, comparable with what the MCP service stored. */
export function checksum(doc: PixelDocument): string {
  let hash = 0x811c9dc5;
  for (const frame of doc.frames)
    for (const index of compositeIndices(doc, frame)) hash = Math.imul(hash ^ index, 0x01000193) >>> 0;
  return hash.toString(16).padStart(8, '0');
}

/** Palette indices of one frame, all layers or only the given ones. */
export function frameIndices(doc: PixelDocument, frame: PixelFrame, layers?: string[]): Uint8Array {
  return compositeIndices(
    layers ? { ...doc, layers: doc.layers.filter(layer => layers.includes(layer.id)) } : doc,
    frame,
  );
}
