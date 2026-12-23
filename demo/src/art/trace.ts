import type { Operation } from '../../../web/core/types';
import { type Recording, applyOne, blank, frameIndices } from './replay';

/** The picture after one operation, showing the frame that operation worked on. */
export interface TraceStep {
  batch: number;
  operation: number;
  width: number;
  height: number;
  pixels: Uint8Array;
  box: [number, number, number, number];
}

function frameOf(operation: Operation): string | undefined {
  if (operation.op === 'add_frame' || operation.op === 'duplicate_frame') return operation.id;
  if ('frameId' in operation && operation.op !== 'remove_frame' && operation.frameId) return operation.frameId;
  return 'frameIds' in operation && Array.isArray(operation.frameIds) ? operation.frameIds[0] : undefined;
}

self.onmessage = ({ data: recording }: MessageEvent<Recording>) => {
  let doc = blank(recording);
  let shown = doc.frames[0].id;
  let before = frameIndices(doc, doc.frames[0]);
  let waiting: TraceStep[] = [];
  let sent = performance.now();
  recording.batches.forEach((batch, batchIndex) =>
    batch.ops.forEach((operation, index) => {
      doc = applyOne(doc, batch, operation);
      const id = frameOf(operation) ?? (batch.scope?.frameIds?.length ? batch.scope.frameIds[0] : shown);
      const frame = doc.frames.find(item => item.id === id) ?? doc.frames[0];
      const pixels = frameIndices(doc, frame);
      const width = doc.width;
      let x0 = width;
      let y0 = doc.height;
      let x1 = -1;
      let y1 = -1;
      if (frame.id === shown && before.length === pixels.length)
        for (let i = 0; i < pixels.length; i++)
          if (pixels[i] !== before[i]) {
            const x = i % width;
            const y = (i - x) / width;
            if (x < x0) x0 = x;
            if (x > x1) x1 = x;
            if (y < y0) y0 = y;
            if (y > y1) y1 = y;
          }
      waiting.push({
        batch: batchIndex,
        operation: index,
        width,
        height: doc.height,
        pixels,
        box: x1 < 0 ? [0, 0, 0, 0] : [x0, y0, x1 - x0 + 1, y1 - y0 + 1],
      });
      shown = frame.id;
      before = pixels;
      if (performance.now() - sent > 40) {
        self.postMessage(waiting);
        waiting = [];
        sent = performance.now();
      }
    }),
  );
  self.postMessage(waiting);
};
