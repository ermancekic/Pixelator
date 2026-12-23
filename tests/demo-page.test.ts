import { existsSync, readFileSync, readdirSync } from 'node:fs';
import { describe, expect, it } from 'vitest';
import { horsePrompt, horseRuns } from '../demo/prerender';

const docs = new URL('../docs/', import.meta.url);
const runs = horseRuns(readFileSync(new URL('horse-benchmark-results.md', docs), 'utf8').replace(/\r\n/g, '\n'));

describe('horse gallery of the demo page', () => {
  it('finds a complete row for every picture', () => {
    const pictures = readdirSync(new URL('assets/horse-benchmark/', docs)).map(name => name.replace('.png', ''));
    expect(runs.map(run => run.model).sort()).toEqual(pictures.sort());
    for (const run of runs) {
      expect(run.minutes, run.model).toBeGreaterThan(0);
      expect(run.dollars, run.model).toBeGreaterThan(0);
      expect(run.client, run.model).not.toBe('');
      expect(run.notes, run.model).toBeDefined();
    }
  });

  it('reads the prompt from the rules', () => {
    expect(horsePrompt(readFileSync(new URL('horse-benchmark.md', docs), 'utf8').replace(/\r\n/g, '\n'))).toMatch(
      /^Draw the best pixel art horse/,
    );
  });
});

it('llms.txt only links to files that exist', () => {
  const text = readFileSync(new URL('../demo/public/llms.txt', import.meta.url), 'utf8');
  const paths = [...text.matchAll(/raw\.githubusercontent\.com\/ermancekic\/Pixelator\/main\/([^)\s]+)/g)].map(
    match => match[1],
  );
  expect(paths.length).toBeGreaterThan(5);
  for (const path of paths) expect(existsSync(new URL(`../${path}`, import.meta.url)), path).toBe(true);
});
