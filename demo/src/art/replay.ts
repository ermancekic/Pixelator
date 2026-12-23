import { compositeIndices, createDocument, previewOperations } from '../../../web/core/engine';
import type { EditScope, Operation, PixelDocument, PixelFrame } from '../../../web/core/types';
import { PALETTE, PALETTE_NAMES, RAMPS } from './palette';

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
export function blank({ create }: Recording): PixelDocument {
  return createDocument({
    width: create.width,
    height: create.height,
    palette: PALETTE,
    maxColors: 32,
    paletteLocked: true,
    paletteNames: PALETTE_NAMES,
    ramps: RAMPS,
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

const WHOLE = new Set(['autotile', 'tileset', 'tile_properties', 'remove_tileset']);

/** Applies one operation, handing the engine only the frames it touches; long animations replay many times faster. */
export function applyOne(doc: PixelDocument, batch: Batch, operation: Operation): PixelDocument {
  if (
    doc.frames.length === 1 ||
    !('layerId' in operation) ||
    !('frameId' in operation || 'frameIds' in operation || batch.scope?.frameIds) ||
    WHOLE.has(operation.op)
  )
    return apply(doc, batch, [operation]);
  const { frameId, frameIds, sourceFrameId } = operation as {
    frameId?: string;
    frameIds?: string[] | 'all';
    sourceFrameId?: string;
  };
  const targets = frameId
    ? [frameId]
    : Array.isArray(frameIds)
      ? frameIds
      : frameIds === 'all'
        ? batch.scope?.frameIds
        : batch.scope?.frameIds?.length === 1
          ? batch.scope.frameIds
          : undefined;
  if (!targets || targets.length >= doc.frames.length) return apply(doc, batch, [operation]);
  const used = new Set([...targets, ...(sourceFrameId ? [sourceFrameId] : [])]);
  const part = { ...doc, frames: doc.frames.filter(frame => used.has(frame.id)), tags: [] };
  const allowed = batch.scope?.frameIds?.filter(id => used.has(id));
  const edited = new Map(
    apply(part, { ...batch, scope: allowed ? { ...batch.scope, frameIds: allowed } : batch.scope }, [
      operation,
    ]).frames.map(frame => [frame.id, frame]),
  );
  return { ...doc, frames: doc.frames.map(frame => edited.get(frame.id) ?? frame) };
}

export function replay(recording: Recording): PixelDocument {
  let doc = blank(recording);
  for (const batch of recording.batches)
    if (doc.frames.length > 1) for (const operation of batch.ops) doc = applyOne(doc, batch, operation);
    else doc = apply(doc, batch);
  return doc;
}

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
