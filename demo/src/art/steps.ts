import type { PixelDocument } from '../../../web/core/types';
import { type Recording, apply, blank, frameIndices } from './replay';

/** The picture after a few operations, and the box they changed. */
export interface PaintStep {
  label: string;
  op: string;
  pixels: Uint8Array;
  box: [number, number, number, number];
}

/** The box around the pixels that differ, or null if none does. */
export function changedBox(before: Uint8Array, after: Uint8Array, width: number): PaintStep['box'] | null {
  let x0 = width;
  let y0 = Infinity;
  let x1 = -1;
  let y1 = -1;
  for (let i = 0; i < after.length; i++)
    if (before[i] !== after[i]) {
      const x = i % width;
      const y = (i - x) / width;
      if (x < x0) x0 = x;
      if (x > x1) x1 = x;
      if (y < y0) y0 = y;
      if (y > y1) y1 = y;
    }
  return x1 < 0 ? null : [x0, y0, x1 - x0 + 1, y1 - y0 + 1];
}

/** Replays a recording in about `wanted` stages and keeps the first frame after each one that changed it. */
export function paintSteps(recording: Recording, wanted: number): { doc: PixelDocument; steps: PaintStep[] } {
  let doc = blank(recording);
  let before = frameIndices(doc, doc.frames[0]);
  const steps: PaintStep[] = [];
  const total = recording.batches.reduce((sum, batch) => sum + batch.ops.length, 0);
  const size = Math.max(1, Math.ceil(total / wanted));
  for (const batch of recording.batches)
    for (let at = 0; at < batch.ops.length; at += size) {
      const part = batch.ops.slice(at, at + size);
      doc = apply(doc, batch, part);
      const pixels = frameIndices(doc, doc.frames[0]);
      const box = pixels.length === before.length ? changedBox(before, pixels, doc.width) : null;
      if (box) steps.push({ label: batch.label, op: part[0].op, pixels, box });
      before = pixels;
    }
  return { doc, steps };
}
