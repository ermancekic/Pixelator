import { frameAt } from '../art/picture';
import type { PaintStep } from '../art/steps';
import { Atlas, type Cell, type Slot } from './atlas';
import { coats } from './coats';
import { HARBOR_NAMES } from './palette';
import { type Foot, PLACES, type Place, TILE, dice, footAt, has, water, wild } from './plan';
import type { Look, Renderer, Sky } from './renderer';
import type { Piece } from './worker';

/** Something that stands, walks, swims or flies in the town. */
export interface Thing {
  key: string;
  /** Middle of the lowest row in world pixels. */
  x: number;
  y: number;
  /** Pixels above the ground. */
  lift: number;
  flip: boolean;
  coat: number;
  tag: string;
  /** Seconds its animation has run. */
  time: number;
  flat?: boolean;
  /** Reflected by water below it. */
  mirror?: boolean;
  /** Stands or swims on water, where no shadow falls. */
  afloat?: boolean;
  /** 0 to 1; anything between lets the background through. */
  alpha: number;
  /** Drawn again right now. */
  sketch?: Sketch;
  /** Not there until an agent has drawn it. */
  pending?: boolean;
  /** How far its plan has grown, 0 to 1. */
  plan?: number;
  /** Does not react to the pointer. */
  ghost?: boolean;
  /** When its lights go on at dusk compared to the others, 0 to 1. */
  late?: number;
}
/** A footprint: a tile of the sheet "tracks". */
export interface Print {
  x: number;
  y: number;
  age: number;
  tile: number;
}
/** A drawing in progress: the picture so far lies in a slot of the atlas. */
interface Sketch {
  slot: Slot;
  steps: PaintStep[];
  at: number;
  seconds: number;
  length: number;
}
type Color = readonly [number, number, number];
const WARM: Color = [1, 0.57, 0.18];
const COOL: Color = [0.4, 0.62, 0.72];
const MARK: Color = [0.76, 0.906, 0.608];
const PLAN: Color = [0.29, 0.357, 0.565];
const WHITE = HARBOR_NAMES.indexOf('white');
/** Lamps that hang high and light a wide circle below. */
const POLES: Record<string, number> = { 'street-lamp': 66, 'lamp-double': 78, 'tram-stop': 60, 'town-tree': 110 };
/** What some things leave behind them: an effect, how far behind the middle, and how high above the lowest row. */
const TRAILS: Record<string, [effect: string, behind: number, up: number]> = {
  'sled-team': ['snow-puff', 88, 0],
  snowmobile: ['snow-puff', 22, 0],
  skier: ['snow-puff', 12, 1],
  'sled-kid': ['snow-puff', 13, 1],
  ferry: ['ripple', 112, -5],
  icebreaker: ['ripple', 100, -5],
  kayak: ['ripple', 22, -4],
  orca: ['ripple', 36, -4],
};
/** Fires and sparks burn by day too. */
const BURNING = /^(fire-bowl|campfire|welder|photographer)$/;
const SWAYING = /^(fir|birch|rowan|bush|dry-grass|treehouse)/;

export const thing = (key: string, x: number, y: number, more: Partial<Thing> = {}): Thing => ({
  key,
  x,
  y,
  lift: 0,
  flip: false,
  coat: 0,
  tag: '',
  time: 0,
  alpha: 1,
  ...more,
});
const fromPlace = ({ key, x, y, ...more }: Place, index: number): Thing =>
  thing(key, Math.round(x * TILE), Math.round(y * TILE), { ...more, time: (index * 0.37) % 5 });

