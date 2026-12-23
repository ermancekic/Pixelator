import { MAX_FRAMES, MAX_LAYERS } from '../limits.js';
import { PATTERN_IDS, patternAt } from '../paint.js';
import type { Pattern } from '../paint.js';
import type { EditScope, PixelDocument, PixelFrame, PixelLayer, Rect } from '../types.js';
import { fail, fits, identifier, inside, integer, object, rectangle, requireValue } from './checks.js';

/** The raster an operation draws on: the input's own array until the first write replaces it with a copy. */
export interface Target {
  frame: PixelFrame;
  layerId: string;
  pixels: number[];
  copied: boolean;
}
/** A color to paint with: the primary color where the pattern applies, elsewhere the secondary color or nothing. */
export type Ink = { color: number; secondary: number | null; pattern: Pattern };

/** Whether a list holds 1..limit different IDs. */
export const idList = (value: unknown, limit: number): value is string[] =>
  Array.isArray(value) &&
  value.length > 0 &&
  value.length <= limit &&
  value.every(identifier) &&
  new Set(value).size === value.length;
const described = (value: unknown) =>
  object(value) ? ` (x ${value.x}, y ${value.y}, ${value.width}×${value.height})` : '';

/**
 * One batch while its operations run: the document so far, what the scope lets them write, and the checks they share.
 * Whatever the batch does not write stays shared with the input document, which itself never changes.
 */
export class Edit {
  readonly doc: PixelDocument;
  readonly canvas: Rect;
  readonly scopeRect: Rect | undefined;
  /** Whether the running operation drops opaque pixels beyond the canvas instead of failing. */
  clip = false;
  private readonly layerIds: Set<string>;
  /** Writable frames; null means every frame. */
  private readonly frameIds: Set<string> | null;
  /** Rasters this batch has copied and may write in place. */
  private readonly copies = new Set<number[]>();

