import { MAX_FRAME_MS, MAX_NAME, MIN_FRAME_MS } from '../limits.js';
import type { Rect } from '../types.js';

export function fail(code: string, message: string): never {
  throw new Error(`${code}: ${message}`);
}
export function requireValue(condition: unknown, code: string, message: string): asserts condition {
  if (!condition) fail(code, message);
}

export const integer = (value: unknown): value is number => typeof value === 'number' && Number.isSafeInteger(value);
export const object = (value: unknown): value is Record<string, unknown> =>
  value !== null && typeof value === 'object' && !Array.isArray(value);
export const identifier = (value: unknown): value is string =>
  typeof value === 'string' && /^[a-zA-Z0-9_-]{1,100}$/.test(value);
export const label = (value: unknown, length = MAX_NAME): value is string =>
  typeof value === 'string' && value.trim().length > 0 && value.length <= length;
export const duration = (value: unknown): value is number =>
  integer(value) && value >= MIN_FRAME_MS && value <= MAX_FRAME_MS;
/** A rectangle of whole pixels that covers at least one, wherever it lies. */
export const rectangle = (value: unknown): value is Rect =>
  object(value) &&
  integer(value.x) &&
  integer(value.y) &&
  integer(value.width) &&
  integer(value.height) &&
  value.width >= 1 &&
  value.height >= 1;
/** Whether a rectangle lies on a canvas of the given size. */
export const fits = (rect: Rect, width: number, height: number) =>
  rect.x >= 0 && rect.y >= 0 && rect.x + rect.width <= width && rect.y + rect.height <= height;
export const inside = (rect: Rect, x: number, y: number) =>
  x >= rect.x && y >= rect.y && x < rect.x + rect.width && y < rect.y + rect.height;

export const DURATION_MESSAGE = `Frame duration must be an integer in ${MIN_FRAME_MS}..${MAX_FRAME_MS} ms.`;
