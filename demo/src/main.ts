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
import { HERO_DEFAULT, type HeroColors, ROW, palettes } from './game/looks';
import { Type } from './game/scenery';
import { Renderer } from './gl/renderer';
import { ICONS } from './icons';
import { wireHorses } from './horses';
import { firstLanguage, language, onLanguage, setLanguage, t } from './i18n';
import { Studio, paintImage, toImage } from './studio';

const byId = <T extends HTMLElement>(id: string) => document.getElementById(id) as T;
const stage = byId('game');
const calm = matchMedia('(prefers-reduced-motion: reduce)').matches;
const audio = new Audio();
const studio = new Studio();
const arts = new Map<string, Art>();
const total = Object.keys(RECORDINGS).length;

// ---- Hero colors -------------------------------------------------------------------------------------------------------

const saved = (() => {
  try {
    return JSON.parse(localStorage.getItem('paint-it-back.dab') ?? '{}') as Partial<HeroColors>;
  } catch {
    return {};
  }
})();
const hero: HeroColors = { ...HERO_DEFAULT, ...saved };
const SWATCHES: Record<keyof HeroColors, string[]> = {
  shell: [HERO_DEFAULT.shell, '#e0b04a', '#58b8a0', '#d9708f', '#5a5f86'],
  boots: [HERO_DEFAULT.boots, '#c23a63', '#3a93e0', '#2ea35f', '#8a55c8'],
  screen: [HERO_DEFAULT.screen, '#3a1640', '#123f45', '#4a1f1a', '#1c1c2c'],
  eyes: [HERO_DEFAULT.eyes, '#ffc94f', '#7ed04f', '#ff8fa8', '#f3f6ff'],
};
let rows = palettes(hero);
const rgb = (row: string[]) => row.map(hex => [1, 3, 5].map(at => parseInt(hex.slice(at, at + 2), 16)));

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
  renderer.uploadPalettes(rows);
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
  stage.dataset.mode = 'failed';
  const note = byId('failure');
  note.hidden = false;
  onLanguage(() => {
    note.textContent = t('noWebgl');
  });
}

function setMode(mode: 'intro' | 'title' | 'play' | 'pause' | 'win'): void {
  stage.dataset.mode = mode;
  byId('pause').hidden = mode !== 'pause';
  byId('results').hidden = mode !== 'win';
  if (game) game.input.active = mode === 'play';
  document.body.classList.toggle('playing', mode === 'play');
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
  intro?.skip();
  game.start(buildLevel());
  game.ready();
  setMode('play');
  stage.scrollIntoView({ behavior: 'instant' });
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
  const best = Number(localStorage.getItem('paint-it-back.best')) || Infinity;
  record = results.seconds < best;
  if (record) localStorage.setItem('paint-it-back.best', String(results.seconds));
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
  byId('best').textContent = record
    ? t('record')
    : t('best', { time: clock(Number(localStorage.getItem('paint-it-back.best'))) });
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
  while (list.children.length > 5) list.firstElementChild!.remove();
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
    else if (game?.mode === 'pause') resume();
  }
});
document.addEventListener('visibilitychange', () => {
  if (document.hidden) pause();
});
new IntersectionObserver(
  ([entry]) => {
    seen = entry.isIntersecting;
    if (entry.intersectionRatio < 0.35) pause();
  },
  { threshold: [0, 0.35] },
).observe(stage);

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
for (const button of document.querySelectorAll<HTMLButtonElement>('[data-copy]'))
  button.addEventListener('click', async () => {
    const text = button.parentElement!.querySelector('pre')!.textContent!;
    try {
      await navigator.clipboard.writeText(text);
      button.textContent = t('copied');
      setTimeout(() => setLanguage(language()), 1400);
    } catch {
      getSelection()?.selectAllChildren(button.parentElement!.querySelector('pre')!);
    }
  });

// ---- Recoloring --------------------------------------------------------------------------------------------------------

