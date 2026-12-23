import type { Atlas } from '../art/atlas';
import { Paint } from '../gl/renderer';
import { CHARGE, type Game, RAINBOW } from './game';
import { BASE, type HintId, type Level, TILE } from './level';
import { ROW } from './looks';

/** Glyph order of the font asset, 16 cells of 6×10 pixels per row. */
const GLYPHS = "ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789!?.,:%/+-'()x><^ÄÖÜß";

/** Proportional text from the drawn font; glyph widths are read from the pixels. */
export class Type {
  private readonly widths: number[];
  constructor(private readonly atlas: Atlas) {
    const sheet = atlas.sheets.get('font');
    const pixels = sheet?.art.frames[0].groups.all;
    this.widths = [...GLYPHS].map((_, index) => {
      let width = 0;
      if (sheet && pixels)
        for (let y = 0; y < 10; y++)
          for (let x = 0; x < 6; x++)
            if (pixels[(Math.floor(index / 16) * 10 + y) * sheet.width + (index % 16) * 6 + x])
              width = Math.max(width, x + 1);
      return width;
    });
  }
  width(text: string, scale = 1): number {
    return ([...text.toUpperCase()].reduce((sum, char) => sum + this.advance(char), 0) - 1) * scale;
  }
  private advance(char: string): number {
    const at = GLYPHS.indexOf(char === '×' ? 'x' : char);
    return at < 0 ? 4 : this.widths[at] + 1;
  }
  draw(text: string, x: number, y: number, row: number = 0, shadow = true, scale = 1): void {
    for (const pass of shadow ? [1, 0] : [0]) {
      let at = Math.round(x);
      for (const char of text.toUpperCase()) {
        const index = GLYPHS.indexOf(char === '×' ? 'x' : char);
        if (index >= 0) {
          const sheet = this.atlas.sheets.get('font')!;
          const cell = sheet.cells.all[0];
          this.atlas.renderer.sprite(
            at + pass * scale,
            Math.round(y) + pass * scale,
            cell.u + (index % 16) * 6,
            cell.v + Math.floor(index / 16) * 10,
            6,
            10,
            false,
            { row: pass ? ROW.ink : row, paint: Paint.Always },
            scale,
            scale,
          );
        }
        at += this.advance(char) * scale;
      }
    }
  }
}

/** Far to near: how far a layer sits below the horizon and how much it follows the camera. */
export const LAYERS = [
  { key: 'clouds', drop: -34, x: 0.05, y: 0.1, drift: 2.2 },
  { key: 'mountains', drop: 6, x: 0.12, y: 0.16, drift: 0 },
  { key: 'hills', drop: 26, x: 0.25, y: 0.3, drift: 0 },
  { key: 'forest', drop: 54, x: 0.45, y: 0.5, drift: 0 },
] as const;

/** View position of the last row of a backdrop layer. */
export function layerBottom(game: Game, cy: number, drop: number, follow: number): number {
  const { height } = game.renderer;
  const ground = height - game.below;
  return Math.round(ground + drop + (BASE * TILE + game.below - height - cy) * follow);
}

export function drawBackdrop(game: Game, cx: number, cy: number): void {
  const { renderer, atlas } = game;
  const { width, height } = renderer;
  const sky = atlas.sheets.get('sky');
  const far = { paint: Paint.Backdrop };
  if (sky) {
    const bottom = layerBottom(game, cy, 26, 0.06);
    const top = bottom - sky.height;
    if (top > 0) renderer.rect(0, 0, width, top, sky.art.frames[0].groups.all[0], far);
    for (let x = 0; x < width; x += sky.width) atlas.draw('sky', 0, x, top, false, far);
    if (bottom < height) renderer.rect(0, bottom, width, height - bottom, sky.art.frames[0].groups.all.at(-1)!, far);
  }
  const sunX = width * 0.7 - cx * 0.012;
  const sunY = layerBottom(game, cy, -62, 0.08);
  atlas.draw('sun', 0, sunX - 64, sunY - 64, false, far);
  renderer.glow(sunX, sunY, 150, [1, 0.55, 0.3], 0.13);
  for (const layer of LAYERS) {
    const sheet = atlas.sheets.get(layer.key);
    if (!sheet) continue;
    const bottom = layerBottom(game, cy, layer.drop, layer.y);
    const offset = Math.floor(cx * layer.x + game.time * layer.drift) % sheet.width;
    for (let x = -offset; x < width; x += sheet.width) atlas.draw(layer.key, 0, x, bottom - sheet.height, false, far);
    if (layer.key !== 'clouds' && bottom < height) {
      const pixels = sheet.art.frames[0].groups.all;
      const index = pixels[pixels.length - 1];
      if (index) renderer.rect(0, bottom, width, height - bottom, index, far);
    }
    if (layer.key === 'mountains' && game.dressed)
      for (let i = 0; i < 4; i++)
        atlas.draw(
          'bird',
          atlas.frameAt('bird', 'flap', game.time + i * 0.17),
          ((game.time * 11 + i * 23 + Math.sin(i * 9) * 9 - cx * 0.16 + 4000) % (width + 160)) - 60,
          bottom - 128 + (i % 2) * 13 + Math.sin(game.time * 1.3 + i) * 3,
          false,
          far,
        );
  }
}

