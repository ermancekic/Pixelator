import { frameAt, picture, rgb } from './art/picture';
import { TILE } from './game/level';
import { ROW } from './game/looks';
import type { Pictures } from './scene';
import { chooseTiles, drawBackdrop, drawTiles, fitArt } from './scene';
import { onSight } from './sight';

/** The end of the page: the Eraser sleeps, the world has its color, and Dab wears what the visitor chose. */
export class Closing {
  private readonly canvas = document.getElementById('closing') as HTMLCanvasElement;
  private readonly back = document.createElement('canvas');
  private readonly slimes: HTMLCanvasElement[][] = [];
  private visible = false;
  private stale = true;
  private shown = '';
  private time = 0;

  constructor(
    private readonly pictures: Pictures,
    private readonly rows: () => string[][],
    private readonly calm: boolean,
  ) {
    onSight(this.canvas, ({ isIntersecting }) => {
      this.visible = isIntersecting;
      this.shown = '';
    });
  }
  /** Draws again once more art arrived. */
  refresh(): void {
    this.stale = true;
  }

  private set(): void {
    const { pictures, canvas, back } = this;
    back.width = canvas.width;
    back.height = canvas.height;
    const context = back.getContext('2d')!;
    const ground = canvas.height - TILE * 2;
    drawBackdrop(context, pictures, canvas.width, ground);
    const stand = (key: string, x: number, frame = 0) => {
      const image = pictures.get(key, frame);
      if (image) context.drawImage(image, Math.round(x - image.width / 2), ground - image.height + 1);
    };
    const middle = canvas.width / 2;
    stand('tree', middle - 128);
    stand('crayons', middle + 172);
    // In the gaps between the others: half hidden, a plant looks like a part of whoever stands before it.
    [-222, -190, -206, 141, 206, 222, 240].forEach((x, index) => stand('flora', middle + x, index));
    const sheet = pictures.get('ground');
    const columns = Math.ceil(canvas.width / TILE);
    if (sheet)
      drawTiles(
        context,
        sheet,
        chooseTiles(pictures.arts.get('ground')!, columns, 2, (_, y) => y >= 0),
        columns,
        0,
        ground,
      );
    this.stale = false;
    this.shown = '';
  }

  update(dt: number): void {
    const { pictures, canvas } = this;
    const slime = pictures.arts.get('slime');
    const dab = pictures.arts.get('dab');
    if (!this.visible || !slime || !dab) return;
    this.time += dt;
    if (fitArt(canvas) || this.stale) this.set();
    const time = this.calm ? 0 : this.time;
    const colors = this.rows();
    const frame = frameAt(dab, 'idle', time);
    const breath = Math.sin(time * 2) > 0 ? 1 : 0;
    const hops = [0, 1, 2].map(index => frameAt(slime, 'cheer', time * 0.4 + index * 0.11));
    const state = [frame, breath, hops, colors[ROW.hero]].join(' ');
    if (state === this.shown) return;
    this.shown = state;
    if (!this.slimes.length)
      for (const look of [1, 2, 3])
        this.slimes.push(slime.frames.map((_, index) => picture(slime, index, rgb(colors[ROW.slime + look]))));
    const context = canvas.getContext('2d')!;
    const ground = canvas.height - TILE * 2;
    const middle = Math.round(canvas.width / 2);
    context.drawImage(this.back, 0, 0);
    const sleeper = pictures.get('sleeper');
    if (sleeper) context.drawImage(sleeper, middle - 56, ground - 95 + breath);
    context.drawImage(picture(dab, frame, rgb(colors[ROW.hero])), Math.max(2, middle - 112), ground - 47);
    hops.forEach((hop, index) => context.drawImage(this.slimes[index][hop], middle + 58 + index * 26, ground - 23));
  }
}
