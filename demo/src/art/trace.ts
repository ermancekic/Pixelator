import type { Operation } from '../../../web/core/types';
import { type Recording, apply, blank, frameIndices } from './replay';
import { changedBox } from './steps';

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
      doc = apply(doc, batch, [operation]);
      const id = frameOf(operation) ?? (batch.scope?.frameIds?.length ? batch.scope.frameIds[0] : shown);
      const frame = doc.frames.find(item => item.id === id) ?? doc.frames[0];
      const pixels = frameIndices(doc, frame);
      const same = frame.id === shown && before.length === pixels.length;
      waiting.push({
        batch: batchIndex,
        operation: index,
        width: doc.width,
        height: doc.height,
        pixels,
        box: (same && changedBox(before, pixels, doc.width)) || [0, 0, 0, 0],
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
