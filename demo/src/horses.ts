import { ICONS } from './icons';
import { onLanguage, t } from './i18n';

const byId = <T extends HTMLElement>(id: string) => document.getElementById(id) as T;

/** Filter, order and large view for the horse gallery. The gallery and its table are already in the HTML. */
export function wireHorses(): void {
  const list = byId<HTMLUListElement>('horse-list');
  const original = [...list.children] as HTMLElement[];
  const rows = [...byId<HTMLTableSectionElement>('horse-rows').rows];
  const dialog = byId<HTMLDialogElement>('horse-dialog');
  let open = 0;
  const visible = () => ([...list.children] as HTMLElement[]).filter(card => !card.hidden);
  const filters = [...document.querySelectorAll<HTMLButtonElement>('#horse-filter button')];
  for (const button of filters)
    button.addEventListener('click', () => {
      for (const other of filters) other.setAttribute('aria-pressed', String(other === button));
      for (const card of original)
        card.hidden = !!button.dataset.vendor && card.dataset.vendor !== button.dataset.vendor;
    });
  byId<HTMLSelectElement>('horse-sort').addEventListener('change', event => {
    const key = (event.target as HTMLSelectElement).value;
    list.append(...(key ? [...original].sort((a, b) => Number(a.dataset[key]) - Number(b.dataset[key])) : original));
  });

  const show = (at: number) => {
    const cards = visible();
    open = (at + cards.length) % cards.length;
    const card = cards[open];
    const image = card.querySelector('img')!;
    const cells = [...rows[original.indexOf(card)].cells].map(cell => cell.textContent ?? '');
    const large = byId<HTMLImageElement>('horse-image');
    large.src = image.src;
    large.alt = image.alt;
    byId('horse-name').textContent = cells[0];
    byId('horse-remark').textContent = cells[8];
    byId('horse-details').replaceChildren(
      ...(['client', 'effort', 'time', 'cost', 'batches', 'reviews'] as const).map((key, index) => {
        const entry = document.createElement('div');
        const term = document.createElement('dt');
        const value = document.createElement('dd');
        term.textContent = t(key);
        value.textContent = cells[index + 2];
        entry.append(term, value);
        return entry;
      }),
    );
  };
  original.forEach(card =>
    card.querySelector('button')!.addEventListener('click', () => {
      show(visible().indexOf(card));
      dialog.showModal();
    }),
  );
  byId('horse-previous').innerHTML = ICONS.left;
  byId('horse-next').innerHTML = ICONS.right;
  byId('horse-previous').addEventListener('click', () => show(open - 1));
  byId('horse-next').addEventListener('click', () => show(open + 1));
  byId('horse-close').addEventListener('click', () => dialog.close());
  dialog.addEventListener('keydown', event => {
    const step = event.key === 'ArrowLeft' ? -1 : event.key === 'ArrowRight' ? 1 : 0;
    if (step) {
      event.preventDefault();
      show(open + step);
    }
  });
  dialog.addEventListener('click', event => {
    if (event.target === dialog) dialog.close();
  });
  onLanguage(() => {
    byId('horse-previous').setAttribute('aria-label', t('previous'));
    byId('horse-next').setAttribute('aria-label', t('next'));
    if (dialog.open) show(open);
  });
}
