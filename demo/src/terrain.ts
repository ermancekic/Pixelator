import type { Pictures } from './scene';
import { chooseTiles, drawBackdrop, drawTiles, fitArt } from './scene';
import { frameAt } from './art/picture';
import { TILE } from './game/level';
import { onLanguage, t } from './i18n';
import { onSight } from './sight';

/** The terrain the visitor starts with. Beyond its edges the outer columns continue. */
const PLAN = [
  '..........................',
  '..........................',
  '..........................',
  '.................#####....',
  '..####...........#...#....',
  '..#..#...........#####....',
  '..####........#....#......',
  '..............##..........',
  '######........###.....####',
  '#######..#################',
  '#######..#################',
];
const ROWS = PLAN.length;
/** What lies behind it: without the forest, whose dark crowns would hide the edges of the earth. */
const LANDSCAPE = ['clouds', 'mountains', 'hills'];
/** The column Dab stands in. */
const HOME = 11;
const KEYS = 5;
const TILES = 47;
/** Tiles per row of the tileset. */
const ACROSS = 8;

const byId = <T extends HTMLElement>(id: string) => document.getElementById(id) as T;
type Cell = [column: number, row: number];

/** The visitor paints ground, the editor's engine picks the tiles an agent drew for it. */
export class Terrain {
  private readonly canvas = byId<HTMLCanvasElement>('terrain');
  private readonly context = this.canvas.getContext('2d')!;
  private readonly back = document.createElement('canvas');
  private readonly cards: HTMLCanvasElement[] = [];
  private readonly accent = getComputedStyle(document.documentElement).getPropertyValue('--accent').trim() || 'white';
  /** What the visitor changed, by plan column and row. */
  private readonly changed = new Map<string, boolean>();
  private columns = 0;
  private tiles: number[] = [];
  private used = 0;
  private stale = true;
  private bare = true;
  private shown = '';
  private pointer: Cell | null = null;
  private keyboard: Cell = [HOME + 3, 5];
  private stroke: { fill: boolean; last: Cell; waiting: boolean } | null = null;
  private time = 0;
  private feet = -TILE;
  private speed = 0;
  private visible = false;

