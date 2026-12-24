import { PALETTE } from './palette';
import type { Art } from './worker';

export const rgb = (colors: readonly string[]) =>
  colors.map(hex => [1, 3, 5].map(at => parseInt(hex.slice(at, at + 2), 16)));
const RGB = rgb(PALETTE);

/** Palette indices as an image, optionally with other colors. */
export function toImage(pixels: Uint8Array, width: number, height: number, colors: number[][] = RGB): ImageData {
  const image = new ImageData(width, height);
  for (let i = 0; i < pixels.length; i++)
    if (pixels[i]) {
      const [r, g, b] = colors[pixels[i]];
      image.data.set([r, g, b, 255], i * 4);
    }
  return image;
}

let scratch: HTMLCanvasElement | null = null;
export function paintImage(
  context: CanvasRenderingContext2D,
  image: ImageData,
  x: number,
  y: number,
  scale: number,
): void {
  scratch ??= document.createElement('canvas');
  scratch.width = image.width;
  scratch.height = image.height;
  scratch.getContext('2d')!.putImageData(image, 0, 0);
  context.imageSmoothingEnabled = false;
  context.drawImage(scratch, x, y, image.width * scale, image.height * scale);
}

/** One frame as a canvas of its own size, for scenes that are drawn in art pixels and enlarged by the style sheet. */
export function picture(art: Art, frame = 0, colors: number[][] = RGB): HTMLCanvasElement {
  const canvas = document.createElement('canvas');
  canvas.width = art.width;
  canvas.height = art.height;
  canvas.getContext('2d')!.putImageData(toImage(art.frames[frame].groups.all, art.width, art.height, colors), 0, 0);
  return canvas;
}

/** The box around the drawn pixels: x, y, width, height. */
export function bounds(pixels: Uint8Array, width: number, height: number): [number, number, number, number] {
  let x0 = width;
  let y0 = height;
  let x1 = 0;
  let y1 = 0;
  for (let i = 0; i < pixels.length; i++)
    if (pixels[i]) {
      const x = i % width;
      const y = (i - x) / width;
      x0 = Math.min(x0, x);
      y0 = Math.min(y0, y);
      x1 = Math.max(x1, x);
      y1 = Math.max(y1, y);
    }
  return x1 < x0 ? [0, 0, width, height] : [x0, y0, x1 - x0 + 1, y1 - y0 + 1];
}

/** Frame index of an animation tag at a time; the last frame stays when it does not loop. */
export function frameAt(
  art: Pick<Art, 'tags'> & { frames: readonly { ms: number }[] },
  tag: string,
  seconds: number,
  loop = true,
): number {
  const range = art.tags.find(item => item.name === tag);
  if (!range) return 0;
  let length = 0;
  for (let i = range.from; i <= range.to; i++) length += art.frames[i].ms;
  let at = seconds * 1000;
  if (loop) at %= length;
  else if (at >= length) return range.to;
  for (let i = range.from; i <= range.to; i++) {
    at -= art.frames[i].ms;
    if (at < 0) return i;
  }
  return range.to;
}
