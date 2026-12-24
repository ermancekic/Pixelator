import { readFileSync, readdirSync } from 'node:fs';
import { describe, expect, it } from 'vitest';
import { apply, blank, checksum, frameIndices, replay, type Recording } from '../demo/src/art/replay';
import { missingCombinations } from '../web/core/tiles';

const folder = new URL('../demo/art/', import.meta.url);
const recordings = readdirSync(folder).map(
  name => JSON.parse(readFileSync(new URL(name, folder), 'utf8')) as Recording,
);
const pictures = (key: string) => {
  const doc = replay(recordings.find(item => item.key === key)!);
  return { width: doc.width, height: doc.height, frames: doc.frames.map(frame => [...frameIndices(doc, frame)]) };
};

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

  it.each([
    'dab',
    'slime',
    'crumb',
    'sharpener',
    'eraser',
    'sleeper',
    'tree',
    'crayons',
    'easel',
    'jar',
    'sign',
    'flora',
  ])('%s stands on the last row of its canvas', key => {
    const { width, height, frames } = pictures(key);
    expect(frames[0].slice(width * (height - 1)).some(Boolean)).toBe(true);
  });

  it.each(recordings.filter(({ create }) => create.type === 'character').map(({ key }) => key))(
    '%s is not cut off at the sides or the top of its canvas',
    key => {
      const { width, frames } = pictures(key);
      // Only transparency and ink, the color of the outline, may touch the edge.
      for (const pixels of frames)
        expect(
          pixels.filter((index, i) => index > 1 && (i < width || i % width === 0 || i % width === width - 1)),
        ).toEqual([]);
    },
  );

  it('has a ground tile for every neighbor combination', () => {
    expect(missingCombinations(replay(recordings.find(item => item.key === 'ground')!).tileset!, 1)).toEqual([]);
  });
});
