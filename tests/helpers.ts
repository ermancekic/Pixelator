import { assertDocument, createDocument, previewOperations } from '../web/core/engine.js';
import type { EditScope, Operation, PixelDocument } from '../web/core/types.js';

/** 1 red, 2 blue, 3 white. */
export const palette = ['#00000000', '#FF0000', '#0000FF', '#FFFFFF'];
export const make = (width = 4, height = 4) => createDocument({ width, height, palette });

/** Raster of a layer in a frame, addressed by position in the document's lists. */
export const cel = (doc: PixelDocument, layer = 0, frame = 0): number[] => doc.frames[frame].cels[doc.layers[layer].id];
export const setCel = (doc: PixelDocument, layer: number, pixels: number[], frame = 0) => {
  doc.frames[frame].cels[doc.layers[layer].id] = pixels;
};
export const get = (doc: PixelDocument, x: number, y: number, layer = 0) => cel(doc, layer)[y * doc.width + x];
/** The first layer as text, "." for transparent. */
export const rowsOf = (doc: PixelDocument) =>
  Array.from({ length: doc.height }, (_, y) =>
    Array.from({ length: doc.width }, (_, x) => get(doc, x, y) || '.').join(''),
  );

/** Applies a batch, by default on every layer, and checks that its result is a valid document. */
export function run(
  doc: PixelDocument,
  operations: Operation[],
  scope: EditScope = { layerIds: doc.layers.map(layer => layer.id) },
): PixelDocument {
  const result = previewOperations(doc, operations, scope);
  assertDocument(result);
  return result;
}
export const points = (data: [number, number, number][], layerId = 'base', frameId?: string): Operation => ({
  op: 'pixels',
  layerId,
  points: data,
  ...(frameId ? { frameId } : {}),
});

/** Every stored pixel that differs between two documents, as "frame layer x,y". */
export function changes(before: PixelDocument, after: PixelDocument): string[] {
  return after.frames.flatMap((frame, f) =>
    after.layers.flatMap(layer =>
      frame.cels[layer.id].flatMap((value, i) =>
        value === before.frames[f].cels[layer.id][i]
          ? []
          : [`${frame.id} ${layer.id} ${i % after.width},${Math.floor(i / after.width)}`],
      ),
    ),
  );
}
