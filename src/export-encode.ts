import { AppError } from './errors.js';
import type { GifContent, ImageContent } from './export-plan.js';
import { encodeGif } from './gif.js';
import { encodePng } from './images.js';

/** The bytes of an image or GIF export file: PNG enlarged by nearest neighbor, or a GIF with index 0 transparent. */
export function encodeExport(content: ImageContent | GifContent): Buffer {
  if (content.kind === 'image') return encodePng(content.width, content.height, content.rgba, content.scale);
  const { scale } = content;
  if (!Number.isInteger(scale) || scale < 1 || scale > 16) throw new AppError('RENDER_SIZE', 'GIF zoom must be a whole number from 1 to 16.');
  const width = content.width * scale; const height = content.height * scale;
  const frames = content.frames.map(frame => {
    const source = frame.indices(); let indices = source;
    if (scale > 1) {
      const enlarged = new Uint8Array(width * height);
      for (let y = 0; y < height; y++) for (let x = 0; x < width; x++) enlarged[y * width + x] = source[Math.floor(y / scale) * content.width + Math.floor(x / scale)];
      indices = enlarged;
    }
    // Browsers treat delays below 2/100 s as 1/10 s, so shorter frames are clamped to 20 ms.
    return { indices, delayCs: Math.max(2, Math.round(frame.durationMs / 10)) };
  });
  return encodeGif(width, height, content.palette, frames, content.loop);
}
