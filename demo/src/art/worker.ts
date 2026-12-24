import type { PixelDocument } from '../../../web/core/types';
import { type Recording, frameIndices, replay } from './replay';
import { type PaintStep, paintSteps } from './steps';

export interface ArtRequest {
  key: string;
  url: string;
  steps: number;
  groups: Record<string, string[]>;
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
