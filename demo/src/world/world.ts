import type { Art } from '../art/worker';
import { paintImage, rgb, toImage } from '../art/picture';
import { language, onLanguage, t } from '../i18n';
import { ICONS } from '../icons';
import { Life } from './life';
import { Pack } from './load';
import { START as DOORSTEP, SIGHTS, type Sight, TILE, WORLD } from './plan';
import { Renderer } from './renderer';
import { skyAt } from './sky';
import { type Thing, Town } from './town';
import { Walker } from './walker';
import type { Piece } from './worker';

const byId = <T extends HTMLElement>(id: string) => document.getElementById(id) as T;
/** One color per agent, for its cursor and its name. */
const AGENT_COLORS = ['#8fd3ff', '#ffb27a', '#f7d774', '#ff8f9c', '#c2e79b', '#d9b3ff', '#7fe3c8'];
/** Seconds a whole day takes while nobody holds the clock. */
const DAY = 150;
const START = 14.4;
/** Speed of the tour in art pixels per second, and how long it rests after the visitor moved the picture. */
const DRIFT = 20;
const REST = 25;
const TOUR: Sight[] = ['square', 'harbor', 'lighthouse', 'houses', 'slope', 'station', 'pond'];

/** What some of the people and animals say; the others smile. */
const WORDS: Record<string, string> = {
  tourist: 'cold',
  guitarist: 'note',
  scientist: 'idea',
  raven: 'surprise',
  walrus: 'surprise',
  'ice-bather': 'cold',
  'polar-bear': 'surprise',
};

/** One thing an agent draws in front of the visitor. */
interface Job {
  item: Thing;
  /** Seconds it takes. */
  length: number;
  ready: boolean;
}
/** Longest time an agent has for everything it draws while the town opens. */
const OPENING = 8;
/** The pointer of an agent with its name, moved over the canvas. */
class Cursor {
  readonly element = document.createElement('div');
  x = 0;
  y = 0;
  job: Job | null = null;
  private readonly label = document.createElement('span');
  constructor(readonly agent: number) {
    this.element.className = 'cursor';
    this.element.style.setProperty('--agent', AGENT_COLORS[agent - 1]);
    this.element.append(document.createElement('canvas'), this.label);
    this.element.hidden = true;
    onLanguage(() => (this.label.textContent = t('agent', { number: agent })));
  }
  /** Wears the game's own cursor picture in the agent's color. */
  dress(art: Art): void {
    const canvas = this.element.querySelector('canvas')!;
    canvas.width = art.width;
    canvas.height = art.height;
    const colors = Array.from({ length: 33 }, () => AGENT_COLORS[this.agent - 1]);
    colors[1] = '#16101f';
    paintImage(
      canvas.getContext('2d')!,
      toImage(art.frames[0].groups.all, art.width, art.height, rgb(colors)),
      0,
      0,
      1,
    );
  }
}

/** The demo world: a town made of the asset pack, with the controls below it. */
export class World {
  private readonly pack = new Pack();
  private town: Town | null = null;
  private renderer: Renderer | null = null;
  private life: Life | null = null;
  private walker: Walker | null = null;
  private readonly view = byId('world-view');
  private readonly canvas = byId<HTMLCanvasElement>('town');
  private readonly caption = byId('world-caption');
  private readonly hourInput = byId<HTMLInputElement>('world-hour');
  private readonly cursors = AGENT_COLORS.map((_, index) => new Cursor(index + 1));
  private readonly queues = AGENT_COLORS.map((): Job[] => []);
  /** The visitor wants to walk before everything is there. */
  private eager = false;
  /** Middle of the picture in world pixels. */
  private readonly camera = { x: SIGHTS.square[0] * TILE, y: SIGHTS.square[1] * TILE };
  private goal: { x: number; y: number } | null = null;
  private readonly push = { x: 0, y: 0 };
  private tour = 0;
  private quiet = REST;
  private hour = START;
  /** The clock stands still. */
  private held: boolean;
  private snow = 0;
  private snowing = false;
  private time = 0;
  private zoom = 0;
  private visible = false;
  private started = false;
  private complete = false;
  private opened = false;
  private grounded = false;
  private readonly keys = new Set<string>();
  private hovered: Thing | null = null;
  /** What the caption says; null has it written again. */
  private shown: string | null = '';

