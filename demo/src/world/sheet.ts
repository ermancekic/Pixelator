import { rgb, toImage } from '../art/picture';
import { language, onLanguage, t } from '../i18n';
import { roving } from '../roving';
import { onSight } from '../sight';
import { HARBOR, HARBOR_NAMES } from './palette';
import type { World } from './world';
import type { Cel, Piece } from './worker';

const byId = <T extends HTMLElement>(id: string) => document.getElementById(id) as T;
const COLORS = rgb(HARBOR);

interface Card {
  piece: Piece;
  button: HTMLButtonElement;
  context: CanvasRenderingContext2D;
  frame: number;
}

/** Everything one agent drew, at one scale; a click shows it in the town. */
export class PackSheet {
  private readonly tabs = [...byId('pack-tabs').querySelectorAll<HTMLButtonElement>('[role="tab"]')];
  private readonly sheet = byId('pack-sheet');
  private readonly name = byId('pack-name');
  private readonly cards = new Map<string, Card>();
  private artist = 2;
  private pointed: Piece | null = null;
  private visible = false;
  private time = 0;
  private frames = 0;

  constructor(
    private readonly world: World,
    private readonly calm: boolean,
  ) {
    world.onPiece = piece => this.add(piece);
    world.onComplete = () => {
      this.facts();
      // Tiles of the ground, smoke and the like stand nowhere in the town, so a click has nothing to show.
      for (const { piece, button } of this.cards.values()) button.ariaDisabled = world.has(piece.key) ? null : 'true';
    };
    for (const tab of this.tabs) tab.addEventListener('click', () => this.choose(Number(tab.dataset.artist)));
    roving(
      byId('pack-tabs'),
      () => this.tabs,
      tab => this.choose(Number(tab.dataset.artist)),
    );
    onSight(this.sheet, ({ isIntersecting }) => (this.visible = isIntersecting));
    onLanguage(() => {
      for (const { piece, button } of this.cards.values()) button.setAttribute('aria-label', this.title(piece));
      this.facts();
      this.describe(this.pointed);
    });
    const body = byId('pack-body');
    for (const name of ['slate', 'shadow'])
      body.style.setProperty(`--pack-${name}`, HARBOR[HARBOR_NAMES.indexOf(name)]);
    byId('pack-more').addEventListener('click', () => body.classList.add('open'));
    // Only a sheet that is taller than its window fades out and offers the rest.
    const cut = () => body.classList.toggle('cut', this.sheet.scrollHeight > this.sheet.clientHeight + 8);
    new ResizeObserver(cut).observe(this.sheet);
    new MutationObserver(cut).observe(this.sheet, { childList: true });
    this.choose(this.artist);
  }

  private title(piece: Piece): string {
    return piece.title[language() === 'de' ? 1 : 0];
  }
  private facts(): void {
    if (!this.cards.size || !this.frames) return;
    const locale = language() === 'de' ? 'de-DE' : 'en-US';
    byId('pack-facts').textContent = t('packFacts', {
      assets: this.cards.size.toLocaleString(locale),
      frames: this.frames.toLocaleString(locale),
    });
  }
  private describe(piece: Piece | null): void {
    this.pointed = piece;
    this.name.textContent = piece
      ? t('pieceFacts', {
          name: this.title(piece),
          size: t(piece.frames.length > 1 ? 'size' : 'sizeOne', {
            width: piece.width,
            height: piece.height,
            frames: piece.frames.length,
          }),
          operations: piece.operations.toLocaleString(language() === 'de' ? 'de-DE' : 'en-US'),
        })
      : '';
  }

  private add(piece: Piece): void {
    const button = document.createElement('button');
    button.type = 'button';
    button.className = 'piece';
    button.setAttribute('aria-label', this.title(piece));
    const canvas = document.createElement('canvas');
    canvas.width = piece.width;
    canvas.height = piece.height;
    canvas.style.setProperty('--width', String(piece.width));
    button.append(canvas);
    button.addEventListener('click', () => {
      if (this.world.show(piece.key))
        byId('world-view').scrollIntoView({ block: 'center', behavior: this.calm ? 'instant' : 'smooth' });
    });
    for (const type of ['pointerenter', 'focus']) button.addEventListener(type, () => this.describe(piece));
    const card: Card = { piece, button, context: canvas.getContext('2d')!, frame: -1 };
    this.frames += piece.frames.length;
    this.cards.set(piece.key, card);
    // Standing still, an animation shows its fullest picture: a whale at its highest, not the empty sea before it.
    const size = (frame: Cel) => frame.width * frame.height;
    this.paint(card, piece.frames.indexOf([...piece.frames].sort((a, b) => size(b) - size(a))[0]));
    if (piece.artist === this.artist) this.lay();
  }
  /** Large pictures first; people, tiles and small things then stand in rows of their own height. */
  private lay(): void {
    const own = [...this.cards.values()].filter(({ piece }) => piece.artist === this.artist);
    own.sort((a, b) => b.piece.height - a.piece.height || b.piece.width - a.piece.width);
    this.sheet.replaceChildren(...own.map(({ button }) => button));
  }
  private choose(artist: number): void {
    this.artist = artist;
    for (const tab of this.tabs) {
      const own = Number(tab.dataset.artist) === artist;
      tab.setAttribute('aria-selected', String(own));
      tab.tabIndex = own ? 0 : -1;
      if (own) this.sheet.setAttribute('aria-labelledby', tab.id);
    }
    this.describe(null);
    this.lay();
  }

  private paint(card: Card, frame: number): void {
    if (card.frame === frame) return;
    card.frame = frame;
    const { x, y, width, height, pixels }: Cel = card.piece.frames[frame];
    card.context.clearRect(0, 0, card.piece.width, card.piece.height);
    card.context.putImageData(toImage(pixels, width, height, COLORS), x, y);
  }
  /** Plays the animations of the open sheet, one tag after the other. */
  update(dt: number): void {
    if (!this.visible || this.calm) return;
    this.time += dt;
    for (const card of this.cards.values()) {
      const { frames, artist, tile } = card.piece;
      if (artist !== this.artist || frames.length < 2 || tile) continue;
      let at = (this.time * 1000) % frames.reduce((sum, frame) => sum + frame.ms, 0);
      let index = 0;
      while (index < frames.length - 1 && at >= frames[index].ms) at -= frames[index++].ms;
      this.paint(card, index);
    }
  }
}
