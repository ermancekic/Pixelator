/** What the page remembers of a visitor. A browser may block its storage; then nothing lasts, but everything works. */
const KEY = 'paint-it-back.';

export function recall(name: string): string | null {
  try {
    return localStorage.getItem(KEY + name);
  } catch {
    return null;
  }
}
export function remember(name: string, value: string): void {
  try {
    localStorage.setItem(KEY + name, value);
  } catch {
    /* It lasts until the page is closed. */
  }
}
