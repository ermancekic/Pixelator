import { bounds, frameAt, paintImage, rgb, toImage } from './art/picture';
import type { Art } from './art/worker';
import { HERO_DEFAULT, type HeroColors, ROW, palettes } from './game/looks';
import { onLanguage, t } from './i18n';
import { onSight } from './sight';

const byId = <T extends HTMLElement>(id: string) => document.getElementById(id) as T;
const PARTS = ['shell', 'boots', 'screen', 'eyes'] as const;
const SWATCHES: Record<keyof HeroColors, string[]> = {
  shell: [HERO_DEFAULT.shell, '#e0b04a', '#58b8a0', '#d9708f', '#5a5f86'],
  boots: [HERO_DEFAULT.boots, '#c23a63', '#3a93e0', '#2ea35f', '#8a55c8'],
  screen: [HERO_DEFAULT.screen, '#3a1640', '#123f45', '#4a1f1a', '#1c1c2c'],
  eyes: [HERO_DEFAULT.eyes, '#ffc94f', '#7ed04f', '#ff8fa8', '#f3f6ff'],
};
/** Until the visitor picks a motion, these take turns. */
const SHOW = ['idle', 'run', 'swing', 'cheer'];
const TURN = 2.4;
/** Empty art pixels between two frames of the strip. */
const GAP = 2;

const saved = (): Partial<HeroColors> => {
  try {
    return JSON.parse(localStorage.getItem('paint-it-back.dab') ?? '{}') as Partial<HeroColors>;
  } catch {
    return {};
  }
};

interface Motion {
  tag: string;
  from: number;
  frames: number;
  button: HTMLButtonElement;
  canvas: HTMLCanvasElement;
  /** Column of the leftmost drawn pixel, and the width all frames of this motion need. */
  left: number;
  width: number;
}

/** The recoloring section: the colors of the robot, its picture in motion and all of its frames. */
export class Dab {
  /** The palette rows the game draws with. */
  rows: string[][];
  private readonly colors: HeroColors = { ...HERO_DEFAULT, ...saved() };
  private readonly pots = byId('pots');
  private readonly mirror = byId<HTMLCanvasElement>('mirror');
  private readonly motions: Motion[] = [];
  private readonly accent = getComputedStyle(document.documentElement).getPropertyValue('--accent').trim() || 'white';
  private art: Art | null = null;
  private picked = '';
  private visible = false;
  private marked = -1;

  constructor(
    private readonly calm: boolean,
    private readonly onColors: (rows: string[][]) => void,
  ) {
    this.rows = palettes(this.colors);
    for (const part of PARTS) this.pots.append(this.pot(part));
    this.showPots();
    byId('reset-colors').addEventListener('click', () => {
      Object.assign(this.colors, HERO_DEFAULT);
      this.recolor('shell', HERO_DEFAULT.shell);
    });
    onSight(byId('recolor'), ({ isIntersecting }) => (this.visible = isIntersecting));
  }

  private pot(part: keyof HeroColors): HTMLElement {
    const row = document.createElement('div');
    row.className = 'pot';
    const label = document.createElement('label');
    label.htmlFor = 'pot-' + part;
    const swatches = document.createElement('div');
    swatches.className = 'swatches';
    for (const color of SWATCHES[part]) {
      const swatch = document.createElement('button');
      swatch.type = 'button';
      swatch.className = 'swatch';
      swatch.dataset.part = part;
      swatch.dataset.color = color;
      swatch.style.setProperty('--swatch', color);
      swatch.addEventListener('click', () => this.recolor(part, color));
      swatches.append(swatch);
    }
    const input = document.createElement('input');
    input.type = 'color';
    input.id = 'pot-' + part;
    input.dataset.part = part;
    input.addEventListener('input', () => this.recolor(part, input.value));
    swatches.append(input);
    row.append(label, swatches);
    onLanguage(() => {
      label.textContent = t(part);
      for (const swatch of swatches.querySelectorAll<HTMLElement>('.swatch'))
        swatch.setAttribute('aria-label', `${t(part)} ${swatch.dataset.color}`);
    });
    return row;
  }
  private recolor(part: keyof HeroColors, color: string): void {
    this.colors[part] = color;
    localStorage.setItem('paint-it-back.dab', JSON.stringify(this.colors));
    this.rows = palettes(this.colors);
    this.onColors(this.rows);
    this.showPots();
    for (const motion of this.motions) this.strip(motion);
    this.marked = -1;
  }
  private showPots(): void {
    for (const input of this.pots.querySelectorAll<HTMLInputElement>('input'))
      input.value = this.colors[input.dataset.part as keyof HeroColors];
    for (const swatch of this.pots.querySelectorAll<HTMLElement>('.swatch')) {
      const own = this.colors[swatch.dataset.part as keyof HeroColors];
      swatch.setAttribute('aria-pressed', String(own === swatch.dataset.color));
    }
  }

