import './style.css';
import { Atlas } from './art/atlas';
import { RECORDINGS, loadArt } from './art/load';
import { PALETTE } from './art/palette';
import type { Art } from './art/worker';
import { Audio } from './game/audio';
import { Game, type Results } from './game/game';
import { Input } from './game/input';
import { Intro, PAINT_ORDER } from './game/intro';
import { ROWS, TILE, WATER_Y, autotile, buildLevel } from './game/level';
import { Type } from './game/scenery';
import { Closing } from './closing';
import { Colossus } from './colossus/colossus';
import { wireConnect } from './connect';
import { Dab } from './dab';
import { takeScreen } from './fullscreen';
import { Renderer } from './gl/renderer';
import { ICONS } from './icons';
import { wireHorses } from './horses';
import { firstLanguage, language, onLanguage, setLanguage, t } from './i18n';
import { recall, remember } from './memory';
import { Pictures, ditherStrip } from './scene';
import { onSight } from './sight';
import { Studio } from './studio';
import { Terrain } from './terrain';
import { PackSheet } from './world/sheet';
import { World } from './world/world';

const byId = <T extends HTMLElement>(id: string) => document.getElementById(id) as T;
const stage = byId('game');
const calm = matchMedia('(prefers-reduced-motion: reduce)').matches;
const audio = new Audio();
const studio = new Studio();
const arts = new Map<string, Art>();
const total = Object.keys(RECORDINGS).length;

const pictures = new Pictures(arts);
const dab = new Dab(calm, rows => game?.renderer.uploadPalettes(rows));
const terrain = new Terrain(pictures, calm);
const closing = new Closing(pictures, () => dab.rows, calm);
const colossus = new Colossus(calm);
const world = new World(calm);
const sheet = new PackSheet(world, calm);

// ---- Game --------------------------------------------------------------------------------------------------------------

let wiped = false;
let game: Game | null = null;
let intro: Intro | null = null;
let wantsPlay = false;
let loaded = 0;
let seen = true;
try {
  const blankLevel = buildLevel();
  const renderer = new Renderer(byId<HTMLCanvasElement>('screen'), {
    width: blankLevel.width,
    height: ROWS * TILE,
    water: WATER_Y,
  });
  renderer.uploadPalettes(dab.rows);
  renderer.fillMask(1);
  const input = new Input(renderer.canvas, stage.querySelector('.touch')!);
  game = new Game(renderer, new Atlas(renderer), audio, input, blankLevel, calm);
  intro = new Intro(game, logCall, () => {
    setMode('title');
    game!.title();
    if (calm) {
      wiped = true;
      game!.renderer.fillMask(0);
    }
    if (wantsPlay) play();
  });
  game.onOverlay = () => intro!.draw();
  game.onWin = showResults;
} catch (error) {
  console.error(error);
  setMode('failed');
  fail('noWebgl');
}
// A browser can take the graphics memory back, for example from a page in the background.
byId('screen').addEventListener('webglcontextlost', () => {
  audio.pause(true);
  setMode('failed');
  fail('lost');
  game = null;
});

/** Says above the title what is wrong. */
function fail(reason: 'noWebgl' | 'lost' | 'failed'): void {
  const note = byId('failure');
  note.hidden = false;
  onLanguage(() => {
    note.textContent = t(reason);
  });
}

/** Gives back the screen that the running game takes on a phone. */
let giveBack = () => {};
function setMode(mode: 'intro' | 'title' | 'play' | 'pause' | 'win' | 'failed'): void {
  stage.dataset.mode = mode;
  byId('pause').hidden = mode !== 'pause';
  byId('results').hidden = mode !== 'win';
  if (game) game.input.active = mode === 'play';
  document.body.classList.toggle('playing', mode === 'play');
  giveBack();
  if (mode === 'play') giveBack = takeScreen(stage);
}