  /** Called with every asset of the pack that finished loading. */
  onPiece: (piece: Piece) => void = () => {};
  onComplete: () => void = () => {};

  constructor(private readonly calm: boolean) {
    this.held = calm;
    byId('world-cursors').append(...this.cursors.map(cursor => cursor.element));
    new IntersectionObserver(([entry]) => {
      this.visible = entry.isIntersecting;
      if (!this.visible) this.keys.clear();
    }).observe(this.view);
    new IntersectionObserver(
      ([entry], observer) => {
        if (!entry.isIntersecting) return;
        observer.disconnect();
        this.load();
      },
      { rootMargin: '900px' },
    ).observe(this.view);
    this.wirePointer();
    this.wireControls();
  }

  /** Starts when the town comes near: until then it costs nothing. */
  private load(): void {
    if (this.started) return;
    this.started = true;
    try {
      this.renderer = new Renderer(this.canvas);
      this.town = new Town(this.renderer);
      this.life = new Life(this.town);
    } catch (error) {
      // Without WebGL 2 the sheet below still shows every asset.
      console.error(error);
      this.view.dataset.mode = 'failed';
    }
    this.pack
      .load(
        ground => {
          this.renderer?.uploadGround(WORLD.width, WORLD.height, ground);
          this.grounded = true;
          this.shown = null;
        },
        piece => {
          this.town?.add(piece);
          this.onPiece(piece);
        },
      )
      .then(() => {
        this.town?.plant();
        this.life?.settle();
        this.complete = true;
        this.onComplete();
        if (this.eager) this.enter();
      })
      .catch((error: unknown) => {
        console.error(error);
        this.caption.textContent = t('failed');
      });
  }
  dress(art: Art): void {
    for (const cursor of this.cursors) cursor.dress(art);
  }

  // ---- Drawing in front of the visitor -------------------------------------------------------------------------------

  /** The first time the town comes into view, each agent draws what it once drew of the things on screen. */
  private open(): void {
    this.opened = true;
    const { town, renderer } = this;
    if (!town || !renderer || this.calm || this.walker) return;
    this.place();
    const { x: left, y: top } = renderer.camera;
    for (const item of town.fixed) {
      const piece = town.pieces.get(item.key);
      if (!piece) continue;
      const { width, height } = piece;
      const across = item.x + width / 2 > left - 20 && item.x - width / 2 < left + renderer.width + 20;
      if (!across || item.y < top - 10 || item.y - height - item.lift > top + renderer.height + 10) continue;
      item.pending = true;
      this.queues[piece.artist - 1].push({ item, length: 0.25 + Math.sqrt(width * height) / 75, ready: false });
    }
    for (const queue of this.queues) {
      // Large things first, so the picture is there early; small ones fill the gaps.
      queue.sort((a, b) => b.length - a.length);
      const whole = queue.reduce((sum, job) => sum + job.length, 0);
      for (const job of queue) job.length *= Math.min(1, OPENING / whole);
    }
    for (const item of town.moving) item.alpha = 0;
    this.view.dataset.mode = 'drawing';
  }
  /** Draws one thing again, by the agent who drew it. */
  private redraw(item: Thing): void {
    const artist = this.town?.pieces.get(item.key)?.artist;
    if (!artist || item.sketch || item.pending) return;
    const queue = this.queues[artist - 1];
    if (!queue.some(job => job.item === item)) queue.unshift({ item, length: 0, ready: false });
  }

