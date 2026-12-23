import type { Atlas } from '../art/atlas';
import type { Game } from './game';
import { type EnemyKind, ROWS, TILE } from './level';

const PIT = ROWS * TILE;
/** Seconds the sharpener opens its mouth before it snaps. */
const BITE = 0.3;

export interface Enemy {
  kind: EnemyKind;
  x: number;
  y: number;
  vx: number;
  vy: number;
  dir: number;
  hp: number;
  half: number;
  height: number;
  time: number;
  wait: number;
  hurt: number;
  dead: boolean;
  homeX: number;
  homeY: number;
  state: 'roam' | 'aim' | 'strike';
  grounded: boolean;
  /** Whether it noticed the player, and the seconds since it last gave a warning. */
  awake: boolean;
  alert: number;
  frame(atlas: Atlas, time: number): number;
}
const BODY: Record<EnemyKind, { hp: number; half: number; height: number }> = {
  crumb: { hp: 1, half: 9, height: 17 },
  smudge: { hp: 2, half: 11, height: 25 },
  sharpener: { hp: 3, half: 15, height: 21 },
};

export function spawnEnemy({ kind, x, y }: { kind: EnemyKind; x: number; y: number }): Enemy {
  return {
    kind,
    x,
    y,
    ...BODY[kind],
    vx: 0,
    vy: 0,
    dir: -1,
    time: x % 3,
    wait: 0.6 + (x % 1.3),
    hurt: 9,
    dead: false,
    homeX: x,
    homeY: y,
    state: 'roam',
    grounded: true,
    awake: false,
    alert: 9,
    frame(atlas) {
      if (this.hurt < 0.14) return atlas.frameAt(kind, 'hit', 0);
      if (kind === 'crumb')
        return this.grounded
          ? this.wait < 0.24 && this.awake
            ? atlas.frameAt(kind, 'hop_1', 0)
            : atlas.frameAt(kind, 'idle', this.time)
          : atlas.frameAt(kind, this.vy < -60 ? 'hop_2' : this.vy < 70 ? 'hop_3' : 'hop_4', 0);
      if (kind === 'smudge')
        return this.state === 'aim'
          ? atlas.frameAt(kind, 'lunge_1', 0)
          : this.state === 'strike'
            ? atlas.frameAt(kind, 'lunge_2', 0)
            : atlas.frameAt(kind, 'float', this.time);
      return this.state === 'strike'
        ? atlas.frameAt(kind, this.time < BITE ? 'bite_1' : this.time < BITE + 0.14 ? 'bite_2' : 'bite_3', 0)
        : atlas.frameAt(kind, 'walk', this.time);
    },
  };
}

