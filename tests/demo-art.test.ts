import { readFileSync, readdirSync } from 'node:fs';
import { describe, expect, it } from 'vitest';
import { apply, blank, checksum, replay, type Recording } from '../demo/src/art/replay';
import { missingCombinations } from '../web/core/tiles';

const folder = new URL('../demo/art/', import.meta.url);
const recordings = readdirSync(folder).map(
  name => JSON.parse(readFileSync(new URL(name, folder), 'utf8')) as Recording,
);

describe('demo recordings', () => {
  it.each(recordings.map(recording => [recording.key, recording] as const))(
    '%s replays to the picture the MCP service stored',
    (_, recording) => {
      expect(checksum(replay(recording))).toBe(recording.checksum);
    },
  );

  it('gives the same picture when an animation is applied operation by operation', () => {
    const recording = recordings.find(item => item.key === 'eraser')!;
    let doc = blank(recording);
    for (const batch of recording.batches) for (const operation of batch.ops) doc = apply(doc, batch, [operation]);
    expect(checksum(doc)).toBe(recording.checksum);
  });

  it('has a ground tile for every neighbor combination', () => {
    expect(missingCombinations(replay(recordings.find(item => item.key === 'ground')!).tileset!, 1)).toEqual([]);
  });
});
