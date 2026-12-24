import type { PixelDocument } from '../../../web/core/types';
import type { PieceRecording } from '../../pack';
import { frameIndices, replay } from '../art/replay';
import { type PaintStep, paintSteps } from '../art/steps';
import { type Tiles, bake } from './ground';
import { DIM, GLOW } from './palette';

/** A lit spot of a picture: its middle and the size of the box around it. */
interface Lamp {
  x: number;
  y: number;
  area: number;
}
/** One frame, cut to what is drawn on it. */
export interface Cel {
  ms: number;
  x: number;
  y: number;
  width: number;
  height: number;
  pixels: Uint8Array;
  lamps: Lamp[];
}
/** One asset of the pack, ready to be placed in the world. */
export interface Piece extends Pick<
  PieceRecording,
  'key' | 'title' | 'group' | 'artist' | 'revised' | 'foot' | 'smoke' | 'floating'
> {
  width: number;
  height: number;
  tile: number;
  tags: PixelDocument['tags'];
  tileset?: PixelDocument['tileset'];
  frames: Cel[];
  /** How many drawing operations it took. */
  operations: number;
}
export type PackRequest = { load: string } | { trace: string; stages: number };
export type PackAnswer =
  | { piece: Piece }
  | { ground: Uint8Array }
  | { done: true }
  | { trace: string; steps: PaintStep[] }
  | { error: string };

function cut(raster: Uint8Array, width: number, height: number): Omit<Cel, 'ms' | 'lamps'> {
  let x0 = width;
  let y0 = height;
  let x1 = -1;
  let y1 = -1;
  for (let i = 0; i < raster.length; i++)
    if (raster[i]) {
      const x = i % width;
      const y = (i - x) / width;
      if (x < x0) x0 = x;
      if (x > x1) x1 = x;
      if (y < y0) y0 = y;
      if (y > y1) y1 = y;
    }
  if (x1 < 0) return { x: 0, y: 0, width: 1, height: 1, pixels: new Uint8Array(1) };
  const w = x1 - x0 + 1;
  const pixels = new Uint8Array(w * (y1 - y0 + 1));
  for (let y = y0; y <= y1; y++) pixels.set(raster.subarray(y * width + x0, y * width + x1 + 1), (y - y0) * w);
  return { x: x0, y: y0, width: w, height: y1 - y0 + 1, pixels };
}

/** Finds windows and lamps: groups of light colors, joined across the bars between the panes of one window. */
function lampsOf(raster: Uint8Array, width: number, height: number): Lamp[] {
  const lit = (x: number, y: number) =>
    x >= 0 && y >= 0 && x < width && y < height && (raster[y * width + x] === GLOW || raster[y * width + x] === DIM);
  const seen = new Uint8Array(raster.length);
  const lamps: Lamp[] = [];
  for (let start = 0; start < raster.length; start++) {
    if (seen[start] || !lit(start % width, Math.floor(start / width))) continue;
    const queue = [start];
    seen[start] = 1;
    let [x0, y0, x1, y1] = [width, height, 0, 0];
    for (let at = queue.pop(); at !== undefined; at = queue.pop()) {
      const x = at % width;
      const y = (at - x) / width;
      x0 = Math.min(x0, x);
      y0 = Math.min(y0, y);
      x1 = Math.max(x1, x);
      y1 = Math.max(y1, y);
      for (let dy = -2; dy <= 2; dy++)
        for (let dx = -2; dx <= 2; dx++) {
          const next = at + dy * width + dx;
          if (lit(x + dx, y + dy) && !seen[next]) {
            seen[next] = 1;
            queue.push(next);
          }
        }
    }
    const [w, h] = [x1 - x0 + 1, y1 - y0 + 1];
    if (w * h >= 3) lamps.push({ x: x0 + w / 2, y: y0 + h / 2, area: w * h });
  }
  return lamps.sort((a, b) => b.area - a.area).slice(0, 14);
}

const recordings = new Map<string, PieceRecording>();
/** The tilesets of the ground, which come together in one file. */
const sheets = new Map<string, Tiles>();
const answer = (message: PackAnswer, transfer: ArrayBuffer[] = []) => self.postMessage(message, { transfer });

function piece(recording: PieceRecording): Piece {
  const { key, title, group, artist, revised, foot, smoke, floating, create, batches } = recording;
  const doc = replay(recording);
  return {
    key,
    title,
    group,
    artist,
    revised,
    foot,
    smoke,
    floating,
    width: doc.width,
    height: doc.height,
    tile: create.tileWidth ?? 0,
    tags: doc.tags,
    tileset: doc.tileset,
    frames: doc.frames.map(frame => {
      const raster = frameIndices(doc, frame);
      const whole = { x: 0, y: 0, width: doc.width, height: doc.height, pixels: raster };
      return {
        ms: frame.durationMs,
        // Tiles are looked up by their place on the sheet, so a tileset keeps its full size.
        ...(create.tileWidth ? whole : cut(raster, doc.width, doc.height)),
        lamps: create.tileWidth ? [] : lampsOf(raster, doc.width, doc.height),
      };
    }),
    operations: batches.reduce((sum, batch) => sum + batch.ops.length, 0),
  };
}

self.onmessage = async ({ data }: MessageEvent<PackRequest>) => {
  try {
    if ('trace' in data) {
      const { steps } = paintSteps(recordings.get(data.trace)!, data.stages);
      answer(
        { trace: data.trace, steps },
        steps.map(step => step.pixels.buffer as ArrayBuffer),
      );
      return;
    }
    for (const recording of (await (await fetch(data.load)).json()) as PieceRecording[]) {
      recordings.set(recording.key, recording);
      const made = piece(recording);
      if (made.tileset && made.group === 'ground')
        sheets.set(made.key, {
          width: made.width,
          pixels: made.frames[0].pixels.slice(),
          tileset: made.tileset,
        });
      answer(
        { piece: made },
        made.frames.map(frame => frame.pixels.buffer as ArrayBuffer),
      );
    }
    if (sheets.size) {
      const ground = bake(sheets);
      sheets.clear();
      answer({ ground }, [ground.buffer as ArrayBuffer]);
    }
    answer({ done: true });
  } catch (error) {
    answer({ error: String(error) });
  }
};
