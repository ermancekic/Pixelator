import { recall, remember } from './memory';

export type Lang = 'en' | 'de';

/** English is written in index.html; German replaces it by key. Strings the code needs live here in both languages. */
export const DE: Record<string, string> = {
  navAbout: 'Info',
  navWorld: 'Stadt',
  navStudio: 'Zeichnung',
  navHorses: 'Benchmark',
  navConnect: 'Download',
  offer: 'Pixel-Art-Editor für KI‑Agenten',
  tagline: 'KI-Agenten haben dieses Spiel gezeichnet.',
  play: 'Spielen',
  paused: 'Pause',
  resume: 'Weiter',
  restart: 'Neustart',
  won: 'Alles wieder bunt!',
  starBoss: 'Radierer',
  starSlimes: 'Alle Schleime',
  starPainted: '60 % bemalt',
  scorePainted: 'Bemalt',
  scoreSlimes: 'Schleime',
  scorePigments: 'Pigmente',
  scoreTime: 'Zeit',
  again: 'Nochmal',
  aboutTitle: 'Dein Agent zeichnet, du bearbeitest',
  aboutText:
    'Sprites, Tilesets und Animationen mit Claude Code, Codex oder jedem MCP-Client. Kostenlos, Open Source, läuft lokal.',
  colossusText:
    'Ein ganzes Spiel, in dem jedes Sprite, jede Kachel und jedes Icon mit Pixelator gezeichnet ist. Bau eine Stadt auf einem wandernden Riesen und lauf dem Winter davon.',
  colossusPlay: 'Colossus spielen',
  colossusNote: 'Kostenlos im Browser, mit Maus und Tastatur.',
  landMeadow: 'Weideland',
  landHighland: 'Felsenhöhen',
  landRuins: 'Gefallene Stadt',
  landDesert: 'Dünenmeer',
  landFungal: 'Sporenwald',
  landSea: 'Flachmeer',
  worldTitle: 'Sieben Agenten haben diese Stadt gezeichnet',
  worldText: 'Klick etwas an und sieh zu, wie es neu gezeichnet wird.',
  walk: 'Herumlaufen',
  sightSquare: 'Marktplatz',
  sightHarbor: 'Hafen',
  sightLighthouse: 'Leuchtturm',
  sightHouses: 'Häuser',
  sightSlope: 'Piste',
  sightStation: 'Station',
  sightPond: 'Teich',
  worldTime: 'Uhrzeit',
  snow: 'Schneefall',
  packDownload: 'Pack herunterladen',
  packMore: 'Alle zeigen',
  packNote:
    'Ein achter Agent hat jedes Asset geprüft und nachgebessert, was noch nicht gut genug war. Der Download enthält PNG mit Aseprite-JSON, Tilesets für Tiled und Godot und eine Projektdatei für Pixelator. MIT-Lizenz.',
  artist1: 'Boden und Natur',
  artist2: 'Häuser und Läden',
  artist3: 'Stadt und Verkehr',
  artist4: 'Hafen und Schiffe',
  artist5: 'Station und Berg',
  artist6: 'Menschen',
  artist7: 'Tiere',
  studioTitle: 'Sieh beim Zeichnen zu',
  studioText: 'Abgespielt aus echten MCP-Aufrufen.',
  recolorTitle: 'Färbe Dab um',
  recolorText: 'Eine Farbe ändert alle 24 Bilder, auch im Spiel.',
  reset: 'Zurücksetzen',
  tilesTitle: 'Male Gelände, Kacheln folgen',
  tilesText: 'Ziehen setzt oder entfernt Boden.',
  tilesDrawn: '5 Kacheln vom Agenten.',
  tilesCompleted: '42 von Pixelator ergänzt.',
  tilesNote: 'Export für Tiled, Godot und Unity.',
  horsesTitle: '{n} Modelle zeichnen dasselbe Pferd',
  horsesText: 'Gleicher Prompt, gleiche Fläche, jeder Pixel über MCP.',
  horsesAll: 'Alle',
  horsesSort: 'Sortieren',
  horsesFamily: 'Modell',
  horsesCost: 'API-Kosten',
  horsesTime: 'Zeit',
  horsesNote: 'Ein Lauf pro Modell. Kosten nach API-Listenpreis.',
  horsesTable: 'Alle Läufe',
  horsesPrompt: 'Prompt',
  horsesRules: 'Regeln',
  connectTitle: 'Lass deinen Agenten zeichnen',
  connectText: 'Entpacken, „pixelator“ starten, http://127.0.0.1:4317 öffnen.',
  needs: 'macOS blockiert es zuerst: siehe README.txt.',
  fromSource: 'Selbst bauen',
  step2: 'Verbinden',
  antigravity: 'MCP Servers → Manage MCP Servers → View raw config. Vorhandene Server behalten.',
  step3: 'Zeichnen lassen',
  prompt: 'Zeichne mit Pixelator einen Fuchsritter, 32×32, mit Idle-Animation.',
  copy: 'Kopieren',
  docs: 'MCP-Doku',
  faqTitle: 'FAQ',
  faq1q: 'Ist das ein Bildgenerator?',
  faq1a: 'Nein. Der Agent zeichnet mit Werkzeugen, sieht sich das Ergebnis an und korrigiert es.',
  faq2q: 'Brauche ich ein Konto oder einen API-Key?',
  faq2a: 'Nein, auch kein Aseprite.',
  faq3q: 'Was lässt sich exportieren?',
  faq3a: 'PNG, GIF, Sprite-Sheets mit Aseprite-JSON, Tilesets für Tiled, Godot und Unity, Paletten.',
  faq4q: 'Muss der Editor offen sein?',
  faq4a: 'Nein. Mit „pixelator stdio“ zeichnet der Agent ohne ihn.',
  license: 'MIT-Lizenz',
  source: 'Quellcode',
  backToGame: 'Spiel',
};
const KEYS_EN = '<kbd>A</kbd> <kbd>D</kbd> run <kbd>Space</kbd> jump <kbd>X</kbd> paint';
const KEYS_DE = '<kbd>A</kbd> <kbd>D</kbd> laufen <kbd>Leertaste</kbd> springen <kbd>X</kbd> malen';
const TOUCH_EN = 'Best in landscape.';
const TOUCH_DE = 'Am besten im Querformat.';