  constructor(
    original: PixelDocument,
    private readonly scope: EditScope,
  ) {
    const check = (condition: unknown, message: string) => requireValue(condition, 'INVALID_SCOPE', message);
    check(object(scope) && idList(scope.layerIds, MAX_LAYERS), 'Scope must contain unique layer IDs.');
    check(
      scope.frameIds === undefined || idList(scope.frameIds, MAX_FRAMES),
      'frameIds must contain unique frame IDs.',
    );
    for (const permission of ['allowLayerChanges', 'allowPaletteChanges', 'allowFrameChanges'] as const)
      check(
        scope[permission] === undefined || typeof scope[permission] === 'boolean',
        `${permission} must be boolean.`,
      );
    this.canvas = { x: 0, y: 0, width: original.width, height: original.height };
    const rect = scope.rect === undefined ? undefined : this.rect(scope.rect);
    check(
      scope.mask === undefined ||
        (rect &&
          Array.isArray(scope.mask) &&
          scope.mask.length === rect.height &&
          scope.mask.every(row => typeof row === 'string' && row.length === rect.width && /^[.#]+$/.test(row))),
      'mask needs rect and one row of # (writable) and . (protected) per rect row.',
    );
    check(
      scope.layerIds.every(id => original.layers.some(layer => layer.id === id)),
      'Scope contains an unknown layer.',
    );
    check(
      scope.frameIds?.every(id => original.frames.some(frame => frame.id === id)) ?? true,
      'Scope contains an unknown frame.',
    );
    this.scopeRect = rect;
    this.layerIds = new Set(scope.layerIds);
    this.frameIds = scope.frameIds ? new Set(scope.frameIds) : null;
    this.doc = {
      ...original,
      layers: [...original.layers],
      frames: original.frames.map(frame => ({ ...frame, cels: { ...frame.cels } })),
    };
  }

  /** Whether the scope's rectangle and mask allow writing a pixel. */
  writable(x: number, y: number): boolean {
    const rect = this.scopeRect;
    const { mask } = this.scope;
    return !rect || (inside(rect, x, y) && (!mask || mask[y - rect.y][x - rect.x] === '#'));
  }
  writableFrames(): PixelFrame[] {
    return this.doc.frames.filter(frame => !this.frameIds || this.frameIds.has(frame.id));
  }
  private wholeLayers(): boolean {
    return !this.scopeRect && this.doc.layers.every(layer => this.layerIds.has(layer.id));
  }
  requireLayerChanges(): void {
    requireValue(
      this.wholeLayers() &&
        this.writableFrames().length === this.doc.frames.length &&
        this.scope.allowLayerChanges === true,
      'LAYER_CHANGE_FORBIDDEN',
      'Layer and document metadata changes require full scope and allowLayerChanges.',
    );
  }
  requireFrameChanges(): void {
    requireValue(
      this.wholeLayers() && this.scope.allowFrameChanges === true,
      'FRAME_CHANGE_FORBIDDEN',
      'Frame, timing and tag changes require every layer in scope, no rect and allowFrameChanges.',
    );
  }

  /** A layer this batch added belongs to its scope. */
  addLayer(layer: PixelLayer): void {
    this.doc.layers.push(layer);
    for (const frame of this.doc.frames) frame.cels[layer.id] = this.blank();
    this.layerIds.add(layer.id);
  }
  /** A frame this batch added belongs to its scope. */
  addFrame(index: number, frame: PixelFrame): void {
    this.doc.frames.splice(index, 0, frame);
    this.frameIds?.add(frame.id);
  }
  blank(): number[] {
    return new Array<number>(this.canvas.width * this.canvas.height).fill(0);
  }

  frame(value: unknown, { write }: { write: boolean }): PixelFrame {
    const { doc, scope } = this;
    const id =
      value !== undefined
        ? value
        : scope.frameIds?.length === 1
          ? scope.frameIds[0]
          : doc.frames.length === 1
            ? doc.frames[0].id
            : fail('FRAME_REQUIRED', 'frameId is required when several frames are editable.');
    requireValue(typeof id === 'string', 'INVALID_FRAME_ID', 'frameId must be a string.');
    const frame = doc.frames.find(item => item.id === id);
    requireValue(frame, 'UNKNOWN_FRAME', `Unknown frame: ${id}.`);
    requireValue(
      !write || !this.frameIds || this.frameIds.has(id),
      'SCOPE_VIOLATION',
      `Frame ${id} is outside the edit scope.`,
    );
    return frame;
  }
  target({ layerId, frameId }: { layerId: unknown; frameId?: unknown }): Target {
    requireValue(typeof layerId === 'string', 'INVALID_LAYER_ID', 'layerId must be a string.');
    const layer = this.doc.layers.find(item => item.id === layerId);
    requireValue(layer, 'UNKNOWN_LAYER', `Unknown layer: ${layerId}.`);
    requireValue(this.layerIds.has(layerId), 'SCOPE_VIOLATION', `Layer ${layerId} is outside the edit scope.`);
    requireValue(!layer.locked, 'LAYER_LOCKED', `Layer ${layerId} is locked.`);
    const frame = this.frame(frameId, { write: true });
    const pixels = frame.cels[layerId];
    return { frame, layerId, pixels, copied: this.copies.has(pixels) };
  }
  /** A raster as it is now, to read from while the operation writes. */
  snapshot(pixels: number[]): number[] {
    return this.copies.has(pixels) ? pixels.slice() : pixels;
  }

  write(target: Target, x: number, y: number, value: number): void {
    const { width, height } = this.canvas;
    if (x < 0 || y < 0 || x >= width || y >= height) {
      if (this.clip) this.requireNear(x, y);
      else if (value !== 0)
        fail(
          'OUT_OF_BOUNDS',
          `Operation would clip an opaque pixel at (${x}, ${y}); the canvas is ${width}×${height}.`,
        );
      return;
    }
    const index = y * width + x;
    if (target.pixels[index] === value) return;
    if (!this.writable(x, y))
      fail('SCOPE_VIOLATION', `Operation changes the pixel at (${x}, ${y}) outside the edit rectangle or mask.`);
    if (!target.copied) {
      target.pixels = target.frame.cels[target.layerId] = target.pixels.slice();
      target.copied = true;
      this.copies.add(target.pixels);
    }
    target.pixels[index] = value;
  }
  /** Paints one pixel with an ink; a pattern gap without a secondary color stays as it is. */
  paint(target: Target, x: number, y: number, ink: Ink): void {
    const value = patternAt(ink.pattern, x, y) ? ink.color : ink.secondary;
    if (value !== null) this.write(target, x, y, value);
  }

  rect(value: unknown, what = 'Rectangle'): Rect {
    const { width, height } = this.canvas;
    if (rectangle(value) && fits(value, width, height)) return value;
    return fail(
      'INVALID_RECT',
      `${what}${described(value)} must have positive integer dimensions inside the ${width}×${height} canvas.`,
    );
  }
  /** The box of a shape: on the canvas, or with clip at most one canvas size beyond its edges. */
  box(value: unknown, what = 'Rectangle'): Rect {
    if (!this.clip) return this.rect(value, what);
    const { width, height } = this.canvas;
    if (
      rectangle(value) &&
      this.near(value.x, value.y) &&
      value.x + value.width <= 2 * width &&
      value.y + value.height <= 2 * height
    )
      return value;
    return fail(
      'INVALID_RECT',
      `${what}${described(value)} must have positive integer dimensions and reach at most one canvas size beyond the ${width}×${height} canvas with clip.`,
    );
  }
  /** Whether a point lies on the canvas or at most one canvas size beyond it. */
  near(x: number, y: number): boolean {
    const { width, height } = this.canvas;
    return x >= -width && y >= -height && x < 2 * width && y < 2 * height;
  }
  private requireNear(x: number, y: number): void {
    if (!this.near(x, y))
      fail(
        'OUT_OF_BOUNDS',
        `With clip, points may lie at most one canvas size beyond the ${this.canvas.width}×${this.canvas.height} canvas.`,
      );
  }
  /** The end of a line or polygon edge. With clip it is bounded before the edge is drawn, even in transparent ink. */
  point(x: unknown, y: unknown): [number, number] {
    const point: [number, number] = [this.coordinate(x), this.coordinate(y)];
    if (this.clip) this.requireNear(...point);
    return point;
  }
  /** Where a stamp moves an area. The whole area is bounded, also the transparent border that over mode skips. */
  offset(area: Rect, dx: unknown = 0, dy: unknown = 0): [number, number] {
    const x = this.coordinate(dx);
    const y = this.coordinate(dy);
    if (this.clip) {
      this.requireNear(area.x + x, area.y + y);
      this.requireNear(area.x + x + area.width - 1, area.y + y + area.height - 1);
    }
    return [x, y];
  }
  coordinate(value: unknown): number {
    requireValue(integer(value), 'INVALID_COORDINATE', 'Coordinates must be safe integers.');
    return value;
  }
  color(value: unknown): number {
    const { length } = this.doc.palette;
    if (integer(value) && value >= 0 && value < length) return value;
    return fail(
      'INVALID_COLOR',
      `Color ${typeof value === 'number' ? value : 'value'} must be an existing palette index (0..${length - 1}).`,
    );
  }
  ink({ color, pattern, secondary }: { color: unknown; pattern?: Pattern; secondary?: unknown }): Ink {
    const primary = this.color(color);
    const gaps = secondary === undefined ? null : this.color(secondary);
    requireValue(
      pattern === undefined || PATTERN_IDS.includes(pattern),
      'INVALID_OPERATION',
      `pattern must be one of ${PATTERN_IDS.join(', ')}.`,
    );
    return { color: primary, secondary: gaps, pattern: pattern ?? 'solid' };
  }
}
