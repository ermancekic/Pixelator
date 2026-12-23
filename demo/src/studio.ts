import { PALETTE } from './art/palette';
import { RECORDINGS } from './art/load';
import type { Recording } from './art/replay';
import type { Art } from './art/worker';
import type { TraceStep } from './art/trace';
import { ICONS } from './icons';
import { onLanguage, t } from './i18n';

const SHOWN = [
  'dab',
  'eraser',
  'tree',
  'sleeper',
  'logo',
  'slime',
  'crayons',
  'smudge',
  'sharpener',
  'mountains',
  'jar',
  'crumb',
  'easel',
  'hills',
  'ground',
  'forest',
  'clouds',
  'bounce',
  'sun',
  'splat',
  'tubes',
  'sketch',
  'pencil',
  'flora',
  'sign',
  'pigment',
  'decal',
  'wave',
  'shot',
  'heart',
  'chunk',
  'spark',
  'dust',
  'bird',
  'spikes',
  'sky',
  'cursor',
  'font',
];
const RGB = PALETTE.map(hex => [1, 3, 5].map(at => parseInt(hex.slice(at, at + 2), 16)));

/** Palette indices as an image, optionally with other colors. */
export function toImage(pixels: Uint8Array, width: number, height: number, colors: number[][] = RGB): ImageData {
  const image = new ImageData(width, height);
  for (let i = 0; i < pixels.length; i++)
    if (pixels[i]) {
      const [r, g, b] = colors[pixels[i]];
      image.data.set([r, g, b, 255], i * 4);
    }
  return image;
}
/** Reduced motion shows the finished picture; playing is up to the visitor. */
const STILL = matchMedia('(prefers-reduced-motion: reduce)').matches;
const scratch = document.createElement('canvas');
export function paintImage(
  context: CanvasRenderingContext2D,
  image: ImageData,
  x: number,
  y: number,
  scale: number,
): void {
  scratch.width = image.width;
  scratch.height = image.height;
  scratch.getContext('2d')!.putImageData(image, 0, 0);
  context.imageSmoothingEnabled = false;
  context.drawImage(scratch, x, y, image.width * scale, image.height * scale);
}
const byId = <T extends HTMLElement>(id: string) => document.getElementById(id) as T;

/** Shows how an asset came to be: every recorded operation, one by one, with the call that caused it. */
export class Studio {
  private readonly canvas = byId<HTMLCanvasElement>('easel');
  private readonly slider = byId<HTMLInputElement>('replay-position');
  private readonly toggle = byId<HTMLButtonElement>('replay-toggle');
  private readonly batches = byId<HTMLOListElement>('log-batches');
  private readonly arts = new Map<string, Art>();
  private key = '';
  private steps: TraceStep[] = [];
  private total = 1;
  private at = 0;
  private shown = -1;
  private playing = false;
  private time = 0;
  private recording: Recording | null = null;
  private worker: Worker | null = null;
  private visible = false;
  private cursor: [number, number] = [0, 0];
  private idle = 0;
  private readonly accent = getComputedStyle(document.documentElement).getPropertyValue('--accent').trim() || 'white';

  constructor() {
    this.toggle.addEventListener('click', () => {
      if (!this.playing && this.at >= this.total - 1) this.at = 0;
      this.playing = !this.playing;
      this.controls();
    });
    this.slider.addEventListener('input', () => {
      this.at = Math.min(Number(this.slider.value), Math.max(0, this.steps.length - 1));
      this.playing = false;
      this.controls();
    });
    byId('shelf').addEventListener('keydown', event => {
      const step =
        event.key === 'ArrowRight' || event.key === 'ArrowDown'
          ? 1
          : event.key === 'ArrowLeft' || event.key === 'ArrowUp'
            ? -1
            : 0;
      if (!step) return;
      event.preventDefault();
      const cards = [...byId('shelf').children] as HTMLElement[];
      const next = cards[(cards.findIndex(card => card.dataset.key === this.key) + step + cards.length) % cards.length];
      next.focus();
      void this.open(next.dataset.key!);
    });
    new IntersectionObserver(
      ([entry]) => {
        this.visible = entry.isIntersecting;
        if (this.visible && !this.key && this.arts.has('dab')) void this.open('dab');
      },
      { rootMargin: '120px' },
    ).observe(byId('studio'));
    onLanguage(() => {
      this.controls();
      this.head();
    });
  }

