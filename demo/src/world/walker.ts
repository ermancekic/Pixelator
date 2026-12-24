import { TILE, type Terrain, has, standable } from './plan';
import { type Print, type Thing, type Town, thing } from './town';

const KEYS: Record<string, [x: number, y: number]> = {
  ArrowLeft: [-1, 0],
  KeyA: [-1, 0],
  ArrowRight: [1, 0],
  KeyD: [1, 0],
  ArrowUp: [0, -1],
  KeyW: [0, -1],
  ArrowDown: [0, 1],
  KeyS: [0, 1],
};
const SPEED = 62;
/** Steps the dog stays behind. */
const LEASH = 26;
/** Where boots leave no prints. */
const HARD: Terrain[] = ['quay', 'ice', 'plaza', 'road'];

/** The visitor's explorer and the husky that follows; keys or a finger on the picture lead the way. */
export class Walker {
  readonly explorer: Thing;
  readonly husky: Thing;
  /** Direction of the finger, at most 1 long. */
  stick: [number, number] = [0, 0];
  private readonly held = new Set<string>();
  private readonly trail: [number, number][] = [];
  private steps = 0;
  /** Pixels walked so far. */
  walked = 0;
  /** Footprints in the snow, the oldest first. */
  readonly prints: Print[] = [];

  constructor(
    private readonly town: Town,
    x: number,
    y: number,
  ) {
    this.explorer = thing('explorer', x, y, { tag: 'idle' });
    this.husky = thing('husky', x - 26, y + 1, { tag: 'sit' });
  }

  /** Takes a key if it leads somewhere. */
  key(event: KeyboardEvent, down: boolean): boolean {
    // A shortcut ends the walk, as not every system tells when the other key is let go.
    if (event.ctrlKey || event.metaKey || event.altKey) {
      this.held.clear();
      return false;
    }
    if (!KEYS[event.code]) return false;
    if (!down) return this.held.delete(event.code);
    // The slider of the clock and the tabs need their arrow keys themselves.
    if (event.defaultPrevented || (event.target as Element | null)?.tagName === 'INPUT') return false;
    this.held.add(event.code);
    return true;
  }
  rest(): void {
    this.held.clear();
    this.stick = [0, 0];
  }

  private free(x: number, y: number): boolean {
    return standable(x, y, this.town.feet);
  }

  update(dt: number): void {
    const { explorer, husky, trail } = this;
    let [x, y] = this.stick;
    for (const code of this.held) {
      x += KEYS[code][0];
      y += KEYS[code][1];
    }
    const length = Math.hypot(x, y);
    if (length > 0.15) {
      const pace = (SPEED * dt * Math.min(1, length)) / length;
      const [dx, dy] = [x * pace, y * pace * 0.86];
      const [beforeX, beforeY] = [explorer.x, explorer.y];
      if (this.free(explorer.x + dx, explorer.y)) explorer.x += dx;
      if (this.free(explorer.x, explorer.y + dy)) explorer.y += dy;
      explorer.tag = Math.abs(x) > Math.abs(y) * 0.9 ? 'side' : y > 0 ? 'down' : 'up';
      if (explorer.tag === 'side') explorer.flip = x < 0;
      else explorer.flip = false;
      const moved = Math.hypot(explorer.x - beforeX, explorer.y - beforeY);
      this.steps += moved;
      this.walked += moved;
      if (moved > 0.01) {
        trail.push([explorer.x, explorer.y]);
        if (trail.length > 400) trail.shift();
      }
      if (this.steps > 9) {
        this.steps = 0;
        const tile = explorer.tag === 'up' ? 0 : explorer.tag === 'down' ? 1 : explorer.flip ? 2 : 3;
        const [column, row] = [Math.floor(explorer.x / TILE), Math.floor((explorer.y - 1) / TILE)];
        if (!HARD.some(terrain => has(terrain, column, row)))
          this.prints.push({ x: explorer.x, y: explorer.y, age: 0, tile });
        if (this.prints.length > 90) this.prints.shift();
      }
    } else if (explorer.tag !== 'idle') explorer.tag = 'idle';
    for (const print of this.prints) print.age += dt;

    // The dog runs along the path of the explorer and sits down when it has caught up.
    let behind = 0;
    let goal = trail.length - 1;
    while (goal > 0 && behind < LEASH) {
      behind += Math.hypot(trail[goal][0] - trail[goal - 1][0], trail[goal][1] - trail[goal - 1][1]);
      goal--;
    }
    const [gx, gy] = trail[goal] ?? [husky.x, husky.y];
    const [hx, hy] = [gx - husky.x, gy - husky.y];
    const far = Math.hypot(hx, hy);
    if (far > 1.5 && behind >= LEASH) {
      const pace = Math.min(far, dt * Math.min(110, 30 + far * 3));
      husky.x += (hx / far) * pace;
      husky.y += (hy / far) * pace;
      const upright = Math.abs(hy) > Math.abs(hx) * 1.3;
      husky.key = upright ? (hy > 0 ? 'husky-down' : 'husky-up') : 'husky';
      husky.tag = upright ? 'walk' : far > 14 ? 'run' : 'walk';
      if (Math.abs(hx) > 0.4) husky.flip = !upright && hx < 0;
    } else if (husky.tag !== 'sit' || husky.key !== 'husky') {
      husky.key = 'husky';
      husky.tag = 'sit';
      husky.flip = explorer.x < husky.x;
    }
  }
}
