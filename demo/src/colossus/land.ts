import { dice } from '../world/plan';
import { type Picture, type Pictures, remake } from './pictures';

/** The lands of the game in the order of the journey, with the color of their air. */
export const LANDS = {
  meadow: [222, 224, 191],
  highland: [201, 214, 230],
  ruins: [235, 217, 184],
  desert: [247, 237, 212],
  fungal: [240, 235, 217],
  sea: [230, 235, 235],
} as const;
export type Land = keyof typeof LANDS;

/**
 * A plane of the landscape as the game stacks them. `parallax`: how fast it passes, 1 is the road. `foot`: pixels from the
 * walking line up to its last row, which goes on `below`. `air`: how much haze lies before it, at the foot and at the top.
 */
interface Plane {
  key: string;
  parallax: number;
  foot: number;
  below?: number;
  air?: readonly [foot: number, top: number];
  /** Pixels per second it moves by itself. */
  drift?: number;
  slip?: number;
}
const BEHIND: readonly Plane[] = [
  { key: 'dome', parallax: 0, foot: 17, below: 40 },
  { key: 'peaks', parallax: 0.02, foot: 57, air: [0.36, 0.06] },
  { key: 'mist', parallax: 0.035, foot: 60, drift: 1.6 },
  { key: 'range', parallax: 0.05, foot: 57, below: 40, air: [0.3, 0.03] },
  { key: 'hills', parallax: 0.14, foot: 27, below: 40, air: [0.24, 0.04] },
  { key: 'mist', parallax: 0.2, foot: 30, drift: 3.4 },
  { key: 'copse', parallax: 0.3, foot: 32, below: 30, air: [0.13, 0] },
  { key: 'pasture', parallax: 0.55, foot: 0, below: 20, air: [0.05, 0] },
  { key: 'ground', parallax: 1, foot: -32, below: 30 },
];
const BEFORE: readonly Plane[] = [
  { key: 'fore', parallax: 1.16, foot: -46, below: 16, slip: 137 },
  { key: 'fore', parallax: 1.35, foot: -56 },
];
/** The wonder of a land stands behind its front hills. */
const WONDER = { parallax: 0.09, foot: 54, before: 'hills' } as const;
/** Groves beside the road, and the small things along it. */
const GROVE = 300;
const LITTER = 34;

export class Scenery {
  constructor(private readonly pictures: Pictures) {}

  async load(land: Land): Promise<void> {
    await this.pictures.load(land);
    for (const plane of [...BEHIND, ...BEFORE]) this.bake(land, plane);
  }
  /** Puts the air before a plane and lets its last row go on, once. */
  private bake(land: Land, { key, foot, below = 0, air }: Plane): void {
    const image = this.pictures.get(`${land}/${key}`);
    const name = `${land}/${key} ${foot}`;
    if (this.pictures.get(name)) return;
    const { width, height } = image;
    const baked = remake(width, height + below, context => {
      context.drawImage(image, 0, 0);
      if (below) context.drawImage(image, 0, height - 1, width, 1, 0, height, width, below);
      if (!air) return;
      const color = LANDS[land].join(' ');
      const haze = context.createLinearGradient(0, 0, 0, height);
      haze.addColorStop(0, `rgb(${color} / ${air[1]})`);
      haze.addColorStop(1, `rgb(${color} / ${air[0]})`);
      context.globalCompositeOperation = 'source-atop';
      context.fillStyle = haze;
      context.fillRect(0, 0, width, height + below);
    });
    this.pictures.set(name, baked);
  }

  /**
   * One land on a picture as wide as `width`. `way`: pixels walked; `middle`: column of the beast, `ground`: row of the
   * walking line. `front`: what lies before the beast instead of what is behind it.
   */
  draw(
    context: CanvasRenderingContext2D,
    land: Land,
    way: number,
    time: number,
    middle: number,
    ground: number,
    front: boolean,
  ): void {
    const { width } = context.canvas;
    for (const { key, parallax, foot, below = 0, drift = 0, slip = 0 } of front ? BEFORE : BEHIND) {
      if (key === WONDER.before) {
        const wonder = this.pictures.get(`${land}/wonder-0`);
        // It comes once in a while, and the first time it is already there.
        const round = width + wonder.width * 2;
        const start = Math.min(width - 130, middle + 400) - wonder.width / 2;
        const x =
          ((start + wonder.width - way * WONDER.parallax) % round) +
          (way * WONDER.parallax > start + wonder.width ? round : 0);
        context.drawImage(wonder, Math.round(x) - wonder.width, ground - WONDER.foot - wonder.height);
      }
      const image = this.pictures.get(`${land}/${key} ${foot}`);
      const gone = Math.round(way * parallax + time * drift + slip) % image.width;
      for (let x = -gone; x < width; x += image.width)
        context.drawImage(image, x, ground - foot - image.height + below);
    }
    this.wayside(context, land, Math.round(way) - middle, ground, front);
  }
  /** What stands along the road: the same place always holds the same thing. */
  private wayside(context: CanvasRenderingContext2D, land: Land, left: number, ground: number, front: boolean): void {
    const { width } = context.canvas;
    const put = (image: Picture, frame: number, wide: number, x: number, y: number) =>
      context.drawImage(
        image,
        frame * wide,
        0,
        wide,
        image.height,
        x - left - wide / 2,
        y - image.height,
        wide,
        image.height,
      );
    if (!front)
      for (let cell = Math.floor(left / GROVE) - 1; cell * GROVE < left + width + GROVE; cell++) {
        const image = this.pictures.get(`${land}/grove-${dice(cell, 1, 51) < 0.5 ? 0 : 1}.sheet`);
        put(image, 0, image.width / 3, Math.round((cell + 0.25 + dice(cell, 2, 51) * 0.5) * GROVE), ground - 4);
      }
    const things = this.pictures.get(`${land}/props.sheet`);
    for (let cell = Math.floor(left / LITTER) - 1; cell * LITTER < left + width + LITTER; cell++) {
      if (dice(cell, 1, 52) > 0.5 || dice(cell, 2, 52) < 0.35 !== front) continue;
      const kind = Math.floor(dice(cell, 3, 52) * (things.width / 32));
      put(things, kind, 32, Math.round((cell + dice(cell, 4, 52)) * LITTER), ground + (front ? 14 : -7));
    }
  }
}
