import { memo, useMemo } from 'react';
import type { RevisionSummary } from '../core/types';
import type { AssetSession } from '../hooks/useAssetSession';
import { localeOf, revisionLabel, useLanguage, useT } from '../i18n';

/** The versions of the open asset, newest first; a click shows one without changing anything. */
export function HistoryPanel({
  session: { revisions, viewRevision, detail },
  onView,
}: {
  session: AssetSession;
  onView: (revisionId: string) => void;
}) {
  const t = useT();
  const locale = localeOf(useLanguage());
  const time = useMemo(() => new Intl.DateTimeFormat(locale, { hour: '2-digit', minute: '2-digit' }), [locale]);
  const headId = detail?.asset.headRevisionId;
  const shownId = viewRevision?.id ?? headId;
  return (
    <div
      className="revision-list"
      onClick={event => {
        const row = (event.target as HTMLElement).closest<HTMLElement>('[data-revision]');
        if (row) onView(row.dataset.revision!);
      }}
    >
      {!revisions.length && <p className="empty-small">{t('Hier entsteht deine Asset-Historie.')}</p>}
      {revisions.map(item => (
        <Version key={item.id} revision={item} shown={item.id === shownId} head={item.id === headId} time={time} />
      ))}
    </div>
  );
}

/** One version. The editor renders at every step of the pointer, and a long history must not render along. */
const Version = memo(function Version({
  revision: { id, label, actor, createdAt },
  shown,
  head,
  time,
}: {
  revision: RevisionSummary;
  shown: boolean;
  head: boolean;
  time: Intl.DateTimeFormat;
}) {
  const t = useT();
  return (
    <button data-revision={id} className={`revision-row${shown ? ' selected' : ''}`}>
      <span className="revision-dot" />
      <span>
        <strong>{revisionLabel(label)}</strong>
        <small>
          {actor === 'agent' ? 'Agent' : actor === 'import' ? 'Import' : t('Du')} · {time.format(new Date(createdAt))}
        </small>
      </span>
      {head && <span className="head-badge">{t('AKTUELL')}</span>}
    </button>
  );
});