/** Everything in the town, and how it is drawn. */
export class Town {
  readonly pieces = new Map<string, Piece>();
  readonly atlas: Atlas;
  /** What never moves. */
  readonly fixed: Thing[] = [];
  /** The ground nobody can walk on, because something stands there. */
  feet: Foot[] = [];
  /** What life.ts moves. */
  moving: Thing[] = [];
  /** The visitor's explorer and dog, which traffic waits for. */
  guests: Thing[] = [];
  /** Nothing is drawn yet: whatever has loaded shows as its plan. */
  planned = true;
  /** The things on screen from back to front, as last drawn. */
  visible: Thing[] = [];
  marked: Thing | null = null;
  /** Footprints of the visitor, the oldest first. */
  prints: readonly Print[] = [];
  /** Who has something to say to the visitor, and what. */
  bubble: { item: Thing; tag: string; time: number } | null = null;
  /** Ropes and wires between two points in the air. */
  readonly wires: [x0: number, y0: number, x1: number, y1: number, color: number][] = [];
  /** How far the wires have been pulled from post to post, 0 to 1. */
  strung = 0;
  /** Turned by the lighthouse. */
  private beam = 0;

  constructor(readonly renderer: Renderer) {
    this.atlas = new Atlas(renderer);
    renderer.uploadPalettes(coats());
    this.fixed.push(...PLACES.map(fromPlace));
  }

  add(piece: Piece): void {
    this.pieces.set(piece.key, piece);
    this.atlas.add(piece);
  }
  /** Plants the woods once every size is known. */
  plant(): void {
    const size = ({ key, flat }: Place) => {
      const piece = this.pieces.get(key);
      if (!piece || (piece.floating && !flat)) return null;
      return flat
        ? ([piece.width, piece.height] as const)
        : ([Math.max(piece.foot?.[1] ?? 0, piece.width * 0.8), piece.foot?.[2] ?? 6] as const);
    };
    this.fixed.push(...wild(size).map(fromPlace));
    for (const item of this.fixed) this.wet(item);
    this.feet = this.fixed.flatMap(item => {
      const piece = this.pieces.get(item.key);
      const foot = piece && !item.flat && !item.lift ? footAt(item, piece) : null;
      return foot ?? [];
    });
  }
  /** Notes whether a thing swims, or stands on ice or beside water that mirrors it. */
  wet(item: Thing): void {
    const at = (down: number) => water(Math.floor(item.x / TILE), Math.floor((item.y + down) / TILE));
    // Whoever cannot swim but is out at sea stands on a floe.
    item.afloat = at(-1) && this.pieces.get(item.key)?.floating === true;
    const ice = has('ice', Math.floor(item.x / TILE), Math.floor((item.y - 1) / TILE));
    item.mirror = !item.lift && (item.afloat || ice || (!at(-1) && (at(8) || at(20))));
  }

  /** The frame a thing shows now. */
  frame(item: Thing, piece = this.pieces.get(item.key)): number {
    const range = piece?.tags.find(tag => tag.name === item.tag) ?? piece?.tags[0];
    return piece && range ? frameAt(piece, range.name, item.time, range.loop) : 0;
  }
  /** Seconds one round of an animation takes. */
  duration(key: string, tag: string): number {
    const piece = this.pieces.get(key);
    const range = piece?.tags.find(item => item.name === tag);
    if (!piece || !range) return 1;
    let length = 0;
    for (let i = range.from; i <= range.to; i++) length += piece.frames[i].ms;
    return length / 1000;
  }

  /** The upper left corner of a thing's picture. */
  private corner(item: Thing, piece: Piece): [number, number] {
    return [Math.round(item.x - piece.width / 2), Math.round(item.y - piece.height - item.lift)];
  }

