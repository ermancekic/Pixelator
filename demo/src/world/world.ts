import type { Art } from '../art/worker';
import { paintImage, rgb, toImage } from '../art/picture';
import { takeScreen } from '../fullscreen';
import { language, onLanguage, t } from '../i18n';
import { ICONS } from '../icons';
import { onSight } from '../sight';
import { Camera } from './camera';
import { Life } from './life';
import { Pack } from './load';
import { START as DOORSTEP, type Sight, TILE, WORLD } from './plan';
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
/** Seconds the frost takes to open the picture. */
const FROST = 1.5;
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
  private readonly camera = new Camera();
  private readonly view = byId('world-view');
  private readonly canvas = byId<HTMLCanvasElement>('town');
  private readonly caption = byId('world-caption');
  private readonly hourInput = byId<HTMLInputElement>('world-hour');
  private readonly cursors = AGENT_COLORS.map((_, index) => new Cursor(index + 1));
  private readonly queues = AGENT_COLORS.map((): Job[] => []);
  /** The visitor wants to walk before everything is there. */
  private eager = false;
  private hour = START;
  /** The clock stands still. */
  private held: boolean;
  private snow = 0;
  private snowing = false;
  private time = 0;
  private zoom = 0;
  private visible = false;
  /** Enough of the town is on screen to watch it being drawn. */
  private watched = false;
  private complete = false;
  private opened = false;
  private grounded = false;
  /** How far the frost is, 0 to 1. With reduced motion there is none, and the style sheet fades the town in. */
  private frost: number;
  /** Gives back the screen that walking takes on a phone. */
  private giveBack = () => {};
  private readonly keys = new Set<string>();
  private hovered: Thing | null = null;
  /** What the caption says; null has it written again. */
  private shown: string | null = '';

  /** Called with every asset of the pack that finished loading. */
  onPiece: (piece: Piece) => void = () => {};
  onComplete: () => void = () => {};

  constructor(private readonly calm: boolean) {
    this.held = calm;
    this.frost = calm ? 1 : 0;
    byId('world-cursors').append(...this.cursors.map(cursor => cursor.element));
    onSight(
      this.view,
      ({ intersectionRatio, isIntersecting }) => {
        this.visible = isIntersecting;
        this.watched = intersectionRatio >= 0.4;
        if (!this.visible) this.keys.clear();
      },
      { threshold: [0, 0.4] },
    );
    onSight(
      this.view,
      ({ isIntersecting }, observer) => {
        if (!isIntersecting) return;
        observer.disconnect();
        this.load();
      },
      // Half a screen ahead: on a phone the whole town is only one screen below the game.
      { rootMargin: '50%' },
    );
    // A browser can take the graphics memory back, for example from a page in the background.
    this.canvas.addEventListener('webglcontextlost', () => {
      this.leave();
      this.town = null;
      byId('world-cursors').hidden = true;
      this.blank('lost');
    });
    this.wirePointer();
    this.wireControls();
  }

  /** Starts when the town comes near: until then it costs nothing. */
  private load(): void {
    this.blank('loading');
    try {
      this.renderer = new Renderer(this.canvas);
      this.town = new Town(this.renderer);
      if (this.calm) this.town.strung = 1;
      this.life = new Life(this.town);
    } catch (error) {
      // Without WebGL 2 the sheet below still shows every asset.
      console.error(error);
      this.view.dataset.mode = 'failed';
      onLanguage(() => (byId('world-text').textContent = t('noWebgl')));
    }
    this.pack
      .load(
        ground => {
          if (!this.town) return;
          this.renderer!.uploadGround(WORLD.width, WORLD.height, ground);
          this.grounded = true;
          if (!this.calm) this.view.dataset.mode = 'frost';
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
        this.blank('failed');
      });
  }
  dress(art: Art): void {
    for (const cursor of this.cursors) cursor.dress(art);
  }

  // ---- Drawing in front of the visitor -------------------------------------------------------------------------------

  /** The first time the visitor sees the town, each agent draws what it once drew of the things on screen. */
  private open(town: Town, renderer: Renderer): void {
    this.opened = true;
    town.planned = false;
    this.say(null);
    // With reduced motion everything is simply there.
    if (this.calm) {
      this.view.dataset.mode = 'tour';
      return;
    }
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
  /** Draws one thing again, by the agent who drew it. Its plan shows at once that it is next. */
  private redraw(item: Thing): void {
    const artist = this.town?.pieces.get(item.key)?.artist;
    if (!this.opened || !artist || item.sketch || item.pending) return;
    item.pending = true;
    item.plan = 1;
    this.queues[artist - 1].unshift({ item, length: 0, ready: false });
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
    const { unit } = renderer;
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

  /** Says a plain sentence in the same place. */
  private note(text: string): void {
    if (this.shown === text) return;
    this.shown = text;
    this.caption.textContent = text;
  }
  /** There is no picture, and the words in its middle say why. */
  private blank(reason: 'loading' | 'failed' | 'lost'): void {
    this.view.dataset.mode = 'empty';
    this.note(t(reason));
  }

  // ---- Controls --------------------------------------------------------------------------------------------------------

  /** With reduced motion the picture does not fly, and before the opening nobody would see it. */
  private get jumps(): boolean {
    return this.calm || !this.opened;
  }
  /** Everything in the town that shows an asset, apart from the explorer and the dog of the visitor. */
  private things(key: string): Thing[] {
    const { town } = this;
    if (!town) return [];
    return [...town.fixed, ...town.moving].filter(item => item.key === key && !town.guests.includes(item));
  }
  /** Whether there is something to show of an asset. */
  has(key: string): boolean {
    return this.things(key).length > 0;
  }
  /** Shows an asset of the pack in the town and draws it again; false if it stands nowhere. */
  show(key: string): boolean {
    const { camera } = this;
    const near = (item: Thing) => Math.hypot(item.x - camera.x, item.y - camera.y);
    const [item] = this.things(key).sort((a, b) => near(a) - near(b));
    if (!item) return false;
    this.leave();
    camera.visit(item.x, item.y - this.town!.pieces.get(key)!.height / 2, this.jumps);
    this.redraw(item);
    return true;
  }

  private wireControls(): void {
    for (const button of byId('world-sights').querySelectorAll<HTMLButtonElement>('[data-sight]'))
      button.addEventListener('click', () => {
        this.leave();
        this.camera.look(button.dataset.sight as Sight, this.jumps);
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
      this.camera.rest();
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
    const { town } = this;
    this.eager = !this.complete;
    if (!town || !this.complete || this.walker) return;
    // Nobody has to wait for the agents before they can walk.
    this.opened = true;
    town.planned = false;
    for (const item of [...town.fixed, ...town.moving]) item.pending = false;
    for (const queue of this.queues) queue.length = 0;
    this.walker = new Walker(town, DOORSTEP[0] * TILE, DOORSTEP[1] * TILE);
    town.guests = [this.walker.explorer, this.walker.husky];
    town.prints = this.walker.prints;
    town.moving.push(...town.guests);
    this.view.dataset.mode = 'walk';
    document.body.classList.add('walking');
    this.giveBack = takeScreen(this.view);
    byId('world-leave').hidden = false;
    this.canvas.focus({ preventScroll: true });
    this.view.scrollIntoView({ block: 'center', behavior: this.calm ? 'instant' : 'smooth' });
  }
  private leave(): void {
    const { walker, town } = this;
    if (!walker || !town) return;
    town.moving = town.moving.filter(item => !town.guests.includes(item));
    town.guests = [];
    town.prints = [];
    town.bubble = null;
    this.walker = null;
    this.view.dataset.mode = 'tour';
    document.body.classList.remove('walking');
    this.giveBack();
    byId('world-leave').hidden = true;
  }

  /** World position of a pointer. */
  private point(event: PointerEvent): [number, number] {
    const { camera, renderer } = this;
    const box = this.canvas.getBoundingClientRect();
    // On a zoomed page a full screen is smaller than its own pixels say.
    const unit = ((renderer?.unit ?? 1) * box.width) / this.canvas.clientWidth;
    return [camera.left + (event.clientX - box.left) / unit, camera.top + (event.clientY - box.top) / unit];
  }
  private wirePointer(): void {
    const { camera, canvas } = this;
    let down: { x: number; y: number; cx: number; cy: number; moved: boolean } | null = null;
    let last = { x: 0, y: 0, at: 0 };
    let speed: [number, number] = [0, 0];
    canvas.addEventListener('pointerdown', event => {
      if (event.button) return;
      down = { x: event.clientX, y: event.clientY, cx: camera.x, cy: camera.y, moved: false };
      last = { x: event.clientX, y: event.clientY, at: event.timeStamp };
      speed = [0, 0];
      canvas.setPointerCapture(event.pointerId);
      camera.grab();
    });
    canvas.addEventListener('pointermove', event => {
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
      const unit = this.renderer?.unit ?? 1;
      const passed = (Math.max(8, event.timeStamp - last.at) / 1000) * unit;
      speed = [(last.x - event.clientX) / passed, (last.y - event.clientY) / passed];
      last = { x: event.clientX, y: event.clientY, at: event.timeStamp };
      camera.drag(down.cx - dx / unit, down.cy - dy / unit);
    });
    const up = (event: PointerEvent, chosen: boolean) => {
      if (!down) return;
      const { moved } = down;
      down = null;
      this.walker?.rest();
      // Whoever rests the finger before lifting it does not push.
      camera.release(event.timeStamp - last.at > 90 ? [0, 0] : speed);
      if (moved || !chosen) return;
      const item = this.town?.at(...this.point(event));
      if (!item) return;
      camera.rest();
      this.redraw(item);
    };
    canvas.addEventListener('pointerup', event => up(event, true));
    canvas.addEventListener('pointercancel', event => up(event, false));
    canvas.addEventListener('pointerleave', () => (this.hovered = null));
  }

  // ---- Every frame -----------------------------------------------------------------------------------------------------

  /** Brings the picture to whoever walks, or to where the arrow keys and the camera want it. */
  private steer(renderer: Renderer, dt: number): void {
    const { camera, keys, walker } = this;
    camera.resize(renderer.width - 1, renderer.height - 1);
    if (walker) camera.follow(walker.explorer.x, walker.explorer.y - 16, dt);
    else {
      const step = (key: string) => (keys.has(key) ? 170 * dt : 0);
      camera.move(step('ArrowRight') - step('ArrowLeft'), step('ArrowDown') - step('ArrowUp'));
      camera.update(dt, !this.calm && this.opened && this.view.dataset.mode === 'tour');
    }
    renderer.camera.x = camera.left;
    renderer.camera.y = camera.top;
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
    this.steer(renderer, dt);
    // It starts when the visitor can see it, and then does not stop halfway.
    if (this.watched || this.frost) this.frost = Math.min(1, this.frost + dt / FROST);
    renderer.frost = 1 - (1 - this.frost) ** 1.5;
    if (this.complete && this.watched && !this.opened && this.frost === 1) this.open(town, renderer);
    const drawing = !this.opened || this.view.dataset.mode === 'drawing';
    if (!this.held && !drawing) {
      this.hour = (this.hour + (dt * 24) / DAY) % 24;
      this.hourInput.value = this.hour.toFixed(1);
    }
    this.clock();
    this.snow += ((this.snowing ? 1 : 0) - this.snow) * Math.min(1, dt * 0.8);
    if (!drawing) {
      if (!this.calm) {
        // Wires are pulled and people and animals come out once their town stands; life.ts itself hides who is under water.
        town.strung = Math.min(1, town.strung + dt * 1.4);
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
      // How to walk, until the visitor does.
      if (!pointed && this.walker && this.walker.walked < 60)
        this.note(t(matchMedia('(pointer: coarse)').matches ? 'walkTouch' : 'walkKeys'));
      else this.say(pointed);
    }
    renderer.render(sky, this.time);
  }
}