  private start(cursor: Cursor, job: Job): void {
    const town = this.town!;
    const { item } = job;
    cursor.job = job;
    if (cursor.element.hidden) {
      cursor.x = item.x;
      cursor.y = item.y - town.pieces.get(item.key)!.height - 20;
    }
    // In the opening a few stages are enough; a single thing shows nearly every operation.
    void this.pack.trace(item.key, job.length ? 20 : 90).then(steps => {
      job.length ||= Math.min(9, 1.6 + steps.length * 0.075);
      job.ready = town.sketch(item, steps, job.length);
      if (job.ready) return;
      item.pending = false;
      cursor.job = null;
    });
  }
  private work(dt: number): void {
    const { town, renderer } = this;
    if (!town || !renderer) return;
    const opening = this.view.dataset.mode === 'drawing';
    const unit = renderer.scale / Math.min(devicePixelRatio || 1, 3);
    let busy = false;
    for (const cursor of this.cursors) {
      const next = cursor.job ? null : this.queues[cursor.agent - 1].shift();
      if (next) this.start(cursor, next);
      const { job } = cursor;
      cursor.element.hidden = !job || (cursor.element.hidden && !job.ready);
      if (!job) continue;
      busy = true;
      if (!job.ready) continue;
      const step = town.progress(job.item, dt);
      if (!step) {
        cursor.job = null;
        continue;
      }
      const [x, y] = town.spot(job.item, step.box);
      const pull = Math.min(1, dt * 11);
      cursor.x += (x - cursor.x) * pull;
      cursor.y += (y - cursor.y) * pull;
      cursor.element.style.transform = `translate(${(cursor.x - renderer.camera.x) * unit}px, ${(cursor.y - renderer.camera.y) * unit}px)`;
      if (!opening) this.say(job.item, step.label);
    }
    if (opening && !busy) this.view.dataset.mode = 'tour';
  }

  /** Names a thing below the picture, and what is being drawn on it. */
  private say(item: Thing | null, label = ''): void {
    const piece = item && this.town?.pieces.get(item.key);
    const key = piece ? `${piece.key} ${label} ${language()}` : '';
    if (key === this.shown) return;
    this.shown = key;
    if (!piece) {
      this.caption.replaceChildren();
      return;
    }
    const name = document.createElement('strong');
    name.textContent = piece.title[language() === 'de' ? 1 : 0];
    const who = document.createElement('span');
    who.style.setProperty('--agent', AGENT_COLORS[piece.artist - 1]);
    who.className = 'world-agent';
    who.textContent = t(piece.revised ? 'revised' : 'agent', { number: piece.artist });
    const what = document.createElement('span');
    // The name is announced once, not every step of the drawing.
    who.ariaHidden = what.ariaHidden = 'true';
    what.textContent = label || t('operations', { count: piece.operations });
    this.caption.replaceChildren(name, who, what);
  }

  /** How to walk, until the visitor does. */
  private hint(): void {
    const text = t(matchMedia('(pointer: coarse)').matches ? 'walkTouch' : 'walkKeys');
    if (this.shown === text) return;
    this.shown = text;
    this.caption.textContent = text;
  }

  // ---- Controls --------------------------------------------------------------------------------------------------------

  /** Flies to a part of the town, or to a thing. */
  private visit(x: number, y: number): void {
    this.goal = { x, y };
    this.quiet = 0;
    this.push.x = this.push.y = 0;
    if (this.calm) Object.assign(this.camera, this.goal);
  }
  /** Shows an asset of the pack in the town and draws it again; false if it stands nowhere. */
  show(key: string): boolean {
    const { town } = this;
    if (!town) return false;
    const spots = [...town.fixed, ...town.moving].filter(item => item.key === key && item.alpha > 0);
    const near = (item: Thing) => Math.hypot(item.x - this.camera.x, item.y - this.camera.y);
    const [item] = spots.sort((a, b) => near(a) - near(b));
    if (!item) return false;
    const piece = town.pieces.get(key)!;
    this.visit(item.x, item.y - piece.height / 2);
    this.redraw(item);
    return true;
  }