const HINTS: Record<
  HintId,
  { en: Record<'keys' | 'touch' | 'pad', string>; de: Record<'keys' | 'touch' | 'pad', string> }
> = {
  move: {
    en: { keys: '< > OR A D: RUN', touch: '< >: RUN', pad: 'STICK: RUN' },
    de: { keys: '< > ODER A D: LAUFEN', touch: '< >: LAUFEN', pad: 'STICK: LAUFEN' },
  },
  jump: {
    en: {
      keys: 'SPACE: JUMP. TWICE: PAINT SPIN!',
      touch: '^: JUMP. TWICE: PAINT SPIN!',
      pad: 'A: JUMP. TWICE: PAINT SPIN!',
    },
    de: {
      keys: 'LEERTASTE: SPRUNG. 2x: FARBWIRBEL!',
      touch: '^: SPRUNG. 2x: FARBWIRBEL!',
      pad: 'A: SPRUNG. 2x: FARBWIRBEL!',
    },
  },
  paint: {
    en: { keys: 'X OR CLICK: THROW PAINT', touch: 'BRUSH: THROW PAINT', pad: 'X: THROW PAINT' },
    de: { keys: 'X ODER KLICK: FARBE WERFEN', touch: 'PINSEL: FARBE WERFEN', pad: 'X: FARBE WERFEN' },
  },
  sketch: {
    en: {
      keys: 'PAINT THE SKETCHES TO STAND ON THEM',
      touch: 'PAINT THE SKETCHES TO STAND ON THEM',
      pad: 'PAINT THE SKETCHES TO STAND ON THEM',
    },
    de: {
      keys: 'MALE SKIZZEN AUS, DANN TRAGEN SIE DICH',
      touch: 'MALE SKIZZEN AUS, DANN TRAGEN SIE DICH',
      pad: 'MALE SKIZZEN AUS, DANN TRAGEN SIE DICH',
    },
  },
  bounce: {
    en: {
      keys: 'PAINT THE BUD, THEN JUMP ON IT',
      touch: 'PAINT THE BUD, THEN JUMP ON IT',
      pad: 'PAINT THE BUD, THEN JUMP ON IT',
    },
    de: {
      keys: 'BEMALE DIE KNOSPE UND SPRING DRAUF',
      touch: 'BEMALE DIE KNOSPE UND SPRING DRAUF',
      pad: 'BEMALE DIE KNOSPE UND SPRING DRAUF',
    },
  },
  boss: {
    en: { keys: 'HE IS AHEAD. FULL COLOR!', touch: 'HE IS AHEAD. FULL COLOR!', pad: 'HE IS AHEAD. FULL COLOR!' },
    de: {
      keys: 'DA VORN IST ER. VOLLE FARBE!',
      touch: 'DA VORN IST ER. VOLLE FARBE!',
      pad: 'DA VORN IST ER. VOLLE FARBE!',
    },
  },
};

/** Greedy lines no wider than the space. */
function wrap(type: Type, text: string, space: number): string[] {
  const lines = [''];
  for (const word of text.split(' ')) {
    const next = lines.at(-1) ? lines.at(-1) + ' ' + word : word;
    if (type.width(next) > space && lines.at(-1)) lines.push(word);
    else lines[lines.length - 1] = next;
  }
  return lines;
}

export function drawBubble(game: Game, hint: Level['hints'][number], cx: number, cy: number): void {
  const { type, renderer } = game;
  const lines = wrap(type, HINTS[hint.id][game.lang][game.input.device], Math.min(170, renderer.width - 40));
  const width = Math.max(...lines.map(line => type.width(line))) + 14;
  const height = lines.length * 11 + 9;
  const x = Math.round(Math.max(6, Math.min(renderer.width - width - 6, hint.x - cx - width / 2)));
  const y = Math.round(hint.y - cy - 74 - height + Math.sin(game.time * 2) * 1.5);
  const look = { paint: Paint.Always };
  renderer.rect(x + 1, y, width - 2, height, 1, look);
  renderer.rect(x, y + 1, width, height - 2, 1, look);
  renderer.rect(x + 2, y + 1, width - 4, height - 2, 31, look);
  renderer.rect(x + 1, y + 2, width - 2, height - 4, 31, look);
  renderer.rect(x + 2, y + height - 3, width - 4, 1, 30, look);
  lines.forEach((line, index) => type.draw(line, x + 7, y + 5 + index * 11, ROW.ink, false));
}

