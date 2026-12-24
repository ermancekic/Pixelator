import { PAINTS } from '../art/palette';
import type { Atlas } from '../art/atlas';
import { DANGER, type Look, Paint, type Renderer } from '../gl/renderer';
import type { Audio } from './audio';
import { Boss } from './boss';
import { type Enemy, spawnEnemy, stepEnemy } from './enemies';
import type { Input } from './input';
import { PAINT_ORDER, logoPlace } from './intro';
import { BASE, BELOW, type Level, ROWS, TILE, WATER_Y, autotile, hash } from './level';
import { ROW } from './looks';
import { drawBackdrop, drawBubble, drawHud, Type } from './scenery';

export type Mode = 'intro' | 'title' | 'play' | 'pause' | 'win';
export interface Results {
  seconds: number;
  painted: number;
  pigments: number;
  pigmentTotal: number;
  slimes: number;
  slimeTotal: number;
  falls: number;
}

interface Shot {
  x: number;
  y: number;
  vx: number;
  vy: number;
  paint: number;
  life: number;
}
interface Disc {
  x: number;
  y: number;
  radius: number;
  time: number;
  length: number;
  seed: number;
  erase: boolean;
}
interface Drop {
  x: number;
  y: number;
  vx: number;
  vy: number;
  life: number;
  size: number;
  color: number;
  gravity: number;
}
interface Effect {
  key: string;
  tag: string;
  x: number;
  y: number;
  time: number;
  length: number;
  row: number;
  flip: boolean;
}
interface Decal {
  x: number;
  y: number;
  frame: number;
  paint: number;
}
interface Loot {
  x: number;
  y: number;
  vx: number;
  vy: number;
  paint: number;
  time: number;
}
interface Note {
  text: string;
  x: number;
  y: number;
  time: number;
  row: number;
}

/** Pigments that fill the rainbow brush, and the seconds it lasts. */
export const CHARGE = 24;
export const RAINBOW = 6;
/** Paint that matches each slime's own color. */
/** Rows of earth that stay visible above the offer on the title. */
const CRUST = 24;
const SLIME_PAINT = [3, 0, 1, 2, 4];
const RUN = 138;
const GRAVITY = 900;
const JUMP = 302;
export const STEP = 1 / 120;
const clamp = (value: number, low: number, high: number) => Math.max(low, Math.min(high, value));
const approach = (value: number, goal: number, step: number) =>
  value < goal ? Math.min(goal, value + step) : Math.max(goal, value - step);

export class Game {
  mode: Mode = 'intro';
  time = 0;
  camX = 0;
  camY = 0;
  readonly player = {
    x: 0,
    y: 0,
    vx: 0,
    vy: 0,
    facing: 1,
    grounded: true,
    coyote: 0,
    buffer: 0,
    jumps: 0,
    cooldown: 0,
    swing: 9,
    spin: 9,
    hurt: 9,
    stride: 0,
    hp: 4,
    paint: 0,
    safeX: 0,
    safeY: 0,
    idle: 0,
    cheer: false,
    rainbow: 0,
  };
  enemies: Enemy[] = [];
  shots: Shot[] = [];
  discs: Disc[] = [];
  drops: Drop[] = [];
  effects: Effect[] = [];
  decals: Decal[] = [];
  private loot: Loot[] = [];
  private notes: Note[] = [];
  /** Where Dab walked lately; the freed slimes follow it. */
  private trail: { x: number; y: number }[] = [];
  charge = 0;
  private opening = -1;
  private focusY = 0;
  private lookX = 34;
  private haze = 0.2;
  boss: Boss | null = null;
  type!: Type;
  shake = 0;
  hitStop = 0;
  hurtFlash = 0;
  fade = 0;
  private fadeGoal = 0;
  private respawnIn = -1;
  private covered: Uint8Array;
  private paintable: Uint8Array;
  private paintableCount = 1;
  private coveredCount = 0;
  peakPainted = 0;
  pigments = 0;
  falls = 0;
  seconds = 0;
  private checkpoint: { x: number; y: number };
  private accumulator = 0;
  private tint: [number, number, number] = [1, 1, 1];
  /** Where the Eraser falls asleep after the fight. */
  private sleeper = 0;
  private winTime = 0;
  private titleTime = 0;
  private wipe = -1;
  banner = { text: '', time: 9 };
  lang: 'en' | 'de' = 'en';
  /** CSS pixels at the lower edge of the title that the page covers with its offer. */
  titleRoom = 200;
  onWin: (results: Results) => void = () => {};
  /** False while the intro still paints the scene that small props belong to. */
  dressed = false;
  /** Set once the intro starts on the ground, so the water below it does not show first. */
  grounded = false;
  /** Draws on top of the picture, e.g. the agent cursors. */
  onOverlay: () => void = () => {};

  constructor(
    readonly renderer: Renderer,
    readonly atlas: Atlas,
    readonly audio: Audio,
    readonly input: Input,
    public level: Level,
    private readonly calm: boolean,
  ) {
    this.covered = new Uint8Array(level.columns * ROWS);
    this.paintable = new Uint8Array(level.columns * ROWS);
    this.checkpoint = level.start;
    this.reset(level);
  }

  /** Called once the tileset and font are drawn. */
  ready(): void {
    const ground = this.atlas.sheets.get('ground');
    if (ground?.art.tileset) autotile(this.level, ground.art.tileset);
    this.type = new Type(this.atlas);
  }

  reset(level: Level): void {
    const tiles = this.level.tiles;
    this.level = level;
    level.tiles.set(tiles);
    Object.assign(this.player, {
      x: level.start.x,
      y: level.start.y,
      vx: 0,
      vy: 0,
      facing: 1,
      grounded: true,
      hp: 4,
      paint: 0,
      hurt: 9,
      swing: 9,
      spin: 9,
      safeX: level.start.x,
      safeY: level.start.y,
      cheer: false,
      jumps: 0,
      rainbow: 0,
      cooldown: 0,
    });
    this.wipe = -1;
    this.loot = [];
    this.notes = [];
    this.trail = [];
    this.charge = 0;
    this.opening = -1;
    this.enemies = level.enemies.map(spawnEnemy);
    this.boss = null;
    this.shots = [];
    this.discs = [];
    this.drops = [];
    this.effects = [];
    this.decals = [];
    this.pigments = 0;
    this.falls = 0;
    this.seconds = 0;
    this.peakPainted = 0;
    this.checkpoint = level.start;
    this.tint = [1, 1, 1];
    this.fade = 0;
    this.fadeGoal = 0;
    this.respawnIn = -1;
    this.winTime = 0;
    this.covered.fill(0);
    this.paintable.fill(0);
    this.paintableCount = 0;
    this.coveredCount = 0;
    for (let x = 0; x < level.columns; x++)
      if (level.surface[x] >= 0)
        for (let y = level.surface[x] - 6; y <= level.surface[x]; y++) {
          this.paintable[y * level.columns + x] = 1;
          this.paintableCount++;
        }
    this.snapCamera();
  }

  start(level: Level): void {
    this.reset(level);
    this.renderer.fillMask(0);
    this.dressed = true;
    this.mode = 'play';
    this.input.release();
    this.audio.play('field');
    this.splash(level.start.x, level.start.y - 14, 46, 0, true);
    this.opening = 0;
    this.say(this.lang === 'de' ? 'MAL ALLES BUNT!' : 'PAINT IT BACK!');
  }

