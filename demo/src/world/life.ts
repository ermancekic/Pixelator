import { HARBOR_NAMES } from './palette';
import { CABLES, COLUMNS, TILE, dice } from './plan';
import { type Thing, type Town, thing } from './town';

type Point = readonly [x: number, y: number];

/** Who walks where, in tiles. The way back is the same unless the route is a circle. */
export const WALKS: { key: string; route: Point[]; speed?: number; round?: boolean; rest?: number }[] = [
  {
    key: 'grandma',
    route: [
      [3.4, 23.4],
      [10, 23.4],
      [24.2, 23.4],
      [36, 23.4],
    ],
    speed: 11,
    rest: 3,
  },
  {
    key: 'postwoman',
    route: [
      [19, 23.7],
      [19, 35.3],
      [38.9, 35.3],
      [38.9, 23.7],
    ],
    round: true,
    speed: 20,
  },
  {
    key: 'student',
    route: [
      [21, 35.5],
      [50, 35.5],
    ],
    speed: 17,
    rest: 4,
  },
  {
    key: 'baker',
    route: [
      [43, 35.3],
      [53.4, 35.2],
      [57, 34.2],
    ],
    speed: 18,
    rest: 5,
  },
  {
    key: 'tourist',
    route: [
      [61.5, 25.9],
      [67.4, 25.8],
      [70.6, 25.9],
      [70.6, 29.6],
      [61.5, 29.6],
    ],
    round: true,
    speed: 13,
    rest: 3,
  },
  {
    key: 'kid-pompom',
    route: [
      [62.4, 28.6],
      [65.8, 27.4],
      [69.4, 28.8],
      [69.4, 30.8],
      [67.4, 32.4],
      [64.4, 32.4],
      [62.3, 30.8],
    ],
    round: true,
    speed: 30,
  },
  {
    key: 'kid-dino',
    route: [
      [63, 28],
      [66.8, 27.4],
      [69.6, 29.6],
      [68.9, 31.2],
      [67, 32.6],
      [64.8, 32.6],
      [62.2, 30.4],
    ],
    round: true,
    speed: 30,
  },
  {
    key: 'noodle-cook',
    route: [
      [81.4, 35],
      [85.4, 35],
    ],
    speed: 12,
    rest: 5,
  },
  {
    key: 'runner',
    route: [
      [2, 43.4],
      [126, 43.4],
    ],
    speed: 38,
  },
  {
    key: 'old-captain',
    route: [
      [45.8, 58.9],
      [50.2, 58.9],
    ],
    speed: 11,
    rest: 6,
  },
  {
    key: 'fisher',
    route: [
      [48.5, 60.8],
      [48.5, 68],
    ],
    speed: 13,
    rest: 6,
  },
  {
    key: 'mechanic',
    route: [
      [77.2, 59.5],
      [81, 59.5],
    ],
    speed: 11,
    rest: 5,
  },
  {
    key: 'scientist',
    route: [
      [93, 15.9],
      [97, 16.2],
      [101.8, 16.2],
    ],
    speed: 17,
    rest: 4,
  },
  {
    key: 'pilot',
    route: [
      [113.8, 26.6],
      [118.6, 26.6],
    ],
    speed: 17,
    rest: 5,
  },
  {
    key: 'herder',
    route: [
      [86.4, 21.8],
      [87, 22.7],
    ],
    speed: 8,
    rest: 9,
  },
  {
    key: 'student',
    route: [
      [93, 26],
      [93, 35],
      [98, 35.2],
    ],
    speed: 18,
    rest: 3,
  },
  {
    key: 'grandma',
    route: [
      [40, 52.9],
      [64, 52.9],
    ],
    speed: 11,
    rest: 5,
  },
  {
    key: 'tourist',
    route: [
      [72, 53.8],
      [67.4, 54.2],
      [65.6, 57.6],
      [62.6, 58.8],
    ],
    speed: 15,
    rest: 6,
  },
];
/** Who stays in one place and is busy. */
const BUSY: [key: string, x: number, y: number, tag: string, flip?: boolean][] = [
  ['ice-angler', 111, 51.6, 'fish', true],
  ['skater-spin', 106.4, 49.2, 'spin'],
  ['hockey-player', 103.7, 49, 'shoot', true],
  ['shoveler', 48.4, 24.6, 'shovel'],
  ['snowball-kid', 62.2, 46.6, 'throw', true],
  ['guitarist', 67.7, 24.1, 'play'],
  ['photographer', 75.9, 28.7, 'shoot', true],
  ['couple', 102.2, 45.6, 'sit'],
  ['ice-bather', 13.2, 51.4, 'bathe'],
  ['welder', 113.6, 28.2, 'weld', true],
  ['cat', 38.4, 57.5, 'sit'],
  ['cat', 9, 24.4, 'sit', true],
  ['reindeer', 83.9, 22.6, 'graze'],
  ['reindeer', 89.2, 21.9, 'graze', true],
  ['sheep', 11.2, 46.4, 'chew'],
  ['sheep', 13.9, 46.8, 'chew', true],
  ['sheep', 12.4, 47.9, 'chew'],
  ['arctic-fox', 120.8, 63.2, 'sleep'],
  ['snowy-owl', 119.6, 54, 'idle'],
  ['raven', 112.8, 60.6, 'peck'],
  ['raven', 53, 45.4, 'peck', true],
  ['seal', 21.8, 79, 'idle'],
  ['seal', 27.2, 80, 'clap', true],
  ['seal', 4, 73, 'idle'],
  ['walrus', 108.6, 68.8, 'roar'],
  ['puffin', 14.4, 71, 'idle'],
  ['puffin', 19.4, 69.6, 'idle', true],
  ['puffin', 28, 74.6, 'idle'],
  ['gull', 24.4, 58.7, 'stand'],
  ['gull', 73.2, 59.4, 'stand', true],
  ['husky', 6.4, 30.9, 'sit'],
  ['husky', 111.6, 58.8, 'sit', true],
];
const FLEET: [key: string, coat: number][] = [
  ['bus', 0],
  ['car', 0],
  ['pickup', 0],
  ['car', 1],
  ['snowplow', 0],
  ['car', 3],
  ['fire-engine', 0],
  ['car', 2],
];
const LANE = { left: 39.8 * TILE, right: 41.7 * TILE, speed: 42, gap: 620 };
const WIDE = COLUMNS * TILE;
/** After this way a car comes back from the other side. */
const LOOP = Math.max(WIDE + 400, (FLEET.length / 2) * LANE.gap);
/** Where the whale comes up, one after the other. */
const WHALES: Point[] = [
  [30, 70.6],
  [59.4, 75],
  [35.8, 80.4],
  [91.6, 75],
];

