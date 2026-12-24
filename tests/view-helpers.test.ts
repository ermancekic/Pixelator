import { afterEach, describe, expect, it, vi } from 'vitest';
import {
  anchorOffset,
  canvasPoint,
  createFrameQueue,
  createPanPreview,
  fitCanvas,
  MAX_ZOOM,
  MIN_ZOOM,
  panFromDrag,
  resolveShortcut,
  zoomAt,
} from '../web/view-helpers.js';
import { TOOLS } from '../web/tools.js';

afterEach(() => vi.unstubAllGlobals());

describe('canvas navigation', () => {
  it('keeps the world coordinate under the mouse fixed when zooming a panned view', () => {
    const view = { zoom: 4, pan: { x: 30, y: -12 } };
    const anchor = { x: -110, y: 75 };
    const enlarged = zoomAt(view, 8, anchor);
    for (const axis of ['x', 'y'] as const)
      expect((anchor[axis] - enlarged.pan[axis]) / enlarged.zoom).toBeCloseTo(
        (anchor[axis] - view.pan[axis]) / view.zoom,
      );
    expect(zoomAt(enlarged, 4, anchor)).toEqual(view);
  });

  it('uses integer scales, clamps both zoom limits, and preserves the view at a limit', () => {
    const view = { zoom: MAX_ZOOM, pan: { x: 90, y: -50 } };
    expect(zoomAt(view, MAX_ZOOM + 10, { x: 30, y: 40 })).toBe(view);
    expect(zoomAt(view, -10).zoom).toBe(MIN_ZOOM);
    expect(zoomAt(view, 3.6).zoom).toBe(4);
  });

  it('fits rectangular canvases to the limiting viewport axis and recenters them', () => {
    expect(fitCanvas(64, 16, 400, 600)).toEqual({ zoom: 5, pan: { x: 0, y: 0 } });
    expect(fitCanvas(16, 64, 600, 400).zoom).toBe(5);
    expect(fitCanvas(64, 64, 50, 50).zoom).toBe(MIN_ZOOM);
    expect(fitCanvas(1, 1, 1000, 1000).zoom).toBe(MAX_ZOOM);
  });

  it('pans from the drag origin without accumulating intermediate pointer movement', () => {
    const pan = { x: 100, y: -50 },
      start = { x: -4, y: 20 };
    expect(panFromDrag(pan, start, { x: 15, y: -7 })).toEqual({ x: 119, y: -77 });
    expect(panFromDrag(pan, start, start)).toEqual(pan);
    expect(pan).toEqual({ x: 100, y: -50 });
  });

  it('coalesces pointer movements into one transform per frame without touching the canvas', () => {
    let callback: FrameRequestCallback;
    const requestAnimationFrame = vi.fn((next: FrameRequestCallback) => {
      callback = next;
      return 0;
    });
    vi.stubGlobal('window', { requestAnimationFrame, cancelAnimationFrame: vi.fn() });
    const transform = vi.fn();
    const artboard = {
      style: {
        set transform(value: string) {
          transform(value);
        },
      },
    } as HTMLElement;
    const preview = createPanPreview(artboard, { x: 100, y: -50 });
    for (let x = 1; x <= 100; x++) preview.move({ x, y: -x });
    expect(requestAnimationFrame).toHaveBeenCalledTimes(1);
    expect(transform).not.toHaveBeenCalled();
    callback!(0);
    expect(transform.mock.calls).toEqual([['translate3d(calc(-50% + 100px), calc(-50% + -100px), 0)']]);
    preview.move({ x: 101, y: -101 });
    expect(requestAnimationFrame).toHaveBeenCalledTimes(2);
    callback!(16);
    expect(transform).toHaveBeenCalledTimes(2);
  });

  it('flushes the final pointer position and cancels pending work when a pan ends or is interrupted', () => {
    const cancelAnimationFrame = vi.fn();
    vi.stubGlobal('window', { requestAnimationFrame: vi.fn(() => 7), cancelAnimationFrame });
    const artboard = { style: { transform: '' } } as HTMLElement;
    const origin = { x: 30, y: -12 };
    const preview = createPanPreview(artboard, origin);
    expect(preview.finish()).toEqual(origin);
    expect(cancelAnimationFrame).not.toHaveBeenCalled();
    const next = { x: -90, y: 45 };
    preview.move(next);
    expect(preview.finish()).toEqual(next);
    expect(cancelAnimationFrame).toHaveBeenCalledWith(7);
    expect(artboard.style.transform).toBe('translate3d(calc(-50% + -90px), calc(-50% + 45px), 0)');
    expect(zoomAt({ zoom: 4, pan: next }, 8).pan).toEqual({ x: -180, y: 90 });
    expect(origin).toEqual({ x: 30, y: -12 });
  });
});

