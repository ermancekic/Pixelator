import { useEffect, useMemo, useRef, useState } from 'react';
import type { KeyboardEvent } from 'react';
import type { Project, ProjectOverview } from '../core/types';
import { localeOf, useLanguage, useT } from '../i18n';
import type { Translate } from '../i18n';
import { Icon } from '../icons';
import { Dialog, DialogHeading } from './Dialog';
import type { DialogControl } from './Dialog';

const changedAt = (iso: string, t: Translate, locale: string) => {
  const date = new Date(iso);
  const today = new Date();
  const yesterday = new Date();
  yesterday.setDate(today.getDate() - 1);
  const time = date.toLocaleTimeString(locale, { hour: '2-digit', minute: '2-digit' });
  if (date.toDateString() === today.toDateString()) return t('Heute, {time}', { time });
  if (date.toDateString() === yesterday.toDateString()) return t('Gestern, {time}', { time });
  return date.toLocaleDateString(locale, { day: '2-digit', month: '2-digit', year: 'numeric' });
};

/** Project switcher: cards with a preview of the latest assets, the style palette and recent activity. */
export function ProjectsDialog({
  control,
  projects,
  currentId,
  busy,
  onSelect,
  onCreate,
  onImport,
}: {
  control: DialogControl;
  projects: Project[];
  currentId: string;
  busy: boolean;
  onSelect: (id: string) => void;
  onCreate: () => void;
  onImport: () => void;
}) {
  const t = useT();
  const locale = localeOf(useLanguage());
  const [overview, setOverview] = useState<ProjectOverview[] | null>(null);
  const [error, setError] = useState('');
  const [query, setQuery] = useState('');
  const gridRef = useRef<HTMLDivElement>(null);
  // Reload when the editor's project list changes, e.g. after an import or a change by an agent.
  useEffect(() => {
    let cancelled = false;
    fetch('/api/projects/overview')
      .then(async response => {
        if (!response.ok) throw new Error();
        return response.json() as Promise<ProjectOverview[]>;
      })
      .then(list => {
        if (!cancelled) {
          setOverview(list);
          setError('');
        }
      })
      .catch(() => {
        if (!cancelled) setError(t('Die Projektübersicht konnte nicht geladen werden.'));
      });
    return () => {
      cancelled = true;
    };
  }, [projects]);
  const shown = useMemo(() => {
    const words = query.toLocaleLowerCase().trim().split(/\s+/).filter(Boolean);
    return (overview ?? [])
      .filter(item => words.every(word => `${item.name} ${item.style.preset}`.toLocaleLowerCase().includes(word)))
      .sort((a, b) => b.updatedAt.localeCompare(a.updatedAt));
  }, [overview, query]);
  // Arrow keys move between cards row by row, like a file browser.
  const navigate = (event: KeyboardEvent<HTMLDivElement>) => {
    const cards = [...(gridRef.current?.querySelectorAll<HTMLButtonElement>('.project-card') ?? [])];
    const index = cards.indexOf(window.document.activeElement as HTMLButtonElement);
    if (index < 0 || !['ArrowLeft', 'ArrowRight', 'ArrowUp', 'ArrowDown'].includes(event.key)) return;
    const columns = Math.max(1, cards.filter(card => card.offsetTop === cards[0].offsetTop).length);
    const step = { ArrowLeft: -1, ArrowRight: 1, ArrowUp: -columns, ArrowDown: columns }[event.key]!;
    const next = cards[Math.max(0, Math.min(cards.length - 1, index + step))];
    event.preventDefault();
    next.focus();
  };
  return (
    <Dialog name="projects" className="projects-modal" control={control}>
      <DialogHeading className="projects-heading" closeLabel={t('Projektfenster schließen')}>
        <div>
          <h2 id="projects-title">{t('Projekte')}</h2>
          <p>
            {overview
              ? overview.length === 1
                ? t('1 Projekt')
                : t('{count} Projekte', { count: overview.length })
              : t('Wird geladen …')}
          </p>
        </div>
      </DialogHeading>
      <div className="projects-toolbar">
        <label className="search-field">
          <Icon name="search" size={16} />
          <input
            autoFocus
            placeholder={t('Projekte durchsuchen …')}
            aria-label={t('Projekte durchsuchen')}
            value={query}
            onChange={event => setQuery(event.target.value)}
            onKeyDown={event => {
              if (event.key === 'ArrowDown') {
                event.preventDefault();
                gridRef.current?.querySelector<HTMLButtonElement>('.project-card')?.focus();
              }
              if (event.key === 'Enter' && shown[0] && !busy) {
                event.preventDefault();
                onSelect(shown[0].id);
              }
            }}
          />
        </label>
        <button className="button" onClick={onImport} disabled={busy}>
          <Icon name="import" size={15} /> {t('Importieren')}
        </button>
        <button className="button primary" onClick={onCreate} disabled={busy}>
          <Icon name="plus" size={16} /> {t('Neues Projekt')}
        </button>
      </div>
      {error && (
        <p className="form-error" role="alert">
          {error}
        </p>
      )}
      <div ref={gridRef} className="project-grid" role="list" onKeyDown={navigate}>
        {!overview &&
          !error &&
          Array.from({ length: Math.min(6, Math.max(1, projects.length)) }, (_, i) => (
            <div key={i} className="project-card skeleton" aria-hidden="true">
              <span className="project-preview" />
              <span />
              <span />
            </div>
          ))}
        {overview && !shown.length && (
          <p className="projects-empty">
            {query
              ? t('Kein Projekt passt zu „{query}“.', { query })
              : t('Noch keine Projekte. Lege eines an oder importiere eine Projektdatei.')}
          </p>
        )}
        {shown.map(item => {
          const current = item.id === currentId;
          return (
            <div role="listitem" key={item.id}>
              <button
                className={`project-card${current ? ' current' : ''}`}
                disabled={busy}
                aria-current={current || undefined}
                onClick={() => onSelect(item.id)}
              >
                <span className={`project-preview checker count-${Math.min(item.previews.length, 4)}`}>
                  {item.previews.length ? (
                    item.previews.map(asset => (
                      <img
                        key={asset.id}
                        src={`/api/assets/${asset.id}/thumbnail?revisionId=${asset.headRevisionId}`}
                        alt={asset.name}
                        title={asset.name}
                        loading="lazy"
                        decoding="async"
                      />
                    ))
                  ) : (
                    <span className="project-preview-empty">
                      <Icon name="layers" size={26} />
                      {t('Noch keine Assets')}
                    </span>
                  )}
                  {current && <span className="project-current">{t('Geöffnet')}</span>}
                </span>
                <span className="project-card-body">
                  <strong>{item.name}</strong>
                  <span className="project-meta">
                    <span className="preset-badge">{item.style.preset}</span>
                    <span>
                      {item.assetCount === 1 ? t('1 Asset') : t('{count} Assets', { count: item.assetCount })}
                    </span>
                    <i />
                    <span className="project-changed" title={new Date(item.updatedAt).toLocaleString(locale)}>
                      {changedAt(item.updatedAt, t, locale)}
                    </span>
                  </span>
                  <span
                    className="project-palette"
                    aria-label={t('Palette mit {count} Farben', { count: item.style.palette.length - 1 })}
                  >
                    {item.style.palette.slice(1, 17).map((color, i) => (
                      <span key={i} style={{ background: color }} />
                    ))}
                  </span>
                </span>
              </button>
            </div>
          );
        })}
      </div>
    </Dialog>
  );
}