/** The point at a share from 0 to 1 of a line through several points. */
function along(points: readonly Point[], share: number): Point {
  const lengths = points.slice(1).map(([x, y], index) => Math.hypot(x - points[index][0], y - points[index][1]));
  let rest = share * lengths.reduce((sum, length) => sum + length, 0);
  let leg = 0;
  while (leg < lengths.length - 1 && rest > lengths[leg]) rest -= lengths[leg++];
  const [[x0, y0], [x1, y1]] = [points[leg], points[leg + 1]];
  const part = rest / lengths[leg];
  return [x0 + (x1 - x0) * part, y0 + (y1 - y0) * part];
}

/** Where salmon jump, near the piers. */
const LEAPS: Point[] = [
  [45.4, 66.6],
  [63, 68.4],
  [31, 66],
  [72, 70.8],
  [26.6, 63.6],
];
/** Cups that steam in the cold: on the tables outside. */
const CUPS: Point[] = [
  [58.9, 23.8],
  [48.4, 34.9],
];

/** Moves a thing along points and turns it into the direction it goes. */
class Walk {
  private leg = 0;
  private along = 0;
  private back = false;
  private pause = 0;
  readonly thing: Thing;
  constructor(
    private readonly plan: (typeof WALKS)[number],
    seed: number,
  ) {
    const [[x, y]] = plan.route;
    this.thing = thing(plan.key, x * TILE, y * TILE, { tag: 'down' });
    this.leg = Math.floor(dice(seed, 1) * (plan.route.length - 1));
    this.along = dice(seed, 2) * 40;
  }
  update(dt: number): void {
    const { route, round, rest = 0, speed = 16 } = this.plan;
    const item = this.thing;
    if (this.pause > 0) {
      this.pause -= dt;
      item.tag = 'idle';
      return;
    }
    const count = round ? route.length : route.length - 1;
    const from = route[this.back ? this.leg + 1 : this.leg];
    const to = route[this.back ? this.leg : (this.leg + 1) % route.length];
    const [dx, dy] = [(to[0] - from[0]) * TILE, (to[1] - from[1]) * TILE];
    const length = Math.hypot(dx, dy);
    this.along += speed * dt;
    const share = Math.min(1, this.along / length);
    item.x = from[0] * TILE + dx * share;
    item.y = from[1] * TILE + dy * share;
    const tag = Math.abs(dx) > Math.abs(dy) * 0.8 ? 'side' : dy > 0 ? 'down' : 'up';
    if (item.tag !== tag) item.tag = tag;
    item.flip = tag === 'side' && dx < 0;
    if (share < 1) return;
    this.along = 0;
    if (this.back ? this.leg === 0 : this.leg === count - 1) {
      this.pause = rest;
      if (round) this.leg = 0;
      else this.back = !this.back;
    } else {
      this.leg += this.back ? -1 : 1;
      this.pause = rest * 0.4;
    }
  }
}

