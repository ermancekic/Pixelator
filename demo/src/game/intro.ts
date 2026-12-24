import type { PaintStep } from '../art/steps';
import type { Art } from '../art/worker';
import { Paint } from '../gl/renderer';
import type { Game } from './game';
import { type Level, TILE } from './level';
import { ROW } from './looks';
import { LAYERS, layerBottom } from './scenery';

/** What gets drawn on stage, back to front, with the seconds each asset takes: slow enough for the eye to follow. */
export const PAINT_ORDER: [string, number][] = [
  ['sky', 0.8],
  ['sun', 0.75],
  ['clouds', 1],
  ['mountains', 1.15],
  ['hills', 1],
  ['forest', 0.8],
  ['ground', 1.15],
  ['tree', 1.35],
  ['crayons', 0.8],
  ['flora', 0.5],
  ['easel', 0.7],
  ['pencil', 0.9],
  ['slime', 0.6],
  ['crumb', 0.7],
  ['dab', 1.6],
  ['logo', 1.8],
];
/** Seconds the finished scene stands before the title takes over and the Eraser comes. */
const REST = 0.9;
interface Track {
  key: string;
  steps: PaintStep[];
  length: number;
  start: number;
  at: number;
  x: number;
  y: number;
  label: string;
}

/** Everything in the level by asset: the middle of its lower edge, and its width where the picture has another. */
const standing = (level: Level): { key: string; x: number; y: number; width?: number }[] => [
  ...level.props,
  ...level.platforms.map(({ kind, x, y, width }) => ({ key: kind, x: x + width / 2, y: y + TILE, width })),
  ...level.slimes.map(({ x, y }) => ({ key: 'slime', x, y })),
  ...level.enemies.map(({ kind, x, y }) => ({ key: kind, x, y })),
];

/** Plays the recorded drawing steps on the title screen, each asset with its own agent cursor. */
export class Intro {
  private readonly tracks = new Map<string, Track>();
  private time = 0;
  private readonly cursors: Track[] = [];
  private rest = 0;
  done = false;
  constructor(
    private readonly game: Game,
    private readonly onCall: (key: string, step: PaintStep) => void,
    private readonly onDone: () => void,
  ) {}

  /** Takes an asset that finished loading; returns whether it should start as an empty canvas. */
  offer(art: Art): boolean {
    const planned = PAINT_ORDER.find(([key]) => key === art.key);
    if (!planned || !art.steps.length || this.done) return false;
    this.tracks.set(art.key, {
      key: art.key,
      steps: art.steps,
      length: planned[1],
      start: -1,
      at: -1,
      x: this.game.renderer.width / 2,
      y: 90,
      label: '',
    });
    return true;
  }

  /** Shows every asset complete and hands over to the title. */
  finish(): void {
    if (this.done) return;
    for (const track of this.tracks.values()) this.game.atlas.show(track.key);
    this.cursors.length = 0;
    this.done = true;
    this.onDone();
  }

  update(dt: number): void {
    if (this.done) return;
    this.time += dt;
    let previous: Track | undefined;
    let finished = 0;
    for (const [key] of PAINT_ORDER) {
      const track = this.tracks.get(key);
      if (!track) break;
      if (track.start < 0) {
        if (previous && (previous.start < 0 || this.time < previous.start + previous.length * 0.55)) break;
        const place = this.locate(key, track.steps[0].box);
        // Nobody paints what a narrow screen does not show.
        if (!place) {
          finished++;
          continue;
        }
        track.start = this.time;
        this.cursors.push(track);
        if (key === 'ground') this.game.grounded = true;
        track.x = place[0];
        track.y = place[1] - 30;
      }
      const progress = Math.min(1, (this.time - track.start) / track.length);
      const at = Math.min(track.steps.length - 1, Math.floor(progress * track.steps.length));
      if (at !== track.at) {
        track.at = at;
        const step = track.steps[at];
        this.game.atlas.show(key, step.pixels);
        if (step.label !== track.label) {
          track.label = step.label;
          this.onCall(key, step);
          this.game.audio.sfx('brush', 0.8 + Math.random() * 0.6);
        }
      }
      const [x, y] = this.locate(key, track.steps[at].box) ?? [track.x, track.y];
      const pull = Math.min(1, dt * 13);
      track.x += (x - track.x) * pull;
      track.y += (y - track.y) * pull;
      if (progress >= 1) {
        finished++;
        const gone = this.cursors.indexOf(track);
        if (gone >= 0 && this.time > track.start + track.length + 0.12) {
          this.cursors.splice(gone, 1);
          this.game.atlas.show(key);
        }
      }
      previous = track;
    }
    if (finished === PAINT_ORDER.length && !this.cursors.length) {
      this.rest += dt;
      if (this.rest > REST) this.finish();
    }
  }

