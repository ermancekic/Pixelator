// The engine the editor previews strokes with and the demo replays its recordings with. The service runs the Rust engine in
// crates/engine; both must give the same pixels and the same errors. This twin holds every drawing operation, but only the
// structure operations that recordings in demo/art use. The rest of the editor imports from here, not from engine/.
import { object, requireValue } from './engine/checks.js';
import { draw, isDrawing } from './engine/drawing.js';
import { Edit, idList } from './engine/edit.js';
import { restructure } from './engine/structure.js';
import { assertDocument } from './engine/validate.js';
import { MAX_FRAMES } from './limits.js';
import type { DrawingOperation, EditScope, Operation, PixelDocument } from './types.js';

export {
  composite,
  compositeIndices,
  createDocument,
  getFrame,
  nearestColor,
  readIndices,
  renderUnchecked,
} from './engine/document.js';
export { fillRegion, visitShape } from './engine/regions.js';
export { assertDocument };

const MAX_OPERATIONS = 512;

/**
 * The document after a batch of operations, or an error that names the failing one. Rasters no operation wrote are the
 * input's own arrays, so treat both documents as read-only.
 */
export function previewOperations(original: PixelDocument, operations: Operation[], scope: EditScope): PixelDocument {
  assertDocument(original);
  requireValue(
    Array.isArray(operations) && operations.length >= 1 && operations.length <= MAX_OPERATIONS,
    'INVALID_BATCH',
    `A batch must contain 1..${MAX_OPERATIONS} operations.`,
  );
  const edit = new Edit(original, scope);
  operations.forEach((operation, index) => {
    try {
      run(edit, operation);
    } catch (error) {
      throw locate(error, index, (operation as { op?: unknown } | null)?.op);
    }
  });
  // Every operation checks what it writes, so a valid document stays valid and needs no second look.
  return edit.doc;
}

function run(edit: Edit, operation: Operation): void {
  requireValue(
    object(operation) && typeof operation.op === 'string',
    'INVALID_OPERATION',
    'Operation must be a named object.',
  );
  if (!isDrawing(operation)) return restructure(edit, operation);
  const { clip, frameIds } = operation;
  requireValue(clip === undefined || typeof clip === 'boolean', 'INVALID_OPERATION', 'clip must be boolean.');
  edit.clip = clip === true;
  if (frameIds === undefined) return draw(edit, operation);
  for (const frameId of repeatedFrames(edit, operation)) draw(edit, { ...operation, frameId, frameIds: undefined });
}

/** The frames an operation with frameIds runs on. "all" is resolved here, so frames added earlier in the batch count. */
function repeatedFrames(edit: Edit, { frameId, frameIds }: DrawingOperation): string[] {
  requireValue(frameId === undefined, 'INVALID_OPERATION', 'Give frameId or frameIds, not both.');
  if (frameIds === 'all') return edit.writableFrames().map(frame => frame.id);
  requireValue(idList(frameIds, MAX_FRAMES), 'INVALID_FRAMES', 'frameIds must list unique frame IDs or be "all".');
  return frameIds;
}

/** Names the failing operation, so one entry of a rejected batch can be fixed instead of guessed. */
function locate(error: unknown, index: number, op: unknown): unknown {
  if (!(error instanceof Error)) return error;
  const where = `operations[${index}]${typeof op === 'string' ? ` (${op})` : ''}: `;
  error.message = error.message.replace(/^([A-Z_]+: )?/, code => code + where);
  return error;
}
