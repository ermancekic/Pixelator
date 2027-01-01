import type { Pictures } from './pictures';

/**
 * The beast of Colossus with the town on its back, put together and moved like in the game: two bones per leg, feet that
 * stand still on the ground, and a back that bends in strips. Its middle on the ground is the origin, y points down.
 */
type Point = readonly [x: number, y: number];
type Context = CanvasRenderingContext2D;

const TAU = Math.PI * 2;
const DEGREE = Math.PI / 180;
const clamp = (value: number, low: number, high: number) => Math.max(low, Math.min(high, value));
const lerp = (a: number, b: number, share: number) => a + (b - a) * share;
const part = (value: number) => value - Math.floor(value);
const smoothstep = (from: number, to: number, value: number) => {
  const share = clamp((value - from) / (to - from), 0, 1);
  return share * share * (3 - 2 * share);
};

/** Units per second, and what follows from that for the walk. */
export const SPEED = 18;
const STRIDE = 48 + 1.25 * SPEED;
/** Part of a stride each foot stands on the ground. */
const STANCE = 0.75 - 0.12 * (SPEED / 32);
/** How strongly the walk shows in the body. */
const VIGOR = 0.35 + 0.65 * (SPEED / 32);

/** From the picture of the trunk to the middle on the ground. */
const LEFT = -188;
const TOP = -184;
const BACK = -160;
/** Half the length of the town; the back is this many pixels lower at its ends. */
const REACH = 160;
const BEND = 12;
/** The trunk bends in upright strips this wide. */
const STRIP = 4;
const STRIPS = 94;
const [HIND, FORE] = [-110, 118];

const NECK: Point = [336, 62];
const TAIL: Point = [22, 66];
/** A foot: its joint on the trunk, whether it is a foreleg, near the eye, and how far it is behind in the stride. */
const FEET = [
  { hip: [318, 92], fore: true, near: false, delay: 0.75 },
  { hip: [94, 90], fore: false, near: false, delay: 0.5 },
  { hip: [76, 94], fore: false, near: true, delay: 0 },
  { hip: [300, 96], fore: true, near: true, delay: 0.25 },
] as const;
const SHANK = 48;
const SOLE: Point = [24, 58];
const LEGS = {
  fore: { upper: 'beast/fore-upper', lower: 'beast/fore-lower', hip: [32, 16], knee: [32, 60], bend: 1 },
  hind: { upper: 'beast/hind-upper', lower: 'beast/hind-lower', hip: [38, 16], knee: [30, 62], bend: -1 },
} as const;
/** The far legs lie in the shade of the body. */
export const FAR_TINT = '#8f7d99';

/** A building: its picture, its middle, the floor it stands on (1: the decks), and the milliseconds of its frames. */
interface Building {
  key: string;
  x: number;
  floor: 0 | 1;
  width: number;
  /** The frames it plays, and how long each takes. */
  frames?: readonly number[];
  ms?: number;
}
const DECK = 50;
const TOWN: readonly Building[] = [
  { key: 'lift.sheet', x: -144, floor: 0, width: 32, frames: [0, 1, 2, 3], ms: 120 },
  { key: 'tent.sheet', x: -112, floor: 0, width: 32, frames: [0, 1, 2, 3], ms: 160 },
  { key: 'tent.sheet', x: -78, floor: 0, width: 32, frames: [2, 3, 0, 1], ms: 160 },
  { key: 'hearth.sheet', x: -24, floor: 0, width: 48, frames: [0, 1, 2, 3], ms: 120 },
  { key: 'tent.sheet', x: 18, floor: 0, width: 32, frames: [1, 2, 3, 0], ms: 160 },
  { key: 'kitchen.sheet', x: 64, floor: 0, width: 48, frames: [0, 1, 2, 3], ms: 140 },
  { key: 'tent.sheet', x: 108, floor: 0, width: 32, frames: [3, 0, 1, 2], ms: 160 },
  { key: 'lookout.sheet', x: 142, floor: 0, width: 32, frames: [0, 1, 2, 3], ms: 170 },
  { key: 'house', x: -128, floor: 1, width: 48 },
  { key: 'store.sheet', x: -24, floor: 1, width: 48, frames: [3], ms: 1000 },
  { key: 'lodge.sheet', x: 24, floor: 1, width: 48, frames: [0, 1], ms: 700 },
  { key: 'drum.sheet', x: 64, floor: 1, width: 32, frames: [0, 0, 1, 2, 3, 4], ms: 150 },
];
/** Middles of the decks, each 64 wide. */
const DECKS = [-128, -16, 48];
/** Who walks where on the back or on a deck. */
const PEOPLE = [
  { key: 'idle-0.sheet', from: -96, to: -46, floor: 0, pace: 9, start: 0 },
  { key: 'keeper-1.sheet', from: 84, to: 128, floor: 0, pace: 8, start: 3 },
  { key: 'scout-2.sheet', from: -44, to: 74, floor: 1, pace: 11, start: 20 },
  { key: 'idle-1.sheet', from: -4, to: 40, floor: 0, pace: 7, start: 11 },
] as const;