const TEXT = {
  en: {
    loading: 'Loading',
    copied: 'Copied',
    mute: 'Mute',
    unmute: 'Unmute',
    pause: 'Pause',
    replay: 'Replay',
    stop: 'Stop',
    best: 'Best: {time}',
    record: 'New best!',
    operation: '{at} of {count}',
    size: '{width}×{height}, {frames} frames',
    sizeOne: '{width}×{height}',
    facts: '{assets} assets, {frames} frames, {operations} operations, no image files',
    shell: 'Shell',
    boots: 'Boots',
    screen: 'Screen',
    eyes: 'Eyes',
    client: 'Client',
    effort: 'Effort',
    time: 'Time',
    cost: 'API cost',
    batches: 'Batches',
    reviews: 'Reviews',
    previous: 'Previous horse',
    next: 'Next horse',
    menu: 'Menu',
    downloadFor: 'Download for {name}',
    terrain: 'Terrain: arrow keys move, space adds or removes ground.',
    tilesUsed: '{used} of {count} in use.',
    agent: 'Agent {number}',
    revised: 'Agent {number}, revised by agent 8',
    operations: '{count} operations',
    leave: 'Stop walking',
    clockStop: 'Stop the clock',
    clockRun: 'Let time pass',
    walkKeys: 'Arrow keys or WASD to walk, Esc to stop',
    walkTouch: 'Drag a finger to walk',
    colossus: 'The beast of Colossus walks through the chosen land with a town on its back.',
    town: 'The town: arrow keys move the view, plus and minus zoom, Enter draws what is in the middle again.',
    packFacts: '{assets} assets, {frames} frames, one palette',
    pieceFacts: '{name}: {size}, {operations} operations',
    noWebgl: 'The game and the town need WebGL 2. The rest of the page works without it.',
    lost: 'The browser has cleared the graphics memory. Please reload the page.',
    failed: 'Loading failed. Please reload the page.',
  },
  de: {
    loading: 'Lädt',
    copied: 'Kopiert',
    mute: 'Ton aus',
    unmute: 'Ton an',
    pause: 'Pause',
    replay: 'Abspielen',
    stop: 'Anhalten',
    best: 'Bestzeit: {time}',
    record: 'Neue Bestzeit!',
    operation: '{at} von {count}',
    size: '{width}×{height}, {frames} Bilder',
    sizeOne: '{width}×{height}',
    facts: '{assets} Assets, {frames} Bilder, {operations} Operationen, keine Bilddateien',
    shell: 'Gehäuse',
    boots: 'Stiefel',
    screen: 'Bildschirm',
    eyes: 'Augen',
    client: 'Client',
    effort: 'Denkstufe',
    time: 'Zeit',
    cost: 'API-Kosten',
    batches: 'Batches',
    reviews: 'Prüfungen',
    previous: 'Vorheriges Pferd',
    next: 'Nächstes Pferd',
    menu: 'Menü',
    downloadFor: 'Download für {name}',
    terrain: 'Gelände: Pfeiltasten bewegen, Leertaste setzt oder entfernt Boden.',
    tilesUsed: '{used} von {count} benutzt.',
    agent: 'Agent {number}',
    revised: 'Agent {number}, überarbeitet von Agent 8',
    operations: '{count} Operationen',
    leave: 'Rundgang beenden',
    clockStop: 'Uhr anhalten',
    clockRun: 'Zeit laufen lassen',
    walkKeys: 'Laufen mit Pfeiltasten oder WASD, Ende mit Esc',
    walkTouch: 'Zum Laufen mit dem Finger ziehen',
    colossus: 'Das Tier aus Colossus läuft mit einer Stadt auf dem Rücken durch das gewählte Land.',
    town: 'Die Stadt: Pfeiltasten verschieben den Ausschnitt, Plus und Minus zoomen, Enter zeichnet neu, was in der Mitte steht.',
    packFacts: '{assets} Assets, {frames} Bilder, eine Palette',
    pieceFacts: '{name}: {size}, {operations} Operationen',
    noWebgl: 'Das Spiel und die Stadt brauchen WebGL 2. Der Rest der Seite läuft auch ohne.',
    lost: 'Der Browser hat den Grafikspeicher geleert. Bitte Seite neu laden.',
    failed: 'Laden fehlgeschlagen. Bitte Seite neu laden.',
  },
} as const;
export type TextKey = keyof typeof TEXT.en;

