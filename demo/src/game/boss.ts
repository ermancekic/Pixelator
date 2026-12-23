import { DANGER, Paint } from '../gl/renderer';
import { spawnEnemy } from './enemies';
import type { Game } from './game';
import { TILE } from './level';
import { ROW } from './looks';

type State = 'enter' | 'idle' | 'wind' | 'leap' | 'slam' | 'rub' | 'throw' | 'dizzy' | 'rage' | 'defeat' | 'gone';
interface Hazard {
  kind: 'chunk' | 'wave';
  x: number;
  y: number;
  vx: number;
  vy: number;
  life: number;
}

/** Seconds he crouches before he scrubs across the arena. */
const WINDUP = 0.45;

/** The Eraser: leaps, scrubs the arena grey and throws chunks. Its body shows the damage as splashes of color. */
export class Boss {
  readonly max = 85;
  hp = this.max;
  x: number;
  y: number;
  vx = 0;
  vy = 0;
  dir = -1;
  state: State = 'enter';
  time = 0;
  hurt = 9;
  hazards: Hazard[] = [];
  private turn = 0;
  private flood = 0;
  private stained = 0;
  private raged = false;
  constructor(private readonly arena: { left: number; right: number; floor: number }) {
    this.x = arena.right - 96;
    this.y = arena.floor - 330;
  }

  get beaten(): boolean {
    return this.state === 'defeat' || this.state === 'gone';
  }
  get gone(): boolean {
    return this.state === 'gone';
  }
  /** Dizzy he is harmless, and his bright rim goes out. */
  private get dangerous(): boolean {
    return !this.beaten && this.state !== 'dizzy';
  }
  private get angry(): boolean {
    return this.hp < this.max * 0.5;
  }
  private go(state: State): void {
    this.state = state;
    this.time = 0;
  }
  hitBy(x: number, y: number): boolean {
    return !this.beaten && this.state !== 'enter' && Math.abs(x - this.x) < 41 && y < this.y && y > this.y - 80;
  }

  damage(game: Game, amount: number): void {
    if (this.beaten) return;
    this.hp -= this.state === 'dizzy' ? amount * 2 : amount;
    this.hurt = 0;
    game.jolt(1.2, 0.012);
    for (let i = 0; i < 5; i++)
      game.drop(
        this.x + (Math.random() - 0.5) * 50,
        this.y - 30 - Math.random() * 40,
        (Math.random() - 0.5) * 200,
        -60 - Math.random() * 140,
        [10, 11, 30][i % 3],
        0.7,
        3,
      );
    if (this.hp <= 0) {
      this.hp = 0;
      this.hazards = [];
      this.go('defeat');
      this.vx = 0;
      game.jolt(9, 0.25);
      game.audio.play(null);
      game.audio.sfx('roar');
      game.enemies = [];
      return;
    }
    if (this.angry && !this.raged && this.y >= this.arena.floor) {
      this.raged = true;
      this.vx = 0;
      this.go('rage');
      game.audio.sfx('roar');
    }
  }