  draw(sky: Sky & { lamps: number }, time: number, dt: number): void {
    const { renderer, pieces } = this;
    const { left, top, width, height } = renderer;
    this.beam = (this.beam + dt * 0.7) % (Math.PI * 2);
    const seen: Thing[] = [];
    for (const list of this.planned ? [this.fixed] : [this.fixed, this.moving])
      for (const item of list) {
        // What is not drawn yet stands still.
        if (!item.pending && !item.sketch) item.time += dt;
        const piece = pieces.get(item.key);
        if (!piece) continue;
        const [x, y] = this.corner(item, piece);
        // Shadows and reflections reach further than the picture itself.
        if (
          x > left + width + 8 ||
          y > top + height + 60 ||
          x + piece.width < left - 120 ||
          y + piece.height * 2 < top - 40
        )
          continue;
        seen.push(item);
      }
    const order = (item: Thing) => (item.flat ? -1e6 : 0) + item.y + (item.lift > 60 ? 400 : 0);
    seen.sort((a, b) => order(a) - order(b) || a.x - b.x);
    this.visible = seen;
    const sea = this.atlas.cells.get('sea');
    if (sea) {
      const now = sea[Math.floor(time / 0.18) % sea.length];
      renderer.sea = [now.u, now.v];
    }
    let ground = true;
    for (const item of seen) {
      // Footprints lie above flat things and below everything that stands.
      if (ground && !item.flat) {
        ground = false;
        this.tracks();
      }
      this.show(item, sky, time, dt);
    }
    if (this.strung) this.strings();
    if (this.bubble) {
      const { item, tag, time: age } = this.bubble;
      const piece = pieces.get(item.key);
      const cells = this.atlas.cells.get('emote');
      if (!piece || !cells) return;
      const cell = cells[this.frame({ ...thing('emote', 0, 0, { tag }), time: age })];
      const [x, y] = this.corner(item, piece);
      renderer.sprite(x + Math.round(piece.width / 2) - 8 + cell.x, y - 17 + cell.y, cell, { lamp: 1 });
    }
  }
  private tracks(): void {
    for (const { x, y, age, tile } of this.prints) {
      const spot = this.atlas.tile('tracks', tile);
      if (spot) this.renderer.sprite(Math.round(x) - 8, Math.round(y) - 11, spot, { alpha: 1 - age / 24, flat: true });
    }
  }
  /** Draws the wires pixel by pixel, as the camera sees only a few of them. */
  private strings(): void {
    const { left, top, width, height } = this.renderer;
    for (const [x0, y0, x1, y1, color] of this.wires) {
      const steps = Math.max(Math.abs(x1 - x0), Math.abs(y1 - y0));
      const spot = this.atlas.ink(color);
      for (let i = 0; i <= steps * this.strung; i++) {
        const x = Math.round(x0 + ((x1 - x0) * i) / steps);
        const y = Math.round(y0 + ((y1 - y0) * i) / steps);
        if (x >= left && y >= top && x < left + width && y < top + height) this.renderer.sprite(x, y, spot);
      }
    }
  }