/** Hips or shoulders, which every step shakes a little. */
class Jolt {
  value = 0;
  private velocity = 0;
  kick(velocity: number): void {
    this.velocity += velocity;
  }
  update(dt: number): void {
    const pull = TAU * 2.3;
    this.velocity += (-pull * pull * this.value - 0.8 * pull * this.velocity) * dt;
    this.value += this.velocity * dt;
  }
}

/** Where a point of a picture ends up when it turns around its anchor at (x, y). */
function turned(x: number, y: number, anchor: Point, spot: Point, angle: number): Point {
  const [dx, dy] = [spot[0] - anchor[0], spot[1] - anchor[1]];
  const [cos, sin] = [Math.cos(angle), Math.sin(angle)];
  return [x + dx * cos - dy * sin, y + dx * sin + dy * cos];
}

export class Beast {
  private phase = 0;
  private time = 0;
  private vigor = VIGOR;
  private readonly hind = new Jolt();
  private readonly fore = new Jolt();
  /** Pixels each strip of the trunk is lower than in its picture, and how far the fur swings at its hem. */
  private readonly exact = new Float32Array(STRIPS);
  private readonly shift = new Int16Array(STRIPS);
  private readonly hang = new Float32Array(STRIPS);

  constructor(private readonly pictures: Pictures) {
    this.bend();
  }

  /** With reduced motion it simply stands there. */
  rest(): void {
    this.vigor = 0;
    this.bend();
  }
  update(dt: number): void {
    const before = this.phase;
    this.phase += (SPEED * dt) / STRIDE;
    this.time += dt;
    for (const { delay, fore } of FEET)
      if (Math.floor(this.phase - delay) > Math.floor(before - delay)) (fore ? this.fore : this.hind).kick(23);
    // A spring on the coarse clock of a busy page would fly apart.
    for (let left = dt; left > 0; left -= 1 / 120)
      for (const jolt of [this.hind, this.fore]) jolt.update(Math.min(left, 1 / 120));
    this.bend();
  }

  /** The line of the back: every step lifts the body over the standing leg, and the breath lifts it in the middle. */
  private bend(): void {
    const { phase, time, vigor } = this;
    const breath = Math.sin(time * 0.3 * TAU) * 1.2;
    for (let i = 0; i < STRIPS; i++) {
      const x = (i + 0.5) * STRIP + LEFT;
      const along = (x - HIND) / (FORE - HIND);
      const step = phase - STANCE / 2 - 0.25 * along;
      const belly = 1 - (2 * clamp(along, 0, 1) - 1) ** 2;
      this.exact[i] =
        3.5 * vigor +
        lerp(this.hind.value, this.fore.value, clamp(along, -0.25, 1.25)) -
        vigor * (2.1 * Math.cos(2 * TAU * step) + 1.3 * Math.cos(TAU * step)) -
        belly * breath;
      this.shift[i] = Math.round(this.exact[i]);
      this.hang[i] =
        2.4 * vigor * Math.sin(TAU * (2 * phase - 0.5 * along) - 1.1) +
        1.4 * Math.sin(time * 3.1 + x * 0.04) +
        1.6 * Math.sin(time * 1.3 + x * 0.055);
    }
  }
  private strip(x: number): number {
    return clamp(Math.floor((x - LEFT) / STRIP), 0, STRIPS - 1);
  }
  private surface(x: number): number {
    return Math.round(BACK + BEND * (x / REACH) ** 2) + this.shift[this.strip(x)];
  }