  /** Puts a drawn asset on the shelf. */
  add(art: Art): void {
    this.arts.set(art.key, art);
    const card = document.createElement('button');
    card.type = 'button';
    card.className = 'shelf-card';
    card.dataset.key = art.key;
    card.setAttribute('role', 'option');
    card.setAttribute('aria-selected', 'false');
    card.title = art.key;
    const canvas = document.createElement('canvas');
    canvas.width = canvas.height = 96;
    const context = canvas.getContext('2d')!;
    const first = art.frames[0].groups.all;
    const [x0, y0, w, h] = bounds(first, art.width, art.height);
    const fit = Math.max(w, h);
    const scale = fit > 96 ? 96 / fit : Math.min(5, Math.floor(96 / fit));
    paintImage(
      context,
      toImage(first, art.width, art.height),
      (96 - w * scale) / 2 - x0 * scale,
      (96 - h * scale) / 2 - y0 * scale,
      scale,
    );
    const label = document.createElement('span');
    label.textContent = art.key;
    card.append(canvas, label);
    card.addEventListener('click', () => void this.open(art.key));
    const rank = SHOWN.indexOf(art.key);
    const shelf = byId('shelf');
    const before = [...shelf.children].find(other => SHOWN.indexOf((other as HTMLElement).dataset.key!) > rank);
    shelf.insertBefore(card, before ?? null);
    if (art.key === 'dab' && this.visible && !this.key) void this.open('dab');
  }

  async open(key: string): Promise<void> {
    if (this.key === key) {
      this.at = 0;
      this.playing = true;
      this.controls();
      return;
    }
    this.key = key;
    this.steps = [];
    this.at = 0;
    this.shown = -1;
    this.playing = !STILL;
    this.idle = 0;
    this.worker?.terminate();
    for (const card of byId('shelf').children)
      card.setAttribute('aria-selected', String((card as HTMLElement).dataset.key === key));
    const url = new URL(RECORDINGS[key], location.href).href;
    const recording = (await (await fetch(url)).json()) as Recording;
    if (this.key !== key) return;
    this.recording = recording;
    this.total = recording.batches.reduce((sum, batch) => sum + batch.ops.length, 0);
    if (STILL) this.at = this.total - 1;
    this.cursor = [recording.create.width / 2, recording.create.height / 2];
    this.batches.replaceChildren(
      ...recording.batches.map((batch, index) => {
        const item = document.createElement('li');
        const button = document.createElement('button');
        button.type = 'button';
        button.textContent = batch.label;
        const count = document.createElement('span');
        count.textContent = String(batch.ops.length);
        button.append(count);
        button.addEventListener('click', () => {
          const target = this.steps.findIndex(step => step.batch === index);
          if (target >= 0) {
            this.at = target;
            this.playing = true;
            this.controls();
          }
        });
        item.append(button);
        return item;
      }),
    );
    this.slider.max = String(this.total - 1);
    this.head();
    this.controls();
    this.worker = new Worker(new URL('./art/trace.ts', import.meta.url), { type: 'module' });
    this.worker.onmessage = ({ data }: MessageEvent<TraceStep[]>) => {
      this.steps.push(...data);
    };
    this.worker.postMessage(recording);
  }

  private head(): void {
    const art = this.arts.get(this.key);
    if (!art) return;
    byId('log-name').textContent = this.key;
    byId('log-size').textContent = t(art.frames.length > 1 ? 'size' : 'sizeOne', {
      width: art.width,
      height: art.height,
      frames: art.frames.length,
    });
  }
  private controls(): void {
    this.toggle.innerHTML = this.playing ? ICONS.pause : ICONS.play;
    this.toggle.setAttribute('aria-label', t(this.playing ? 'stop' : 'replay'));
  }

  update(dt: number): void {
    if (!this.visible || !this.recording) return;
    this.time += dt;
    if (this.playing && this.steps.length) {
      const rate = Math.max(4, Math.min(42, this.total / 9));
      this.at = Math.min(this.steps.length - 1, this.at + dt * rate);
      if (this.at >= this.total - 1) {
        this.at = this.total - 1;
        this.playing = false;
        this.controls();
      }
    }
    const step = this.steps[Math.min(Math.floor(this.at), this.steps.length - 1)];
    if (!step) {
      this.stage();
      return;
    }
    if (Math.floor(this.at) !== this.shown) this.call(step);
    this.idle = this.at >= this.total - 1 ? this.idle + dt : 0;
    this.stage(step);
  }