export function drawHud(game: Game): void {
  const { renderer, atlas, type, player, level } = game;
  const { width, height } = renderer;
  const look = { paint: Paint.Always };
  const inset = 8;
  // The pause button of the page sits in the top right corner.
  const right = Math.ceil((56 * Math.min(devicePixelRatio || 1, 3)) / renderer.scale);
  for (let i = 0; i < 4; i++)
    atlas.draw(
      'heart',
      i < player.hp ? 0 : 1,
      inset + i * 15,
      inset - 1 + (player.hp === 1 && i === 0 ? Math.round(Math.sin(game.time * 9)) : 0),
      false,
      look,
    );
  atlas.draw('pigment', 0, inset, inset + 16, false, look); // Pigments charge the rainbow brush; while it lasts, the bar runs down.
  const cells = 12;
  const lit = Math.ceil((game.player.rainbow > 0 ? game.player.rainbow / RAINBOW : game.charge / CHARGE) * cells);
  renderer.rect(inset + 17, inset + 20, cells * 4 + 3, 8, 1, look);
  renderer.rect(inset + 18, inset + 21, cells * 4 + 1, 6, 27, look);
  for (let i = 0; i < lit; i++) {
    const paint = game.player.rainbow > 0 ? (i + Math.floor(game.time * 12)) % 5 : Math.floor(i / 2.4);
    renderer.rect(inset + 19 + i * 4, inset + 22, 3, 4, [9, 14, 20, 25, 5][paint], look);
  }
  const share = game.painted;
  const bar = Math.min(96, Math.floor(width * 0.26));
  const x = width - bar - right;
  const y = inset + 2;
  renderer.rect(x - 1, y - 1, bar + 2, 9, 1, look);
  renderer.rect(x, y, bar, 7, 27, look);
  const fill = Math.round(bar * share);
  for (let i = 0; i < 5; i++) {
    const from = Math.round((bar / 5) * i);
    const to = Math.min(fill, Math.round((bar / 5) * (i + 1)));
    if (to > from) {
      const color = [9, 14, 20, 25, 5][i];
      renderer.rect(x + from, y, to - from, 7, color, look);
      renderer.rect(x + from, y + 1, to - from, 1, [10, 16, 21, 26, 6][i], look);
    }
  }
  const label = Math.round(share * 100) + '%';
  type.draw(label, x - type.width(label) - 5, y - 1);
  level.slimes.forEach((slime, index) =>
    atlas.part(
      'slime',
      atlas.frameAt('slime', 'bounce', 0),
      3,
      8,
      18,
      16,
      width - right + 1 - 19 * (level.slimes.length - index),
      inset + 13,
      { row: slime.free ? ROW.slime + slime.look : ROW.locked, paint: Paint.Always },
    ),
  );
  if (game.boss && !game.boss.beaten) {
    // Between the two corners, or below them on an upright phone: the thumbs need the lower edge.
    const roomy = width >= 420;
    const wide = roomy ? Math.min(170, width - 280) : width - 2 * inset;
    const left = Math.round((width - wide) / 2);
    const top = inset + (roomy ? 12 : 48);
    const share = game.boss.hp / game.boss.max;
    const name = game.lang === 'de' ? 'DER RADIERER' : 'THE ERASER';
    type.draw(name, left, top - 11);
    renderer.rect(left - 1, top - 1, wide + 2, 9, 1, look);
    renderer.rect(left, top, wide, 7, 27, look);
    renderer.rect(left, top, Math.round(wide * share), 7, 9, look);
    renderer.rect(left, top + 1, Math.round(wide * share), 1, 10, look);
    renderer.rect(left, top + 5, Math.round(wide * share), 2, 8, look);
  }
  if (game.banner.time < 2.4) {
    const t = game.banner.time;
    const slide = t < 0.25 ? (1 - t / 0.25) ** 2 * 80 : t > 2.1 ? -80 * ((t - 2.1) / 0.3) ** 2 : 0;
    const text = game.banner.text;
    const scale = width > 330 ? 3 : 2;
    const w = type.width(text, scale);
    const y0 = Math.round(Math.max(width < 420 ? 78 : 60, height * 0.2));
    renderer.rect(0, y0 - 9, width, 7 * scale + 20, 1, { ...look, alpha: 0.72 });
    type.draw(text, (width - w) / 2 + slide, y0, ROW.gold, true, scale);
  }
}
