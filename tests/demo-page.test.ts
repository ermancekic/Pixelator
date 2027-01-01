import { existsSync, readFileSync, readdirSync } from 'node:fs';
import { describe, expect, it, vi } from 'vitest';
import { ARTISTS } from '../demo/pack';
import { FAQ, horsePrompt, horseRuns } from '../demo/prerender';
import { LANDS } from '../demo/src/colossus/land';
import { takeScreen } from '../demo/src/fullscreen';
import { DE } from '../demo/src/i18n';
import { recall, remember } from '../demo/src/memory';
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

it('lets no tap zoom into a full screen, and fits it into a page that is zoomed in already', () => {
  let button = false;
  const scene = Object.assign(new EventTarget(), {
    style: { transform: '' },
    closest: () => (button ? {} : null),
  });
  const view = Object.assign(new EventTarget(), { scale: 2, offsetLeft: 30, offsetTop: 40 });
  vi.stubGlobal('visualViewport', view);
  vi.stubGlobal('matchMedia', () => ({ matches: true }));
  const giveBack = takeScreen(scene as unknown as HTMLElement);
  vi.unstubAllGlobals();
  /** Whether the browser may still do something with a touch. */
  const free = () => scene.dispatchEvent(new Event('touchstart', { cancelable: true }));
  expect(free()).toBe(false);
  button = true;
  expect(free()).toBe(true);
  button = false;
  expect(scene.style.transform).toBe('translate(30px, 40px) scale(0.5)');
  view.scale = 1;
  view.dispatchEvent(new Event('resize'));
  expect(scene.style.transform).toBe('');
  view.scale = 4;
  view.dispatchEvent(new Event('scroll'));
  expect(scene.style.transform).toBe('translate(30px, 40px) scale(0.25)');
  giveBack();
  expect(scene.style.transform).toBe('');
  expect(free()).toBe(true);
});

it('has the same pictures for every land of Colossus', () => {
  const files = (land: string) => readdirSync(new URL(`../demo/colossus/${land}/`, import.meta.url)).sort();
  const page = readFileSync(new URL('../demo/index.html', import.meta.url), 'utf8');
  const lands = [...page.matchAll(/data-land="(\w+)"/g)].map(match => match[1]);
  expect(lands).toEqual(Object.keys(LANDS));
  for (const land of lands) expect(files(land), land).toEqual(files('meadow'));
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

it('works without the storage of the browser and uses it when there is one', () => {
  const blocked = () => {
    throw new DOMException('Access is denied for this document.', 'SecurityError');
  };
  vi.stubGlobal('localStorage', { getItem: blocked, setItem: blocked });
  expect(() => remember('lang', 'de')).not.toThrow();
  expect(recall('lang')).toBeNull();
  const stored = new Map<string, string>();
  vi.stubGlobal('localStorage', {
    getItem: (key: string) => stored.get(key) ?? null,
    setItem: (key: string, value: string) => stored.set(key, value),
  });
  remember('lang', 'de');
  expect(recall('lang')).toBe('de');
  expect([...stored.keys()]).toEqual(['paint-it-back.lang']);
  vi.unstubAllGlobals();
});