export function stepEnemy(enemy: Enemy, game: Game, dt: number): void {
  const { player } = game;
  const dx = player.x - enemy.x;
  const near = Math.abs(dx) < 190 && Math.abs(player.y - enemy.y) < 130;
  enemy.time += dt;
  enemy.hurt += dt;
  enemy.wait -= dt;
  enemy.alert += dt;
  const warn = () => {
    enemy.alert = 0;
    game.audio.sfx('alert');
  };
  if (near && !enemy.awake) {
    enemy.awake = true;
    enemy.wait = Math.max(enemy.wait, 0.45);
    warn();
  } else if (!near && Math.abs(dx) > 260) enemy.awake = false;
  if (enemy.kind === 'smudge') {
    if (enemy.state === 'roam') {
      enemy.dir = Math.sign(dx) || enemy.dir;
      const goalX = near ? enemy.x + enemy.dir * 26 : enemy.homeX;
      const goalY = near ? player.y - 48 : enemy.homeY;
      enemy.vx += ((goalX - enemy.x) * 1.4 - enemy.vx) * dt * 2;
      enemy.vy += ((goalY + Math.sin(enemy.time * 2.4) * 16 - enemy.y) * 1.6 - enemy.vy) * dt * 3;
      if (near && Math.abs(dx) < 130 && enemy.wait < 0) {
        enemy.state = 'aim';
        enemy.wait = 0.42;
        warn();
      }
    } else if (enemy.state === 'aim') {
      // It draws back and trembles before it dives, so there is time to step aside.
      enemy.vx = -enemy.dir * 26 + Math.sin(enemy.time * 60) * 40;
      enemy.vy = -14;
      if (enemy.wait < 0) {
        enemy.state = 'strike';
        enemy.time = 0;
        enemy.wait = 0.5;
        const angle = Math.atan2(player.y - enemy.y, dx);
        enemy.vx = Math.cos(angle) * 225;
        enemy.vy = Math.sin(angle) * 225;
      }
    } else if (enemy.wait < 0) {
      enemy.state = 'roam';
      enemy.time = 0;
      enemy.wait = 1.7;
    }
    enemy.x += enemy.vx * dt;
    enemy.y += enemy.vy * dt;
    // Smudges rub color out wherever they drift.
    if (
      near &&
      Math.floor(enemy.time * 7) !== Math.floor((enemy.time - dt) * 7) &&
      game.paintedAt(enemy.x, enemy.y - 10)
    )
      game.rubOut(enemy.x, enemy.y - 10, 15);
  } else {
    if (enemy.kind === 'crumb') {
      if (enemy.grounded) {
        enemy.vx *= 1 - Math.min(1, dt * 14);
        if (enemy.wait < 0) {
          if (near) enemy.dir = Math.sign(dx) || 1;
          else if (Math.abs(enemy.x - enemy.homeX) > 24) enemy.dir = Math.sign(enemy.homeX - enemy.x);
          else enemy.dir *= -1;
          const ahead =
            game.solidAt(enemy.x + enemy.dir * 44, enemy.y + 6) || game.solidAt(enemy.x + enemy.dir * 44, enemy.y - 6);
          enemy.vy = near ? -215 : -140;
          enemy.vx = ahead ? enemy.dir * (near ? 92 : 40) : 0;
          enemy.wait = near ? 0.75 : 1.6;
        }
      }
    } else {
      if (enemy.state === 'strike') {
        enemy.vx = enemy.time > BITE && enemy.time < BITE + 0.14 ? enemy.dir * 170 : 0;
        if (enemy.time > BITE + 0.35) {
          enemy.state = 'roam';
          enemy.time = 0;
          enemy.wait = 0.8;
        }
      } else {
        const edge = !game.solidAt(enemy.x + enemy.dir * 18, enemy.y + 6);
        const wall = game.solidAt(enemy.x + enemy.dir * 18, enemy.y - 8);
        const thorn = game.level.spikes.some(spike => Math.abs(spike.x + 8 - enemy.x - enemy.dir * 22) < 10);
        if (enemy.hurt > 0.2) enemy.vx = enemy.dir * (near ? 46 : 26);
        if (edge || wall || thorn) {
          enemy.dir *= -1;
          enemy.vx = enemy.dir * 26;
        }
        if (near && Math.abs(dx) < 46 && Math.abs(player.y - enemy.y) < 26 && enemy.wait < 0) {
          enemy.dir = Math.sign(dx) || 1;
          enemy.state = 'strike';
          enemy.time = 0;
          warn();
        }
      }
    }
    enemy.vy = Math.min(enemy.vy + 760 * dt, 380);
    const hit = game.move(enemy, enemy.half - 2, enemy.height, dt);
    if (hit.floor) enemy.vy = 0;
    enemy.grounded = hit.floor;
    if (enemy.y > PIT) enemy.dead = true;
  }
  if (
    Math.abs(dx) < enemy.half + 6 &&
    player.y > enemy.y - enemy.height &&
    player.y - 26 < enemy.y &&
    player.hurt > 0.5
  ) {
    if (player.vy > 60 && player.y < enemy.y - enemy.height * 0.45) {
      player.vy = game.input.is('jump') ? -330 : -230;
      player.jumps = 1;
      game.hitEnemy(enemy, enemy.kind === 'sharpener' ? 1 : 2, player.facing);
      game.audio.sfx('spring');
    } else if (enemy.hurt > 0.12) game.hurtPlayer(enemy.x);
  }
}
