import type { AssetSession } from '../hooks/useAssetSession';
import type { Messages } from '../hooks/useMessages';
import { revisionLabel, useT } from '../i18n';

/** The last error and, above a past version, the way back to the present. */
export function Alerts({
  messages: { error, setError },
  session: { viewingPast, viewRevision, leavePast, restore },
  occupied,
}: {
  messages: Messages;
  session: AssetSession;
  occupied: boolean;
}) {
  const t = useT();
  return (
    <>
      {error && (
        <div className="alert error" role="alert">
          <span>{error}</span>
          <button aria-label={t('Fehlermeldung schließen')} onClick={() => setError('')}>
            ×
          </button>
        </div>
      )}
      {viewingPast && viewRevision && (
        <div className="alert past">
          <span>
            {t('Versionsvorschau')} · {revisionLabel(viewRevision.label)}
          </span>
          <button onClick={leavePast}>{t('Zur aktuellen Version')}</button>
          <button onClick={() => void restore(viewRevision.id)} disabled={occupied}>
            {t('Wiederherstellen')}
          </button>
        </div>
      )}
    </>
  );
}
