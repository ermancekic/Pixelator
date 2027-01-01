import { onLanguage, t } from '../i18n';
import { onSight } from '../sight';
import { Beast, FAR_TINT, SPEED } from './beast';
import { LANDS, type Land, Scenery } from './land';
import { Pictures, remake } from './pictures';

const byId = <T extends HTMLElement>(id: string) => document.getElementById(id) as T;
const ORDER = Object.keys(LANDS) as Land[];
/** Seconds in one land before the journey goes on, until the visitor chooses one. */
const STAY = 15;
/** Seconds the next land takes to come over the picture, and how many pixels wide its ragged edge is. */
const COMES = 1.3;
const EDGE = 96;
/** Pixels below the walking line, and what has to fit into the picture: the beast from tail to muzzle, and its roofs. */
const FOOTROOM = 56;
const FITS = { width: 540, height: 318 };
const BAYER = [0, 8, 2, 10, 12, 4, 14, 6, 3, 11, 1, 9, 15, 7, 13, 5];

/** The game Colossus on the page: its beast walks through the lands, made of the pictures agents drew with Pixelator. */
export class Colossus {
  private readonly canvas = byId<HTMLCanvasElement>('colossus-view');
  private readonly buttons = [...byId('colossus-lands').querySelectorAll<HTMLButtonElement>('[data-land]')];
  private readonly pictures = new Pictures();
  private readonly scenery = new Scenery(this.pictures);
  private beast: Beast | null = null;
  private readonly sheet = document.createElement('canvas');
  private mask = document.createElement('canvas');
  private land: Land = ORDER[0];
  /** The land that comes from ahead, and how far it has come, 0 to 1. */
  private next: Land | null = null;
  private share = 0;
  private stayed = 0;
  /** The visitor has chosen a land, so the journey stays there. */
  private chosen = false;
  private visible = false;
  private stale = true;
  private time = 0;
  private way = 0;

  constructor(private readonly calm: boolean) {
    onSight(this.canvas, ({ isIntersecting }) => (this.visible = isIntersecting));
    onSight(
      this.canvas,
      ({ isIntersecting }, observer) => {
        if (!isIntersecting) return;
        observer.disconnect();
        void this.load();
      },
      { rootMargin: '75%' },
    );
    for (const button of this.buttons)
      button.addEventListener('click', () => {
        this.chosen = true;
        void this.go(button.dataset.land as Land);
      });
    onLanguage(() => this.canvas.setAttribute('aria-label', t('colossus')));
  }

  private async load(): Promise<void> {
    try {
      await Promise.all([this.scenery.load(this.land), this.pictures.load('beast'), this.pictures.load('town')]);
    } catch (error) {
      // The words and the link to the game stand on their own.
      console.error(error);
      this.canvas.parentElement!.hidden = true;
      byId('colossus-lands').hidden = true;
      return;
    }
    for (const key of ['fore-upper', 'fore-lower', 'hind-upper', 'hind-lower']) {
      const image = this.pictures.get(`beast/${key}`);
      const far = remake(image.width, image.height, context => {
        context.drawImage(image, 0, 0);
        context.globalCompositeOperation = 'multiply';
        context.fillStyle = FAR_TINT;
        context.fillRect(0, 0, image.width, image.height);
        context.globalCompositeOperation = 'destination-in';
        context.drawImage(image, 0, 0);
      });
      this.pictures.set(`beast/${key} far`, far);
    }
    this.beast = new Beast(this.pictures);
    if (this.calm) this.beast.rest();
    this.stale = true;
  }
  /** Lets another land come. The last one asked for wins. */
  private async go(land: Land): Promise<void> {
    this.mark(land);
    this.stayed = 0;
    try {
      await this.scenery.load(land);
    } catch (error) {
      console.error(error);
      this.mark(this.next ?? this.land);
      return;
    }
    if (this.wanted !== land) return;
    // What was on its way is there at once, so a second choice never waits.
    if (this.next) this.land = this.next;
    this.next = land === this.land ? null : land;
    this.share = 0;
    if (this.calm && this.next) this.arrive();
    this.stale = true;
  }
  private wanted: Land = ORDER[0];
  private mark(land: Land): void {
    this.wanted = land;
    for (const button of this.buttons) {
      const own = button.dataset.land === land;
      button.setAttribute('aria-pressed', String(own));
      if (!own) continue;
      // On a phone the row of lands is wider than the screen.
      const row = button.parentElement!;
      const [box, view] = [button.getBoundingClientRect(), row.getBoundingClientRect()];
      row.scrollLeft += box.left - view.left - (view.width - box.width) / 2;
    }
  }
  private arrive(): void {
    this.land = this.next!;
    this.next = null;
    this.stayed = 0;
  }