  /** Earth below the horizon. On the title it reaches down to the offer of the page; on upright phones the buttons lie on it later, not over Dab. */
  get below(): number {
    const { width, height, scale } = this.renderer;
    if (this.mode === 'title' || this.mode === 'intro')
      return Math.round((this.titleRoom * Math.min(devicePixelRatio || 1, 3)) / scale) + CRUST;
    if (height < width) return BELOW;
    return this.mode === 'win' ? 96 : clamp(Math.round(height * 0.36), BELOW, 230);
  }

  title(): void {
    this.dressed = true;
    this.mode = 'title';
    this.titleTime = 0;
    this.wipe = -1;
    this.player.paint = 0;
  }

  get painted(): number {
    return this.coveredCount / this.paintableCount;
  }
  get results(): Results {
    return {
      seconds: this.seconds,
      painted: this.peakPainted,
      pigments: this.pigments,
      pigmentTotal: this.level.pigments.length,
      slimes: this.level.slimes.filter(slime => slime.free > 0).length,
      slimeTotal: this.level.slimes.length,
      falls: this.falls,
    };
  }

  // ---- World queries -------------------------------------------------------------------------------------------------

  solidAt(x: number, y: number): boolean {
    const column = Math.floor(x / TILE);
    const row = Math.floor(y / TILE);
    if (column < 0 || column >= this.level.columns) return true;
    if (row < 0) return false;
    if (row >= ROWS) return false;
    return this.level.solid[row * this.level.columns + column] === 1;
  }

  /** Top edge of a one-way platform the feet cross while falling from y0 to y1. */
  platformBelow(x: number, half: number, y0: number, y1: number): Level['platforms'][number] | undefined {
    return this.level.platforms.find(
      item =>
        item.painted && x + half > item.x + 2 && x - half < item.x + item.width - 2 && y0 <= item.y + 1 && y1 >= item.y,
    );
  }

  /** Moves a box with its feet at (x, y); returns what it hit. */
  move(
    body: { x: number; y: number; vx: number; vy: number },
    half: number,
    height: number,
    dt: number,
    oneWay = true,
  ): { wall: boolean; floor: boolean; ceiling: boolean } {
    const hit = { wall: false, floor: false, ceiling: false };
    const dx = body.vx * dt;
    let x = body.x + dx;
    const side = Math.sign(dx);
    if (side)
      for (let y = body.y - 2; y > body.y - height; y -= 8)
        if (this.solidAt(x + side * half, y)) {
          x =
            side > 0
              ? Math.floor((x + half) / TILE) * TILE - half - 0.01
              : (Math.floor((x - half) / TILE) + 1) * TILE + half + 0.01;
          hit.wall = true;
          break;
        }
    body.x = x;
    const y0 = body.y;
    let y = y0 + body.vy * dt;
    if (body.vy >= 0) {
      const platform = oneWay ? this.platformBelow(body.x, half, y0, y) : undefined;
      if (this.solidAt(body.x - half + 1, y) || this.solidAt(body.x + half - 1, y)) {
        y = Math.floor(y / TILE) * TILE;
        hit.floor = true;
      }
      if (platform && (!hit.floor || platform.y < y)) {
        y = platform.y;
        hit.floor = true;
        body.x += platform.dx;
      }
    } else if (this.solidAt(body.x - half + 2, y - height) || this.solidAt(body.x + half - 2, y - height)) {
      y = (Math.floor((y - height) / TILE) + 1) * TILE + height;
      hit.ceiling = true;
    }
    body.y = y;
    return hit;
  }

  // ---- Paint ---------------------------------------------------------------------------------------------------------

  /** Color spreads from a point, with a burst, drops and a stain on the ground. */
  splash(x: number, y: number, radius: number, paint: number, quiet = false): void {
    this.discs.push({ x, y, radius, time: 0, length: 0.42 + radius / 500, seed: hash(x + y) * 40, erase: false });
    this.effect('splat', 'burst', x, y, ROW.paint + paint);
    for (let i = 0, count = quiet ? 5 : Math.min(26, 8 + radius / 5); i < count; i++) {
      const angle = Math.random() * Math.PI * 2;
      const speed = 40 + Math.random() * radius * 3.4;
      this.drop(
        x,
        y,
        Math.cos(angle) * speed,
        Math.sin(angle) * speed - 60,
        PAINTS[paint].shades[Math.floor(Math.random() * 3)],
        0.4 + Math.random() * 0.5,
        Math.random() < 0.4 ? 3 : 2,
      );
    }
    if (radius > 20 && !this.decals.some(decal => Math.hypot(decal.x - x, decal.y - y) < 20)) {
      this.decals.push({ x: Math.round(x), y: Math.round(y), frame: Math.floor(Math.random() * 6), paint });
      if (this.decals.length > 110) this.decals.shift();
    }
    this.mark(x, y, radius * 0.95, 1);
    for (const spring of this.level.springs)
      if (!spring.open && Math.hypot(spring.x - x, spring.y - 10 - y) < radius + 8) {
        spring.open = this.time;
        this.audio.sfx('platform');
      }
  }

  rubOut(x: number, y: number, radius: number, length = 0.12): void {
    this.discs.push({ x, y, radius, time: 0, length, seed: hash(x * 3 + y) * 40, erase: true });
    this.mark(x, y, radius * 0.9, 0);
  }

  private mark(x: number, y: number, radius: number, value: 0 | 1): void {
    const { columns } = this.level;
    for (
      let row = Math.max(0, Math.floor((y - radius) / TILE));
      row <= Math.min(ROWS - 1, Math.floor((y + radius) / TILE));
      row++
    )
      for (
        let column = Math.max(0, Math.floor((x - radius) / TILE));
        column <= Math.min(columns - 1, Math.floor((x + radius) / TILE));
        column++
      ) {
        const at = row * columns + column;
        if (Math.hypot(column * TILE + 8 - x, row * TILE + 8 - y) > radius || this.covered[at] === value) continue;
        this.covered[at] = value;
        if (this.paintable[at]) this.coveredCount += value ? 1 : -1;
      }
    this.peakPainted = Math.max(this.peakPainted, this.painted);
  }

  paintedAt(x: number, y: number): boolean {
    return (
      this.covered[
        clamp(Math.floor(y / TILE), 0, ROWS - 1) * this.level.columns +
          clamp(Math.floor(x / TILE), 0, this.level.columns - 1)
      ] === 1
    );
  }

  drop(x: number, y: number, vx: number, vy: number, color: number, life: number, size = 2, gravity = 620): void {
    if (this.drops.length < 700) this.drops.push({ x, y, vx, vy, life, size, color, gravity });
  }
  effect(key: string, tag: string, x: number, y: number, row = 0, flip = false): void {
    this.effects.push({ key, tag, x, y, time: 0, length: this.atlas.duration(key, tag) || 0.3, row, flip });
  }
  jolt(amount: number, stop = 0): void {
    if (!this.calm) this.shake = Math.max(this.shake, amount);
    this.hitStop = Math.max(this.hitStop, stop);
  }

  shoot(x: number, y: number, angle: number, paint: number, speed = 350): void {
    this.shots.push({ x, y, vx: Math.cos(angle) * speed, vy: Math.sin(angle) * speed, paint, life: 0.95 });
  }

  hurtPlayer(fromX: number, damage = 1): void {
    const { player } = this;
    if (player.hurt < 1.3 || this.mode !== 'play' || this.respawnIn >= 0) return;
    player.hp -= damage;
    player.hurt = 0;
    player.vx = Math.sign(player.x - fromX || 1) * 170;
    player.vy = -190;
    player.grounded = false;
    this.hurtFlash = 1;
    this.jolt(5, 0.07);
    this.audio.sfx('hurt');
    if (player.hp <= 0) this.fall();
  }