  private wireControls(): void {
    const sights = [...byId('world-sights').querySelectorAll<HTMLButtonElement>('[data-sight]')];
    for (const button of sights)
      button.addEventListener('click', () => {
        const [x, y] = SIGHTS[button.dataset.sight as Sight];
        this.leave();
        this.visit(x * TILE, y * TILE);
        this.tour = TOUR.indexOf(button.dataset.sight as Sight);
      });
    const run = byId<HTMLButtonElement>('world-run');
    const hold = (held: boolean) => {
      this.held = held;
      run.innerHTML = held ? ICONS.play : ICONS.pause;
      run.setAttribute('aria-label', t(held ? 'clockRun' : 'clockStop'));
    };
    run.addEventListener('click', () => hold(!this.held));
    this.hourInput.addEventListener('input', () => {
      this.hour = Number(this.hourInput.value);
      hold(true);
    });
    const snow = byId<HTMLButtonElement>('world-snow');
    snow.addEventListener('click', () => {
      this.snowing = !this.snowing;
      snow.setAttribute('aria-pressed', String(this.snowing));
    });
    const walk = byId<HTMLButtonElement>('world-walk');
    walk.addEventListener('click', () => this.enter());
    const leave = byId<HTMLButtonElement>('world-leave');
    leave.innerHTML = ICONS.close;
    leave.addEventListener('click', () => {
      this.leave();
      walk.focus({ preventScroll: true });
    });
    onLanguage(() => {
      leave.setAttribute('aria-label', t('leave'));
      hold(this.held);
      this.canvas.setAttribute('aria-label', t('town'));
      this.shown = null;
    });
    addEventListener('keydown', event => {
      if (event.code === 'Escape' && this.walker) leave.click();
      else if (this.walker && this.visible && this.walker.key(event, true)) event.preventDefault();
    });
    addEventListener('keyup', event => this.walker?.key(event, false));
    addEventListener('blur', () => {
      this.walker?.rest();
      this.keys.clear();
    });
    this.canvas.addEventListener('keydown', event => {
      if (this.walker || event.ctrlKey || event.metaKey || event.altKey) return;
      if (event.key.startsWith('Arrow')) this.keys.add(event.key);
      else if (event.key === '+' || event.key === '-') this.scale(event.key === '+' ? 1 : -1);
      else if (event.key === 'Enter' || event.key === ' ') {
        const item = this.middle();
        if (item) this.redraw(item);
      } else return;
      this.quiet = 0;
      event.preventDefault();
    });
    this.canvas.addEventListener('keyup', event => this.keys.delete(event.key));
    this.canvas.addEventListener('blur', () => this.keys.clear());
  }
  /** The thing nearest to the middle of the picture, for the keyboard. */
  private middle(): Thing | null {
    const { town } = this;
    if (!town) return null;
    const near = (item: Thing) => Math.hypot(item.x - this.camera.x, (item.y - 20 - this.camera.y) * 1.4);
    return town.visible.filter(item => !item.flat && !item.pending).sort((a, b) => near(a) - near(b))[0] ?? null;
  }
  private scale(by: number): void {
    this.zoom = Math.max(-1, Math.min(2, this.zoom + by));
  }

  /** The visitor walks through the town; on a phone the picture takes the whole screen. */
  private enter(): void {
    this.eager = !this.complete;
    if (!this.town || !this.complete || this.walker) return;
    for (const item of this.town.fixed) item.pending = false;
    for (const queue of this.queues) queue.length = 0;
    this.walker = new Walker(this.town, DOORSTEP[0] * TILE, DOORSTEP[1] * TILE);
    this.town.prints = this.walker.prints;
    this.town.moving.push(this.walker.explorer, this.walker.husky);
    this.view.dataset.mode = 'walk';
    document.body.classList.add('walking');
    byId('world-leave').hidden = false;
    this.goal = null;
    this.canvas.focus({ preventScroll: true });
    this.view.scrollIntoView({ block: 'center', behavior: this.calm ? 'instant' : 'smooth' });
  }
  private leave(): void {
    const { walker, town } = this;
    if (!walker || !town) return;
    town.moving = town.moving.filter(item => item !== walker.explorer && item !== walker.husky);
    town.prints = [];
    town.bubble = null;
    this.walker = null;
    this.view.dataset.mode = 'tour';
    document.body.classList.remove('walking');
    byId('world-leave').hidden = true;
    this.quiet = 0;
  }

