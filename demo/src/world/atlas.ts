import type { Piece } from './worker';
import { ATLAS, type Renderer, type Spot } from './renderer';

/** One frame of a piece in the atlas, with its place inside the full picture. */
export interface Cell extends Spot {
  x: number;
  y: number;
  ms: number;
}
/** A place where single pictures are drawn again, as large as the largest ship. */
export interface Slot extends Spot {
  taken: boolean;
}
const SLOT = { width: 256, height: 176, across: 8, rows: 3 };

/** Packs every frame of the town into one texture: shelves of similar heights, filled from left to right. */
export class Atlas {
  readonly cells = new Map<string, Cell[]>();
  private readonly shelves: { v: number; height: number; end: number }[] = [];
  private bottom = SLOT.height * SLOT.rows;
  private readonly slots: Slot[] = Array.from({ length: SLOT.across * SLOT.rows }, (_, index) => ({
    u: (index % SLOT.across) * SLOT.width,
    v: Math.floor(index / SLOT.across) * SLOT.height,
    width: SLOT.width,
    height: SLOT.height,
    taken: false,
  }));

  /** One pixel of every palette color, for wires. */
  private readonly inks: [number, number];

  constructor(private readonly renderer: Renderer) {
    this.inks = this.place(33, 1);
    renderer.uploadIndices(
      ...this.inks,
      33,
      1,
      Uint8Array.from({ length: 33 }, (_, index) => index),
    );
  }
  ink(index: number): Spot {
    return { u: this.inks[0] + index, v: this.inks[1], width: 1, height: 1 };
  }

  private place(width: number, height: number): [number, number] {
    const fits = this.shelves
      .filter(shelf => shelf.height >= height && shelf.end + width <= ATLAS.width)
      .sort((a, b) => a.height - b.height)[0];
    let shelf = fits && fits.height <= height * 1.35 + 4 ? fits : undefined;
    const room = Math.ceil(height / 4) * 4;
    if (!shelf && this.bottom + room <= ATLAS.height) {
      shelf = { v: this.bottom, height: room, end: 0 };
      this.bottom += room;
      this.shelves.push(shelf);
    }
    shelf ??= fits;
    if (!shelf) throw new Error('The atlas of the town is full.');
    const at: [number, number] = [shelf.end, shelf.v];
    shelf.end += width;
    return at;
  }

  add(piece: Piece): void {
    this.cells.set(
      piece.key,
      piece.frames.map(({ x, y, width, height, pixels, ms }) => {
        const [u, v] = this.place(width, height);
        this.renderer.uploadIndices(u, v, width, height, pixels);
        return { u, v, width, height, x, y, ms };
      }),
    );
  }

  /** One tile of a tileset. */
  tile(key: string, id: number): Spot | null {
    const cell = this.cells.get(key)?.[0];
    return cell ? { u: cell.u + (id % 8) * 16, v: cell.v + Math.floor(id / 8) * 16, width: 16, height: 16 } : null;
  }

  /** An empty place for a picture that is drawn again, or null if all are in use or it is too large. */
  borrow(width: number, height: number): Slot | null {
    const slot = this.slots.find(item => !item.taken);
    if (!slot || width > SLOT.width || height > SLOT.height) return null;
    slot.taken = true;
    slot.width = width;
    slot.height = height;
    this.renderer.uploadIndices(slot.u, slot.v, width, height, new Uint8Array(width * height));
    return slot;
  }
  release(slot: Slot): void {
    slot.taken = false;
  }
}