describe('pointer positions', () => {
  // A canvas of 8 × 4 pixels, shown ten times as large.
  const at = (x: number, y: number, seamless = { x: false, y: false }, free = false) =>
    canvasPoint({ x, y }, { left: 100, top: 50, width: 80, height: 40 }, { width: 8, height: 4 }, seamless, free);

  it('stops at the canvas edge', () => {
    expect(at(125, 69)).toEqual({ x: 2, y: 1 });
    expect(at(0, 500)).toEqual({ x: 0, y: 3 });
  });

  it('wraps along seamless axes, or reaches one canvas further while drawing', () => {
    const seamless = { x: true, y: false };
    expect(at(95, 0, seamless)).toEqual({ x: 7, y: 0 });
    expect(at(95, 0, seamless, true)).toEqual({ x: -1, y: 0 });
    expect(at(900, 0, seamless, true)).toEqual({ x: 15, y: 0 });
    expect(at(-900, 0, seamless, true)).toEqual({ x: -8, y: 0 });
  });

  it('previews only the newest position once per frame and drops it when the stroke ends', () => {
    let callback: FrameRequestCallback = () => {};
    const requestAnimationFrame = vi.fn((next: FrameRequestCallback) => {
      callback = next;
      return 0;
    });
    const cancelAnimationFrame = vi.fn();
    vi.stubGlobal('window', { requestAnimationFrame, cancelAnimationFrame });
    const queue = createFrameQueue<number>();
    const seen: number[] = [];
    for (const value of [1, 2, 3]) queue.push(value, next => seen.push(next));
    expect(queue.waiting()).toBe(3);
    expect(requestAnimationFrame).toHaveBeenCalledTimes(1);
    callback(0);
    expect([seen, queue.waiting()]).toEqual([[3], undefined]);
    queue.push(4, next => seen.push(next));
    queue.cancel();
    expect(cancelAnimationFrame).toHaveBeenCalledWith(0);
    expect(queue.waiting()).toBeUndefined();
    callback(16);
    expect(seen).toEqual([3]);
  });
});