  step(game: Game, dt: number): void {
    const { player, audio } = game;
    const { left, right, floor } = this.arena;
    this.time += dt;
    this.hurt += dt;
    this.stained += (1 - this.hp / this.max - this.stained) * Math.min(1, dt * 5);
    const quick = this.angry ? 0.72 : 1;
    switch (this.state) {
      case 'enter':
        this.vy += 900 * dt;
        this.y += this.vy * dt;
        if (this.y >= floor) {
          this.y = floor;
          this.vy = 0;
          if (this.time < 90) {
            this.land(game, 130);
            audio.sfx('roar');
            this.go('dizzy');
            this.time = 0.9;
          }
        }
        break;
      case 'idle':
        this.dir = Math.sign(player.x - this.x) || this.dir;
        this.vx = 0;
        if (this.time > 0.75 * quick) {
          this.go((['wind', 'throw', 'rub', 'wind', 'rub', 'throw'] as State[])[this.turn++ % 6]);
          audio.sfx('alert');
        }
        break;
      case 'wind':
        this.dir = Math.sign(player.x - this.x) || this.dir;
        if (this.time > 0.42 * quick) {
          this.go('leap');
          this.vy = -430;
          this.vx = Math.max(-230, Math.min(230, (player.x - this.x) / 0.92));
          audio.sfx('double');
        }
        break;
      case 'leap':
        this.vy += 940 * dt;
        this.x += this.vx * dt;
        this.y += this.vy * dt;
        this.x = Math.max(left + 44, Math.min(right - 44, this.x));
        if (this.y >= floor) {
          this.y = floor;
          this.vy = 0;
          this.land(game, 105);
          this.go('slam');
          for (const side of [-1, 1])
            this.hazards.push({
              kind: 'wave',
              x: this.x + side * 40,
              y: floor,
              vx: side * (this.angry ? 190 : 150),
              vy: 0,
              life: 2,
            });
        }
        break;
      case 'slam':
        if (this.time > 0.36) this.go(this.turn % 3 === 0 ? 'dizzy' : 'idle');
        break;
      case 'rub': {
        if (this.time < WINDUP) {
          this.vx = 0;
          break;
        }
        const before = this.x;
        this.vx = this.dir * (this.angry ? 250 : 195);
        this.x += this.vx * dt;
        if (Math.floor(before / 16) !== Math.floor(this.x / 16)) {
          game.rubOut(this.x + this.dir * 26, floor - 8, 40);
          game.rubOut(this.x, floor - 58, 42);
          audio.sfx('rub');
          game.jolt(1.4);
          game.drop(
            this.x + this.dir * 40,
            floor - 4,
            this.dir * 120,
            -130 - Math.random() * 90,
            [10, 11, 30][Math.floor(Math.random() * 3)],
            0.7,
            3,
          );
        }
        if (this.x < left + 46 || this.x > right - 46) {
          this.x = Math.max(left + 46, Math.min(right - 46, this.x));
          this.dir *= -1;
          game.jolt(5);
          audio.sfx('slam');
          this.go(this.angry && this.turn % 2 ? 'idle' : 'dizzy');
        }
        break;
      }
      case 'throw': {
        this.dir = Math.sign(player.x - this.x) || this.dir;
        const count = this.angry ? 5 : 3;
        if (this.time > 0.17 && this.time - dt <= 0.17) {
          audio.sfx('throw');
          for (let i = 0; i < count; i++) {
            const reach = player.x - this.x + (i - (count - 1) / 2) * 54;
            const air = 0.95 + i * 0.05;
            this.hazards.push({
              kind: 'chunk',
              x: this.x + this.dir * 30,
              y: this.y - 72,
              vx: reach / air,
              vy: (72 - 0.5 * 700 * air * air) / air,
              life: 4,
            });
          }
        }
        if (this.time > 0.75 * quick) this.go('idle');
        break;
      }
      case 'dizzy':
        if (this.time > (this.angry ? 1.1 : 1.5)) this.go('idle');
        break;
      case 'rage':
        // Half beaten he roars, rubs a wide hole into the colors and calls two crumbs.
        game.jolt(3);
        if (this.time > 0.4 && this.time - dt <= 0.4) {
          game.rubOut(this.x, floor - 40, 170, 0.5);
          for (const side of [-1, 1]) game.enemies.push(spawnCrumb(this.x + side * 60, floor));
        }
        if (this.time > 1) this.go('idle');
        break;
      case 'defeat':
        this.collapse(game, dt);
        break;
      case 'gone':
        return;
    }
    for (const hazard of this.hazards) {
      hazard.life -= dt;
      if (hazard.kind === 'chunk') hazard.vy += 700 * dt;
      hazard.x += hazard.vx * dt;
      hazard.y += hazard.vy * dt;
      if (hazard.kind === 'wave') {
        if (Math.floor(hazard.life * 9) !== Math.floor((hazard.life + dt) * 9)) game.rubOut(hazard.x, floor - 6, 17);
        if (hazard.x < left || hazard.x > right) hazard.life = 0;
      } else if (hazard.y >= floor - 4) {
        hazard.life = 0;
        game.rubOut(hazard.x, floor - 8, 34);
        game.effect('dust', 'puff', hazard.x, floor - 10);
        game.jolt(1.5);
        audio.sfx('pop');
      }
      if (
        Math.abs(hazard.x - player.x) < 14 &&
        player.y > hazard.y - (hazard.kind === 'wave' ? 17 : 10) &&
        player.y - 26 < hazard.y + 6
      )
        game.hurtPlayer(hazard.x);
    }
    this.hazards = this.hazards.filter(hazard => hazard.life > 0);
    if (this.dangerous && Math.abs(player.x - this.x) < 40 && player.y > this.y - 70 && player.y - 24 < this.y)
      game.hurtPlayer(this.x);
  }

  private land(game: Game, radius: number): void {
    game.jolt(8, 0.05);
    game.audio.sfx('slam');
    game.rubOut(this.x, this.arena.floor - 20, radius, 0.2);
    for (let i = 0; i < 22; i++)
      game.drop(
        this.x + (Math.random() - 0.5) * 90,
        this.arena.floor - 3,
        (Math.random() - 0.5) * 420,
        -60 - Math.random() * 230,
        [10, 11, 30, 31][i % 4],
        0.9,
        3,
      );
    game.effect('dust', 'puff', this.x - 44, this.arena.floor - 8);
    game.effect('dust', 'puff', this.x + 44, this.arena.floor - 8);
  }

