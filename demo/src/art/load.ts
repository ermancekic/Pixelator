import type { Art, ArtRequest } from './worker';

/** Every recording in demo/art. The page ships no image files: these logs are all the art there is. */
const urls = import.meta.glob<string>('../../art/*.json', { query: '?url', import: 'default', eager: true });
export const RECORDINGS: Record<string, string> = Object.fromEntries(
  Object.entries(urls).map(([path, url]) => [path.split('/').pop()!.replace('.json', ''), url]),
);

/** Layers the game draws separately, so Dab can run and paint at the same time. */
const GROUPS: Record<string, Record<string, string[]>> = {
  dab: { legs: ['legs'], top: ['brush_back', 'back_arm', 'body', 'head', 'face', 'brush', 'arm'] },
};

/** Replays the recordings in workers, the ones in `paintOrder` first and in visible stages. */
export function loadArt(paintOrder: string[], stages: number, onArt: (art: Art) => void): Promise<void> {
  const queue: ArtRequest[] = [
    ...paintOrder.filter(key => RECORDINGS[key]),
    ...Object.keys(RECORDINGS).filter(key => !paintOrder.includes(key)),
  ].map(key => ({
    key,
    url: new URL(RECORDINGS[key], location.href).href,
    steps: paintOrder.includes(key) ? stages : 0,
    groups: GROUPS[key] ?? {},
  }));
  let open = queue.length;
  return new Promise((resolve, reject) => {
    const count = Math.min(queue.length, Math.max(1, Math.min(4, (navigator.hardwareConcurrency || 2) - 1)));
    for (let i = 0; i < count; i++) {
      const worker = new Worker(new URL('./worker.ts', import.meta.url), { type: 'module' });
      const next = () => {
        const job = queue.shift();
        if (job) worker.postMessage(job);
        else worker.terminate();
      };
      worker.onmessage = ({ data }: MessageEvent<{ art: Art } | { key: string; error: string }>) => {
        if ('error' in data) {
          reject(new Error(`${data.key}: ${data.error}`));
          return;
        }
        onArt(data.art);
        next();
        if (--open === 0) resolve();
      };
      worker.onerror = event => reject(new Error(event.message));
      next();
    }
  });
}