  /** The recorded call next to the picture. */
  private call(step: TraceStep): void {
    const first = this.shown < 0;
    const changed = first || this.steps[this.shown]?.batch !== step.batch;
    this.shown = Math.floor(this.at);
    this.slider.value = String(this.shown);
    byId('replay-count').textContent = t('operation', { at: this.shown + 1, count: this.total });
    const batch = this.recording!.batches[step.batch];
    const operation = batch.ops[step.operation];
    if (changed) {
      [...this.batches.children].forEach((item, index) => item.classList.toggle('now', index === step.batch));
      const now = this.batches.children[step.batch] as HTMLElement | undefined;
      if (now)
        this.batches.scrollTo({
          top: now.offsetTop - this.batches.clientHeight / 2 + 12,
          behavior: first ? 'auto' : 'smooth',
        });
    }
    byId('log-code').textContent = format(operation);
  }

  private stage(step?: TraceStep): void {
    const { canvas } = this;
    const ratio = Math.min(devicePixelRatio || 1, 2);
    const width = Math.round(canvas.clientWidth * ratio);
    const height = Math.round(canvas.clientHeight * ratio);
    if (!width || !height) return;
    if (canvas.width !== width || canvas.height !== height) {
      canvas.width = width;
      canvas.height = height;
    }
    const context = canvas.getContext('2d')!;
    context.clearRect(0, 0, width, height);
    const art = this.arts.get(this.key);
    if (!art || !step) return;
    const margin = 26 * ratio;
    const raw = Math.min((width - margin * 2) / step.width, (height - margin * 2) / step.height);
    const scale = raw >= 1 ? Math.floor(raw) : raw;
    const x = Math.round((width - step.width * scale) / 2);
    const y = Math.round((height - step.height * scale) / 2);
    context.fillStyle = 'rgb(255 255 255 / 0.1)';
    context.fillRect(x, y, step.width * scale, step.height * scale);
    let pixels = step.pixels;
    if (this.idle > 0.5 && art.frames.length > 1) {
      const length = art.frames.reduce((sum, frame) => sum + frame.ms, 0);
      let at = ((this.idle - 0.5) * 1000) % length;
      for (const frame of art.frames) {
        at -= frame.ms;
        if (at < 0) {
          pixels = frame.groups.all;
          break;
        }
      }
    }
    paintImage(context, toImage(pixels, step.width, step.height), x, y, scale);
    if (this.idle > 0.4) return;
    const [bx, by, bw, bh] = step.box;
    const goal: [number, number] = [bx + bw / 2, by + bh / 2];
    this.cursor = this.cursor.map((value, index) => value + (goal[index] - value) * 0.25) as [number, number];
    if (bw) {
      context.strokeStyle = this.accent;
      context.lineWidth = ratio;
      context.setLineDash([4 * ratio, 3 * ratio]);
      context.lineDashOffset = -this.time * 24;
      context.strokeRect(
        x + bx * scale - 1.5 * ratio,
        y + by * scale - 1.5 * ratio,
        bw * scale + 3 * ratio,
        bh * scale + 3 * ratio,
      );
      context.setLineDash([]);
    }
    const arrow = this.arts.get('cursor');
    if (arrow)
      paintImage(
        context,
        toImage(arrow.frames[0].groups.all, 16, 16),
        Math.round(x + this.cursor[0] * scale),
        Math.round(y + this.cursor[1] * scale),
        Math.round(1.5 * ratio),
      );
  }
}

function bounds(pixels: Uint8Array, width: number, height: number): [number, number, number, number] {
  let x0 = width;
  let y0 = height;
  let x1 = 0;
  let y1 = 0;
  for (let i = 0; i < pixels.length; i++)
    if (pixels[i]) {
      const x = i % width;
      const y = (i - x) / width;
      x0 = Math.min(x0, x);
      y0 = Math.min(y0, y);
      x1 = Math.max(x1, x);
      y1 = Math.max(y1, y);
    }
  return x1 < x0 ? [0, 0, width, height] : [x0, y0, x1 - x0 + 1, y1 - y0 + 1];
}

/** An operation as short, readable JSON; pixel rows keep one line each because they already look like the drawing. */
function format(operation: object): string {
  const lines = Object.entries(operation).map(([key, value]) => {
    if (key === 'rows') return `  "rows": [\n${(value as string[]).map(row => `    "${row}"`).join(',\n')}\n  ]`;
    const text = JSON.stringify(value).replace(/,/g, ', ');
    return `  "${key}": ${text.length > 900 ? text.slice(0, 900) + ' …' : text}`;
  });
  return `{\n${lines.join(',\n')}\n}`;
}
