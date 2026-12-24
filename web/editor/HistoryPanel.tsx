import type { AssetSession } from '../hooks/useAssetSession';
import { localeOf, revisionLabel, useLanguage, useT } from '../i18n';

/** The versions of the open asset, newest first; a click shows one without changing anything. */
export function HistoryPanel({
  session: { revisions, viewRevision, detail },
  occupied,
  onView,
}: {
  session: AssetSession;
  occupied: boolean;
  onView: (revisionId: string) => void;
}) {
  const t = useT();
  const locale = localeOf(useLanguage());
  const headId = detail?.asset.headRevisionId;
  if (!revisions.length)
    return (
      <div className="revision-list">
        <p className="empty-small">{t('Hier entsteht deine Asset-Historie.')}</p>
      </div>
    );
  return (
    <div className="revision-list">
      {revisions
        .toSorted((a, b) => b.createdAt.localeCompare(a.createdAt))
        .map(r => (
          <button
            key={r.id}
            className={`revision-row${(viewRevision?.id ?? headId) === r.id ? ' selected' : ''}`}
            disabled={occupied}
            onClick={() => onView(r.id)}
          >
            <span className="revision-dot" />
            <span>
              <strong>{revisionLabel(r.label)}</strong>
              <small>
                {r.actor === 'agent' ? 'Agent' : r.actor === 'import' ? 'Import' : t('Du')} ·{' '}
                {new Date(r.createdAt).toLocaleTimeString(locale, { hour: '2-digit', minute: '2-digit' })}
              </small>
            </span>
            {r.id === headId && <span className="head-badge">{t('AKTUELL')}</span>}
          </button>
        ))}
    </div>
  );
}