  private fall(): void {
    if (this.respawnIn >= 0) return;
    this.falls++;
    this.respawnIn = 0.55;
    this.fadeGoal = 1;
  }

  // ---- Simulation ----------------------------------------------------------------------------------------------------

  update(elapsed: number): void {
    this.accumulator = Math.min(this.accumulator + elapsed, 0.1);
    while (this.accumulator >= STEP) {
      this.accumulator -= STEP;
      this.step(STEP);
    }
  }

  step(dt: number): void {
    if (this.mode === 'pause') return;
    this.shake = Math.max(0, this.shake - dt * 16);
    this.hurtFlash = Math.max(0, this.hurtFlash - dt * 2.4);
    this.fade = approach(this.fade, this.fadeGoal, dt * 3.2);
    this.banner.time += dt;
    if (this.hitStop > 0) {
      this.hitStop -= dt;
      return;
    }
    this.time += dt;
    for (const platform of this.level.platforms)
      if (platform.travel) {
        const x = platform.home + Math.sin(this.time * platform.speed * 2) * platform.travel;
        platform.dx = x - platform.x;
        platform.x = x;
      }
    if (this.mode === 'play') {
      this.seconds += dt;
      this.stepPlayer(dt);
      this.stepPickups(dt);
      this.stepFriends(dt);
      this.stepOpening(dt);
    } else if (this.mode === 'title') this.stepTitle(dt);
    else if (this.mode === 'win') this.stepWin(dt);
    if (this.mode === 'play' || this.mode === 'win') {
      for (const enemy of this.enemies)
        if (!enemy.dead && Math.abs(enemy.x - this.player.x) < 520) stepEnemy(enemy, this, dt);
      this.enemies = this.enemies.filter(enemy => !enemy.dead);
      this.boss?.step(this, dt);
    }
    this.stepShots(dt);
    this.stepEffects(dt);
    this.stepCamera(dt);
    if (this.respawnIn >= 0) {
      this.respawnIn -= dt;
      if (this.respawnIn < 0) this.respawn();
    }
    for (const note of this.notes) note.time += dt;
    this.notes = this.notes.filter(note => note.time < 1.3);
    this.haze = approach(this.haze, this.mode === 'play' ? 1 : 0.2, dt * 0.8);
  }

  private respawn(): void {
    const { player } = this;
    if (player.hp <= 0) {
      Object.assign(player, { x: this.checkpoint.x, y: this.checkpoint.y, hp: 4 });
      if (this.boss && !this.boss.beaten) {
        this.boss = null;
        this.audio.play('field');
      }
    } else {
      player.x = player.safeX;
      player.y = player.safeY;
    }
    Object.assign(player, { vx: 0, vy: 0, hurt: 0, grounded: true, spin: 9 });
    this.trail = [];
    this.fadeGoal = 0;
    this.snapCamera();
    this.splash(player.x, player.y - 14, 40, player.paint, true);
  }

  private stepPlayer(dt: number): void {
    const { player, input, level } = this;
    if (this.respawnIn >= 0) {
      player.vy += GRAVITY * dt;
      player.y += player.vy * dt * 0.3;
      return;
    }
    const control = player.hurt > 0.28;
    const want = control ? (input.is('right') ? 1 : 0) - (input.is('left') ? 1 : 0) : 0;
    player.rainbow = Math.max(0, player.rainbow - dt);
    const top = player.rainbow > 0 ? RUN * 1.14 : RUN;
    if (player.rainbow > 0 && Math.random() < 0.3)
      this.drop(
        player.x - player.facing * 8,
        player.y - 6 - Math.random() * 24,
        -player.facing * 30,
        -20,
        PAINTS[Math.floor(Math.random() * 5)].shades[1],
        0.5,
        2,
        120,
      );
    player.vx = approach(player.vx, want * top, dt * (player.grounded ? (want ? 1100 : 1500) : want ? 850 : 380));
    if (want && !input.aiming) player.facing = want;
    player.coyote = player.grounded ? 0.09 : player.coyote - dt;
    player.buffer = input.take('jump') ? 0.13 : player.buffer - dt;
    if (player.buffer > 0 && control) {
      if (player.coyote > 0) {
        player.vy = -JUMP;
        player.coyote = 0;
        player.buffer = 0;
        player.grounded = false;
        player.jumps = 1;
        this.audio.sfx('jump');
        this.effect('dust', 'puff', player.x, player.y - 8);
      } else if (player.jumps < 2) {
        player.vy = -JUMP * 0.92;
        player.buffer = 0;
        player.jumps = 2;
        player.spin = 0;
        this.audio.sfx('double');
        this.splash(player.x, player.y - 10, 34, player.paint, true);
      }
    }
    if (player.vy < -90 && !input.is('jump') && !input.is('up') && player.hurt > 0.4 && player.spin > 0.3)
      player.vy += GRAVITY * 1.5 * dt;
    player.vy = Math.min(player.vy + GRAVITY * (Math.abs(player.vy) < 40 ? 0.6 : 1) * dt, 420);
    const falling = player.vy;
    const wasGrounded = player.grounded;
    const hit = this.move(player, 7, 27, dt, !(input.is('down') && input.is('jump')));
    if (hit.ceiling) player.vy = 20;
    if (hit.floor) {
      if (!wasGrounded && falling > 240) {
        this.effect('dust', 'puff', player.x, player.y - 8);
        if (falling > 330) this.jolt(1.5);
      }
      player.vy = 0;
      player.jumps = 0;
      player.spin = 9;
    }
    player.grounded = hit.floor;
    if (!hit.floor && wasGrounded && !player.jumps) player.jumps = 1;
    const arena = level.arena;
    if (this.boss && !this.boss.beaten) player.x = clamp(player.x, arena.left + 12, arena.right - 12);
    player.x = clamp(player.x, 14, level.width - 14);
    player.cooldown -= dt;
    player.swing += dt;
    player.spin += dt;
    player.hurt += dt;
    player.stride += (Math.abs(player.vx) * dt) / 11;
    player.idle = player.vx || !player.grounded ? 0 : player.idle + dt;
    if (
      player.grounded &&
      Math.abs(player.vx) > 60 &&
      Math.floor(player.stride) % 4 === 0 &&
      !this.paintedAt(player.x, player.y - 4)
    ) {
      this.discs.push({
        x: player.x,
        y: player.y - 2,
        radius: 15,
        time: 0,
        length: 0.25,
        seed: player.stride,
        erase: false,
      });
      this.mark(player.x, player.y - 2, 13, 1);
    }
    if ((input.is('fire') || input.take('fire')) && player.cooldown <= 0 && control) this.fire();
    input.take('fire');
    if (
      player.grounded &&
      level.surface[Math.floor(player.x / TILE)] * TILE === player.y &&
      !level.spikes.some(spike => Math.abs(spike.x + 8 - player.x) < 34) &&
      level.surface[Math.floor((player.x - 14) / TILE)] >= 0 &&
      level.surface[Math.floor((player.x + 14) / TILE)] >= 0
    ) {
      player.safeX = player.x;
      player.safeY = player.y;
    }
    if (player.y > WATER_Y + 14) {
      this.audio.sfx('splash');
      for (let i = 0; i < 26; i++)
        this.drop(
          player.x,
          WATER_Y,
          (Math.random() - 0.5) * 190,
          -120 - Math.random() * 190,
          24 + Math.floor(Math.random() * 3),
          0.9,
          2,
        );
      player.hp--;
      player.hurt = 0;
      this.hurtFlash = 1;
      player.vy = 0;
      this.fall();
    }
    for (const spike of level.spikes)
      if (Math.abs(player.x - spike.x - 8) < 12 && player.y > spike.y - 9 && player.y < spike.y + 6)
        this.hurtPlayer(spike.x + 8 - player.facing);
    for (const spring of level.springs)
      if (
        spring.open &&
        player.vy > 0 &&
        Math.abs(player.x - spring.x) < 18 &&
        player.y > spring.y - 20 &&
        player.y < spring.y + 4
      ) {
        player.vy = -470;
        player.y = spring.y - 20;
        player.jumps = 1;
        player.spin = 0;
        player.grounded = false;
        spring.used = this.time;
        this.audio.sfx('spring');
        this.splash(spring.x, spring.y - 18, 52, player.paint);
      }
    if (!this.boss && player.x > arena.left + 90 && player.x < arena.right) {
      this.boss = new Boss(arena);
      this.audio.play('boss');
      this.say(this.lang === 'de' ? 'DER RADIERER' : 'THE ERASER');
    }
    this.audio.setColor(clamp(this.localColor() * 0.8 + (this.boss ? 0.6 : 0.12), 0, 1));
  }