describe('editor shortcuts', () => {
  it('gives every tool the key its button shows', () => {
    expect(TOOLS.map(tool => resolveShortcut({ key: tool.key }))).toEqual(TOOLS.map(tool => tool.id));
  });

  it('keeps fill distinct from the raster shortcut and canvas pan distinct from pixel move', () => {
    expect(resolveShortcut({ key: 'g' })).toBe('fill');
    expect(resolveShortcut({ key: 'G', shiftKey: true })).toBe('grid');
    expect(resolveShortcut({ key: 'm' })).toBe('move');
    expect(resolveShortcut({ key: 'h' })).toBe('pan');
    expect(resolveShortcut({ key: ' ' })).toBe('pan-start');
  });

  it('preserves undo/redo/export modifiers and does not steal unrelated browser shortcuts', () => {
    expect(resolveShortcut({ key: 'z', ctrlKey: true })).toBe('undo');
    expect(resolveShortcut({ key: 'Z', metaKey: true, shiftKey: true })).toBe('redo');
    expect(resolveShortcut({ key: 'y', ctrlKey: true })).toBe('redo');
    expect(resolveShortcut({ key: 's', ctrlKey: true })).toBe('export');
    expect(resolveShortcut({ key: 'f', ctrlKey: true })).toBeNull();
  });

  it('maps the VS Code style window shortcuts', () => {
    expect(resolveShortcut({ key: ',', ctrlKey: true })).toBe('settings');
    expect(resolveShortcut({ key: 'b', metaKey: true })).toBe('toggle-library');
    expect(resolveShortcut({ key: 'j', ctrlKey: true })).toBe('toggle-timeline');
    expect(resolveShortcut({ key: ',' })).toBe('previous-frame');
  });

  it('does nothing in inputs, modals, IME composition, or with Alt held', () => {
    for (const key of [' ', 'p', '?', '+', 'g', 'Delete']) expect(resolveShortcut({ key }, true)).toBeNull();
    expect(resolveShortcut({ key: 'p', isComposing: true })).toBeNull();
    expect(resolveShortcut({ key: 'm', altKey: true })).toBeNull();
  });

  it('resolves zoom, fit, help, and selection shortcuts', () => {
    for (const key of ['+', '=']) expect(resolveShortcut({ key })).toBe('zoom-in');
    expect(resolveShortcut({ key: '-' })).toBe('zoom-out');
    for (const key of ['0', 'f']) expect(resolveShortcut({ key })).toBe('fit');
    expect(resolveShortcut({ key: '1' })).toBe('actual-size');
    expect(resolveShortcut({ key: '?', shiftKey: true })).toBe('help');
    expect(resolveShortcut({ key: 'Escape' })).toBe('cancel');
    expect(resolveShortcut({ key: 'Delete' })).toBe('delete');
  });

  it('steps frames, toggles playback and onion skin without changing the ellipse key', () => {
    expect(resolveShortcut({ key: ',' })).toBe('previous-frame');
    expect(resolveShortcut({ key: '.' })).toBe('next-frame');
    expect(resolveShortcut({ key: 'k' })).toBe('play');
    expect(resolveShortcut({ key: 'O', shiftKey: true })).toBe('onion');
    expect(resolveShortcut({ key: 'o' })).toBe('ellipse');
    for (const key of [',', '.', 'k']) expect(resolveShortcut({ key }, true)).toBeNull();
  });

  it('resolves new tools, clipboard, selection and brush shortcuts', () => {
    expect(['s', 'u', 'q', 'w'].map(key => resolveShortcut({ key }))).toEqual(['shade', 'polygon', 'lasso', 'wand']);
    expect(resolveShortcut({ key: 'c', ctrlKey: true })).toBe('copy');
    expect(resolveShortcut({ key: 'C', ctrlKey: true, shiftKey: true })).toBe('copy-merged');
    expect(resolveShortcut({ key: 'x', metaKey: true })).toBe('cut');
    expect(resolveShortcut({ key: 'v', ctrlKey: true })).toBe('paste');
    expect(resolveShortcut({ key: 'V', ctrlKey: true, shiftKey: true })).toBe('paste-layer');
    expect(resolveShortcut({ key: 'a', ctrlKey: true })).toBe('select-all');
    expect(resolveShortcut({ key: 'd', ctrlKey: true })).toBe('deselect');
    expect(resolveShortcut({ key: 'x' })).toBe('swap-colors');
    expect(['[', '<', ']', '>'].map(key => resolveShortcut({ key }))).toEqual([
      'brush-smaller',
      'brush-smaller',
      'brush-larger',
      'brush-larger',
    ]);
    expect(resolveShortcut({ key: 'Enter' })).toBe('commit');
    expect(resolveShortcut({ key: 'v', ctrlKey: true }, true)).toBeNull();
  });
});

describe('canvas resizing', () => {
  it('places the old canvas at the start, center or end of the new size', () => {
    expect([0, 1, 2].map(anchor => anchorOffset(anchor, 4, 9))).toEqual([0, 2, 5]);
    expect([0, 1, 2].map(anchor => anchorOffset(anchor, 9, 4))).toEqual([0, -3, -5]);
  });
});