function play(): void {
  if (!game) return;
  audio.unlock();
  audio.sfx('click');
  if (loaded < total) {
    wantsPlay = true;
    progress();
    return;
  }
  wantsPlay = false;
  intro?.finish();
  game.start(buildLevel());
  game.ready();
  // Before the mode: on a phone the running game leaves the flow of the page, and the page would stay where it was.
  scrollTo({ top: 0, behavior: 'instant' });
  setMode('play');
  byId('screen').focus({ preventScroll: true });
}
function pause(): void {
  if (game?.mode !== 'play') return;
  game.mode = 'pause';
  setMode('pause');
  audio.pause(true);
  byId('resume').focus({ preventScroll: true });
}
function resume(): void {
  if (game?.mode !== 'pause') return;
  game.input.release();
  game.mode = 'play';
  setMode('play');
  audio.pause(false);
  byId('screen').focus({ preventScroll: true });
}

const clock = (seconds: number) => `${Math.floor(seconds / 60)}:${String(Math.floor(seconds % 60)).padStart(2, '0')}`;
let lastResults: Results | null = null;
let record = false;
function showResults(results: Results): void {
  lastResults = results;
  const best = Number(recall('best')) || Infinity;
  record = results.seconds < best;
  if (record) remember('best', String(results.seconds));
  writeResults();
  setMode('win');
  byId('again').focus({ preventScroll: true });
}
function writeResults(): void {
  if (!lastResults) return;
  const { painted, slimes, slimeTotal, pigments, pigmentTotal, seconds } = lastResults;
  byId('star-boss').classList.add('won');
  byId('star-slimes').classList.toggle('won', slimes === slimeTotal);
  byId('star-painted').classList.toggle('won', painted >= 0.6);
  byId('score-painted').textContent = Math.round(painted * 100) + ' %';
  byId('score-slimes').textContent = `${slimes} / ${slimeTotal}`;
  byId('score-pigments').textContent = `${pigments} / ${pigmentTotal}`;
  byId('score-time').textContent = clock(seconds);
  byId('best').textContent = record ? t('record') : t('best', { time: clock(Number(recall('best'))) });
}
function progress(): void {
  const label = byId('play').querySelector('span')!;
  if (wantsPlay && loaded < total) label.textContent = `${t('loading')} ${Math.round((loaded / total) * 100)} %`;
  else setLanguage(language());
}

/** The last few MCP calls while the scene draws itself. */
function logCall(key: string, step: { label: string; op: string }): void {
  const line = document.createElement('div');
  const tool = document.createElement('b');
  tool.textContent = 'apply_operations';
  const asset = document.createElement('i');
  asset.textContent = key;
  line.append(tool, ' ', asset, ' ', step.label);
  const list = byId('calls');
  list.append(line);
  while (list.children.length > 2) list.firstElementChild!.remove();
}

byId('play').addEventListener('click', play);
byId('again').addEventListener('click', play);
byId('restart').addEventListener('click', () => {
  audio.pause(false);
  play();
});
byId('resume').addEventListener('click', resume);
byId('play-recolored').addEventListener('click', play);
byId('pause-button').innerHTML = ICONS.pause;
byId('pause-button').addEventListener('click', pause);
for (const [action, icon] of [
  ['left', ICONS.left],
  ['right', ICONS.right],
  ['jump', ICONS.up],
  ['fire', ICONS.brush],
])
  stage.querySelector(`.touch-key[data-action="${action}"]`)!.innerHTML = icon;
addEventListener('keydown', event => {
  if (
    event.code === 'Enter' &&
    document.activeElement === document.body &&
    scrollY < 80 &&
    (game?.mode === 'title' || game?.mode === 'intro')
  )
    play();
  if (event.code === 'Escape' || event.code === 'KeyP') {
    if (game?.mode === 'play') pause();
    // Further down the page Escape belongs to what is there.
    else if (game?.mode === 'pause' && seen) resume();
  }
});
document.addEventListener('visibilitychange', () => {
  if (document.hidden) pause();
});
onSight(
  stage,
  ({ intersectionRatio, isIntersecting }) => {
    seen = isIntersecting;
    if (intersectionRatio < 0.35) pause();
  },
  { threshold: [0, 0.35] },
);