  say(text: string): void {
    this.banner = { text, time: 0 };
  }

  /** Share of painted cells around the player; it opens the music. */
  private localColor(): number {
    let count = 0;
    let total = 0;
    for (let x = -7; x <= 7; x += 2)
      for (let y = -5; y <= 1; y += 2) {
        total++;
        if (this.paintedAt(this.player.x + x * TILE, this.player.y + y * TILE)) count++;
      }
    return count / total;
  }

  private fire(): void {
    const { player, input, renderer } = this;
    player.cooldown = 0.165;
    player.swing = 0;
    let angle = player.facing > 0 ? 0 : Math.PI;
    const originY = player.y - 17;
    if (input.aiming && input.pointer) {
      const ratio = renderer.canvas.width / Math.max(1, renderer.canvas.clientWidth) / renderer.scale;
      angle = Math.atan2(input.pointer.y * ratio + this.camY - originY, input.pointer.x * ratio + this.camX - player.x);
      player.facing = Math.cos(angle) < 0 ? -1 : 1;
    } else if (input.is('up') && !input.is('left') && !input.is('right')) angle = -Math.PI / 2;
    else {
      const targets = [
        ...this.enemies.map(enemy => ({ x: enemy.x, y: enemy.y - 10 })),
        ...this.level.platforms
          .filter(item => !item.painted)
          .map(item => ({ x: item.x + item.width / 2, y: item.y + 6 })),
        ...this.level.springs.filter(item => !item.open).map(item => ({ x: item.x, y: item.y - 8 })),
        ...(this.boss && !this.boss.beaten ? [{ x: this.boss.x, y: this.boss.y - 40 }] : []),
      ];
      let best = 200;
      const ahead = input.is('up') ? angle - player.facing * 0.7 : angle;
      if (input.is('up')) angle = ahead;
      for (const target of targets) {
        const dx = target.x - player.x;
        const dy = target.y - originY;
        const distance = Math.hypot(dx, dy);
        const at = Math.atan2(dy, dx);
        const off = Math.abs(Math.atan2(Math.sin(at - ahead), Math.cos(at - ahead)));
        if (distance < best && distance > 14 && off < 0.72) {
          best = distance;
          angle = at;
        }
      }
    }
    for (const spread of player.rainbow > 0 ? [-0.17, 0, 0.17] : [0]) {
      this.shoot(player.x + Math.cos(angle) * 22, originY + Math.sin(angle) * 20, angle + spread, player.paint);
      if (player.rainbow > 0) player.paint = (player.paint + 1) % PAINTS.length;
    }
    this.audio.sfx('shoot');
    player.paint = (player.paint + 1) % PAINTS.length;
  }

  private stepPickups(dt: number): void {
    const { player, level } = this;
    const py = player.y - 14;
    for (const item of level.pigments)
      if (!item.taken) {
        const distance = Math.hypot(item.x - player.x, item.y - py);
        if (distance < 34) {
          item.x += (player.x - item.x) * dt * 11;
          item.y += (py - item.y) * dt * 11;
        }
        if (distance < 15) {
          item.taken = true;
          this.pigments++;
          this.collect(item.x, item.y);
          this.discs.push({ x: item.x, y: item.y, radius: 26, time: 0, length: 0.3, seed: item.x, erase: false });
          this.mark(item.x, item.y, 24, 1);
        }
      }
    for (const item of this.loot) {
      item.time += dt;
      const pull = Math.min(1, dt * (6 + item.time * 6));
      if (item.time < 0.4) {
        item.vy += 700 * dt;
        item.x += item.vx * dt;
        item.y += item.vy * dt;
        if (item.vy > 0 && this.solidAt(item.x, item.y + 4)) item.vy *= -0.4;
      } else {
        item.x += (player.x - item.x) * pull;
        item.y += (py - item.y) * pull;
      }
      if (item.time > 0.4 && Math.hypot(item.x - player.x, item.y - py) < 14) {
        item.time = 99;
        this.collect(item.x, item.y);
      }
    }
    this.loot = this.loot.filter(item => item.time < 9);
    for (const heart of level.hearts)
      if (!heart.taken && player.hp < 4 && Math.hypot(heart.x - player.x, heart.y - py) < 18) {
        heart.taken = true;
        player.hp++;
        this.audio.sfx('heart');
        this.effect('spark', 'twinkle', heart.x, heart.y);
      }
    for (const jar of level.jars)
      if (!jar.lit && Math.abs(jar.x - player.x) < 20 && Math.abs(jar.y - player.y) < 40) {
        jar.lit = this.time;
        this.checkpoint = { x: jar.x, y: jar.y };
        player.hp = Math.min(4, player.hp + 1);
        this.audio.sfx('jar');
        this.splash(jar.x, jar.y - 24, 105, 0);
        this.note(this.lang === 'de' ? 'GESPEICHERT' : 'CHECKPOINT', jar.x, jar.y - 56);
      }
    for (const slime of level.slimes)
      if (!slime.free && Math.hypot(slime.x - player.x, slime.y - 8 - py) < 26) this.freeSlime(slime);
  }

  /** A pigment fills the brush; a full brush paints three strokes at once for a while. */
  private collect(x: number, y: number): void {
    const { player } = this;
    this.audio.sfx('pigment');
    this.effect('spark', 'twinkle', x, y);
    if (player.rainbow > 0) return;
    if (++this.charge < CHARGE) return;
    this.charge = 0;
    player.rainbow = RAINBOW;
    this.audio.sfx('rainbow');
    this.jolt(3);
    for (let i = 0; i < 5; i++) this.splash(player.x + (i - 2) * 26, player.y - 20 - (i % 2) * 24, 66, i, true);
    this.note(this.lang === 'de' ? 'REGENBOGEN!' : 'RAINBOW!', player.x, player.y - 58);
  }

  /** A short word that rises in the world, e.g. at a checkpoint. */
  note(text: string, x: number, y: number, row: number = ROW.gold): void {
    this.notes.push({ text, x, y, time: 0, row });
  }

