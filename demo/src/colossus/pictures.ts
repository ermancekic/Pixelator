/** The pictures in demo/colossus, by their path without the ending. Nothing loads before someone asks for it. */
const FILES = Object.fromEntries(
  Object.entries(
    import.meta.glob<string>('../../colossus/*/*.png', { query: '?url&no-inline', import: 'default', eager: true }),
  ).map(([path, url]) => [path.slice('../../colossus/'.length, -'.png'.length), url]),
);

export type Picture = ImageBitmap | HTMLCanvasElement;

/** Another version of a picture, drawn once. */
export function remake(
  width: number,
  height: number,
  paint: (context: CanvasRenderingContext2D) => void,
): HTMLCanvasElement {
  const canvas = document.createElement('canvas');
  canvas.width = width;
  canvas.height = height;
  paint(canvas.getContext('2d')!);
  return canvas;
}

export class Pictures {
  private readonly made = new Map<string, Picture>();
  private readonly loading = new Map<string, Promise<void>>();

  /** Loads a whole folder. Who asks again waits for the same pictures. */
  load(folder: string): Promise<void> {
    let all = this.loading.get(folder);
    if (!all) {
      const keys = Object.keys(FILES).filter(key => key.startsWith(`${folder}/`));
      all = Promise.all(
        keys.map(async key => {
          const answer = await fetch(FILES[key]);
          if (!answer.ok) throw new Error(`${key}: ${answer.status}`);
          this.made.set(key, await createImageBitmap(await answer.blob()));
        }),
      ).then(() => {});
      // After a failure the next one may try again.
      all.catch(() => this.loading.delete(folder));
      this.loading.set(folder, all);
    }
    return all;
  }
  get(key: string): Picture {
    return this.made.get(key)!;
  }
  set(key: string, picture: Picture): void {
    this.made.set(key, picture);
  }
}
