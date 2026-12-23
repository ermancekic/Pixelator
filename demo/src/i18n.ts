export type Lang = 'en' | 'de';

/** English is written in index.html; German replaces it by key. Strings the code needs live here in both languages. */
const DE: Record<string, string> = {
  navStudio: 'So wurde es gezeichnet', navRecolor: 'Umfärben', navConnect: 'Pixelator holen',
  tagline: 'Jeden Pixel dieses Spiels haben KI-Agenten mit Pixelator gezeichnet. Dein Browser malt es aus ihren aufgezeichneten Strichen nach.',
  play: 'Spielen', seeDrawing: 'So wurde es gezeichnet', paused: 'Pause', resume: 'Weitermalen', restart: 'Neu anfangen', again: 'Noch einmal',
  won: 'Die Welt hat ihre Farbe zurück', scorePainted: 'Von dir bemalt', scoreSlimes: 'Befreite Schleime', scorePigments: 'Pigmente', scoreTime: 'Zeit',
  studioTitle: 'Sieh jedem Sprite beim Entstehen zu', studioText: 'Das sind die aufgezeichneten MCP-Aufrufe der Agenten. Die Engine des Editors spielt sie hier ab, deshalb kommt das Spiel ohne eine einzige Bilddatei aus.',
  recolorTitle: 'Färbe Dab um', recolorText: 'Jedes Sprite speichert Palettennummern statt Farben. Ändere hier eine Farbe, und der Roboter im Spiel trägt sie in allen 24 Bildern.',
  playRecolored: 'Mit diesem Dab spielen', resetColors: 'Farben zurücksetzen',
  connectTitle: 'Lass deinen eigenen Agenten zeichnen', connectText: 'Pixelator ist ein kostenloser Pixel-Art-Editor, der auf deinem Rechner läuft. Starte ihn, verbinde Claude Code, Codex oder Antigravity über MCP und bitte um ein Sprite.',
  step1: 'Pixelator starten', step2: 'Agenten verbinden', step3: 'Um Grafik bitten', prompt: 'Zeichne mit Pixelator einen Fuchsritter, 32×32, mit einer Idle-Animation aus vier Bildern.', copy: 'Kopieren',
  needs: 'Benötigt Node.js 24.13 oder neuer, Rust 1.89 oder neuer und einen C-Compiler.', license: 'Open Source unter der MIT-Lizenz mit Namensnennung', source: 'Quellcode dieser Seite', docs: 'MCP-Dokumentation',
};
const KEYS_EN = '<kbd>A</kbd> <kbd>D</kbd> run <kbd>Space</kbd> jump <kbd>X</kbd> or click to paint'; const KEYS_DE = '<kbd>A</kbd> <kbd>D</kbd> laufen <kbd>Leertaste</kbd> springen <kbd>X</kbd> oder Klick malt';
const TOUCH_EN = 'Play in landscape for the widest view.'; const TOUCH_DE = 'Im Querformat siehst du am meisten.';

const TEXT = {
  en: { loading: 'Mixing paint', copied: 'Copied', mute: 'Mute sound', unmute: 'Turn sound on', pause: 'Pause', replay: 'Replay', stop: 'Stop', best: 'Your best time: {time}', record: 'New best time!', operation: '{at} of {count}', size: '{width}×{height}, {frames} frames', sizeOne: '{width}×{height}', facts: '{assets} assets, {frames} frames, {operations} operations, 32 colors, no image files', shell: 'Shell', boots: 'Boots and ear', screen: 'Screen', eyes: 'Eyes', noWebgl: 'The game needs WebGL 2, which this browser does not offer. The drawing replays below work without it.', failed: 'The art could not be loaded. Reload the page to try again.' },
  de: { loading: 'Farbe wird gemischt', copied: 'Kopiert', mute: 'Ton ausschalten', unmute: 'Ton einschalten', pause: 'Pause', replay: 'Abspielen', stop: 'Anhalten', best: 'Deine Bestzeit: {time}', record: 'Neue Bestzeit!', operation: '{at} von {count}', size: '{width}×{height}, {frames} Bilder', sizeOne: '{width}×{height}', facts: '{assets} Assets, {frames} Bilder, {operations} Operationen, 32 Farben, keine Bilddateien', shell: 'Gehäuse', boots: 'Stiefel und Ohr', screen: 'Bildschirm', eyes: 'Augen', noWebgl: 'Das Spiel braucht WebGL 2, das dieser Browser nicht anbietet. Die Zeichenprotokolle weiter unten laufen trotzdem.', failed: 'Die Grafik konnte nicht geladen werden. Lade die Seite neu, um es noch einmal zu versuchen.' },
} as const;
export type TextKey = keyof typeof TEXT.en;

let lang: Lang = 'en'; const english = new Map<Element, string>(); const listeners = new Set<() => void>();
export const language = () => lang;
export const t = (key: TextKey, values: Record<string, string | number> = {}) => TEXT[lang][key].replace(/\{(\w+)\}/g, (_, name: string) => String(values[name] ?? ''));
export const onLanguage = (listener: () => void) => { listeners.add(listener); listener(); };

export function setLanguage(next: Lang): void {
  lang = next; document.documentElement.lang = next; localStorage.setItem('paint-it-back.lang', next);
  for (const element of document.querySelectorAll<HTMLElement>('[data-t]')) { if (!english.has(element)) english.set(element, element.textContent ?? ''); element.textContent = next === 'de' ? DE[element.dataset.t!] ?? english.get(element)! : english.get(element)!; }
  const touch = matchMedia('(pointer: coarse)').matches; document.querySelector('.keys')!.innerHTML = touch ? next === 'de' ? TOUCH_DE : TOUCH_EN : next === 'de' ? KEYS_DE : KEYS_EN;
  for (const button of document.querySelectorAll<HTMLElement>('#language [data-lang]')) button.setAttribute('aria-pressed', String(button.dataset.lang === next));
  for (const listener of listeners) listener();
}
export function firstLanguage(): Lang { const saved = localStorage.getItem('paint-it-back.lang'); return saved === 'en' || saved === 'de' ? saved : navigator.language.startsWith('de') ? 'de' : 'en'; }