  /** Freed slimes hop along Dab's path and throw paint at the Eraser. */
  private stepFriends(dt: number): void {
    const { player, level, boss } = this;
    const last = this.trail.at(-1);
    if (!last || Math.hypot(player.x - last.x, player.y - last.y) >= 2) {
      this.trail.push({ x: player.x, y: player.y });
      if (this.trail.length > 120) this.trail.shift();
    }
    let place = 0;
    for (const slime of level.slimes) {
      if (!slime.free || this.time - slime.free < 1.1) continue;
      place++;
      const goal = this.trail[Math.max(0, this.trail.length - 5 - place * 11)];
      const dx = goal.x - slime.x;
      slime.x += dx * Math.min(1, dt * 9);
      slime.y += (goal.y - slime.y) * Math.min(1, dt * 13);
      slime.still = Math.abs(dx) > 4 ? 0 : slime.still + dt;
      if (!boss || boss.beaten || boss.state === 'enter') continue;
      slime.shot -= dt;
      if (slime.shot > 0) continue;
      slime.shot = 2.3 + place * 0.3;
      this.shoot(
        slime.x,
        slime.y - 14,
        Math.atan2(boss.y - 58 - slime.y, boss.x - slime.x),
        SLIME_PAINT[slime.look],
        330,
      );
      slime.y -= 7;
    }
  }

  /** The Eraser watches Dab wake up and leaps away toward the end of the level. */
  private stepOpening(dt: number): void {
    if (this.opening < 0) return;
    const before = this.opening;
    this.opening += dt;
    const { x, y } = this.villain;
    if (before < 0.25 && this.opening >= 0.25) {
      this.audio.sfx('roar');
      this.jolt(2.5);
    }
    if (before < 1.35 && this.opening >= 1.35) {
      this.audio.sfx('double');
      this.jolt(4);
      this.rubOut(x, y - 20, 70);
      this.effect('dust', 'puff', x - 36, y - 8);
      this.effect('dust', 'puff', x + 36, y - 8);
    }
    if (this.opening > 2.4) this.opening = -1;
  }

  private get villain(): { x: number; y: number } {
    const t = Math.max(0, this.opening - 1.35);
    return {
      x: this.level.start.x + Math.min(168, this.renderer.width * 0.42) + 440 * t,
      y: this.level.start.y - 640 * t + 260 * t * t,
    };
  }

  private freeSlime(slime: Level['slimes'][number]): void {
    slime.free = this.time;
    this.audio.sfx('slime');
    this.splash(slime.x, slime.y - 10, 82, SLIME_PAINT[slime.look]);
    const { slimes, slimeTotal } = this.results;
    this.note(`${this.lang === 'de' ? 'FREI' : 'FREED'} ${slimes}/${slimeTotal}`, slime.x, slime.y - 40);
    this.effect('spark', 'twinkle', slime.x - 12, slime.y - 22);
    this.effect('spark', 'twinkle', slime.x + 13, slime.y - 16);
  }

  private stepShots(dt: number): void {
    for (const shot of this.shots) {
      shot.life -= dt;
      shot.vy += (shot.life < 0.86 ? 420 : 40) * dt;
      const px = shot.x;
      const py = shot.y;
      shot.x += shot.vx * dt;
      shot.y += shot.vy * dt;
      if (Math.random() < 0.22) this.drop(px, py, shot.vx * 0.12, 10, PAINTS[shot.paint].shades[1], 0.28, 2, 260);
      let hit = shot.life <= 0 || shot.y > WATER_Y || this.solidAt(shot.x, shot.y);
      let radius = 40;
      for (const platform of this.level.platforms)
        if (
          !hit &&
          shot.x > platform.x - 4 &&
          shot.x < platform.x + platform.width + 4 &&
          Math.abs(shot.y - platform.y - 7) < 11 &&
          platform.kind === 'sketch' &&
          !platform.painted
        ) {
          hit = true;
          platform.painted = true;
          platform.since = this.time;
          this.audio.sfx('platform');
          radius = 58;
        }
      for (const enemy of this.enemies)
        if (
          !hit &&
          !enemy.dead &&
          Math.abs(enemy.x - this.camX - this.renderer.width / 2) < this.renderer.width / 2 &&
          Math.abs(shot.x - enemy.x) < enemy.half + 5 &&
          shot.y < enemy.y + 3 &&
          shot.y > enemy.y - enemy.height - 5
        ) {
          hit = true;
          this.hitEnemy(enemy, 1, shot.vx);
        }
      if (!hit && this.boss?.hitBy(shot.x, shot.y)) {
        hit = true;
        this.boss.damage(this, 1);
        radius = 46;
      }
      for (const slime of this.level.slimes)
        if (!hit && !slime.free && Math.hypot(shot.x - slime.x, shot.y - slime.y + 8) < 15 && this.mode === 'play') {
          hit = true;
          this.freeSlime(slime);
        }
      if (hit) {
        shot.life = -1;
        this.splash(clamp(px, 4, this.level.width - 4), py, radius, shot.paint);
        this.audio.sfx('splat');
      }
    }
    this.shots = this.shots.filter(shot => shot.life > 0);
  }

  hitEnemy(enemy: Enemy, damage: number, push: number): void {
    enemy.hp -= damage;
    enemy.hurt = 0;
    enemy.vx = Math.sign(push) * 60;
    if (enemy.hp > 0) {
      this.audio.sfx('clang');
      return;
    }
    enemy.dead = true;
    this.jolt(2.5, 0.045);
    this.audio.sfx('pop');
    this.effect('dust', 'puff', enemy.x, enemy.y - enemy.height / 2);
    const paint = Math.floor(Math.random() * 5);
    this.splash(enemy.x, enemy.y - enemy.height / 2, 74, paint);
    for (let i = 0; i < 10; i++)
      this.drop(
        enemy.x,
        enemy.y - 10,
        (Math.random() - 0.5) * 260,
        -80 - Math.random() * 200,
        [10, 11, 30, 31][i % 4],
        0.8,
        3,
      );
    for (let i = 0; i < 3; i++)
      this.loot.push({
        x: enemy.x,
        y: enemy.y - enemy.height / 2,
        vx: (i - 1) * 70,
        vy: -190 - i * 24,
        paint: (paint + i) % 5,
        time: 0,
      });
  }

  private stepEffects(dt: number): void {
    for (const disc of this.discs) disc.time += dt;
    for (const effect of this.effects) effect.time += dt;
    for (const drop of this.drops) {
      drop.life -= dt;
      drop.vy += drop.gravity * dt;
      drop.x += drop.vx * dt;
      drop.y += drop.vy * dt;
      if (this.solidAt(drop.x, drop.y)) {
        drop.life = Math.min(drop.life, 0.08);
        drop.vx = 0;
        drop.vy = 0;
      }
    }
    this.drops = this.drops.filter(drop => drop.life > 0);
    this.effects = this.effects.filter(effect => effect.time < effect.length);
  }

  /** The Eraser crosses the title screen and leaves it grey. */
  startWipe(): void {
    this.wipe = 0;
    this.audio.sfx('wipe');
  }
  get wiping(): boolean {
    return this.wipe >= 0;
  }