  private show(item: Thing, sky: Sky & { lamps: number }, time: number, dt: number): void {
    const { renderer } = this;
    const piece = this.pieces.get(item.key)!;
    const [x, y] = this.corner(item, piece);
    const base = y + piece.height;
    if (item.pending || this.planned) {
      const [cell] = this.atlas.cells.get(item.key)!;
      if (renderer.thawed(item.x, item.y)) item.plan = Math.min(1, (item.plan ?? 0) + dt * 2.2);
      const look = { flip: item.flip, plan: PLAN, alpha: item.plan ?? 0 };
      renderer.sprite(this.across(item, piece, cell, x), y + cell.y, cell, look);
      return;
    }
    if (item.sketch) {
      const { slot } = item.sketch;
      renderer.sprite(x, y, slot, { flip: item.flip, lamp: this.lit(item, sky.lamps), row: item.coat });
      return;
    }
    // Whoever is not out yet throws no shadow either.
    if (!item.alpha) return;
    const index = this.frame(item, piece);
    const cell = this.atlas.cells.get(item.key)![index];
    const lamp = this.lit(item, sky.lamps);
    const look: Look = {
      flip: item.flip,
      row: item.coat,
      lamp: BURNING.test(item.key) ? 1 : lamp,
      alpha: item.alpha,
      flat: item.flat,
    };
    if (SWAYING.test(item.key) && sky.wind)
      look.sway =
        sky.wind * (Math.sin(time * 1.1 + item.x * 0.031 + item.y * 0.017) * 1.1 + Math.sin(time * 2.7 + item.x) * 0.5);
    if (item === this.marked) look.mark = MARK;
    const at = this.across(item, piece, cell, x);
    renderer.sprite(at, y + cell.y, cell, look);
    if (item.mirror)
      renderer.sprite(at, base + (piece.height - cell.y - cell.height), cell, {
        ...look,
        mark: undefined,
        mirrored: true,
      });
    this.cast(item, piece, cell, at, x, y, sky);
    const trail = TRAILS[item.key];
    if (trail && item.alpha === 1)
      for (const step of [0, 1, 2])
        this.puff(
          trail[0],
          item.x + (item.flip ? 1 : -1) * (trail[1] + step * 9),
          item.y - trail[2],
          item.time + step * 0.23,
          { alpha: 0.9 - step * 0.28 },
        );
    if (lamp > 0) this.shine(item, piece, index, x, y, lamp);
    if (item.key.startsWith('iceberg')) this.sparkle(item, piece, x, y, time);
    if (piece.smoke) {
      const [sx, sy] = piece.smoke;
      this.puff('smoke', x + (item.flip ? piece.width - sx : sx), y + sy, item.time);
    }
  }
  /**
   * How far the lights of a thing are on. They do not go on everywhere at the same moment, but what drives or walks keeps
   * the moment of the place where it was first seen: a new one with every step would make its lights flicker.
   */
  private lit(item: Thing, lamps: number): number {
    item.late ??= dice(Math.round(item.x), Math.round(item.y), 41);
    const share = Math.max(0, Math.min(1, (lamps - item.late * 0.5) / 0.5));
    return share * share * (3 - 2 * share);
  }
  /** Now and then ice catches the light in one of its white spots. */
  private sparkle(item: Thing, piece: Piece, x: number, y: number, time: number): void {
    const beat = time / 1.9 + item.x * 0.013;
    const turn = Math.floor(beat);
    const { width, height, pixels, x: cx, y: cy } = piece.frames[0];
    for (let attempt = 0; attempt < 5; attempt++) {
      const px = Math.floor(dice(turn, attempt, 31) * width);
      const py = Math.floor(dice(turn, attempt, 32) * height * 0.8);
      if (pixels[py * width + px] !== WHITE) continue;
      const at = item.flip ? piece.width - 1 - cx - px : cx + px;
      this.puff('glint', x + at + 0.5, y + cy + py + 5, (beat - turn) * 1.9, { lamp: 1 });
      return;
    }
  }
  private across(item: Thing, piece: Piece, cell: Cell, x: number): number {
    return x + (item.flip ? piece.width - cell.x - cell.width : cell.x);
  }
  /** A looping effect without shadow or light, standing on a point. */
  puff(key: string, x: number, y: number, time: number, look: Look = {}): void {
    const piece = this.pieces.get(key);
    const cells = this.atlas.cells.get(key);
    if (!piece || !cells) return;
    const cell = cells[this.frame({ ...thing(key, 0, 0), time }, piece)];
    this.renderer.sprite(Math.round(x - piece.width / 2) + cell.x, Math.round(y) - piece.height + cell.y, cell, look);
  }

  private cast(item: Thing, piece: Piece, cell: Cell, at: number, x: number, y: number, sky: Sky): void {
    if (item.flat || (item.afloat && !item.lift) || (piece.floating && !item.lift)) return;
    const { renderer } = this;
    const [dx, dy] = sky.lean;
    const base = y + piece.height;
    if (item.lift) {
      renderer.shadow(at + item.lift * dx * 0.4, y + cell.y + item.lift, cell, item.flip);
      return;
    }
    const [fx, fw, depth] = piece.foot ?? [0, piece.width, 6];
    if (depth < 16) {
      renderer.shadow(at, base - cell.height - Math.min(3, depth / 3), cell, item.flip);
      return;
    }
    const tall = Math.min(110, piece.height - depth * 0.8) * 0.62;
    const foot = x + (item.flip ? piece.width - fx - fw : fx);
    renderer.block(foot, base - depth, fw, depth - 1, tall * dx, tall * dy);
  }