  /** Lays out every frame, one button per animation tag. */
  add(art: Art): void {
    this.art = art;
    for (const { name, from, to } of art.tags) {
      const frames = to - from + 1;
      const boxes = art.frames.slice(from, to + 1).map(frame => bounds(frame.groups.all, art.width, art.height));
      const left = Math.min(...boxes.map(([x]) => x));
      const width = Math.max(...boxes.map(([x, , w]) => x + w)) - left;
      const canvas = document.createElement('canvas');
      canvas.width = frames * (width + GAP) + GAP;
      canvas.height = art.height + GAP * 2;
      canvas.style.setProperty('--width', String(canvas.width));
      const label = document.createElement('span');
      label.textContent = name;
      const button = document.createElement('button');
      button.type = 'button';
      button.className = 'motion';
      button.append(canvas, label);
      button.addEventListener('click', () => {
        this.picked = name;
      });
      const motion = { tag: name, from, frames, button, canvas, left, width };
      this.motions.push(motion);
      this.strip(motion);
    }
    byId('motions').replaceChildren(...this.motions.map(motion => motion.button));
  }
  private strip({ canvas, from, frames, left, width }: Motion, current = -1): void {
    const art = this.art!;
    const context = canvas.getContext('2d')!;
    const colors = rgb(this.rows[ROW.hero]);
    context.clearRect(0, 0, canvas.width, canvas.height);
    for (let i = 0; i < frames; i++) {
      const x = GAP + i * (width + GAP);
      const image = toImage(art.frames[from + i].groups.all, art.width, art.height, colors);
      context.putImageData(image, x - left, GAP, left, 0, width, art.height);
      if (from + i !== current) continue;
      context.fillStyle = this.accent;
      context.fillRect(x, canvas.height - 1, width, 1);
    }
  }

  update(time: number): void {
    const { art, mirror } = this;
    if (!this.visible || !art) return;
    const turn = Math.floor(time / TURN);
    const tag = this.picked || (this.calm ? SHOW[0] : SHOW[turn % SHOW.length]);
    const frame = this.calm ? art.tags.find(item => item.name === tag)!.from : frameAt(art, tag, time);
    if (frame !== this.marked) {
      for (const motion of this.motions) {
        const inside = (at: number) => at >= motion.from && at < motion.from + motion.frames;
        if (inside(frame) || inside(this.marked)) this.strip(motion, frame);
        motion.button.setAttribute('aria-pressed', String(motion.tag === tag));
      }
      this.marked = frame;
    }
    const ratio = Math.min(devicePixelRatio || 1, 2);
    const width = Math.round(mirror.clientWidth * ratio);
    const height = Math.round(mirror.clientHeight * ratio);
    if (!width) return;
    if (mirror.width !== width || mirror.height !== height) {
      mirror.width = width;
      mirror.height = height;
    }
    const context = mirror.getContext('2d')!;
    context.clearRect(0, 0, width, height);
    const scale = Math.max(1, Math.floor(Math.min(width / 58, height / 50)));
    const paint = this.calm ? 0 : turn % 5;
    paintImage(
      context,
      toImage(art.frames[frame].groups.all, art.width, art.height, rgb(this.rows[ROW.hero + paint])),
      Math.round((width - 56 * scale) / 2),
      Math.round((height - 48 * scale) / 2),
      scale,
    );
  }
}
