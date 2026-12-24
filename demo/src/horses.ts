import { ICONS } from './icons';
import { onLanguage, t } from './i18n';
import { roving } from './roving';

const byId = <T extends HTMLElement>(id: string) => document.getElementById(id) as T;

/** Filter, order and large view of the horse gallery. The gallery and its table are already in the HTML. */
export function wireHorses(): void {
  const list = byId<HTMLUListElement>('horse-list');
  const original = [...list.children] as HTMLElement[];
  const rows = [...byId<HTMLTableSectionElement>('horse-rows').rows];
  const picks = new Map(original.map(card => [card, card.querySelector('button')!]));
  let open = original[0];
  const visible = () => ([...list.children] as HTMLElement[]).filter(card => !card.hidden);

  const show = (card: HTMLElement) => {
    open = card;
    for (const [other, button] of picks) {
      button.setAttribute('aria-pressed', String(other === card));
      button.tabIndex = other === card ? 0 : -1;
    }
    const image = card.querySelector('img')!;
    const cells = [...rows[original.indexOf(card)].cells].map(cell => cell.textContent ?? '');
    const large = byId<HTMLImageElement>('horse-image');
    large.src = image.src;
    large.alt = image.alt;
    byId('horse-name').textContent = cells[0];
    byId('horse-remark').textContent = cells[8];
    byId('horse-details').replaceChildren(
      ...(['time', 'cost', 'batches', 'reviews', 'effort', 'client'] as const).map(key => {
        const entry = document.createElement('div');
        const term = document.createElement('dt');
        const value = document.createElement('dd');
        term.textContent = t(key);
        value.textContent = cells[{ client: 2, effort: 3, time: 4, cost: 5, batches: 6, reviews: 7 }[key]];
        entry.append(term, value);
        return entry;
      }),
    );
    // On a phone the pictures lie in a row that scrolls sideways; the page itself stays where it is.
    const from = card.offsetLeft - list.offsetLeft;
    if (list.scrollWidth > list.clientWidth)
      list.scrollTo({ left: from - (list.clientWidth - card.offsetWidth) / 2, behavior: 'smooth' });
  };
  const step = (by: number) => {
    const cards = visible();
    show(cards[(cards.indexOf(open) + by + cards.length) % cards.length]);
  };

  const filters = [...document.querySelectorAll<HTMLButtonElement>('#horse-filter button')];
  for (const button of filters)
    button.addEventListener('click', () => {
      for (const other of filters) other.setAttribute('aria-pressed', String(other === button));
      for (const card of original)
        card.hidden = !!button.dataset.vendor && card.dataset.vendor !== button.dataset.vendor;
      show(open.hidden ? visible()[0] : open);
    });
  byId<HTMLSelectElement>('horse-sort').addEventListener('change', event => {
    const key = (event.target as HTMLSelectElement).value;
    list.dataset.sort = key;
    list.append(...(key ? [...original].sort((a, b) => Number(a.dataset[key]) - Number(b.dataset[key])) : original));
    show(open);
  });
  for (const [card, button] of picks) button.addEventListener('click', () => show(card));
  roving(
    list,
    () => visible().map(card => picks.get(card)!),
    button => show(button.parentElement!),
  );
  byId('horse-previous').innerHTML = ICONS.left;
  byId('horse-next').innerHTML = ICONS.right;
  byId('horse-previous').addEventListener('click', () => step(-1));
  byId('horse-next').addEventListener('click', () => step(1));
  onLanguage(() => {
    byId('horse-previous').setAttribute('aria-label', t('previous'));
    byId('horse-next').setAttribute('aria-label', t('next'));
    show(open);
  });
}
