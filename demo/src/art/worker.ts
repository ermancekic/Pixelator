import type { PixelDocument } from '../../../web/core/types';
import { type Recording, apply, blank, frameIndices, replay } from './replay';

export interface ArtRequest {
  key: string;
  url: string;
  steps: number;
  groups: Record<string, string[]>;
}
export interface PaintStep {
  label: string;
  op: string;
  pixels: Uint8Array;
  box: [number, number, number, number];
}
export interface Art {
  key: string;
  width: number;
  height: number;
  /** One raster per frame and layer group; the group "all" is the whole picture. */
  frames: { id: string; ms: number; groups: Record<string, Uint8Array> }[];
  tags: PixelDocument['tags'];
  tileset?: PixelDocument['tileset'];
  steps: PaintStep[];
  stats: { batches: number; operations: number };
}

function changedBox(before: Uint8Array, after: Uint8Array, width: number): PaintStep['box'] | null {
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
function paintSteps(recording: Recording, wanted: number): { doc: PixelDocument; steps: PaintStep[] } {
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

self.onmessage = async (event: MessageEvent<ArtRequest>) => {
  const { key, url, steps: wanted, groups } = event.data;
  try {
    const recording = (await (await fetch(url)).json()) as Recording;
    const { doc, steps } = wanted ? paintSteps(recording, wanted) : { doc: replay(recording), steps: [] };
    const art: Art = {
      key,
      width: doc.width,
      height: doc.height,
      tags: doc.tags,
      tileset: doc.tileset,
      steps,
      frames: doc.frames.map(frame => ({
        id: frame.id,
        ms: frame.durationMs,
        groups: Object.fromEntries(
          [['all', undefined] as const, ...Object.entries(groups)].map(([name, layers]) => [
            name,
            frameIndices(doc, frame, layers),
          ]),
        ),
      })),
      stats: {
        batches: recording.batches.length,
        operations: recording.batches.reduce((sum, batch) => sum + batch.ops.length, 0),
      },
    };
    self.postMessage(
      { art },
      {
        transfer: [
          ...art.frames.flatMap(frame => Object.values(frame.groups).map(raster => raster.buffer as ArrayBuffer)),
          ...steps.map(step => step.pixels.buffer as ArrayBuffer),
        ],
      },
    );
  } catch (error) {
    self.postMessage({ key, error: String(error) });
  }
};
