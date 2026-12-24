import urls from 'virtual:pack';
import type { PaintStep } from '../art/steps';
import type { PackAnswer, PackRequest, Piece } from './worker';

/** The asset pack of the town, replayed from its recordings in workers that stay to replay single assets again. */
export class Pack {
  readonly pieces = new Map<string, Piece>();
  private readonly workers: Worker[] = [];
  private readonly home = new Map<string, Worker>();
  private readonly waiting = new Map<string, ((steps: PaintStep[]) => void)[]>();

  /** Loads the files of all agents: `onGround` gets the finished ground, `onPiece` every asset as soon as it is drawn. */
  load(onGround: (ground: Uint8Array) => void, onPiece: (piece: Piece) => void): Promise<void> {
    const queue = urls.map(url => new URL(url, location.href).href);
    let open = queue.length;
    return new Promise((resolve, reject) => {
      const count = Math.min(queue.length, Math.max(1, Math.min(4, (navigator.hardwareConcurrency || 2) - 1)));
      for (let i = 0; i < count; i++) {
        const worker = new Worker(new URL('./worker.ts', import.meta.url), { type: 'module' });
        this.workers.push(worker);
        const next = () => {
          const load = queue.shift();
          if (load) worker.postMessage({ load } satisfies PackRequest);
        };
        worker.onmessage = ({ data }: MessageEvent<PackAnswer>) => {
          if ('error' in data) reject(new Error(data.error));
          else if ('piece' in data) {
            this.pieces.set(data.piece.key, data.piece);
            this.home.set(data.piece.key, worker);
            onPiece(data.piece);
          } else if ('ground' in data) onGround(data.ground);
          else if ('trace' in data) {
            for (const done of this.waiting.get(data.trace) ?? []) done(data.steps);
            this.waiting.delete(data.trace);
          } else {
            next();
            if (--open === 0) resolve();
          }
        };
        worker.onerror = event => reject(new Error(event.message));
        next();
      }
    });
  }

  /** The drawing of an asset in about as many stages as asked for. */
  trace(key: string, stages: number): Promise<PaintStep[]> {
    return new Promise(resolve => {
      const others = this.waiting.get(key);
      if (others) {
        others.push(resolve);
        return;
      }
      this.waiting.set(key, [resolve]);
      this.home.get(key)?.postMessage({ trace: key, stages } satisfies PackRequest);
    });
  }
}
