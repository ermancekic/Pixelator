import { readFileSync, writeFileSync } from 'node:fs';
import { describe, expect, it } from 'vitest';
import { createDocument, previewOperations } from '../web/core/engine';
import type { EditScope, Operation, PixelDocument } from '../web/core/types';

/**
 * Batches that both engines run on the same drawing; crates/engine/tests/cases.rs reads the same file. A result is the
 * fingerprint of every raster, or the error. After a wanted change of behaviour in both engines,
 * UPDATE_ENGINE_CASES=1 npx vitest run tests/engine-cases.test.ts writes the new results, and cargo test confirms them.
 */
interface Cases {
  create: Parameters<typeof createDocument>[0];
  setup: Operation[];
  cases: { name: string; scope?: EditScope; ops: Operation[]; result: string }[];
}
const path = new URL('./engine-cases.json', import.meta.url);
const text = readFileSync(path, 'utf8');
const { create, setup, cases } = JSON.parse(text) as Cases;

const whole: EditScope = {
  layerIds: create.layers!.map(layer => layer.id),
  allowLayerChanges: true,
  allowFrameChanges: true,
};
const start = previewOperations(createDocument(create), setup, whole);

function fingerprint(doc: PixelDocument): string {
  let hash = 0x811c9dc5;
  for (const frame of doc.frames)
    for (const layer of doc.layers)
      for (const index of frame.cels[layer.id]) hash = Math.imul(hash ^ index, 0x01000193) >>> 0;
  return hash.toString(16).padStart(8, '0');
}
function outcome({ scope = whole, ops }: Cases['cases'][number]): string {
  try {
    return fingerprint(previewOperations(start, ops, scope));
  } catch (error) {
    return (error as Error).message;
  }
}

if (process.env.UPDATE_ENGINE_CASES) {
  let next = 0;
  writeFileSync(
    path,
    text.replace(/"result":"(?:[^"\\]|\\.)*"/g, () => `"result":${JSON.stringify(outcome(cases[next++]))}`),
  );
}

describe('cases shared with the service', () => {
  it.skipIf(process.env.UPDATE_ENGINE_CASES).each(cases.map(item => [item.name, item] as const))('%s', (_, item) => {
    expect(outcome(item)).toBe(item.result);
  });
});