/** Everything that moves by itself: people, animals, traffic, ships and birds. */
export class Life {
  private readonly walks = WALKS.map((plan, index) => new Walk(plan, index));
  private readonly busy = BUSY.map(([key, x, y, tag, flip = false], index) =>
    thing(key, x * TILE, y * TILE, { tag, flip, time: index * 0.73 }),
  );
  /** Every second car of the fleet drives to the left; all cars of a lane keep their distance. */
  private readonly lanes = [false, true].map(flip => ({
    way: 130,
    cars: FLEET.filter((_, index) => (index % 2 === 1) === flip).map(([key, coat]) =>
      thing(key, 0, flip ? LANE.left : LANE.right, { coat, flip, tag: 'drive' }),
    ),
  }));
  /** How fast everything goes that has met the visitor, from 0 to 1. */
  private readonly paces = new Map<Thing, number>();
  private readonly tram = thing('tram', -200, 37 * TILE - 1, { tag: 'drive' });
  private tramWait = 0;
  private tramSpeed = 60;
  private readonly ships = [
    { item: thing('ferry', 40 * TILE, 77.4 * TILE), speed: 11, from: -20, to: COLUMNS + 20 },
    { item: thing('icebreaker', 88 * TILE, 82.6 * TILE), speed: 8, from: -24, to: COLUMNS + 24 },
    { item: thing('kayak', 4 * TILE, 61.4 * TILE, { tag: 'paddle' }), speed: 13, from: 2, to: 12 },
    { item: thing('orca', 60 * TILE, 79 * TILE, { tag: 'swim' }), speed: 26, from: 53.4, to: 98 },
    { item: thing('orca', 56.6 * TILE, 80.4 * TILE, { tag: 'swim', time: 0.5 }), speed: 26, from: 50, to: 94.6 },
    { item: thing('narwhal', 106 * TILE, 75 * TILE, { tag: 'swim' }), speed: 12, from: 96, to: 110.6 },
  ];
  private readonly whale = thing('whale', 0, 0, { tag: 'breach', time: 99 });
  private whaleAt = 0;
  private readonly salmon = thing('salmon', 0, 0, { tag: 'jump', time: 99 });
  private readonly splash = thing('splash', 0, 0, { tag: 'hit', time: 99, ghost: true });
  private leap = 0;
  private readonly cups = CUPS.map(([x, y], index) =>
    thing('steam', x * TILE, y * TILE + 1, { tag: 'rise', time: index * 0.4, lift: 15, ghost: true }),
  );
  private readonly glides = [
    { item: thing('skater', 0, 0, { tag: 'glide' }), y: 46.9, from: 104.4, to: 112.6, speed: 44, sway: 0.25 },
    { item: thing('skater', 0, 0, { tag: 'glide', coat: 1 }), y: 51, from: 98.4, to: 108.8, speed: 36, sway: 0.3 },
    { item: thing('sled-team', 0, 0, { tag: 'run' }), y: 11.8, from: 42, to: 73, speed: 74, sway: 0.12 },
    { item: thing('snowmobile', 0, 0, { tag: 'ride' }), y: 9.9, from: 45, to: 73, speed: 62, sway: 0.1 },
    { item: thing('polar-bear', 0, 0, { tag: 'walk' }), y: 72.8, from: 120, to: 123.6, speed: 9, sway: 0.1, along: 20 },
    {
      item: thing('bear-cub', 0, 0, { tag: 'walk', time: 0.4 }),
      y: 73,
      from: 117,
      to: 120.6,
      speed: 9,
      sway: 0.1,
      along: 20,
    },
    { item: thing('hare', 0, 0, { tag: 'hop' }), y: 63.2, from: 112.6, to: 118, speed: 24, sway: 0.1 },
    { item: thing('dock-worker', 0, 0, { tag: 'carry' }), y: 59.3, from: 53.4, to: 56.4, speed: 12, sway: 0 },
    { item: thing('snowcat', 0, 0, { tag: 'drive' }), y: 12.9, from: 97, to: 101.4, speed: 14, sway: 0.05 },
  ].map((glide, index) => ({ along: dice(index, 9) * 300, ...glide, back: false }));
  private readonly downhill = [
    { item: thing('skier', 0, 0, { tag: 'ski' }), start: 0 },
    { item: thing('skier', 0, 0, { tag: 'ski', coat: 1 }), start: 6 },
    { item: thing('sled-kid', 0, 0, { tag: 'ride' }), start: 12 },
  ];
  private readonly birds = Array.from({ length: 9 }, (_, index) => ({
    item: thing('gull', 0, 0, { tag: 'fly', time: index * 0.13, lift: 62 + (index % 4) * 12 }),
    cx: [54, 55, 80, 80, 44, 16, 17, 40, 66][index] + dice(index, 3) * 3,
    cy: [62, 64, 64, 66, 66, 68, 69, 70, 74][index],
    size: 5 + dice(index, 4) * 6,
    turn: dice(index, 5) * 7,
    speed: 0.32 + dice(index, 6) * 0.2,
  }));
  /** Cabins on the near cable go up, those on the far one come down. */
  private readonly cabins = [0, 1, 2, 3].map(index => ({
    item: thing('cable-car', 0, 0, { coat: index > 1 ? 1 : 0, lift: index % 2 ? 20 : 58 }),
    cable: index % 2 ? CABLES.far : CABLES.near,
    // What arrives on the far cable leaves on the near one at the same moment.
    start: index > 1 ? 0.5 : 0,
    down: index % 2 === 1,
  }));
  private readonly helicopter = thing('helicopter', 0, 0, { tag: 'fly', lift: 96 });
  private readonly drone = thing('drone', 0, 0, { tag: 'hover', lift: 34 });
  private time = 0;