  /** Whole screen pixels per art pixel, as many as leave room for the beast. */
  private fit(): void {
    const box = this.canvas.parentElement!;
    const density = devicePixelRatio || 1;
    const [wide, high] = [box.clientWidth * density, box.clientHeight * density];
    const pixel = Math.max(1, Math.floor(Math.min(wide / FITS.width, high / FITS.height))) / density;
    const width = Math.ceil(box.clientWidth / pixel);
    const height = Math.ceil(box.clientHeight / pixel);
    const { canvas, sheet } = this;
    if (!width || !height || (canvas.width === width && canvas.height === height)) return;
    for (const one of [canvas, sheet]) Object.assign(one, { width, height });
    canvas.style.width = `${width * pixel}px`;
    canvas.style.height = `${height * pixel}px`;
    box.style.setProperty('--art', `${pixel}px`);
    this.stale = true;
    // Left of the edge nothing, right of it everything, and between them an ordered dither.
    this.mask = remake(width + EDGE, height, context => {
      context.fillRect(EDGE, 0, width, height);
      for (let y = 0; y < height; y++)
        for (let x = 0; x < EDGE; x++)
          if ((BAYER[(y % 4) * 4 + (x % 4)] + 0.5) / 16 < x / EDGE) context.fillRect(x, y, 1, 1);
    });
  }

  private paint(front: boolean): void {
    const context = this.canvas.getContext('2d')!;
    const { width, height } = this.canvas;
    const [middle, ground] = [this.middle, height - FOOTROOM];
    const put = (target: CanvasRenderingContext2D, land: Land) =>
      this.scenery.draw(target, land, this.way, this.time, middle, ground, front);
    if (!this.next) {
      put(context, this.land);
      return;
    }
    const sheet = this.sheet.getContext('2d')!;
    const edge = Math.round(width - this.share * (width + EDGE));
    for (const land of [this.land, this.next]) {
      sheet.clearRect(0, 0, width, height);
      put(sheet, land);
      sheet.globalCompositeOperation = land === this.next ? 'destination-in' : 'destination-out';
      sheet.drawImage(this.mask, edge, 0);
      sheet.globalCompositeOperation = 'source-over';
      context.drawImage(this.sheet, 0, 0);
    }
  }
  /** Column of the beast: more room ahead than behind, as in the game. */
  private get middle(): number {
    const { width } = this.canvas;
    return Math.round(Math.max(214, Math.min(width * 0.42, width - 310)));
  }

  update(dt: number): void {
    const { beast } = this;
    if (!beast || !this.visible) return;
    this.fit();
    if (this.calm) {
      if (!this.stale) return;
    } else {
      this.time += dt;
      this.way += SPEED * dt;
      beast.update(dt);
      if (this.next) {
        this.share += dt / COMES;
        if (this.share >= 1) this.arrive();
      } else if (!this.chosen && (this.stayed += dt) > STAY) {
        void this.go(ORDER[(ORDER.indexOf(this.land) + 1) % ORDER.length]);
      }
    }
    this.stale = false;
    const context = this.canvas.getContext('2d')!;
    context.imageSmoothingEnabled = false;
    this.paint(false);
    beast.draw(context, this.middle, this.canvas.height - FOOTROOM);
    this.paint(true);
  }
}