  /** Where the changed pixels of an asset are on screen; nowhere if the view ends before it. */
  private locate(key: string, [bx, by, bw, bh]: PaintStep['box']): [number, number] | undefined {
    const { game } = this;
    const { width, height } = game.renderer;
    const sheet = game.atlas.sheets.get(key)!;
    const mx = bx + bw / 2;
    const my = by + bh / 2;
    const inside = (x: number) => Math.max(12, Math.min(width - 12, x));
    const layer = LAYERS.find(item => item.key === key);
    if (layer) return [inside(mx % width), layerBottom(game, game.camY, layer.drop, layer.y) - sheet.height + my];
    if (key === 'sky')
      return [inside(width * 0.35), Math.max(10, layerBottom(game, game.camY, 26, 0.06) - sheet.height + my)];
    if (key === 'sun') return [width * 0.7 - 64 + mx, layerBottom(game, game.camY, -62, 0.08) - 64 + my];
    if (key === 'ground') return [inside(width * 0.2 + mx * 1.6), height - game.below + 8 + my * 0.5];
    if (key === 'logo') {
      const [x, y] = logoPlace(game);
      return [inside(x + mx), y + my];
    }
    if (key === 'dab')
      return [game.player.x - game.camX - sheet.width / 2 + mx, game.player.y - game.camY - sheet.height + my];
    for (const { key: name, x, y, width: span = sheet.width } of standing(game.level)) {
      const left = x - span / 2 - game.camX;
      if (name === key && left < width && left + span > 0)
        return [inside(left + (mx / sheet.width) * span), y - game.camY - sheet.height + my];
    }
  }

  draw(): void {
    const { game } = this;
    if (!game.atlas.has('cursor') || !game.type) return;
    for (const track of this.cursors) {
      const step = track.steps[Math.max(0, track.at)];
      const x = Math.round(track.x);
      const y = Math.round(track.y);
      const text = step.op.replace('_', ' ');
      const width = game.type.width(text) + 8;
      const row = [ROW.paint, ROW.paint + 1, ROW.paint + 3][this.cursors.indexOf(track) % 3];
      game.atlas.draw('cursor', 0, x, y, false, { paint: Paint.Always, row });
      const look = { paint: Paint.Always, row };
      // The arrow may point at the very edge, its label stays readable.
      const left = Math.min(x + 11, game.renderer.width - width - 2);
      game.renderer.rect(left, y + 14, width, 12, 1, look);
      game.renderer.rect(left + 1, y + 15, width - 2, 10, 9, look);
      game.type.draw(text, left + 4, y + 16, ROW.ink, false);
    }
  }
}

/** Top left corner of the logo in view pixels. */
export function logoPlace(game: Game): [number, number] {
  // The bar of the page covers the first 56 CSS pixels.
  const { width, height, scale } = game.renderer;
  const bar = (56 * Math.min(devicePixelRatio || 1, 3)) / scale;
  return [Math.round((width - 232) / 2), Math.round(width < 320 ? bar + (height - bar) * 0.09 : bar + 5)];
}
