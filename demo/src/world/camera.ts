import { SIGHTS, type Sight, TILE, WORLD } from './plan';

type Point = [x: number, y: number];
/** Speed of the tour in art pixels per second, and how long it rests after the visitor moved the picture. */
const DRIFT = 20;
const REST = 25;
/** The tour visits the sights in the order of the plan. */
const TOUR = Object.keys(SIGHTS) as Sight[];

/** The part of the town in the picture: the visitor moves it, and when nobody does, it goes from sight to sight. */
export class Camera {
  /** Middle of the picture in world pixels. */
  x = SIGHTS.square[0] * TILE;
  y = SIGHTS.square[1] * TILE;
  private halfWidth = 0;
  private halfHeight = 0;
  /** A finger or the mouse holds the picture. */
  private held = false;
  /** Where it flies to. */
  private goal: Point | null = null;
  /** The speed it still has after a push, in pixels per second. */
  private push: Point = [0, 0];
  /** The sight the tour saw last. */
  private tour = 0;
  /** Seconds since the visitor chose what to see. */
  private quiet = REST;

  get left(): number {
    return this.x - this.halfWidth;
  }
  get top(): number {
    return this.y - this.halfHeight;
  }

  /** The nearest point where the picture does not reach beyond the world. */
  private inside(x: number, y: number): Point {
    return [
      Math.max(this.halfWidth, Math.min(WORLD.width - this.halfWidth, x)),
      Math.max(this.halfHeight, Math.min(WORLD.height - this.halfHeight, y)),
    ];
  }
  private set(x: number, y: number): void {
    [this.x, this.y] = this.inside(x, y);
  }
  /** Goes a share of the way to a point. */
  private approach([x, y]: Point, share: number): void {
    this.set(this.x + (x - this.x) * share, this.y + (y - this.y) * share);
  }
  private distance([x, y]: Point): number {
    return Math.hypot(x - this.x, y - this.y);
  }

  resize(width: number, height: number): void {
    this.halfWidth = width / 2;
    this.halfHeight = height / 2;
    this.set(this.x, this.y);
  }

  /** The visitor is busy with the picture, so the tour waits. */
  rest(): void {
    this.quiet = 0;
  }
  /** Flies to a point, or is there at once. */
  visit(x: number, y: number, jump: boolean): void {
    this.rest();
    this.push = [0, 0];
    this.goal = jump ? null : [x, y];
    if (jump) this.set(x, y);
  }
  /** Shows a sight; the tour goes on from there. */
  look(sight: Sight, jump: boolean): void {
    const [x, y] = SIGHTS[sight];
    this.tour = TOUR.indexOf(sight);
    this.visit(x * TILE, y * TILE, jump);
  }
  move(dx: number, dy: number): void {
    if (dx || dy) this.visit(this.x + dx, this.y + dy, true);
  }

  /** The visitor takes hold of the picture, pulls it along and lets it go with the speed it has. */
  grab(): void {
    this.held = true;
    this.push = [0, 0];
  }
  drag(x: number, y: number): void {
    this.visit(x, y, true);
  }
  release(speed: Point): void {
    this.held = false;
    this.push = speed;
  }

  /** Stays with someone who walks. */
  follow(x: number, y: number, dt: number): void {
    this.rest();
    this.goal = null;
    this.approach(this.inside(x, y), 1 - Math.exp(-dt * 5));
  }

  update(dt: number, touring: boolean): void {
    this.quiet += dt;
    if (this.held) return;
    const [x, y] = this.push;
    if (this.goal) {
      // A place at the edge of the world never gets to the middle, so the nearest point has to do.
      const goal = this.inside(...this.goal);
      this.approach(goal, 1 - Math.exp(-dt * 3.2));
      if (this.distance(goal) < 0.6) this.goal = null;
    } else if (x || y) {
      const slow = Math.exp(-dt * 4.5);
      this.set(this.x + x * dt, this.y + y * dt);
      this.push = Math.hypot(x, y) < 4 ? [0, 0] : [x * slow, y * slow];
    } else if (touring && this.quiet > REST) {
      const next = (this.tour + 1) % TOUR.length;
      const [column, row] = SIGHTS[TOUR[next]];
      const goal = this.inside(column * TILE, row * TILE);
      const far = this.distance(goal);
      if (far < 4) this.tour = next;
      else this.approach(goal, (DRIFT * dt) / far);
    }
  }
}