const soundButton = byId('sound');
const showSound = () => {
  soundButton.innerHTML = audio.muted ? ICONS.muted : ICONS.sound;
  soundButton.setAttribute('aria-label', t(audio.muted ? 'unmute' : 'mute'));
};
soundButton.addEventListener('click', () => {
  audio.unlock();
  audio.setMuted(!audio.muted);
  showSound();
});
for (const button of document.querySelectorAll<HTMLElement>('#language [data-lang]'))
  button.addEventListener('click', () => {
    setLanguage(button.dataset.lang as 'en' | 'de');
    if (wantsPlay) progress();
  });

// ---- Page --------------------------------------------------------------------------------------------------------------

const menu = byId('menu');
byId('menu-button').innerHTML = ICONS.menu;
menu.addEventListener('click', event => {
  if ((event.target as HTMLElement).closest('a') && menu.matches(':popover-open')) menu.hidePopover();
});
const root = document.documentElement.style;
root.setProperty(
  '--dither',
  ditherStrip(getComputedStyle(document.documentElement).getPropertyValue('--surface-base')),
);
/** The dither below the scene uses squares as large as the scene's own pixels. */
const showPixel = () => {
  if (game) root.setProperty('--pixel', `${game.renderer.scale / Math.min(devicePixelRatio || 1, 3)}px`);
};
showPixel();
// The scene keeps its ground above the offer, however tall the words get.
new ResizeObserver(([entry]) => {
  if (!game) return;
  game.titleRoom = (entry.target as HTMLElement).offsetHeight;
  if (game.mode === 'title' || game.mode === 'intro') game.snapCamera();
}).observe(byId('title-panel'));
wireHorses();
wireConnect();

// ---- Start -------------------------------------------------------------------------------------------------------------

onLanguage(() => {
  if (game) game.lang = language();
  showSound();
  writeResults();
  byId('pause-button').setAttribute('aria-label', t('pause'));
  byId('menu-button').setAttribute('aria-label', t('menu'));
  facts();
});
function facts(): void {
  if (loaded < total) return;
  const all = [...arts.values()];
  const locale = language() === 'de' ? 'de-DE' : 'en-US';
  const sum = (pick: (art: Art) => number) => all.reduce((value, art) => value + pick(art), 0).toLocaleString(locale);
  byId('facts').textContent = t('facts', {
    assets: total,
    frames: sum(art => art.frames.length),
    operations: sum(art => art.stats.operations),
  });
}
setLanguage(firstLanguage());

loadArt(calm ? [] : PAINT_ORDER.map(([key]) => key), 34, art => {
  arts.set(art.key, art);
  loaded++;
  studio.add(art);
  if (art.key === 'dab') dab.add(art);
  if (art.key === 'cursor') world.dress(art);
  terrain.refresh();
  closing.refresh();
  if (game) {
    const hidden = intro!.offer(art);
    game.atlas.add(art, hidden);
    if (art.key === 'ground' && art.tileset) autotile(game.level, art.tileset);
    if (art.key === 'font') game.type = new Type(game.atlas);
  }
  if (wantsPlay) progress();
  if (loaded === total) {
    facts();
    if (calm) intro?.finish();
    if (wantsPlay) play();
  }
}).catch((error: unknown) => {
  console.error(error);
  fail('failed');
});

let last = performance.now();
function frame(now: number): void {
  requestAnimationFrame(frame);
  const dt = Math.min(0.1, (now - last) / 1000);
  last = now;
  // The rest of the page rests while the game runs, on phones it even lies unseen behind it.
  if (game?.mode !== 'play') {
    studio.update(dt);
    dab.update(now / 1000);
    terrain.update(dt);
    closing.update(dt);
    colossus.update(dt);
    world.update(dt);
    sheet.update(dt);
  }
  if (!game || !seen) return;
  if (game.renderer.resize()) {
    game.snapCamera();
    showPixel();
  }
  intro!.update(dt);
  game.input.poll();
  if (game.mode === 'title' && !wiped && game.atlas.has('eraser')) {
    wiped = true;
    game.startWipe();
  }
  game.update(dt);
  game.draw();
}
requestAnimationFrame(frame);
if (import.meta.env.DEV || location.hash === '#probe')
  Object.assign(window, { probe: { game, audio, studio, colossus, world, PALETTE } });
