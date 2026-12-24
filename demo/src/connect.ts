import { language, onLanguage, setLanguage, t } from './i18n';

/** The download that fits this computer. A Mac does not say which chip it has; new ones have Apple silicon. */
function platform(agent: string, touchPoints: number): string | null {
  if (/Android|iPhone|iPad/.test(agent) || (/Mac/.test(agent) && touchPoints > 1)) return null;
  if (/Windows/.test(agent)) return 'windows-x64';
  if (/Mac/.test(agent)) return 'macos-arm64';
  if (/Linux/.test(agent)) return /aarch64|arm/i.test(agent) ? 'linux-arm64' : 'linux-x64';
  return null;
}

/** Puts the fitting download first, switches between the clients and copies commands. */
export function wireConnect(): void {
  const wanted = platform(navigator.userAgent, navigator.maxTouchPoints);
  const link = wanted && document.querySelector<HTMLElement>(`#downloads [href*="${wanted}"]`);
  if (link) {
    const name = link.textContent!;
    link.classList.add('primary', 'large');
    link.parentElement!.prepend(link);
    onLanguage(() => {
      link.textContent = t('downloadFor', { name });
    });
  }

  const clients = [...document.querySelectorAll<HTMLButtonElement>('#clients button')];
  for (const button of clients)
    button.addEventListener('click', () => {
      for (const other of clients) other.setAttribute('aria-pressed', String(other === button));
      for (const panel of document.querySelectorAll<HTMLElement>('[data-client-panel]'))
        panel.hidden = panel.dataset.clientPanel !== button.dataset.client;
    });

  for (const button of document.querySelectorAll<HTMLButtonElement>('[data-copy]'))
    button.addEventListener('click', async () => {
      const code = button.parentElement!.querySelector('pre')!;
      try {
        await navigator.clipboard.writeText(code.textContent!);
        button.textContent = t('copied');
        setTimeout(() => setLanguage(language()), 1400);
      } catch {
        getSelection()?.selectAllChildren(code);
      }
    });
}
