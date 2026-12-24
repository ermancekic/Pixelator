import { existsSync, readFileSync, readdirSync } from 'node:fs';
import { describe, expect, it, vi } from 'vitest';
import { ARTISTS } from '../demo/pack';
import { FAQ, horsePrompt, horseRuns } from '../demo/prerender';
import { DE } from '../demo/src/i18n';
import { onSight } from '../demo/src/sight';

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

it('believes the last of several reports about what is in view', () => {
  let report: (entries: object[]) => void = () => {};
  class Observer {
    constructor(callback: typeof report) {
      report = callback;
    }
    observe() {}
  }
  vi.stubGlobal('IntersectionObserver', Observer);
  let visible = false;
  onSight({} as Element, ({ isIntersecting }) => (visible = isIntersecting));
  report([{ isIntersecting: false }, { isIntersecting: true }]);
  vi.unstubAllGlobals();
  expect(visible).toBe(true);
});

it('llms.txt only links to files that exist', () => {
  const text = readFileSync(new URL('../demo/public/llms.txt', import.meta.url), 'utf8');
  const paths = [...text.matchAll(/raw\.githubusercontent\.com\/ermancekic\/Pixelator\/main\/([^)\s]+)/g)].map(
    match => match[1],
  );
  expect(paths.length).toBeGreaterThan(5);
  for (const path of paths) expect(existsSync(new URL(`../${path}`, import.meta.url)), path).toBe(true);
});

it('has a German version of every text on the page, and none that is not on it', () => {
  const page = readFileSync(new URL('../demo/index.html', import.meta.url), 'utf8');
  const keys = [...page.matchAll(/data-t="(\w+)"/g)].map(match => match[1]);
  const questions = FAQ.flatMap((_, index) => [`faq${index + 1}q`, `faq${index + 1}a`]);
  const tabs = ARTISTS.map((_, index) => `artist${index + 1}`);
  expect(Object.keys(DE).sort()).toEqual([...new Set([...keys, ...questions, ...tabs])].sort());
});