  /** World position of a pointer. */
  private point(event: PointerEvent): [number, number] {
    const { renderer } = this;
    const box = this.canvas.getBoundingClientRect();
    const unit = (renderer?.scale ?? 1) / Math.min(devicePixelRatio || 1, 3);
    return [
      (renderer?.camera.x ?? 0) + (event.clientX - box.left) / unit,
      (renderer?.camera.y ?? 0) + (event.clientY - box.top) / unit,
    ];
  }
  private wirePointer(): void {
    const { canvas } = this;
    let down: { x: number; y: number; at: number; cx: number; cy: number; moved: boolean } | null = null;
    let last = { x: 0, y: 0, at: 0 };
    canvas.addEventListener('pointerdown', event => {
      if (event.button) return;
      down = {
        x: event.clientX,
        y: event.clientY,
        at: event.timeStamp,
        cx: this.camera.x,
        cy: this.camera.y,
        moved: false,
      };
      last = { x: event.clientX, y: event.clientY, at: event.timeStamp };
      canvas.setPointerCapture(event.pointerId);
      this.push.x = this.push.y = 0;
    });
    canvas.addEventListener('pointermove', event => {
      const unit = (this.renderer?.scale ?? 1) / Math.min(devicePixelRatio || 1, 3);
      if (!down) {
        if (event.pointerType === 'mouse') this.hovered = this.town?.at(...this.point(event)) ?? null;
        return;
      }
      const [dx, dy] = [event.clientX - down.x, event.clientY - down.y];
      if (Math.hypot(dx, dy) > 6) down.moved = true;
      if (!down.moved) return;
      if (this.walker) {
        const far = Math.max(1, Math.hypot(dx, dy) / 44);
        this.walker.stick = [dx / 44 / far, dy / 44 / far];
        return;
      }
      this.goal = null;
      this.quiet = 0;
      this.camera.x = down.cx - dx / unit;
      this.camera.y = down.cy - dy / unit;
      const passed = Math.max(8, event.timeStamp - last.at) / 1000;
      this.push.x = (last.x - event.clientX) / unit / passed;
      this.push.y = (last.y - event.clientY) / unit / passed;
      last = { x: event.clientX, y: event.clientY, at: event.timeStamp };
    });
    const up = (event: PointerEvent, chosen: boolean) => {
      if (!down) return;
      const { moved } = down;
      down = null;
      this.walker?.rest();
      if (event.timeStamp - last.at > 90) this.push.x = this.push.y = 0;
      if (moved || !chosen) return;
      const item = this.town?.at(...this.point(event));
      if (item && this.complete) {
        this.quiet = 0;
        this.redraw(item);
      }
    };
    canvas.addEventListener('pointerup', event => up(event, true));
    canvas.addEventListener('pointercancel', event => up(event, false));
    canvas.addEventListener('pointerleave', () => (this.hovered = null));
  }

  // ---- Every frame -----------------------------------------------------------------------------------------------------

  /** Sets the picture around the camera, inside the world. */
  private place(): void {
    const { renderer, camera } = this;
    if (!renderer) return;
    const [halfX, halfY] = [(renderer.width - 1) / 2, (renderer.height - 1) / 2];
    camera.x = Math.max(halfX, Math.min(WORLD.width - halfX, camera.x));
    camera.y = Math.max(halfY, Math.min(WORLD.height - halfY, camera.y));
    renderer.camera.x = camera.x - halfX;
    renderer.camera.y = camera.y - halfY;
  }
  private steer(dt: number): void {
    const { camera, push } = this;
    if (this.walker) {
      const { explorer } = this.walker;
      const pull = 1 - Math.exp(-dt * 5);
      camera.x += (explorer.x - camera.x) * pull;
      camera.y += (explorer.y - 16 - camera.y) * pull;
      return;
    }
    const step = (key: string) => (this.keys.has(key) ? 170 * dt : 0);
    const [kx, ky] = [step('ArrowRight') - step('ArrowLeft'), step('ArrowDown') - step('ArrowUp')];
    if (kx || ky) {
      this.goal = null;
      camera.x += kx;
      camera.y += ky;
    }
    if (this.goal) {
      const pull = 1 - Math.exp(-dt * 3.2);
      camera.x += (this.goal.x - camera.x) * pull;
      camera.y += (this.goal.y - camera.y) * pull;
      if (Math.hypot(this.goal.x - camera.x, this.goal.y - camera.y) < 0.6) this.goal = null;
      return;
    }
    if (push.x || push.y) {
      camera.x += push.x * dt;
      camera.y += push.y * dt;
      const slow = Math.exp(-dt * 4.5);
      push.x *= slow;
      push.y *= slow;
      if (Math.hypot(push.x, push.y) < 4) push.x = push.y = 0;
      return;
    }
    // Nobody steers: the picture drifts from one sight to the next.
    if (this.calm || this.view.dataset.mode !== 'tour' || this.quiet < REST) return;
    const [x, y] = SIGHTS[TOUR[(this.tour + 1) % TOUR.length]];
    const [dx, dy] = [x * TILE - camera.x, y * TILE - camera.y];
    const far = Math.hypot(dx, dy);
    if (far < 4) this.tour = (this.tour + 1) % TOUR.length;
    else {
      camera.x += (dx / far) * DRIFT * dt;
      camera.y += (dy / far) * DRIFT * dt;
    }
  }