let lang: Lang = 'en';
const english = new Map<Element, string>();
const listeners = new Set<() => void>();
export const language = () => lang;
export const t = (key: TextKey, values: Record<string, string | number> = {}) =>
  TEXT[lang][key].replace(/\{(\w+)\}/g, (_, name: string) => String(values[name] ?? ''));
export const onLanguage = (listener: () => void) => {
  listeners.add(listener);
  listener();
};

export function setLanguage(next: Lang): void {
  lang = next;
  document.documentElement.lang = next;
  remember('lang', next);
  for (const element of document.querySelectorAll<HTMLElement>('[data-t]')) {
    if (!english.has(element)) english.set(element, element.textContent ?? '');
    element.textContent =
      next === 'de'
        ? (DE[element.dataset.t!] ?? english.get(element)!).replace('{n}', element.dataset.n ?? '')
        : english.get(element)!;
  }
  const touch = matchMedia('(pointer: coarse)').matches;
  document.querySelector('.keys')!.innerHTML = touch
    ? next === 'de'
      ? TOUCH_DE
      : TOUCH_EN
    : next === 'de'
      ? KEYS_DE
      : KEYS_EN;
  for (const button of document.querySelectorAll<HTMLElement>('#language [data-lang]'))
    button.setAttribute('aria-pressed', String(button.dataset.lang === next));
  for (const listener of listeners) listener();
}
export function firstLanguage(): Lang {
  const saved = recall('lang');
  return saved === 'en' || saved === 'de' ? saved : navigator.language.startsWith('de') ? 'de' : 'en';
}