const PARTS = ['shell', 'boots', 'screen', 'eyes'] as const;
const pots = byId('pots');
function recolor(part: keyof HeroColors, color: string): void {
  hero[part] = color;
  localStorage.setItem('paint-it-back.dab', JSON.stringify(hero));
  rows = palettes(hero);
  game?.renderer.uploadPalettes(rows);
  showPots();
}
function showPots(): void {
  for (const input of pots.querySelectorAll<HTMLInputElement>('input'))
    input.value = hero[input.dataset.part as keyof HeroColors];
  for (const swatch of pots.querySelectorAll<HTMLElement>('.swatch'))
    swatch.setAttribute('aria-pressed', String(hero[swatch.dataset.part as keyof HeroColors] === swatch.dataset.color));
}
for (const part of PARTS) {
  const row = document.createElement('div');
  row.className = 'pot';
  const label = document.createElement('label');
  label.htmlFor = 'pot-' + part;
  onLanguage(() => {
    label.textContent = t(part);
  });
  const swatches = document.createElement('div');
  swatches.className = 'swatches';
  for (const color of SWATCHES[part]) {
    const swatch = document.createElement('button');
    swatch.type = 'button';
    swatch.className = 'swatch';
    swatch.dataset.part = part;
    swatch.dataset.color = color;
    swatch.style.setProperty('--swatch', color);
    swatch.setAttribute('aria-label', color);
    swatch.addEventListener('click', () => recolor(part, color));
    swatches.append(swatch);
  }
  const input = document.createElement('input');
  input.type = 'color';
  input.id = 'pot-' + part;
  input.dataset.part = part;
  input.addEventListener('input', () => recolor(part, input.value));
  swatches.append(input);
  row.append(label, swatches);
  pots.append(row);
}
byId('reset-colors').addEventListener('click', () => {
  Object.assign(hero, HERO_DEFAULT);
  recolor('shell', HERO_DEFAULT.shell);
});
let mirrorSeen = false;
new IntersectionObserver(([entry]) => {
  mirrorSeen = entry.isIntersecting;
}).observe(byId('recolor'));
function drawMirror(time: number): void {
  const art = arts.get('dab');
  if (!mirrorSeen || !art) return;
  const canvas = byId<HTMLCanvasElement>('mirror');
  const ratio = Math.min(devicePixelRatio || 1, 2);
  const width = Math.round(canvas.clientWidth * ratio);
  const height = Math.round(canvas.clientHeight * ratio);
  if (!width) return;
  if (canvas.width !== width || canvas.height !== height) {
    canvas.width = width;
    canvas.height = height;
  }
  const context = canvas.getContext('2d')!;
  context.clearRect(0, 0, width, height);
  const scale = Math.max(1, Math.floor(Math.min(width / 60, height / 52)));
  const tag = ['idle', 'run', 'swing', 'cheer'][Math.floor(time / 2.4) % 4];
  const range = art.tags.find(item => item.name === tag)!;
  let length = 0;
  for (let i = range.from; i <= range.to; i++) length += art.frames[i].ms;
  let at = (time * 1000) % length;
  let frame = range.from;
  while (frame < range.to && at >= art.frames[frame].ms) {
    at -= art.frames[frame].ms;
    frame++;
  }
  paintImage(
    context,
    toImage(art.frames[frame].groups.all, art.width, art.height, rgb(rows[ROW.hero + (Math.floor(time / 2.4) % 5)])),
    Math.round((width - 56 * scale) / 2),
    Math.round((height - 48 * scale) / 2),
    scale,
  );
}

wireHorses();

// ---- Start -------------------------------------------------------------------------------------------------------------

onLanguage(() => {
  if (game) game.lang = language();
  showSound();
  writeResults();
  byId('pause-button').setAttribute('aria-label', t('pause'));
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
showPots();

loadArt(calm ? [] : PAINT_ORDER.map(([key]) => key), 34, art => {
  arts.set(art.key, art);
  loaded++;
  studio.add(art);
  if (game) {
    const hidden = intro!.offer(art);
    game.atlas.add(art, hidden);
    if (art.key === 'ground' && art.tileset) autotile(game.level, art.tileset);
    if (art.key === 'font') game.type = new Type(game.atlas);
  }
  if (wantsPlay) progress();
  if (loaded === total) {
    facts();
    if (calm) intro?.skip();
    if (wantsPlay) play();
  }
}).catch((error: unknown) => {
  console.error(error);
  const note = byId('failure');
  note.hidden = false;
  onLanguage(() => {
    note.textContent = t('failed');
  });
});

let last = performance.now();
function frame(now: number): void {
  requestAnimationFrame(frame);
  const dt = Math.min(0.1, (now - last) / 1000);
  last = now;
  // The rest of the page rests while the game runs, on phones it even lies unseen behind it.
  if (game?.mode !== 'play') {
    studio.update(dt);
    drawMirror(now / 1000);
  }
  if (!game || !seen) return;
  if (game.renderer.resize()) {
    game.snapCamera();
  }
  stage.style.setProperty(
    '--ground',
    `${((game.renderer.height - game.below) * game.renderer.scale) / Math.min(devicePixelRatio || 1, 3)}px`,
  );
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
  Object.assign(window, { probe: { game, audio, studio, PALETTE } });