  /** Whoever the visitor comes close to says something. */
  private meet({ explorer, husky }: Walker, dt: number): void {
    const { town } = this;
    if (!town) return;
    const near = (item: Thing) => Math.hypot(item.x - explorer.x, (item.y - explorer.y) * 1.3);
    const [item] = town.moving
      .filter(other => other !== explorer && other !== husky && !other.lift && near(other) < 30)
      .filter(other => ['people', 'animals'].includes(town.pieces.get(other.key)?.group ?? ''))
      .sort((a, b) => near(a) - near(b));
    if (!item) town.bubble = null;
    else if (town.bubble?.item === item) town.bubble.time += dt;
    else town.bubble = { item, tag: WORDS[item.key] ?? (item.key.length % 2 ? 'heart' : 'laugh'), time: 0 };
  }

  private clock(): void {
    const quarter = Math.floor(this.hour * 4) * 15;
    const text = `${Math.floor(quarter / 60) % 24}:${String(quarter % 60).padStart(2, '0')}`;
    const output = byId('world-clock');
    if (output.textContent !== text) output.textContent = text;
  }

  update(dt: number): void {
    const { renderer, town, life } = this;
    if (!renderer || !town || !life || !this.visible || !this.grounded) return;
    // Large screens show more of the town, not larger pixels; walking comes a little closer.
    const phone = this.canvas.clientWidth < 620;
    const base = phone ? (this.walker ? 2 : 1.5) : this.walker ? 3 : 2;
    if (renderer.resize(Math.max(1, base + this.zoom * (phone ? 0.5 : 1)))) this.shown = null;
    if (!this.calm) this.time += dt;
    this.quiet += dt;
    if (this.complete && !this.opened) this.open();
    const drawing = this.view.dataset.mode === 'drawing';
    if (!this.held && !drawing) {
      this.hour = (this.hour + (dt * 24) / DAY) % 24;
      this.hourInput.value = this.hour.toFixed(1);
    }
    this.clock();
    this.snow += ((this.snowing ? 1 : 0) - this.snow) * Math.min(1, dt * 0.8);
    this.steer(dt);
    this.place();
    if (!drawing) {
      if (!this.calm) {
        // People and animals come out once their town stands; life.ts itself hides who is under water.
        for (const item of town.moving) item.alpha = Math.min(1, item.alpha + dt * 1.4);
        life.update(dt);
      }
      if (this.walker) {
        this.walker.update(dt);
        this.meet(this.walker, dt);
        // With reduced motion the town stands still, but not the visitor's own steps.
        if (this.calm) for (const item of [this.walker.explorer, this.walker.husky]) item.time += dt;
      }
    }
    const sky = skyAt(this.hour, this.snow, 0.7 + this.snow * 1.1);
    const pointed = this.hovered && !this.hovered.sketch ? this.hovered : null;
    town.marked = drawing ? null : pointed;
    this.canvas.style.cursor = this.walker ? '' : pointed ? 'pointer' : 'grab';
    town.draw(sky, this.time, this.calm ? 0 : dt);
    this.work(dt);
    if (!this.cursors.some(cursor => cursor.job) && !drawing) {
      if (!pointed && this.walker && this.walker.walked < 60) this.hint();
      else this.say(pointed);
    }
    renderer.render(sky, this.time);
  }
}
