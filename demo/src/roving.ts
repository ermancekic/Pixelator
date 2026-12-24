/**
 * One stop for the Tab key, arrow keys for the rest: moves focus through a list of choices and picks the one it lands
 * on. The owner keeps tabIndex 0 on the chosen item and -1 on the others.
 */
export function roving(list: HTMLElement, items: () => HTMLElement[], pick: (item: HTMLElement) => void): void {
  list.addEventListener('keydown', event => {
    const all = items();
    const at = all.indexOf(document.activeElement as HTMLElement);
    if (at < 0) return;
    const row = all.filter(item => item.offsetTop === all[0].offsetTop).length;
    const line = row < all.length ? row : 1;
    const step = { ArrowRight: 1, ArrowLeft: -1, ArrowDown: line, ArrowUp: -line }[event.key];
    if (!step) return;
    event.preventDefault();
    const next = all[at + step];
    if (!next) return;
    next.focus();
    pick(next);
  });
}