  private stepTitle(dt: number): void {
    const { player } = this;
    const width = this.renderer.width;
    this.titleTime += dt;
    player.swing += dt;
    player.cooldown -= dt;
    this.audio.setColor(0.35);
    if (this.wipe >= 0) {
      const from = this.wipe;
      this.wipe += dt / 1.5;
      const x = this.camX - 90 + this.wipe * (width + 190);
      const before = this.camX - 90 + from * (width + 190);
      if (Math.floor(x / 14) !== Math.floor(before / 14)) {
        for (let y = this.camY - 40; y < this.camY + this.renderer.height + 60; y += 62)
          this.rubOut(x - 26, y, 58, 0.08);
        this.jolt(1.6);
        for (let i = 0; i < 3; i++)
          this.drop(
            x + 30,
            player.y - 4 - Math.random() * 26,
            60 + Math.random() * 120,
            -60 - Math.random() * 160,
            [10, 11, 30][i],
            0.7,
            3,
          );
      }
      if (this.wipe >= 1) {
        this.wipe = -1;
        this.titleTime = 0;
        this.decals = [];
        this.renderer.fillMask(0);
        this.covered.fill(0);
        this.coveredCount = 0;
      }
      return;
    }
    if (this.titleTime > 1 && player.cooldown <= 0) {
      const count = Math.floor(this.titleTime / 1.05);
      player.cooldown = 1.05;
      player.swing = 0;
      const targetX = this.camX + 30 + hash(count * 5.1 + this.time) * (width - 40);
      const targetY = player.y - 10 - hash(count * 2.7 + this.time) * Math.min(170, this.renderer.height * 0.6);
      player.facing = targetX < player.x ? -1 : 1;
      const angle = Math.atan2(targetY - player.y + 17, targetX - player.x);
      const distance = Math.hypot(targetX - player.x, targetY - player.y + 17);
      this.shoot(player.x + Math.cos(angle) * 22, player.y - 17 + Math.sin(angle) * 20, angle, player.paint, 380);
      this.shots.at(-1)!.life = Math.max(0.08, distance / 380);
      player.paint = (player.paint + 1) % 5;
      if (this.titleTime > 19) this.startWipe();
    }
  }

  win(): void {
    if (this.mode !== 'play') return;
    this.mode = 'win';
    this.winTime = 0;
    this.sleeper = clamp(this.boss?.x ?? 0, this.level.arena.left + 70, this.level.arena.right - 70);
    this.input.release();
    this.audio.play(null);
    this.audio.setColor(1);
    this.audio.sfx('win');
    this.fadeGoal = 0;
  }

  private stepWin(dt: number): void {
    const { player, level } = this;
    const before = this.winTime;
    this.winTime += dt;
    player.hurt = 9;
    player.swing = 9;
    player.spin = 9;
    player.vx = approach(player.vx, 0, dt * 900);
    player.vy = Math.min(player.vy + GRAVITY * dt, 420);
    const hit = this.move(player, 7, 27, dt);
    if (hit.floor) player.vy = 0;
    player.grounded = hit.floor;
    player.cheer = true;
    if (Math.floor(this.winTime / 0.42) !== Math.floor(before / 0.42) && this.winTime < 9) {
      const paint = Math.floor(Math.random() * 5);
      const x = this.camX + 30 + Math.random() * (this.renderer.width - 60);
      const y = this.camY + 24 + Math.random() * this.renderer.height * 0.42;
      this.splash(x, y, 18, paint, true);
      this.effect('spark', 'twinkle', x, y);
      for (let i = 0; i < 24; i++) {
        const angle = (i / 24) * Math.PI * 2;
        this.drop(x, y, Math.cos(angle) * 105, Math.sin(angle) * 105, PAINTS[paint].shades[1 + (i % 2)], 1, 2, 110);
      }
      this.audio.sfx('brush', 1 + Math.random() * 0.5);
    }
    // Dab steps aside for the sleeper, the slimes line up behind.
    const side = player.x < this.sleeper ? -1 : 1;
    if (Math.abs(player.x - this.sleeper) < 74 && this.winTime < 2) player.x += side * dt * 70;
    player.facing = -side;
    if (before < 1.2 && this.winTime >= 1.2) {
      level.slimes
        .filter(slime => slime.free)
        .forEach((slime, index) => {
          slime.x = clamp(player.x + side * (30 + index * 24), 20, level.width - 20);
          slime.y = level.arena.floor;
          this.effect('dust', 'puff', slime.x, slime.y - 8);
        });
      for (const x of [-34, 0, 34])
        this.effect('dust', 'puff', this.sleeper + x, level.arena.floor - 24 - (x ? 0 : 20));
      this.audio.sfx('heart');
    }
    if (before < 2.4 && this.winTime >= 2.4) {
      this.audio.play('field');
      this.onWin(this.results);
    }
  }

  // ---- Camera --------------------------------------------------------------------------------------------------------

  private goal(): [number, number] {
    const { player, renderer, level } = this;
    const { width, height } = renderer;
    const bottom = BASE * TILE + this.below - height;
    if (this.mode === 'title' || this.mode === 'intro')
      return [clamp(level.start.x - Math.max(104, width * 0.22), 0, 200), bottom];
    let x = player.x + this.lookX - width / 2;
    const y = this.focusY - (height - this.below) - 8;
    // The result sits on the left or on top; the sleeper and his new friends stay beside it.
    if (this.mode === 'win')
      x =
        this.winTime < 1.2
          ? this.sleeper - width / 2
          : height > width
            ? this.sleeper + (player.x < this.sleeper ? -34 : 34) - width / 2
            : this.sleeper - width * (player.x < this.sleeper ? 0.8 : 0.52);
    else if (this.boss && !this.boss.gone) {
      const { left, right } = level.arena;
      x = right - left > width ? clamp(x, left, right - width) : (left + right - width) / 2;
    }
    return [clamp(x, 0, level.width - width), clamp(y, -60, bottom)];
  }

  snapCamera(): void {
    this.focusY = this.player.y;
    this.lookX = this.player.facing * 40;
    [this.camX, this.camY] = this.goal();
  }
  /** The camera looks ahead and follows the height of the ground, not every jump. */
  private stepCamera(dt: number): void {
    const { player } = this;
    const reach = this.renderer.height * 0.28;
    this.lookX = approach(
      this.lookX,
      player.facing * Math.min(56, this.renderer.width * 0.15) + player.vx * 0.12,
      dt * 130,
    );
    if (player.grounded || player.y > this.focusY)
      this.focusY += (player.y - this.focusY) * Math.min(1, dt * (player.y > this.focusY ? 9 : 5));
    else if (player.y < this.focusY - reach) this.focusY = player.y + reach;
    const [x, y] = this.goal();
    this.camX += (x - this.camX) * Math.min(1, dt * 7);
    this.camY += (y - this.camY) * Math.min(1, dt * 8);
  }

  // ---- Drawing -------------------------------------------------------------------------------------------------------

