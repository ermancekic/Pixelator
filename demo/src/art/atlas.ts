import { ATLAS_SIZE, type Look, type Renderer } from '../gl/renderer';
import { frameAt } from './picture';
import type { Art } from './worker';

export interface Cell {
  u: number;
  v: number;
  ms: number;
}
export interface Sheet {
  width: number;
  height: number;
  cells: Record<string, Cell[]>;
  ids: Map<string, number>;
  art: Art;
}

/** Packs every frame of every asset into one index texture and draws them by name. */
export class Atlas {
  readonly sheets = new Map<string, Sheet>();
  private x = 0;
  private y = 0;
  private row = 0;
  constructor(readonly renderer: Renderer) {}

  private place(width: number, height: number): [number, number] {
    if (this.x + width > ATLAS_SIZE) {
      this.x = 0;
      this.y += this.row;
      this.row = 0;
    }
    if (this.y + height > ATLAS_SIZE) throw new Error('The sprite atlas is full.');
    const at: [number, number] = [this.x, this.y];
    this.x += width;
    this.row = Math.max(this.row, height);
    return at;
  }

  /** With `hidden` every frame starts empty until show() fills it. */
  add(art: Art, hidden = false): Sheet {
    const cells: Sheet['cells'] = {};
    art.frames.forEach(frame => {
      for (const [group, pixels] of Object.entries(frame.groups)) {
        const [u, v] = this.place(art.width, art.height);
        (cells[group] ??= []).push({ u, v, ms: frame.ms });
        this.renderer.uploadIndices(
          u,
          v,
          art.width,
          art.height,
          hidden && group === 'all' ? new Uint8Array(pixels.length) : pixels,
        );
      }
    });
    const sheet = {
      width: art.width,
      height: art.height,
      cells,
      ids: new Map(art.frames.map((frame, index) => [frame.id, index])),
      art,
    };
    this.sheets.set(art.key, sheet);
    return sheet;
  }

  /** Shows an unfinished stage of the first frame, or all frames finished. */
  show(key: string, pixels?: Uint8Array): void {
    const sheet = this.sheets.get(key);
    if (!sheet) return;
    const rasters = pixels ? [pixels] : sheet.art.frames.map(frame => frame.groups.all);
    rasters.forEach((raster, index) => {
      const { u, v } = sheet.cells.all[index];
      this.renderer.uploadIndices(u, v, sheet.width, sheet.height, raster);
    });
  }

  has(key: string): boolean {
    return this.sheets.has(key);
  }

  /** Frame index of an animation tag at a time; the last frame stays when it does not loop. */
  frameAt(key: string, tag: string, time: number, loop = true): number {
    const sheet = this.sheets.get(key);
    if (!sheet) return 0;
    if (!sheet.art.tags.some(item => item.name === tag)) return sheet.ids.get(tag) ?? 0;
    return frameAt(sheet.art, tag, time, loop);
  }

  duration(key: string, tag: string): number {
    const sheet = this.sheets.get(key);
    const range = sheet?.art.tags.find(item => item.name === tag);
    if (!sheet || !range) return 0;
    let length = 0;
    for (let i = range.from; i <= range.to; i++) length += sheet.cells.all[i].ms;
    return length / 1000;
  }

  draw(
    key: string,
    frame: number,
    x: number,
    y: number,
    flip = false,
    look: Look = {},
    group = 'all',
    scaleX = 1,
    scaleY = 1,
  ): void {
    const sheet = this.sheets.get(key);
    if (!sheet) return;
    const cell = sheet.cells[group][Math.min(frame, sheet.cells[group].length - 1)];
    this.renderer.sprite(
      Math.round(x),
      Math.round(y),
      cell.u,
      cell.v,
      sheet.width,
      sheet.height,
      flip,
      look,
      scaleX,
      scaleY,
    );
  }

  /** Bottom centre of the sprite at (x, y). */
  stand(
    key: string,
    frame: number,
    x: number,
    y: number,
    flip = false,
    look: Look = {},
    group = 'all',
    scaleX = 1,
    scaleY = 1,
  ): void {
    const sheet = this.sheets.get(key);
    if (!sheet) return;
    this.draw(key, frame, x - (sheet.width * scaleX) / 2, y - sheet.height * scaleY, flip, look, group, scaleX, scaleY);
  }

  /** Part of the first frame, e.g. one tile. */
  part(
    key: string,
    frame: number,
    sx: number,
    sy: number,
    w: number,
    h: number,
    x: number,
    y: number,
    look: Look = {},
    flip = false,
  ): void {
    const sheet = this.sheets.get(key);
    if (!sheet) return;
    const cell = sheet.cells.all[Math.min(frame, sheet.cells.all.length - 1)];
    this.renderer.sprite(Math.round(x), Math.round(y), cell.u + sx, cell.v + sy, w, h, flip, look);
  }
}