  /** Cracks burst with color, then one splash repaints the whole world. */
  private collapse(game: Game, dt: number): void {
    const { floor } = this.arena;
    if (this.y < floor) {
      this.vy += 900 * dt;
      this.y = Math.min(floor, this.y + this.vy * dt);
    }
    if (Math.floor(this.time * 7) !== Math.floor((this.time - dt) * 7) && this.time < 2) {
      game.splash(
        this.x + (Math.random() - 0.5) * 80,
        this.y - 10 - Math.random() * 70,
        34 + this.time * 26,
        Math.floor(Math.random() * 5),
      );
      game.audio.sfx('splat');
      game.jolt(3 + this.time * 2);
    }
    if (this.time >= 2 && !this.flood) {
      this.flood = 1;
      game.jolt(12, 0.18);
      game.audio.sfx('slam');
      for (let i = 0; i < 90; i++) {
        const angle = Math.random() * Math.PI * 2;
        const speed = 80 + Math.random() * 460;
        game.drop(
          this.x,
          this.y - 40,
          Math.cos(angle) * speed,
          Math.sin(angle) * speed - 120,
          8 + Math.floor(Math.random() * 18),
          0.8 + Math.random(),
          3,
        );
      }
      const width = game.level.width;
      for (let i = 0; i < 26; i++)
        game.discs.push({
          x: this.x - i * 170,
          y: floor - 60,
          radius: 190,
          time: -i * 0.055,
          length: 0.7,
          seed: i * 7,
          erase: false,
        });
      game.discs.push({ x: width / 2, y: floor - 80, radius: width, time: -1.1, length: 1.4, seed: 3, erase: false });
      this.go('gone');
      game.win();
    }
  }

  draw(game: Game, cx: number, cy: number): void {
    const { atlas, renderer } = game;
    const { floor, left, right } = this.arena;
    const blink = Math.floor(game.time * 14) % 2 ? 0.9 : 0.45;
    // Red marks on the ground show where he and his chunks come down.
    const mark = (x: number, wide: number) =>
      renderer.rect(Math.round(x - wide / 2 - cx), floor - cy, wide, 3, 9, { paint: Paint.Always, alpha: blink });
    const landing = (y: number, vy: number, pull: number) =>
      (-vy + Math.sqrt(Math.max(0, vy * vy + 2 * pull * (floor - y)))) / pull;
    if (this.state === 'leap' || this.state === 'enter')
      mark(Math.max(left + 44, Math.min(right - 44, this.x + this.vx * landing(this.y, this.vy, 940))), 88);
    for (const hazard of this.hazards)
      if (hazard.kind === 'chunk') mark(hazard.x + hazard.vx * landing(hazard.y, hazard.vy, 700), 18);
    if (this.state !== 'gone') {
      const tag =
        this.state === 'enter' || this.state === 'rage'
          ? 'fall'
          : this.state === 'leap'
            ? this.vy < 40
              ? 'leap'
              : 'fall'
            : this.state === 'rub' && this.time < WINDUP
              ? 'wind'
              : this.hurt < 0.07 && (this.state === 'idle' || this.state === 'dizzy')
                ? 'hurt'
                : this.state;
      const once = tag === 'slam' || tag === 'throw' || tag === 'wind';
      const frame =
        tag === 'defeat'
          ? atlas.frameAt('eraser', 'defeat', Math.min(this.time * 0.28, 0.55), false)
          : atlas.frameAt('eraser', tag, this.time, !once);
      const tremble = this.state === 'defeat' ? Math.round((Math.random() - 0.5) * 4) : 0;
      atlas.stand('eraser', frame, this.x - cx + tremble, this.y - cy, this.dir < 0, {
        paint: Paint.Always,
        flash: Math.max(0, 0.75 - this.hurt * 11),
        mixRow: ROW.bossPainted,
        mix: this.stained * 0.86,
        sway: this.dangerous ? DANGER : 0,
      });
      const warns =
        this.state === 'wind' ||
        (this.state === 'rub' && this.time < WINDUP) ||
        (this.state === 'throw' && this.time < 0.17);
      if (warns && game.type) game.type.draw('!', this.x - cx - 3, this.y - cy - 108, ROW.gold, true, 3);
    }
    for (const hazard of this.hazards)
      if (hazard.kind === 'chunk')
        atlas.draw(
          'chunk',
          atlas.frameAt('chunk', 'tumble', game.time),
          hazard.x - 8 - cx,
          hazard.y - 8 - cy,
          hazard.vx < 0,
          { paint: Paint.Always, sway: DANGER },
        );
      else
        atlas.stand('wave', atlas.frameAt('wave', 'wave', game.time), hazard.x - cx, hazard.y - cy, hazard.vx < 0, {
          paint: Paint.Always,
          sway: DANGER,
        });
  }
}

function spawnCrumb(x: number, floor: number) {
  const crumb = spawnEnemy({ kind: 'crumb', x, y: floor - TILE });
  crumb.vy = -200;
  crumb.grounded = false;
  return crumb;
}