  constructor(private readonly town: Town) {
    this.update(0);
    this.town.moving = [
      ...this.walks.map(walk => walk.thing),
      ...this.busy,
      ...this.lanes.flatMap(({ cars }) => cars),
      this.tram,
      ...this.ships.map(({ item }) => item),
      this.whale,
      this.salmon,
      this.splash,
      ...this.cups,
      ...this.glides.map(({ item }) => item),
      ...this.downhill.map(({ item }) => item),
      ...this.birds.map(({ item }) => item),
      ...this.cabins.map(({ item }) => item),
      this.helicopter,
      this.drone,
    ];
    for (const cable of Object.values(CABLES))
      cable
        .slice(1)
        .forEach(([x, y], index) => town.wires.push([...cable[index], x, y, HARBOR_NAMES.indexOf('night')]));
    // The ropes from lamp to lamp that carry the lights over the square.
    for (const x of [54.8, 68.8]) town.wires.push([x * TILE, 391, (x + 8) * TILE, 391, HARBOR_NAMES.indexOf('night')]);
  }

  /** Who swims or stands on ice floes is only known once the ground is. */
  settle(): void {
    for (const item of this.town.moving) if (!item.lift) this.town.wet(item);
    for (const { item } of this.ships) Object.assign(item, { afloat: true, mirror: true });
    for (const item of [this.whale, this.salmon, this.splash]) Object.assign(item, { afloat: true, mirror: true });
  }

  /** The share of its speed a vehicle may go: it brakes before the visitor and their dog, and then starts again. */
  private pace(item: Thing, dt: number): number {
    const reach = (this.town.pieces.get(item.key)?.width ?? 0) / 2 + 8;
    const room = this.town.guests.map(({ x, y }) => {
      const ahead = (x - item.x) * (item.flip ? -1 : 1);
      return ahead < 0 || y < item.y - 14 || y > item.y + 6 ? 1 : Math.max(0, (ahead - reach) / 40);
    });
    const pace = Math.min(1, ...room, (this.paces.get(item) ?? 1) + dt);
    this.paces.set(item, pace);
    // Wheels and paws slow down with it.
    item.time -= dt * (1 - pace);
    return pace;
  }