  private shine(item: Thing, piece: Piece, index: number, x: number, y: number, power: number): void {
    const { renderer } = this;
    const base = y + piece.height;
    const pole = POLES[item.key];
    if (pole) renderer.light(item.x, base - 2, pole, WARM, 0.85 * power);
    const { lamps } = piece.frames[index];
    // Many windows side by side share the light they throw on the snow.
    const low = lamps.filter(lamp => piece.height - lamp.y < 46).length;
    const share = 0.5 / Math.max(1, Math.sqrt(low / 1.6));
    for (const lamp of lamps) {
      const lx = x + (item.flip ? piece.width - lamp.x : lamp.x);
      const ly = y + lamp.y;
      const size = Math.sqrt(lamp.area);
      renderer.light(lx, ly, 6 + size * 1.7, WARM, 0.34 * power, 1);
      // What shines on the ground floor falls on the snow before the wall.
      if (!pole && !item.lift && piece.height - lamp.y < 46 && !item.afloat)
        renderer.light(lx, base + 3, 15 + size * 2.4, WARM, share * power);
    }
    if (item.key === 'lighthouse') {
      const [room] = piece.frames[index].lamps;
      if (!room) return;
      const lx = x + (item.flip ? piece.width - room.x : room.x);
      for (const turn of [0, Math.PI]) {
        const angle = ((this.beam + turn) % (Math.PI * 2)) + 0.0001;
        renderer.light(lx, y + room.y, 560, COOL, 1.1 * power, -angle);
      }
      renderer.light(lx, y + room.y, 60, WARM, 0.9 * power, 1);
    }
  }

  /** The thing under a point of the world, the frontmost first. */
  at(x: number, y: number): Thing | null {
    if (this.planned) return null;
    for (let i = this.visible.length - 1; i >= 0; i--) {
      const item = this.visible[i];
      if (item.ghost || item.pending || item.alpha < 0.5) continue;
      const piece = this.pieces.get(item.key)!;
      const cel = piece.frames[this.frame(item, piece)];
      const [left, top] = this.corner(item, piece);
      let px = Math.floor(x) - left;
      if (item.flip) px = piece.width - 1 - px;
      const [cx, cy] = [px - cel.x, Math.floor(y) - top - cel.y];
      if (cx >= 0 && cy >= 0 && cx < cel.width && cy < cel.height && cel.pixels[cy * cel.width + cx]) return item;
    }
    return null;
  }

  /** Starts to draw a thing again; false if it is too large or everything is busy. */
  sketch(item: Thing, steps: PaintStep[], length: number): boolean {
    const piece = this.pieces.get(item.key);
    if (!piece || !steps.length || item.sketch) return false;
    const slot = this.atlas.borrow(piece.width, piece.height);
    if (!slot) return false;
    item.sketch = { slot, steps, at: -1, seconds: 0, length };
    item.pending = false;
    return true;
  }
  /** Moves a drawing on; returns its current step, or null once the thing is finished. */
  progress(item: Thing, dt: number): PaintStep | null {
    const { sketch } = item;
    if (!sketch) return null;
    sketch.seconds += dt;
    const at = Math.min(sketch.steps.length - 1, Math.floor((sketch.seconds / sketch.length) * sketch.steps.length));
    if (at !== sketch.at) {
      sketch.at = at;
      const { slot } = sketch;
      this.renderer.uploadIndices(slot.u, slot.v, slot.width, slot.height, sketch.steps[at].pixels);
    }
    if (sketch.seconds >= sketch.length) {
      this.atlas.release(sketch.slot);
      item.sketch = undefined;
      item.time = 0;
      item.alpha = 1;
      return null;
    }
    return sketch.steps[at];
  }
  /** Where a changed box of a drawing is in the world. */
  spot(item: Thing, [bx, by, width, height]: PaintStep['box']): [number, number] {
    const piece = this.pieces.get(item.key)!;
    const [x, y] = this.corner(item, piece);
    const mx = bx + width / 2;
    return [x + (item.flip ? piece.width - mx : mx), y + by + height / 2];
  }
}
