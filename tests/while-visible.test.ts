import { afterEach, expect, it, vi } from 'vitest';
import { whileVisible } from '../web/while-visible.js';

afterEach(() => vi.unstubAllGlobals());

it('is open exactly while the page is in view', () => {
  const page = Object.assign(new EventTarget(), { hidden: true });
  vi.stubGlobal('document', page);
  const turn = (hidden: boolean) => {
    page.hidden = hidden;
    page.dispatchEvent(new Event('visibilitychange'));
  };
  const log: string[] = [];
  const stop = whileVisible(() => {
    log.push('open');
    return () => log.push('close');
  });
  // A tab opened in the background waits until somebody looks at it.
  expect(log).toEqual([]);
  turn(false);
  turn(false);
  expect(log).toEqual(['open']);
  turn(true);
  turn(false);
  expect(log).toEqual(['open', 'close', 'open']);
  stop();
  turn(true);
  turn(false);
  expect(log).toEqual(['open', 'close', 'open', 'close']);
});