  draw(): void {
    const { renderer, atlas, level, player } = this;
    const { width, height } = renderer;
    renderer.drawInto('world');
    const shakeX = this.shake ? Math.round((Math.random() - 0.5) * this.shake * 2) : 0;
    const shakeY = this.shake ? Math.round((Math.random() - 0.5) * this.shake * 2) : 0;
    const cx = Math.round(this.camX) + shakeX;
    const cy = Math.round(this.camY) + shakeY;
    const seen = (x: number, margin = 80) => x > cx - margin && x < cx + width + margin;
    // Until the title takes over, only what the intro paints is there.
    const staged = (key: string, x: number, margin?: number) =>
      seen(x, margin) && (this.dressed || PAINT_ORDER.some(([painted]) => painted === key));
    // It paints the first frame of each.
    const still = this.mode === 'intro';
    for (const disc of this.discs) {
      const t = Math.min(1, disc.time / disc.length);
      renderer.disc(disc.x, disc.y, disc.radius * (1 - (1 - t) ** 3), disc.seed, disc.erase);
    }
    this.discs = this.discs.filter(disc => disc.time < disc.length);

    drawBackdrop(this, cx, cy);
    if (this.dressed || this.grounded) renderer.rect(0, WATER_Y - cy, width, height, 23, { paint: Paint.Water });
    const props = (behind: boolean) => {
      for (const item of level.props)
        if (item.behind === behind && staged(item.key, item.x)) {
          const frame = item.key === 'easel' ? (this.mode === 'win' || this.boss?.beaten ? 1 : 0) : item.frame;
          atlas.stand(item.key, frame, item.x - cx, item.y - cy + (item.key === 'flora' ? 0 : 1), item.flip, {
            sway: item.sway
              ? (Math.sin(this.time * 1.6 + item.x * 0.05) + Math.sin(this.time * 2.7 + item.x) * 0.3) * item.sway
              : 0,
            paint: Paint.Decor,
          });
        }
    };
    // A sparkle now and then marks what waits for paint or a visit.
    const beckon = (x: number, y: number) => {
      const t = (this.time * 0.9 + x * 0.013) % 1.5;
      if (this.dressed && t < 0.3)
        atlas.draw('spark', atlas.frameAt('spark', 'twinkle', t, false), x - 8 - cx, y - 8 - cy, false, {
          paint: Paint.Always,
        });
    };
    props(true);
    for (const jar of level.jars)
      if (staged('jar', jar.x)) {
        const since = this.time - jar.lit;
        const frame = !jar.lit
          ? 0
          : since < atlas.duration('jar', 'fill')
            ? atlas.frameAt('jar', 'fill', since, false)
            : atlas.frameAt('jar', 'lit', since);
        atlas.stand('jar', frame, jar.x - cx, jar.y - cy, false, { paint: Paint.Always });
        if (!jar.lit) beckon(jar.x + 6, jar.y - 32);
        if (jar.lit)
          renderer.glow(jar.x - cx, jar.y - 22 - cy, 62 + Math.sin(this.time * 5) * 2, [0.9, 0.35, 0.45], 0.5);
      }
    for (const spring of level.springs)
      if (staged('bounce', spring.x)) {
        const used = this.time - spring.used;
        const since = this.time - spring.open;
        const [tag, time, loop] = !spring.open
          ? (['bud', this.time, true] as const)
          : used < 0.15
            ? (['squish', used, false] as const)
            : since < 0.18
              ? (['open', since, false] as const)
              : (['idle', this.time, true] as const);
        atlas.stand('bounce', atlas.frameAt('bounce', tag, time, loop), spring.x - cx, spring.y - cy, false, {
          paint: Paint.Always,
        });
        if (!spring.open) beckon(spring.x, spring.y - 22);
      }

    const tiles = atlas.sheets.get('ground');
    if (tiles)
      for (let row = Math.max(0, Math.floor(cy / TILE)); row <= Math.floor((cy + height) / TILE); row++)
        for (
          let column = Math.max(0, Math.floor(cx / TILE));
          column <= Math.min(level.columns - 1, Math.floor((cx + width) / TILE));
          column++
        ) {
          const cell = Math.min(row, ROWS - 1) * level.columns + column;
          const id = level.tiles[cell];
          if (id < 0) continue;
          const depth = level.depth[cell];
          const tile = (look: Look) =>
            atlas.part(
              'ground',
              0,
              (id % 8) * TILE,
              Math.floor(id / 8) * TILE,
              TILE,
              TILE,
              column * TILE - cx,
              row * TILE - cy,
              look,
            );
          tile({ row: depth < 3 ? 0 : depth < 5 ? ROW.deep : ROW.deep + 1 });
          if (depth === 2 || depth === 4) tile({ row: depth === 2 ? ROW.deep : ROW.deep + 1, alpha: 0.5 });
        }
    for (const spike of level.spikes)
      if (staged('spikes', spike.x))
        atlas.draw('spikes', 0, spike.x - cx, spike.y - 16 - cy, false, { paint: Paint.Always, sway: DANGER });
    this.drawDecals(cx, cy, seen);
    for (const platform of level.platforms)
      if (staged(platform.kind, platform.x + platform.width / 2, 120)) {
        const since = this.time - platform.since;
        const frame =
          platform.kind === 'pencil'
            ? 0
            : !platform.painted
              ? atlas.frameAt('sketch', 'sketch', this.time)
              : since < 0.15
                ? atlas.frameAt('sketch', 'paint', since, false)
                : atlas.frameAt('sketch', 'solid', 0);
        const top = platform.y - cy - (platform.kind === 'pencil' ? 3 : 0);
        const count = platform.width / TILE;
        for (let i = 0; i < count; i++)
          atlas.part(
            platform.kind,
            frame,
            i === 0 ? 0 : i === count - 1 ? 32 : 16,
            0,
            16,
            16,
            platform.x - cx + i * TILE,
            top,
            {
              paint: platform.kind === 'sketch' ? Paint.Always : Paint.Scenery,
              flash: platform.kind === 'sketch' && platform.painted ? Math.max(0, 1 - since * 5) : 0,
            },
          );
      }
    for (const slime of level.slimes)
      if (staged('slime', slime.x)) {
        const tag = !slime.free
          ? 'sad'
          : this.mode === 'win' || this.time - slime.free < 1.1 || slime.still > 1.5
            ? 'cheer'
            : 'bounce';
        atlas.stand(
          'slime',
          still ? 0 : atlas.frameAt('slime', tag, this.time - slime.free + slime.look * 0.1),
          slime.x - cx,
          slime.y - cy,
          slime.x > player.x,
          { row: ROW.slime + slime.look, paint: slime.free ? Paint.Always : Paint.Scenery },
        );
        if (!slime.free) beckon(slime.x + 7, slime.y - 20);
      }
    for (const item of level.pigments)
      if (!item.taken && staged('pigment', item.x)) {
        atlas.draw(
          'pigment',
          atlas.frameAt('pigment', 'spin', this.time + item.x * 0.01),
          item.x - 8 - cx,
          item.y - 8 - cy + Math.sin(this.time * 3 + item.x * 0.06) * 2,
          false,
          { row: ROW.paint + item.paint, paint: Paint.Always },
        );
      }
    for (const item of this.loot)
      atlas.draw(
        'pigment',
        atlas.frameAt('pigment', 'spin', this.time + item.vx),
        item.x - 8 - cx,
        item.y - 8 - cy,
        false,
        { row: ROW.paint + item.paint, paint: Paint.Always },
      );
    for (const heart of level.hearts)
      if (!heart.taken && staged('heart', heart.x))
        atlas.draw('heart', 0, heart.x - 8 - cx, heart.y - 8 - cy + Math.sin(this.time * 3) * 2, false, {
          paint: Paint.Always,
        });
    for (const enemy of this.enemies)
      if (staged(enemy.kind, enemy.x))
        atlas.stand(enemy.kind, still ? 0 : enemy.frame(atlas, this.time), enemy.x - cx, enemy.y - cy, enemy.dir < 0, {
          paint: Paint.Always,
          flash: Math.max(0, 1 - enemy.hurt * 9),
          sway: DANGER,
        });
    if (this.type)
      for (const enemy of this.enemies)
        if (enemy.alert < 0.6 && seen(enemy.x))
          this.type.draw(
            '!',
            enemy.x - cx - 2,
            enemy.y - enemy.height - 20 - cy - Math.max(0, 0.12 - enemy.alert) * 60,
            ROW.gold,
            true,
            2,
          );
    if (this.opening >= 0) {
      const { x, y } = this.villain;
      const [tag, time] =
        this.opening < 0.95
          ? (['idle', this.opening] as const)
          : this.opening < 1.35
            ? (['wind', this.opening - 0.95] as const)
            : (['leap', 0] as const);
      atlas.stand('eraser', atlas.frameAt('eraser', tag, time, tag === 'idle'), x - cx, y - cy, this.opening < 1.2, {
        paint: Paint.Always,
        sway: DANGER,
      });
    }
    this.boss?.draw(this, cx, cy);
    if (this.wipe >= 0) {
      const x = -90 + this.wipe * (width + 190);
      atlas.stand('eraser', atlas.frameAt('eraser', 'rub', this.time), x, level.start.y - cy, false, {
        paint: Paint.Always,
        sway: DANGER,
      });
    }
    if (this.mode === 'win' && this.winTime > 1.2) this.drawSleeper(cx, cy);
    this.drawPlayer(cx, cy);

    for (const shot of this.shots) {
      atlas.draw('shot', atlas.frameAt('shot', 'fly', this.time), shot.x - 8 - cx, shot.y - 8 - cy, false, {
        row: ROW.paint + shot.paint,
        paint: Paint.Always,
        rot: Math.atan2(shot.vy, shot.vx),
      });
      const color = GLOW[shot.paint];
      renderer.glow(shot.x - cx, shot.y - cy, 26, color, 0.6);
    }
    for (const effect of this.effects) {
      const sheet = atlas.sheets.get(effect.key);
      if (sheet)
        atlas.draw(
          effect.key,
          atlas.frameAt(effect.key, effect.tag, effect.time, false),
          effect.x - sheet.width / 2 - cx,
          effect.y - sheet.height / 2 - cy,
          effect.flip,
          { row: effect.row, paint: Paint.Always },
        );
    }
    for (const drop of this.drops) {
      const size = drop.life < 0.16 ? 1 : drop.size;
      renderer.rect(Math.round(drop.x - cx), Math.round(drop.y - cy), size, size, drop.color, { paint: Paint.Always });
    }
    props(false);
    if (this.type)
      for (const note of this.notes)
        this.type.draw(
          note.text,
          note.x - cx - this.type.width(note.text) / 2,
          note.y - cy - Math.min(1, note.time * 3) * 14,
          note.row,
        );
    if (this.type)
      for (const hint of level.hints)
        if (seen(hint.x, 40) && this.mode === 'play' && Math.abs(hint.x - player.x) < 78)
          drawBubble(this, hint, cx, cy);

    renderer.drawInto('hud');
    if (this.type && (this.mode === 'play' || this.mode === 'pause')) drawHud(this);
    if (this.mode === 'intro' || this.mode === 'title') {
      const [x, y] = logoPlace(this);
      atlas.draw('logo', 0, x, y + (this.mode === 'title' ? Math.round(Math.sin(this.time * 1.4) * 1.5) : 0), false, {
        paint: Paint.Always,
      });
    }
    this.onOverlay();
    renderer.drawInto('world');
    // The evening gets a little cooler on the way to the Eraser.
    const dusk =
      clamp((this.camX - level.width * 0.45) / (level.width * 0.4), 0, 1) *
      (this.mode === 'win' || this.boss?.beaten ? 0 : 1);
    const goal: [number, number, number] = [1 - dusk * 0.14, 1 - dusk * 0.16, 1];
    this.tint = this.tint.map((value, i) => value + (goal[i] - value) * 0.04) as [number, number, number];
    renderer.render({
      camX: cx,
      camY: cy,
      time: this.time,
      tint: this.tint,
      split: this.shake > 3 ? Math.min(2, Math.floor(this.shake / 3)) : 0,
      hurt: this.hurtFlash,
      fade: this.fade,
      haze: this.haze,
    });
  }