  update(dt: number): void {
    this.time += dt;
    const { time } = this;
    for (const walk of this.walks) walk.update(dt);

    // One speed for a whole lane, so nobody runs into anybody.
    for (const lane of this.lanes) {
      lane.way += dt * LANE.speed * Math.min(...lane.cars.map(car => this.pace(car, dt)));
      lane.cars.forEach((car, place) => {
        const at = (lane.way + place * LANE.gap) % LOOP;
        car.x = car.flip ? WIDE + 200 - at : at - 200;
      });
    }
    // The tram stops at the square.
    const stop = 73.4 * TILE;
    if (this.tramWait > 0) this.tramWait -= dt;
    else {
      const away = stop - this.tram.x;
      const wanted = away > -1 ? Math.max(5, Math.min(60, away * 0.9)) : Math.min(60, 8 - away * 0.9);
      this.tramSpeed += (wanted - this.tramSpeed) * Math.min(1, dt * 3);
      this.tramSpeed = Math.min(this.tramSpeed, 60 * this.pace(this.tram, dt));
      const next = this.tram.x + this.tramSpeed * dt;
      if (this.tram.x < stop && next >= stop) {
        this.tram.x = stop;
        this.tramWait = 6;
        this.tramSpeed = 0;
        this.tram.x += 0.01;
      } else this.tram.x = next > WIDE + 260 ? -260 : next;
    }
    for (const ship of this.ships) {
      const { item, speed, from, to } = ship;
      item.x += (item.flip ? -speed : speed) * dt;
      if (item.x > to * TILE) item.flip = true;
      if (item.x < from * TILE) item.flip = false;
    }
    if (this.whale.time > 13) {
      const [x, y] = WHALES[this.whaleAt++ % WHALES.length];
      Object.assign(this.whale, { x: x * TILE, y: y * TILE, time: 0, flip: this.whaleAt % 2 === 0 });
    }
    this.whale.alpha = this.whale.time < this.town.duration('whale', 'breach') ? 1 : 0;
    const flight = this.town.duration('salmon', 'jump');
    if (this.salmon.time > 6.5) {
      const [x, y] = LEAPS[this.leap++ % LEAPS.length];
      Object.assign(this.salmon, { x: x * TILE, y: y * TILE, time: 0, flip: this.leap % 2 === 0 });
      Object.assign(this.splash, { x: x * TILE, y: y * TILE + 2 });
    }
    this.salmon.alpha = this.salmon.time < flight ? 1 : 0;
    this.splash.time = Math.max(0, this.salmon.time - flight * 0.85);
    this.splash.alpha = this.splash.time > 0 && this.splash.time < this.town.duration('splash', 'hit') ? 1 : 0;
    for (const glide of this.glides) {
      const { item, from, to, speed, sway } = glide;
      const length = (to - from) * TILE;
      glide.along += speed * dt * this.pace(item, dt);
      if (glide.along > length) {
        glide.along = 0;
        glide.back = !glide.back;
      }
      item.x = glide.back ? to * TILE - glide.along : from * TILE + glide.along;
      item.y = (glide.y + Math.sin((glide.along / length) * Math.PI * 2 + from) * sway) * TILE;
      item.flip = glide.back;
    }
    for (const { item, start } of this.downhill) {
      // From above the edge of the picture down around the gates; at the foot of the slope they are gone.
      const at = ((time + start) % 18) / 13.5;
      const y = -0.4 + at * 15.6;
      const turn = ((y - 1.95) / 3.1) * Math.PI;
      item.alpha = Math.max(0, Math.min(1, (1 - at) * 10));
      item.x = (13.9 + Math.sin(turn) * 1.8) * TILE;
      item.y = y * TILE;
      item.flip = Math.cos(turn) < 0;
    }
    for (const { item, cx, cy, size, turn, speed } of this.birds) {
      const angle = turn + time * speed;
      item.x = (cx + Math.cos(angle) * size) * TILE;
      item.y = (cy + Math.sin(angle) * size * 0.55) * TILE;
      item.flip = Math.sin(angle) > 0;
    }
    for (const { item, cable, start, down } of this.cabins) {
      const at = (start + time / 46) % 1;
      const [x, y] = along(cable, down ? 1 - at : at);
      // The grip of the cabin is a pixel left of its middle and 3 below its top.
      item.x = x + 1;
      item.y = y + 49 + item.lift;
    }
    const tour = (time * 0.055) % (Math.PI * 2);
    this.helicopter.x = (82 + Math.cos(tour) * 40) * TILE;
    this.helicopter.y = (34 + Math.sin(tour) * 20) * TILE;
    this.helicopter.flip = Math.sin(tour) > 0;
    this.drone.x = (100 + Math.sin(time * 0.31) * 7) * TILE;
    this.drone.y = (12.4 + Math.sin(time * 0.23) * 2.4) * TILE;
  }
}
