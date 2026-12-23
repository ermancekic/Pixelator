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

  it('gives the same picture when a batch is applied in one go', () => {
    const recording = recordings.find(item => item.key === 'crumb')!;
    expect(checksum(recording.batches.reduce((doc, batch) => apply(doc, batch), blank(recording)))).toBe(
      recording.checksum,
    );
  });

  it('has a ground tile for every neighbor combination', () => {
    expect(missingCombinations(replay(recordings.find(item => item.key === 'ground')!).tileset!, 1)).toEqual([]);
  });
});
