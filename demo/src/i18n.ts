export type Lang = 'en' | 'de';

/** English is written in index.html; German replaces it by key. Strings the code needs live here in both languages. */
export const DE: Record<string, string> = {
  navAbout: 'Was es ist',
  navStudio: 'So wurde es gezeichnet',
  navHorses: 'Pferde-Benchmark',
  navConnect: 'Pixelator holen',
  offer: 'Ein Pixel-Art-Editor, mit dem deine KI‑Agenten zeichnen',
  aboutTitle: 'Dein Agent zeichnet, du bearbeitest dasselbe Projekt',
  aboutText:
    'Pixelator ist kostenlos und Open Source. Claude Code, Codex, Antigravity und andere Clients verbinden sich mit dem eingebauten MCP-Server und zeichnen Sprites, Tilesets und Animationen. Alles läuft auf deinem Rechner, ohne Aseprite, Konto oder API-Key.',
  aboutNote:
    'Im Editor zeichnest du mit Ebenen, Auswahlen, Dithering, Symmetrie und Schattieren entlang der Farbverläufe einer Palette.',
  horsesTitle: '{n} Sprachmodelle zeichnen dasselbe Pferd',
  horsesText:
    'Jedes Modell bekommt denselben Prompt und zeichnet mit Pixelator über MCP ein Bild in 300×300, mit der höchsten Denkstufe, die sein Client anbietet. Kein Bildgenerator, kein importiertes Bild, kein Code, der Pixel berechnet.',
  horsesAll: 'Alle',
  horsesSort: 'Sortieren nach',
  horsesFamily: 'Modellfamilie',
  horsesCost: 'API-Kosten',
  horsesTime: 'Zeit',
  horsesNote:
    'Ein Lauf pro Modell. Die API-Kosten sind das, was der Lauf zu den damals veröffentlichten API-Preisen gekostet hätte; tatsächlich liefen die Modelle über Abos.',
  horsesTable: 'Alle Läufe als Tabelle',
  horsesPrompt: 'Der Prompt',
  horsesRules: 'Regeln und Anleitung für eigene Läufe',
  faq7q: 'Wie installiere ich Pixelator?',
  faq7a:
    'Lade das Release für Windows, macOS oder Linux von GitHub herunter, entpacke es und starte „pixelator“. Rust und Node.js brauchst du nur, um es selbst zu bauen.',
  faqTitle: 'Fragen',
  faq1q: 'Was ist Pixelator?',
  faq1a:
    'Pixelator ist ein Open-Source-Editor für Pixel-Art mit eingebautem MCP-Server. KI-Agenten und Menschen zeichnen in denselben Projekten: Sprites, Tilesets, Animationen und Hintergründe.',
  faq2q: 'Welche KI-Agenten können es nutzen?',
  faq2a:
    'Jeder Client, der das Model Context Protocol über HTTP oder stdio spricht. Anleitungen gibt es für Claude Code, Codex und Antigravity.',
  faq3q: 'Ist das ein Bildgenerator?',
  faq3a:
    'Nein. Pixelator enthält kein Bildmodell. Der Agent setzt Pixel mit Zeichenoperationen wie Zeilen, Formen, Kurven, Füllungen und Verläufen, sieht sich das Ergebnis an und korrigiert es. Jeder Schritt ist eine Revision, die du wiederherstellen kannst.',
  faq4q: 'Brauche ich Aseprite, ein Konto oder einen API-Key?',
  faq4a:
    'Nein. Pixelator ist ein eigenständiger Editor, läuft auf deinem Rechner und ist unter der MIT-Lizenz mit Namensnennung kostenlos. Einen KI-Agenten brauchst du nur, wenn er für dich zeichnen soll.',
  faq5q: 'Was lässt sich exportieren?',
  faq5a:
    'PNG, animiertes GIF, Sprite-Sheets mit Aseprite-kompatiblem JSON, Tilesets für Tiled, Godot und Unity sowie Paletten als GPL, PAL oder HEX.',
  faq6q: 'Muss der Editor für einen Agenten offen sein?',
  faq6a:
    'Nein. Mit „stdio“ gestartet arbeitet Pixelator ohne Oberfläche: Der Agent zeichnet ohne Editor, offenen Port oder Node.js, und du kannst das Ergebnis später im Editor öffnen.',
  tagline:
    'Jeden Pixel dieses Spiels haben KI-Agenten mit Pixelator gezeichnet. Dein Browser malt es aus ihren aufgezeichneten Strichen nach.',
  play: 'Spiel starten',
  seeDrawing: 'So wurde es gezeichnet',
  paused: 'Pause',
  resume: 'Weitermalen',
  restart: 'Neu anfangen',
  again: 'Noch einmal',
  won: 'Die Welt hat ihre Farbe zurück',
  starBoss: 'Radierer schläft',
  starSlimes: 'Alle Schleime befreit',
  starPainted: '60 % bemalt',
  scorePainted: 'Von dir bemalt',
  scoreSlimes: 'Befreite Schleime',
  scorePigments: 'Pigmente',
  scoreTime: 'Zeit',
  studioTitle: 'Sieh jedem Sprite beim Entstehen zu',
  studioText:
    'Das sind die aufgezeichneten MCP-Aufrufe der Agenten. Die Engine des Editors spielt sie hier ab, deshalb kommt das Spiel ohne eine einzige Bilddatei aus.',
  studioNote:
    'Ein Agent hat 25 MCP-Werkzeuge, um zu zeichnen, das Ergebnis mit Zoom und Raster anzusehen, zu korrigieren und zu exportieren.',
  recolorTitle: 'Färbe Dab in allen 24 Bildern um',
  recolorText:
    'Jedes Sprite speichert Palettennummern statt Farben. Ändere hier eine Farbe, und auch der Roboter im Spiel trägt sie.',
  playRecolored: 'Mit diesem Dab spielen',
  resetColors: 'Farben zurücksetzen',
  motionsNote:
    'Wähle eine Bewegung, um sie abzuspielen. Jedes Bild hat seine eigene Dauer, und der Editor exportiert sie als GIF oder als Sprite-Sheet mit Aseprite-JSON.',
  tilesTitle: 'Male Gelände, die passenden Kacheln folgen',
  tilesText: 'Zieh über die Szene, um Boden zu malen. Beginnst du auf Boden, trägst du ihn ab.',
  tilesReset: 'Gelände zurücksetzen',
  tilesDrawn: 'Der Agent hat fünf Schlüsselkacheln gezeichnet.',
  tilesCompleted: 'Pixelator hat die anderen 42 ergänzt.',
  tilesNote: 'Tilesets enthalten Kollision und Terrain und lassen sich für Tiled, Godot und Unity exportieren.',
  connectTitle: 'Lass deinen eigenen Agenten zeichnen',
  connectText:
    'Pixelator herunterladen, entpacken, „pixelator“ starten und http://127.0.0.1:4317 öffnen. Sonst muss nichts installiert werden.',
  step2: 'Agenten verbinden',
  step3: 'Um Grafik bitten',
  prompt: 'Zeichne mit Pixelator einen Fuchsritter, 32×32, mit einer Idle-Animation aus vier Bildern.',
  copy: 'Kopieren',
  needs: 'macOS blockiert das unsignierte Programm zuerst; wie du es erlaubst, steht in der README.txt im Ordner.',
  antigravity:
    'Trage es unter MCP Servers → Manage MCP Servers → View raw config ein und behalte deine vorhandenen Server.',
  fromSource: 'Selbst aus dem Quellcode bauen',
  license: 'Open Source unter der MIT-Lizenz mit Namensnennung',
  source: 'Quellcode dieser Seite',
  docs: 'MCP-Dokumentation',
  backToGame: 'Zurück zum Spiel',
};
const KEYS_EN = '<kbd>A</kbd> <kbd>D</kbd> run <kbd>Space</kbd> jump <kbd>X</kbd> or click to paint';
const KEYS_DE = '<kbd>A</kbd> <kbd>D</kbd> laufen <kbd>Leertaste</kbd> springen <kbd>X</kbd> oder Klick malt';
const TOUCH_EN = 'Play in landscape for the widest view.';
const TOUCH_DE = 'Im Querformat siehst du am meisten.';

