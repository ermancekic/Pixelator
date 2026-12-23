import { DEFAULT_FRAME_MS, MAX_FRAMES, MAX_LAYERS } from '../limits.js';
import type { AnimationTag, Operation } from '../types.js';
import { duration, DURATION_MESSAGE, identifier, integer, label, requireValue } from './checks.js';
import { normalizeTag } from './document.js';
import type { Edit } from './edit.js';
import { assertTags } from './validate.js';

type Structure<K extends Operation['op']> = Extract<Operation, { op: K }>;

/** Pixelorama's rule: a frame inserted inside a tag or directly after its last frame extends it; earlier frames shift it. */
export function insertFrameIntoTags(tags: AnimationTag[], index: number): AnimationTag[] {
  return tags.map(tag =>
    index > tag.from && index <= tag.to + 1
      ? { ...tag, to: tag.to + 1 }
      : index <= tag.from
        ? { ...tag, from: tag.from + 1, to: tag.to + 1 }
        : tag,
  );
}

function newFrameId(edit: Edit, id: unknown): string {
  requireValue(identifier(id), 'INVALID_FRAME_ID', 'New frame needs a valid ID.');
  requireValue(
    edit.doc.frames.length < MAX_FRAMES && !edit.doc.frames.some(frame => frame.id === id),
    'INVALID_FRAMES',
    'Frame limit exceeded or ID already exists.',
  );
  return id;
}
function insertionIndex(edit: Edit, value: unknown, fallback: number): number {
  const index = value === undefined ? fallback : value;
  const { length } = edit.doc.frames;
  requireValue(
    integer(index) && index >= 0 && index <= length,
    'INVALID_FRAMES',
    `Frame index must be in 0..${length}.`,
  );
  return index;
}

function addFrame(edit: Edit, operation: Structure<'add_frame'>): void {
  edit.requireFrameChanges();
  const id = newFrameId(edit, operation.id);
  const index = insertionIndex(edit, operation.index, edit.doc.frames.length);
  const { durationMs = DEFAULT_FRAME_MS } = operation;
  requireValue(duration(durationMs), 'INVALID_DURATION', DURATION_MESSAGE);
  const cels = Object.fromEntries(edit.doc.layers.map(layer => [layer.id, edit.blank()]));
  edit.addFrame(index, { id, durationMs, cels });
  edit.doc.tags = insertFrameIntoTags(edit.doc.tags, index);
}

function duplicateFrame(edit: Edit, operation: Structure<'duplicate_frame'>): void {
  edit.requireFrameChanges();
  const source = edit.frame(operation.frameId, { write: false });
  const id = newFrameId(edit, operation.id);
  const index = insertionIndex(edit, operation.index, edit.doc.frames.indexOf(source) + 1);
  const cels = Object.fromEntries(
    Object.entries(source.cels).map(([layerId, pixels]) => [layerId, edit.snapshot(pixels)]),
  );
  edit.addFrame(index, { id, durationMs: source.durationMs, cels });
  edit.doc.tags = insertFrameIntoTags(edit.doc.tags, index);
}

function setTags(edit: Edit, operation: Structure<'set_tags'>): void {
  edit.requireFrameChanges();
  assertTags(operation.tags, edit.doc.frames.length);
  edit.doc.tags = operation.tags.map(normalizeTag);
}

function addLayer(edit: Edit, { id, name }: Structure<'add_layer'>): void {
  edit.requireLayerChanges();
  requireValue(identifier(id) && label(name), 'INVALID_LAYER', 'New layer needs a valid ID and name.');
  requireValue(
    edit.doc.layers.length < MAX_LAYERS && !edit.doc.layers.some(layer => layer.id === id),
    'INVALID_LAYERS',
    'Layer limit exceeded or ID already exists.',
  );
  edit.addLayer({ id, name, visible: true, locked: false });
}

function reorderLayers(edit: Edit, { layerIds }: Structure<'reorder_layers'>): void {
  edit.requireLayerChanges();
  const { layers } = edit.doc;
  requireValue(
    Array.isArray(layerIds) &&
      layerIds.length === layers.length &&
      new Set(layerIds).size === layers.length &&
      layerIds.every(id => layers.some(layer => layer.id === id)),
    'INVALID_LAYERS',
    'Reorder must contain every layer exactly once.',
  );
  edit.doc.layers = layerIds.map(id => layers.find(layer => layer.id === id)!);
}

/** Applies a structure operation the demo's recordings use; the service alone applies the others. */
export function restructure(edit: Edit, operation: Operation): void {
  switch (operation.op) {
    case 'add_frame':
      return addFrame(edit, operation);
    case 'duplicate_frame':
      return duplicateFrame(edit, operation);
    case 'set_tags':
      return setTags(edit, operation);
    case 'add_layer':
      return addLayer(edit, operation);
    case 'reorder_layers':
      return reorderLayers(edit, operation);
    default:
      requireValue(false, 'UNKNOWN_OPERATION', `Unknown operation: ${operation.op}.`);
  }
}
