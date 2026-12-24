import { terrainMap } from '../../web/core/tiles';
import { picture } from './art/picture';
import type { Art } from './art/worker';
import { TILE } from './game/level';
import { LAYERS } from './game/scenery';

/** Everything the page draws outside the game: pictures by asset name, made once. */
export class Pictures {
  private readonly made = new Map<string, HTMLCanvasElement>();
  constructor(readonly arts: ReadonlyMap<string, Art>) {}
  get(key: string, frame = 0): HTMLCanvasElement | null {
    const id = `${key} ${frame}`;
    const art = this.arts.get(key);
    if (!this.made.has(id) && art) this.made.set(id, picture(art, frame));
    return this.made.get(id) ?? null;
  }
}

/** Fits a canvas to its box in art pixels, each a square of --art; returns whether its size changed. */
export function fitArt(canvas: HTMLCanvasElement): boolean {
  const box = canvas.parentElement!;
  const pixel = parseFloat(getComputedStyle(box).getPropertyValue('--art'));
  const width = Math.ceil(box.clientWidth / pixel);
  const height = Math.ceil(box.clientHeight / pixel);
  if (!width || !height || (canvas.width === width && canvas.height === height)) return false;
  canvas.width = width;
  canvas.height = height;
  canvas.style.width = `${width * pixel}px`;
  canvas.style.height = `${height * pixel}px`;
  return true;
}

/** The far landscape of the game with its horizon at `ground`. */
export function drawBackdrop(
  context: CanvasRenderingContext2D,
  pictures: Pictures,
  width: number,
  ground: number,
  layers: readonly string[] = ['sun', ...LAYERS.map(layer => layer.key)],
): void {
  const across = (image: HTMLCanvasElement, bottom: number) => {
    for (let x = 0; x < width; x += image.width) context.drawImage(image, x, bottom - image.height);
  };
  const sky = pictures.get('sky');
  if (sky) across(sky, ground + 26);
  const sun = layers.includes('sun') ? pictures.get('sun') : null;
  if (sun) context.drawImage(sun, Math.round(width * 0.7) - 64, ground - 126);
  for (const layer of LAYERS) {
    const image = layers.includes(layer.key) ? pictures.get(layer.key) : null;
    if (image) across(image, ground + layer.drop);
  }
}

/** Chooses a tile for every filled cell like the editor's terrain brush; the world continues past the edges. */
export function chooseTiles(
  art: Art,
  columns: number,
  rows: number,
  filled: (column: number, row: number) => boolean,
): number[] {
  const shape = Array.from({ length: rows + 2 }, (_, y) =>
    Array.from({ length: columns + 2 }, (_, x) => (filled(x - 1, y - 1) ? '#' : '.')).join(''),
  );
  const map = terrainMap(art.tileset!, 1, shape);
  return Array.from({ length: columns * rows }, (_, cell) => {
    const x = cell % columns;
    return map.tiles[((cell - x) / columns + 1) * map.columns + x + 1] ?? -1;
  });
}

export function drawTiles(
  context: CanvasRenderingContext2D,
  sheet: HTMLCanvasElement,
  tiles: number[],
  columns: number,
  left = 0,
  top = 0,
): void {
  const across = sheet.width / TILE;
  tiles.forEach((id, cell) => {
    if (id < 0) return;
    const x = left + (cell % columns) * TILE;
    const y = top + Math.floor(cell / columns) * TILE;
    context.drawImage(sheet, (id % across) * TILE, Math.floor(id / across) * TILE, TILE, TILE, x, y, TILE, TILE);
  });
}

const BAYER = [0, 8, 2, 10, 12, 4, 14, 6, 3, 11, 1, 9, 15, 7, 13, 5];
/** An ordered dither from nothing to solid, four pixels wide: how one surface sinks into the next in pixel art. */
export function ditherStrip(color: string, rows = 16): string {
  const canvas = document.createElement('canvas');
  canvas.width = 4;
  canvas.height = rows;
  const context = canvas.getContext('2d')!;
  context.fillStyle = color;
  for (let y = 0; y < rows; y++)
    for (let x = 0; x < 4; x++)
      if ((BAYER[(y % 4) * 4 + x] + 0.5) / 16 < (y + 1) / (rows + 1)) context.fillRect(x, y, 1, 1);
  return `url(${canvas.toDataURL()})`;
}
