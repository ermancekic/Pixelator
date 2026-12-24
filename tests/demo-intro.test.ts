import { afterAll, beforeAll, describe, expect, it, vi } from 'vitest';
import type { Atlas } from '../demo/src/art/atlas';
import type { Art } from '../demo/src/art/worker';
import type { Audio } from '../demo/src/game/audio';
import { Game } from '../demo/src/game/game';
import type { Input } from '../demo/src/game/input';
import { Intro, PAINT_ORDER } from '../demo/src/game/intro';
import { buildLevel } from '../demo/src/game/level';
import type { Renderer } from '../demo/src/gl/renderer';

const painted = PAINT_ORDER.map(([key]) => key);

/** The game on a screen of this width in art pixels; it notes what it would draw. */
function stage(width: number) {
  const drawn = new Set<string>();
  const note = (key: string) => void drawn.add(key);
  const skip = () => {};
  const atlas = {
    sheets: new Map<string, { width: number; height: number }>(),
    has: () => false,
    show: vi.fn(),
    draw: note,
    stand: note,
    part: note,
    frameAt: () => 0,
    duration: () => 0,
  };
  const renderer = { width, height: 314, scale: 3, drawInto: skip, rect: skip, disc: skip, glow: skip, render: skip };
  const game = new Game(
    renderer as unknown as Renderer,
    atlas as unknown as Atlas,
    { sfx: skip } as unknown as Audio,
    {} as Input,
    buildLevel(),
    false,
  );
  return { game, atlas, drawn };
}

describe('opening scene of the demo', () => {
  beforeAll(() => void vi.stubGlobal('devicePixelRatio', 1));
  afterAll(() => void vi.unstubAllGlobals());

  it('holds nothing that no agent paints until the title takes over', () => {
    const { game, drawn } = stage(buildLevel().width);
    game.draw();
    expect([...drawn].filter(key => !painted.includes(key))).toEqual([]);
    expect([...drawn]).toEqual(expect.arrayContaining(['pencil', 'slime', 'crumb']));
    game.title();
    game.draw();
    expect([...drawn]).toEqual(
      expect.arrayContaining(['sign', 'sketch', 'jar', 'bounce', 'spikes', 'pigment', 'heart']),
    );
  });

  it.each([
    [293, []],
    [549, ['pencil']],
    [637, ['pencil', 'slime', 'crumb']],
  ])('at %i pixels ends after painting what is in view', (width, visible) => {
    const { game, atlas } = stage(width);
    const calls = new Set<string>();
    const onDone = vi.fn();
    const intro = new Intro(game, key => calls.add(key), onDone);
    for (const key of painted) {
      atlas.sheets.set(key, { width: 24, height: 24 });
      const steps = [{ label: 'Draw it', op: 'rows', pixels: new Uint8Array(), box: [0, 0, 24, 24] }];
      expect(intro.offer({ key, steps } as unknown as Art)).toBe(true);
    }
    for (let time = 0; time < 20; time += 0.05) intro.update(0.05);
    expect(onDone).toHaveBeenCalledOnce();
    const hidden = ['pencil', 'slime', 'crumb'].filter(key => !visible.includes(key));
    expect([...calls]).toEqual(painted.filter(key => !hidden.includes(key)));
    // What stayed out of view is complete all the same: the window may grow, and the game needs it.
    for (const key of painted) expect(atlas.show).toHaveBeenCalledWith(key);
  });
});