  /** Something that lies on the trunk and bends with it. `loose`: how much its hem swings. */
  private fur(context: Context, key: string, [left, top]: Point, loose: number): void {
    const image = this.pictures.get(key);
    const { width, height } = image;
    for (let x = 0; x < width; x += STRIP) {
      const strip = Math.floor((left + x) / STRIP);
      const [shift, hang] = [this.shift[strip], this.hang[strip] * loose];
      const slide = (row: number) => Math.round(hang * (row / height) ** 2);
      // Rows that slide equally far go together.
      for (let from = 0; from < height;) {
        const offset = slide(from);
        let to = from + 1;
        while (to < height && slide(to) === offset) to++;
        const source = clamp(x - offset, 0, width - STRIP);
        context.drawImage(
          image,
          source,
          from,
          STRIP,
          to - from,
          LEFT + left + x,
          TOP + top + from + shift,
          STRIP,
          to - from,
        );
        from = to;
      }
    }
  }
  /** A stiff part that turns around its joint. `skew`: its rows only slide, which keeps a sole flat on the ground. */
  private limb(context: Context, key: string, x: number, y: number, anchor: Point, angle: number, skew = 0, frame = 0) {
    const image = this.pictures.get(key);
    const width = key.endsWith('.sheet') ? 128 : image.width;
    const [cos, sin] = [Math.cos(angle), Math.sin(angle)];
    context.save();
    context.transform(
      lerp(cos, 1, skew),
      lerp(sin, 0, skew),
      lerp(-sin, -Math.tan(angle), skew),
      lerp(cos, 1, skew),
      Math.round(x),
      Math.round(y),
    );
    context.drawImage(image, frame * width, 0, width, image.height, -anchor[0], -anchor[1], width, image.height);
    context.restore();
  }

  /** Where a foot is, from the middle of the beast: it stands on the ground, which moves past, or swings ahead. */
  private foot(hip: number, delay: number): { x: number; lift: number } {
    if (!this.vigor) return { x: hip - 2, lift: 0 };
    const now = part(this.phase - delay);
    if (now < STANCE) return { x: hip - 2 + (STANCE / 2 - now) * STRIDE, lift: 0 };
    const swing = (now - STANCE) / (1 - STANCE);
    const high = swing < 0.45 ? Math.sin(((swing / 0.45) * TAU) / 4) : 1 - ((swing - 0.45) / 0.55) ** 2.6;
    return {
      x: hip - 2 + (smoothstep(0.06, 0.94, swing) - STANCE / 2 - swing * (1 - STANCE)) * STRIDE,
      lift: high * (7 + 0.14 * SPEED),
    };
  }
  private leg(context: Context, { hip, fore, near, delay }: (typeof FEET)[number]): void {
    const leg = fore ? LEGS.fore : LEGS.hind;
    const hipX = hip[0] + LEFT;
    const hipY = hip[1] + TOP + this.exact[this.strip(hipX)];
    const { x, lift } = this.foot(hipX, delay);
    const thigh = Math.hypot(leg.knee[0] - leg.hip[0], leg.knee[1] - leg.hip[1]);
    // The chain is solved from the sole up, so a standing foot never leaves its spot.
    const lean = (y: number) => {
      const length = clamp(Math.hypot(hipX - x, hipY - y), Math.abs(thigh - SHANK) + 4, thigh + SHANK - 0.1);
      const opening = (SHANK ** 2 + length ** 2 - thigh ** 2) / (2 * SHANK * length);
      return Math.atan2(hipX - x, y - hipY) + leg.bend * Math.acos(clamp(opening, -1, 1));
    };
    let y = (near ? 3 : -4) - lift;
    y -= Math.min(8, 14 * Math.abs(Math.sin(lean(y)))) * smoothstep(0, 5, lift);
    const shank = lean(y);
    const [kneeX, kneeY] = [x + Math.sin(shank) * SHANK, y - Math.cos(shank) * SHANK];
    const upright = 1 - smoothstep(0.4, 0.7, Math.abs(shank));
    // A hoof would point at the sky in mid-step; the fur hides that it turns less than the bone.
    const angle = lerp(shank, clamp(shank * 0.8, -0.62, 0.62), smoothstep(0, 5, lift));
    const shade = near ? '' : ' far';
    this.limb(context, leg.lower + shade, x, y, SOLE, angle, upright * (1 - smoothstep(0, 3, lift)));
    const rest = Math.atan2(leg.hip[0] - leg.knee[0], leg.knee[1] - leg.hip[1]);
    this.limb(context, leg.upper + shade, hipX, hipY, leg.hip, -Math.atan2(kneeX - hipX, kneeY - hipY) - rest);
  }