const TEXT = {
  en: {
    loading: 'Mixing paint',
    copied: 'Copied',
    mute: 'Mute sound',
    unmute: 'Turn sound on',
    pause: 'Pause',
    replay: 'Replay',
    stop: 'Stop',
    best: 'Your best time: {time}',
    record: 'New best time!',
    operation: '{at} of {count}',
    size: '{width}×{height}, {frames} frames',
    sizeOne: '{width}×{height}',
    facts: '{assets} assets, {frames} frames, {operations} operations, 32 colors, no image files',
    shell: 'Shell',
    boots: 'Boots and ear',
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
    terrain: 'Terrain. The arrow keys move the cell, the space bar adds or removes ground.',
    tilesUsed: '{used} of {count} tiles are in this scene.',
    noWebgl: 'The game needs WebGL 2, which this browser does not offer. The drawing replays below work without it.',
    failed: 'The art could not be loaded. Reload the page to try again.',
  },
  de: {
    loading: 'Farbe wird gemischt',
    copied: 'Kopiert',
    mute: 'Ton ausschalten',
    unmute: 'Ton einschalten',
    pause: 'Pause',
    replay: 'Abspielen',
    stop: 'Anhalten',
    best: 'Deine Bestzeit: {time}',
    record: 'Neue Bestzeit!',
    operation: '{at} von {count}',
    size: '{width}×{height}, {frames} Bilder',
    sizeOne: '{width}×{height}',
    facts: '{assets} Assets, {frames} Bilder, {operations} Operationen, 32 Farben, keine Bilddateien',
    shell: 'Gehäuse',
    boots: 'Stiefel und Ohr',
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
    terrain: 'Gelände. Die Pfeiltasten bewegen die Zelle, die Leertaste setzt oder entfernt Boden.',
    tilesUsed: '{used} von {count} Kacheln stecken in dieser Szene.',
    noWebgl:
      'Das Spiel braucht WebGL 2, das dieser Browser nicht anbietet. Die Zeichenprotokolle weiter unten laufen trotzdem.',
    failed: 'Die Grafik konnte nicht geladen werden. Lade die Seite neu, um es noch einmal zu versuchen.',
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
  localStorage.setItem('paint-it-back.lang', next);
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
  const saved = localStorage.getItem('paint-it-back.lang');
  return saved === 'en' || saved === 'de' ? saved : navigator.language.startsWith('de') ? 'de' : 'en';
}