  constructor(
    private readonly pictures: Pictures,
    private readonly calm: boolean,
  ) {
    const { canvas } = this;
    onSight(canvas, ({ isIntersecting }) => (this.visible = isIntersecting));
    canvas.addEventListener('pointerdown', event => {
      if (event.button) return;
      const cell = this.cellAt(event);
      // A finger may be about to scroll the page: it paints once it moves sideways or lifts.
      this.stroke = { fill: !this.filled(...cell), last: cell, waiting: event.pointerType === 'touch' };
      canvas.setPointerCapture(event.pointerId);
      this.pointer = cell;
      if (!this.stroke.waiting) this.paint(cell);
    });
    canvas.addEventListener('pointermove', event => {
      const cell = this.cellAt(event);
      this.pointer = cell;
      if (!this.stroke || cell.join() === this.stroke.last.join()) return;
      if (this.stroke.waiting && cell[0] === this.stroke.last[0]) return;
      if (this.stroke.waiting) this.paint(this.stroke.last);
      this.stroke.waiting = false;
      this.line(this.stroke.last, cell);
      this.stroke.last = cell;
    });
    canvas.addEventListener('pointerup', event => {
      if (this.stroke?.waiting) this.paint(this.stroke.last);
      this.stroke = null;
      if (event.pointerType === 'touch') this.pointer = null;
    });
    canvas.addEventListener('pointercancel', () => {
      this.stroke = null;
      this.pointer = null;
    });
    canvas.addEventListener('pointerleave', () => {
      if (!this.stroke) this.pointer = null;
    });
    canvas.addEventListener('keydown', event => {
      const step = { ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, -1], ArrowDown: [0, 1] }[event.key];
      const [column, row] = this.keyboard;
      if (step) {
        this.keyboard = [
          Math.max(this.left, Math.min(this.left + this.columns - 1, column + step[0])),
          Math.max(0, Math.min(ROWS - 1, row + step[1])),
        ];
        this.pointer = null;
      } else if (event.key === ' ' || event.key === 'Enter') this.set(this.keyboard, !this.filled(column, row));
      else return;
      event.preventDefault();
    });
    byId('terrain-reset').addEventListener('click', () => {
      this.changed.clear();
      this.stale = true;
    });
    onLanguage(() => {
      canvas.setAttribute('aria-label', t('terrain'));
      this.count();
    });
  }

  /** First plan column on screen; the plan stays centered at every width. */
  private get left(): number {
    return Math.round((PLAN[0].length - this.columns) / 2);
  }
  private filled(column: number, row: number): boolean {
    if (row < 0) return false;
    const line = PLAN[Math.min(row, ROWS - 1)];
    return this.changed.get(`${column},${row}`) ?? line[Math.max(0, Math.min(line.length - 1, column))] === '#';
  }
  private cellAt(event: PointerEvent): Cell {
    const box = this.canvas.getBoundingClientRect();
    const size = (box.width / this.canvas.width) * TILE;
    const row = Math.floor((event.clientY - box.top) / size);
    return [Math.floor((event.clientX - box.left) / size) + this.left, Math.max(0, Math.min(ROWS - 1, row))];
  }
  private paint(cell: Cell): void {
    this.set(cell, this.stroke!.fill);
  }
  private line([x0, y0]: Cell, [x1, y1]: Cell): void {
    const steps = Math.max(Math.abs(x1 - x0), Math.abs(y1 - y0));
    for (let i = 1; i <= steps; i++)
      this.paint([Math.round(x0 + ((x1 - x0) * i) / steps), Math.round(y0 + ((y1 - y0) * i) / steps)]);
  }
  private set([column, row]: Cell, fill: boolean): void {
    this.changed.set(`${column},${row}`, fill);
    this.stale = true;
  }

  /** More art arrived: the landscape is drawn again, and the tileset is laid out as soon as it is there. */
  refresh(): void {
    this.bare = true;
    const sheet = this.pictures.get('ground');
    if (sheet && !this.cards.length) this.deal(sheet);
  }
  /** The tileset as cards: the drawn key tiles, then the ones the editor completed. */
  private deal(sheet: HTMLCanvasElement): void {
    for (let id = 0; id < TILES; id++) {
      const card = document.createElement('canvas');
      card.width = card.height = TILE;
      card
        .getContext('2d')!
        .drawImage(sheet, (id % ACROSS) * TILE, Math.floor(id / ACROSS) * TILE, TILE, TILE, 0, 0, TILE, TILE);
      this.cards.push(card);
    }
    byId('tiles-drawn').replaceChildren(...this.cards.slice(0, KEYS));
    byId('tiles-completed').replaceChildren(...this.cards.slice(KEYS));
  }
  private count(): void {
    if (this.used) byId('tiles-used').textContent = t('tilesUsed', { used: this.used, count: TILES });
  }

  private choose(): void {
    const art = this.pictures.arts.get('ground')!;
    this.tiles = chooseTiles(art, this.columns, ROWS, (x, y) => this.filled(x + this.left, y));
    const used = new Set(this.tiles.filter(id => id >= 0));
    this.cards.forEach((card, id) => card.classList.toggle('used', used.has(id)));
    this.used = used.size;
    this.count();
    this.stale = false;
    this.shown = '';
  }

  update(dt: number): void {
    const sheet = this.pictures.get('ground');
    // Laid out once before anyone scrolls here, so the page does not grow under a jump to a later section.
    if (!sheet || (!this.visible && this.columns)) return;
    const { canvas, context } = this;
    if (fitArt(canvas) || this.bare) {
      this.columns = Math.ceil(canvas.width / TILE);
      this.back.width = canvas.width;
      this.back.height = canvas.height;
      drawBackdrop(this.back.getContext('2d')!, this.pictures, canvas.width, (ROWS - 2) * TILE, LANDSCAPE);
      this.bare = false;
      this.stale = true;
    }
    if (this.stale) this.choose();
    this.time += dt;
    this.drop(dt);

    const dab = this.pictures.arts.get('dab');
    const falling = this.speed > 60;
    const frame = !dab || this.calm ? 0 : frameAt(dab, falling ? 'fall' : 'idle', this.time);
    const focused = canvas.matches(':focus-visible');
    const mark = this.pointer ?? (focused ? this.keyboard : null);
    const state = [frame, Math.round(this.feet), mark, focused].join(' ');
    if (state === this.shown) return;
    this.shown = state;
    context.drawImage(this.back, 0, 0);
    drawTiles(context, sheet, this.tiles, this.columns);
    const robot = this.pictures.get('dab', frame);
    if (robot) context.drawImage(robot, (HOME - this.left) * TILE + TILE / 2 - 28, Math.round(this.feet) - 48);
    if (mark) {
      context.strokeStyle = this.accent;
      context.strokeRect((mark[0] - this.left) * TILE + 0.5, mark[1] * TILE + 0.5, TILE - 1, TILE - 1);
    }
  }

  /** Dab stands on whatever ground lies in his column and falls when it goes. */
  private drop(dt: number): void {
    let row = 0;
    while (row < ROWS && !this.filled(HOME, row)) row++;
    const floor = row < ROWS ? row * TILE : (ROWS + 4) * TILE;
    this.speed += 900 * dt;
    this.feet += this.speed * dt;
    // Back from the pit he drops in from above.
    if (row < ROWS && this.feet > (ROWS + 1) * TILE) this.feet = -TILE;
    if (this.feet >= floor || this.calm) {
      this.feet = floor;
      this.speed = 0;
    }
  }
}