  private building(context: Context, { key, x, floor, width, frames = [0], ms = 1000 }: Building): void {
    const image = this.pictures.get(`town/${key}`);
    const frame = frames[Math.floor((this.time * 1000) / ms) % frames.length];
    const y = this.surface(x) - floor * DECK - image.height;
    context.drawImage(image, frame * width, 0, width, image.height, x - width / 2, y, width, image.height);
  }
  private person(context: Context, { key, from, to, floor, pace, start }: (typeof PEOPLE)[number]): void {
    const way = (this.time + start) * pace;
    const length = to - from;
    // At both ends they stand for a while.
    const wait = pace * 4;
    const at = way % (2 * (length + wait));
    const back = at > length + wait;
    const gone = Math.min(length, back ? at - length - wait : at);
    const walks = gone < length;
    const x = Math.round(back ? to - gone : from + gone);
    const frame = walks ? 2 + (Math.floor(this.time * 8) % 4) : Math.floor(this.time * 1.8 + start) % 2;
    const y = this.surface(x) - floor * DECK - 16;
    context.save();
    context.translate(x, y);
    if (back) context.scale(-1, 1);
    context.drawImage(this.pictures.get(`town/${key}`), frame * 16, 0, 16, 16, -8, 0, 16, 16);
    context.restore();
  }

  /** Draws it around (x, y), its middle on the ground. */
  draw(context: Context, x: number, y: number): void {
    const { phase, time, vigor } = this;
    context.save();
    context.translate(x, y);
    context.fillStyle = 'rgb(38 24 46 / 0.3)';
    for (let row = -5; row <= 6; row++) {
      const half = Math.round(196 * Math.sqrt(1 - (row / 6.5) ** 2));
      context.fillRect(6 - half, row, half * 2, 1);
    }
    for (const foot of FEET) this.leg(context, foot);

    const lash = Math.max(0, Math.sin(time * 0.9)) ** 6 * 20;
    const swing = (at: number) => (4 + 7 * vigor * Math.sin(TAU * at) + lash) * DEGREE;
    const [tailX, tailY] = [TAIL[0] + LEFT, TAIL[1] + TOP + this.exact[this.strip(TAIL[0] + LEFT)]];
    this.limb(context, 'beast/tail', tailX, tailY, [24, 8], swing(phase));
    const [tuftX, tuftY] = turned(tailX, tailY, [24, 8], [12, 56], swing(phase));
    this.limb(context, 'beast/tuft', tuftX, tuftY, [16, 6], swing(phase - 0.1) * 1.7);

    this.fur(context, 'beast/torso', [0, 0], 0.25);
    // The head goes down as each fore foot takes the weight, the skull a moment later.
    const neck = 3.6 * DEGREE * vigor * Math.cos(TAU * 2 * (phase - 0.32));
    const head = (2 - 2.4 * vigor * Math.cos(TAU * 2 * (phase - 0.4))) * DEGREE;
    const [neckX, neckY] = [NECK[0] + LEFT, NECK[1] + TOP + this.exact[this.strip(NECK[0] + LEFT)]];
    this.limb(context, 'beast/neck', neckX, neckY, [28, 52], neck);
    const [headX, headY] = turned(neckX, neckY, [28, 52], [80, 44], neck);
    // Now and then it blinks.
    this.limb(context, 'beast/head.sheet', headX, headY, [30, 56], head, 0, time % 4.3 > 4.15 ? 1 : 0);
    const [earX, earY] = turned(headX, headY, [30, 56], [40, 50], head);
    const twitch = Math.max(0, Math.sin(time * 1.7)) ** 24 * Math.sin(time * 26) * 9;
    this.limb(context, 'beast/ear', earX, earY, [31, 8], head * 0.4 - (neck + twitch * DEGREE) * 1.2);

    for (const building of TOWN) this.building(context, building);
    for (const person of PEOPLE) this.person(context, person);
    for (const deck of DECKS) this.building(context, { key: 'deck', x: deck, floor: 0, width: 64 });
    this.fur(context, 'beast/fringe', [0, 88], 1);
    this.fur(context, 'beast/blanket', [140, 30], 0.5);
    this.fur(context, 'beast/ridge', [0, 12], 0);
    context.restore();
  }
}