  private drawSleeper(cx: number, cy: number): void {
    const x = this.sleeper - cx;
    const y = this.level.arena.floor - cy;
    this.atlas.stand('sleeper', 0, x, y + (Math.sin(this.time * 2) > 0 ? 1 : 0), false, { paint: Paint.Always });
    if (this.type)
      for (let i = 0; i < 3; i++) {
        const t = (this.time * 0.45 + i / 3) % 1;
        this.type.draw('Z', x + 44 + t * 16, y - 60 - t * 34, 0, true);
      }
  }

  private drawPlayer(cx: number, cy: number): void {
    const { player, atlas } = this;
    if (!atlas.has('dab')) return;
    const x = player.x - cx;
    const y = player.y - cy;
    const flip = player.facing < 0;
    const look: Look = {
      row: ROW.hero + (player.rainbow > 0 ? Math.floor(this.time * 14) % 5 : player.paint),
      paint: Paint.Always,
      alpha: player.hurt < 1.3 && player.hurt > 0.25 && Math.floor(this.time * 16) % 2 ? 0.35 : 1,
      flash: player.hurt < 0.08 ? 1 : 0,
    };
    if (this.mode === 'intro') {
      atlas.stand('dab', 0, x, y, false, look);
      return;
    }
    this.renderer.glow(
      x,
      y - 18,
      player.rainbow > 0 ? 74 : 54,
      GLOW[player.rainbow > 0 ? Math.floor(this.time * 8) % 5 : player.paint],
      player.rainbow > 0 ? 0.42 : 0.16,
    );
    if (this.respawnIn >= 0 && player.y > WATER_Y) return;
    const frames = (tag: string, time: number, loop = true) => atlas.frameAt('dab', tag, time, loop);
    if (player.cheer) {
      atlas.stand('dab', frames('cheer', this.time), x, y, flip, look);
      return;
    }
    if (player.hurt < 0.3) {
      atlas.stand('dab', frames('hurt', 0), x, y, flip, look);
      return;
    }
    if (player.spin < 0.34 && player.swing > 0.2) {
      const turn = Math.floor((player.spin / 0.34) * 8) / 8;
      atlas.stand('dab', frames('tuck', 0), x, y + 4, flip, { ...look, rot: turn * Math.PI * 2 * (flip ? -1 : 1) });
      return;
    }
    const running = player.grounded && Math.abs(player.vx) > 18;
    const run = 5 + (Math.floor(player.stride) % 8);
    const legs = !player.grounded
      ? frames(player.vy < 20 ? 'jump' : 'fall', 0)
      : running
        ? run
        : frames('idle', this.time);
    const swinging = player.swing < 0.21;
    const top = swinging ? frames('swing', player.swing, false) : legs;
    if (swinging && !player.grounded && this.input.is('up')) {
      atlas.stand('dab', legs, x, y, flip, look, 'legs');
      atlas.stand('dab', frames('cheer_2', 0), x, y, flip, look, 'top');
      return;
    }
    atlas.stand('dab', legs, x, y, flip, look, 'legs');
    atlas.stand('dab', top, x, y, flip, look, 'top');
  }

  /** Stains cling to solid tiles only, so none of them hangs in the air. */
  private drawDecals(cx: number, cy: number, seen: (x: number) => boolean): void {
    for (const decal of this.decals) {
      if (!seen(decal.x)) continue;
      const left = decal.x - 16;
      const top = decal.y - 16;
      const look = { row: ROW.paint + decal.paint, paint: Paint.Scenery };
      for (let row = Math.floor(top / TILE); row <= Math.floor((top + 31) / TILE); row++)
        for (let column = Math.floor(left / TILE); column <= Math.floor((left + 31) / TILE); column++) {
          if (row < 0 || column < 0 || column >= this.level.columns || !this.solidAt(column * TILE + 8, row * TILE + 8))
            continue;
          const open = !this.solidAt(column * TILE + 8, row * TILE - 8) ? 3 : 0;
          const x0 = Math.max(left, column * TILE);
          const x1 = Math.min(left + 32, column * TILE + TILE);
          const y0 = Math.max(top, row * TILE + open);
          const y1 = Math.min(top + 32, row * TILE + TILE);
          if (x1 > x0 && y1 > y0)
            this.atlas.part('decal', decal.frame, x0 - left, y0 - top, x1 - x0, y1 - y0, x0 - cx, y0 - cy, look);
        }
    }
  }
}

export const GLOW: readonly (readonly [number, number, number])[] = [
  [1, 0.3, 0.5],
  [1, 0.72, 0.25],
  [0.55, 0.95, 0.35],
  [0.3, 0.8, 1],
  [0.75, 0.4, 1],
];
